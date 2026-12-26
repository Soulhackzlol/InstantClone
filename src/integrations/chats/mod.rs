//! Chats InstantClone reads besides the logged-in Twitch account's: Kick,
//! YouTube and TikTok where the stream goes, another Twitch channel it goes
//! to, channels reached through Restream, and extra chats (a friend's, a
//! co-stream's).
//!
//! Every line lands in the chat log the phone deck, the OBS dock and the
//! popout show, and goes to the engine, which runs chat commands from it
//! as each chat allows.
//!
//! Costs nothing while no chat is set up: the supervisor then sleeps on
//! the settings. Each chat runs on its own task, so one that stops never
//! holds up the others.

pub(super) mod config;
mod kick;
pub(crate) mod net;
mod tiktok;
mod twitch;
mod youtube;

pub use config::{clean_channel, sanitize, Chat, Config, Policy, PLATFORMS};

use super::chat_log::Removed;
use super::twitch::irc::{self, ChatMessage, ChatNews};
use super::twitch::{key_channel, Twitch};
use crate::config::{Destination, Settings};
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

/// A message read from one of these chats (or its removal), for the engine.
pub struct Heard {
    pub platform: &'static str,
    /// The channel it was typed in.
    pub channel: String,
    /// What an extra chat allows; `None` for the streamer's own chats.
    pub policy: Option<Arc<Policy>>,
    pub news: ChatNews,
}

/// How each chat is doing, for the Chats dialog. Keyed by `key()`.
#[derive(Default)]
pub struct Hub {
    states: Mutex<HashMap<String, (&'static str, String)>>,
    /// The Twitch destinations' channels besides the logged-in one.
    streamed: Mutex<Vec<Streamed>>,
}

/// A Twitch channel a destination streams to, other than the logged-in one.
#[derive(Clone, Debug, PartialEq)]
struct Streamed {
    chat: Chat,
    /// Its id, as the stream key names it.
    id: String,
    /// The destination's name.
    destination: String,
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
        let streamed = self.streamed.lock();
        let rows = streamed
            .iter()
            .map(|s| {
                let mut shown = row(&s.chat, "streamed");
                if let Value::Obj(fields) = &mut shown {
                    fields.push(("destination".to_string(), json::str(&s.destination)));
                }
                shown
            })
            .chain(config.own().iter().map(|c| row(c, "own")))
            .chain(config.via.iter().map(|c| row(c, "via")))
            .chain(
                config
                    .extra
                    .iter()
                    .filter(|x| !streamed.iter().any(|s| s.chat == x.chat))
                    .map(|x| row(&x.chat, "extra")),
            )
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

    async fn tell(&self, news: ChatNews) {
        let is_removal = matches!(news, ChatNews::Removed(_));
        let heard = Heard {
            platform: self.platform,
            channel: self.channel.clone(),
            policy: self.policy.clone(),
            news,
        };
        irc::tell(&self.out, heard, is_removal).await;
    }

    async fn heard(&self, msg: ChatMessage) {
        self.tell(ChatNews::Said(msg)).await;
    }

    /// Something that isn't a message: see `ChatNews::Happened`.
    async fn happened(&self, msg: ChatMessage) {
        self.tell(ChatNews::Happened(msg)).await;
    }

    async fn removed(&self, what: Removed) {
        self.tell(ChatNews::Removed(what)).await;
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

/// The Twitch destinations that stream to a channel other than `main`, the
/// logged-in account's id: each channel once, with its first destination.
/// Logged out: none, as the channel's name can't be asked for.
fn other_twitch<'a>(
    destinations: &'a [Destination],
    main: &str,
) -> Vec<(&'a str, &'a Destination)> {
    let mut others: Vec<(&str, &Destination)> = Vec::new();
    for d in destinations.iter().filter(|d| d.platform == "twitch") {
        let Some(id) = key_channel(&d.stream_key).filter(|id| !main.is_empty() && *id != main)
        else {
            continue;
        };
        match others.iter_mut().find(|(other, _)| *other == id) {
            // The one switched on is the one that streams there.
            Some((_, first)) if d.enabled && !first.enabled => *first = d,
            Some(_) => {}
            None => others.push((id, d)),
        }
    }
    others
}

/// The names of the Twitch destinations' channels, asked of Twitch once each.
struct Names {
    twitch: Arc<Twitch>,
    known: HashMap<String, String>,
    /// No asking again before this, after Twitch didn't say.
    retry_at: Option<Instant>,
}

impl Names {
    /// The channels whose name is known, and whether any still isn't.
    async fn of(&mut self, others: Vec<(String, String)>) -> (Vec<Streamed>, bool) {
        for (id, _) in &others {
            if !self.known.contains_key(id) && self.retry_at.is_none_or(|at| at <= Instant::now()) {
                let (twitch, asked) = (self.twitch.clone(), id.clone());
                match tokio::task::spawn_blocking(move || twitch.login_of(&asked)).await {
                    Ok(Ok(login)) => {
                        self.known.insert(id.clone(), login);
                    }
                    _ => self.retry_at = Some(Instant::now() + OFFLINE_RECHECK),
                }
            }
        }
        let asked = others.len();
        let named: Vec<Streamed> = others
            .into_iter()
            .filter_map(|(id, destination)| {
                let chat = Chat {
                    platform: "twitch",
                    channel: self.known.get(&id)?.to_lowercase(),
                };
                Some(Streamed {
                    chat,
                    id,
                    destination,
                })
            })
            .collect();
        let is_missing = named.len() < asked;
        (named, is_missing)
    }
}

/// Run the chats for as long as the app runs.
pub async fn run(
    mut settings: watch::Receiver<Settings>,
    ctrl: Arc<Controller>,
    (hub, twitch): (Arc<Hub>, Arc<Twitch>),
    out: mpsc::Sender<Heard>,
) {
    let mut logins = twitch.main_logins();
    let mut names = Names {
        twitch: twitch.clone(),
        known: HashMap::new(),
        retry_at: None,
    };
    let mut running: HashMap<String, (Source, JoinHandle<()>)> = HashMap::new();
    let mut live = Live::default();
    let mut last_text = String::new();
    let mut config = Config::default();
    loop {
        logins.borrow_and_update();
        let main = twitch.main_user_id();
        let (others, elsewhere) = {
            let s = settings.borrow_and_update();
            if s.chats != last_text {
                last_text = s.chats.clone();
                config = Config::parse(&last_text);
            }
            live.note(&s, &ctrl);
            let others = other_twitch(&s.destinations, &main);
            let elsewhere = others.iter().any(|(_, d)| d.enabled);
            let named = others
                .iter()
                .map(|(id, d)| (id.to_string(), d.name.clone()));
            (named.collect(), elsewhere)
        };
        let (streamed, is_missing) = names.of(others).await;
        let on_now = streamed.iter().filter(|s| live.is_on(&s.id));
        let on_now = on_now.map(|s| s.chat.clone()).collect();
        *hub.streamed.lock() = streamed;
        reconcile(&mut running, config.wanted(&live, on_now), &hub, &out);
        // Nothing to read: no timer, just wait for that to change. A name
        // Twitch didn't say is asked for again later.
        let is_reading = !config.is_empty() || elsewhere || !running.is_empty();
        let next = if is_reading {
            CHECK_EVERY
        } else {
            OFFLINE_RECHECK
        };
        tokio::select! {
            _ = tokio::time::sleep(next), if is_reading || is_missing => {}
            changed = logins.changed() => if changed.is_err() { return },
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
    /// The same for each Twitch channel, by its id.
    channels: HashMap<String, Instant>,
}

impl Live {
    fn note(&mut self, settings: &Settings, ctrl: &Controller) {
        let now = Instant::now();
        for snapshot in ctrl.destination_snapshot() {
            let (id, alive) = (&snapshot.0, snapshot.1);
            if !alive {
                continue;
            }
            let dest = settings.destinations.iter().find(|d| d.id == *id);
            let platform = dest.map_or("", |d| d.platform.as_str());
            // The Test destination never leaves this PC: a rehearsal
            // brings no chat in.
            if platform == "sink" {
                continue;
            }
            if let Some(group) = group_of(platform) {
                self.seen.insert(group, now);
            }
            self.seen.insert("any", now);
            let twitch = dest.filter(|_| platform == "twitch");
            if let Some(channel) = twitch.and_then(|d| key_channel(&d.stream_key)) {
                self.channels.insert(channel.to_string(), now);
            }
        }
    }

    /// Whether the Twitch channel `id` is streamed to now (or was a moment ago).
    fn is_on(&self, id: &str) -> bool {
        let at = self.channels.get(id);
        at.is_some_and(|at| at.elapsed() < LIVE_GRACE)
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
            channels: HashMap::new(),
        }
    }

    fn keys(config: &Config, live: &Live) -> Vec<String> {
        keys_with(config, live, &[])
    }

    fn keys_with(config: &Config, live: &Live, streamed: &[Chat]) -> Vec<String> {
        let wanted = config.wanted(live, streamed.to_vec());
        wanted.iter().map(|s| s.chat.key()).collect()
    }

    /// Streaming to a second Twitch account reads that channel's chat as the
    /// streamer's own, even when it was added by hand as an extra one.
    #[test]
    fn another_twitch_channel_streamed_to_brings_its_chat() {
        let second = Chat {
            platform: "twitch",
            channel: "second_me".into(),
        };
        let by_hand = Config::parse(
            r#"{"v":1,"extra":[{"platform":"twitch","channel":"second_me","when":"always","who":"off"}]}"#,
        );
        let mut live = live(&["twitch", "any"]);
        for config in [Config::default(), by_hand] {
            let wanted = config.wanted(&live, vec![second.clone()]);
            assert_eq!(wanted.len(), 1);
            assert_eq!(wanted[0].chat, second);
            assert_eq!(wanted[0].policy, None, "its own viewers run every command");
            let hub = Hub::default();
            hub.streamed.lock().push(Streamed {
                chat: second.clone(),
                id: "222".into(),
                destination: "Second".into(),
            });
            let shown = hub.to_json(&config);
            assert_eq!(shown.as_array().map(<[_]>::len), Some(1), "listed once");
            assert_eq!(
                shown.path("0.kind").and_then(Value::as_str),
                Some("streamed")
            );
            let destination = shown.path("0.destination").and_then(Value::as_str);
            assert_eq!(destination, Some("Second"));
        }

        assert!(!live.is_on("222"));
        live.channels.insert("222".into(), Instant::now());
        assert!(live.is_on("222"));
        live.channels
            .insert("222".into(), Instant::now() - LIVE_GRACE);
        assert!(!live.is_on("222"));
    }

    /// Every Twitch destination's own channel is known, switched on or not,
    /// except the logged-in one's.
    #[test]
    fn each_other_twitch_channel_is_listed_once() {
        let to = |name: &str, platform: &str, key: &str, enabled| Destination {
            id: name.into(),
            name: name.into(),
            enabled,
            platform: platform.into(),
            stream_key: key.into(),
            custom_egress_url: String::new(),
            twitch_ingest: String::new(),
            youtube_ingest: String::new(),
            vod_audio: false,
            vod_audio_inject_eb: false,
            stream_format: "horizontal".into(),
            audio_track: "auto".into(),
            key_platform: String::new(),
        };
        let destinations = [
            to("Main", "twitch", "live_111_abc", true),
            to("Second", "twitch", "live_222_abc", false),
            to("Second, live", "twitch", "live_222_abc", true),
            to("Third", "twitch", "live_333_abc", false),
            to("Kick", "kick", "live_444_abc", true),
            to("Odd key", "twitch", "something", true),
        ];
        let names = |main| -> Vec<&str> {
            let others = other_twitch(&destinations, main);
            others.iter().map(|(_, d)| d.name.as_str()).collect()
        };
        assert_eq!(names("111"), ["Second, live", "Third"]);
        assert!(names("").is_empty(), "logged out");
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
