//! Kick chat, read the way kick.com reads it: no login, through Pusher.
//!
//! The channel page's API gives the chatroom number; Pusher's socket then
//! sends each message as JSON. When Kick's bot protection refuses the
//! lookup, the chat retries later like any other failure.

use super::net::{self, Request};
use super::{Sink, Stop};
use crate::integrations::twitch::irc::ChatMessage;
use crate::integrations::ws;
use crate::json::{self, Value};
use std::time::Duration;

/// kick.com's own Pusher app.
const PUSHER: &str = "wss://ws-us2.pusher.com/app/34bf7a0ff419a2a775b9\
                      ?protocol=7&client=js&version=8.4.0&flash=false";
/// Pusher pings every two minutes; this much quiet means the link died.
const QUIET: Duration = Duration::from_secs(180);
const LOOKUP_LIMIT: usize = 256 * 1024;

/// What `lookup` learns about a channel.
pub struct Channel {
    pub chatroom: u64,
    pub name: String,
    pub live: bool,
}

/// The channel's chatroom, name and whether it is live.
pub async fn lookup(slug: &str) -> Result<Channel, String> {
    let url = format!(
        "https://kick.com/api/v2/channels/{}",
        net::query_escape(slug)
    );
    let answer = Request::new(url, LOOKUP_LIMIT)
        .header("User-Agent", net::APP)
        .header("Accept", "application/json")
        .send("Kick")
        .await?;
    match answer.status {
        200 => {}
        404 => return Err(format!("Kick has no channel \"{slug}\"")),
        403 | 429 => return Err("Kick refused the lookup for now".to_string()),
        status => return Err(format!("Kick answered {status}")),
    }
    let v =
        json::parse(&answer.text()).map_err(|_| "Kick sent something unreadable".to_string())?;
    let chatroom = v
        .path("chatroom.id")
        .and_then(Value::as_f64)
        .ok_or("Kick didn't say where this channel's chat is")? as u64;
    Ok(Channel {
        chatroom,
        name: v
            .path("user.username")
            .and_then(Value::as_str)
            .unwrap_or(slug)
            .to_string(),
        live: v
            .get("livestream")
            .is_some_and(|l| !matches!(l, Value::Null)),
    })
}

pub(super) async fn read(sink: &Sink) -> Stop {
    let chatroom = match lookup(&sink.channel).await {
        Ok(channel) => channel.chatroom,
        Err(why) => return Stop::Failed(why),
    };
    match follow(sink, chatroom).await {
        Ok(()) => Stop::Failed("Kick closed the chat".to_string()),
        Err(why) => Stop::Failed(why),
    }
}

async fn follow(sink: &Sink, chatroom: u64) -> Result<(), String> {
    let (mut reader, mut writer) =
        net::open_wss(PUSHER, "Origin: https://kick.com\r\n", "Kick").await?;
    loop {
        let message = tokio::time::timeout(QUIET, ws::read_message(&mut reader, "Kick"))
            .await
            .map_err(|_| "Kick's chat went quiet".to_string())??;
        let text = match message {
            ws::Message::Text(text) => text,
            ws::Message::Ping(payload) => {
                ws::write_frame(&mut writer, 10, &payload, "Kick").await?;
                continue;
            }
            ws::Message::Close(_) => return Ok(()),
            ws::Message::Binary(_) => continue,
        };
        let Ok(v) = json::parse(&text) else { continue };
        match v.str_or("event", "") {
            "pusher:connection_established" => {
                let subscribe = format!(
                    r#"{{"event":"pusher:subscribe","data":{{"auth":"","channel":"chatrooms.{chatroom}.v2"}}}}"#
                );
                ws::write_frame(&mut writer, 1, subscribe.as_bytes(), "Kick").await?;
            }
            "pusher_internal:subscription_succeeded" => sink.reading(),
            "pusher:ping" => {
                let pong = r#"{"event":"pusher:pong","data":{}}"#;
                ws::write_frame(&mut writer, 1, pong.as_bytes(), "Kick").await?;
            }
            "pusher:error" => return Err("Kick's chat refused the connection".to_string()),
            "App\\Events\\ChatMessageEvent" => {
                // Pusher sends the event's data as a JSON string.
                let data = v.str_or("data", "");
                if let Some(msg) = json::parse(data).ok().as_ref().and_then(chat_message) {
                    sink.heard(msg);
                }
            }
            _ => {}
        }
    }
}

fn chat_message(d: &Value) -> Option<ChatMessage> {
    if d.str_or("type", "message") != "message" && d.str_or("type", "") != "reply" {
        return None;
    }
    let text = emotes_as_names(d.str_or("content", ""));
    if text.trim().is_empty() {
        return None;
    }
    let sender = d.get("sender")?;
    let badges: Vec<&str> = sender
        .path("identity.badges")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .map(|b| b.str_or("type", ""))
        .collect();
    let has = |name: &str| badges.contains(&name);
    let name = sender.str_or("username", "");
    Some(ChatMessage {
        id: d.str_or("id", "").to_string(),
        user_login: sender.str_or("slug", name).to_lowercase(),
        display_name: name.to_string(),
        text,
        is_broadcaster: has("broadcaster"),
        is_mod: has("moderator"),
        is_vip: has("vip") || has("og"),
        is_sub: has("subscriber") || has("founder"),
        from_shared_chat: false,
    })
}

/// `[emote:37226:KEKW]` as `KEKW`, the way the chat shows it.
fn emotes_as_names(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    let mut rest = content;
    while let Some(at) = rest.find("[emote:") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + "[emote:".len()..];
        match tail.find(']') {
            Some(end) => {
                let inside = &tail[..end];
                out.push_str(inside.split_once(':').map_or(inside, |(_, name)| name));
                rest = &tail[end + 1..];
            }
            None => {
                out.push_str(&rest[at..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Kick chat event as Pusher delivers it, badges and emotes included.
    #[test]
    fn a_kick_message_reads_with_its_badges_and_emotes() {
        let d = json::parse(
            r##"{"id":"9e62","chatroom_id":668,"content":"gg [emote:37226:KEKW] wow","type":"message",
            "sender":{"id":1,"username":"Jolly_Potty","slug":"jolly-potty",
            "identity":{"color":"#B9D6F6","badges":[{"type":"moderator","text":"Moderator"},
            {"type":"subscriber","text":"Subscriber","count":3}]}}}"##,
        )
        .unwrap();
        let msg = chat_message(&d).unwrap();
        assert_eq!(msg.text, "gg KEKW wow");
        assert_eq!(msg.display_name, "Jolly_Potty");
        assert_eq!(msg.user_login, "jolly-potty");
        assert!(msg.is_mod && msg.is_sub && !msg.is_broadcaster);
        assert_eq!(
            emotes_as_names("[emote:1:a][emote:broken"),
            "a[emote:broken"
        );
    }
}
