//! The last lines of chat, as the phone deck's Chat panel shows them:
//! who said what, on which platform, newest last.
//!
//! Kept in memory for this run of the app. Every chat InstantClone reads
//! adds to it, so one panel shows them all.

use super::alerts::one_line;
use crate::json::{self, Value};
use crate::sync::Mutex;
use std::collections::VecDeque;
use tokio::sync::watch;

/// Lines kept: the newest this many.
const KEEP: usize = 100;
const MAX_TEXT: usize = 500;
const MAX_NAME: usize = 40;
/// Emotes a line keeps pictures for; past them, the names show as words.
const MAX_EMOTES: usize = 20;
const MAX_EMOTE_NAME: usize = 64;
/// Where emote pictures may come from: each platform's own image servers.
/// Pages that show chat allow exactly these (see their security policy).
pub const EMOTE_HOSTS: [&str; 7] = [
    "static-cdn.jtvnw.net",
    "files.kick.com",
    "yt3.ggpht.com",
    "yt4.ggpht.com",
    "cdn.7tv.app",
    "cdn.betterttv.net",
    "cdn.frankerfacez.com",
];

/// An emote: the word in a line's text that stands for it, and its
/// picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Emote {
    pub name: String,
    pub url: String,
}

impl Emote {
    /// An emote, if its name is one word and its picture is on one of the
    /// platforms' image servers.
    pub fn new(name: &str, url: String) -> Option<Emote> {
        let name_ok = !name.is_empty()
            && name.chars().count() <= MAX_EMOTE_NAME
            && !name.chars().any(char::is_whitespace);
        let host = url.strip_prefix("https://")?.split('/').next()?;
        (name_ok && EMOTE_HOSTS.contains(&host)).then(|| Emote {
            name: name.to_string(),
            url,
        })
    }
}

/// Add an emote unless its name is in already, up to the most a line keeps.
pub fn push_emote(emotes: &mut Vec<Emote>, emote: Option<Emote>) {
    let Some(emote) = emote else { return };
    if emotes.len() < MAX_EMOTES && !emotes.iter().any(|e| e.name == emote.name) {
        emotes.push(emote);
    }
}

/// One chat message, as a panel shows it.
pub struct Line {
    /// `twitch`, `kick`, `youtube` or `tiktok`.
    pub platform: &'static str,
    /// The channel of an extra chat (someone else's); empty for the
    /// streamer's own.
    pub via: String,
    pub user: String,
    /// The highest role the sender has: `broadcaster`, `mod`, `vip`,
    /// `sub` or empty.
    pub role: &'static str,
    pub text: String,
    pub emotes: Vec<Emote>,
}

#[derive(Default)]
pub struct ChatLog {
    inner: Mutex<Inner>,
    /// The newest line's id: feeds wait on it, so a line goes out the
    /// moment it is heard and a quiet chat costs nothing.
    newest: watch::Sender<u64>,
}

#[derive(Default)]
struct Inner {
    last_id: u64,
    lines: VecDeque<(u64, u64, Line)>,
}

impl ChatLog {
    /// Add a message heard at `at_ms` (Unix ms).
    pub fn add(&self, line: Line, at_ms: u64) {
        let line = Line {
            user: one_line(&line.user, MAX_NAME),
            via: one_line(&line.via, MAX_NAME),
            text: one_line(&line.text, MAX_TEXT),
            ..line
        };
        let id = {
            let mut inner = self.inner.lock();
            inner.last_id += 1;
            let id = inner.last_id;
            if inner.lines.len() >= KEEP {
                inner.lines.pop_front();
            }
            inner.lines.push_back((id, at_ms, line));
            id
        };
        self.newest.send_replace(id);
    }

    /// The newest line's id, 0 before the first.
    pub fn newest_id(&self) -> u64 {
        *self.newest.borrow()
    }

    /// Wakes when a line is added: `changed().await` on it.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.newest.subscribe()
    }

    /// The newest `limit` lines after the line `after` (an id), oldest
    /// first: what a page that already shows up to `after` is missing.
    pub fn to_json_after(&self, after: u64, limit: usize) -> Value {
        let inner = self.inner.lock();
        let newer = inner.lines.iter().filter(|(id, _, _)| *id > after);
        let skip = newer.clone().count().saturating_sub(limit);
        let lines = newer.skip(skip).map(|(id, at_ms, line)| {
            let mut fields = vec![
                ("id".to_string(), Value::Num(*id as f64)),
                ("at_ms".to_string(), Value::Num(*at_ms as f64)),
                ("platform".to_string(), json::str(line.platform)),
                ("via".to_string(), json::str(&line.via)),
                ("user".to_string(), json::str(&line.user)),
                ("role".to_string(), json::str(line.role)),
                ("text".to_string(), json::str(&line.text)),
            ];
            // Most lines have none: they carry no empty list.
            if !line.emotes.is_empty() {
                let emotes = line
                    .emotes
                    .iter()
                    .map(|e| Value::Arr(vec![json::str(&e.name), json::str(&e.url)]));
                fields.push(("emotes".to_string(), Value::Arr(emotes.collect())));
            }
            Value::Obj(fields)
        });
        Value::Arr(lines.collect())
    }
}

/// A platform's name as people write it.
pub fn platform_name(platform: &str) -> &str {
    match platform {
        "twitch" => "Twitch",
        "kick" => "Kick",
        "youtube" => "YouTube",
        "tiktok" => "TikTok",
        other => other,
    }
}

/// The highest role a Twitch sender has, for the badge a panel shows.
pub fn twitch_role(msg: &super::twitch::irc::ChatMessage) -> &'static str {
    if msg.is_broadcaster {
        "broadcaster"
    } else if msg.is_mod {
        "mod"
    } else if msg.is_vip {
        "vip"
    } else if msg.is_sub {
        "sub"
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(user: &str, text: &str) -> Line {
        Line {
            platform: "twitch",
            via: String::new(),
            user: user.to_string(),
            role: "",
            text: text.to_string(),
            emotes: Vec::new(),
        }
    }

    #[test]
    fn the_newest_lines_are_kept_in_order_on_one_line_each() {
        let log = ChatLog::default();
        log.add(line("Nat", "hello\nthere"), 5);
        log.add(line("Sam", "hi"), 6);
        let two = log.to_json_after(0, 10);
        let lines = two.as_array().unwrap();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].str_or("text", ""), "hello there");
        assert_eq!(lines[1].str_or("user", ""), "Sam");
        let newest = log.to_json_after(0, 1);
        assert_eq!(newest.as_array().unwrap()[0].str_or("user", ""), "Sam");
        let after_first = log.to_json_after(1, 10);
        assert_eq!(
            after_first.as_array().unwrap().len(),
            1,
            "only what came after"
        );
        for n in 0..KEEP {
            log.add(line("x", &n.to_string()), 7);
        }
        let all = log.to_json_after(0, KEEP * 2);
        let all = all.as_array().unwrap();
        assert_eq!(all.len(), KEEP);
        assert_eq!(all[0].str_or("text", ""), "0", "the oldest went");
        assert_eq!(log.newest_id(), KEEP as u64 + 2);
    }

    #[test]
    fn emotes_come_only_from_the_platforms_image_servers() {
        let twitch = "https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/2.0";
        assert!(Emote::new("Kappa", twitch.to_string()).is_some());
        assert!(Emote::new("Kappa", "http://static-cdn.jtvnw.net/x".into()).is_none());
        assert!(Emote::new("Kappa", "https://evil.example/x.png".into()).is_none());
        assert!(Emote::new(
            "Kappa",
            "https://static-cdn.jtvnw.net.evil.example/x".into()
        )
        .is_none());
        assert!(Emote::new("two words", twitch.to_string()).is_none());
        assert!(Emote::new("", twitch.to_string()).is_none());
    }

    #[test]
    fn a_line_lists_each_emote_once_and_only_when_it_has_some() {
        let log = ChatLog::default();
        log.add(line("Nat", "hi"), 1);
        let mut with = line("Sam", "Kappa Kappa");
        let url = "https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/2.0";
        push_emote(&mut with.emotes, Emote::new("Kappa", url.to_string()));
        push_emote(&mut with.emotes, Emote::new("Kappa", url.to_string()));
        log.add(with, 2);
        let json = log.to_json_after(0, 10).to_json();
        assert_eq!(json.matches("\"emotes\"").count(), 1, "{json}");
        assert_eq!(json.matches("[\"Kappa\",").count(), 1, "{json}");
    }
}
