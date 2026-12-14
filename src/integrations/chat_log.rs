//! The last lines of chat, as the phone deck's Chat panel shows them:
//! who said what, on which platform, newest last.
//!
//! Kept in memory for this run of the app. Every chat InstantClone reads
//! adds to it, so one panel shows them all.

use super::alerts::one_line;
use crate::json::{self, Value};
use crate::sync::Mutex;
use std::collections::VecDeque;

/// Lines kept: the newest this many.
const KEEP: usize = 100;
const MAX_TEXT: usize = 500;
const MAX_NAME: usize = 40;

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
}

#[derive(Default)]
pub struct ChatLog {
    inner: Mutex<Inner>,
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
        let mut inner = self.inner.lock();
        inner.last_id += 1;
        let id = inner.last_id;
        if inner.lines.len() >= KEEP {
            inner.lines.pop_front();
        }
        inner.lines.push_back((id, at_ms, line));
    }

    /// The newest `limit` lines, oldest first.
    pub fn to_json(&self, limit: usize) -> Value {
        self.to_json_after(0, limit)
    }

    /// The newest `limit` lines after the line `after` (an id), oldest
    /// first: what a page that already shows up to `after` is missing.
    pub fn to_json_after(&self, after: u64, limit: usize) -> Value {
        let inner = self.inner.lock();
        let newer = inner.lines.iter().filter(|(id, _, _)| *id > after);
        let skip = newer.clone().count().saturating_sub(limit);
        let lines = newer.skip(skip).map(|(id, at_ms, line)| {
            json::obj([
                ("id", Value::Num(*id as f64)),
                ("at_ms", Value::Num(*at_ms as f64)),
                ("platform", json::str(line.platform)),
                ("via", json::str(&line.via)),
                ("user", json::str(&line.user)),
                ("role", json::str(line.role)),
                ("text", json::str(&line.text)),
            ])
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
        }
    }

    #[test]
    fn the_newest_lines_are_kept_in_order_on_one_line_each() {
        let log = ChatLog::default();
        log.add(line("Nat", "hello\nthere"), 5);
        log.add(line("Sam", "hi"), 6);
        let two = log.to_json(10);
        let lines = two.as_array().unwrap();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].str_or("text", ""), "hello there");
        assert_eq!(lines[1].str_or("user", ""), "Sam");
        let newest = log.to_json(1);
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
        let all = log.to_json(KEEP * 2);
        let all = all.as_array().unwrap();
        assert_eq!(all.len(), KEEP);
        assert_eq!(all[0].str_or("text", ""), "0", "the oldest went");
    }
}
