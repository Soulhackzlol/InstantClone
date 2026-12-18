//! YouTube live chat, read the way youtube.com's chat popout reads it: no
//! key, no login.
//!
//! The channel's `/live` page names the live video; the video's chat page
//! gives the key and the first "continuation"; each poll of
//! `get_live_chat` then returns the new messages and the next one.

use super::net::{self, Request};
use super::{Sink, Stop};
use crate::integrations::chat_log::{push_emote, Emote};
use crate::integrations::twitch::irc::ChatMessage;
use crate::json::{self, Value};
use std::time::Duration;

/// The consent cookie that skips the EU cookie wall.
const CONSENT: &str = "SOCS=CAI; CONSENT=YES+";
/// The `/live` page is over a megabyte; what it needs is near its middle.
const PAGE_LIMIT: usize = 3 * 1024 * 1024;
const CHAT_PAGE_LIMIT: usize = 1024 * 1024;
const POLL_LIMIT: usize = 2 * 1024 * 1024;
const FASTEST_POLL: Duration = Duration::from_secs(1);
/// YouTube says to wait up to 10 s; chat reads better sooner.
const SLOWEST_POLL: Duration = Duration::from_secs(3);
/// Polls that may fail in a row before the chat starts over.
const MAX_FAILED_POLLS: u32 = 3;

/// What `lookup` learns about a channel.
pub struct Channel {
    pub title: String,
    /// The live video, when there is one.
    pub video: Option<String>,
}

/// The channel's name and its live video, if it is live.
pub async fn lookup(channel: &str) -> Result<Channel, String> {
    let url = if channel.starts_with("UC") && channel.len() == 24 {
        format!("https://www.youtube.com/channel/{channel}/live")
    } else {
        format!("https://www.youtube.com/@{channel}/live")
    };
    let mut request = Request::new(url, PAGE_LIMIT)
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Cookie", CONSENT);
    request.enough = Some(holds_live_flag);
    let answer = request.send("YouTube").await?;
    match answer.status {
        200 => {}
        404 => return Err(format!("YouTube has no channel \"{channel}\"")),
        status => return Err(format!("YouTube answered {status}")),
    }
    let page = answer.text();
    let title = net::between(&page, "<meta property=\"og:title\" content=\"", "\"")
        .or_else(|| net::between(&page, "<title>", "</title>"))
        .unwrap_or(channel)
        .trim_end_matches(" - YouTube")
        .to_string();
    let live = net::between(&page, "\"isLiveNow\":", ",").is_some_and(|v| v.starts_with("true"));
    let video = net::between(
        &page,
        "<link rel=\"canonical\" href=\"https://www.youtube.com/watch?v=",
        "\"",
    )
    .filter(|_| live)
    .map(str::to_string);
    Ok(Channel {
        title: html_unescape(&title),
        video,
    })
}

/// Whether the page read so far says if the video is live. Only the end
/// is searched: the start was searched on earlier calls.
fn holds_live_flag(body: &[u8]) -> bool {
    let tail = &body[body.len().saturating_sub(32 * 1024)..];
    // With its value ("false," is 6 bytes): a read can end right after it.
    tail.windows(18).any(|w| w.starts_with(b"\"isLiveNow\":"))
}

pub(super) async fn read(sink: &Sink) -> Stop {
    let video = match lookup(&sink.channel).await {
        Ok(Channel {
            video: Some(video), ..
        }) => video,
        Ok(_) => return Stop::Offline,
        Err(why) => return Stop::Failed(why),
    };
    match follow(sink, &video).await {
        Ok(()) => Stop::Offline,
        Err(why) => Stop::Failed(why),
    }
}

/// The chat page's key, client version and first continuation.
struct Start {
    key: String,
    version: String,
    continuation: String,
}

async fn start(video: &str) -> Result<Start, String> {
    let url = format!("https://www.youtube.com/live_chat?is_popout=1&v={video}");
    let answer = Request::new(url, CHAT_PAGE_LIMIT)
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Cookie", CONSENT)
        .send("YouTube")
        .await?;
    let page = answer.text();
    let key = net::between(&page, "\"INNERTUBE_API_KEY\":\"", "\"");
    let version = net::between(&page, "\"INNERTUBE_CONTEXT_CLIENT_VERSION\":\"", "\"");
    let (Some(key), Some(version)) = (key, version) else {
        return Err("YouTube's chat page changed; InstantClone needs an update".to_string());
    };
    let continuation = every_chat(&page)
        .or_else(|| net::between(&page, "\"continuation\":\"", "\""))
        .ok_or("this live video has no chat")?;
    Ok(Start {
        key: key.to_string(),
        version: version.to_string(),
        continuation: continuation.to_string(),
    })
}

/// The "Live chat" view (every message), second in the chat's menu after
/// "Top chat" (some held back).
fn every_chat(page: &str) -> Option<&str> {
    let menu = &page[page.find("\"sortFilterSubMenuRenderer\"")?..];
    let marker = "\"reloadContinuationData\":{\"continuation\":\"";
    let second = menu.match_indices(marker).nth(1)?.0 + marker.len();
    menu[second..].split('"').next()
}

async fn follow(sink: &Sink, video: &str) -> Result<(), String> {
    let start = start(video).await?;
    let url = format!(
        "https://www.youtube.com/youtubei/v1/live_chat/get_live_chat?key={}&prettyPrint=false",
        start.key
    );
    let mut continuation = start.continuation;
    let mut first = true;
    let mut failed = 0;
    loop {
        let body = json::obj([
            (
                "context",
                json::obj([(
                    "client",
                    json::obj([
                        ("clientName", json::str("WEB")),
                        ("clientVersion", json::str(&start.version)),
                        ("hl", json::str("en")),
                        ("gl", json::str("US")),
                    ]),
                )]),
            ),
            ("continuation", json::str(&continuation)),
        ]);
        let mut request = Request::new(url.clone(), POLL_LIMIT);
        request.body = Some(body.to_json());
        let answer = match request.send("YouTube").await {
            Ok(answer) if answer.status == 200 => answer,
            // A hiccup, refused or lost, gets the same few tries.
            outcome => {
                failed += 1;
                if failed >= MAX_FAILED_POLLS {
                    return Err(outcome
                        .map(|answer| format!("YouTube's chat answered {}", answer.status))
                        .unwrap_or_else(|why| why));
                }
                tokio::time::sleep(SLOWEST_POLL).await;
                continue;
            }
        };
        failed = 0;
        let v = json::parse(&answer.text())
            .map_err(|_| "YouTube sent something unreadable".to_string())?;
        let Some(chat) = v.path("continuationContents.liveChatContinuation") else {
            // No chat to continue: the stream ended.
            return Ok(());
        };
        if first {
            sink.reading();
        } else {
            messages(chat).into_iter().for_each(|m| sink.heard(m));
        }
        // The first answer is the chat's recent past, already read before
        // InstantClone joined: it is shown nowhere and runs nothing.
        first = false;
        let Some((next, wait)) = next_poll(chat) else {
            return Ok(());
        };
        continuation = next;
        tokio::time::sleep(wait).await;
    }
}

/// The next continuation and how long to wait before asking with it.
fn next_poll(chat: &Value) -> Option<(String, Duration)> {
    let first = chat.get("continuations")?.as_array()?.first()?;
    let data = [
        "invalidationContinuationData",
        "timedContinuationData",
        "reloadContinuationData",
    ]
    .iter()
    .find_map(|k| first.get(k))?;
    let next = data.str_or("continuation", "").to_string();
    let wait = Duration::from_millis(
        data.get("timeoutMs")
            .and_then(Value::as_f64)
            .unwrap_or(2000.0) as u64,
    );
    (!next.is_empty()).then_some((next, wait.clamp(FASTEST_POLL, SLOWEST_POLL)))
}

fn messages(chat: &Value) -> Vec<ChatMessage> {
    chat.get("actions")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|a| a.path("addChatItemAction.item"))
        .filter_map(|item| {
            item.get("liveChatTextMessageRenderer")
                .or_else(|| item.get("liveChatPaidMessageRenderer"))
        })
        .filter_map(chat_message)
        .collect()
}

fn chat_message(m: &Value) -> Option<ChatMessage> {
    let mut emotes = Vec::new();
    let text: String = m
        .path("message.runs")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .map(|run| match run.get("emoji") {
            Some(emoji) => emoji_text(emoji, &mut emotes),
            None => run.str_or("text", "").to_string(),
        })
        .collect();
    if text.trim().is_empty() {
        return None;
    }
    let name = m
        .path("authorName.simpleText")
        .and_then(Value::as_str)
        .unwrap_or("");
    let badges = m
        .get("authorBadges")
        .and_then(Value::as_array)
        .unwrap_or(&[]);
    let icon = |kind: &str| {
        badges.iter().any(|b| {
            b.path("liveChatAuthorBadgeRenderer.icon.iconType")
                .and_then(Value::as_str)
                == Some(kind)
        })
    };
    // A member's badge is the channel's own picture, not an icon.
    let member = badges.iter().any(|b| {
        b.path("liveChatAuthorBadgeRenderer.customThumbnail")
            .is_some()
    });
    let display = name.trim_start_matches('@');
    Some(ChatMessage {
        id: m.str_or("id", "").to_string(),
        user_login: display.to_lowercase(),
        display_name: display.to_string(),
        text,
        is_broadcaster: icon("OWNER"),
        is_mod: icon("MODERATOR"),
        is_vip: false,
        is_sub: member,
        from_shared_chat: false,
        emotes,
        room: String::new(),
    })
}

/// An emoji run as text: a standard emoji is its own character, and a
/// channel's emoji is its `:name:`, with its picture.
fn emoji_text(emoji: &Value, emotes: &mut Vec<Emote>) -> String {
    let id = emoji.str_or("emojiId", "");
    let shortcut = emoji
        .path("shortcuts")
        .and_then(Value::as_array)
        .and_then(|s| s.first())
        .and_then(Value::as_str)
        .unwrap_or("");
    let custom = emoji.get("isCustomEmoji").and_then(Value::as_bool) == Some(true);
    if !custom {
        // Standard emoji carry the emoji itself as their id.
        return if id.is_ascii() { shortcut } else { id }.to_string();
    }
    let picture = emoji
        .path("image.thumbnails")
        .and_then(Value::as_array)
        .and_then(|t| t.last())
        .map(|t| t.str_or("url", "").to_string());
    if let Some(url) = picture {
        push_emote(emotes, Emote::new(shortcut, url));
    }
    shortcut.to_string()
}

/// The few entities a channel name shows up with in a page's head.
fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A poll's answer: its messages with emoji and badges, and the next
    /// continuation with a sane wait.
    #[test]
    fn a_poll_reads_into_messages_and_the_next_poll() {
        let v = json::parse(
            r#"{"continuations":[{"invalidationContinuationData":{"continuation":"NEXT","timeoutMs":10000}}],
            "actions":[{"addChatItemAction":{"item":{"liveChatTextMessageRenderer":{"id":"a1",
              "message":{"runs":[{"text":"hi "},{"emoji":{"emojiId":"x","shortcuts":[":wave:"]}}]},
              "authorName":{"simpleText":"@Miss_JMx"},
              "authorBadges":[{"liveChatAuthorBadgeRenderer":{"icon":{"iconType":"MODERATOR"}}},
                              {"liveChatAuthorBadgeRenderer":{"customThumbnail":{},"tooltip":"Member (2 months)"}}]}}}},
              {"addChatItemAction":{"item":{"liveChatViewerEngagementMessageRenderer":{}}}},
              {"markChatItemAsDeletedAction":{}}]}"#,
        )
        .unwrap();
        let msgs = messages(&v);
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].text, "hi :wave:");
        assert_eq!(msgs[0].display_name, "Miss_JMx");
        assert_eq!(msgs[0].user_login, "miss_jmx");
        assert!(msgs[0].is_mod && msgs[0].is_sub && !msgs[0].is_broadcaster);
        assert_eq!(next_poll(&v), Some(("NEXT".to_string(), SLOWEST_POLL)));
    }

    /// A standard emoji reads as itself; a channel's emoji as its name,
    /// with its picture.
    #[test]
    fn emoji_read_as_characters_or_pictures() {
        let v = json::parse(
            r#"{"id":"a2","authorName":{"simpleText":"Ana"},"message":{"runs":[
              {"emoji":{"emojiId":"👋","shortcuts":[":waving_hand:"]}},
              {"text":" hi "},
              {"emoji":{"emojiId":"UC1/abc","shortcuts":[":yt:"],"isCustomEmoji":true,
                "image":{"thumbnails":[{"url":"https://yt3.ggpht.com/a=w24-h24"},{"url":"https://yt3.ggpht.com/a=w48-h48"}]}}}]}}"#,
        )
        .unwrap();
        let msg = chat_message(&v).unwrap();
        assert_eq!(msg.text, "\u{1F44B} hi :yt:");
        assert_eq!(msg.emotes.len(), 1);
        assert_eq!(msg.emotes[0].name, ":yt:");
        assert_eq!(msg.emotes[0].url, "https://yt3.ggpht.com/a=w48-h48");
    }

    /// The chat page's menu: "Top chat" first, "Live chat" (all) second.
    #[test]
    fn the_every_message_view_is_picked() {
        let page = r#"x"continuation":"TOP0" "sortFilterSubMenuRenderer":{"subMenuItems":[
            {"title":"Top chat","continuation":{"reloadContinuationData":{"continuation":"TOP"}}},
            {"title":"Live chat","continuation":{"reloadContinuationData":{"continuation":"ALL"}}}]}"#;
        assert_eq!(every_chat(page), Some("ALL"));
        assert_eq!(every_chat("no menu"), None);
        assert!(holds_live_flag(b"...\"isLiveNow\":true,\"x\":1"));
        assert!(
            !holds_live_flag(b"...\"isLiveNow\":"),
            "its value is still on the way"
        );
        assert_eq!(html_unescape("Tom &amp; Jerry"), "Tom & Jerry");
    }
}
