//! Everything a running integration needs from the outside world, behind
//! one trait: the live stream state it reads and the effects it causes.
//!
//! The runner only talks to `Host`, so its logic (variables, checks,
//! waits, stop) is tested against a fake that records calls, and the real
//! implementation in `effects.rs` is the only place that does I/O.
//!
//! Effect methods block (HTTPS through ureq, file and process calls); the
//! runner calls them from `spawn_blocking` so a slow endpoint never stalls
//! other integrations.

/// A snapshot of the stream, read when a step needs it.
#[derive(Clone, Debug, Default)]
pub struct LiveState {
    pub delay_ms: u32,
    pub phase: String,
    pub hold_active: bool,
    pub hold_left_ms: u64,
    pub destinations_live: usize,
    pub destinations_total: usize,
    /// Whether OBS is streaming to InstantClone right now.
    pub obs_live: bool,
    /// OBS is streaming but only to the Test destination (or nowhere):
    /// a rehearsal. Steps that reach past this PC skip themselves.
    pub test_stream: bool,
    /// The stream goes to another Twitch channel than the logged-in one,
    /// so steps leave that one alone (`Settings::twitch_quiet_elsewhere`).
    pub other_channel: bool,
    pub bitrate_kbps: u64,
    /// The longest delay the buffer holds right now, in whole seconds,
    /// never past the top (`config::MAX_DELAY_MS`).
    pub delay_max_s: u32,
    /// The connected Twitch channel's login, or empty.
    pub channel: String,
    /// Whether a stream is on (see `session::Session`): between streams
    /// there is no timeline to add to.
    pub streaming: bool,
    /// How long this stream has run, 0 when none is on.
    pub uptime_ms: u64,
    /// crash, delay, live or off: see `EventKind::OnAirChanged`.
    pub onair: String,
}

pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

/// A Twitch command a chat step's own words start with (`/timeout {user}
/// 10m`). Twitch chat stopped running these in 2023; the API runs them.
#[derive(Debug, PartialEq, Eq)]
pub enum ChatCommand {
    Timeout {
        login: String,
        seconds: u32,
        reason: String,
    },
    Ban {
        login: String,
        reason: String,
    },
    Unban {
        login: String,
    },
    Shoutout {
        login: String,
    },
    Announce {
        text: String,
    },
}

impl ChatCommand {
    /// What it does, for the run's log: "time out ana for 10m".
    pub fn describe(&self) -> String {
        match self {
            Self::Timeout { login, seconds, .. } => {
                format!(
                    "time out {login} for {}",
                    fmt_delay(seconds.saturating_mul(1000))
                )
            }
            Self::Ban { login, .. } => format!("ban {login}"),
            Self::Unban { login } => format!("lift {login}'s ban or timeout"),
            Self::Shoutout { login } => format!("shout out {login}"),
            Self::Announce { text } => format!("announce \"{text}\""),
        }
    }
}

pub struct ClipInfo {
    pub id: String,
    pub url: String,
}

/// What a program a step waited for answered.
pub struct ProgramOutput {
    /// Its exit code; `None` when it ended without one.
    pub code: Option<i32>,
    /// What it printed, trimmed.
    pub output: String,
}

/// A Discord message to post: plain `content`, a card, or both (the
/// content then sits above the card, where a link unfurls into a player).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiscordMessage {
    pub content: String,
    pub card: Option<DiscordCard>,
    /// `here`, `everyone`, `role:<id>` or empty.
    pub ping: String,
}

/// A Discord embed: the colored card. Every field is already filled in;
/// `effects::discord_body` drops what Discord would refuse.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiscordCard {
    pub title: String,
    /// The title links here when it is a web address.
    pub url: String,
    pub description: String,
    pub color: u32,
    /// (name, value, inline)
    pub fields: Vec<(String, String, bool)>,
    pub footer: String,
    pub timestamp: bool,
    pub image: String,
    pub thumbnail: String,
}

/// A Discord message that went out.
pub struct DiscordPosted {
    /// Discord's id for it, for editing it later; empty if none came back.
    pub message_id: String,
    /// The earlier message was edited (rather than a new one posted).
    pub edited: bool,
}

pub trait Host: Send + Sync {
    fn live(&self) -> LiveState;
    /// Post a message, or edit message `edit` when given. An edit whose
    /// message is gone (deleted in Discord) posts a new one instead.
    fn discord(
        &self,
        webhook_url: &str,
        message: &DiscordMessage,
        edit: Option<&str>,
    ) -> Result<DiscordPosted, String>;
    fn http(&self, request: HttpRequest) -> Result<HttpResponse, String>;
    fn phone(
        &self,
        server: &str,
        topic: &str,
        title: &str,
        text: &str,
        priority: &str,
    ) -> Result<(), String>;
    /// Post in the connected channel's chat. `to` names another channel to
    /// post in, and the id of the message being answered, where there is one.
    fn chat(
        &self,
        text: &str,
        as_bot: bool,
        to: (Option<&str>, Option<&str>),
    ) -> Result<(), String>;
    /// Run a Twitch command in the connected channel, as its broadcaster.
    fn chat_command(&self, command: &ChatCommand) -> Result<(), String>;
    fn marker(&self, description: &str) -> Result<(), String>;
    /// Set the stream's title, its category (by a name as someone types
    /// it), or both. Answers with the category's name on Twitch, when one
    /// was asked for.
    fn channel(
        &self,
        title: Option<&str>,
        category: Option<&str>,
    ) -> Result<Option<String>, String>;
    /// Switch a channel points reward made here on or off, by its title.
    fn reward(&self, title: &str, enabled: bool) -> Result<(), String>;
    fn clip(&self) -> Result<ClipInfo, String>;
    /// Run one of the named delay actions (`arm`, `cut`, ...). `ms` is the
    /// delay for `arm`.
    fn delay_action(&self, action: &str, ms: u32) -> Result<(), String>;
    fn program(&self, path: &str, args: &[String]) -> Result<(), String>;
    /// Run a program and wait for it (a short while at most), keeping what
    /// it printed.
    fn program_output(&self, path: &str, args: &[String]) -> Result<ProgramOutput, String>;
    fn file(&self, path: &str, text: &str, append: bool) -> Result<(), String>;
    /// Put a card on the alerts browser source.
    fn overlay(&self, card: super::alerts::Card);
    /// Add an event to the OBS dock's list, with the alert to replay.
    fn dock_event(&self, group: &str, text: &str, card: Option<super::alerts::Card>);
    /// Ask OBS to do something, or what it's doing, through its WebSocket
    /// server. A check answers with values; an action with none.
    fn obs(&self, action: super::obsws::Action) -> Result<super::obsws::Answer, String>;
    /// Drive a light or plug on the network (`device` is a reference from
    /// `lights`). Says where it found the device when it had moved.
    fn light(
        &self,
        device: &str,
        command: super::lights::Command,
    ) -> Result<Option<String>, String>;
}

/// `30s`, `1m 30s`, or empty for no delay, so `{delay|off}` reads naturally.
pub fn fmt_delay(ms: u32) -> String {
    if ms == 0 {
        return String::new();
    }
    let total = (ms + 500) / 1000;
    let (h, m, s) = (total / 3600, total % 3600 / 60, total % 60);
    let parts = [(h, "h"), (m, "m"), (s, "s")];
    let shown: Vec<String> = parts
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, unit)| format!("{n}{unit}"))
        .collect();
    shown.join(" ")
}

/// A stream position, the way YouTube chapters and VOD players write it:
/// `12:31`, or `1:04:10` past the hour.
pub fn fmt_clock(ms: u64) -> String {
    let total = ms / 1000;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// `3h 12m`, `12m`, `40 s`: how long a whole stream ran.
pub fn fmt_span(ms: u64) -> String {
    let total = ms / 1000;
    match (total / 3600, total / 60 % 60) {
        (0, 0) => format!("{total} s"),
        (0, m) => format!("{m}m"),
        (h, m) => format!("{h}h {m:02}m"),
    }
}

/// `2m 00s` style durations, matching the crash protection messages.
pub fn fmt_duration(ms: u64) -> String {
    let total = ms / 1000;
    if total < 60 {
        format!("{total} s")
    } else {
        format!("{}m {:02}s", total / 60, total % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_read_like_people_say_them() {
        assert_eq!(fmt_delay(0), "");
        assert_eq!(fmt_delay(30_000), "30s");
        assert_eq!(fmt_delay(90_000), "1m 30s");
        assert_eq!(fmt_delay(120_000), "2m");
        assert_eq!(fmt_delay(29_600), "30s");
        assert_eq!(fmt_delay(3_600_000), "1h");
        assert_eq!(fmt_delay(3_930_000), "1h 5m 30s");
    }

    #[test]
    fn stream_positions_read_like_a_player() {
        assert_eq!(fmt_clock(0), "0:00");
        assert_eq!(fmt_clock(751_000), "12:31");
        assert_eq!(fmt_clock(3_850_000), "1:04:10");
        assert_eq!(fmt_span(40_000), "40 s");
        assert_eq!(fmt_span(720_000), "12m");
        assert_eq!(fmt_span(11_520_000), "3h 12m");
    }

    #[test]
    fn durations_pad_seconds() {
        assert_eq!(fmt_duration(38_000), "38 s");
        assert_eq!(fmt_duration(120_000), "2m 00s");
        assert_eq!(fmt_duration(72_500), "1m 12s");
    }
}
