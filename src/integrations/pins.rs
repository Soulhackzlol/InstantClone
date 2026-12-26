//! Pins: short lines the streamer must not forget ("No scope, 3:00"), kept
//! big on the OBS dock and the phone deck until their time is up or they
//! are marked done. An overlay widget can show them on stream.
//!
//! "Pin" steps put them up. One list is shared by the steps, the pages and
//! the engine, and kept in the integrations' data file, so a restart
//! mid-challenge loses nothing. A pin says when it ends, not how long is
//! left: the pages count down by themselves, and nothing is sent until a
//! pin changes.

use super::alerts::one_line;
use super::event::{Event, EventKind};
use crate::json::{self, Value};
use crate::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The most up at once: past it they'd be a wall nobody reads mid-game.
pub const MAX_PINS: usize = 8;
const MAX_TEXT: usize = 80;
const MAX_FROM: usize = 40;
/// The longest a pin counts down: a day.
pub const MAX_PIN_S: u64 = 24 * 3600;
/// A pin whose time was up longer ago than this ended while the app was
/// closed: it goes quietly.
const ENDED_NEWS_WITHIN_MS: u64 = 60 * 1000;

#[derive(Clone, Debug, PartialEq)]
struct Pin {
    id: u64,
    text: String,
    /// Who asked for it, when a viewer did.
    from: String,
    /// When it was put up, or put up again: pages flash it then.
    at_ms: u64,
    /// When its time is up; 0 stays until it is done.
    ends_at_ms: u64,
    /// Whether an overlay may show it.
    on_stream: bool,
    /// Up only to be seen landing: no news when it ends, and not saved.
    test: bool,
}

impl Pin {
    fn from_json(v: &Value) -> Option<Pin> {
        let pin = Pin {
            id: v.u64_or("id", 0),
            text: one_line(v.str_or("text", ""), MAX_TEXT),
            from: one_line(v.str_or("from", ""), MAX_FROM),
            at_ms: v.u64_or("at_ms", 0),
            ends_at_ms: v.u64_or("ends_at_ms", 0),
            on_stream: v.bool_or("on_stream", false),
            test: false,
        };
        (pin.id > 0 && !pin.text.is_empty()).then_some(pin)
    }

    /// What pages draw. `on_stream` is the data file's alone.
    fn to_json(&self) -> Value {
        json::obj([
            ("id", Value::Num(self.id as f64)),
            ("text", json::str(&self.text)),
            ("from", json::str(&self.from)),
            ("at_ms", Value::Num(self.at_ms as f64)),
            ("ends_at_ms", Value::Num(self.ends_at_ms as f64)),
        ])
    }

    fn is_over(&self, now_ms: u64) -> bool {
        self.ends_at_ms > 0 && self.ends_at_ms <= now_ms
    }

    fn says(&self, text: &str) -> bool {
        self.text.to_lowercase() == text.to_lowercase()
    }
}

/// A pin to put up.
pub struct NewPin<'a> {
    pub text: &'a str,
    pub from: &'a str,
    /// How long it stays; 0 until it is done.
    pub seconds: u64,
    pub on_stream: bool,
    /// A test of the step. It never touches a pin that is really up.
    pub test: bool,
}

pub struct Pins {
    pins: Mutex<Vec<Pin>>,
    /// The data file's "something worth saving changed" flag.
    dirty: Arc<AtomicBool>,
}

impl Pins {
    /// `saved` is what `state_json` wrote the last time the app ran.
    pub fn new(saved: Option<&Value>, dirty: Arc<AtomicBool>) -> Pins {
        let saved = saved.and_then(Value::as_array).unwrap_or(&[]);
        let pins = saved.iter().filter_map(Pin::from_json).take(MAX_PINS);
        Pins {
            pins: Mutex::new(pins.collect()),
            dirty,
        }
    }

    /// Every pin, for the data file.
    pub fn state_json(&self) -> Value {
        let pins = self.pins.lock();
        let kept = pins.iter().filter(|pin| !pin.test).map(|pin| {
            let mut v = pin.to_json();
            if let Value::Obj(fields) = &mut v {
                fields.push(("on_stream".to_string(), Value::Bool(pin.on_stream)));
            }
            v
        });
        Value::Arr(kept.collect())
    }

    fn changed(&self) {
        self.dirty.store(true, Ordering::Relaxed);
    }

    /// Put a pin up. The same words while they are still up add their time
    /// to it: a challenge asked for twice is one challenge, twice as long.
    /// Says how long it now has, in seconds (0: until it is done).
    pub fn put(&self, new: &NewPin, now_ms: u64) -> Result<u64, String> {
        let text = one_line(new.text, MAX_TEXT);
        if text.is_empty() {
            return Err("the pin came out empty".to_string());
        }
        let add_ms = new.seconds.min(MAX_PIN_S) * 1000;
        let mut pins = self.pins.lock();
        let up = pins
            .iter_mut()
            .find(|p| p.test == new.test && p.says(&text) && !p.is_over(now_ms));
        let ends_at_ms = if let Some(pin) = up {
            pin.ends_at_ms = match (pin.ends_at_ms, add_ms) {
                // Until it is done wins over any countdown.
                (0, _) | (_, 0) => 0,
                (ends, add) => (ends + add).min(now_ms + MAX_PIN_S * 1000),
            };
            pin.at_ms = now_ms;
            pin.from = one_line(new.from, MAX_FROM);
            pin.on_stream = new.on_stream;
            pin.ends_at_ms
        } else {
            if pins.len() >= MAX_PINS {
                return Err(format!(
                    "{MAX_PINS} pins are up already: mark one done first"
                ));
            }
            let ends_at_ms = match add_ms {
                0 => 0,
                add => now_ms + add,
            };
            // The time, so an id never comes back after a restart.
            let last = pins.iter().map(|p| p.id).max().unwrap_or(0);
            pins.push(Pin {
                id: now_ms.max(last + 1),
                text,
                from: one_line(new.from, MAX_FROM),
                at_ms: now_ms,
                ends_at_ms,
                on_stream: new.on_stream,
                test: new.test,
            });
            ends_at_ms
        };
        drop(pins);
        self.changed();
        Ok(ends_at_ms.saturating_sub(now_ms).div_ceil(1000))
    }

    /// Take a pin down by its id, from a page. False when it was gone.
    pub fn done(&self, id: u64) -> bool {
        self.take_down(|pin| pin.id == id) > 0
    }

    /// Take down the pin that says `text`, or all of them when it is blank.
    /// How many went.
    pub fn clear(&self, text: &str) -> usize {
        let text = one_line(text, MAX_TEXT);
        self.take_down(|pin| text.is_empty() || pin.says(&text))
    }

    fn take_down(&self, goes: impl Fn(&Pin) -> bool) -> usize {
        let mut pins = self.pins.lock();
        let before = pins.len();
        pins.retain(|pin| !goes(pin));
        let gone = before - pins.len();
        drop(pins);
        if gone > 0 {
            self.changed();
        }
        gone
    }

    /// Take down the pins whose time is up, each as an event.
    pub fn take_news(&self, now_ms: u64) -> Vec<Event> {
        let mut pins = self.pins.lock();
        if !pins.iter().any(|p| p.is_over(now_ms)) {
            return Vec::new();
        }
        let (over, up): (Vec<Pin>, Vec<Pin>) = pins.drain(..).partition(|p| p.is_over(now_ms));
        *pins = up;
        drop(pins);
        self.changed();
        over.into_iter()
            .filter(|p| !p.test && now_ms.saturating_sub(p.ends_at_ms) <= ENDED_NEWS_WITHIN_MS)
            .map(|p| {
                Event::new(EventKind::PinEnded)
                    .with("pin", p.text)
                    .with("user", p.from)
            })
            .collect()
    }

    /// The pins up, oldest first, for the dock and the phone deck.
    pub fn to_json(&self) -> Value {
        Value::Arr(self.pins.lock().iter().map(Pin::to_json).collect())
    }

    /// The ones an overlay may show.
    pub fn overlay_json(&self) -> Value {
        let pins = self.pins.lock();
        Value::Arr(
            pins.iter()
                .filter(|p| p.on_stream)
                .map(Pin::to_json)
                .collect(),
        )
    }
}

/// A length of time as people type it, in seconds: `90`, `90s`, `3m`,
/// `1h 30m`, `5 min`, `3:00`, `1:30:00`. Blank is 0. `None` when it
/// isn't one.
pub fn seconds_in(text: &str) -> Option<u64> {
    let text = text.trim().to_lowercase();
    if text.is_empty() {
        return Some(0);
    }
    if text.contains(':') {
        let parts: Vec<&str> = text.split(':').collect();
        if parts.len() > 3 {
            return None;
        }
        return parts.iter().try_fold(0u64, |total, part| {
            let n: u64 = part.trim().parse().ok()?;
            total.checked_mul(60)?.checked_add(n)
        });
    }
    let mut total = 0u64;
    let mut rest = text.as_str();
    while !rest.is_empty() {
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let n: u64 = rest[..digits].parse().ok()?;
        rest = rest[digits..].trim_start();
        let letters = rest.len() - rest.trim_start_matches(char::is_alphabetic).len();
        let each = match &rest[..letters] {
            "" | "s" | "sec" | "secs" | "second" | "seconds" | "seg" | "segs" | "segundo"
            | "segundos" => 1,
            "m" | "min" | "mins" | "minute" | "minutes" | "minuto" | "minutos" => 60,
            "h" | "hr" | "hrs" | "hour" | "hours" | "hora" | "horas" => 3600,
            _ => return None,
        };
        rest = rest[letters..].trim_start();
        total = total.checked_add(n.checked_mul(each)?)?;
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pins() -> Pins {
        Pins::new(None, Default::default())
    }

    fn pin(text: &str, seconds: u64) -> NewPin<'_> {
        NewPin {
            text,
            from: "Nat",
            seconds,
            on_stream: true,
            test: false,
        }
    }

    fn texts(v: &Value) -> Vec<&str> {
        let list = v.as_array().unwrap();
        list.iter().map(|p| p.str_or("text", "")).collect()
    }

    #[test]
    fn a_pin_stays_until_its_time_is_up_and_that_is_news_once() {
        let p = pins();
        assert_eq!(p.put(&pin("No scope", 180), 1_000), Ok(180));
        assert_eq!(p.put(&pin("Drink water", 0), 2_000), Ok(0));
        assert!(p.take_news(180_999).is_empty());
        let news = p.take_news(181_000);
        assert_eq!(news.len(), 1);
        assert_eq!(news[0].kind, EventKind::PinEnded);
        assert_eq!(news[0].var("pin"), Some("No scope"));
        assert_eq!(news[0].var("user"), Some("Nat"));
        assert!(p.take_news(181_250).is_empty());
        assert_eq!(texts(&p.to_json()), ["Drink water"], "no countdown: stays");
    }

    /// Asked for twice, a challenge lasts twice as long, on one line. One
    /// that stays until it is done never starts counting down.
    #[test]
    fn the_same_words_add_their_time() {
        let p = pins();
        p.put(&pin("No scope", 180), 0).unwrap();
        assert_eq!(p.put(&pin("no SCOPE", 180), 60_000), Ok(300));
        assert_eq!(texts(&p.to_json()), ["No scope"]);
        assert_eq!(p.put(&pin("No scope", 0), 60_000), Ok(0));
        assert_eq!(p.put(&pin("No scope", 60), 60_000), Ok(0));
        assert_eq!(
            pins().put(&pin("x", u64::MAX), 0),
            Ok(MAX_PIN_S),
            "never past a day"
        );
    }

    /// Testing a step must not say "time's up" in chat, nor change the same
    /// pin when it is really up.
    #[test]
    fn a_test_pin_is_no_news_and_leaves_the_real_one_alone() {
        let p = pins();
        p.put(&pin("No scope", 180), 0).unwrap();
        let test = NewPin {
            on_stream: false,
            test: true,
            ..pin("No scope", 10)
        };
        assert_eq!(p.put(&test, 1_000), Ok(10));
        assert_eq!(texts(&p.to_json()).len(), 2);
        assert_eq!(texts(&p.overlay_json()), ["No scope"]);
        assert_eq!(p.state_json().as_array().unwrap().len(), 1);
        assert!(p.take_news(11_000).is_empty());
        assert_eq!(p.take_news(180_000).len(), 1, "the real one, on time");
    }

    #[test]
    fn pins_come_down_by_hand_by_name_or_all_at_once() {
        let p = pins();
        for (n, text) in ["a", "b", "c", "d"].into_iter().enumerate() {
            p.put(&pin(text, 0), n as u64 * 10 + 1).unwrap();
        }
        let first = p.to_json().as_array().unwrap()[0].u64_or("id", 0);
        assert!(p.done(first));
        assert!(!p.done(first), "gone already");
        assert_eq!(p.clear("B"), 1);
        assert_eq!(p.clear("zzz"), 0);
        assert_eq!(p.clear(""), 2);
        assert!(p.put(&pin(" \n ", 5), 9).is_err());
        for n in 0..MAX_PINS {
            // All in one millisecond: each still has its own id.
            p.put(&pin(&n.to_string(), 0), 50).unwrap();
        }
        assert!(p.put(&pin("one more", 0), 50).is_err());
        let all = p.to_json();
        let mut ids: Vec<u64> = all
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.u64_or("id", 0))
            .collect();
        ids.dedup();
        assert_eq!(ids.len(), MAX_PINS);
    }

    /// A restart keeps them, and the ones that ended meanwhile go quietly.
    #[test]
    fn a_restart_keeps_the_pins_and_only_shows_overlays_theirs() {
        let p = pins();
        p.put(&pin("On stream", 600), 1_000).unwrap();
        let private = NewPin {
            on_stream: false,
            ..pin("Call the bank", 0)
        };
        p.put(&private, 1_000).unwrap();
        let back = Pins::new(Some(&p.state_json()), Default::default());
        assert_eq!(texts(&back.to_json()), ["On stream", "Call the bank"]);
        assert_eq!(texts(&back.overlay_json()), ["On stream"]);
        assert!(back.take_news(9_000_000).is_empty(), "long over");
        assert_eq!(texts(&back.to_json()), ["Call the bank"]);
        let quick = Pins::new(Some(&p.state_json()), Default::default());
        assert_eq!(quick.take_news(631_000).len(), 1, "it ended 30 s ago");
    }

    #[test]
    fn lengths_read_the_ways_people_type_them() {
        for (text, seconds) in [
            ("", 0),
            ("90", 90),
            ("90s", 90),
            ("3m", 180),
            ("5 min", 300),
            ("2 Minutos", 120),
            ("1h30m", 5400),
            ("1h 30", 3630),
            ("3:00", 180),
            ("1:30:05", 5405),
        ] {
            assert_eq!(seconds_in(text), Some(seconds), "{text}");
        }
        for text in [
            "pizza",
            "3x",
            "-5",
            "m",
            "1:2:3:4",
            "3:aa",
            "99999999999999999999",
        ] {
            assert_eq!(seconds_in(text), None, "{text}");
        }
    }
}
