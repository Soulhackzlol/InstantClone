//! Kick chat, read the way kick.com reads it: no login, through Pusher.
//!
//! The channel page's API gives the chatroom number; Pusher's socket then
//! sends each message as JSON. When Kick's bot protection refuses the
//! lookup, the chat retries later like any other failure.

use super::net::{self, Request};
use super::{Sink, Stop};
use crate::integrations::chat_log::{push_emote, Emote, Removed};
use crate::integrations::twitch::irc::{ChatEvent, ChatMessage};
use crate::integrations::ws;
use crate::json::{self, Value};
use std::time::Duration;
use tokio::io::AsyncWrite;
use tokio::sync::mpsc;

/// kick.com's own Pusher app.
const PUSHER: &str = "wss://ws-us2.pusher.com/app/34bf7a0ff419a2a775b9\
                      ?protocol=7&client=js&version=8.4.0&flash=false";
/// Pusher sends nothing on a quiet channel and asks to be pinged after two
/// minutes of it; a quiet chat is pinged sooner.
const PING_AFTER: Duration = Duration::from_secs(60);
/// How long Pusher has to answer a ping before the link counts as dead.
const PONG_WAIT: Duration = Duration::from_secs(30);
const PING: &str = r#"{"event":"pusher:ping","data":{}}"#;
const LOOKUP_LIMIT: usize = 256 * 1024;

/// What `lookup` learns about a channel.
pub struct Channel {
    pub chatroom: u64,
    /// The channel owner's Kick user: whose 7TV emotes the chat uses.
    pub user_id: u64,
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
        user_id: v
            .get("user_id")
            .or_else(|| v.path("user.id"))
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as u64,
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
    let channel = match lookup(&sink.channel).await {
        Ok(channel) => channel,
        Err(why) => return Stop::Failed(why),
    };
    let room = match channel.user_id {
        0 => String::new(),
        id => format!("kick:{id}"),
    };
    match follow(sink, channel.chatroom, &room).await {
        Ok(()) => Stop::Failed("Kick closed the chat".to_string()),
        Err(why) => Stop::Failed(why),
    }
}

async fn follow(sink: &Sink, chatroom: u64, room: &str) -> Result<(), String> {
    let (mut reader, mut writer) =
        net::open_wss(PUSHER, "Origin: https://kick.com\r\n", "Kick").await?;
    // A task reads, so a ping never cuts a frame in half.
    let (inbox_tx, mut inbox) = mpsc::channel(64);
    let reading = tokio::spawn(async move {
        loop {
            let message = ws::read_message(&mut reader, "Kick").await;
            let lost = message.is_err();
            if inbox_tx.send(message).await.is_err() || lost {
                return;
            }
        }
    });
    let outcome = listen(sink, chatroom, room, &mut writer, &mut inbox).await;
    reading.abort();
    outcome
}

async fn listen(
    sink: &Sink,
    chatroom: u64,
    room: &str,
    writer: &mut (impl AsyncWrite + Unpin),
    inbox: &mut mpsc::Receiver<Result<ws::Message, String>>,
) -> Result<(), String> {
    let mut pinged = false;
    loop {
        let wait = if pinged { PONG_WAIT } else { PING_AFTER };
        let message = match tokio::time::timeout(wait, inbox.recv()).await {
            Ok(message) => message.ok_or("lost Kick's chat")??,
            Err(_) if pinged => return Err("Kick's chat went quiet".to_string()),
            Err(_) => {
                ws::write_frame(writer, 1, PING.as_bytes(), "Kick").await?;
                pinged = true;
                continue;
            }
        };
        pinged = false;
        let text = match message {
            ws::Message::Text(text) => text,
            ws::Message::Ping(payload) => {
                ws::write_frame(writer, 10, &payload, "Kick").await?;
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
                ws::write_frame(writer, 1, subscribe.as_bytes(), "Kick").await?;
            }
            "pusher_internal:subscription_succeeded" => sink.reading(),
            "pusher:ping" => {
                let pong = r#"{"event":"pusher:pong","data":{}}"#;
                ws::write_frame(writer, 1, pong.as_bytes(), "Kick").await?;
            }
            "pusher:error" => return Err("Kick's chat refused the connection".to_string()),
            "App\\Events\\ChatMessageEvent" => {
                // Pusher sends the event's data as a JSON string.
                let data = v.str_or("data", "");
                if let Some(mut msg) = json::parse(data).ok().as_ref().and_then(chat_message) {
                    msg.room = room.to_string();
                    sink.heard(msg).await;
                }
            }
            event => {
                let data = v.str_or("data", "");
                if let Some(what) = removal(event, data) {
                    sink.removed(what).await;
                } else if let Some(msg) = happened(event, data) {
                    sink.happened(msg).await;
                }
            }
        }
    }
}

/// What a moderator took down, if the event says so. Kick documents none
/// of these: the shapes are the ones other chat apps read.
fn removal(event: &str, data: &str) -> Option<Removed> {
    let data = || json::parse(data).ok();
    match event {
        "App\\Events\\MessageDeletedEvent" => {
            // The outer id is the event's own.
            let d = data()?;
            let id = d.path("message.id").and_then(Value::as_str)?;
            Some(Removed::Message(id.to_string()))
        }
        "App\\Events\\UserBannedEvent" => {
            let data = data()?;
            let user = data.get("user")?;
            Some(Removed::From {
                id: user_id(user),
                login: slug_of(user.str_or("username", "")),
            })
        }
        "App\\Events\\ChatroomClearEvent" => Some(Removed::Everything),
        _ => None,
    }
}

/// A sub, gifted subs, a host (Kick's raid) or a redeemed reward. Shapes
/// from other chat apps too. Some of these come without the `App\Events\`
/// in front.
fn happened(event: &str, data: &str) -> Option<ChatMessage> {
    let (who, kind) = match event.rsplit('\\').next()? {
        "SubscriptionEvent" => ("username", "subev"),
        "GiftedSubscriptionsEvent" => ("gifter_username", "gift"),
        "StreamHostEvent" => ("host_username", "raid"),
        "RewardRedeemedEvent" => ("username", "points"),
        _ => return None,
    };
    let d = json::parse(data).ok()?;
    let name = match d.str_or(who, "") {
        "" if kind == "gift" => "Anonymous",
        "" => return None,
        name => name,
    };
    let count = match kind {
        "subev" => d.u64_or("months", 0),
        "raid" => d.u64_or("number_viewers", 0),
        "gift" => d
            .get("gifted_usernames")
            .and_then(Value::as_array)
            .map_or(1, |all| all.len() as u64),
        _ => 0,
    };
    let (text, emotes) = emotes_as_names(d.str_or("user_input", ""));
    Some(ChatMessage {
        user_login: slug_of(name),
        display_name: name.to_string(),
        text,
        emotes,
        event: Some(ChatEvent {
            kind,
            count,
            what: d.str_or("reward_title", "").to_string(),
            ..ChatEvent::default()
        }),
        ..ChatMessage::default()
    })
}

/// A Kick name as its address has it, which is what a message calls its
/// sender's login: Jolly_Potty is jolly-potty.
fn slug_of(name: &str) -> String {
    name.to_lowercase().replace('_', "-")
}

/// Kick's id for a user, a number, as text; empty when it isn't there.
fn user_id(user: &Value) -> String {
    match user.u64_or("id", 0) {
        0 => String::new(),
        id => id.to_string(),
    }
}

fn chat_message(d: &Value) -> Option<ChatMessage> {
    if d.str_or("type", "message") != "message" && d.str_or("type", "") != "reply" {
        return None;
    }
    let (text, emotes) = emotes_as_names(d.str_or("content", ""));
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
        user_id: user_id(sender),
        user_login: sender.str_or("slug", name).to_lowercase(),
        display_name: name.to_string(),
        text,
        is_broadcaster: has("broadcaster"),
        is_mod: has("moderator"),
        is_vip: has("vip") || has("og"),
        is_sub: has("subscriber") || has("founder"),
        emotes,
        color: sender
            .path("identity.color")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        reply_to: d
            .path("metadata.original_sender.username")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        is_bot: has("bot"),
        ..ChatMessage::default()
    })
}

/// `[emote:37226:KEKW]` as `KEKW`, the way the chat shows it, with its
/// picture. An emote touching a word gets a space, so it stays a word.
fn emotes_as_names(content: &str) -> (String, Vec<Emote>) {
    let mut out = String::with_capacity(content.len());
    let mut emotes = Vec::new();
    let mut rest = content;
    while let Some(at) = rest.find("[emote:") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + "[emote:".len()..];
        match tail.find(']') {
            Some(end) => {
                let inside = &tail[..end];
                let (id, name) = inside.split_once(':').unwrap_or(("", inside));
                if out.chars().last().is_some_and(|c| !c.is_whitespace()) {
                    out.push(' ');
                }
                out.push_str(name);
                rest = &tail[end + 1..];
                if rest.chars().next().is_some_and(|c| !c.is_whitespace()) {
                    out.push(' ');
                }
                if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
                    let url = format!("https://files.kick.com/emotes/{id}/fullsize");
                    push_emote(&mut emotes, Emote::new(name, url));
                }
            }
            None => {
                out.push_str(&rest[at..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    (out, emotes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quiet chat is pinged, a pong keeps it, and silence after a ping
    /// ends it.
    #[tokio::test(start_paused = true)]
    async fn a_quiet_chat_is_pinged_before_it_counts_as_lost() {
        let (out, _heard) = mpsc::channel(4);
        let sink = Sink {
            key: "kick:quiet".into(),
            platform: "kick",
            channel: "quiet".into(),
            policy: None,
            hub: std::sync::Arc::new(super::super::Hub::default()),
            out,
        };
        let (tx, mut inbox) = mpsc::channel(4);
        let pong = r#"{"event":"pusher:pong","data":{}}"#;
        tx.send(Ok(ws::Message::Text(pong.to_string())))
            .await
            .unwrap();
        let mut sent = Vec::new();
        let started = tokio::time::Instant::now();
        let outcome = listen(&sink, 1, "", &mut sent, &mut inbox).await;
        assert_eq!(outcome, Err("Kick's chat went quiet".to_string()));
        assert_eq!(started.elapsed(), PING_AFTER + PONG_WAIT);
        // One ping: a short masked frame is 2 header bytes and a 4-byte mask.
        assert_eq!(sent.len(), 2 + 4 + PING.len());
        drop(tx);
    }

    #[test]
    fn a_kick_removal_says_what_was_taken_down() {
        let deleted = r#"{"id":"event-1","message":{"id":"9e62"}}"#;
        let banned = r#"{"id":"event-2","user":{"id":77,"username":"Bo"},"banned_by":{"id":0},"permanent":true}"#;
        assert_eq!(
            removal("App\\Events\\MessageDeletedEvent", deleted),
            Some(Removed::Message("9e62".into()))
        );
        assert_eq!(
            removal("App\\Events\\UserBannedEvent", banned),
            Some(Removed::From {
                id: "77".into(),
                login: "bo".into()
            })
        );
        assert_eq!(
            removal("App\\Events\\ChatroomClearEvent", "{}"),
            Some(Removed::Everything)
        );
        assert_eq!(removal("App\\Events\\UserBannedEvent", "{}"), None);
        assert_eq!(removal("App\\Events\\PollUpdateEvent", deleted), None);
    }

    /// A Kick chat event as Pusher delivers it, badges and emotes included.
    #[test]
    fn a_kick_message_reads_with_its_badges_and_emotes() {
        let d = json::parse(
            r##"{"id":"9e62","chatroom_id":668,"content":"gg [emote:37226:KEKW] wow","type":"reply",
            "metadata":{"original_sender":{"id":2,"username":"Bo"}},
            "sender":{"id":1,"username":"Jolly_Potty","slug":"jolly-potty",
            "identity":{"color":"#B9D6F6","badges":[{"type":"moderator","text":"Moderator"},
            {"type":"subscriber","text":"Subscriber","count":3}]}}}"##,
        )
        .unwrap();
        let msg = chat_message(&d).unwrap();
        assert_eq!(msg.text, "gg KEKW wow");
        assert_eq!(msg.emotes[0].name, "KEKW");
        assert_eq!(
            msg.emotes[0].url,
            "https://files.kick.com/emotes/37226/fullsize"
        );
        assert_eq!(msg.display_name, "Jolly_Potty");
        assert_eq!(msg.user_login, "jolly-potty");
        assert_eq!(msg.user_id, "1");
        assert!(msg.is_mod && msg.is_sub && !msg.is_broadcaster);
        assert_eq!(
            (msg.color.as_str(), msg.reply_to.as_str()),
            ("#B9D6F6", "Bo")
        );
        assert_eq!(
            emotes_as_names("[emote:1:a][emote:broken").0,
            "a [emote:broken"
        );
        let (text, emotes) = emotes_as_names("hi[emote:1:a][emote:2:b]!");
        assert_eq!(text, "hi a b !", "emotes that touch stay words");
        assert_eq!(emotes.len(), 2);
    }

    #[test]
    fn subs_gifts_hosts_and_rewards_become_events() {
        let read = |event: &str, data: &str| {
            let msg = happened(event, data)?;
            let event = msg.event.unwrap();
            Some((
                event.kind,
                event.count,
                event.what,
                msg.display_name,
                msg.text,
            ))
        };
        let was = |kind, count, what: &str, user: &str, text: &str| {
            Some((
                kind,
                count,
                what.to_string(),
                user.to_string(),
                text.to_string(),
            ))
        };
        assert_eq!(
            read(
                "App\\Events\\SubscriptionEvent",
                r#"{"username":"Ana","months":3}"#
            ),
            was("subev", 3, "", "Ana", "")
        );
        let gifts = r#"{"gifted_usernames":["a","b"],"gifter_username":"Bo"}"#;
        assert_eq!(
            read("GiftedSubscriptionsEvent", gifts),
            was("gift", 2, "", "Bo", "")
        );
        let host = r#"{"host_username":"Cy","number_viewers":42}"#;
        assert_eq!(
            read("App\\Events\\StreamHostEvent", host),
            was("raid", 42, "", "Cy", "")
        );
        let reward = r#"{"reward_title":"Hydrate","username":"Di","user_input":"now"}"#;
        assert_eq!(
            read("RewardRedeemedEvent", reward),
            was("points", 0, "Hydrate", "Di", "now")
        );
        assert_eq!(read("App\\Events\\PollUpdateEvent", "{}"), None);
        assert_eq!(read("RewardRedeemedEvent", "not json"), None);
    }
}
