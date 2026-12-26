//! The last lines of chat, as the phone deck's Chat panel shows them:
//! who said what, on which platform, newest last.
//!
//! Kept in memory for this run of the app. Every chat InstantClone reads
//! adds to it, so one panel shows them all.

use super::alerts::one_line;
use super::chat_look::viewer_id;
use super::twitch::irc::ChatEvent;
use crate::json::{self, Value};
use crate::sync::Mutex;
use std::collections::{BTreeSet, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::watch;

/// Lines kept: the newest this many, as many as a chat page shows.
const KEEP: usize = 200;
/// Lines that can still be taken down: of the streamer's own chats this
/// many, and of the extra ones too. More than are kept: an overlay holds a
/// line back for up to 15 seconds and shows it for minutes, and a busy chat
/// goes through `KEEP` faster than that.
const KEEP_SENT: usize = 2000;
/// Taken-down lines remembered, for a page that connects again.
const KEEP_REMOVED: usize = KEEP_SENT;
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

/// What a moderator took down.
#[derive(Clone, Debug, PartialEq)]
pub enum Removed {
    /// One message, by the platform's id for it.
    Message(String),
    /// Everything a banned or timed-out viewer said, by their user id, and
    /// by their login for the lines that came without one (a follow, a
    /// reward, a Kick sub).
    From { id: String, login: String },
    /// The whole chat was cleared.
    Everything,
}

/// What a removal finds a line by, once the line itself is no longer kept.
struct Sent {
    id: u64,
    platform: &'static str,
    /// The channel it was said in: see `Line::place`.
    place: String,
    msg_id: String,
    user_id: String,
    viewer: String,
}

impl Sent {
    fn of(id: u64, line: &Line) -> Sent {
        Sent {
            id,
            platform: line.platform,
            place: line.place().to_string(),
            msg_id: line.msg_id.clone(),
            user_id: line.user_id.clone(),
            viewer: line.viewer.clone(),
        }
    }
}

impl Removed {
    fn covers(&self, sent: &Sent) -> bool {
        match self {
            Removed::Message(id) => !id.is_empty() && sent.msg_id == *id,
            Removed::From { id, login } => match sent.user_id.as_str() {
                "" => !login.is_empty() && sent.viewer == viewer_id(sent.platform, login),
                sender => sender == id,
            },
            Removed::Everything => true,
        }
    }
}

/// One chat message, as a panel shows it.
#[derive(Clone)]
pub struct Line {
    /// The platform's own ids for the message and who sent it, empty where
    /// it gives none: what a moderator's removal names.
    pub msg_id: String,
    pub user_id: String,
    /// `twitch`, `kick`, `youtube` or `tiktok`.
    pub platform: &'static str,
    /// The channel of an extra chat (someone else's); empty for the
    /// streamer's own.
    pub via: String,
    /// Which of the streamer's own channels it was said in; empty for the
    /// logged-in Twitch and for an extra chat.
    pub channel: String,
    pub user: String,
    /// The highest role the sender has: `broadcaster`, `mod`, `vip`,
    /// `sub` or empty.
    pub role: &'static str,
    /// The colour they gave their name (`#rrggbb`), empty when none.
    pub color: String,
    /// Who the message answers, empty when nobody.
    pub reply_to: String,
    pub text: String,
    pub emotes: Vec<Emote>,
    /// Who sent it, as their own look is kept (`chat_look::viewer_id`).
    pub viewer: String,
    /// `sub`, `first`, `mention` and `bot`, where they are true.
    pub tags: Vec<&'static str>,
    /// What came with it: a sub, a gift, a raid...
    pub event: Option<ChatEvent>,
    /// Only the event, no message: chat pages leave it out.
    pub is_event_only: bool,
}

impl Line {
    /// The channel it was said in, the streamer's own or not; empty for
    /// the logged-in Twitch.
    fn place(&self) -> &str {
        if self.via.is_empty() {
            &self.channel
        } else {
            &self.via
        }
    }
}

/// How long a message the streamer put on stream stays up.
pub const FEATURE_MS: u64 = 20_000;

/// The message the streamer picked for the stream (see `feature`). Kept
/// apart from the lines: a busy chat drops those within seconds.
struct Featured {
    id: u64,
    line: Line,
    ends_at_ms: u64,
}

#[derive(Default)]
pub struct ChatLog {
    inner: Mutex<Inner>,
    /// Overlays on air with a Featured message layer.
    stages: AtomicUsize,
    /// Overlays on air that show events, and of those the ones showing
    /// follows and channel points: Twitch is only asked for them then.
    events: AtomicUsize,
    follows: AtomicUsize,
    points: AtomicUsize,
    /// Feeds wait on it, so a line goes out (or goes away) the moment it
    /// is heard and a quiet chat costs nothing.
    news: watch::Sender<News>,
}

#[derive(Clone, Copy, Default)]
struct News {
    newest_id: u64,
    /// How many lines were ever taken down.
    removed: u64,
    /// How often the featured message changed.
    featured: u64,
}

#[derive(Default)]
struct Inner {
    last_id: u64,
    lines: VecDeque<(u64, u64, Line)>,
    /// Every line that can still be taken down, the kept ones among them:
    /// the streamer's own chats', and apart from them the extra chats', so
    /// someone else's busy chat never pushes out an own line.
    sent: VecDeque<Sent>,
    sent_extra: VecDeque<Sent>,
    /// The ids of the last lines taken down, newest last.
    removed: VecDeque<u64>,
    removed_total: u64,
    featured: Option<Featured>,
}

impl Inner {
    /// Where a line of the chat `via` waits to be taken down.
    fn sent_from(&mut self, via: &str) -> &mut VecDeque<Sent> {
        if via.is_empty() {
            &mut self.sent
        } else {
            &mut self.sent_extra
        }
    }
}

/// An overlay showing something only some do, until it is dropped.
pub struct Stage<'a>(&'a AtomicUsize);

impl Drop for Stage<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// A line as pages read it. An overlay's leaves out what isn't its own.
fn line_json(id: u64, at_ms: u64, line: &Line) -> Vec<(String, Value)> {
    let mut fields = vec![
        ("id".to_string(), Value::Num(id as f64)),
        ("at_ms".to_string(), Value::Num(at_ms as f64)),
        ("platform".to_string(), json::str(line.platform)),
        ("user".to_string(), json::str(&line.user)),
        ("role".to_string(), json::str(line.role)),
        ("text".to_string(), json::str(&line.text)),
    ];
    // Only what a line has: most carry none of these.
    for (name, value) in [
        ("color", &line.color),
        ("reply_to", &line.reply_to),
        ("channel", &line.channel),
    ] {
        if !value.is_empty() {
            fields.push((name.to_string(), json::str(value)));
        }
    }
    if !line.emotes.is_empty() {
        let emotes = line
            .emotes
            .iter()
            .map(|e| Value::Arr(vec![json::str(&e.name), json::str(&e.url)]));
        fields.push(("emotes".to_string(), Value::Arr(emotes.collect())));
    }
    fields
}

/// What a chat overlay draws a line by, besides its words.
fn add_event(fields: &mut Vec<(String, Value)>, line: &Line) {
    let mut push = |name: &str, value: Value| fields.push((name.to_string(), value));
    if !line.tags.is_empty() {
        let tags = line.tags.iter().map(|t| json::str(*t));
        push("tags", Value::Arr(tags.collect()));
    }
    let Some(event) = &line.event else { return };
    push("event", json::str(event.kind));
    if event.count > 0 {
        push("count", Value::Num(event.count as f64));
    }
    for (name, value) in [("what", &event.what), ("amount", &event.amount)] {
        if !value.is_empty() {
            push(name, json::str(value));
        }
    }
}

/// A viewer's name as lines show it.
pub fn shown_name(name: &str) -> String {
    one_line(name, MAX_NAME)
}

/// `color` when it is a plain `#rrggbb`, else nothing: it ends up in a
/// page's styles.
pub fn name_color(color: &str) -> String {
    let hex = color.strip_prefix('#').unwrap_or("");
    let ok = hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit());
    if ok {
        color.to_string()
    } else {
        String::new()
    }
}

impl ChatLog {
    /// Add a message heard at `at_ms` (Unix ms). Returns its id here.
    pub fn add(&self, line: Line, at_ms: u64) -> u64 {
        let line = Line {
            user: shown_name(&line.user),
            via: one_line(&line.via, MAX_NAME),
            channel: one_line(&line.channel, MAX_NAME),
            color: name_color(&line.color),
            reply_to: one_line(&line.reply_to, MAX_NAME),
            text: one_line(&line.text, MAX_TEXT),
            event: line.event.map(|event| ChatEvent {
                amount: one_line(&event.amount, MAX_NAME),
                what: one_line(&event.what, MAX_NAME),
                ..event
            }),
            ..line
        };
        let id = {
            let mut inner = self.inner.lock();
            inner.last_id += 1;
            let id = inner.last_id;
            if inner.lines.len() >= KEEP {
                inner.lines.pop_front();
            }
            let sent = inner.sent_from(&line.via);
            if sent.len() >= KEEP_SENT {
                sent.pop_front();
            }
            sent.push_back(Sent::of(id, &line));
            inner.lines.push_back((id, at_ms, line));
            id
        };
        self.news.send_modify(|news| news.newest_id = id);
        id
    }

    /// Take down what a moderator removed from one chat: the channel `place`
    /// of `platform`, empty for the logged-in Twitch.
    pub fn remove(&self, platform: &str, place: &str, what: &Removed) {
        let place = one_line(place, MAX_NAME);
        let covers =
            |sent: &Sent| sent.platform == platform && sent.place == place && what.covers(sent);
        let covers_line = |line: &Line| covers(&Sent::of(0, line));
        // It may have left the lines already, and still be on stream.
        self.unfeature_if(|featured| covers_line(&featured.line));
        let total = {
            let mut inner = self.inner.lock();
            let mut gone = Vec::new();
            inner.lines.retain(|(_, _, line)| !covers_line(line));
            // Every line kept is in here too, and older ones.
            let mut keeps = |sent: &Sent| {
                let goes = covers(sent);
                if goes {
                    gone.push(sent.id);
                }
                !goes
            };
            inner.sent.retain(&mut keeps);
            inner.sent_extra.retain(&mut keeps);
            if gone.is_empty() {
                return;
            }
            inner.removed_total += gone.len() as u64;
            inner.removed.extend(gone);
            let extra = inner.removed.len().saturating_sub(KEEP_REMOVED);
            inner.removed.drain(..extra);
            inner.removed_total
        };
        self.news.send_modify(|news| news.removed = total);
    }

    /// The ids of the lines taken down since a page last heard, and the
    /// count to ask with next time. A page asks with 0 when it connects.
    pub fn removed_after(&self, heard: u64) -> (Vec<u64>, u64) {
        let inner = self.inner.lock();
        let missed = inner.removed_total.saturating_sub(heard) as usize;
        let skip = inner.removed.len().saturating_sub(missed);
        let ids = inner.removed.iter().skip(skip).copied().collect();
        (ids, inner.removed_total)
    }

    /// The newest line's id, 0 before the first.
    pub fn newest_id(&self) -> u64 {
        self.news.borrow().newest_id
    }

    /// Wakes when a line is added or taken down.
    pub fn subscribe(&self) -> watch::Receiver<impl Copy> {
        self.news.subscribe()
    }

    /// The newest `limit` lines after the line `after` (an id), oldest
    /// first: what a page that already shows up to `after` is missing.
    pub fn to_json_after(&self, after: u64, limit: usize) -> Value {
        let inner = self.inner.lock();
        let newer = inner
            .lines
            .iter()
            .filter(|(id, _, line)| *id > after && !line.is_event_only);
        let skip = newer.clone().count().saturating_sub(limit);
        let lines = newer.skip(skip).map(|(id, at_ms, line)| {
            let mut fields = line_json(*id, *at_ms, line);
            fields.push(("via".to_string(), json::str(&line.via)));
            Value::Obj(fields)
        });
        Value::Arr(lines.collect())
    }

    /// The same for an overlay, with the newest id there is: the
    /// streamer's own chats, and of the extra ones only those it asks for
    /// (`extra`, as `platform:channel`). For a chat overlay's page,
    /// `look_of` finds a line's viewer's own look and what of it may be
    /// drawn, and what isn't a message comes too.
    pub fn overlay_after(
        &self,
        after: u64,
        limit: usize,
        extra: &[String],
        look_of: Option<impl Fn(&str) -> Option<(String, Value)>>,
    ) -> (Value, u64) {
        let with_events = look_of.is_some();
        let is_read = |line: &Line| {
            line.via.is_empty()
                || extra
                    .iter()
                    .any(|key| key.split_once(':') == Some((line.platform, line.via.as_str())))
        };
        let inner = self.inner.lock();
        // Past the newest: the app restarted under an open overlay.
        let after = if after > inner.last_id { 0 } else { after };
        let own = inner
            .lines
            .iter()
            .filter(|(id, _, line)| *id > after && is_read(line))
            .filter(|(_, _, line)| with_events || !line.is_event_only);
        let skip = own.clone().count().saturating_sub(limit);
        let lines = own.skip(skip).map(|(id, at_ms, line)| {
            let mut fields = line_json(*id, *at_ms, line);
            if !line.via.is_empty() {
                fields.push(("via".to_string(), json::str(&line.via)));
            }
            if let Some(look_of) = &look_of {
                add_event(&mut fields, line);
                if let Some((look, can)) = look_of(&line.viewer) {
                    fields.push(("look".to_string(), json::str(look)));
                    fields.push(("can".to_string(), can));
                }
            }
            Value::Obj(fields)
        });
        (Value::Arr(lines.collect()), inner.last_id)
    }

    /// Who wrote the streamer's own chat's lines, as looks are kept.
    pub fn viewers(&self) -> BTreeSet<String> {
        let inner = self.inner.lock();
        let own = inner.lines.iter().filter(|(_, _, l)| l.via.is_empty());
        own.map(|(_, _, l)| l.viewer.clone()).collect()
    }

    /// Put the line `id` on stream until `FEATURE_MS` have passed. False
    /// when chat has moved past it, or a moderator took it down.
    pub fn feature(&self, id: u64, now_ms: u64) -> bool {
        {
            let mut inner = self.inner.lock();
            let Some((_, _, line)) = inner.lines.iter().find(|(line_id, _, _)| *line_id == id)
            else {
                return false;
            };
            inner.featured = Some(Featured {
                id,
                line: line.clone(),
                ends_at_ms: now_ms + FEATURE_MS,
            });
        }
        self.news.send_modify(|news| news.featured += 1);
        true
    }

    /// Take the featured message off the stream.
    pub fn unfeature(&self) {
        self.unfeature_if(|_| true);
    }

    fn unfeature_if(&self, goes: impl Fn(&Featured) -> bool) {
        let gone = self.inner.lock().featured.take_if(|f| goes(f)).is_some();
        if gone {
            self.news.send_modify(|news| news.featured += 1);
        }
    }

    /// The featured message, for overlays; Null when none is up.
    pub fn featured_json(&self, now_ms: u64) -> Value {
        let inner = self.inner.lock();
        let Some(f) = inner.featured.as_ref().filter(|f| f.ends_at_ms > now_ms) else {
            return Value::Null;
        };
        let mut fields = line_json(f.id, 0, &f.line);
        fields.push(("ends_at_ms".to_string(), Value::Num(f.ends_at_ms as f64)));
        Value::Obj(fields)
    }

    /// An overlay that shows featured messages opened.
    pub fn stage(&self) -> Stage<'_> {
        self.stages.fetch_add(1, Ordering::Relaxed);
        Stage(&self.stages)
    }

    /// An overlay that shows events opened. `wanted` lists the ones
    /// Twitch has to be asked for: `follow`, `points`.
    pub fn watch_events(&self, wanted: &str) -> Vec<Stage<'_>> {
        let wants = |kind: &str| wanted.split(',').any(|w| w == kind);
        let counts = [
            (&self.events, true),
            (&self.follows, wants("follow")),
            (&self.points, wants("points")),
        ];
        counts
            .into_iter()
            .filter(|(_, on)| *on)
            .map(|(count, _)| {
                count.fetch_add(1, Ordering::Relaxed);
                Stage(count)
            })
            .collect()
    }

    /// Whether any overlay shows events; follows; channel points.
    pub fn events_watched(&self) -> (bool, bool, bool) {
        let on = |count: &AtomicUsize| count.load(Ordering::Relaxed) > 0;
        (on(&self.events), on(&self.follows), on(&self.points))
    }

    /// Whether any overlay would show a featured message.
    pub fn has_stage(&self) -> bool {
        self.stages.load(Ordering::Relaxed) > 0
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

    fn from(id: &str, login: &str) -> Removed {
        Removed::From {
            id: id.to_string(),
            login: login.to_string(),
        }
    }

    fn line(user: &str, text: &str) -> Line {
        Line {
            msg_id: format!("m-{text}"),
            user_id: format!("u-{user}"),
            platform: "twitch",
            via: String::new(),
            channel: String::new(),
            user: user.to_string(),
            role: "",
            color: String::new(),
            reply_to: String::new(),
            text: text.to_string(),
            emotes: Vec::new(),
            viewer: format!("twitch:{user}"),
            tags: Vec::new(),
            event: None,
            is_event_only: false,
        }
    }

    /// An overlay may still hold back or show a line that others have pushed
    /// out of the kept ones: a moderator's removal reaches it, once.
    #[test]
    fn a_line_no_longer_kept_can_still_be_taken_down() {
        let log = ChatLog::default();
        let first = log.add(line("Nat", "bad"), 1);
        for n in 0..KEEP {
            let extra = Line {
                via: "friend".into(),
                ..line("Sam", &format!("extra {n}"))
            };
            log.add(extra, 2);
            log.add(line("Ana", &format!("own {n}")), 2);
        }
        let last = log.add(line("Nat", "bad too"), 3);
        log.remove("twitch", "", &from("u-Nat", "nat"));
        assert_eq!(log.removed_after(0), (vec![first, last], 2));
        // Someone else's chat with the same viewer in it is left alone, and
        // its own lines go the same way: it may be on an overlay too.
        log.remove("twitch", "friend", &from("u-Ana", "ana"));
        assert_eq!(log.removed_after(0).1, 2);
        log.remove("twitch", "friend", &from("u-Sam", "sam"));
        assert_eq!(log.removed_after(2).1 as usize, 2 + KEEP);

        for n in 0..=KEEP_SENT {
            log.add(line("Ana", &format!("more {n}")), 4);
        }
        assert_eq!(log.inner.lock().sent.len(), KEEP_SENT);
        assert_eq!(log.inner.lock().lines.len(), KEEP);
    }

    /// An overlay gets the streamer's own chats and the extra ones it asks
    /// for, with a name's colour only when it is one, and never who a line
    /// or its sender is by id.
    #[test]
    fn an_overlay_reads_the_streamers_own_chats_and_the_ones_it_names() {
        let log = ChatLog::default();
        let own = Line {
            color: "#1e90ff".into(),
            reply_to: "Sam".into(),
            ..line("Nat", "@Sam hi")
        };
        log.add(own, 1);
        let odd = Line {
            color: "red;}".into(),
            ..line("Sam", "yo")
        };
        log.add(odd, 2);
        let friend = Line {
            via: "luna".into(),
            ..line("Kim", "elsewhere")
        };
        log.add(friend, 3);
        type NoLook = fn(&str) -> Option<(String, Value)>;
        let read = |id, extra: &[&str]| {
            let extra: Vec<String> = extra.iter().map(|key| key.to_string()).collect();
            log.overlay_after(id, 10, &extra, None::<NoLook>)
        };
        let after = |id| read(id, &[]);
        let (lines, newest) = after(0);
        let lines = lines.as_array().unwrap();
        assert_eq!((lines.len(), newest), (2, 3), "past the friend's line too");
        assert_eq!(lines[0].str_or("color", ""), "#1e90ff");
        assert_eq!(lines[0].str_or("reply_to", ""), "Sam");
        assert_eq!(lines[1].str_or("color", "none"), "none");
        let sent = after(0).0.to_json();
        assert!(!sent.contains("u-Nat") && !sent.contains("m-@Sam"));
        assert!(after(3).0.as_array().unwrap().is_empty(), "nothing new");
        let (again, _) = after(9_000);
        assert_eq!(again.as_array().unwrap().len(), 2, "the app restarted");

        let users = |extra: &[&str]| -> Vec<String> {
            let lines = read(0, extra).0;
            let lines = lines.as_array().unwrap().iter();
            lines.map(|l| l.str_or("user", "").to_string()).collect()
        };
        assert_eq!(users(&["twitch:luna"]), ["Nat", "Sam", "Kim"]);
        assert_eq!(users(&["kick:luna", "twitch:lun"]), ["Nat", "Sam"]);
    }

    /// A follow or a Kick sub comes with a name and no id: a ban takes it
    /// down by that name. A line with an id goes by it alone.
    #[test]
    fn a_ban_takes_down_the_lines_that_came_without_an_id() {
        let follow = |user: &str, id: &str| {
            let line = Line {
                user_id: id.to_string(),
                viewer: viewer_id("twitch", user),
                ..line(user, user)
            };
            Sent::of(1, &line)
        };
        let gone = from("9", "Bad_Name");
        assert!(gone.covers(&follow("bad_name", "")));
        assert!(!gone.covers(&follow("nat", "")));
        assert!(gone.covers(&follow("renamed", "9")));
        assert!(!gone.covers(&follow("bad_name", "8")));
        assert!(!from("", "").covers(&follow("", "")));
    }

    /// A featured message outlives a busy chat, not a moderator.
    #[test]
    fn a_featured_message_goes_when_its_time_is_up_or_it_is_removed() {
        let log = ChatLog::default();
        log.add(line("Nat", "gg"), 1);
        assert!(!log.feature(7, 1_000), "no such line");
        assert!(log.feature(1, 1_000));
        for n in 0..KEEP {
            log.add(line("x", &n.to_string()), 2);
        }
        assert_eq!(log.featured_json(2_000).str_or("text", ""), "gg");
        assert_eq!(log.featured_json(1_000 + FEATURE_MS), Value::Null);
        log.remove("twitch", "", &from("u-x-other", ""));
        assert_ne!(log.featured_json(2_000), Value::Null);
        log.remove("twitch", "", &from("u-Nat", ""));
        assert_eq!(log.featured_json(2_000), Value::Null);
        assert!(!log.has_stage());
        let stage = log.stage();
        assert!(log.has_stage());
        drop(stage);
        assert!(!log.has_stage());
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

    /// A deleted message, a ban and a cleared chat each take down their
    /// own lines, in their own chat, and a page hears of each once.
    #[test]
    fn what_a_moderator_removes_is_taken_down() {
        let log = ChatLog::default();
        log.add(line("Nat", "one"), 1);
        log.add(line("Sam", "two"), 2);
        log.add(line("Sam", "three"), 3);
        let friend = Line {
            via: "luna".into(),
            ..line("Sam", "four")
        };
        log.add(friend, 4);
        let shown = || -> Vec<u64> {
            let lines = log.to_json_after(0, 10);
            let ids = lines.as_array().unwrap().iter();
            ids.map(|l| l.u64_or("id", 0)).collect()
        };
        log.remove("twitch", "", &Removed::Message("m-one".into()));
        assert_eq!(shown(), [2, 3, 4]);
        let (gone, heard) = log.removed_after(0);
        assert_eq!((gone, heard), (vec![1], 1));
        log.remove("kick", "", &from("u-Sam", ""));
        log.remove("twitch", "", &from("", ""));
        assert_eq!(log.removed_after(heard), (vec![], 1), "nothing matched");
        log.remove("twitch", "", &from("u-Sam", ""));
        assert_eq!(shown(), [4], "the friend's chat keeps its lines");
        assert_eq!(log.removed_after(heard), (vec![2, 3], 3));
        log.remove("twitch", "luna", &Removed::Everything);
        assert!(shown().is_empty());
        assert_eq!(log.removed_after(0), (vec![1, 2, 3, 4], 4), "a new page");
        assert_eq!(log.newest_id(), 4, "ids keep counting");

        // Two channels of the streamer's own are two chats.
        let second = Line {
            channel: "second_me".into(),
            ..line("Sam", "five")
        };
        log.add(second, 5);
        log.add(line("Sam", "six"), 6);
        log.remove("twitch", "", &Removed::Everything);
        assert_eq!(shown(), [5]);
        log.remove("twitch", "second_me", &from("u-Sam", ""));
        assert!(shown().is_empty());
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

    /// Events are for the overlays that ask: a chat page or an older
    /// overlay would show an empty line.
    #[test]
    fn events_only_reach_overlays_that_ask() {
        let log = ChatLog::default();
        log.add(line("Nat", "hi"), 1);
        let raid = Line {
            event: Some(ChatEvent {
                kind: "raid",
                count: 42,
                ..ChatEvent::default()
            }),
            is_event_only: true,
            ..line("Sam", "")
        };
        assert_eq!(log.add(raid, 2), 2);
        assert_eq!(log.to_json_after(0, 10).as_array().unwrap().len(), 1);
        type LookOf = fn(&str) -> Option<(String, Value)>;
        let read = |look_of: Option<LookOf>| log.overlay_after(0, 10, &[], look_of).0.to_json();
        assert!(!read(None).contains("raid"));
        assert!(read(Some(|_| None)).contains(r#""event":"raid","count":42"#));
        let worn = read(Some(|who| {
            (who == "twitch:Nat").then(|| ("pink".to_string(), Value::Null))
        }));
        assert_eq!(worn.matches(r#""look":"pink""#).count(), 1);
    }

    #[test]
    fn events_are_watched_while_an_overlay_is_open() {
        let log = ChatLog::default();
        assert_eq!(log.events_watched(), (false, false, false));
        let open = log.watch_events("gift,follow");
        assert_eq!(log.events_watched(), (true, true, false));
        drop(open);
        assert_eq!(log.events_watched(), (false, false, false));
    }
}
