//! The phone deck's layout: tabs of tiles on a 4-column grid, and how the
//! whole deck looks. The phone page edits it and sends it back whole;
//! `sanitize` keeps only what the page can draw, within bounds, so a broken
//! or hostile page can't bloat the config or smuggle in anything else.
//!
//! Also the starts the phone offers (templates built from the scenes OBS
//! has) and the ready-made keys, with the integrations they run.

use crate::integrations::model::{
    is_deck_color, Handler, Integration, Step, StepKind, Trigger, MAX_INTEGRATIONS,
};
use crate::json::{self, Value};

/// Columns on the grid. Rows grow downwards.
pub const COLS: u64 = 4;
pub const MAX_TABS: usize = 8;
pub const MAX_TILES: usize = 48;
/// Tallest a tile gets, and the lowest row one may start on.
const MAX_H: u64 = 8;
const MAX_ROW: u64 = 80;
const MAX_LABEL: usize = 40;
const MAX_TAB_NAME: usize = 20;
const MAX_SRC: usize = 100;
const MAX_ID: usize = 24;
/// Longest saved deck, in bytes of JSON: 8 full tabs fit with room.
pub const MAX_DECK_LEN: usize = 96 * 1024;
/// The folder keys' integrations are made in, on the PC.
pub const KEYS_FOLDER: &str = "Phone deck keys";

/// Each tile type and the smallest size it reads at, in cells.
const TYPES: [(&str, u64, u64); 11] = [
    ("key", 1, 1),
    ("toggle", 1, 1),
    ("scene", 1, 1),
    ("counter", 1, 1),
    ("timer", 1, 1),
    ("goal", 1, 1),
    ("value", 1, 1),
    ("delay", 2, 1),
    ("alerts", 2, 2),
    ("chat", 2, 2),
    ("mixer", 2, 2),
];

/// The whole deck's look: each setting and its choices, default first.
const LOOK: [(&str, &[&str]); 5] = [
    ("keys", &["mixed", "glow", "flat", "solid"]),
    ("icons", &["line", "bold", "duo", "badge"]),
    ("corners", &["round", "soft", "square"]),
    ("press", &["pop", "ripple", "light"]),
    ("motion", &["full", "calm", "off"]),
];

/// What a key does when its integration answers back, default first.
const EFFECTS: [&str; 3] = ["glow", "pulse", "bounce"];
/// How a goal draws, default first.
const GOAL_VIEWS: [&str; 4] = ["ring", "bar", "blocks", "num"];
/// How big a Chat panel's text is, and how it marks each line's platform,
/// default first.
const CHAT_DENSITY: [&str; 3] = ["comfy", "compact", "large"];
const CHAT_MARK: [&str; 3] = ["icon", "line", "off"];
/// Keys that drive the delay themselves, without an integration.
const DELAY_ACTS: [&str; 2] = ["on", "cut"];

/// `a-z`, `0-9`, `_` and `-`: safe as a DOM id and in a URL.
fn valid_token(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn clip_text(s: &str, max: usize) -> String {
    s.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect()
}

fn pick<'a>(asked: &str, choices: &[&'a str]) -> &'a str {
    choices
        .iter()
        .find(|c| **c == asked)
        .copied()
        .unwrap_or(choices[0])
}

/// The deck as the page sent it, kept to what it can draw. Tabs or tiles
/// that don't read are dropped; values out of range are pulled back in.
pub fn sanitize(deck: &Value) -> Result<Value, String> {
    let tabs = deck
        .get("tabs")
        .and_then(Value::as_array)
        .ok_or("the deck has no tabs")?;
    let mut tab_ids: Vec<String> = Vec::new();
    let mut tile_ids: Vec<String> = Vec::new();
    let mut kept_tabs = Vec::new();
    for tab in tabs.iter().take(MAX_TABS) {
        let id = tab.str_or("id", "");
        if !valid_token(id, MAX_ID) || tab_ids.iter().any(|t| t == id) {
            continue;
        }
        tab_ids.push(id.to_string());
        let name = match clip_text(tab.str_or("name", ""), MAX_TAB_NAME) {
            n if n.is_empty() => "Tab".to_string(),
            n => n,
        };
        let tiles = tab.get("tiles").and_then(Value::as_array).unwrap_or(&[]);
        let kept_tiles: Vec<Value> = tiles
            .iter()
            .take(MAX_TILES)
            .filter_map(|t| sanitize_tile(t, &mut tile_ids))
            .collect();
        kept_tabs.push(json::obj([
            ("id", json::str(id)),
            ("name", json::str(name)),
            ("icon", json::str(icon_or(tab.str_or("icon", ""), "bolt"))),
            ("tiles", Value::Arr(kept_tiles)),
        ]));
    }
    if kept_tabs.is_empty() {
        return Err("the deck needs at least one tab".to_string());
    }
    let look = deck.get("look");
    let look_fields = LOOK.map(|(name, choices)| {
        let asked = look.map_or("", |l| l.str_or(name, ""));
        (name, json::str(pick(asked, choices)))
    });
    let clean = json::obj([
        ("v", Value::Num(1.0)),
        ("look", json::obj(look_fields)),
        ("tabs", Value::Arr(kept_tabs)),
    ]);
    if clean.to_json().len() > MAX_DECK_LEN {
        return Err("the deck is too big to save".to_string());
    }
    Ok(clean)
}

fn icon_or<'a>(asked: &'a str, default: &'a str) -> &'a str {
    let plain = asked.len() <= 16
        && !asked.is_empty()
        && asked
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if plain {
        asked
    } else {
        default
    }
}

fn sanitize_tile(tile: &Value, seen: &mut Vec<String>) -> Option<Value> {
    let id = tile.str_or("id", "");
    let kind = tile.str_or("type", "");
    let &(kind, min_w, min_h) = TYPES.iter().find(|(t, ..)| *t == kind)?;
    if !valid_token(id, MAX_ID) || seen.iter().any(|s| s == id) {
        return None;
    }
    seen.push(id.to_string());
    let w = tile.u64_or("w", min_w).clamp(min_w, COLS);
    let h = tile.u64_or("h", min_h).clamp(min_h, MAX_H);
    let x = tile.u64_or("x", 0).min(COLS - w);
    let y = tile.u64_or("y", 0).min(MAX_ROW);
    let color = match tile.str_or("color", "") {
        c if is_deck_color(c) => c,
        _ => "cyan",
    };
    let ig = match tile.str_or("ig", "") {
        i if crate::integrations::model::valid_id(i) => i,
        _ => "",
    };
    let act = match tile.str_or("act", "") {
        a if kind == "key" && DELAY_ACTS.contains(&a) => a,
        _ => "",
    };
    let mut clean = json::obj([
        ("id", json::str(id)),
        ("type", json::str(kind)),
        ("x", Value::Num(x as f64)),
        ("y", Value::Num(y as f64)),
        ("w", Value::Num(w as f64)),
        ("h", Value::Num(h as f64)),
        (
            "label",
            json::str(clip_text(tile.str_or("label", ""), MAX_LABEL)),
        ),
        ("icon", json::str(icon_or(tile.str_or("icon", ""), "bolt"))),
        ("color", json::str(color)),
        ("fx", json::str(pick(tile.str_or("fx", ""), &EFFECTS))),
        ("viz", json::str(pick(tile.str_or("viz", ""), &GOAL_VIEWS))),
        ("hold", Value::Bool(tile.bool_or("hold", false))),
        ("ig", json::str(ig)),
        ("act", json::str(act)),
        ("src", json::str(clip_text(tile.str_or("src", ""), MAX_SRC))),
    ]);
    let Value::Obj(fields) = &mut clean else {
        return None;
    };
    // A picture or an emoji in place of the icon, only when there is one,
    // so a plain deck stays as small as it was.
    let img = tile.str_or("img", "");
    if super::icons::valid_name(img) {
        fields.push(("img".to_string(), json::str(img)));
    } else if let Some(emoji) = emoji_or_none(tile.str_or("emoji", "")) {
        fields.push(("emoji".to_string(), json::str(emoji)));
    }
    // Only a Chat panel has these.
    if kind == "chat" {
        let density = pick(tile.str_or("density", ""), &CHAT_DENSITY);
        let mark = pick(tile.str_or("mark", ""), &CHAT_MARK);
        fields.push(("density".to_string(), json::str(density)));
        fields.push(("mark".to_string(), json::str(mark)));
        fields.push((
            "hidecmd".to_string(),
            Value::Bool(tile.bool_or("hidecmd", false)),
        ));
    }
    Some(clean)
}

/// A key's emoji: one, flags and families too, and never letters, markup
/// or a sentence.
fn emoji_or_none(asked: &str) -> Option<&str> {
    let emoji = asked.trim();
    let fits = !emoji.is_empty() && emoji.len() <= 32 && emoji.chars().count() <= 8;
    let pictographic = emoji
        .chars()
        .all(|c| !c.is_ascii() && !c.is_control() && !c.is_whitespace() && !c.is_alphabetic());
    (fits && pictographic).then_some(emoji)
}

/// Find a tile by id anywhere on the deck.
pub fn find_tile<'a>(deck: &'a Value, tile_id: &str) -> Option<&'a Value> {
    deck.get("tabs")?
        .as_array()?
        .iter()
        .filter_map(|tab| tab.get("tiles").and_then(Value::as_array))
        .flatten()
        .find(|t| t.str_or("id", "") == tile_id)
}

/// Every tile on the deck, for the feed to see what it has to send.
pub fn tiles(deck: &Value) -> impl Iterator<Item = &Value> {
    deck.get("tabs")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|tab| tab.get("tiles").and_then(Value::as_array))
        .flatten()
}

/// The names of the deck's keys, by the integration each runs, for the
/// builder to say "Phone deck key: Clip". A key with no name is "a key".
pub fn key_names(deck_text: &str) -> Value {
    let deck = json::parse(deck_text).unwrap_or(Value::Null);
    let mut names: Vec<(String, Value)> = Vec::new();
    for tile in tiles(&deck) {
        let ig = tile.str_or("ig", "");
        if ig.is_empty() {
            continue;
        }
        let name = match tile.str_or("label", "").trim() {
            "" => "a key",
            label => label,
        };
        match names.iter_mut().find(|(id, _)| id == ig) {
            Some((_, Value::Arr(list))) => list.push(json::str(name)),
            _ => names.push((ig.to_string(), Value::Arr(vec![json::str(name)]))),
        }
    }
    Value::Obj(names)
}

// ---- Keys put there from an integration's own editor ----

pub fn new_tile_id() -> String {
    format!("t{}", &crate::crypto::random_token()[..10])
}

/// What saving an integration does to its keys on the deck.
pub enum KeyChange<'a> {
    /// One more key, on the first tab with room.
    Put,
    /// No key runs it any more.
    Remove,
    /// Keys still called what the integration was called follow its new name.
    Rename(&'a str),
}

/// The deck after `change` to the keys that run integration `id`, now
/// called `name`. No deck yet: one starts with the delay keys.
pub fn with_key(
    deck_text: &str,
    id: &str,
    name: &str,
    change: KeyChange,
    new_id: &mut dyn FnMut() -> String,
) -> Result<String, String> {
    let mut deck = match json::parse(deck_text) {
        Ok(deck) => deck,
        Err(_) => empty_deck(new_id),
    };
    let label = clip_text(name, MAX_LABEL);
    let mut pages: Vec<&mut Vec<Value>> = tabs_mut(&mut deck).collect();
    match change {
        KeyChange::Put => {
            let page = pages
                .iter_mut()
                .find(|tiles| tiles.len() < MAX_TILES)
                .ok_or("your phone deck is full: take a key off it first")?;
            let (x, y) = free_cell(page);
            page.push(json::obj([
                ("id", json::str(new_id())),
                ("type", json::str("key")),
                ("x", Value::Num(x as f64)),
                ("y", Value::Num(y as f64)),
                ("label", json::str(label)),
                ("color", json::str("violet")),
                ("ig", json::str(id)),
            ]));
        }
        KeyChange::Remove => pages
            .iter_mut()
            .for_each(|tiles| tiles.retain(|t| t.str_or("ig", "") != id)),
        KeyChange::Rename(old) => {
            let old = clip_text(old, MAX_LABEL);
            let named = pages.iter_mut().flat_map(|tiles| tiles.iter_mut());
            for tile in named.filter(|t| t.str_or("ig", "") == id && t.str_or("label", "") == old) {
                if let Value::Obj(fields) = tile {
                    fields.retain(|(name, _)| name != "label");
                    fields.push(("label".to_string(), json::str(&label)));
                }
            }
        }
    }
    sanitize(&deck).map(|clean| clean.to_json())
}

/// Each tab's tiles, to change.
fn tabs_mut(deck: &mut Value) -> impl Iterator<Item = &mut Vec<Value>> {
    field_mut(deck, "tabs")
        .into_iter()
        .flatten()
        .filter_map(|tab| field_mut(tab, "tiles"))
}

fn field_mut<'a>(value: &'a mut Value, name: &str) -> Option<&'a mut Vec<Value>> {
    let Value::Obj(fields) = value else {
        return None;
    };
    match fields.iter_mut().find(|(n, _)| n == name) {
        Some((_, Value::Arr(list))) => Some(list),
        _ => None,
    }
}

/// The first cell no tile covers, row by row, as the phone picks it.
fn free_cell(tiles: &[Value]) -> (u64, u64) {
    let covers = |t: &Value, x: u64, y: u64| {
        let (left, top) = (t.u64_or("x", 0), t.u64_or("y", 0));
        (left..left + t.u64_or("w", 1)).contains(&x) && (top..top + t.u64_or("h", 1)).contains(&y)
    };
    (0..=MAX_ROW)
        .flat_map(|y| (0..COLS).map(move |x| (x, y)))
        .find(|&(x, y)| !tiles.iter().any(|t| covers(t, x, y)))
        .unwrap_or((0, MAX_ROW))
}

// ---- Ready-made keys ----

/// A key InstantClone can make on its own: the integration it runs, with
/// the key's look. `src` names an OBS source for the mute and camera keys.
pub struct Ready {
    pub id: String,
    pub kind: &'static str,
    pub label: String,
    pub icon: &'static str,
    pub color: &'static str,
    pub hold: bool,
}

/// What can be made right now: the plain keys, plus a mute and a camera key
/// for the sources OBS has that look like a mic or a camera.
pub fn ready_list(sources: &[String]) -> Vec<Ready> {
    let key = |id: &str, label: &str, icon, color| Ready {
        id: id.to_string(),
        kind: "key",
        label: label.to_string(),
        icon,
        color,
        hold: false,
    };
    let mut list = vec![
        key("clip", "Clip it", "clip", "violet"),
        key("replay", "Save replay", "replay", "violet"),
        key("highlight", "Highlight", "star", "amber"),
    ];
    if let Some(mic) = find_source(sources, MIC_WORDS) {
        list.push(Ready {
            id: format!("mute:{mic}"),
            kind: "toggle",
            label: "Mute mic".to_string(),
            icon: "mic",
            color: "red",
            hold: false,
        });
    }
    if let Some(cam) = find_source(sources, CAMERA_WORDS) {
        list.push(Ready {
            id: format!("camera:{cam}"),
            kind: "toggle",
            label: "Camera".to_string(),
            icon: "camera",
            color: "green",
            hold: false,
        });
    }
    list.push(key("new", "New key", "bolt", "cyan"));
    list
}

fn find_source<'a>(sources: &'a [String], words: &[&str]) -> Option<&'a str> {
    sources
        .iter()
        .find(|s| {
            let lower = s.to_lowercase();
            words.iter().any(|w| lower.contains(w))
        })
        .map(String::as_str)
}

impl Ready {
    pub fn to_json(&self) -> Value {
        json::obj([
            ("id", json::str(&self.id)),
            ("type", json::str(self.kind)),
            ("label", json::str(&self.label)),
            ("icon", json::str(self.icon)),
            ("color", json::str(self.color)),
            ("hold", Value::Bool(self.hold)),
        ])
    }
}

/// A key's own button handler: a Stream Deck address comes with it, so the
/// same integration also works from a Stream Deck.
fn key_handler(steps: Vec<Step>) -> Handler {
    Handler {
        enabled: true,
        trigger: Trigger::Shortcut {
            hotkey: String::new(),
            midi: String::new(),
            token: crate::crypto::random_token()[..32].to_string(),
            only_live: false,
        },
        steps,
    }
}

fn said(text: &str) -> Step {
    Step::new(
        StepKind::DeckKey,
        &[("action", "label"), ("text", text), ("seconds", "2")],
    )
}

/// `{deck_on}` is yes: `on`, otherwise `off`. A toggle key passes it.
fn when_on(on: Step, off: Step) -> Step {
    let mut check = Step::new(
        StepKind::If,
        &[("left", "{deck_on}"), ("op", "is"), ("right", "yes")],
    );
    check.then = vec![on];
    check.otherwise = vec![off];
    check
}

fn obs(action: &str, source: &str) -> Step {
    Step::new(StepKind::Obs, &[("action", action), ("source", source)])
}

/// The integration a ready-made key runs, or None for an unknown one.
pub fn build_ready(ready_id: &str, id: String) -> Option<Integration> {
    let (name, cooldown_ms, steps) = match ready_id.split_once(':') {
        Some(("mute", source)) => (
            "Mute mic",
            0,
            vec![when_on(obs("mute", source), obs("unmute", source))],
        ),
        Some(("camera", source)) => (
            "Camera",
            0,
            vec![when_on(obs("hide", source), obs("show", source))],
        ),
        Some(_) => return None,
        None => match ready_id {
            "clip" => {
                let mut clip = crate::integrations::presets::build("clip_button", id, "")?;
                clip.name = "Clip it".to_string();
                clip.folder = KEYS_FOLDER.to_string();
                clip.handlers[0] = key_handler(clip.handlers[0].steps.clone());
                // The preset starts off while its button has no address;
                // with the key's token it is complete.
                clip.enabled = clip.validate().is_empty();
                return Some(clip);
            }
            // Twitch refuses markers seconds apart anyway.
            "replay" => (
                "Save replay",
                3_000,
                vec![obs("replay_save", ""), said("Saved")],
            ),
            "highlight" => (
                "Highlight",
                10_000,
                vec![
                    Step::new(StepKind::Marker, &[("description", "Highlight")]),
                    said("Marked"),
                ],
            ),
            "new" => ("New key", 0, Vec::new()),
            _ => return None,
        },
    };
    Some(Integration {
        id,
        name: name.to_string(),
        folder: KEYS_FOLDER.to_string(),
        enabled: true,
        preset: String::new(),
        cooldown_ms,
        quiet: None,
        handlers: vec![key_handler(steps)],
    })
}

/// Whether `count` more integrations still fit.
pub fn room_for(existing: usize, count: usize) -> bool {
    existing + count <= MAX_INTEGRATIONS
}

// ---- Templates ----

/// A start the phone offers on its first visit.
pub struct Template {
    pub id: &'static str,
    pub name: &'static str,
    /// Scene keywords it turns into scene keys, in order.
    scenes: &'static [&'static [&'static str]],
}

pub const TEMPLATES: [Template; 3] = [
    Template {
        id: "chat",
        name: "Just chatting",
        scenes: &[
            &["chat", "talk"],
            &["brb", "be right back", "break", "pause"],
            &["end", "outro", "bye"],
        ],
    },
    Template {
        id: "fps",
        name: "FPS",
        scenes: &[
            &["game", "play"],
            &["brb", "be right back", "break", "pause"],
        ],
    },
    Template {
        id: "irl",
        name: "IRL",
        scenes: &[
            &["irl", "outside", "walk", "camera", "cam"],
            &["brb", "be right back", "break", "pause"],
        ],
    },
];

/// The OBS scene each of the template's keywords found, in order.
pub fn matched_scenes(template: &Template, scenes: &[String]) -> Vec<Option<String>> {
    template
        .scenes
        .iter()
        .map(|words| find_source(scenes, words).map(str::to_string))
        .collect()
}

/// A tile in a template, before it has an id.
struct Place {
    kind: &'static str,
    at: (u64, u64, u64, u64),
    label: String,
    icon: &'static str,
    color: &'static str,
    extra: Vec<(&'static str, Value)>,
}

fn place(kind: &'static str, at: (u64, u64, u64, u64), label: &str, icon: &'static str) -> Place {
    Place {
        kind,
        at,
        label: label.to_string(),
        icon,
        color: "cyan",
        extra: Vec::new(),
    }
}

impl Place {
    fn color(mut self, color: &'static str) -> Place {
        self.color = color;
        self
    }

    fn with(mut self, key: &'static str, value: Value) -> Place {
        self.extra.push((key, value));
        self
    }

    fn to_tile(&self, id: String) -> Value {
        let (x, y, w, h) = self.at;
        let mut fields = vec![
            ("id".to_string(), json::str(id)),
            ("type".to_string(), json::str(self.kind)),
            ("x".to_string(), Value::Num(x as f64)),
            ("y".to_string(), Value::Num(y as f64)),
            ("w".to_string(), Value::Num(w as f64)),
            ("h".to_string(), Value::Num(h as f64)),
            ("label".to_string(), json::str(&self.label)),
            ("icon".to_string(), json::str(self.icon)),
            ("color".to_string(), json::str(self.color)),
        ];
        fields.extend(self.extra.iter().map(|(k, v)| (k.to_string(), v.clone())));
        Value::Obj(fields)
    }
}

/// What a template asks for: the ready keys to make (by ready id), and the
/// tiles of its Live tab with `ig` filled from them by `ready` order.
pub struct Plan {
    pub ready: Vec<String>,
    live: Vec<Place>,
    /// Which `live` tile runs which entry of `ready`.
    binds: Vec<(usize, usize)>,
    scenes: Vec<String>,
}

/// A tile, and the ready key it runs if any.
type Slot = (Place, Option<String>);

impl Plan {
    fn put(&mut self, (place, ready): Slot) {
        if let Some(id) = ready {
            let r = match self.ready.iter().position(|r| *r == id) {
                Some(r) => r,
                None => {
                    self.ready.push(id);
                    self.ready.len() - 1
                }
            };
            self.binds.push((self.live.len(), r));
        }
        self.live.push(place);
    }

    /// The first free row under everything placed so far.
    fn bottom(&self) -> u64 {
        self.live.iter().map(|p| p.at.1 + p.at.3).max().unwrap_or(0)
    }

    /// Wide keys two to a row; an odd last one takes the whole row, so the
    /// deck stays a clean block.
    fn pairs(&mut self, slots: Vec<Slot>) {
        let top = self.bottom();
        let count = slots.len();
        for (i, (mut place, ready)) in slots.into_iter().enumerate() {
            let i = i as u64;
            let alone = count % 2 == 1 && i as usize == count - 1;
            place.at = if alone {
                (0, top + i / 2, 4, 1)
            } else {
                ((i % 2) * 2, top + i / 2, 2, 1)
            };
            self.put((place, ready));
        }
    }

    /// Each Live tile as [x, y, w, h, color]: the template picker draws it.
    pub fn cells(&self) -> Value {
        let cell = |p: &Place| {
            let (x, y, w, h) = p.at;
            let nums = [x, y, w, h].map(|n| Value::Num(n as f64));
            let mut all: Vec<Value> = nums.into();
            all.push(json::str(p.color));
            Value::Arr(all)
        };
        Value::Arr(self.live.iter().map(cell).collect())
    }
}

/// Words that find a mic or a camera among OBS's sources.
const MIC_WORDS: &[&str] = &["mic", "micro"];
const CAMERA_WORDS: &[&str] = &["cam", "webcam", "facecam"];
/// Scene keys a template puts on its Live tab; the rest go to Scenes.
const LIVE_SCENES: usize = 4;
/// Up to this many scenes, the Scenes tab gives each a full-width row, a list
/// that fills the screen; more go two to a row.
const SCENE_LIST_MAX: usize = 6;

fn ready_slot(place: Place, ready: &str) -> Slot {
    (place, Some(ready.to_string()))
}

fn clip_slot(at: (u64, u64, u64, u64)) -> Slot {
    ready_slot(place("key", at, "Clip it", "clip").color("violet"), "clip")
}

fn replay_slot(at: (u64, u64, u64, u64)) -> Slot {
    let key = place("key", at, "Save replay", "replay").color("violet");
    ready_slot(key, "replay")
}

fn highlight_slot(at: (u64, u64, u64, u64)) -> Slot {
    ready_slot(
        place("key", at, "Highlight", "star").color("amber"),
        "highlight",
    )
}

fn mic_slot(source: &str) -> Slot {
    let key = place("toggle", (0, 0, 2, 1), "Mute mic", "mic").color("red");
    ready_slot(key, &format!("mute:{source}"))
}

fn camera_slot(source: &str) -> Slot {
    let key = place("toggle", (0, 0, 2, 1), "Camera", "camera").color("green");
    ready_slot(key, &format!("camera:{source}"))
}

fn scene_tile(name: &str, at: (u64, u64, u64, u64)) -> Place {
    place("scene", at, name, "layers").with("src", json::str(name))
}

fn delay_keys(row: u64) -> [Place; 2] {
    [
        place("key", (0, row, 2, 1), "Arm delay", "shield").with("act", json::str("on")),
        place("key", (2, row, 2, 1), "Cut now", "bolt")
            .color("red")
            .with("act", json::str("cut"))
            .with("hold", Value::Bool(true)),
    ]
}

/// The template's deck plan for this PC, from its scenes and sources. Each
/// starts with a big block on top, keeps the scenes it found in the middle,
/// and puts Arm and Cut on the last row, where the thumb is.
pub fn plan(template_id: &str, scenes: &[String], sources: &[String]) -> Option<Plan> {
    let template = TEMPLATES.iter().find(|t| t.id == template_id)?;
    let mic = find_source(sources, MIC_WORDS);
    let camera = find_source(sources, CAMERA_WORDS);
    let found: Vec<Slot> = matched_scenes(template, scenes)
        .into_iter()
        .flatten()
        .take(LIVE_SCENES)
        .map(|name| (scene_tile(&name, (0, 0, 2, 1)), None))
        .collect();
    let mut plan = Plan {
        ready: Vec::new(),
        live: Vec::new(),
        binds: Vec::new(),
        scenes: scenes.to_vec(),
    };
    let mut middle = Vec::new();
    match template.id {
        "fps" => {
            plan.put(clip_slot((0, 0, 2, 2)));
            plan.put(replay_slot((2, 0, 2, 1)));
            let deaths = place("counter", (2, 1, 2, 1), "Deaths", "deaths").color("pink");
            plan.put((deaths.with("src", json::str("deaths")), None));
            middle.extend(mic.map(mic_slot));
            middle.push(highlight_slot((0, 0, 2, 1)));
            middle.extend(found);
        }
        "irl" => {
            plan.put((place("delay", (0, 0, 4, 2), "Delay", "shield"), None));
            middle.push(clip_slot((0, 0, 2, 1)));
            middle.push(highlight_slot((0, 0, 2, 1)));
            middle.extend(mic.map(mic_slot));
            middle.extend(camera.map(camera_slot));
            middle.extend(found);
        }
        _ => {
            plan.put(clip_slot((0, 0, 2, 2)));
            plan.put(highlight_slot((2, 0, 2, 1)));
            // The mic sits by the big key; without one, the replay does.
            let mut beside = mic
                .map(mic_slot)
                .unwrap_or_else(|| replay_slot((0, 0, 2, 1)));
            beside.0.at = (2, 1, 2, 1);
            plan.put(beside);
            middle.extend(found);
            middle.extend(camera.map(camera_slot));
            if mic.is_some() {
                middle.push(replay_slot((0, 0, 2, 1)));
            }
        }
    }
    plan.pairs(middle);
    let row = plan.bottom();
    for key in delay_keys(row) {
        plan.put((key, None));
    }
    Some(plan)
}

/// The deck a plan makes, with `made` the integration ids of `plan.ready`
/// in order. A Scenes tab lists every OBS scene: one to a row when there are
/// few, two to a row past [`SCENE_LIST_MAX`].
pub fn deck_from_plan(plan: &Plan, made: &[String], new_id: &mut dyn FnMut() -> String) -> Value {
    let live: Vec<Value> = plan
        .live
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut tile = p.to_tile(new_id());
            if let Some(&(_, r)) = plan.binds.iter().find(|(at, _)| *at == i) {
                if let (Value::Obj(fields), Some(ig)) = (&mut tile, made.get(r)) {
                    fields.push(("ig".to_string(), json::str(ig)));
                }
            }
            tile
        })
        .collect();
    let one_per_row = plan.scenes.len() <= SCENE_LIST_MAX;
    let scenes: Vec<Value> = plan
        .scenes
        .iter()
        .take(MAX_TILES)
        .enumerate()
        .map(|(i, name)| {
            let i = i as u64;
            let at = if one_per_row {
                (0, i, COLS, 1)
            } else {
                ((i % 2) * 2, i / 2, 2, 1)
            };
            scene_tile(name, at).to_tile(new_id())
        })
        .collect();
    let mut tabs = vec![tab("live", "Live", "bolt", live)];
    if !scenes.is_empty() {
        tabs.push(tab("scenes", "Scenes", "layers", scenes));
    }
    json::obj([("v", Value::Num(1.0)), ("tabs", Value::Arr(tabs))])
}

fn tab(id: &str, name: &str, icon: &str, tiles: Vec<Value>) -> Value {
    json::obj([
        ("id", json::str(id)),
        ("name", json::str(name)),
        ("icon", json::str(icon)),
        ("tiles", Value::Arr(tiles)),
    ])
}

/// "Start empty": one tab with the delay keys, so the deck is never blank.
pub fn empty_deck(new_id: &mut dyn FnMut() -> String) -> Value {
    let tiles = delay_keys(0).iter().map(|p| p.to_tile(new_id())).collect();
    json::obj([
        ("v", Value::Num(1.0)),
        ("tabs", Value::Arr(vec![tab("live", "Live", "bolt", tiles)])),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names_list_each_integrations_keys() {
        let deck = r#"{"tabs":[{"tiles":[{"ig":"a","label":"Clip"},{"ig":"","label":"Delay"}]},
            {"tiles":[{"ig":"a","label":" "},{"ig":"b","label":"Mute"}]}]}"#;
        let names = key_names(deck);
        let of = |id: &str| -> Vec<String> {
            names
                .get(id)
                .and_then(Value::as_array)
                .unwrap_or(&[])
                .iter()
                .map(|v| v.as_str().unwrap_or("").to_string())
                .collect()
        };
        assert_eq!(of("a"), ["Clip", "a key"]);
        assert_eq!(of("b"), ["Mute"]);
        assert_eq!(key_names("not json"), Value::Obj(Vec::new()));
    }

    /// Every key that runs `ig`: its name and its cell.
    fn keys_of(deck: &str, ig: &str) -> Vec<(String, u64, u64)> {
        tiles(&parse(deck))
            .filter(|t| t.str_or("ig", "") == ig)
            .map(|t| {
                let label = t.str_or("label", "").to_string();
                (label, t.u64_or("x", 99), t.u64_or("y", 99))
            })
            .collect()
    }

    #[test]
    fn an_integration_puts_its_key_on_the_deck_and_takes_it_off() {
        let mut new_id = counter();
        // No deck yet: the two delay keys fill the first row.
        let deck = with_key("", "a", "Clip it", KeyChange::Put, &mut new_id).unwrap();
        assert_eq!(keys_of(&deck, "a"), [("Clip it".to_string(), 0, 1)]);
        assert_eq!(tiles(&parse(&deck)).count(), 3);
        let deck = with_key(&deck, "b", "Mute", KeyChange::Put, &mut new_id).unwrap();
        assert_eq!(keys_of(&deck, "b"), [("Mute".to_string(), 1, 1)]);
        let deck = with_key(&deck, "a", "Clip it", KeyChange::Remove, &mut new_id).unwrap();
        assert!(keys_of(&deck, "a").is_empty());
        assert_eq!(keys_of(&deck, "b").len(), 1, "only its own keys go");
    }

    #[test]
    fn a_key_follows_its_integrations_name_unless_it_got_its_own() {
        let deck = r#"{"tabs":[{"id":"one","tiles":[
            {"id":"t1","type":"key","ig":"a","label":"Clip","x":0},
            {"id":"t2","type":"key","ig":"a","label":"Big one","x":1},
            {"id":"t3","type":"key","ig":"b","label":"Clip","x":2}]}]}"#;
        let renamed = with_key(
            deck,
            "a",
            "Save it",
            KeyChange::Rename("Clip"),
            &mut counter(),
        );
        let renamed = renamed.unwrap();
        let names = |ig| -> Vec<String> {
            let keys = keys_of(&renamed, ig);
            keys.into_iter().map(|(name, ..)| name).collect()
        };
        assert_eq!(names("a"), ["Save it", "Big one"]);
        assert_eq!(names("b"), ["Clip"]);
    }

    #[test]
    fn a_full_deck_says_so_instead_of_dropping_the_key() {
        let mut deck = String::new();
        let mut new_id = counter();
        for _ in 0..MAX_TILES - 2 {
            deck = with_key(&deck, "a", "Key", KeyChange::Put, &mut new_id).unwrap();
        }
        assert_eq!(keys_of(&deck, "a").len(), MAX_TILES - 2);
        let why = with_key(&deck, "a", "Key", KeyChange::Put, &mut new_id).unwrap_err();
        assert!(why.contains("full"), "{why}");
    }

    fn counter() -> impl FnMut() -> String {
        let mut n = 0;
        move || {
            n += 1;
            format!("t{n}")
        }
    }

    fn parse(text: &str) -> Value {
        json::parse(text).unwrap()
    }

    #[test]
    fn a_tile_out_of_bounds_is_pulled_back_onto_the_grid() {
        let deck = parse(
            r#"{"tabs":[{"id":"live","name":"Live","tiles":[
                {"id":"a","type":"delay","x":3,"y":2,"w":1,"h":20,"color":"nope"}]}]}"#,
        );
        let clean = sanitize(&deck).unwrap();
        let tile = find_tile(&clean, "a").unwrap();
        assert_eq!(tile.u64_or("w", 0), 2, "a delay panel is at least 2 wide");
        assert_eq!(tile.u64_or("x", 9), 2, "and still fits the 4 columns");
        assert_eq!(tile.u64_or("h", 0), MAX_H);
        assert_eq!(tile.str_or("color", ""), "cyan");
    }

    #[test]
    fn an_icon_is_a_plain_name_or_the_default() {
        for asked in ["mic", "star_2"] {
            assert_eq!(icon_or(asked, "bolt"), asked);
        }
        for asked in ["", "Mic", "<b>", "a/b", "a_name_too_long_for_it"] {
            assert_eq!(icon_or(asked, "bolt"), "bolt", "{asked:?}");
        }
    }

    #[test]
    fn unknown_tiles_repeated_ids_and_extra_fields_are_dropped() {
        let deck = parse(
            r#"{"tabs":[{"id":"live","tiles":[
                {"id":"a","type":"key","ig":"i123","script":"<x>"},
                {"id":"a","type":"key"},
                {"id":"b","type":"rocket"}]}],"extra":1}"#,
        );
        let clean = sanitize(&deck).unwrap();
        assert_eq!(tiles(&clean).count(), 1);
        assert!(!clean.to_json().contains("script"));
        assert!(clean.get("extra").is_none());
        assert_eq!(find_tile(&clean, "a").unwrap().str_or("ig", ""), "i123");
    }

    #[test]
    fn only_a_chat_panel_keeps_its_text_size_and_platform_mark() {
        let deck = parse(
            r#"{"tabs":[{"id":"live","tiles":[
                {"id":"c","type":"chat","w":1,"density":"huge","mark":"line","hidecmd":true},
                {"id":"k","type":"key","density":"large"}]}]}"#,
        );
        let clean = sanitize(&deck).unwrap();
        let chat = find_tile(&clean, "c").unwrap();
        assert_eq!(chat.u64_or("w", 0), 2, "a panel is at least 2 wide");
        assert_eq!(
            chat.str_or("density", ""),
            "comfy",
            "unknown sizes fall back"
        );
        assert_eq!(chat.str_or("mark", ""), "line");
        assert!(chat.bool_or("hidecmd", false));
        assert!(find_tile(&clean, "k").unwrap().get("density").is_none());
    }

    #[test]
    fn a_key_keeps_a_real_picture_or_one_emoji_only() {
        let deck = parse(
            r#"{"tabs":[{"id":"live","tiles":[
                {"id":"a","type":"key","img":"0123456789abcdef.png","emoji":"🔥"},
                {"id":"b","type":"key","emoji":"🔥"},
                {"id":"c","type":"key","emoji":"<img src=x>"},
                {"id":"d","type":"key","emoji":"héllo"},
                {"id":"e","type":"key","img":"../../config.txt"},
                {"id":"f","type":"key","emoji":"👨‍👩‍👧‍👦"}]}]}"#,
        );
        let clean = sanitize(&deck).unwrap();
        let field =
            |id: &str, name: &str| find_tile(&clean, id).unwrap().str_or(name, "").to_string();
        assert_eq!(field("a", "img"), "0123456789abcdef.png");
        assert_eq!(field("a", "emoji"), "", "a picture wins");
        assert_eq!(field("b", "emoji"), "🔥");
        assert_eq!(field("c", "emoji"), "");
        assert_eq!(field("d", "emoji"), "");
        assert_eq!(field("e", "img"), "");
        assert_eq!(field("f", "emoji"), "👨‍👩‍👧‍👦");
    }

    #[test]
    fn a_deck_needs_a_tab() {
        assert!(sanitize(&parse(r#"{"tabs":[]}"#)).is_err());
        assert!(sanitize(&parse(r#"{"tabs":[{"id":"Bad Id"}]}"#)).is_err());
    }

    #[test]
    fn the_look_falls_back_to_its_defaults() {
        let deck = parse(r#"{"look":{"keys":"solid","motion":"wild"},"tabs":[{"id":"t"}]}"#);
        let look = sanitize(&deck).unwrap().get("look").cloned().unwrap();
        assert_eq!(look.str_or("keys", ""), "solid");
        assert_eq!(look.str_or("motion", ""), "full");
        assert_eq!(look.str_or("corners", ""), "round");
    }

    #[test]
    fn only_a_key_drives_the_delay_itself() {
        let deck = parse(
            r#"{"tabs":[{"id":"t","tiles":[
                {"id":"a","type":"key","act":"cut"},{"id":"b","type":"toggle","act":"cut"}]}]}"#,
        );
        let clean = sanitize(&deck).unwrap();
        assert_eq!(find_tile(&clean, "a").unwrap().str_or("act", ""), "cut");
        assert_eq!(find_tile(&clean, "b").unwrap().str_or("act", ""), "");
    }

    #[test]
    fn a_template_turns_matching_scenes_into_keys() {
        let scenes = ["Just Chatting", "BRB", "Ending"].map(String::from);
        let sources = ["Mic/Aux".to_string()];
        let plan = plan("chat", &scenes, &sources).unwrap();
        assert_eq!(plan.ready, ["clip", "highlight", "mute:Mic/Aux", "replay"]);
        let made = ["i1", "i2", "i3", "i4"].map(String::from);
        let deck = sanitize(&deck_from_plan(&plan, &made, &mut counter())).unwrap();
        let labels: Vec<&str> = tiles(&deck).map(|t| t.str_or("label", "")).collect();
        assert!(labels.contains(&"Just Chatting") && labels.contains(&"Ending"));
        let bound: Vec<&str> = tiles(&deck)
            .map(|t| t.str_or("ig", ""))
            .filter(|i| !i.is_empty())
            .collect();
        assert_eq!(bound, ["i1", "i2", "i3", "i4"]);
        let cut = tiles(&deck).find(|t| t.str_or("act", "") == "cut").unwrap();
        assert_eq!(cut.get("hold").and_then(Value::as_bool), Some(true));
    }

    #[test]
    fn a_few_scenes_get_a_row_each_and_many_share_rows() {
        let spots = |count: usize| -> Vec<(u64, u64, u64)> {
            let scenes: Vec<String> = (0..count).map(|i| format!("Scene {i}")).collect();
            let plan = plan("chat", &scenes, &[]).unwrap();
            let deck = sanitize(&deck_from_plan(&plan, &[], &mut counter())).unwrap();
            let tabs = deck.get("tabs").and_then(Value::as_array).unwrap();
            let tiles = tabs[1].get("tiles").and_then(Value::as_array).unwrap();
            let num = |t: &Value, k: &str| t.get(k).and_then(Value::as_f64).unwrap() as u64;
            tiles
                .iter()
                .map(|t| (num(t, "x"), num(t, "y"), num(t, "w")))
                .collect()
        };
        assert_eq!(spots(3), [(0, 0, COLS), (0, 1, COLS), (0, 2, COLS)]);
        let many = spots(SCENE_LIST_MAX + 1);
        assert_eq!(&many[..3], [(0, 0, 2), (2, 0, 2), (0, 1, 2)]);
    }

    #[test]
    fn every_template_is_a_full_block_with_the_delay_keys_last() {
        let bare: (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        let full = (
            ["Just Chatting", "Game", "IRL walk", "BRB", "Ending"]
                .map(String::from)
                .to_vec(),
            ["Mic/Aux", "Facecam"].map(String::from).to_vec(),
        );
        for (scenes, sources) in [&bare, &full] {
            for template in &TEMPLATES {
                let plan = plan(template.id, scenes, sources).unwrap();
                let rows = plan.bottom();
                assert!(rows <= 6, "{} is {rows} rows", template.id);
                let mut filled = vec![[false; COLS as usize]; rows as usize];
                for p in &plan.live {
                    let (x, y, w, h) = p.at;
                    assert!(x + w <= COLS, "{}: {} sticks out", template.id, p.label);
                    for row in &mut filled[y as usize..(y + h) as usize] {
                        for cell in &mut row[x as usize..(x + w) as usize] {
                            assert!(!*cell, "{}: {} overlaps", template.id, p.label);
                            *cell = true;
                        }
                    }
                }
                assert!(
                    filled.iter().flatten().all(|c| *c),
                    "{} has a hole",
                    template.id
                );
                let last: Vec<&str> = plan
                    .live
                    .iter()
                    .filter(|p| p.at.1 == rows - 1)
                    .map(|p| p.label.as_str())
                    .collect();
                assert_eq!(last, ["Arm delay", "Cut now"], "{}", template.id);
            }
        }
    }

    #[test]
    fn every_ready_key_builds_a_valid_integration() {
        let sources = ["Mic".to_string(), "Webcam".to_string()];
        for ready in ready_list(&sources) {
            let built = build_ready(&ready.id, "i0000000001".into()).unwrap();
            assert!(
                built.validate().is_empty(),
                "{}: {:?}",
                ready.id,
                built.validate()
            );
            assert_eq!(built.folder, KEYS_FOLDER);
            assert!(built.enabled, "{} is made switched on", ready.id);
        }
        assert!(build_ready("rocket", "i1".into()).is_none());
    }

    #[test]
    fn start_empty_still_has_the_delay_keys() {
        let deck = sanitize(&empty_deck(&mut counter())).unwrap();
        let acts: Vec<&str> = tiles(&deck).map(|t| t.str_or("act", "")).collect();
        assert_eq!(acts, ["on", "cut"]);
    }
}
