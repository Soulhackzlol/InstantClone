//! Chats InstantClone reads besides the streamer's own Twitch chat: Kick,
//! YouTube and TikTok where the stream goes, channels reached through
//! Restream, and extra chats (a friend's, a co-stream's).
//!
//! Every line lands in the chat log the phone deck, the OBS dock and the
//! popout show, and goes to the engine, which runs chat commands from it
//! as each chat allows.
//!
//! Costs nothing while no chat is set up: the supervisor then sleeps on
//! the settings. Each chat runs on its own task, so one that stops never
//! holds up the others.

mod config;
mod kick;
pub(crate) mod net;
mod tiktok;
mod twitch;
mod youtube;

pub use config::{sanitize, Chat, Config, Policy, PLATFORMS};

use super::twitch::irc::ChatMessage;
use crate::config::Settings;
use crate::controller::Controller;
use crate::json::{self, Value};
use crate::sync::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

/// A chat stays joined this long after its stream stops, so a reconnect
/// or a quick restart of OBS doesn't drop it.
const LIVE_GRACE: Duration = Duration::from_secs(120);
/// How often the supervisor checks which streams are live.
const CHECK_EVERY: Duration = Duration::from_secs(2);
const FIRST_RETRY: Duration = Duration::from_secs(5);
const MAX_RETRY: Duration = Duration::from_secs(120);
/// TikTok's waits: each try spends one of Euler's free connections.
const TIKTOK_FIRST_RETRY: Duration = Duration::from_secs(60);
const TIKTOK_MAX_RETRY: Duration = Duration::from_secs(1800);
/// A connection that lasted this long was fine: the next failure starts
/// the waits over.
const STABLE: Duration = Duration::from_secs(60);
/// How often a chat whose channel isn't live looks again.
const OFFLINE_RECHECK: Duration = Duration::from_secs(60);

/// A message read from one of these chats, for the engine.
pub struct Heard {
    pub platform: &'static str,
    /// The channel it was typed in.
    pub channel: String,
    /// What an extra chat allows; `None` for the streamer's own chats.
    pub policy: Option<Arc<Policy>>,
    pub msg: ChatMessage,
}

/// How each chat is doing, for the Chats dialog. Keyed by `key()`.
#[derive(Default)]
pub struct Hub {
    states: Mutex<HashMap<String, (&'static str, String)>>,
}

impl Hub {
    fn set(&self, key: &str, state: &'static str, note: &str) {
        self.states
            .lock()
            .insert(key.to_string(), (state, note.to_string()));
    }

    fn forget(&self, key: &str) {
        self.states.lock().remove(key);
    }

    /// Every chat set up, with how it is doing: `ready` (waits for the
    /// stream), `joining`, `reading`, `offline` (its channel isn't live),
    /// `retrying` or `paused`, and a note saying why.
    pub fn to_json(&self, config: &Config) -> Value {
        let states = self.states.lock();
        let row = |chat: &Chat, kind: &str| {
            let (state, note) = states
                .get(&chat.key())
                .map_or(("ready", ""), |(s, n)| (*s, n.as_str()));
            json::obj([
                ("key", json::str(chat.key())),
                ("platform", json::str(chat.platform)),
                ("channel", json::str(&chat.channel)),
                ("kind", json::str(kind)),
                ("state", json::str(state)),
                ("note", json::str(note)),
            ])
        };
        let rows = config
            .own()
            .iter()
            .map(|c| row(c, "own"))
            .chain(config.via.iter().map(|c| row(c, "via")))
            .chain(config.extra.iter().map(|x| row(&x.chat, "extra")))
            .collect();
        Value::Arr(rows)
    }
}

/// What the Chats dialog shows for a channel before it is added: its
/// name and whether it is live. Twitch's needs a login to look up, so
/// it comes back as typed (`known` false).
pub async fn lookup(platform: &str, raw: &str) -> Result<Value, String> {
    let platform = PLATFORMS
        .iter()
        .find(|p| **p == platform)
        .ok_or("pick a platform")?;
    let channel = config::clean_channel(platform, raw).ok_or_else(|| {
        format!(
            "that isn't a {} channel",
            super::chat_log::platform_name(platform)
        )
    })?;
    let (name, live) = match *platform {
        "kick" => kick::lookup(&channel).await.map(|c| (c.name, c.live))?,
        "youtube" => youtube::lookup(&channel)
            .await
            .map(|c| (c.title, c.video.is_some()))?,
        "tiktok" => tiktok::lookup(&channel).await.map(|r| (r.name, r.live))?,
        _ => (channel.clone(), false),
    };
    Ok(json::obj([
        ("platform", json::str(*platform)),
        ("channel", json::str(&channel)),
        ("name", json::str(&name)),
        ("live", Value::Bool(live)),
        ("known", Value::Bool(*platform != "twitch")),
    ]))
}

/// What a reader hands its lines and news to.
struct Sink {
    key: String,
    platform: &'static str,
    channel: String,
    policy: Option<Arc<Policy>>,
    hub: Arc<Hub>,
    out: mpsc::Sender<Heard>,
}

impl Sink {
    fn reading(&self) {
        self.hub.set(&self.key, "reading", "");
    }

    fn heard(&self, msg: ChatMessage) {
        let heard = Heard {
            platform: self.platform,
            channel: self.channel.clone(),
            policy: self.policy.clone(),
            msg,
        };
        // A full queue drops the line: a stalled engine must not stall chat.
        let _ = self.out.try_send(heard);
    }
}

/// Why a reader stopped.
enum Stop {
    /// The channel isn't live: look again in a while.
    Offline,
    /// Something broke; the note says what, for the dialog.
    Failed(String),
    /// A service said "not so often": wait this long.
    Limited(String, Duration),
}

/// One chat to read, and what it allows.
#[derive(Clone, Debug, PartialEq)]
struct Source {
    chat: Chat,
    policy: Option<Policy>,
}

/// Run the chats for as long as the app runs.
pub async fn run(
    mut settings: watch::Receiver<Settings>,
    ctrl: Arc<Controller>,
    hub: Arc<Hub>,
    out: mpsc::Sender<Heard>,
) {
    let mut running: HashMap<String, (Source, JoinHandle<()>)> = HashMap::new();
    let mut live = Live::default();
    let mut last_text = String::new();
    let mut config = Config::default();
    loop {
        let wanted = {
            let s = settings.borrow_and_update();
            if s.chats != last_text {
                last_text = s.chats.clone();
                config = Config::parse(&last_text);
            }
            live.note(&s, &ctrl);
            config.wanted(&live)
        };
        reconcile(&mut running, wanted, &hub, &out);
        if config.is_empty() {
            // Nothing set up: no timer, just wait for that to change.
            if settings.changed().await.is_err() {
                return;
            }
            continue;
        }
        tokio::select! {
            _ = tokio::time::sleep(CHECK_EVERY) => {}
            changed = settings.changed() => if changed.is_err() { return },
        }
    }
}

/// Start the chats now wanted, stop the rest.
fn reconcile(
    running: &mut HashMap<String, (Source, JoinHandle<()>)>,
    wanted: Vec<Source>,
    hub: &Arc<Hub>,
    out: &mpsc::Sender<Heard>,
) {
    let keys: Vec<String> = wanted.iter().map(|s| s.chat.key()).collect();
    running.retain(|key, (_, task)| {
        let keep = keys.contains(key);
        if !keep {
            task.abort();
            hub.forget(key);
        }
        keep
    });
    for source in wanted {
        let key = source.chat.key();
        if running.get(&key).is_some_and(|(s, _)| *s == source) {
            continue;
        }
        if let Some((_, task)) = running.remove(&key) {
            task.abort();
        }
        let sink = Sink {
            key: key.clone(),
            platform: source.chat.platform,
            channel: source.chat.channel.clone(),
            policy: source.policy.clone().map(Arc::new),
            hub: hub.clone(),
            out: out.clone(),
        };
        let task = tokio::spawn(keep_reading(sink));
        running.insert(key, (source, task));
    }
}

/// Read one chat until stopped, starting over after each failure.
async fn keep_reading(sink: Sink) {
    let (first_retry, max_retry) = match sink.platform {
        "tiktok" => (TIKTOK_FIRST_RETRY, TIKTOK_MAX_RETRY),
        _ => (FIRST_RETRY, MAX_RETRY),
    };
    let mut retry = first_retry;
    loop {
        sink.hub.set(&sink.key, "joining", "");
        let started = Instant::now();
        let stop = match sink.platform {
            "kick" => kick::read(&sink).await,
            "youtube" => youtube::read(&sink).await,
            "tiktok" => tiktok::read(&sink).await,
            _ => twitch::read(&sink).await,
        };
        if started.elapsed() >= STABLE {
            retry = first_retry;
        }
        let wait = match stop {
            Stop::Offline => {
                sink.hub.set(&sink.key, "offline", "");
                OFFLINE_RECHECK
            }
            Stop::Failed(note) => {
                sink.hub.set(&sink.key, "retrying", &note);
                let wait = retry;
                retry = (retry * 2).min(max_retry);
                wait
            }
            Stop::Limited(note, wait) => {
                sink.hub.set(&sink.key, "paused", &note);
                wait
            }
        };
        tokio::time::sleep(wait).await;
    }
}

/// When each kind of destination was last seen streaming.
#[derive(Default)]
struct Live {
    seen: HashMap<&'static str, Instant>,
}

impl Live {
    fn note(&mut self, settings: &Settings, ctrl: &Controller) {
        let now = Instant::now();
        for snapshot in ctrl.destination_snapshot() {
            let (id, alive) = (&snapshot.0, snapshot.1);
            if !alive {
                continue;
            }
            let platform = settings
                .destinations
                .iter()
                .find(|d| d.id == *id)
                .map_or("", |d| d.platform.as_str());
            // The Test destination never leaves this PC: a rehearsal
            // brings no chat in.
            if platform == "sink" {
                continue;
            }
            if let Some(group) = group_of(platform) {
                self.seen.insert(group, now);
            }
            self.seen.insert("any", now);
        }
    }

    /// Whether a `group_of` destination streams now (or did a moment ago).
    fn is(&self, group: &str) -> bool {
        self.seen
            .get(group)
            .is_some_and(|at| at.elapsed() < LIVE_GRACE)
    }
}

/// Kick and YouTube destinations bring their own chat; Restream and a
/// custom server bring the channels listed under them. Any other one
/// (Trovo) only counts as being live.
fn group_of(platform: &str) -> Option<&'static str> {
    match platform {
        "kick" => Some("kick"),
        "youtube" => Some("youtube"),
        "twitch" => Some("twitch"),
        "restream" | "custom" => Some("via"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live(groups: &[&'static str]) -> Live {
        Live {
            seen: groups.iter().map(|g| (*g, Instant::now())).collect(),
        }
    }

    fn keys(config: &Config, live: &Live) -> Vec<String> {
        config.wanted(live).iter().map(|s| s.chat.key()).collect()
    }

    /// Your own chats join when you stream there; extra chats when you
    /// stream anywhere, or always.
    #[test]
    fn chats_join_when_their_stream_is_live() {
        let config = Config::parse(
            r#"{"v":1,"kick":"nightowl","youtube":"cozyvods","tiktok":"tok","tiktok_on":true,
            "via":[{"platform":"kick","channel":"second"}],
            "extra":[{"platform":"twitch","channel":"luna_plays","when":"always","who":"mods"},
                     {"platform":"kick","channel":"pal","when":"live"}]}"#,
        );
        assert_eq!(keys(&config, &live(&[])), ["twitch:luna_plays"]);
        assert_eq!(
            keys(&config, &live(&["kick", "any"])),
            [
                "kick:nightowl",
                "tiktok:tok",
                "twitch:luna_plays",
                "kick:pal"
            ]
        );
        assert_eq!(
            keys(&config, &live(&["youtube", "via", "any"])),
            [
                "youtube:cozyvods",
                "tiktok:tok",
                "kick:second",
                "twitch:luna_plays",
                "kick:pal"
            ]
        );
    }

    /// Restream and custom servers bring their listed channels; Trovo
    /// only counts as live; the Test destination is skipped before this.
    #[test]
    fn each_destination_brings_its_own_group() {
        for (platform, group) in [
            ("kick", Some("kick")),
            ("youtube", Some("youtube")),
            ("restream", Some("via")),
            ("custom", Some("via")),
            ("trovo", None),
        ] {
            assert_eq!(group_of(platform), group, "{platform}");
        }
    }

    /// A stream that just dropped keeps its chats for a while.
    #[test]
    fn a_stream_that_just_stopped_still_counts_as_live() {
        let mut live = live(&[]);
        live.seen
            .insert("kick", Instant::now() - Duration::from_secs(30));
        assert!(live.is("kick"));
        live.seen.insert("kick", Instant::now() - LIVE_GRACE);
        assert!(!live.is("kick"));
    }
}
