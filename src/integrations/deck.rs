//! What deck keys look like right now, as their integrations set it. The
//! phone deck and the Stream Deck share it: a key on either that runs the
//! same integration looks the same. A Deck key step lights, flashes or
//! relabels them; a toggle key flips when pressed; a run started from a
//! deck leaves its outcome for a moment. The phone feed and /events read it
//! all (`to_json`). In memory only: a restart clears it.

use super::model::Integration;
use crate::json::{self, Value};
use crate::sync::Mutex;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// How long a run's outcome ("Done", "Too soon") stays on its key.
const OUTCOME_MS: u64 = 2_500;
/// Most keys kept: one per integration, and integrations are capped well
/// below this. Guards the map against a runaway.
const MAX_KEYS: usize = 512;
/// Longest label a step can put on a key.
pub const MAX_LABEL: usize = 40;

/// Why a deck key can't run integration `id` now, worded for the deck;
/// None when it can, or when the key runs nothing yet (the press says so).
/// Checked before a toggle flips, so a refused press leaves the key as it was.
pub fn key_refusal(integrations: &[Integration], id: &str) -> Option<&'static str> {
    if id.is_empty() {
        return None;
    }
    let Some(found) = integrations.iter().find(|i| i.id == id) else {
        return Some(
            "That integration isn't in InstantClone anymore. Pick another one for this key.",
        );
    };
    if !found.has_key_trigger() {
        return Some("That integration doesn't start with A button anymore, so no key can run it.");
    }
    if !found.enabled {
        return Some("That integration is off. Switch it on in InstantClone.");
    }
    None
}

/// Which deck a key press came from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DeckSource {
    Phone,
    StreamDeck,
}

impl DeckSource {
    /// The `{source}` a run started from this deck sees.
    pub fn var(self) -> &'static str {
        match self {
            DeckSource::Phone => "phone_deck",
            DeckSource::StreamDeck => "stream_deck",
        }
    }

    /// Anything but `stream_deck` is the phone, the deck that came first.
    pub fn from_var(var: &str) -> DeckSource {
        if var == "stream_deck" {
            DeckSource::StreamDeck
        } else {
            DeckSource::Phone
        }
    }

    /// The trigger name its runs carry, in the activity log.
    pub fn trigger(self) -> &'static str {
        match self {
            DeckSource::Phone => "Phone deck key",
            DeckSource::StreamDeck => "Stream Deck key",
        }
    }

    /// The deck a run came from, by its trigger name; None for any other run.
    pub fn from_trigger(trigger: &str) -> Option<DeckSource> {
        [DeckSource::Phone, DeckSource::StreamDeck]
            .into_iter()
            .find(|source| source.trigger() == trigger)
    }
}

/// What a Deck key step does.
#[derive(Clone, Debug, PartialEq)]
pub enum KeyChange {
    /// One short flash, in `color` (blank: the key's own).
    Flash {
        color: String,
    },
    /// Stay lit, for `for_ms` (0: until something turns it off).
    Light {
        color: String,
        for_ms: u64,
    },
    Off,
    /// Show `text` under the key's name, for `for_ms` (0: until changed).
    Label {
        text: String,
        for_ms: u64,
    },
}

#[derive(Clone, Debug, Default)]
struct KeyLook {
    lit: bool,
    color: String,
    /// When the light goes out by itself (Unix ms), 0 for never.
    lit_until_ms: u64,
    label: String,
    label_until_ms: u64,
    /// Counts flashes, so the page flashes once per step even when two
    /// come between its reads.
    flashes: u64,
    /// The last flash's colour, apart from the light's: a flash must not
    /// leave the key another colour.
    flash_color: String,
    /// How the light was before a press flipped it, until that press's run
    /// starts: a run that is turned away puts it back.
    before_flip: Option<(bool, u64)>,
    /// `ok`, `failed`, `busy` or `cooldown`, and until when it shows.
    outcome: &'static str,
    outcome_until_ms: u64,
}

impl KeyLook {
    fn is_blank(&self, now_ms: u64) -> bool {
        !self.lit_at(now_ms)
            && self.label_at(now_ms).is_empty()
            && self.flashes == 0
            && self.outcome_at(now_ms).is_empty()
    }

    fn lit_at(&self, now_ms: u64) -> bool {
        self.lit && (self.lit_until_ms == 0 || now_ms < self.lit_until_ms)
    }

    fn label_at(&self, now_ms: u64) -> &str {
        if self.label_until_ms == 0 || now_ms < self.label_until_ms {
            &self.label
        } else {
            ""
        }
    }

    fn outcome_at(&self, now_ms: u64) -> &'static str {
        if now_ms < self.outcome_until_ms {
            self.outcome
        } else {
            ""
        }
    }
}

/// The last key pressed on either deck, for the decks dialog's live line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Press {
    pub at_ms: u64,
    pub integration_id: String,
    pub key: String,
    pub source: Option<DeckSource>,
    /// How its run went (`ok`, `failed`, ...), blank until it ends.
    pub outcome: &'static str,
}

/// Every key's look, by the id of the integration it runs.
#[derive(Default)]
pub struct KeyStates {
    keys: Mutex<BTreeMap<String, KeyLook>>,
    /// Bumped on every change, for a feed to notice cheaply.
    rev: AtomicU64,
    last_press: Mutex<Press>,
}

impl KeyStates {
    /// Apply a Deck key step's change to the keys of `integration_id`.
    pub fn change(&self, integration_id: &str, change: KeyChange, now_ms: u64) {
        self.edit(integration_id, |look| match change {
            KeyChange::Flash { color } => {
                look.flashes += 1;
                look.flash_color = color;
            }
            KeyChange::Light { color, for_ms } => {
                look.before_flip = None;
                look.lit = true;
                look.color = color;
                look.lit_until_ms = if for_ms == 0 { 0 } else { now_ms + for_ms };
            }
            KeyChange::Off => {
                look.before_flip = None;
                look.lit = false;
                look.label.clear();
            }
            KeyChange::Label { text, for_ms } => {
                look.label = text.chars().take(MAX_LABEL).collect();
                look.label_until_ms = if for_ms == 0 { 0 } else { now_ms + for_ms };
            }
        });
    }

    /// A toggle key was pressed: it flips, and says which way it went.
    pub fn flip(&self, integration_id: &str, now_ms: u64) -> bool {
        let mut on = false;
        self.edit(integration_id, |look| {
            on = !look.lit_at(now_ms);
            look.before_flip = Some((look.lit, look.lit_until_ms));
            look.lit = on;
            look.lit_until_ms = 0;
        });
        on
    }

    /// How a run started from a deck went, shown on its key a moment. One
    /// turned away never ran, so a toggle it flipped goes back.
    pub fn note_outcome(&self, integration_id: &str, status: &'static str, now_ms: u64) {
        self.edit(integration_id, |look| {
            let before = look.before_flip.take();
            if let (Some((lit, until_ms)), "busy" | "cooldown" | "off") = (before, status) {
                look.lit = lit;
                look.lit_until_ms = until_ms;
            }
            look.outcome = status;
            look.outcome_until_ms = now_ms + OUTCOME_MS;
        });
        let mut last = self.last_press.lock();
        if last.integration_id == integration_id && last.outcome.is_empty() {
            last.outcome = status;
            drop(last);
            crate::revisions::bump(crate::revisions::Topic::Decks);
        }
    }

    /// A key on a deck started integration `integration_id`.
    pub fn note_press(&self, integration_id: &str, key: &str, source: DeckSource, now_ms: u64) {
        *self.last_press.lock() = Press {
            at_ms: now_ms,
            integration_id: integration_id.to_string(),
            key: key.chars().take(MAX_LABEL).collect(),
            source: Some(source),
            outcome: "",
        };
        crate::revisions::bump(crate::revisions::Topic::Decks);
    }

    /// The last press, or a blank one (`at_ms` 0) when no key was pressed.
    pub fn last_press(&self) -> Press {
        self.last_press.lock().clone()
    }

    /// Forget every key whose integration is gone.
    pub fn keep_only(&self, ids: &[&str]) {
        let mut keys = self.keys.lock();
        let before = keys.len();
        keys.retain(|id, _| ids.contains(&id.as_str()));
        if keys.len() != before {
            self.rev.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn edit(&self, integration_id: &str, change: impl FnOnce(&mut KeyLook)) {
        let mut keys = self.keys.lock();
        if keys.len() >= MAX_KEYS && !keys.contains_key(integration_id) {
            return;
        }
        change(keys.entry(integration_id.to_string()).or_default());
        self.rev.fetch_add(1, Ordering::Relaxed);
    }

    /// `{ "<integration id>": {lit, color, label, flashes, flash_color,
    /// outcome} }`, leaving out keys with nothing to show. `color` is the
    /// light's: blank while it is off, for the key's own.
    pub fn to_json(&self, now_ms: u64) -> Value {
        let keys = self.keys.lock();
        let shown = keys
            .iter()
            .filter(|(_, look)| !look.is_blank(now_ms))
            .map(|(id, look)| {
                let lit = look.lit_at(now_ms);
                let fields = json::obj([
                    ("lit", Value::Bool(lit)),
                    ("color", json::str(if lit { &look.color } else { "" })),
                    ("label", json::str(look.label_at(now_ms))),
                    ("flashes", Value::Num(look.flashes as f64)),
                    ("flash_color", json::str(&look.flash_color)),
                    ("outcome", json::str(look.outcome_at(now_ms))),
                ]);
                (id.clone(), fields)
            });
        Value::Obj(shown.collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(states: &KeyStates, id: &str, now_ms: u64) -> Option<Value> {
        states.to_json(now_ms).get(id).cloned()
    }

    #[test]
    fn a_timed_light_goes_out_by_itself() {
        let states = KeyStates::default();
        let light = KeyChange::Light {
            color: "green".into(),
            for_ms: 3_000,
        };
        states.change("clip", light, 1_000);
        let lit = look(&states, "clip", 2_000).unwrap();
        assert_eq!(lit.get("lit").and_then(Value::as_bool), Some(true));
        assert_eq!(lit.str_or("color", ""), "green");
        assert!(
            look(&states, "clip", 4_000).is_none(),
            "nothing left to show"
        );
    }

    #[test]
    fn each_flash_counts_so_none_is_missed() {
        let states = KeyStates::default();
        let flash = || KeyChange::Flash {
            color: String::new(),
        };
        states.change("raid", flash(), 0);
        states.change("raid", flash(), 0);
        assert_eq!(look(&states, "raid", 0).unwrap().u64_or("flashes", 0), 2);
    }

    #[test]
    fn a_flash_leaves_the_key_its_colour() {
        let states = KeyStates::default();
        let named = |color: &str| color.to_string();
        let light = KeyChange::Light {
            color: named("red"),
            for_ms: 0,
        };
        let flash = KeyChange::Flash {
            color: named("green"),
        };
        states.change("mic", light, 0);
        states.change("mic", flash, 0);
        let lit = look(&states, "mic", 0).unwrap();
        assert_eq!(lit.str_or("color", ""), "red");
        assert_eq!(lit.str_or("flash_color", ""), "green");
        states.change("mic", KeyChange::Off, 0);
        assert_eq!(look(&states, "mic", 0).unwrap().str_or("color", "?"), "");
    }

    #[test]
    fn a_toggle_goes_back_when_its_run_is_turned_away() {
        let is_lit = |states: &KeyStates| {
            look(states, "mic", 0)
                .and_then(|l| l.get("lit").and_then(Value::as_bool))
                .unwrap_or(false)
        };
        for refused in ["busy", "cooldown", "off"] {
            let states = KeyStates::default();
            assert!(states.flip("mic", 0));
            states.note_outcome("mic", refused, 0);
            assert!(!is_lit(&states), "{refused}");
        }
        let states = KeyStates::default();
        states.flip("mic", 0);
        states.note_outcome("mic", "ok", 0);
        states.note_outcome("mic", "cooldown", 0);
        assert!(is_lit(&states), "only the press that was turned away");
    }

    #[test]
    fn a_toggle_flips_and_off_clears_the_label() {
        let states = KeyStates::default();
        assert!(states.flip("brb", 0));
        let label = KeyChange::Label {
            text: "On air".into(),
            for_ms: 0,
        };
        states.change("brb", label, 0);
        assert!(!states.flip("brb", 0));
        states.change("brb", KeyChange::Off, 0);
        assert!(look(&states, "brb", 0).is_none());
    }

    #[test]
    fn a_label_stays_for_its_time_or_until_it_is_changed() {
        let states = KeyStates::default();
        let label = |for_ms| KeyChange::Label {
            text: "3 left".into(),
            for_ms,
        };
        let shown = |now_ms| {
            look(&states, "bet", now_ms).map_or(String::new(), |l| l.str_or("label", "").into())
        };
        states.change("bet", label(2_000), 1_000);
        assert_eq!(shown(2_999), "3 left");
        assert_eq!(shown(3_000), "", "its two seconds are over");
        states.change("bet", label(0), 5_000);
        assert_eq!(shown(u64::MAX), "3 left", "no time set: it stays");
    }

    #[test]
    fn an_outcome_shows_for_a_moment() {
        let states = KeyStates::default();
        states.note_outcome("clip", "cooldown", 0);
        let shown = look(&states, "clip", 1_000).unwrap();
        assert_eq!(shown.str_or("outcome", ""), "cooldown");
        assert!(look(&states, "clip", OUTCOME_MS + 1).is_none());
    }

    fn integration(id: &str, enabled: bool, trigger: super::super::model::Trigger) -> Integration {
        Integration {
            id: id.to_string(),
            name: id.to_string(),
            folder: String::new(),
            enabled,
            preset: String::new(),
            cooldown_ms: 0,
            quiet: None,
            handlers: vec![super::super::model::Handler {
                enabled: true,
                trigger,
                steps: Vec::new(),
            }],
        }
    }

    #[test]
    fn a_key_is_refused_for_a_gone_off_or_buttonless_integration() {
        use super::super::{event::EventKind, model::Trigger};
        let button = || Trigger::Shortcut {
            hotkey: String::new(),
            midi: String::new(),
            token: String::new(),
            only_live: false,
        };
        let event = Trigger::Event {
            kind: EventKind::ObsConnected,
            filters: BTreeMap::new(),
        };
        let all = [
            integration("clip", true, button()),
            integration("asleep", false, button()),
            integration("alerts", true, event),
        ];
        assert_eq!(key_refusal(&all, "clip"), None);
        assert_eq!(key_refusal(&all, ""), None, "an empty key says so itself");
        for refused in ["gone", "asleep", "alerts"] {
            assert!(key_refusal(&all, refused).is_some(), "{refused}");
        }
    }

    #[test]
    fn each_deck_names_its_runs_and_is_known_by_them() {
        for source in [DeckSource::Phone, DeckSource::StreamDeck] {
            assert_eq!(DeckSource::from_var(source.var()), source);
            assert_eq!(DeckSource::from_trigger(source.trigger()), Some(source));
        }
        assert_eq!(DeckSource::from_trigger("Hotkey"), None);
    }

    #[test]
    fn keys_of_deleted_integrations_are_forgotten() {
        let states = KeyStates::default();
        states.flip("gone", 0);
        states.flip("kept", 0);
        states.keep_only(&["kept"]);
        assert!(look(&states, "gone", 0).is_none());
        assert!(look(&states, "kept", 0).is_some());
    }

    #[test]
    fn the_last_press_keeps_how_its_run_went() {
        let states = KeyStates::default();
        assert_eq!(states.last_press().at_ms, 0);
        states.note_press("clip", "Clip it", DeckSource::StreamDeck, 5);
        states.note_outcome("other", "failed", 6);
        assert_eq!(states.last_press().outcome, "");
        states.note_outcome("clip", "ok", 7);
        states.note_outcome("clip", "cooldown", 8);
        let press = states.last_press();
        assert_eq!(
            (press.at_ms, press.key.as_str(), press.outcome, press.source),
            (5, "Clip it", "ok", Some(DeckSource::StreamDeck))
        );
    }
}
