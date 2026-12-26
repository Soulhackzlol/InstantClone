//! What integrations do to chat overlays while they are on stream: a new
//! look for a while, emoji flying over the screen, and the look each
//! viewer picked for their own messages (`!me pink glow`).
//!
//! The look itself is saved with the overlay and drawn by it. This only
//! holds what changes on top, and hands it to the feed each overlay reads.

use super::alerts::{bare_words, one_line};
use super::model::{visit_steps, Integration, Step, StepKind};
use crate::json::{self, Value};
use crate::sync::Mutex;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::watch;

/// The whole time an emoji or a mood is of use to a feed that was busy.
const KEEP_CUES: usize = 40;
const MAX_EMOJI: usize = 16;
const MAX_WORDS: usize = 120;
/// Viewers whose look is remembered: past it, the one that has waited
/// longest since they changed it is forgotten.
const MAX_WORN: usize = 5_000;
pub const DEFAULT_SECONDS: u64 = 60;
const MAX_SECONDS: u64 = 24 * 3600;

/// What a viewer may change in their own look, as the step lists it.
pub const PARTS: [&str; 5] = ["colour", "font", "size", "edge", "motion"];
/// How an emoji flies. The first is what a step without one does.
pub const WAYS: [&str; 6] = ["float", "burst", "rain", "bounce", "big", "combo"];

/// The words an overlay reads in a viewer's look (viewer-looks.js), each as
/// it is spelled there. `AIMS` say what the word after them is for.
const AIMS: [&str; 4] = ["bg", "text", "name", "out"];
const LOOK_WORDS: [&str; 83] = [
    "red",
    "orange",
    "gold",
    "yellow",
    "lime",
    "green",
    "mint",
    "teal",
    "cyan",
    "sky",
    "blue",
    "navy",
    "purple",
    "lilac",
    "pink",
    "rose",
    "brown",
    "cream",
    "white",
    "gray",
    "black",
    "glow",
    "pulse",
    "rainbow",
    "stripe",
    "frame",
    "shadow",
    "prompt",
    "sticker",
    "tag",
    "plain",
    "round",
    "square",
    "small",
    "big",
    "float",
    "breathe",
    "sway",
    "shine",
    "neon",
    "aura",
    "cozy",
    "hacker",
    "broadcast",
    "clean",
    "sporty",
    "heavy",
    "code",
    "story",
    "fun",
    "melt",
    "lift",
    "soft",
    "push",
    "settle",
    "stick",
    "fold",
    "print",
    "rise",
    "slide",
    "pop",
    "drop",
    "whip",
    "swing",
    "unfold",
    "open",
    "zoom",
    "jelly",
    "fade",
    "type",
    "words",
    "blur",
    "wave",
    "rain",
    "flip",
    "slam",
    "stretch",
    "wipe",
    "blocks",
    "colours",
    "glitch",
    "flicker",
    "decode",
];
/// Ways to leave that say nothing else, so "burn" alone means "out burn".
const EXIT_WORDS: [&str; 11] = [
    "peel", "shrink", "puff", "fall", "close", "strike", "bonk", "zap", "burn", "scatter", "erase",
];
/// What else people call them, Spanish included.
const SAME_WORD: [(&str, &str); 79] = [
    ("rojo", "red"),
    ("roja", "red"),
    ("naranja", "orange"),
    ("dorado", "gold"),
    ("oro", "gold"),
    ("golden", "gold"),
    ("amarillo", "yellow"),
    ("lima", "lime"),
    ("verde", "green"),
    ("menta", "mint"),
    ("turquesa", "teal"),
    ("turquoise", "teal"),
    ("cian", "cyan"),
    ("aqua", "cyan"),
    ("celeste", "sky"),
    ("azul", "blue"),
    ("marino", "navy"),
    ("morado", "purple"),
    ("violeta", "purple"),
    ("violet", "purple"),
    ("lila", "lilac"),
    ("lavender", "lilac"),
    ("rosa", "pink"),
    ("fucsia", "rose"),
    ("magenta", "rose"),
    ("marron", "brown"),
    ("crema", "cream"),
    ("beige", "cream"),
    ("blanco", "white"),
    ("gris", "gray"),
    ("grey", "gray"),
    ("plata", "gray"),
    ("silver", "gray"),
    ("negro", "black"),
    ("dark", "black"),
    ("brillo", "glow"),
    ("brillante", "glow"),
    ("glowing", "glow"),
    ("glowy", "glow"),
    ("latido", "pulse"),
    ("arcoiris", "rainbow"),
    ("raya", "stripe"),
    ("line", "stripe"),
    ("marco", "frame"),
    ("borde", "frame"),
    ("border", "frame"),
    ("outline", "frame"),
    ("sombra", "shadow"),
    ("pegatina", "sticker"),
    ("etiqueta", "tag"),
    ("simple", "plain"),
    ("redondo", "round"),
    ("cuadrado", "square"),
    ("pequeno", "small"),
    ("pequeño", "small"),
    ("tiny", "small"),
    ("little", "small"),
    ("grande", "big"),
    ("large", "big"),
    ("huge", "big"),
    ("flotar", "float"),
    ("floating", "float"),
    ("shiny", "shine"),
    ("brilla", "shine"),
    ("bold", "heavy"),
    ("gordo", "heavy"),
    ("comic", "fun"),
    ("gamer", "sporty"),
    ("typing", "type"),
    ("bounce", "jelly"),
    ("bouncy", "jelly"),
    ("ola", "wave"),
    ("colors", "colours"),
    ("colores", "colours"),
    ("background", "bg"),
    ("fondo", "bg"),
    ("texto", "text"),
    ("letters", "text"),
    ("nombre", "name"),
];
/// Takes a viewer back to everyone's look.
const RESET_WORDS: [&str; 10] = [
    "reset", "off", "none", "clear", "remove", "stop", "normal", "default", "quitar", "borrar",
];
const RANDOM_WORDS: [&str; 6] = ["random", "surprise", "sorpresa", "aleatorio", "azar", "any"];
/// What `random` is put together from: one of each.
const RANDOM_LOOKS: [&[&str]; 3] = [
    &[
        "red", "orange", "gold", "mint", "teal", "sky", "blue", "navy", "purple", "lilac", "pink",
        "rose",
    ],
    &["glow", "pulse", "rainbow", "sticker", "frame", "round"],
    &["float", "breathe", "sway", "shine", "fun", "sporty"],
];

/// A look as a viewer asked for it.
#[derive(Debug, PartialEq)]
pub enum Asked {
    /// The words an overlay reads.
    Look(String),
    Reset,
    /// Nothing in it is a look.
    Unknown,
}

/// Reads what a viewer typed: any words in any order, in English or
/// Spanish, a typo forgiven. What is no part of a look is left out.
pub fn read_words(said: &str) -> Asked {
    let mut look: Vec<String> = Vec::new();
    let mut names_any = false;
    for word in said.split(|c: char| c.is_whitespace() || c == ',') {
        if is_hex_colour(word) {
            look.push(word.to_lowercase());
            names_any = true;
            continue;
        }
        let Some(word) = bare_words(word).pop() else {
            continue;
        };
        if RANDOM_WORDS.contains(&word.as_str()) {
            look.extend(random_look());
            names_any = true;
        } else if let Some(known) = known_word(&word) {
            names_any |= !AIMS.contains(&known);
            if EXIT_WORDS.contains(&known) && look.last().is_none_or(|w| w != "out") {
                look.push("out".to_string());
            }
            look.push(known.to_string());
        } else if RESET_WORDS.contains(&word.as_str()) && look.is_empty() {
            return Asked::Reset;
        }
    }
    match names_any {
        true => Asked::Look(look.join(" ")),
        false => Asked::Unknown,
    }
}

fn is_hex_colour(word: &str) -> bool {
    word.strip_prefix('#')
        .is_some_and(|hex| matches!(hex.len(), 3 | 6) && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The overlay's word for `word`: itself, another name for it, or the only
/// one a single slip away.
fn known_word(word: &str) -> Option<&'static str> {
    let words = LOOK_WORDS.into_iter().chain(EXIT_WORDS).chain(AIMS);
    let known = words.map(|w| (w, w));
    let all: Vec<(&str, &'static str)> = known.chain(SAME_WORD).collect();
    if let Some((_, known)) = all.iter().find(|(name, _)| *name == word) {
        return Some(known);
    }
    if RESET_WORDS.contains(&word) {
        return None;
    }
    let mut near = all.iter().filter(|(name, _)| is_one_slip(word, name));
    let (_, known) = near.next()?;
    near.all(|(_, other)| other == known).then_some(*known)
}

/// Whether `typed` is `word` with one letter wrong, missing, extra or
/// swapped with the next. Short words are too close to each other to tell.
fn is_one_slip(typed: &str, word: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (typed.chars().collect(), word.chars().collect());
    if a.len() < 4 || b.len() < 4 || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[same..], &b[same..]);
    match (a, b) {
        ([x, y, a @ ..], [p, q, b @ ..]) if x == q && y == p && a == b => true,
        _ if a.len() == b.len() => a.get(1..) == b.get(1..),
        _ if a.len() > b.len() => a[1..] == *b,
        _ => *a == b[1..],
    }
}

fn random_look() -> Vec<String> {
    let mut dice = [0; RANDOM_LOOKS.len()];
    crate::crypto::os_random(&mut dice);
    let picks = RANDOM_LOOKS.iter().zip(dice);
    picks
        .map(|(words, die)| words[usize::from(die) % words.len()].to_string())
        .collect()
}

/// Whether a step's `overlay` (empty: every one) means the overlay `page`.
fn is_for(target: &str, page: &str) -> bool {
    target.is_empty() || target == page
}

/// A look put on for a while.
struct Mood {
    id: u64,
    target: String,
    /// A style's name, `Surprise me`, or `mine<n>` for one of the
    /// overlay's own.
    look: String,
    ends_at_ms: u64,
}

struct Cue {
    id: u64,
    target: String,
    emoji: String,
    how: &'static str,
    /// The chat line it flies from, 0 for none.
    line: u64,
}

/// A viewer's look: the words they typed, read by the overlay.
#[derive(Clone)]
struct Worn {
    /// When it changed, against the other changes.
    id: u64,
    platform: String,
    user: String,
    words: String,
}

/// Which overlays draw viewers' own looks and what of them, from the
/// steps that are on.
#[derive(Clone, Debug, PartialEq)]
struct Rule {
    target: String,
    parts: Vec<&'static str>,
}

#[derive(Default)]
struct Inner {
    last_id: u64,
    moods: Vec<Mood>,
    cues: VecDeque<Cue>,
    /// By `platform:login`.
    worn: BTreeMap<String, Worn>,
    rules: Vec<Rule>,
}

pub struct ChatLooks {
    inner: Mutex<Inner>,
    /// Feeds wait on it.
    news: watch::Sender<u64>,
    /// Tells the store there is a viewer's look to save.
    dirty: Arc<AtomicBool>,
}

/// What one page has heard so far, kept by its feed.
#[derive(Default)]
pub struct Heard {
    cues: u64,
    worn: u64,
    parts: Vec<&'static str>,
}

/// What a page has to hear now.
pub struct News {
    /// The look it wears for a while, Null for its own.
    pub mood: Value,
    pub cues: Value,
    /// Viewers whose look changed, for `wears_json`.
    worn: Vec<(String, Worn)>,
    can: Value,
}

impl News {
    pub fn has_worn(&self) -> bool {
        !self.worn.is_empty()
    }

    /// The changed looks of the viewers whose lines a page may show.
    pub fn wears_json(&self, viewers: &BTreeSet<String>) -> Value {
        let theirs = self
            .worn
            .iter()
            .filter(|(viewer, _)| viewers.contains(viewer))
            .map(|(_, worn)| {
                json::obj([
                    ("platform", json::str(&worn.platform)),
                    ("user", json::str(&worn.user)),
                    ("look", json::str(&worn.words)),
                    ("can", self.can.clone()),
                ])
            });
        Value::Arr(theirs.collect())
    }
}

/// A viewer as looks are kept: the same name on two platforms is two people.
pub fn viewer_id(platform: &str, login: &str) -> String {
    format!("{platform}:{}", super::viewers::login_key(login))
}

impl ChatLooks {
    /// With the viewers' looks from last time (`saved_json`).
    pub fn new(saved: Option<&Value>, dirty: Arc<AtomicBool>) -> ChatLooks {
        let mut inner = Inner::default();
        for entry in saved.and_then(Value::as_array).unwrap_or(&[]) {
            let text = |i: usize| entry.as_array()?.get(i)?.as_str();
            let (Some(viewer), Some(user), Some(words)) = (text(0), text(1), text(2)) else {
                continue;
            };
            let Some((platform, _)) = viewer.split_once(':') else {
                continue;
            };
            inner.last_id += 1;
            let worn = Worn {
                id: inner.last_id,
                platform: platform.to_string(),
                user: user.to_string(),
                words: words.to_string(),
            };
            inner.worn.insert(viewer.to_string(), worn);
        }
        ChatLooks {
            news: watch::Sender::new(inner.last_id),
            inner: Mutex::new(inner),
            dirty,
        }
    }

    /// The viewers' looks to save, oldest change first.
    pub fn saved_json(&self) -> Value {
        let inner = self.inner.lock();
        let kept = |(_, worn): &(&String, &Worn)| !worn.words.is_empty();
        let mut all: Vec<_> = inner.worn.iter().filter(kept).collect();
        all.sort_by_key(|(_, worn)| worn.id);
        let entry = |(viewer, worn): (&String, &Worn)| {
            Value::Arr([viewer, &worn.user, &worn.words].map(json::str).into())
        };
        Value::Arr(all.into_iter().map(entry).collect())
    }

    /// Change something under a new id, and wake the feeds.
    fn change(&self, with: impl FnOnce(&mut Inner, u64)) {
        let id = {
            let mut inner = self.inner.lock();
            inner.last_id += 1;
            let id = inner.last_id;
            with(&mut inner, id);
            id
        };
        self.news.send_replace(id);
    }

    /// Put `look` on for `seconds`. The last one put on is the one seen;
    /// one it covered comes back if it still has time left.
    pub fn put_on(&self, target: &str, look: &str, seconds: u64, now_ms: u64) {
        let ends_at_ms = now_ms + seconds.clamp(1, MAX_SECONDS) * 1000;
        self.change(|inner, id| {
            // The same overlays again: it replaces, so pressing twice
            // doesn't leave the first one waiting underneath.
            inner
                .moods
                .retain(|m| m.ends_at_ms > now_ms && m.target != target);
            inner.moods.push(Mood {
                id,
                target: target.to_string(),
                look: one_line(look, MAX_EMOJI * 4),
                ends_at_ms,
            });
        });
    }

    /// Back to the saved look, before its time is up.
    pub fn take_off(&self, target: &str) {
        self.change(|inner, _| {
            inner
                .moods
                .retain(|m| !(target.is_empty() || m.target == target));
        });
    }

    /// Fly `emoji` over the screen, from the chat line `line` when it is
    /// still up.
    pub fn fly(&self, target: &str, emoji: &str, how: &str, line: u64) {
        let how = WAYS.into_iter().find(|w| *w == how).unwrap_or(WAYS[0]);
        self.change(|inner, id| {
            if inner.cues.len() >= KEEP_CUES {
                inner.cues.pop_front();
            }
            inner.cues.push_back(Cue {
                id,
                target: target.to_string(),
                emoji: one_line(emoji, MAX_EMOJI),
                how,
                line,
            });
        });
    }

    /// The look a viewer picked, or none to go back to everyone's.
    pub fn wear(&self, platform: &str, login: &str, user: &str, words: &str) {
        let viewer = viewer_id(platform, login);
        let words = one_line(words, MAX_WORDS).trim().to_lowercase();
        self.change(|inner, id| {
            if inner.worn.len() >= MAX_WORN && !inner.worn.contains_key(&viewer) {
                let oldest = inner.worn.iter().min_by_key(|(_, worn)| worn.id);
                if let Some(oldest) = oldest.map(|(viewer, _)| viewer.clone()) {
                    inner.worn.remove(&oldest);
                }
            }
            // Kept even without words, though never saved: a page showing
            // this viewer has to hear that their look is gone.
            let worn = Worn {
                id,
                platform: platform.to_string(),
                user: super::chat_log::shown_name(user),
                words,
            };
            inner.worn.insert(viewer, worn);
        });
        self.dirty.store(true, Ordering::Relaxed);
    }

    /// Which steps are on now: an integration switched off takes its
    /// viewers' looks off the stream at once, and brings them back.
    pub fn allow(&self, integrations: &[Arc<Integration>]) {
        let mut rules: Vec<Rule> = Vec::new();
        for handler in integrations
            .iter()
            .filter(|i| i.enabled)
            .flat_map(|i| i.handlers.iter().filter(|h| h.enabled))
        {
            visit_steps(&handler.steps, &mut |step| {
                if step.enabled
                    && step.kind == StepKind::ChatLook
                    && step.param("action") == "viewer"
                {
                    rules.push(rule_of(step));
                }
            });
        }
        if self.inner.lock().rules != rules {
            self.change(|inner, _| inner.rules = rules);
        }
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.news.subscribe()
    }

    /// Where a page that opens now starts: nothing that already flew, and
    /// every look (it may be back from a dropped connection).
    pub fn listen(&self) -> Heard {
        Heard {
            cues: self.inner.lock().last_id,
            ..Heard::default()
        }
    }

    /// The look and what may be changed, for a line `viewer` wrote.
    pub fn of(&self, viewer: &str, page: &str) -> Option<(String, Value)> {
        let inner = self.inner.lock();
        let worn = inner.worn.get(viewer).filter(|w| !w.words.is_empty())?;
        let parts = inner.parts_for(page);
        (!parts.is_empty()).then(|| (worn.words.clone(), parts_json(&parts)))
    }

    /// What `page` has to hear since `heard`: the look it wears for now,
    /// what flies, and which viewers' looks changed.
    pub fn news(&self, page: &str, heard: &mut Heard, now_ms: u64) -> News {
        let inner = self.inner.lock();
        let mood = inner
            .moods
            .iter()
            .rfind(|m| m.ends_at_ms > now_ms && is_for(&m.target, page));
        let mood = mood.map_or(Value::Null, |m| {
            json::obj([
                ("id", Value::Num(m.id as f64)),
                ("look", json::str(&m.look)),
                ("ends_at_ms", Value::Num(m.ends_at_ms as f64)),
            ])
        });
        let cues = inner
            .cues
            .iter()
            .filter(|c| c.id > heard.cues && is_for(&c.target, page))
            .map(|c| {
                json::obj([
                    ("emoji", json::str(&c.emoji)),
                    ("how", json::str(c.how)),
                    ("line", Value::Num(c.line as f64)),
                ])
            });
        let cues = Value::Arr(cues.collect());
        let parts = inner.parts_for(page);
        // Viewers may change other things than before: every look is new.
        let since = if parts == heard.parts { heard.worn } else { 0 };
        let worn = inner
            .worn
            .iter()
            .filter(|(_, worn)| worn.id > since)
            .map(|(viewer, worn)| (viewer.clone(), worn.clone()))
            .collect();
        let news = News {
            mood,
            cues,
            worn,
            can: parts_json(&parts),
        };
        *heard = Heard {
            cues: inner.last_id,
            worn: inner.last_id,
            parts,
        };
        news
    }
}

impl Inner {
    /// What viewers may change on `page`: everything any step lets them.
    fn parts_for(&self, page: &str) -> Vec<&'static str> {
        let allowed = |part: &&str| {
            self.rules
                .iter()
                .any(|r| is_for(&r.target, page) && r.parts.contains(part))
        };
        PARTS.into_iter().filter(allowed).collect()
    }
}

fn rule_of(step: &Step) -> Rule {
    let can: Vec<&str> = step.param("can").split(',').map(str::trim).collect();
    Rule {
        target: step.param("overlay").trim().to_string(),
        parts: PARTS.into_iter().filter(|p| can.contains(p)).collect(),
    }
}

fn parts_json(parts: &[&str]) -> Value {
    Value::Arr(parts.iter().map(|p| json::str(*p)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looks() -> ChatLooks {
        ChatLooks::new(None, Default::default())
    }

    fn viewer_step(overlay: &str, can: &str) -> Step {
        let params = [("action", "viewer"), ("overlay", overlay), ("can", can)];
        Step::new(StepKind::ChatLook, &params)
    }

    fn with_steps(steps: Vec<Step>, enabled: bool) -> Vec<Arc<Integration>> {
        let mut made = super::super::presets::build("viewer_looks", "a".into(), "").unwrap();
        made.enabled = enabled;
        made.handlers[0].steps = steps;
        vec![Arc::new(made)]
    }

    fn look_of(news: &News) -> String {
        news.mood.str_or("look", "").to_string()
    }

    #[test]
    fn a_covered_mood_comes_back_and_every_mood_ends() {
        let looks = looks();
        let mut heard = looks.listen();
        looks.put_on("", "Neon", 60, 0);
        looks.put_on("game", "Cozy", 10, 0);
        assert_eq!(look_of(&looks.news("game", &mut heard, 1)), "Cozy");
        assert_eq!(look_of(&looks.news("other", &mut heard, 1)), "Neon");
        assert_eq!(look_of(&looks.news("game", &mut heard, 10_000)), "Neon");
        assert_eq!(looks.news("game", &mut heard, 60_000).mood, Value::Null);
        looks.put_on("", "Neon", 60, 0);
        looks.take_off("");
        assert_eq!(looks.news("game", &mut heard, 1).mood, Value::Null);
    }

    #[test]
    fn a_look_is_read_the_way_viewers_type_it() {
        let look = |words: &str| Asked::Look(words.to_string());
        for (said, asked) in [
            ("pink glow", look("pink glow")),
            ("Make my messages PINK, with glow!", look("pink glow")),
            ("rosa con brillo", look("pink glow")),
            ("marrón pequeño", look("brown small")),
            ("purpel glwo", look("purple glow")),
            ("navy text gold", look("navy text gold")),
            ("#F0A big", look("#f0a big")),
            ("glitch, out burn", look("glitch out burn")),
            ("burn", look("out burn")),
            ("reset", Asked::Reset),
            ("RESET pls", Asked::Reset),
            ("text", Asked::Unknown),
            ("hello there", Asked::Unknown),
            ("#nothex", Asked::Unknown),
        ] {
            assert_eq!(read_words(said), asked, "{said}");
        }
    }

    #[test]
    fn a_random_look_is_one_the_overlay_can_read() {
        for _ in 0..50 {
            let Asked::Look(words) = read_words("random") else {
                panic!("random is a look");
            };
            assert_eq!(words.split(' ').count(), RANDOM_LOOKS.len());
            assert_eq!(read_words(&words), Asked::Look(words));
        }
    }

    #[test]
    fn an_emoji_flies_once_and_only_on_its_overlay() {
        let looks = looks();
        looks.fly("", "x", "float", 0);
        let mut heard = looks.listen();
        looks.fly("game", "\u{1f389}", "nonsense", 7);
        let news = looks.news("game", &mut heard, 0).cues.to_json();
        assert_eq!(news, r#"[{"emoji":"🎉","how":"float","line":7}]"#);
        assert_eq!(looks.news("game", &mut heard, 0).cues.to_json(), "[]");
        let mut other = Heard::default();
        assert_eq!(
            looks
                .news("other", &mut other, 0)
                .cues
                .to_json()
                .matches("emoji")
                .count(),
            1
        );
    }

    #[test]
    fn a_viewers_look_shows_only_while_a_step_lets_it() {
        let looks = looks();
        let here = BTreeSet::from(["kick:ana".to_string()]);
        looks.wear("kick", "Ana", "Ana", "PINK glow");
        assert!(looks.of("kick:ana", "game").is_none(), "no step is on");
        let mut heard = looks.listen();
        looks.news("game", &mut heard, 0);
        looks.allow(&with_steps(
            vec![viewer_step("game", "font, colour,junk")],
            true,
        ));
        let news = looks.news("game", &mut heard, 0);
        assert_eq!(
            news.wears_json(&here).to_json(),
            r#"[{"platform":"kick","user":"Ana","look":"pink glow","can":["colour","font"]}]"#
        );
        assert_eq!(news.wears_json(&BTreeSet::new()).to_json(), "[]");
        assert!(looks.of("kick:ana", "game").is_some());
        assert!(looks.of("twitch:ana", "game").is_none(), "someone else");
        assert!(looks.of("kick:ana", "other").is_none(), "another overlay");
        looks.allow(&with_steps(vec![viewer_step("game", "font")], false));
        assert!(looks.of("kick:ana", "game").is_none(), "switched off");
        assert!(
            looks.news("game", &mut heard, 0).has_worn(),
            "pages hear it"
        );
    }

    #[test]
    fn looks_are_saved_and_a_reset_is_forgotten() {
        let looks = looks();
        looks.wear("twitch", "bo", "Bo", "navy");
        looks.wear("twitch", "cy", "Cy", "red");
        looks.wear("twitch", "cy", "Cy", "");
        let saved = looks.saved_json();
        assert_eq!(saved.to_json(), r#"[["twitch:bo","Bo","navy"]]"#);
        let again = ChatLooks::new(Some(&saved), Default::default());
        assert_eq!(again.saved_json(), saved);
        let broken = json::parse(r#"[1,["x"],["noplatform","a","b"],{}]"#).unwrap();
        assert_eq!(
            ChatLooks::new(Some(&broken), Default::default())
                .saved_json()
                .to_json(),
            "[]"
        );
    }

    #[test]
    fn the_longest_unchanged_look_makes_room() {
        let looks = looks();
        for n in 0..=MAX_WORN {
            looks.wear("twitch", &format!("v{n}"), "V", "red");
        }
        let saved = looks.saved_json();
        let saved = saved.as_array().unwrap();
        assert_eq!(saved.len(), MAX_WORN);
        assert_eq!(saved[0].as_array().unwrap()[0].as_str(), Some("twitch:v1"));
    }
}
