//! Which chats to read, as the Chats dialog saves them in
//! `Settings::chats`:
//!
//! ```json
//! {"v":1, "kick":"name", "youtube":"handle", "tiktok":"name", "tiktok_on":false,
//!  "via":[{"platform":"kick","channel":"name"}],
//!  "extra":[{"platform":"twitch","channel":"name","when":"live|always",
//!            "who":"off|mods|everyone|people","people":["a"],"commands":["!hug"]}]}
//! ```
//!
//! `kick`, `youtube` and `tiktok` are the streamer's own channels; `via`
//! the channels a Restream or custom destination reaches. Saving is
//! strict (a bad channel is an error the dialog shows); loading keeps what
//! is valid.

use super::super::twitch::irc::ChatMessage;
use super::{Live, Source};
use crate::json::{self, Value};

pub const PLATFORMS: [&str; 4] = ["twitch", "kick", "youtube", "tiktok"];
const MAX_VIA: usize = 10;
const MAX_EXTRA: usize = 10;
const MAX_PEOPLE: usize = 50;
const MAX_COMMANDS: usize = 30;
const MAX_COMMAND_LEN: usize = 32;

/// One channel's chat on one platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chat {
    pub platform: &'static str,
    /// As `clean_channel` keeps it: lower case, no `@`.
    pub channel: String,
}

impl Chat {
    /// `platform:channel`: how the dialog and the status name this chat.
    pub fn key(&self) -> String {
        format!("{}:{}", self.platform, self.channel)
    }

    fn to_json(&self) -> Value {
        json::obj([
            ("platform", json::str(self.platform)),
            ("channel", json::str(&self.channel)),
        ])
    }
}

/// Who may run chat commands from an extra chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Off,
    Mods,
    Everyone,
    People,
}

const WHO: [(&str, Who); 4] = [
    ("off", Who::Off),
    ("mods", Who::Mods),
    ("everyone", Who::Everyone),
    ("people", Who::People),
];

/// What an extra chat lets its viewers do here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    pub who: Who,
    /// Logins, lower case, for `Who::People`.
    pub people: Vec<String>,
    /// The commands they may use, lower case with the `!`. Empty: all.
    pub commands: Vec<String>,
}

impl Policy {
    /// Whether `msg`, which starts with `command`, may run it.
    pub fn allows(&self, msg: &ChatMessage, command: &str) -> bool {
        let who = match self.who {
            Who::Off => false,
            Who::Mods => msg.is_mod || msg.is_broadcaster,
            Who::Everyone => true,
            Who::People => self
                .people
                .iter()
                .any(|p| p.eq_ignore_ascii_case(&msg.user_login)),
        };
        who && (self.commands.is_empty() || self.commands.iter().any(|c| c == command))
    }
}

/// A chat added by hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extra {
    pub chat: Chat,
    /// Read it even while the streamer isn't live.
    pub always: bool,
    pub policy: Policy,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub kick: String,
    pub youtube: String,
    pub tiktok: String,
    /// TikTok is read through an unofficial service: only when asked.
    pub tiktok_on: bool,
    pub via: Vec<Chat>,
    pub extra: Vec<Extra>,
}

impl Config {
    /// What the settings hold; anything unreadable is left out.
    pub fn parse(text: &str) -> Config {
        if text.trim().is_empty() {
            return Config::default();
        }
        json::parse(text)
            .ok()
            .map(|v| from_json(&v, false).unwrap_or_default())
            .unwrap_or_default()
    }

    /// Nothing to read.
    pub fn is_empty(&self) -> bool {
        self.own().is_empty() && self.via.is_empty() && self.extra.is_empty()
    }

    /// The streamer's own chats, besides Twitch's.
    pub fn own(&self) -> Vec<Chat> {
        let mut own = Vec::new();
        let mut add = |platform: &'static str, channel: &str| {
            if !channel.is_empty() {
                own.push(Chat {
                    platform,
                    channel: channel.to_string(),
                });
            }
        };
        add("kick", &self.kick);
        add("youtube", &self.youtube);
        if self.tiktok_on {
            add("tiktok", &self.tiktok);
        }
        own
    }

    /// The chats to read now, each once.
    /// `streamed` are the Twitch channels streamed to besides the
    /// logged-in one: the streamer's own chats too.
    pub(super) fn wanted(&self, live: &Live, streamed: Vec<Chat>) -> Vec<Source> {
        let own = self.own().into_iter().filter(|c| match c.platform {
            "tiktok" => live.is("any"),
            platform => live.is(platform),
        });
        let via = self.via.iter().filter(|_| live.is("via")).cloned();
        let mut wanted: Vec<Source> = streamed
            .into_iter()
            .chain(own)
            .chain(via)
            .map(|chat| Source { chat, policy: None })
            .collect();
        for extra in &self.extra {
            if extra.always || live.is("any") {
                wanted.push(Source {
                    chat: extra.chat.clone(),
                    policy: Some(extra.policy.clone()),
                });
            }
        }
        let mut seen = Vec::new();
        wanted.retain(|s| {
            let fresh = !seen.contains(&s.chat.key());
            seen.push(s.chat.key());
            fresh
        });
        wanted
    }

    pub fn to_json(&self) -> Value {
        let extra = self.extra.iter().map(|x| {
            let who = WHO
                .iter()
                .find(|(_, w)| *w == x.policy.who)
                .map_or("off", |(n, _)| n);
            json::obj([
                ("platform", json::str(x.chat.platform)),
                ("channel", json::str(&x.chat.channel)),
                ("when", json::str(if x.always { "always" } else { "live" })),
                ("who", json::str(who)),
                (
                    "people",
                    Value::Arr(x.policy.people.iter().map(json::str).collect()),
                ),
                (
                    "commands",
                    Value::Arr(x.policy.commands.iter().map(json::str).collect()),
                ),
            ])
        });
        json::obj([
            ("v", Value::Num(1.0)),
            ("kick", json::str(&self.kick)),
            ("youtube", json::str(&self.youtube)),
            ("tiktok", json::str(&self.tiktok)),
            ("tiktok_on", Value::Bool(self.tiktok_on)),
            (
                "via",
                Value::Arr(self.via.iter().map(Chat::to_json).collect()),
            ),
            ("extra", Value::Arr(extra.collect())),
        ])
    }
}

/// The settings text for what the dialog sent, or what is wrong with it.
pub fn sanitize(v: &Value) -> Result<String, String> {
    let config = from_json(v, true)?;
    Ok(if config == Config::default() {
        String::new()
    } else {
        config.to_json().to_json()
    })
}

/// Read a config. `strict`: a bad channel is an error, not left out.
fn from_json(v: &Value, strict: bool) -> Result<Config, String> {
    let own = |platform: &'static str| -> Result<String, String> {
        let raw = v.str_or(platform, "");
        if raw.trim().is_empty() {
            return Ok(String::new());
        }
        match clean_channel(platform, raw) {
            Some(channel) => Ok(channel),
            None if strict => Err(not_a_channel(platform, raw)),
            None => Ok(String::new()),
        }
    };
    let chat = |item: &Value| -> Result<Option<Chat>, String> {
        let platform = PLATFORMS
            .iter()
            .find(|p| **p == item.str_or("platform", ""))
            .copied();
        let raw = item.str_or("channel", "");
        match platform.and_then(|p| {
            clean_channel(p, raw).map(|channel| Chat {
                platform: p,
                channel,
            })
        }) {
            Some(chat) => Ok(Some(chat)),
            None if strict => Err(not_a_channel(platform.unwrap_or("this platform"), raw)),
            None => Ok(None),
        }
    };
    let list = |key: &str| v.get(key).and_then(Value::as_array).unwrap_or(&[]);
    let mut via = Vec::new();
    for item in list("via").iter().take(MAX_VIA) {
        via.extend(chat(item)?);
    }
    let mut extra = Vec::new();
    for item in list("extra").iter().take(MAX_EXTRA) {
        if let Some(chat) = chat(item)? {
            extra.push(Extra {
                chat,
                always: item.str_or("when", "") == "always",
                policy: policy_from_json(item),
            });
        }
    }
    Ok(Config {
        kick: own("kick")?,
        youtube: own("youtube")?,
        tiktok: own("tiktok")?,
        tiktok_on: v.get("tiktok_on").and_then(Value::as_bool).unwrap_or(false),
        via,
        extra,
    })
}

fn policy_from_json(item: &Value) -> Policy {
    let words = |key: &str, max: usize| -> Vec<String> {
        let mut out: Vec<String> = item
            .get(key)
            .and_then(Value::as_array)
            .unwrap_or(&[])
            .iter()
            .filter_map(Value::as_str)
            .map(|w| w.trim().trim_start_matches('@').to_lowercase())
            .filter(|w| {
                !w.is_empty() && w.len() <= MAX_COMMAND_LEN && !w.contains(char::is_whitespace)
            })
            .collect();
        out.dedup();
        out.truncate(max);
        out
    };
    let commands = words("commands", MAX_COMMANDS)
        .into_iter()
        .map(|c| {
            if c.starts_with('!') {
                c
            } else {
                format!("!{c}")
            }
        })
        .collect();
    Policy {
        who: WHO
            .iter()
            .find(|(n, _)| *n == item.str_or("who", ""))
            .map_or(Who::Off, |(_, w)| *w),
        people: words("people", MAX_PEOPLE),
        commands,
    }
}

fn not_a_channel(platform: &str, raw: &str) -> String {
    let raw: String = raw.chars().take(40).collect();
    format!(
        "\"{raw}\" isn't a {} channel",
        super::super::chat_log::platform_name(platform)
    )
}

/// A channel name from what someone pasted for `platform`: a link
/// (`kick.com/name`, `youtube.com/@name`), `@name` or the bare name.
/// `None` when it can't be a channel there.
pub fn clean_channel(platform: &str, raw: &str) -> Option<String> {
    let raw = raw.trim();
    let host = match platform {
        "twitch" => "twitch.tv/",
        "kick" => "kick.com/",
        "youtube" => "youtube.com/",
        "tiktok" => "tiktok.com/",
        _ => return None,
    };
    // A handle may start with "m." itself: only a link loses it.
    let path = ["", "www.", "m."]
        .iter()
        .flat_map(|sub| ["", "https://", "http://"].map(|scheme| format!("{scheme}{sub}{host}")))
        .find_map(|start| strip_prefix_any_case(raw, &start))
        .unwrap_or(raw);
    // youtube.com/channel/<id>
    let path = path.strip_prefix("channel/").unwrap_or(path);
    let name = path.split(['/', '?', '#']).next().unwrap_or("");
    // A YouTube channel id is kept as it is (its case matters).
    if platform == "youtube" && is_youtube_channel_id(name) {
        return Some(name.to_string());
    }
    let name = name.trim_start_matches('@').to_lowercase();
    let allowed = |c: char| match platform {
        "twitch" => c.is_ascii_alphanumeric() || c == '_',
        "kick" => c.is_ascii_alphanumeric() || c == '_' || c == '-',
        "youtube" => c.is_ascii_alphanumeric() || "_.-".contains(c),
        _ => c.is_ascii_alphanumeric() || c == '_' || c == '.',
    };
    let (min, max) = match platform {
        "tiktok" => (2, 24),
        "youtube" => (3, 30),
        _ => (3, 25),
    };
    let fits = (min..=max).contains(&name.len()) && name.chars().all(allowed);
    fits.then_some(name)
}

fn strip_prefix_any_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let start = text.get(..prefix.len())?;
    start
        .eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

fn is_youtube_channel_id(name: &str) -> bool {
    name.len() == 24
        && name.starts_with("UC")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(login: &str, is_mod: bool) -> ChatMessage {
        ChatMessage {
            user_login: login.into(),
            display_name: login.into(),
            text: "!hug".into(),
            is_mod,
            ..ChatMessage::default()
        }
    }

    /// Links, handles and bare names all come down to the channel name.
    #[test]
    fn pasted_links_come_down_to_the_channel() {
        assert_eq!(
            clean_channel("kick", "https://kick.com/NightOwl").as_deref(),
            Some("nightowl")
        );
        assert_eq!(
            clean_channel("youtube", "youtube.com/@CozyVods/live").as_deref(),
            Some("cozyvods")
        );
        assert_eq!(
            clean_channel(
                "youtube",
                "https://www.youtube.com/channel/UCSJ4gkVC6NrvII8umztf0Ow"
            )
            .as_deref(),
            Some("UCSJ4gkVC6NrvII8umztf0Ow")
        );
        assert_eq!(
            clean_channel("youtube", "UCSJ4gkVC6NrvII8umztf0Ow").as_deref(),
            Some("UCSJ4gkVC6NrvII8umztf0Ow")
        );
        assert_eq!(
            clean_channel("tiktok", "@luna.plays").as_deref(),
            Some("luna.plays")
        );
        assert_eq!(
            clean_channel("twitch", "twitch.tv/luna_plays?x=1").as_deref(),
            Some("luna_plays")
        );
        assert_eq!(
            clean_channel("twitch", "https://m.Twitch.tv/Luna_Plays").as_deref(),
            Some("luna_plays")
        );
        assert_eq!(
            clean_channel("tiktok", "m.smith").as_deref(),
            Some("m.smith"),
            "part of the handle, not of a link"
        );
        assert_eq!(clean_channel("twitch", "no spaces please"), None);
        assert_eq!(clean_channel("kick", "ab"), None);
    }

    /// Saving refuses a bad channel; loading keeps what is still good.
    #[test]
    fn a_bad_channel_is_refused_on_save_and_skipped_on_load() {
        let bad = json::parse(r#"{"kick":"not a name","youtube":"@cozy"}"#).unwrap();
        assert!(sanitize(&bad).unwrap_err().contains("Kick"));
        let loaded = Config::parse(r#"{"kick":"not a name","youtube":"@cozy"}"#);
        assert_eq!(
            (loaded.kick.as_str(), loaded.youtube.as_str()),
            ("", "cozy")
        );
        assert_eq!(sanitize(&json::parse("{}").unwrap()).unwrap(), "");
    }

    /// What is saved reads back the same.
    #[test]
    fn the_config_reads_back_as_saved() {
        let v = json::parse(
            r#"{"kick":"kick.com/owl","tiktok":"tok","tiktok_on":true,
            "extra":[{"platform":"twitch","channel":"Luna_Plays","when":"always","who":"people",
                      "people":["@Ana"," bob "],"commands":["hug","!SO"]}]}"#,
        )
        .unwrap();
        let text = sanitize(&v).unwrap();
        let config = Config::parse(&text);
        assert_eq!(config.kick, "owl");
        let extra = &config.extra[0];
        assert_eq!(extra.chat.key(), "twitch:luna_plays");
        assert!(extra.always);
        assert_eq!(extra.policy.people, ["ana", "bob"]);
        assert_eq!(extra.policy.commands, ["!hug", "!so"]);
        assert_eq!(Config::parse(&config.to_json().to_json()), config);
    }

    /// An extra chat runs commands only for who it allows, and only those
    /// it lists.
    #[test]
    fn an_extra_chat_runs_only_what_it_allows() {
        let mut policy = Policy {
            who: Who::Mods,
            people: vec!["ana".into()],
            commands: vec!["!hug".into()],
        };
        assert!(policy.allows(&msg("bob", true), "!hug"));
        assert!(!policy.allows(&msg("bob", false), "!hug"));
        assert!(!policy.allows(&msg("bob", true), "!so"));
        policy.who = Who::People;
        assert!(policy.allows(&msg("Ana", false), "!hug"));
        assert!(!policy.allows(&msg("bob", true), "!hug"));
        policy.who = Who::Off;
        assert!(!policy.allows(&msg("ana", true), "!hug"));
        policy = Policy {
            who: Who::Everyone,
            people: vec![],
            commands: vec![],
        };
        assert!(policy.allows(&msg("anyone", false), "!anything"));
    }
}
