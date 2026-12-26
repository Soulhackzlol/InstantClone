//! The phone deck: a page on the streamer's phone with their keys, the
//! delay, scenes, counters and goals, served on this PC's network address
//! while it is switched on (see `server`).
//!
//! Getting in: the dashboard shows a QR code (and a link) holding a
//! single-use code, and a 6-digit code to type for phones whose camera
//! shows a local address as text. The phone trades either for a cookie; with a dashboard
//! password, the phone must type that too. A phone's pass lasts until the
//! deck switches off: by hand, or by itself 10 minutes after the stream
//! ends (12 hours if no stream starts). A phone remembered with the
//! password keeps its pass, and keeps the deck on, until it is forgotten.
//!
//! What a phone may do is narrow: read the delay and what its tiles show,
//! press its keys, run the delay, and edit its own layout. Settings,
//! destinations and integrations' steps stay on the PC.

pub mod deck;
pub mod icons;
mod server;

pub use server::serve_pc;

use crate::auth::RateLimiter;
use crate::config::{PhoneDevice, Settings, MAX_PHONE_DEVICES};
use crate::controller::Controller;
use crate::json::{self, Value};
use crate::sync::Mutex;
use std::net::SocketAddrV4;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::sync::{watch, Notify};
use tokio::task::JoinHandle;

/// How long a phone stays in after the stream ends, so a short drop or a
/// restart of OBS never logs it out.
const GRACE_MS: u64 = 10 * 60 * 1000;
/// How long the deck stays on when no stream starts at all.
const NO_STREAM_MS: u64 = 12 * 60 * 60 * 1000;
/// How often the deck checks the stream, the network and its listener.
const CHECK_EVERY: Duration = Duration::from_secs(2);
/// Most phones in at once; joining past it ends the oldest unremembered.
const MAX_SESSIONS: usize = 8;
/// Ports tried after the configured one when it is taken.
const PORT_TRIES: u16 = 10;
/// Digits in the code typed on the phone.
const SHORT_CODE_LEN: usize = 6;
/// Wrong typed codes, from any phone, before both codes change: six digits
/// are few enough to guess at, so the misses count across addresses too.
const MAX_SHORT_MISSES: u32 = 5;
/// After those misses, typed codes stop working for everyone for this long,
/// doubling each time up to `MAX_SHORT_PAUSE_MS`. New codes alone would not
/// slow a guesser: each guess has the same one-in-a-million chance. With the
/// pauses, a deck left on for 12 hours takes under a hundred guesses.
const SHORT_PAUSE_MS: u64 = 60_000;
const MAX_SHORT_PAUSE_MS: u64 = 3_600_000;
/// What the delay log says pressed a key.
pub const SOURCE: &str = "phone deck";

static SERVICE: OnceLock<Arc<Phone>> = OnceLock::new();

/// The phone deck, once `start` ran.
pub fn service() -> Option<&'static Arc<Phone>> {
    SERVICE.get()
}

/// One phone that is in.
struct Session {
    /// Short and public: the dashboard names phones by it.
    id: String,
    /// SHA-256 of the cookie, never the cookie itself.
    token_hash: String,
    name: String,
    joined_ms: u64,
    seen_ms: u64,
    /// The last key pressed, and when.
    pressed: String,
    pressed_ms: u64,
    /// Feeds this phone has open: it counts as connected while one is.
    feeds: u32,
    remembered: bool,
}

#[derive(Default)]
struct State {
    on: bool,
    since_ms: u64,
    /// When the stream was last seen live since the deck came on, 0 for
    /// not yet.
    live_ms: u64,
    /// Whether the stream was live at the last check: the card's line about
    /// when the deck ends changes when this does.
    was_live: bool,
    /// The codes the next phone can join with.
    codes: JoinCodes,
    sessions: Vec<Session>,
    listening: Option<SocketAddrV4>,
    listener: Option<JoinHandle<()>>,
    /// Why the deck can't be reached, for the dashboard.
    problem: String,
}

pub struct Phone {
    state: Mutex<State>,
    pub(crate) ctrl: Arc<Controller>,
    pub(crate) settings: Arc<watch::Sender<Settings>>,
    pub(crate) cfg_path: PathBuf,
    /// Wrong codes and passwords, per phone address.
    joins: RateLimiter,
    /// The cookie's name: per config, like the dashboard's.
    pub(crate) cookie: String,
    /// Wakes the watcher early, so switching on or a new port takes effect
    /// at once rather than at the next check.
    wake: Notify,
}

fn now_ms() -> u64 {
    crate::integrations::twitch::unix_ms()
}

/// The codes the next phone can join with: the long one rides in the QR
/// code, the short one is typed. Both work once and change together.
#[derive(Default)]
struct JoinCodes {
    long: String,
    short: String,
    /// Wrong typed codes since they last changed.
    short_misses: u32,
    /// Times too many wrong codes paused typing since the deck switched on.
    short_pauses: u32,
    /// Until when typed codes don't work (ms since the epoch).
    short_paused_until_ms: u64,
}

impl JoinCodes {
    fn renew(&mut self) {
        let random = crate::crypto::random_token();
        self.long = random[..24].to_string();
        // 64 random bits folded into six digits: the skew is far too small
        // to help a guess.
        let number = u64::from_str_radix(&random[24..40], 16).unwrap_or_default();
        self.short = format!("{:0width$}", number % 1_000_000, width = SHORT_CODE_LEN);
        self.short_misses = 0;
    }

    fn clear(&mut self) {
        *self = Self::default();
    }

    /// While typing is paused: how long until it works again.
    fn short_paused(&self, sent: &str, now_ms: u64) -> Option<u64> {
        if !is_short_code(sent) || now_ms >= self.short_paused_until_ms {
            return None;
        }
        Some(self.short_paused_until_ms - now_ms)
    }

    /// Compared in constant time. No code means no way in.
    fn matches(&self, sent: &str) -> bool {
        let code = if is_short_code(sent) {
            &self.short
        } else {
            &self.long
        };
        !code.is_empty() && crate::crypto::constant_time_eq(code.as_bytes(), sent.as_bytes())
    }

    /// Count a wrong typed code. When that was one too many, both codes
    /// change and typing pauses: gives how long the pause lasts.
    fn missed(&mut self, sent: &str, now_ms: u64) -> Option<u64> {
        if !is_short_code(sent) || self.short.is_empty() {
            return None;
        }
        self.short_misses += 1;
        if self.short_misses < MAX_SHORT_MISSES {
            return None;
        }
        self.renew();
        let pause = SHORT_PAUSE_MS
            .saturating_mul(1 << self.short_pauses.min(10))
            .min(MAX_SHORT_PAUSE_MS);
        self.short_pauses += 1;
        self.short_paused_until_ms = now_ms + pause;
        Some(pause)
    }
}

fn is_short_code(sent: &str) -> bool {
    sent.len() == SHORT_CODE_LEN && sent.bytes().all(|b| b.is_ascii_digit())
}

/// When the pass of a phone that isn't remembered ends, with no stream
/// since: a phone that joined after the last one (a remembered phone keeps
/// the deck on) gets the time a deck just switched on would.
fn pass_ends_ms(joined_ms: u64, last_live_ms: u64) -> u64 {
    if joined_ms > last_live_ms {
        joined_ms + NO_STREAM_MS
    } else {
        last_live_ms + GRACE_MS
    }
}

fn hash(token: &str) -> String {
    crate::sha256::hex(token.as_bytes())
}

/// Dashboards showing the Phone deck card fetch it again.
fn changed() {
    crate::revisions::bump(crate::revisions::Topic::Phone);
}

/// Start the phone deck's watcher. It stays off until switched on, or
/// comes on at once when a remembered phone keeps it on.
pub fn start(
    ctrl: Arc<Controller>,
    settings: Arc<watch::Sender<Settings>>,
    cfg_path: PathBuf,
) -> Arc<Phone> {
    let cookie = crate::web::phone_cookie_name(&cfg_path);
    let phone = Arc::new(Phone {
        state: Mutex::new(State::default()),
        ctrl,
        settings,
        cfg_path,
        // 5 misses, then a lockout from 15 s up to 15 min.
        joins: RateLimiter::new(
            5,
            Duration::from_secs(15),
            Duration::from_secs(15 * 60),
            Duration::from_secs(15 * 60),
        ),
        cookie,
        wake: Notify::new(),
    });
    let _ = SERVICE.set(phone.clone());
    if phone.stays_on(&phone.settings.borrow()) {
        phone.switch(true);
    }
    tokio::spawn(watch_deck(phone.clone()));
    phone
}

/// Keep the deck's listener in step with the switch and the network, and
/// switch it off once the stream is long over.
async fn watch_deck(phone: Arc<Phone>) {
    loop {
        phone.check_stream();
        phone.keep_listening().await;
        tokio::select! {
            () = tokio::time::sleep(CHECK_EVERY) => {}
            () = phone.wake.notified() => {}
        }
    }
}

/// The dashboard password changed (or went away): no phone stays
/// remembered, since each proved the old one. Part of that settings write.
pub fn forget_all_phones(s: &mut Settings) {
    s.phone_devices.clear();
    s.phone_stay_on = false;
}

/// The dashboard password changed: every phone gets in again with the new
/// one, through a new code, like every dashboard session.
pub fn sign_out_all() {
    let Some(phone) = service() else { return };
    let mut state = phone.state.lock();
    state.sessions.clear();
    if state.on {
        state.codes.renew();
    }
    drop(state);
    changed();
}

/// What a phone joining asked for.
pub struct Join<'a> {
    pub code: &'a str,
    pub password: &'a str,
    pub remember: bool,
    pub user_agent: &'a str,
    pub peer_ip: &'a str,
}

/// Why a phone wasn't let in.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// The dashboard has a password and the phone hasn't sent it yet: the
    /// page asks for it. Not a wrong try.
    NeedPassword,
    /// The password sent was wrong: the page asks again.
    WrongPassword,
    Why(String),
}

/// Why a code didn't work, in the words of how it was sent.
fn wrong_code_message(sent: &str) -> String {
    let text = if is_short_code(sent) {
        "That code isn't right, or was used already. Check the one on your PC."
    } else {
        "This code was used already. Scan the new one on your PC."
    };
    text.to_string()
}

/// Typed codes are paused for everyone after too many wrong ones.
fn short_paused_message(wait_ms: u64) -> String {
    format!(
        "Too many wrong codes. Wait {} min, or scan the QR code on your PC.",
        wait_ms.div_ceil(60_000).max(1)
    )
}

fn too_many(wait: std::time::Duration) -> Refused {
    Refused::Why(format!(
        "Too many tries. Wait {} s, then try the code again.",
        wait.as_secs().max(1)
    ))
}

impl Phone {
    /// A remembered phone keeps the deck on, but only with a password set:
    /// without one, nothing could be remembered safely.
    fn stays_on(&self, s: &Settings) -> bool {
        s.phone_stay_on && !s.phone_devices.is_empty() && !s.dashboard_password_hash.is_empty()
    }

    /// Switch the deck on (a fresh code) or off (every unremembered phone
    /// out, and it no longer stays on).
    pub fn switch(&self, on: bool) {
        let mut state = self.state.lock();
        if on == state.on {
            return;
        }
        state.on = on;
        changed();
        if on {
            let now = now_ms();
            state.since_ms = now;
            state.live_ms = if self.ctrl.ingest_alive() { now } else { 0 };
            state.codes.renew();
            state.problem.clear();
            self.wake.notify_one();
        } else {
            state.sessions.clear();
            state.codes.clear();
            drop(state);
            if self.settings.borrow().phone_stay_on {
                let _ = self.change_settings(|s| {
                    s.phone_stay_on = false;
                    Ok(())
                });
            }
        }
    }

    fn check_stream(&self) {
        let stays = self.stays_on(&self.settings.borrow());
        let live = self.ctrl.ingest_alive();
        let mut state = self.state.lock();
        if !state.on {
            return;
        }
        let now = now_ms();
        if live {
            state.live_ms = now;
        }
        if live != state.was_live {
            state.was_live = live;
            changed();
        }
        let over = match state.live_ms {
            0 => now.saturating_sub(state.since_ms) > NO_STREAM_MS,
            last => now.saturating_sub(last) > GRACE_MS,
        };
        if over && !stays {
            let why = if state.live_ms == 0 {
                "no stream in 12 hours"
            } else {
                "the stream ended 10 minutes ago"
            };
            drop(state);
            self.ctrl.log(format!("[phone deck] off: {why}"));
            self.switch(false);
        } else if over {
            // Remembered phones stay; the others' passes end with the stream.
            let (before, last_live) = (state.sessions.len(), state.live_ms);
            state
                .sessions
                .retain(|s| s.remembered || now < pass_ends_ms(s.joined_ms, last_live));
            if state.sessions.len() != before {
                changed();
            }
        }
    }

    /// Listen on this PC's network address while on; stop while off. A new
    /// address (another Wi-Fi) moves the listener with it.
    async fn keep_listening(self: &Arc<Self>) {
        let (on, listening, running) = {
            let state = self.state.lock();
            let running = state.listener.as_ref().is_some_and(|h| !h.is_finished());
            (state.on, state.listening, running)
        };
        if !on {
            self.stop_listening();
            return;
        }
        let Some(ip) = crate::lan::local_ipv4() else {
            self.stop_listening();
            self.set_problem("This PC isn't on a network. Connect it to your Wi-Fi or router.");
            return;
        };
        if running && listening.is_some_and(|a| *a.ip() == ip) {
            return;
        }
        self.stop_listening();
        let wanted = self.settings.borrow().phone_port;
        match server::bind(ip, wanted, PORT_TRIES).await {
            Ok((listener, addr)) => {
                // No address: the log is on the dashboard, which may be on stream.
                self.ctrl
                    .log(format!("[phone deck] on, port {}", addr.port()));
                let task = tokio::spawn(server::accept(listener, self.clone()));
                let mut state = self.state.lock();
                state.listening = Some(addr);
                state.listener = Some(task);
                state.problem.clear();
                changed();
            }
            Err(why) => self.set_problem(&why),
        }
    }

    fn set_problem(&self, why: &str) {
        let mut state = self.state.lock();
        if state.problem != why {
            state.problem = why.to_string();
            changed();
        }
    }

    fn stop_listening(&self) {
        let mut state = self.state.lock();
        if let Some(task) = state.listener.take() {
            task.abort();
        }
        if state.listening.take().is_some() {
            changed();
        }
    }

    /// Save a settings change, the way every settings write goes. A change
    /// that says no leaves everything as it was.
    pub(crate) fn change_settings(
        &self,
        change: impl FnOnce(&mut Settings) -> Result<(), String>,
    ) -> Result<(), String> {
        let _guard = crate::web::settings_write_guard();
        let mut next = self.settings.borrow().clone();
        change(&mut next)?;
        next.save(&self.cfg_path)
            .map_err(|e| format!("couldn't save: {e}"))?;
        self.settings.send_replace(next);
        Ok(())
    }

    // ---- Phones getting in ----

    /// A phone trading its code (and the password, when one is set) for a
    /// pass. Gives the cookie to set, or why not.
    pub async fn join(&self, join: Join<'_>) -> Result<String, Refused> {
        if let Err(wait) = self.joins.check(join.peer_ip) {
            return Err(too_many(wait));
        }
        {
            let mut state = self.state.lock();
            if !state.on {
                return Err(Refused::Why(
                    "The phone deck is off. Switch it on in InstantClone.".to_string(),
                ));
            }
            if let Some(wait) = state.codes.short_paused(join.code, now_ms()) {
                return Err(Refused::Why(short_paused_message(wait)));
            }
            if !state.codes.matches(join.code) {
                let paused = state.codes.missed(join.code, now_ms());
                drop(state);
                self.joins.record_failure(join.peer_ip);
                if let Some(wait) = paused {
                    changed();
                    return Err(Refused::Why(short_paused_message(wait)));
                }
                return Err(Refused::Why(wrong_code_message(join.code)));
            }
        }
        let stored = self.settings.borrow().dashboard_password_hash.clone();
        if !stored.is_empty() {
            // Asking for the password is not a wrong try, and keeps the code.
            if join.password.is_empty() {
                return Err(Refused::NeedPassword);
            }
            // Counted before the slow check, so a burst can't all slip past.
            if let Err(wait) = self.joins.check_and_count(join.peer_ip) {
                return Err(too_many(wait));
            }
            let password = join.password.to_string();
            let right = tokio::task::spawn_blocking(move || {
                crate::crypto::verify_password(&password, &stored)
            })
            .await
            .unwrap_or(false);
            if !right {
                return Err(Refused::WrongPassword);
            }
        }
        self.joins.record_success(join.peer_ip);
        let remember = join.remember && !self.settings.borrow().dashboard_password_hash.is_empty();
        self.let_in(join.code, device_name(join.user_agent), remember)
    }

    /// The phone is in: a new pass, and a new code for the next phone.
    /// `code` is checked again here, so two phones racing on one code
    /// can't both get in.
    fn let_in(&self, code: &str, name: String, remember: bool) -> Result<String, Refused> {
        let token = crate::crypto::random_token();
        let now = now_ms();
        let session = Session {
            id: crate::crypto::random_token()[..8].to_string(),
            token_hash: hash(&token),
            name,
            joined_ms: now,
            seen_ms: now,
            pressed: String::new(),
            pressed_ms: 0,
            feeds: 0,
            remembered: false,
        };
        let id = session.id.clone();
        {
            let mut state = self.state.lock();
            if !state.on || !state.codes.matches(code) {
                return Err(Refused::Why(wrong_code_message(code)));
            }
            // The codes work once: the next phone needs new ones.
            state.codes.renew();
            if state.sessions.len() >= MAX_SESSIONS {
                if let Some(oldest) = state.sessions.iter().position(|s| !s.remembered) {
                    state.sessions.remove(oldest);
                }
            }
            state.sessions.push(session);
        }
        self.ctrl.log("[phone deck] a phone joined");
        changed();
        if remember {
            self.remember(&id, true).map_err(Refused::Why)?;
        }
        Ok(token)
    }

    /// Which phone a cookie belongs to, if it is still in. A remembered
    /// phone's pass outlives a restart: it comes back from the settings.
    pub(crate) fn session_for(&self, cookie: &str) -> Option<String> {
        if cookie.len() != 64 {
            return None;
        }
        let token_hash = hash(cookie);
        let now = now_ms();
        let mut state = self.state.lock();
        if !state.on {
            return None;
        }
        if let Some(s) = state
            .sessions
            .iter_mut()
            .find(|s| s.token_hash == token_hash)
        {
            s.seen_ms = now;
            return Some(s.id.clone());
        }
        let device = self
            .settings
            .borrow()
            .phone_devices
            .iter()
            .find(|d| d.token_hash == token_hash)
            .cloned()?;
        state.sessions.push(Session {
            id: device.id.clone(),
            token_hash,
            name: device.name,
            joined_ms: now,
            seen_ms: now,
            pressed: String::new(),
            pressed_ms: 0,
            feeds: 0,
            remembered: true,
        });
        changed();
        Some(device.id)
    }

    /// A phone's feed opened (`true`) or closed.
    pub(crate) fn feed_open(&self, session_id: &str, open: bool) {
        let mut state = self.state.lock();
        if let Some(s) = state.sessions.iter_mut().find(|s| s.id == session_id) {
            let was = s.feeds > 0;
            s.feeds = if open {
                s.feeds + 1
            } else {
                s.feeds.saturating_sub(1)
            };
            if was != (s.feeds > 0) {
                changed();
            }
        }
    }

    pub(crate) fn note_press(&self, session_id: &str, what: &str) {
        let mut state = self.state.lock();
        if let Some(s) = state.sessions.iter_mut().find(|s| s.id == session_id) {
            s.pressed = what.chars().take(40).collect();
            s.pressed_ms = now_ms();
            changed();
        }
    }

    /// Whether this phone's pass still holds: ended phones drop their feed.
    pub(crate) fn is_in(&self, session_id: &str) -> bool {
        let state = self.state.lock();
        state.on && state.sessions.iter().any(|s| s.id == session_id)
    }

    // ---- The dashboard's side ----

    /// End one phone's pass. A remembered phone is forgotten too, or it
    /// would come straight back.
    pub fn end(&self, session_id: &str) -> Result<(), String> {
        let remembered = self
            .settings
            .borrow()
            .phone_devices
            .iter()
            .any(|d| d.id == session_id);
        // Forgotten first: a request from it in between would bring it back.
        let forgotten = if remembered {
            self.forget(session_id)
        } else {
            Ok(())
        };
        self.state.lock().sessions.retain(|s| s.id != session_id);
        changed();
        forgotten
    }

    /// Remember a phone that is in (it keeps its pass and keeps the deck
    /// on), or stop remembering it. Needs a dashboard password.
    pub fn remember(&self, session_id: &str, yes: bool) -> Result<(), String> {
        if !yes {
            return self.forget(session_id);
        }
        if self.settings.borrow().dashboard_password_hash.is_empty() {
            return Err("Set a dashboard password first, in System, Access.".to_string());
        }
        let device = {
            let mut state = self.state.lock();
            let s = state
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or("That phone isn't connected anymore.")?;
            s.remembered = true;
            PhoneDevice {
                id: s.id.clone(),
                name: s.name.clone(),
                token_hash: s.token_hash.clone(),
                added_ms: now_ms(),
            }
        };
        self.change_settings(|s| {
            s.phone_devices.retain(|d| d.id != device.id);
            if s.phone_devices.len() >= MAX_PHONE_DEVICES {
                s.phone_devices.remove(0);
            }
            s.phone_devices.push(device);
            s.phone_stay_on = true;
            Ok(())
        })?;
        changed();
        Ok(())
    }

    /// Stop remembering a phone. Its pass ends with the stream, like any.
    pub fn forget(&self, device_id: &str) -> Result<(), String> {
        {
            let mut state = self.state.lock();
            if let Some(s) = state.sessions.iter_mut().find(|s| s.id == device_id) {
                s.remembered = false;
            }
        }
        self.change_settings(|s| {
            s.phone_devices.retain(|d| d.id != device_id);
            if s.phone_devices.is_empty() {
                s.phone_stay_on = false;
            }
            Ok(())
        })?;
        changed();
        Ok(())
    }

    /// Everything the dashboard's Phone deck card shows. Admin only: it
    /// holds the codes.
    pub fn status_json(&self) -> Value {
        // Let go of the settings before locking `state`: `session_for` reads
        // them with `state` locked, and the two orders could wait on each
        // other for good.
        let (has_password, stays, port, devices) = {
            let s = self.settings.borrow();
            (
                !s.dashboard_password_hash.is_empty(),
                self.stays_on(&s),
                s.phone_port,
                s.phone_devices.clone(),
            )
        };
        let state = self.state.lock();
        let (url, address, short) = match (state.on, state.listening) {
            (true, Some(addr)) => (
                format!("http://{addr}/#k={}", state.codes.long),
                format!("http://{addr}"),
                state.codes.short.clone(),
            ),
            _ => Default::default(),
        };
        let phones = state.sessions.iter().map(|p| {
            json::obj([
                ("id", json::str(&p.id)),
                ("name", json::str(&p.name)),
                ("connected", Value::Bool(p.feeds > 0)),
                ("joined_ms", Value::Num(p.joined_ms as f64)),
                ("seen_ms", Value::Num(p.seen_ms as f64)),
                ("pressed", json::str(&p.pressed)),
                ("pressed_ms", Value::Num(p.pressed_ms as f64)),
                ("remembered", Value::Bool(p.remembered)),
            ])
        });
        let remembered = devices.iter().map(|d| {
            json::obj([
                ("id", json::str(&d.id)),
                ("name", json::str(&d.name)),
                ("added_ms", Value::Num(d.added_ms as f64)),
            ])
        });
        let ends_ms = match (state.on, stays, state.live_ms) {
            (false, ..) | (true, true, _) => 0,
            (true, false, 0) => state.since_ms + NO_STREAM_MS,
            (true, false, last) => last + GRACE_MS,
        };
        json::obj([
            ("on", Value::Bool(state.on)),
            ("url", json::str(url)),
            ("address", json::str(address)),
            ("short", json::str(short)),
            ("problem", json::str(&state.problem)),
            ("password", Value::Bool(has_password)),
            ("port", Value::Num(f64::from(port))),
            ("stays_on", Value::Bool(stays)),
            ("live", Value::Bool(self.ctrl.ingest_alive())),
            ("ends_ms", Value::Num(ends_ms as f64)),
            ("phones", Value::Arr(phones.collect())),
            ("remembered", Value::Arr(remembered.collect())),
        ])
    }
}

type Reply = (&'static str, &'static str, String);

/// The dashboard's Phone deck card: `GET /phone` for how it stands, and
/// `POST /phone/<switch|end|remember|forget|port>` to change it. None for
/// a path that isn't one of these.
pub fn dashboard_route(method: &str, path: &str, body: &str) -> Option<Reply> {
    let phone = service()?;
    let asked = json::parse(body).unwrap_or(Value::Null);
    let id = asked.str_or("id", "");
    let outcome = match (method, path) {
        ("GET", "/phone") => Ok(()),
        ("POST", "/phone/switch") => {
            phone.switch(asked.bool_or("on", false));
            Ok(())
        }
        ("POST", "/phone/end") => phone.end(id),
        ("POST", "/phone/remember") => phone.remember(id, asked.bool_or("remember", true)),
        ("POST", "/phone/forget") => phone.forget(id),
        ("POST", "/phone/port") => phone.set_port(asked.u64_or("port", 0)),
        _ => return None,
    };
    Some(match outcome {
        Ok(()) => ("200 OK", "application/json", phone.status_json().to_json()),
        Err(why) => {
            let body = json::obj([("ok", Value::Bool(false)), ("error", json::str(why))]);
            ("400 Bad Request", "application/json", body.to_json())
        }
    })
}

impl Phone {
    /// Serve the deck on another port: the listener moves on its next check.
    fn set_port(&self, port: u64) -> Result<(), String> {
        let port = u16::try_from(port)
            .ok()
            .filter(|p| *p >= 1024)
            .ok_or("Pick a port from 1024 to 65535.")?;
        let taken = {
            let s = self.settings.borrow();
            port == s.web_port || port == s.ingest_port
        };
        if taken {
            return Err("InstantClone uses that port already. Pick another.".to_string());
        }
        self.change_settings(|s| {
            s.phone_port = port;
            Ok(())
        })?;
        self.stop_listening();
        self.wake.notify_one();
        Ok(())
    }
}

/// "iPhone, Safari", "Android, Chrome": enough to tell phones apart.
fn device_name(user_agent: &str) -> String {
    let ua = user_agent;
    let device = if ua.contains("iPhone") {
        "iPhone"
    } else if ua.contains("iPad") {
        "iPad"
    } else if ua.contains("Android") {
        "Android"
    } else if ua.contains("Windows") {
        "Windows PC"
    } else if ua.contains("Mac OS") {
        "Mac"
    } else {
        "Phone"
    };
    let browser = if ua.contains("Edg") {
        "Edge"
    } else if ua.contains("Firefox") || ua.contains("FxiOS") {
        "Firefox"
    } else if ua.contains("SamsungBrowser") {
        "Samsung Internet"
    } else if ua.contains("Chrome") || ua.contains("CriOS") {
        "Chrome"
    } else if ua.contains("Safari") {
        "Safari"
    } else {
        ""
    };
    match browser {
        "" => device.to_string(),
        b => format!("{device}, {b}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_is_named_by_its_device_and_browser() {
        let iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) \
                      AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";
        assert_eq!(device_name(iphone), "iPhone, Safari");
        let android = "Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 \
                       (KHTML, like Gecko) Chrome/120.0 Mobile Safari/537.36";
        assert_eq!(device_name(android), "Android, Chrome");
        assert_eq!(device_name(""), "Phone");
    }

    #[test]
    fn a_phone_that_joins_long_after_the_stream_stays_in() {
        let stream_ended = 1_000;
        let joined = stream_ended + 5 * NO_STREAM_MS;
        assert_eq!(pass_ends_ms(joined, stream_ended), joined + NO_STREAM_MS);
        assert_eq!(pass_ends_ms(joined, 0), joined + NO_STREAM_MS);
        assert_eq!(
            pass_ends_ms(500, stream_ended),
            stream_ended + GRACE_MS,
            "one from the stream ends with it"
        );
    }

    #[test]
    fn either_code_lets_a_phone_in_and_both_change_together() {
        let mut codes = JoinCodes::default();
        assert!(!codes.matches(""), "no codes before the deck is on");
        codes.renew();
        assert_eq!(codes.long.len(), 24);
        assert!(is_short_code(&codes.short), "six digits: {}", codes.short);
        assert!(codes.matches(&codes.long.clone()));
        assert!(codes.matches(&codes.short.clone()));
        let old_long = codes.long.clone();
        codes.renew();
        assert!(!codes.matches(&old_long), "a used code no longer works");
    }

    #[test]
    fn wrong_typed_codes_change_both_codes_after_a_few() {
        let mut codes = JoinCodes::default();
        codes.renew();
        let long = codes.long.clone();
        let wrong = if codes.short == "000000" {
            "111111"
        } else {
            "000000"
        };
        for _ in 1..MAX_SHORT_MISSES {
            assert_eq!(codes.missed(wrong, 0), None);
        }
        assert_eq!(
            codes.missed(wrong, 0),
            Some(SHORT_PAUSE_MS),
            "the last miss changes the codes"
        );
        assert_ne!(codes.long, long);
        assert_eq!(codes.short_misses, 0);
        // A wrong QR code is not a guess at the typed one.
        assert_eq!(codes.missed("0123456789abcdef01234567", 0), None);
        assert_eq!(codes.short_misses, 0);
    }

    #[test]
    fn typing_pauses_for_everyone_longer_each_time() {
        let mut codes = JoinCodes::default();
        codes.renew();
        let mut now = 0;
        let mut pauses = Vec::new();
        for _ in 0..8 {
            let wrong = if codes.short == "000000" {
                "111111"
            } else {
                "000000"
            };
            let pause = (0..MAX_SHORT_MISSES)
                .find_map(|_| codes.missed(wrong, now))
                .unwrap();
            // Even the right code waits, and so does any address.
            let right = codes.short.clone();
            assert_eq!(codes.short_paused(&right, now + 1), Some(pause - 1));
            // The QR code still works during a pause.
            assert_eq!(codes.short_paused(&codes.long.clone(), now + 1), None);
            pauses.push(pause);
            now += pause;
            assert_eq!(
                codes.short_paused(&right, now),
                None,
                "typing works again after"
            );
        }
        let minutes: Vec<u64> = pauses.iter().map(|p| p / 60_000).collect();
        assert_eq!(minutes, [1, 2, 4, 8, 16, 32, 60, 60]);
        codes.clear();
        codes.renew();
        let wrong = if codes.short == "000000" {
            "111111"
        } else {
            "000000"
        };
        let pause = (0..MAX_SHORT_MISSES)
            .find_map(|_| codes.missed(wrong, now))
            .unwrap();
        assert_eq!(
            pause, SHORT_PAUSE_MS,
            "switching the deck off and on starts over"
        );
    }

    #[test]
    fn a_switched_off_deck_takes_no_code() {
        let mut codes = JoinCodes::default();
        codes.renew();
        let short = codes.short.clone();
        codes.clear();
        assert!(!codes.matches(&short));
        assert_eq!(codes.missed(&short, 0), None, "nothing to count once off");
    }

    /// A deck switched on, with its settings in a folder of its own.
    struct Deck {
        phone: Phone,
        dir: crate::test_support::TestDir,
    }

    impl Deck {
        fn new(password: &str) -> Self {
            let dir = crate::test_support::TestDir::new("ic-phone-join");
            let ring = crate::buffer::DiskRing::create(&dir.join("ring.buf"), 1 << 20).unwrap();
            let mut settings = Settings::defaults();
            if !password.is_empty() {
                settings.dashboard_password_hash = crate::crypto::hash_password(password);
            }
            let wait = Duration::from_secs(60);
            let phone = Phone {
                state: Mutex::new(State::default()),
                ctrl: Arc::new(Controller::new(Arc::new(ring), 0)),
                settings: Arc::new(watch::channel(settings).0),
                cfg_path: dir.join("instantclone.cfg"),
                joins: RateLimiter::new(5, wait, wait, wait),
                cookie: "test".to_string(),
                wake: Notify::new(),
            };
            phone.switch(true);
            Deck { phone, dir }
        }

        fn codes(&self) -> (String, String) {
            let state = self.phone.state.lock();
            (state.codes.long.clone(), state.codes.short.clone())
        }

        async fn join(&self, code: &str, password: &str) -> Result<String, Refused> {
            self.join_as(code, password, false).await
        }

        async fn join_as(&self, code: &str, pw: &str, remember: bool) -> Result<String, Refused> {
            let join = Join {
                code,
                password: pw,
                remember,
                user_agent: "Mozilla/5.0 (Linux; Android 14) Chrome/120.0",
                peer_ip: "192.0.2.7",
            };
            self.phone.join(join).await
        }

        /// The same deck after InstantClone restarts: only what was saved.
        fn restarted(self) -> Self {
            let saved = Settings::load(&self.phone.cfg_path).expect("saved settings");
            let again = Deck::new("");
            again.phone.settings.send_replace(saved);
            drop(self.dir);
            again
        }
    }

    #[tokio::test]
    async fn only_the_current_code_lets_a_phone_in_and_only_once() {
        let deck = Deck::new("");
        let (long, short) = deck.codes();
        let wrong = if short == "000000" {
            "111111"
        } else {
            "000000"
        };

        assert!(matches!(deck.join(wrong, "").await, Err(Refused::Why(_))));
        assert!(matches!(deck.join("", "").await, Err(Refused::Why(_))));
        let pass = deck.join(&short, "").await.expect("the code on the PC");

        assert!(deck.phone.session_for(&pass).is_some());
        assert_eq!(
            deck.phone.session_for(&"0".repeat(64)),
            None,
            "a made-up pass"
        );
        for used in [&long, &short] {
            assert!(
                matches!(deck.join(used, "").await, Err(Refused::Why(_))),
                "both codes are used up by one phone"
            );
        }
    }

    #[tokio::test]
    async fn a_password_is_asked_for_checked_and_never_skipped() {
        let deck = Deck::new("open sesame");
        let (long, _) = deck.codes();

        assert_eq!(deck.join(&long, "").await, Err(Refused::NeedPassword));
        assert_eq!(deck.join(&long, "guess").await, Err(Refused::WrongPassword));
        assert!(deck.phone.state.lock().sessions.is_empty());

        let pass = deck
            .join(&long, "open sesame")
            .await
            .expect("the right one");
        assert!(deck.phone.session_for(&pass).is_some());
    }

    #[tokio::test]
    async fn guessing_the_password_locks_that_phone_out() {
        let deck = Deck::new("open sesame");
        let (long, _) = deck.codes();
        for _ in 0..5 {
            assert_eq!(deck.join(&long, "guess").await, Err(Refused::WrongPassword));
        }
        assert!(
            matches!(deck.join(&long, "open sesame").await, Err(Refused::Why(_))),
            "even the right password waits now"
        );
    }

    #[tokio::test]
    async fn switching_the_deck_off_ends_every_pass_and_code() {
        let deck = Deck::new("");
        let pass = deck.join(&deck.codes().0, "").await.unwrap();
        let (long, _) = deck.codes();

        deck.phone.switch(false);

        assert_eq!(deck.phone.session_for(&pass), None);
        assert!(matches!(deck.join(&long, "").await, Err(Refused::Why(_))));
        deck.phone.switch(true);
        assert_eq!(
            deck.phone.session_for(&pass),
            None,
            "not back with the deck"
        );
    }

    #[tokio::test]
    async fn a_remembered_phone_survives_a_restart_until_it_is_forgotten() {
        let deck = Deck::new("open sesame");
        let mut passes = Vec::new();
        for _ in 0..2 {
            let code = deck.codes().0;
            passes.push(deck.join_as(&code, "open sesame", true).await.unwrap());
        }
        let deck = deck.restarted();
        let first = deck.phone.session_for(&passes[0]).expect("remembered");
        let second = deck.phone.session_for(&passes[1]).expect("remembered");

        deck.phone.forget(&first).unwrap();

        let ids = |s: &Settings| -> Vec<String> {
            s.phone_devices.iter().map(|d| d.id.clone()).collect()
        };
        assert_eq!(
            ids(&deck.phone.settings.borrow()),
            std::slice::from_ref(&second)
        );
        assert!(deck.phone.settings.borrow().phone_stay_on);
        deck.phone.forget(&second).unwrap();
        assert!(!deck.phone.settings.borrow().phone_stay_on, "nobody left");
        let deck = deck.restarted();
        assert_eq!(deck.phone.session_for(&passes[0]), None);
    }

    #[tokio::test]
    async fn nothing_is_remembered_without_a_password() {
        let deck = Deck::new("");
        let code = deck.codes().0;
        deck.join_as(&code, "", true).await.unwrap();
        assert!(deck.phone.settings.borrow().phone_devices.is_empty());
    }

    #[test]
    fn the_codes_are_only_shown_while_the_deck_can_be_reached() {
        let deck = Deck::new("");
        let shown = || {
            let status = deck.phone.status_json();
            let text = |key| status.str_or(key, "").to_string();
            (text("url"), text("short"))
        };
        assert_eq!(shown(), Default::default(), "not listening yet");

        deck.phone.state.lock().listening = Some("192.0.2.1:7801".parse().unwrap());
        let (long, short) = deck.codes();
        assert_eq!(shown(), (format!("http://192.0.2.1:7801/#k={long}"), short));

        deck.phone.switch(false);
        assert_eq!(shown(), Default::default(), "switched off");
    }
}
