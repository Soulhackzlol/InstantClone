//! Persistent configuration: load from disk, save atomically, expose
//! platform presets so users only paste their stream key.
//!
//! File format is intentionally line-based "key=value" so the file is
//! editable by hand and trivially parseable without a serde dependency.
//! For wire transport (web UI), `to_json` emits a small JSON object.

use crate::crash_protection::{self, CrashProtection};
use crate::delay_transition::{self, DelayTransition};
use crate::integrations::model::{DiscordChannel, Integration, PhoneConnection, MAX_INTEGRATIONS};
use crate::json;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Hard ceilings used when parsing the on-disk config. A line like
/// `destination.4294967295.id=x` (hand-edited typo or attacker-fed file)
/// would otherwise drive `Vec::push` billions of times before the field
/// even applies, OOMing the process. 128 destinations and 256 profiles
/// are both already absurd for a single streamer.
const MAX_DESTINATIONS: usize = 128;
const MAX_PROFILES: usize = 256;
/// Ceiling on saved dock layouts (each is one OBS browser dock's widget
/// arrangement). Persisted server-side so a layout survives OBS clearing
/// its browser cache; capped so a runaway client can't bloat the config.
pub const MAX_DOCKS: usize = 64;
/// Max serialized length of one dock layout blob. Comfortably fits the
/// widget list; guards the on-disk file against a giant POST body.
pub const MAX_DOCK_LAYOUT_LEN: usize = 8 * 1024;
/// Minimum on-disk buffer size (MB). Below this, the ring is too small
/// to hold a single typical IDR (which can be 100 KB at 1080p60).
/// Also guards against the `% 0` panic in `DiskRing::append` if a
/// hand-edited config sets `buffer_mb=0`.
const MIN_BUFFER_MB: u64 = 50;
// 1 TiB. Guards `buffer_bytes()` against overflow from a hand-edited config.
const MAX_BUFFER_MB: u64 = 1024 * 1024;
/// Longest delay anything can arm: 1 hour. The buffer size is what really
/// limits a delay (arming refuses one it can't hold at the stream's
/// bitrate); this only stops a typo or a hand-edited config from asking for
/// days. The web pages hold the same number as `DELAY_MAX_S`.
pub const MAX_DELAY_MS: u32 = 3_600_000;

/// Ports for the built-in "Local test sink" destination (platform
/// `"sink"`). The egress supervisor spawns `instantclone sink` as a
/// child process on these when such a destination is enabled. Fixed
/// (not configurable) on purpose: the sink's own CLI defaults (1936 /
/// 1937) are what people use for MANUAL sink runs and the e2e script,
/// so the managed instance stays out of their way on a high pair.
pub const SINK_RTMP_PORT: u16 = 19350;
pub const SINK_WEB_PORT: u16 = 19351;

/// The `ui_language` choices: "auto" follows the browser, the rest are the
/// languages the pages have strings for (see `web/i18n/`).
pub const UI_LANGUAGES: &[&str] = &["auto", "en", "es"];

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub ingest_port: u16,
    pub ingest_bind_all: bool, // true → 0.0.0.0, false → 127.0.0.1
    /// Optional shared secret an RTMP publisher must use as its stream key.
    /// Empty (the default) accepts any key, which is the right behaviour on a
    /// local machine. Set it to lock the ingest down when it is exposed to a
    /// network, so only OBS configured with this exact key can publish.
    pub ingest_key: String,

    // Legacy single-destination fields. Still present on disk for backward
    // compatibility - on load they get migrated into destinations[0] if
    // `destinations` was empty (i.e. config written before multi-dest).
    pub platform: String,
    pub stream_key: String,
    pub custom_egress_url: String,

    pub web_port: u16,
    pub web_bind_all: bool,
    /// Optional PBKDF2 hash of the dashboard password. Empty (the default)
    /// means auth is OFF and the dashboard/API are open exactly as before. Set
    /// means a login is required. Never sent to the client; the wire only
    /// carries an `auth_enabled` bool.
    pub dashboard_password_hash: String,
    /// Secret that lets the OBS dock (which cannot show a login form) through
    /// the gate for delay CONTROL only, never settings. Generated when auth is
    /// enabled, regenerable, empty when auth is off.
    pub dock_token: String,
    pub buffer_mb: u64,
    pub buffer_path: PathBuf,
    pub target_delay_ms: u32,
    pub armed_delay_ms: u32,
    pub configured: bool,
    pub profiles: Vec<DelayProfile>,
    pub destinations: Vec<Destination>,
    pub discord_webhook_url: String,
    pub overlays_dir: PathBuf,
    /// Whether the wire-level egress trace (instantclone-trace.log) is
    /// actively writing. Defaults to false (fresh installs ship it off);
    /// toggleable in the System tab so users can turn it on when diagnosing
    /// an issue, then off again so the file stops growing. Configs saved by
    /// early betas with `tracing_enabled=true` are still honoured on load.
    pub tracing_enabled: bool,
    /// Behaviour: when OBS's RTMP publisher handshake completes, auto-arm
    /// the delay at `auto_arm_delay_ms`. Off by default - the
    /// deliberate-arm-then-activate flow stays the explicit one. Turning
    /// this on suits streamers who *always* want delay (tournament
    /// players, IRL streamers behind a delay-for-safety) and don't want
    /// to remember to arm every session.
    pub auto_arm_on_connect: bool,
    /// Behaviour: when the buffer hits the armed amount and phase
    /// transitions to "ready", auto-fire the activate. Independent of
    /// `auto_arm_on_connect`; with this on, every manual arm becomes
    /// a one-step "go live with delay" (you give up the deliberate
    /// click-when-i'm-ready moment, you get zero-touch delayed streaming).
    pub auto_activate_when_ready: bool,
    /// The Default delay: what `auto_arm_on_connect`, a hotkey, a MIDI pad,
    /// the tray and the phone arm. Only the streamer changes it, so a key
    /// always does the same thing whatever was armed by hand since.
    pub auto_arm_delay_ms: u32,
    /// The last delay armed, or 0. Only says how much of the stream to keep
    /// ready (see `usual_delay_ms`).
    pub last_delay_ms: u32,
    /// Whether InstantClone checks GitHub for a newer release: shortly after
    /// start and daily (see `update_check::watch_for_updates`), and when the
    /// dashboard loads. Default true - the check is a passive nicety (cached
    /// 10 min server-side, failures silent). Off for the privacy-minded or
    /// air-gapped: it is the app's one routine outbound call, so it gets
    /// an explicit opt-out in System -> About.
    pub update_check_enabled: bool,
    /// Windows: a quiet tray notification when an automatic check finds an
    /// update. Default true; the check itself is `update_check_enabled`.
    pub update_tray_notify: bool,
    /// Windows: the tray icon's colour, an index into
    /// `instance_lock::TRAY_COLORS`. Default 0, the brand blue. The colour
    /// shown can differ for one run (see `instance_lock::show_tray_color`).
    pub tray_color: u8,
    /// State: the update the tray last told the user about (a version, or a
    /// version and build hash for a new build of it), so each one is
    /// announced once, across restarts.
    pub update_notified: String,
    /// State: the version and build commit of the last build whose "what's
    /// new" the user saw (or the first build of a fresh install). A running
    /// build that differs is an update, in-app or by hand.
    pub last_seen_version: String,
    pub last_seen_commit: String,
    /// Whether a normal launch opens the dashboard in the browser. Default
    /// true. Turning it off suits streamers who keep InstantClone running
    /// in the tray (or autostart it) and don't want a tab every launch -
    /// the same effect as the `--no-browser` CLI flag, but persisted and
    /// reachable from the UI. The flag still forces suppression regardless.
    pub open_dashboard_on_launch: bool,
    /// The dashboard's and dock's language: one of `UI_LANGUAGES`. "auto"
    /// (the default) follows the browser's own language list.
    pub ui_language: String,
    /// Whether Streamlabs Desktop's Twitch streams are routed through
    /// InstantClone (see `streamlabs`). Off by default: it edits a file of
    /// Streamlabs' own, so only the streamer's Connect click turns it on.
    pub streamlabs_connect: bool,
    /// State: whether the built-in preset overlays have been seeded to the
    /// overlays folder as real files yet. Set true after the dashboard bakes
    /// them on first run, so deleting a seeded overlay doesn't bring it back.
    /// Reset to false (and the overlays wiped) by "Restore default overlays"
    /// and the factory reset, which re-seeds on the next dashboard load.
    pub overlays_seeded: bool,
    /// Saved OBS dock layouts, keyed by the dock's `?dock=<id>` slot. The
    /// value is the dock's own opaque layout JSON (the server never parses
    /// it - the dock owns its schema). Persisted here so a customized dock
    /// survives OBS wiping its browser cache or the machine restarting.
    pub docks: BTreeMap<String, String>,
    /// Global hotkey bindings for the delay actions. Windows-only in
    /// effect (bound via RegisterHotKey from the tray); other platforms
    /// keep the values on disk but never register them. See `Hotkeys`.
    pub hotkeys: Hotkeys,
    /// MIDI controller bindings for the delay actions. Windows-only in
    /// effect (winmm listener); other platforms keep the values on disk.
    /// See `MidiBindings`.
    pub midi: MidiBindings,
    /// Which MIDI input to listen to, by device name. Empty means every
    /// device, which is the right default for one controller on the desk;
    /// naming one matters when a second device (a keyboard, a DAW control
    /// surface) would otherwise fire delay actions of its own.
    pub midi_device: String,
    /// Keep destinations live on a reconnect screen when OBS crashes.
    /// Off by default. See `crate::crash_protection`.
    pub crash_protection: CrashProtection,
    /// A screen instead of a jump back when a delay turns on. Off by
    /// default. See `crate::delay_transition`.
    pub delay_transition: DelayTransition,
    /// Integrations (alerts, chat commands, automations). Each is saved as
    /// one `integration.<id>=<json>` line. See `crate::integrations`.
    pub integrations: Vec<Integration>,
    /// Values the streamer sets once for every integration (`{my.name}`).
    pub user_values: Vec<crate::integrations::model::UserValue>,
    /// Discord webhooks the integrations can post to.
    pub discord_channels: Vec<DiscordChannel>,
    /// Phone pushes (ntfy).
    pub phone: PhoneConnection,
    /// Where the alerts page puts its cards and how big they are.
    pub alerts_look: crate::integrations::alerts::Look,
    /// Goals and timers overlays draw (see `crate::integrations::goals`).
    pub goals: Vec<crate::integrations::goals::Goal>,
    pub timers: Vec<crate::integrations::goals::Timer>,
    /// Whether the old single `discord_webhook_url` has been turned into a
    /// Discord connection plus a "Stream alerts" integration. False only in
    /// configs written before integrations existed.
    pub integrations_migrated: bool,
    /// The user's own Twitch app (Client ID from dev.twitch.tv), used to log
    /// in to Twitch instead of the one built into releases. Empty uses the
    /// built-in app. Not a secret: public apps have no client secret.
    pub twitch_client_id: String,
    /// During Twitch Shared Chat, messages from the partner channels'
    /// viewers trigger chat integrations too. Off: only this channel's.
    pub twitch_shared_chat: bool,
    /// While the stream goes to another Twitch channel, steps leave the
    /// logged-in one alone: its chat, clips, markers, title and rewards.
    pub twitch_quiet_elsewhere: bool,
    /// Phone deck: the port its page is served on, at this PC's network
    /// address, while it is on (see `crate::phone`).
    pub phone_port: u16,
    /// The phone deck stays on across streams and restarts. Set when a
    /// phone is remembered; switching the deck off clears it.
    pub phone_stay_on: bool,
    /// The phone deck's layout, as `phone::deck::sanitize` keeps it. Empty
    /// until a deck is made.
    pub phone_deck: String,
    /// Phones remembered with the dashboard password.
    pub phone_devices: Vec<PhoneDevice>,
    /// The chats InstantClone reads besides Twitch's, as
    /// `integrations::chats::sanitize` keeps them. Empty: none.
    pub chats: String,
}

/// Where the phone deck is served unless the user picks another port.
pub const DEFAULT_PHONE_PORT: u16 = 7801;
/// Most phones remembered at once.
pub const MAX_PHONE_DEVICES: usize = 16;

/// A phone remembered with the dashboard password: it opens the deck
/// without a code. Only a hash of its secret is kept.
#[derive(Debug, Clone, PartialEq)]
pub struct PhoneDevice {
    pub id: String,
    pub name: String,
    /// SHA-256 (hex) of the phone's cookie.
    pub token_hash: String,
    pub added_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DelayProfile {
    pub name: String,
    pub delay_ms: u32,
}

// Win32 `RegisterHotKey` modifier bit values, mirrored here so the
// cross-platform config layer can parse a combo string without pulling in
// windows-sys. The tray passes these straight through to RegisterHotKey.
pub const HK_MOD_ALT: u32 = 0x0001;
pub const HK_MOD_CONTROL: u32 = 0x0002;
pub const HK_MOD_SHIFT: u32 = 0x0004;
pub const HK_MOD_WIN: u32 = 0x0008;

/// The actions a hotkey or MIDI control can drive, in the order everything
/// else keys off: `Hotkeys::entries`, `MidiBindings::entries`, and the
/// tray's `RegisterHotKey` ids. Adding an action means adding it here and to
/// the two structs below, and nothing else has to agree by hand. New actions
/// go at the end so existing tray ids stay put.
pub const ACTIONS: [&str; 6] = ["toggle", "arm", "activate", "cut", "cut_after", "end_hold"];

/// Global hotkey bindings, one canonical combo string per delay action
/// (e.g. "Ctrl+Alt+D"; empty means unbound). Windows binds them via
/// RegisterHotKey from the tray's message loop; other platforms round-trip
/// the values through save/load unchanged but never register them (a
/// headless Linux box has no global-key surface). Every binding must carry
/// at least one modifier, so a bare keypress mid-game can never fire a
/// delay action by accident - that requirement is the misclick guard.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hotkeys {
    /// Delay on/off: activate the armed delay, or cut back to live.
    pub toggle: String,
    /// Arm the buffer at the default delay, or disarm when already armed.
    pub arm: String,
    /// Activate the armed delay (go delayed).
    pub activate: String,
    /// Cut back to live, keeping the buffer armed.
    pub cut: String,
    /// Schedule a cut for the moment the current live edge airs.
    pub cut_after: String,
    /// End a crash-protection hold now (every destination ends).
    pub end_hold: String,
}

impl Hotkeys {
    /// Stable (action-name, binding) pairs. One source of truth for the
    /// save writer, the JSON serializer, and the tray registrar, so a new
    /// action is added in exactly one place.
    pub fn entries(&self) -> [(&'static str, &str); 6] {
        [
            ("toggle", &self.toggle),
            ("arm", &self.arm),
            ("activate", &self.activate),
            ("cut", &self.cut),
            ("cut_after", &self.cut_after),
            ("end_hold", &self.end_hold),
        ]
    }

    fn slot_mut(&mut self, action: &str) -> Option<&mut String> {
        Some(match action {
            "toggle" => &mut self.toggle,
            "arm" => &mut self.arm,
            "activate" => &mut self.activate,
            "cut" => &mut self.cut,
            "cut_after" => &mut self.cut_after,
            "end_hold" => &mut self.end_hold,
            _ => return None,
        })
    }

    /// Assign one action's binding from a raw combo string. An empty or
    /// malformed value clears the binding; a valid one is stored in
    /// canonical form. This is the single choke point that keeps only
    /// well-formed combos on disk and in memory.
    ///
    /// One combo, one action: binding a combo that another action already
    /// holds takes it away from that action. Both could never work anyway -
    /// `RegisterHotKey` refuses the second registration of the same combo -
    /// and keeping the loser would leave the dashboard showing a binding
    /// that silently never fires.
    pub fn set(&mut self, action: &str, raw: &str) {
        let value = canonicalize_hotkey(raw).unwrap_or_default();
        if !value.is_empty() {
            self.unbind_elsewhere(action, &value);
        }
        if let Some(slot) = self.slot_mut(action) {
            *slot = value;
        }
    }

    /// Clear `value` from every action except `keep`.
    fn unbind_elsewhere(&mut self, keep: &str, value: &str) {
        for action in ACTIONS {
            if action == keep {
                continue;
            }
            if let Some(slot) = self.slot_mut(action) {
                if slot == value {
                    slot.clear();
                }
            }
        }
    }
}

/// MIDI controller bindings, one signature string per action (empty
/// means unbound). A signature is `note:<channel>:<note>` for a note-on pad
/// or `cc:<channel>:<controller>` for a control-change knob/button, channel
/// 1-16 and data 0-127. Same actions as `Hotkeys`; the MIDI listener
/// thread matches an incoming message against these and fires the shared
/// controller action. Windows-only in effect (winmm), round-tripped
/// everywhere.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MidiBindings {
    pub toggle: String,
    pub arm: String,
    pub activate: String,
    pub cut: String,
    pub cut_after: String,
    pub end_hold: String,
}

impl MidiBindings {
    /// Stable (action-name, signature) pairs, mirroring `Hotkeys::entries`.
    pub fn entries(&self) -> [(&'static str, &str); 6] {
        [
            ("toggle", &self.toggle),
            ("arm", &self.arm),
            ("activate", &self.activate),
            ("cut", &self.cut),
            ("cut_after", &self.cut_after),
            ("end_hold", &self.end_hold),
        ]
    }

    fn slot_mut(&mut self, action: &str) -> Option<&mut String> {
        Some(match action {
            "toggle" => &mut self.toggle,
            "arm" => &mut self.arm,
            "activate" => &mut self.activate,
            "cut" => &mut self.cut,
            "cut_after" => &mut self.cut_after,
            "end_hold" => &mut self.end_hold,
            _ => return None,
        })
    }

    /// Assign one action's MIDI signature. An empty or malformed value
    /// clears it; a valid one is stored canonicalized. Single choke point,
    /// same contract as `Hotkeys::set`.
    /// Assign one action's signature, validated and canonical. Empty or
    /// malformed clears it.
    ///
    /// One pad, one action, for the same reason as `Hotkeys::set`: matching
    /// is first-hit over a fixed order, so a second action holding the same
    /// signature would never fire while the dashboard showed it mapped.
    /// Learning a control that is already mapped moves it.
    pub fn set(&mut self, action: &str, raw: &str) {
        let value = canonicalize_midi(raw).unwrap_or_default();
        if !value.is_empty() {
            self.unbind_elsewhere(action, &value);
        }
        if let Some(slot) = self.slot_mut(action) {
            *slot = value;
        }
    }

    /// Clear `value` from every action except `keep`.
    fn unbind_elsewhere(&mut self, keep: &str, value: &str) {
        for action in ACTIONS {
            if action == keep {
                continue;
            }
            if let Some(slot) = self.slot_mut(action) {
                if slot == value {
                    slot.clear();
                }
            }
        }
    }

    /// Action bound to `signature`, if any. Used by the MIDI listener to
    /// route an incoming message. First match wins. Windows-only in use
    /// (plus tests); other platforms have no listener to call it.
    #[cfg(any(windows, test))]
    pub fn action_for(&self, signature: &str) -> Option<&'static str> {
        // The incoming signature always names its device. A binding that
        // names one has to match it exactly, so two decks sending the same
        // note drive different actions; a binding that names none is the
        // "any device" form and matches on the control alone.
        let control_only = signature.split('@').next().unwrap_or(signature);
        self.entries()
            .into_iter()
            .find(|(_, sig)| !sig.is_empty() && (*sig == signature || *sig == control_only))
            .map(|(action, _)| action)
    }
}

/// Validate and normalise a MIDI signature to `note:ch:n` / `cc:ch:n`, or
/// None if it is malformed or out of range. Channel 1-16, data 0-127.
pub fn canonicalize_midi(sig: &str) -> Option<String> {
    let sig = sig.trim();
    // `note:1:36@Launchpad MK2` - the device is part of the identity,
    // because note 36 on channel 1 is pad 1 on half the controllers ever
    // made. Two decks would otherwise be indistinguishable, and binding
    // them to different actions impossible. The learn flow always records
    // one; a signature without it matches any device, which is what a
    // config written by hand gets.
    let (head, device) = match sig.split_once('@') {
        Some((head, dev)) => (head, dev.trim()),
        None => (sig, ""),
    };
    let mut parts = head.split(':');
    let kind = parts.next()?.trim().to_ascii_lowercase();
    let ch: u32 = parts.next()?.trim().parse().ok()?;
    let data: u32 = parts.next()?.trim().parse().ok()?;
    if parts.next().is_some() {
        return None; // trailing junk
    }
    if !(1..=16).contains(&ch) || data > 127 {
        return None;
    }
    let device = sanitize_device_name(device);
    let device = device.as_str();
    let base = match kind.as_str() {
        "note" => format!("note:{ch}:{data}"),
        "cc" => format!("cc:{ch}:{data}"),
        _ => return None,
    };
    Some(if device.is_empty() {
        base
    } else {
        format!("{base}@{device}")
    })
}

/// Clean a driver-supplied device name for storage. It lands in a one-line
/// config file, so no control characters; '@' is the separator inside a
/// signature, so none of those either; and it is capped, so a driver with a
/// novel-length name cannot bloat the file.
///
/// The selected device and the device named inside a signature are the same
/// string from the same driver, so they go through the same door - otherwise
/// the two disagree about what a legal name is and a device can be
/// selectable but never matchable.
pub fn sanitize_device_name(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control() && *c != '@')
        .take(MIDI_DEVICE_NAME_MAX)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Cap on the device name carried in a signature. Long enough for every
/// controller name seen in the wild, short enough that a driver with a
/// novel-length name cannot bloat the config file.
const MIDI_DEVICE_NAME_MAX: usize = 64;

/// Parse a combo string into `(modifier bitmask, virtual-key code)`.
/// Tokens are '+'-separated, case-insensitive and order-independent:
/// modifiers Ctrl/Control, Alt, Shift, Win/Super/Meta/Cmd, plus exactly
/// one main key (A-Z, 0-9, or F1-F24). Returns None unless there is at
/// least one modifier and exactly one valid main key - the modifier
/// requirement is what stops a stray keypress from firing.
pub fn parse_hotkey(combo: &str) -> Option<(u32, u32)> {
    let mut mods = 0u32;
    let mut vk: Option<u32> = None;
    for tok in combo.split('+') {
        let t = tok.trim();
        if t.is_empty() {
            continue;
        }
        match t.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= HK_MOD_CONTROL,
            "alt" => mods |= HK_MOD_ALT,
            "shift" => mods |= HK_MOD_SHIFT,
            "win" | "super" | "meta" | "cmd" => mods |= HK_MOD_WIN,
            _ => {
                let code = key_to_vk(t)?;
                if vk.is_some() {
                    return None; // more than one main key: not RegisterHotKey-able
                }
                vk = Some(code);
            }
        }
    }
    let vk = vk?;
    if mods == 0 {
        return None; // bare key: rejected as a misclick risk
    }
    Some((mods, vk))
}

/// Normalise a combo to canonical display form ("Ctrl+Alt+D"), or None if
/// it is not a valid modifier+key combo. Modifiers are emitted in a fixed
/// order so the same combo always renders identically.
pub fn canonicalize_hotkey(combo: &str) -> Option<String> {
    let (mods, vk) = parse_hotkey(combo)?;
    let mut out = String::with_capacity(16);
    if mods & HK_MOD_CONTROL != 0 {
        out.push_str("Ctrl+");
    }
    if mods & HK_MOD_ALT != 0 {
        out.push_str("Alt+");
    }
    if mods & HK_MOD_SHIFT != 0 {
        out.push_str("Shift+");
    }
    if mods & HK_MOD_WIN != 0 {
        out.push_str("Win+");
    }
    out.push_str(&vk_to_key(vk)?);
    Some(out)
}

/// Named main keys beyond the letter/digit/F ranges, as (canonical token,
/// Win32 VK code). Token spellings deliberately avoid '+' (the combo
/// separator) so they round-trip through the line-based parser. This table
/// is the single source of truth for both directions; the dashboard's
/// capture UI maps browser key codes onto these same tokens.
const NAMED_KEYS: &[(&str, u32)] = &[
    ("Space", 0x20),
    ("Tab", 0x09),
    ("Esc", 0x1B),
    ("Enter", 0x0D),
    ("Backspace", 0x08),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("End", 0x23),
    ("Home", 0x24),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("Numpad0", 0x60),
    ("Numpad1", 0x61),
    ("Numpad2", 0x62),
    ("Numpad3", 0x63),
    ("Numpad4", 0x64),
    ("Numpad5", 0x65),
    ("Numpad6", 0x66),
    ("Numpad7", 0x67),
    ("Numpad8", 0x68),
    ("Numpad9", 0x69),
    ("NumMultiply", 0x6A),
    ("NumAdd", 0x6B),
    ("NumSubtract", 0x6D),
    ("NumDecimal", 0x6E),
    ("NumDivide", 0x6F),
];

/// Map a main-key token to its Win32 virtual-key code. Letters A-Z and
/// digits 0-9 map to VK codes that equal their ASCII value; F1-F24 map to a
/// fixed base; the nav / numpad cluster comes from `NAMED_KEYS`. Anything
/// else is rejected so only sensibly-bindable keys reach RegisterHotKey.
fn key_to_vk(key: &str) -> Option<u32> {
    let bytes = key.as_bytes();
    if bytes.len() == 1 {
        let b = bytes[0];
        if b.is_ascii_alphabetic() {
            return Some(b.to_ascii_uppercase() as u32); // VK_A..VK_Z == 'A'..'Z'
        }
        if b.is_ascii_digit() {
            return Some(b as u32); // VK_0..VK_9 == '0'..'9'
        }
        return None;
    }
    if bytes[0].eq_ignore_ascii_case(&b'F') {
        if let Ok(n) = key[1..].parse::<u32>() {
            if (1..=24).contains(&n) {
                return Some(0x70 + (n - 1)); // VK_F1 == 0x70
            }
        }
    }
    NAMED_KEYS
        .iter()
        .find(|(name, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, vk)| *vk)
}

/// Inverse of `key_to_vk` for canonical display. Only the ranges
/// `key_to_vk` can produce are handled; anything else is None.
fn vk_to_key(vk: u32) -> Option<String> {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk).map(|c| c.to_string()),
        0x70..=0x87 => Some(format!("F{}", vk - 0x70 + 1)),
        _ => NAMED_KEYS
            .iter()
            .find(|(_, code)| *code == vk)
            .map(|(name, _)| (*name).to_string()),
    }
}

/// One streaming destination - Twitch, YouTube, a private server, etc.
/// Each destination runs its own RTMP egress and is paced/cut/timestamp-
/// rewritten independently from the same shared DiskRing.
#[derive(Debug, Clone, PartialEq)]
pub struct Destination {
    pub id: String,   // stable across renames; UI key
    pub name: String, // user label ("Twitch", "Backup", etc.)
    pub enabled: bool,
    // "twitch" | "youtube" | "kick" | "trovo" | "restream" | "custom"
    // | "sink" (the built-in local test sink - see SINK_RTMP_PORT)
    pub platform: String,
    pub stream_key: String,
    pub custom_egress_url: String, // used when platform == "custom"
    /// Only meaningful when platform == "twitch". Empty = auto-route via
    /// live.twitch.tv (which load-balances regionally). Otherwise: a
    /// Twitch ingest slug from `twitch_ingests()` (e.g. "euw30").
    /// Pinning a region helps when auto-routing keeps picking a flaky
    /// edge - common for streamers near a region boundary.
    pub twitch_ingest: String,
    /// Only meaningful when platform == "youtube". One of:
    ///   "" / "primary"  → rtmp://a.rtmp.youtube.com/live2 (default)
    ///   "backup"        → rtmp://b.rtmp.youtube.com/live2
    /// YouTube recommends using the backup ingest when the primary is
    /// flaky in the streamer's region - surfacing it as an option saves
    /// users from dropping to a Custom RTMP URL just to switch endpoints.
    pub youtube_ingest: String,
    /// VOD-audio mode (Twitch only). When true, on publisher-connect we
    /// call Twitch's GetClientConfiguration ourselves with
    /// `vod_track_audio: true`, get back an IVS session URL with a
    /// VOD-audio slot allocated, and stash it on `eb_override_url`.
    /// The streamer must also set OBS to Custom RTMP + enable the VOD
    /// Track checkbox in Output settings (we write the unlocking flag
    /// to OBS's global.ini when the toggle is on).
    ///
    /// Trade-off: VOD-audio mode does not use the EB transcoded ladder
    /// by default - the streamer gets the legacy single-resolution
    /// transcode (Affiliate/Partner) or Source-Only (non-Affiliate).
    /// To recover EB on top of VOD-audio, see `vod_audio_inject_eb`.
    pub vod_audio: bool,
    /// EXPERIMENTAL companion to `vod_audio`. When both this and
    /// `vod_audio` are true, the dashboard injects
    /// `multitrack_video_configuration_url` into the user's OBS
    /// rtmp_custom service.json for the active profile. With that key
    /// present, OBS auto-fetches our multitrack-video config even on
    /// Custom RTMP - bypassing OBS's "name == Twitch" gate so VOD-audio
    /// and Enhanced Broadcasting both fire on the same session.
    ///
    /// Marked experimental because the file we touch is OBS-internal
    /// and per-profile; a future OBS update could change the on-disk
    /// shape and break the injection. We write a `.bak` on every edit.
    pub vod_audio_inject_eb: bool,
    /// Which canvas to forward to this destination. Only meaningful for
    /// non-Twitch platforms (Twitch gets the native dual-canvas
    /// passthrough). One of:
    ///   "horizontal" (default) - the primary 16:9 canvas (TrackId 0)
    ///   "vertical"             - the 9:16 canvas OBS sends with Enhanced
    ///                            Broadcasting (its Additional canvas, or
    ///                            Twitch Dual Format), for TikTok /
    ///                            YouTube Shorts / Kick mobile.
    ///
    /// Vertical only has data on the wire while OBS sends that canvas.
    /// Without it a vertical destination waits (sends no video) until one
    /// appears - see `h264::detect_vertical_primary_track`. Unknown / empty
    /// values fall back to "horizontal".
    pub stream_format: String,
    /// Which OBS audio track(s) this destination receives. Only meaningful
    /// once OBS sends a second audio track (the VOD-unlocker script, or
    /// Enhanced Broadcasting). One of:
    ///   "auto" (default) - Twitch gets every track (so the VOD-audio track
    ///                      keeps flowing); every other platform gets the
    ///                      single live track (wire TrackId 0).
    ///   "both"           - pass every track through. Only Twitch consumes a
    ///                      second audio track, so for other platforms this
    ///                      degrades to the live track.
    ///   "1"              - the live track only (wire TrackId 0).
    ///   "2"              - the second / clean track only (wire TrackId 1),
    ///                      flattened to a single track. Routes copyright-safe
    ///                      audio to YouTube / Kick while Twitch keeps both.
    /// Unknown / empty values fall back to "auto".
    pub audio_track: String,
    /// On a test destination ("sink"): the platform its kept key is for.
    /// Empty everywhere else.
    pub key_platform: String,
}

impl Destination {
    /// Move to `platform` and its `server` (the typed URL, custom and Kick
    /// only), with a new `key` unless it is blank. A key is never sent to
    /// another platform or server than its own, so a move drops it. A test
    /// destination keeps both, for going back after the test.
    pub fn move_to(&mut self, platform: String, server: String, key: String) {
        let was_test = self.platform == "sink";
        let key_platform = if was_test {
            std::mem::take(&mut self.key_platform)
        } else {
            self.platform.clone()
        };
        if platform == "sink" {
            self.key_platform = key_platform;
        } else {
            let old_host = server_host(&self.custom_egress_url);
            let other_server = matches!(platform.as_str(), "custom" | "kick")
                && !old_host.is_empty()
                && old_host != server_host(&server);
            if !key.is_empty() || platform != key_platform || other_server {
                self.stream_key = key;
            }
            self.custom_egress_url = server;
        }
        self.platform = platform;
    }

    /// Build the resolved egress URL for this destination. Same forgiving
    /// rules as the top-level single-dest path: if a custom URL already has
    /// app+key, the key field is ignored; otherwise the key is appended.
    pub fn egress_url(&self) -> Option<String> {
        // Local test sink: fully self-contained. The URL is fixed (the
        // supervisor spawns the matching `instantclone sink` child on
        // SINK_RTMP_PORT) and the stream key is ignored - the sink
        // accepts any key, so requiring one would just add a fake
        // field to fill in.
        if self.platform == "sink" {
            return Some(format!("rtmp://127.0.0.1:{}/live/test", SINK_RTMP_PORT));
        }
        // Custom and Kick both take a user-supplied Server URL and append
        // the stream key if it isn't already embedded. Kick shows each
        // streamer a distinct (masked) Server value in its dashboard
        // (Settings -> Stream) alongside the key, so we can't hardcode one
        // host for everyone - the streamer pastes their own. Kick's URL is
        // rtmps://, which the egress socket upgrades to TLS transparently.
        if self.platform == "custom" || self.platform == "kick" {
            let mut base = non_empty(&self.custom_egress_url)?
                .trim_end_matches('/')
                .to_string();
            // Kick's ingest app is always "app". Streamers sometimes paste
            // just the host (rtmps://<id>.global-contribute.live-video.net)
            // and leave the "/app" off; add it so the resolved URL has the
            // app path Kick needs instead of failing the app+key check.
            if self.platform == "kick" && !strip_rtmp_scheme(&base).contains('/') {
                base.push_str("/app");
            }
            let path = strip_rtmp_scheme(&base)
                .split_once('/')
                .map(|x| x.1)
                .unwrap_or("");
            let segs = path.split('/').filter(|s| !s.is_empty()).count();
            if segs >= 2 || self.stream_key.is_empty() {
                return Some(base);
            }
            return Some(format!("{}/{}", base, self.stream_key));
        }
        let base = if self.platform == "twitch" && !self.twitch_ingest.is_empty() {
            format!(
                "rtmp://{}.contribute.live-video.net/app",
                self.twitch_ingest
            )
        } else if self.platform == "youtube" && self.youtube_ingest == "backup" {
            "rtmp://b.rtmp.youtube.com/live2".to_string()
        } else {
            platform_base(&self.platform)?.to_string()
        };
        let key = non_empty(&self.stream_key)?;
        let url = format!("{}/{}", base, key);
        // YouTube's backup ingest requires a `?backup=1` suffix on the
        // stream name so their edge treats this connection as the
        // redundancy partner of the primary. Without the suffix the
        // backup is accepted but never actually fails over, so a primary
        // drop would still glitch the stream - the worst of both worlds.
        // Reference: YouTube Studio's "URL del servidor secundario" pane
        // surfaces the exact format `…/live2?backup=1`; we slot the
        // stream key in between so the wire form is `…/live2/KEY?backup=1`,
        // which is what OBS produces when wired against YouTube's UI URL.
        if self.platform == "youtube" && self.youtube_ingest == "backup" {
            Some(format!("{}?backup=1", url))
        } else {
            Some(url)
        }
    }

    pub fn is_well_formed(&self) -> bool {
        match self.egress_url() {
            Some(url) => {
                let path = strip_rtmp_scheme(&url)
                    .split_once('/')
                    .map(|x| x.1)
                    .unwrap_or("");
                path.split('/').filter(|s| !s.is_empty()).count() >= 2
            }
            None => false,
        }
    }

    /// True when this destination should receive the vertical (9:16)
    /// canvas instead of the horizontal primary. Twitch destinations
    /// always get native dual-canvas passthrough, so the vertical flag
    /// is meaningless there and ignored - this guard is the single
    /// source of truth the egress supervisor reads.
    pub fn wants_vertical(&self) -> bool {
        self.platform != "twitch" && self.stream_format == "vertical"
    }

    /// Whether this destination's ingest plays `codec` over Enhanced RTMP.
    /// H.264 plays everywhere; HEVC and AV1 only where known to work
    /// (YouTube takes both; Restream took an HEVC vertical live). Kick,
    /// Trovo and custom servers get H.264, since a wrong guess is a stream
    /// that never starts.
    pub fn plays(&self, codec: crate::h264::VideoCodec) -> bool {
        use crate::h264::VideoCodec;
        match codec {
            VideoCodec::Avc => true,
            VideoCodec::Hevc => matches!(self.platform.as_str(), "youtube" | "restream"),
            VideoCodec::Av1 => self.platform == "youtube",
            VideoCodec::Vp9 | VideoCodec::Unknown => false,
        }
    }
}

/// Any delay up to this long is ready to go on at a press, used before or
/// not. It costs nothing: the buffer's index has the room set aside.
const ALWAYS_READY_MS: u32 = 120_000;
/// The longest the default delay, or the one used last, is kept ready.
const LONGEST_READY_MS: u32 = 300_000;

impl Settings {
    /// The longest delay the streamer is likely to switch on next: the
    /// buffer keeps that much of the stream (`Controller::keep_history`).
    pub fn usual_delay_ms(&self) -> u32 {
        self.auto_arm_delay_ms
            .max(self.last_delay_ms)
            .clamp(ALWAYS_READY_MS, LONGEST_READY_MS)
    }

    /// `integration.<id>=<json>`, `connection.discord.<id>=<json>` and
    /// `connection.phone=<json>` lines. Compact JSON has no newline, so each
    /// stays one line of the key=value format.
    fn write_integration_lines(&self, f: &mut impl Write) -> io::Result<()> {
        if self.integrations_migrated {
            writeln!(f, "integrations_migrated=true")?;
        }
        for c in &self.discord_channels {
            let v = json::obj([("name", json::str(&c.name)), ("url", json::str(&c.url))]);
            writeln!(
                f,
                "connection.discord.{}={}",
                one_line(&c.id),
                sealed(&v.to_json())
            )?;
        }
        if self.phone != PhoneConnection::default() {
            let v = json::obj([
                ("server", json::str(&self.phone.server)),
                ("topic", json::str(&self.phone.topic)),
            ]);
            writeln!(f, "connection.phone={}", sealed(&v.to_json()))?;
        }
        if self.alerts_look != Default::default() {
            let look = self.alerts_look.to_json().to_json();
            writeln!(f, "alerts.look={}", one_line(&look))?;
        }
        for g in &self.goals {
            let kept = g.to_json().to_json();
            writeln!(f, "goal.{}={}", one_line(&g.id), one_line(&kept))?;
        }
        for t in &self.timers {
            let kept = t.to_json().to_json();
            writeln!(f, "timer.{}={}", one_line(&t.id), one_line(&kept))?;
        }
        for v in &self.user_values {
            let kept = json::obj([
                ("label", json::str(&v.label)),
                ("value", json::str(&v.value)),
            ]);
            writeln!(
                f,
                "integration_value.{}={}",
                one_line(&v.name),
                one_line(&kept.to_json())
            )?;
        }
        for i in &self.integrations {
            writeln!(
                f,
                "integration.{}={}",
                one_line(&i.id),
                one_line(&i.to_json().to_json())
            )?;
        }
        Ok(())
    }

    /// Load one integration line. A line that no longer parses (a hand edit,
    /// a newer version's step type) is skipped rather than failing the
    /// whole config: the other integrations and settings still load.
    /// One `integration_value.<name>=<json>` line. A broken or repeated
    /// one is skipped, like a broken integration.
    /// The phone deck's lines: its port, whether it stays on, its layout
    /// and the remembered phones, each written only when set.
    fn write_phone_lines(&self, f: &mut impl Write) -> io::Result<()> {
        if self.phone_port != DEFAULT_PHONE_PORT {
            writeln!(f, "phone_port={}", self.phone_port)?;
        }
        if self.phone_stay_on {
            writeln!(f, "phone_stay_on=true")?;
        }
        if !self.phone_deck.is_empty() {
            writeln!(f, "phone_deck={}", one_line(&self.phone_deck))?;
        }
        if !self.chats.is_empty() {
            writeln!(f, "chats={}", one_line(&self.chats))?;
        }
        for d in &self.phone_devices {
            let v = json::obj([
                ("name", json::str(&d.name)),
                ("token_hash", json::str(&d.token_hash)),
                ("added_ms", json::Value::Num(d.added_ms as f64)),
            ]);
            writeln!(
                f,
                "phone_device.{}={}",
                one_line(&d.id),
                one_line(&v.to_json())
            )?;
        }
        Ok(())
    }

    /// A `phone_device.<id>=<json>` line. The hash goes into a lookup only,
    /// but one that isn't 64 hex digits can never match, so it is dropped.
    fn load_phone_device(&mut self, id: &str, value: &str) {
        let Ok(v) = json::parse(value) else {
            return;
        };
        let token_hash = v.str_or("token_hash", "");
        let id_ok = !id.is_empty() && id.len() <= 16 && id.bytes().all(|b| b.is_ascii_hexdigit());
        let hash_ok = token_hash.len() == 64 && token_hash.bytes().all(|b| b.is_ascii_hexdigit());
        let fits = self.phone_devices.len() < MAX_PHONE_DEVICES
            && !self.phone_devices.iter().any(|d| d.id == id);
        if id_ok && hash_ok && fits {
            self.phone_devices.push(PhoneDevice {
                id: id.to_string(),
                name: v.str_or("name", "Phone").chars().take(60).collect(),
                token_hash: token_hash.to_string(),
                added_ms: v.u64_or("added_ms", 0),
            });
        }
    }

    /// A `goal.<id>=<json>` line. One that doesn't read, or repeats an
    /// id, is left out.
    fn load_goal(&mut self, value: &str) {
        use crate::integrations::goals::{Goal, MAX_GOALS};
        let read = json::parse(value).ok().and_then(|v| Goal::from_json(&v));
        let Some(goal) = read else {
            return;
        };
        if self.goals.len() < MAX_GOALS && !self.goals.iter().any(|g| g.id == goal.id) {
            self.goals.push(goal);
        }
    }

    fn load_timer(&mut self, value: &str) {
        use crate::integrations::goals::{Timer, MAX_TIMERS};
        let read = json::parse(value).ok().and_then(|v| Timer::from_json(&v));
        let Some(timer) = read else {
            return;
        };
        if self.timers.len() < MAX_TIMERS && !self.timers.iter().any(|t| t.id == timer.id) {
            self.timers.push(timer);
        }
    }

    fn load_user_value(&mut self, name: &str, value: &str) {
        use crate::integrations::model::{UserValue, MAX_USER_VALUES};
        let Ok(mut parsed) = json::parse(value) else {
            return;
        };
        if let json::Value::Obj(fields) = &mut parsed {
            fields.push(("name".to_string(), json::str(name)));
        }
        let Some(kept) = UserValue::from_json(&parsed) else {
            return;
        };
        let known = self.user_values.iter().any(|v| v.name == kept.name);
        if !known && self.user_values.len() < MAX_USER_VALUES {
            self.user_values.push(kept);
        }
    }

    fn load_integration(&mut self, value: &str) {
        if self.integrations.len() >= MAX_INTEGRATIONS {
            return;
        }
        let Ok(parsed) = json::parse(value) else {
            return;
        };
        let Ok(integration) = Integration::from_json(&parsed) else {
            return;
        };
        if crate::integrations::model::valid_id(&integration.id)
            && !self.integrations.iter().any(|i| i.id == integration.id)
        {
            self.integrations.push(integration);
        }
    }

    fn load_discord_channel(&mut self, id: &str, value: &str) {
        if !crate::integrations::model::valid_id(id)
            || self.discord_channels.len() >= 32
            || self.discord_channels.iter().any(|c| c.id == id)
        {
            return;
        }
        if let Ok(v) = json::parse(value) {
            self.discord_channels.push(DiscordChannel {
                id: id.to_string(),
                name: v.str_or("name", "Discord").to_string(),
                url: v.str_or("url", "").to_string(),
            });
        }
    }

    /// One-time move of the old single Discord webhook into integrations:
    /// a Discord connection plus a "Stream alerts" integration that posts
    /// the same messages as before. Runs once per config.
    fn migrate_discord_webhook(&mut self) {
        if self.integrations_migrated {
            return;
        }
        self.integrations_migrated = true;
        let url = std::mem::take(&mut self.discord_webhook_url);
        if url.trim().is_empty() {
            return;
        }
        let channel_id = "discord".to_string();
        if !self.discord_channels.iter().any(|c| c.id == channel_id) {
            self.discord_channels.push(DiscordChannel {
                id: channel_id.clone(),
                name: "Discord".to_string(),
                url,
            });
        }
        self.integrations
            .push(crate::integrations::presets::legacy_alerts(
                "stream-alerts".to_string(),
                &channel_id,
            ));
    }

    pub fn defaults() -> Self {
        Self {
            ingest_port: 1935,
            ingest_bind_all: false,
            ingest_key: String::new(),
            platform: "twitch".into(),
            stream_key: String::new(),
            custom_egress_url: String::new(),
            web_port: 7799,
            web_bind_all: false,
            dashboard_password_hash: String::new(),
            dock_token: String::new(),
            // 500 MB ≈ 6m 50s at 10 Mbps, ~11 min at 6 Mbps. The cap on
            // what the user could ever arm at the current bitrate; with
            // the trim logic the *actual* used portion matches the armed
            // delay. Bumped from 300 after the 2026-05-31 beta.5 test
            // surfaced that 300 MB stalls at ~247 s when arming 5 min at
            // 10 Mbps - the new default leaves headroom for a 5-min arm
            // at any realistic Twitch bitrate. Lower to save disk; raise
            // for >7-min delays at 10 Mbps+.
            buffer_mb: 500,
            buffer_path: PathBuf::from("./instantclone.buf"),
            target_delay_ms: 0,
            armed_delay_ms: 0,
            configured: false,
            profiles: vec![
                DelayProfile {
                    name: "Quick".into(),
                    delay_ms: 15_000,
                },
                DelayProfile {
                    name: "Standard".into(),
                    delay_ms: 30_000,
                },
                DelayProfile {
                    name: "Tournament".into(),
                    delay_ms: 300_000,
                },
                // Needs more than the default buffer at most bitrates: its
                // chip says so and leads to the buffer setting.
                DelayProfile {
                    name: "Long".into(),
                    delay_ms: 900_000,
                },
            ],
            destinations: Vec::new(),
            discord_webhook_url: String::new(),
            overlays_dir: PathBuf::from("./overlays"),
            // Off by default for end users - the trace file grows fast
            // (~3000 lines/s at typical bitrate) and 99 % of users
            // never need it. Streamers reporting a bug can toggle it
            // on in System → Advanced diagnostics, reproduce, then
            // send `./instantclone-trace.log`. Saved configs with
            // `tracing_enabled=true` from earlier betas are honoured
            // - only fresh installs default to off.
            tracing_enabled: false,
            // Behaviour toggles default off so the two-phase
            // arm/activate ceremony stays the canonical flow. Streamers
            // who always want delay opt in once via System -> General.
            auto_arm_on_connect: false,
            auto_activate_when_ready: false,
            // 15 s is the same default the wizard suggests and matches
            // the "Quick" delay profile, so a streamer who flips
            // auto_arm_on_connect without otherwise customising lands
            // on a familiar number.
            auto_arm_delay_ms: 15_000,
            last_delay_ms: 0,
            // Both default on: the update check is a convenience most users
            // want, and opening the dashboard is the expected first-run
            // behaviour. Each has an explicit opt-out in the System tab.
            update_check_enabled: true,
            open_dashboard_on_launch: true,
            ui_language: "auto".into(),
            streamlabs_connect: false,
            update_tray_notify: true,
            tray_color: 0,
            update_notified: String::new(),
            last_seen_version: String::new(),
            last_seen_commit: String::new(),
            // Fresh install hasn't seeded the preset overlays yet; the
            // dashboard does it on first load, then flips this true.
            overlays_seeded: false,
            docks: BTreeMap::new(),
            // No hotkeys bound out of the box: they are opt-in so a fresh
            // install never steals a key combo a game or another app uses.
            hotkeys: Hotkeys::default(),
            // Likewise no MIDI bindings until the user maps a controller.
            midi: MidiBindings::default(),
            midi_device: String::new(),
            crash_protection: CrashProtection::default(),
            delay_transition: DelayTransition::default(),
            integrations: Vec::new(),
            user_values: Vec::new(),
            discord_channels: Vec::new(),
            phone: PhoneConnection::default(),
            alerts_look: Default::default(),
            goals: Vec::new(),
            timers: Vec::new(),
            // A fresh install has no old webhook to migrate; `load` sets
            // this after its one-time pass either way.
            integrations_migrated: false,
            twitch_client_id: String::new(),
            twitch_shared_chat: false,
            twitch_quiet_elsewhere: true,
            phone_port: DEFAULT_PHONE_PORT,
            phone_stay_on: false,
            phone_deck: String::new(),
            phone_devices: Vec::new(),
            chats: String::new(),
        }
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let mut s = Self::defaults();
        // Both lists are file-authoritative - a user who deletes them all
        // must see them stay deleted across restarts.
        s.profiles.clear();
        s.destinations.clear();
        // Lossy on purpose: a hand edit saved as ANSI is not valid UTF-8,
        // and failing the whole read over one accented character would
        // cost the user every other setting. Only the damaged line changes.
        let bytes = fs::read(path)?;
        let text = String::from_utf8_lossy(&bytes);
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                // Sealed secrets (crate::secret) open here; one that can't be
                // opened reads as empty, and startup tells the user.
                s.apply_field(k.trim(), &crate::secret::open(v.trim()).unwrap_or_default());
            }
        }
        // Defensive: drop empty-name profiles (hand-edit error tolerance).
        s.profiles.retain(|p| !p.name.is_empty());
        if s.profiles.is_empty() {
            s.profiles = Self::defaults().profiles;
        }
        // Migrate legacy single-destination config: a config file written
        // by an older version had platform/stream_key but no
        // `destination.*` lines. Promote it into destinations[0] so the
        // user doesn't lose their setup.
        if s.destinations.is_empty()
            && (!s.stream_key.is_empty() || !s.custom_egress_url.is_empty())
        {
            s.destinations.push(Destination {
                id: "main".into(),
                name: "Main".into(),
                enabled: true,
                platform: s.platform.clone(),
                stream_key: s.stream_key.clone(),
                custom_egress_url: s.custom_egress_url.clone(),
                twitch_ingest: String::new(),
                youtube_ingest: String::new(),
                vod_audio: false,
                vod_audio_inject_eb: false,
                stream_format: "horizontal".into(),
                audio_track: "auto".into(),
                key_platform: String::new(),
            });
        }
        s.migrate_discord_webhook();
        // `!setdelay` copies from up to 0.1.15 (a 10 minute limit, and
        // "Delay set to 0s"), and Twitch alerts from before 0.1.17 (the
        // viewer's words, the dock's events). The file catches up on the
        // next save.
        for integration in &mut s.integrations {
            crate::integrations::presets::upgrade_setdelay(integration);
            crate::integrations::presets::upgrade_twitch_alerts(integration);
        }
        // Clamp / sanitize on load - hand-edited values can otherwise
        // hit divide-by-zero (buffer_mb=0 → `% capacity` in DiskRing) or
        // bind two services to the same port (one will silently fail).
        s.sanitize_load();
        Ok(s)
    }

    /// Apply on-load clamps that protect against hand-edited / malformed
    /// values. Distinct from `validate()` (which is for user-facing UI
    /// errors); this one just rounds inputs to safe ranges silently so
    /// the process can still start.
    fn sanitize_load(&mut self) {
        if self.buffer_mb < MIN_BUFFER_MB {
            self.buffer_mb = MIN_BUFFER_MB;
        }
        // Ceiling as well as floor: a hand-edited absurd value would overflow
        // `buffer_bytes()` (buffer_mb * 1024 * 1024) and hand DiskRing a
        // nonsensical size. 1 TiB is far past any real delay buffer.
        self.buffer_mb = self.buffer_mb.min(MAX_BUFFER_MB);
        if self.ingest_port == 0 {
            self.ingest_port = 1935;
        }
        if self.web_port == 0 {
            self.web_port = 7799;
        }
        if self.web_port == self.ingest_port {
            // Defensive port move - if the user collided them in the
            // config file, push the web port to a sane fallback so at
            // least the UI is reachable to fix it.
            self.web_port = if self.ingest_port == 7799 { 7800 } else { 7799 };
        }
        // Cap delay values to the same ceiling the runtime uses.
        self.armed_delay_ms = self.armed_delay_ms.min(MAX_DELAY_MS);
        self.target_delay_ms = self.target_delay_ms.min(MAX_DELAY_MS);
        // auto_arm_delay_ms is the value used when auto-arm fires. Clamp
        // to the same ceiling; a 0 from a fresh install or a
        // hand-edited config falls back to the 15 s default so we never
        // auto-arm at "0 s of delay" (which would be a no-op + confusing).
        self.last_delay_ms = self.last_delay_ms.min(MAX_DELAY_MS);
        self.auto_arm_delay_ms = self.auto_arm_delay_ms.min(MAX_DELAY_MS);
        if self.auto_arm_delay_ms == 0 {
            self.auto_arm_delay_ms = 15_000;
        }
    }

    /// Load the config for process startup. Only a missing file means
    /// "fresh install": that case gets smart defaults, saved at once so the
    /// file appears for the user to find.
    ///
    /// Any other read error (antivirus or a sync client holding the file,
    /// a permissions problem) is retried briefly. If it persists, the file
    /// is copied aside to `<name>.unreadable` and startup runs on defaults
    /// with `may_save == false`, so startup itself never writes over it.
    /// A later save from the dashboard does replace it, which is safe only
    /// because the copy exists; when the copy cannot be made either, this
    /// returns the error and the caller must not start.
    pub fn load_for_startup(path: &Path) -> io::Result<StartupConfig> {
        Self::load_for_startup_with(path, Self::load)
    }

    /// `load_for_startup` with the loader injected, so tests can simulate a
    /// locked file without one.
    fn load_for_startup_with(
        path: &Path,
        load: impl Fn(&Path) -> io::Result<Self>,
    ) -> io::Result<StartupConfig> {
        let mut attempt = 1;
        let error = loop {
            let unreadable_before = crate::secret::unreadable_count();
            match load(path) {
                Ok(settings) => {
                    return Ok(StartupConfig::opened(path, settings, unreadable_before))
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    let settings = Self::defaults().with_smart_defaults();
                    let _ = settings.save(path);
                    return Ok(StartupConfig::loaded(settings));
                }
                Err(e) if attempt >= STARTUP_READ_ATTEMPTS => break e,
                Err(_) => {
                    attempt += 1;
                    std::thread::sleep(STARTUP_READ_RETRY_DELAY);
                }
            }
        };
        let backup = copy_aside(path, "unreadable")?;
        Ok(StartupConfig {
            settings: Self::defaults().with_smart_defaults(),
            may_save: false,
            notice: Some(format!(
                "InstantClone couldn't read its settings file, so it started with \
                 default settings.\n\nFile:  {}\nError: {error}\n\nA copy of the file \
                 was saved as:\n{}\n\nClose whatever is holding the file and restart \
                 InstantClone to use your settings again. Until then, any settings \
                 change replaces the file; the copy stays either way.",
                path.display(),
                backup.display()
            )),
        })
    }

    /// On a brand-new install, pick smarter starting values than the
    /// constants above: buffer size scaled to free disk, etc.
    pub fn with_smart_defaults(mut self) -> Self {
        // Buffer: ~5 minutes at 8 Mbps ≈ 300 MB. Cap at 1.5 GB. Floor 200 MB.
        // If the working directory's free space looks tight, scale down.
        if let Some(free) = free_space_bytes(&self.buffer_path) {
            let want = 300u64 * 1024 * 1024;
            let cap = 1_500u64 * 1024 * 1024;
            let floor = 200u64 * 1024 * 1024;
            // never claim more than 20% of free disk
            let bound = (free / 5).max(floor).min(cap);
            self.buffer_mb = (want.min(bound)) / (1024 * 1024);
        }
        self
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        // Write-then-rename: a crash, power-cut, or out-of-disk error
        // mid-write must not be able to leave the canonical config in
        // a half-written state. fs::File::create truncates immediately,
        // so the old "writeln! 20 times" path could leave the user with
        // a 1-line config that wouldn't parse on the next launch. We
        // build the full payload into a sibling `.tmp` file, fsync it,
        // then atomically rename over the canonical path.
        //
        // The rename is atomic on the same filesystem on every OS we
        // ship for: POSIX `rename(2)` is atomic by spec, Windows
        // `MoveFileExW(REPLACE_EXISTING)` (what fs::rename calls) is
        // atomic at the directory-entry level since NTFS journals the
        // op. So a process death between unlink + create is impossible
        // - either the old file is intact or the new one is.
        let tmp = match path.file_name() {
            Some(name) => {
                let mut t = name.to_os_string();
                t.push(".tmp");
                path.with_file_name(t)
            }
            // Pathological: caller handed us a path like `/` with no
            // file name. Fall back to in-place write so we don't
            // silently lose the save.
            None => return self.save_inplace(path),
        };
        self.save_inplace(&tmp)?;
        fs::rename(&tmp, path)
    }

    /// The non-atomic write - split out so the atomic `save` can call
    /// it for the `.tmp` step, and the rare fallback path (no
    /// file_name component) can still produce SOMETHING on disk.
    fn save_inplace(&self, path: &Path) -> io::Result<()> {
        let mut f = fs::File::create(path)?;
        writeln!(f, "# InstantClone - written by the app. Hand edits OK.")?;
        writeln!(f, "configured={}", self.configured)?;
        // Legacy single-destination fields: kept for backward compat with
        // older binaries that don't know about `destination.*`. We mirror
        // destinations[0] into them so a downgrade still works.
        //
        // With no destinations the key and URL are written empty, never
        // from the loaded legacy fields: those still hold whatever the
        // file had, and `load` would migrate them back into an enabled
        // destination, undoing the user's delete of the last one.
        let mirror = self.destinations.first();
        writeln!(
            f,
            "platform={}",
            one_line(
                mirror
                    .map(|d| d.platform.as_str())
                    .unwrap_or(&self.platform)
            )
        )?;
        writeln!(
            f,
            "stream_key={}",
            sealed(mirror.map(|d| d.stream_key.as_str()).unwrap_or(""))
        )?;
        writeln!(
            f,
            "custom_egress_url={}",
            sealed(mirror.map(|d| d.custom_egress_url.as_str()).unwrap_or(""))
        )?;
        writeln!(f, "ingest_port={}", self.ingest_port)?;
        writeln!(f, "ingest_bind_all={}", self.ingest_bind_all)?;
        // Secret: only written when set, so a default install's config never
        // carries an empty key line and a downgrade stays clean.
        if !self.ingest_key.is_empty() {
            writeln!(f, "ingest_key={}", sealed(&self.ingest_key))?;
        }
        writeln!(f, "web_port={}", self.web_port)?;
        writeln!(f, "web_bind_all={}", self.web_bind_all)?;
        // Auth secrets: only written when set (auth on), so a default install's
        // config carries neither and a downgrade stays clean.
        if !self.dashboard_password_hash.is_empty() {
            writeln!(
                f,
                "dashboard_password_hash={}",
                self.dashboard_password_hash
            )?;
        }
        if !self.dock_token.is_empty() {
            writeln!(f, "dock_token={}", sealed(&self.dock_token))?;
        }
        writeln!(f, "buffer_mb={}", self.buffer_mb)?;
        writeln!(
            f,
            "buffer_path={}",
            one_line(&self.buffer_path.to_string_lossy())
        )?;
        writeln!(f, "target_delay_ms={}", self.target_delay_ms)?;
        writeln!(f, "armed_delay_ms={}", self.armed_delay_ms)?;
        writeln!(
            f,
            "discord_webhook_url={}",
            sealed(&self.discord_webhook_url)
        )?;
        writeln!(
            f,
            "overlays_dir={}",
            one_line(&self.overlays_dir.to_string_lossy())
        )?;
        writeln!(f, "tracing_enabled={}", self.tracing_enabled)?;
        // Behaviour. Only emit when non-default so a downgrade to a
        // pre-v0.2 build that doesn't know these keys keeps parsing
        // (apply_field's `_ => {}` arm drops keys it doesn't recognise,
        // so this is belt-and-braces; but keeping config files lean on
        // disk is worth a couple of conditional writes).
        if self.auto_arm_on_connect {
            writeln!(f, "auto_arm_on_connect=true")?;
        }
        if self.auto_activate_when_ready {
            writeln!(f, "auto_activate_when_ready=true")?;
        }
        if self.auto_arm_delay_ms != 15_000 {
            writeln!(f, "auto_arm_delay_ms={}", self.auto_arm_delay_ms)?;
        }
        if self.last_delay_ms > 0 {
            writeln!(f, "last_delay_ms={}", self.last_delay_ms)?;
        }
        // Both default true, so only the opt-out is worth writing.
        if !self.update_check_enabled {
            writeln!(f, "update_check_enabled=false")?;
        }
        if !self.open_dashboard_on_launch {
            writeln!(f, "open_dashboard_on_launch=false")?;
        }
        if self.ui_language != "auto" {
            writeln!(f, "ui_language={}", self.ui_language)?;
        }
        if self.streamlabs_connect {
            writeln!(f, "streamlabs_connect=true")?;
        }
        if !self.update_tray_notify {
            writeln!(f, "update_tray_notify=false")?;
        }
        if self.tray_color != 0 {
            writeln!(f, "tray_color={}", self.tray_color)?;
        }
        if !self.update_notified.is_empty() {
            writeln!(f, "update_notified={}", one_line(&self.update_notified))?;
        }
        if !self.last_seen_version.is_empty() {
            writeln!(f, "last_seen_version={}", one_line(&self.last_seen_version))?;
        }
        if !self.last_seen_commit.is_empty() {
            writeln!(f, "last_seen_commit={}", one_line(&self.last_seen_commit))?;
        }
        if self.overlays_seeded {
            writeln!(f, "overlays_seeded=true")?;
        }
        // Dock layouts. The value is single-line JSON (no `=`/newline in
        // compact JSON), so it round-trips through the line-based parser
        // even though it is opaque to us.
        for (id, layout) in &self.docks {
            writeln!(f, "dock.{}={}", one_line(id), one_line(layout))?;
        }
        // Hotkey bindings. Only bound actions are written, so a fresh
        // install's config stays lean and a downgrade drops the unknown
        // keys via apply_field's catch-all arm.
        for (action, combo) in self.hotkeys.entries() {
            if !combo.is_empty() {
                writeln!(f, "hotkey.{}={}", action, combo)?;
            }
        }
        if !self.twitch_client_id.is_empty() {
            writeln!(f, "twitch_client_id={}", one_line(&self.twitch_client_id))?;
        }
        if self.twitch_shared_chat {
            writeln!(f, "twitch_shared_chat=true")?;
        }
        if !self.twitch_quiet_elsewhere {
            writeln!(f, "twitch_quiet_elsewhere=false")?;
        }
        self.write_phone_lines(&mut f)?;
        // MIDI bindings, same only-when-bound rule.
        if !self.midi_device.is_empty() {
            writeln!(f, "midi_device={}", one_line(&self.midi_device))?;
        }
        for (action, sig) in self.midi.entries() {
            if !sig.is_empty() {
                writeln!(f, "midi.{}={}", action, sig)?;
            }
        }
        // Crash protection: only fields that differ from the default.
        self.crash_protection.write_lines(&mut f)?;
        self.delay_transition.write_lines(&mut f)?;
        self.write_integration_lines(&mut f)?;
        for (i, p) in self.profiles.iter().enumerate() {
            writeln!(f, "profile.{}.name={}", i, one_line(&p.name))?;
            writeln!(f, "profile.{}.delay_ms={}", i, p.delay_ms)?;
        }
        for (i, d) in self.destinations.iter().enumerate() {
            writeln!(f, "destination.{}.id={}", i, one_line(&d.id))?;
            writeln!(f, "destination.{}.name={}", i, one_line(&d.name))?;
            writeln!(f, "destination.{}.enabled={}", i, d.enabled)?;
            writeln!(f, "destination.{}.platform={}", i, one_line(&d.platform))?;
            writeln!(f, "destination.{}.stream_key={}", i, sealed(&d.stream_key))?;
            writeln!(
                f,
                "destination.{}.custom_egress_url={}",
                i,
                sealed(&d.custom_egress_url)
            )?;
            // one_line, like every other free-text field here: these two are
            // written into a newline-delimited config file that is parsed back
            // as privileged state, so a value carrying a newline would inject
            // whole settings lines of its own - dashboard_password_hash and
            // web_bind_all among them, which is a dashboard takeover that
            // walks straight around the loopback-only rule on setting the
            // first password.
            writeln!(
                f,
                "destination.{}.twitch_ingest={}",
                i,
                one_line(&d.twitch_ingest)
            )?;
            writeln!(
                f,
                "destination.{}.youtube_ingest={}",
                i,
                one_line(&d.youtube_ingest)
            )?;
            // VOD audio knobs. Defaults (false/false) are written only
            // when set so a downgrade to a pre-Phase-B build still
            // parses cleanly (apply_field's `_ => {}` arm drops keys
            // it doesn't recognise).
            if d.vod_audio {
                writeln!(f, "destination.{}.vod_audio=true", i)?;
            }
            if d.vod_audio_inject_eb {
                writeln!(f, "destination.{}.vod_audio_inject_eb=true", i)?;
            }
            // Only emit when non-default ("vertical") so a downgrade to a
            // pre-vertical build still parses cleanly (apply_field drops
            // unknown keys), and fresh configs stay lean.
            if d.stream_format == "vertical" {
                writeln!(f, "destination.{}.stream_format=vertical", i)?;
            }
            // Only emit when non-default ("auto"), same downgrade-safe reason.
            if d.audio_track != "auto" && !d.audio_track.is_empty() {
                writeln!(
                    f,
                    "destination.{}.audio_track={}",
                    i,
                    one_line(&d.audio_track)
                )?;
            }
            if !d.key_platform.is_empty() {
                writeln!(
                    f,
                    "destination.{}.key_platform={}",
                    i,
                    one_line(&d.key_platform)
                )?;
            }
        }
        f.sync_all()?;
        Ok(())
    }

    fn apply_field(&mut self, key: &str, value: &str) {
        match key {
            "configured" => self.configured = value == "true",
            "platform" => self.platform = value.into(),
            "stream_key" => self.stream_key = value.into(),
            "custom_egress_url" => self.custom_egress_url = value.into(),
            "ingest_port" => {
                if let Ok(v) = value.parse() {
                    self.ingest_port = v;
                }
            }
            "ingest_bind_all" => self.ingest_bind_all = value == "true",
            "ingest_key" => self.ingest_key = value.into(),
            "web_port" => {
                if let Ok(v) = value.parse() {
                    self.web_port = v;
                }
            }
            "web_bind_all" => self.web_bind_all = value == "true",
            "dashboard_password_hash" => self.dashboard_password_hash = value.into(),
            // Only accept a hex token from disk: it is written into a Set-Cookie
            // header, so a hand-edited value with CR/LF (or anything non-hex)
            // must never reach header construction. Generated tokens are always
            // hex, so this rejects only tampering.
            "dock_token" => {
                if !value.is_empty() && value.bytes().all(|b| b.is_ascii_hexdigit()) {
                    self.dock_token = value.into();
                }
            }
            "buffer_mb" => {
                if let Ok(v) = value.parse() {
                    self.buffer_mb = v;
                }
            }
            "buffer_path" => self.buffer_path = PathBuf::from(value),
            "target_delay_ms" => {
                if let Ok(v) = value.parse() {
                    self.target_delay_ms = v;
                }
            }
            "armed_delay_ms" => {
                if let Ok(v) = value.parse() {
                    self.armed_delay_ms = v;
                }
            }
            "discord_webhook_url" => self.discord_webhook_url = value.into(),
            "overlays_dir" => self.overlays_dir = PathBuf::from(value),
            "tracing_enabled" => self.tracing_enabled = value.parse().unwrap_or(false),
            "auto_arm_on_connect" => self.auto_arm_on_connect = value == "true",
            "auto_activate_when_ready" => self.auto_activate_when_ready = value == "true",
            "update_check_enabled" => self.update_check_enabled = value != "false",
            "open_dashboard_on_launch" => self.open_dashboard_on_launch = value != "false",
            "ui_language" if UI_LANGUAGES.contains(&value) => self.ui_language = value.into(),
            "streamlabs_connect" => self.streamlabs_connect = value == "true",
            "update_tray_notify" => self.update_tray_notify = value != "false",
            "tray_color" => self.tray_color = value.parse().unwrap_or(0),
            "update_notified" => self.update_notified = value.into(),
            "last_seen_version" => self.last_seen_version = value.into(),
            "last_seen_commit" => self.last_seen_commit = value.into(),
            "overlays_seeded" => self.overlays_seeded = value == "true",
            "auto_arm_delay_ms" => {
                if let Ok(v) = value.parse() {
                    self.auto_arm_delay_ms = v;
                }
            }
            "last_delay_ms" => self.last_delay_ms = value.parse().unwrap_or(0),
            k if k.starts_with("dock.") => {
                let id = &k["dock.".len()..];
                if !id.is_empty() && id.len() <= 40 && self.docks.len() < MAX_DOCKS {
                    self.docks.insert(id.to_string(), value.to_string());
                }
            }
            // hotkey.<action>=<combo>. `set` canonicalizes and drops any
            // malformed or unknown-action value, so a hand-edited config
            // can never load a combo the tray would fail to register.
            k if k.starts_with("hotkey.") => {
                self.hotkeys.set(&k["hotkey.".len()..], value);
            }
            "midi_device" => self.midi_device = sanitize_device_name(value),
            "twitch_client_id" => self.twitch_client_id = value.trim().to_string(),
            "twitch_shared_chat" => self.twitch_shared_chat = value == "true",
            "twitch_quiet_elsewhere" => self.twitch_quiet_elsewhere = value != "false",
            "phone_port" => {
                if let Ok(port) = value.parse::<u16>() {
                    self.phone_port = port.max(1);
                }
            }
            "phone_stay_on" => self.phone_stay_on = value == "true",
            "phone_deck" => self.phone_deck = value.into(),
            "chats" => self.chats = value.into(),
            k if k.starts_with("phone_device.") => {
                self.load_phone_device(&k["phone_device.".len()..], value)
            }
            // midi.<action>=<signature>. `set` validates and drops anything
            // malformed, so a hand-edited config can't load a bad signature.
            k if k.starts_with("midi.") => {
                self.midi.set(&k["midi.".len()..], value);
            }
            k if k.starts_with(crash_protection::KEY_PREFIX) => {
                self.crash_protection
                    .set(&k[crash_protection::KEY_PREFIX.len()..], value);
            }
            k if k.starts_with(delay_transition::KEY_PREFIX) => {
                self.delay_transition
                    .set(&k[delay_transition::KEY_PREFIX.len()..], value);
            }
            "integrations_migrated" => self.integrations_migrated = value == "true",
            k if k.starts_with("integration.") => self.load_integration(value),
            k if k.starts_with("integration_value.") => {
                self.load_user_value(&k["integration_value.".len()..], value)
            }
            k if k.starts_with("connection.discord.") => {
                self.load_discord_channel(&k["connection.discord.".len()..], value)
            }
            "alerts.look" => {
                if let Ok(v) = json::parse(value) {
                    self.alerts_look = crate::integrations::alerts::Look::from_json(&v);
                }
            }
            k if k.starts_with("goal.") => self.load_goal(value),
            k if k.starts_with("timer.") => self.load_timer(value),
            "connection.phone" => {
                if let Ok(v) = json::parse(value) {
                    self.phone = PhoneConnection {
                        server: v.str_or("server", "").to_string(),
                        topic: v.str_or("topic", "").to_string(),
                    };
                }
            }
            k if k.starts_with("profile.") => {
                let rest = &k[8..];
                if let Some(dot) = rest.find('.') {
                    if let Ok(idx) = rest[..dot].parse::<usize>() {
                        // Cap: a hand-edited / attacker-fed config line
                        // like `profile.4294967295.name=x` would otherwise
                        // allocate billions of empty profiles and OOM.
                        if idx >= MAX_PROFILES {
                            return;
                        }
                        while self.profiles.len() <= idx {
                            self.profiles.push(DelayProfile {
                                name: String::new(),
                                delay_ms: 0,
                            });
                        }
                        let field = &rest[dot + 1..];
                        match field {
                            "name" => self.profiles[idx].name = value.into(),
                            "delay_ms" => {
                                if let Ok(v) = value.parse() {
                                    self.profiles[idx].delay_ms = v;
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            k if k.starts_with("destination.") => {
                // destination.<idx>.<field>=value
                let rest = &k[12..];
                if let Some(dot) = rest.find('.') {
                    if let Ok(idx) = rest[..dot].parse::<usize>() {
                        // Same OOM-guard as profiles. 128 destinations is
                        // already absurd for a single streamer - beyond
                        // that it's almost certainly malformed input.
                        if idx >= MAX_DESTINATIONS {
                            return;
                        }
                        while self.destinations.len() <= idx {
                            self.destinations.push(Destination {
                                id: format!("dest{}", idx),
                                name: String::new(),
                                enabled: true,
                                platform: "twitch".into(),
                                stream_key: String::new(),
                                custom_egress_url: String::new(),
                                twitch_ingest: String::new(),
                                youtube_ingest: String::new(),
                                vod_audio: false,
                                vod_audio_inject_eb: false,
                                stream_format: "horizontal".into(),
                                audio_track: "auto".into(),
                                key_platform: String::new(),
                            });
                        }
                        let d = &mut self.destinations[idx];
                        match &rest[dot + 1..] {
                            "id" => d.id = value.into(),
                            "name" => d.name = value.into(),
                            "enabled" => d.enabled = value == "true",
                            "platform" => d.platform = value.into(),
                            "key_platform" => d.key_platform = value.into(),
                            "stream_key" => d.stream_key = value.into(),
                            "custom_egress_url" => d.custom_egress_url = value.into(),
                            "twitch_ingest" => {
                                d.twitch_ingest = current_twitch_ingest(value).into()
                            }
                            "youtube_ingest" => d.youtube_ingest = value.into(),
                            "vod_audio" => d.vod_audio = value == "true",
                            "vod_audio_inject_eb" => d.vod_audio_inject_eb = value == "true",
                            "stream_format" => {
                                // Only "vertical" is honored; anything else
                                // (incl. "horizontal", empty, or a typo)
                                // falls back to the safe horizontal default.
                                d.stream_format = if value == "vertical" {
                                    "vertical".into()
                                } else {
                                    "horizontal".into()
                                };
                            }
                            "audio_track" => {
                                // Known routing modes only; anything else
                                // (empty, a typo) falls back to "auto".
                                d.audio_track = match value {
                                    "both" | "1" | "2" => value.into(),
                                    _ => "auto".into(),
                                };
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // ---- Derived values ----

    /// Every address the ingest listener binds, IPv4 first.
    ///
    /// The IPv6 leg exists because OBS's Settings -> Advanced -> Network ->
    /// IP Family is a resolver setting, not a transport preference. Set it
    /// to IPv6 and OBS resolves with `AF_INET6`, under which an IPv4
    /// literal cannot resolve at all: `getaddrinfo("127.0.0.1", AF_INET6)`
    /// returns host-not-found and OBS reports "Error reaching host" before
    /// it ever opens a socket. Pairing this with the `localhost` and
    /// `[::1]` server entries in `obs_register` gives that configuration
    /// something it can actually reach.
    ///
    /// IPv4 stays first because it is the default server entry and the one
    /// almost everyone dials. The IPv6 leg is best-effort: a machine with
    /// IPv6 disabled cannot bind it, and `supervise_ingest` drops it rather
    /// than retrying forever.
    pub fn ingest_addrs(&self) -> Vec<String> {
        let (v4, v6) = if self.ingest_bind_all {
            ("0.0.0.0", "[::]")
        } else {
            ("127.0.0.1", "[::1]")
        };
        vec![
            format!("{}:{}", v4, self.ingest_port),
            format!("{}:{}", v6, self.ingest_port),
        ]
    }

    pub fn web_addr(&self) -> String {
        let host = if self.web_bind_all {
            "0.0.0.0"
        } else {
            "127.0.0.1"
        };
        format!("{}:{}", host, self.web_port)
    }

    pub fn obs_url(&self) -> String {
        // What OBS should be pointed at. Always loopback from the user's
        // perspective even if we bind on 0.0.0.0.
        //
        // `localhost` rather than a literal, for the same reason
        // `obs_register::server_url` uses it: OBS's IP Family setting picks
        // the address family passed to `getaddrinfo`, and an IPv4 literal
        // cannot resolve under AF_INET6. Someone pasting this into a Custom
        // service hits that wall exactly like someone picking our
        // registered service would.
        format!("rtmp://localhost:{}/live", self.ingest_port)
    }

    /// First destination's resolved URL - used by the legacy single-dest
    /// code paths (validate, redacted display, etc.). Multi-destination
    /// pump uses `Destination::egress_url` directly per-dest.
    pub fn egress_url(&self) -> Option<String> {
        self.destinations
            .first()
            .and_then(|d| d.egress_url())
            .or_else(|| {
                // Pre-migration safety net.
                if self.platform == "custom" {
                    let base = non_empty(&self.custom_egress_url)?
                        .trim_end_matches('/')
                        .to_string();
                    let path = base
                        .strip_prefix("rtmp://")
                        .unwrap_or(&base)
                        .split_once('/')
                        .map(|x| x.1)
                        .unwrap_or("");
                    let segs = path.split('/').filter(|s| !s.is_empty()).count();
                    if segs >= 2 || self.stream_key.is_empty() {
                        return Some(base);
                    }
                    return Some(format!("{}/{}", base, self.stream_key));
                }
                let base = platform_base(&self.platform)?;
                let key = non_empty(&self.stream_key)?;
                Some(format!("{}/{}", base, key))
            })
    }

    /// All resolved, well-formed, enabled destinations - the set the
    /// supervisor will spawn egress pumps for.
    pub fn active_destinations(&self) -> Vec<(Destination, String)> {
        self.destinations
            .iter()
            .filter(|d| d.enabled)
            .filter_map(|d| d.egress_url().map(|u| (d.clone(), u)))
            .collect()
    }

    pub fn buffer_bytes(&self) -> u64 {
        self.buffer_mb * 1024 * 1024
    }

    /// Serialize for the dashboard's `/config` fetch.
    ///
    /// `start_with_windows` is passed in rather than read here because it
    /// does not live in `Settings` at all - the Run-key entry is its own
    /// source of truth (see `crate::autostart`). Taking it as an argument
    /// keeps this function free of hidden I/O.
    /// `include_secrets` gates the two raw credentials in the payload: the
    /// ingest key and the dock token. A full dashboard session gets them (the
    /// Network settings UI needs to show them); a dock-token caller does not,
    /// so the dock can render without ever learning a secret it could leak.
    pub fn to_json(&self, start_with_windows: bool, include_secrets: bool) -> String {
        // Build the destinations array. Stream keys are NEVER echoed back
        // (security); we expose a redacted form of the resolved URL plus
        // a `stream_key_set` boolean per destination.
        let mut dests = String::from("[");
        for (i, d) in self.destinations.iter().enumerate() {
            if i > 0 {
                dests.push(',');
            }
            let url = d.egress_url().unwrap_or_default();
            // A custom URL can carry the stream key in its path
            // (rtmp://host/app/SECRET), so it's a credential: show it only to a
            // full session (the edit form needs it), never to a dock-token
            // caller - the redacted `egress_url_redacted` below is enough to
            // render. Consistent with how ingest_key / dock_token are gated.
            let custom_url_shown = if include_secrets {
                d.custom_egress_url.as_str()
            } else {
                ""
            };
            dests.push_str(&format!(
                r#"{{"id":{id},"name":{n},"enabled":{en},"platform":{p},"custom_egress_url":{cu},"twitch_ingest":{ti},"youtube_ingest":{yi},"stream_format":{sf},"stream_key_set":{ks},"egress_url_redacted":{red}}}"#,
                id  = json_str(&d.id),
                n   = json_str(&d.name),
                en  = d.enabled,
                p   = json_str(&d.platform),
                cu  = json_str(custom_url_shown),
                ti  = json_str(&d.twitch_ingest),
                yi  = json_str(&d.youtube_ingest),
                sf  = json_str(&d.stream_format),
                ks  = !d.stream_key.is_empty(),
                red = json_str(&redact_key(&url)),
            ));
        }
        dests.push(']');
        // Hotkey bindings. Not secrets, so always emitted; the dashboard
        // only surfaces the editor on Windows (where they take effect).
        let hotkeys = format!(
            r#"{{"toggle":{t},"arm":{a},"activate":{ac},"cut":{c},"cut_after":{ca},"end_hold":{eh}}}"#,
            t = json_str(&self.hotkeys.toggle),
            a = json_str(&self.hotkeys.arm),
            ac = json_str(&self.hotkeys.activate),
            c = json_str(&self.hotkeys.cut),
            ca = json_str(&self.hotkeys.cut_after),
            eh = json_str(&self.hotkeys.end_hold),
        );
        let midi = format!(
            r#"{{"toggle":{t},"arm":{a},"activate":{ac},"cut":{c},"cut_after":{ca},"end_hold":{eh}}}"#,
            t = json_str(&self.midi.toggle),
            a = json_str(&self.midi.arm),
            ac = json_str(&self.midi.activate),
            c = json_str(&self.midi.cut),
            ca = json_str(&self.midi.cut_after),
            eh = json_str(&self.midi.end_hold),
        );
        // The two raw credentials are emitted only for a full session; a
        // dock-token caller gets them blanked (see the doc comment above).
        let ik_shown = if include_secrets {
            self.ingest_key.as_str()
        } else {
            ""
        };
        let dt_shown = if include_secrets {
            self.dock_token.as_str()
        } else {
            ""
        };
        // The colours to pick the tray icon's from, so the page holds no
        // copy of the list.
        use crate::instance_lock::{shown_tray_color, tray_color_hex, TRAY_COLORS};
        let tray_colors = (0u8..)
            .zip(TRAY_COLORS)
            .map(|(index, (name, _))| {
                format!(
                    r#"{{"name":{},"hex":{}}}"#,
                    json_str(name),
                    json_str(&tray_color_hex(index))
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!(
            r#"{{"configured":{c},"ingest_port":{ip},"ingest_bind_all":{iba},"web_port":{wp},"web_bind_all":{wba},"buffer_mb":{bm},"buffer_path":{bp},"target_delay_ms":{td},"obs_url":{ou},"discord_webhook_url":{dw},"webhook_set":{ws},"overlays_dir":{ov},"tracing_enabled":{te},"auto_arm_on_connect":{aaoc},"auto_activate_when_ready":{aawr},"auto_arm_delay_ms":{aadm},"overlays_seeded":{os},"start_with_windows":{sww},"update_check_enabled":{uce},"update_tray_notify":{utn},"tray_color":{tc},"tray_color_choice":{tcc},"tray_colors":[{tcs}],"open_dashboard_on_launch":{odol},"ui_language":{ul},"ingest_key":{ik},"auth_enabled":{ae},"dock_token":{dt},"os":{osname},"version":{ver},"hotkeys":{hotkeys},"midi":{midi},"midi_device":{midid},"crash_protection":{cp},"delay_transition":{dt_screen},"twitch_client_id":{tci},"twitch_app_built_in":{tbi},"destinations":{dests}}}"#,
            c = self.configured,
            sww = start_with_windows,
            ik = json_str(ik_shown),
            ae = !self.dashboard_password_hash.is_empty(),
            dt = json_str(dt_shown),
            osname = json_str(os_name()),
            ver = json_str(crate::update_check::current_version()),
            ip = self.ingest_port,
            iba = self.ingest_bind_all,
            wp = self.web_port,
            wba = self.web_bind_all,
            bm = self.buffer_mb,
            bp = json_str(&self.buffer_path.display().to_string()),
            td = self.target_delay_ms,
            ou = json_str(&self.obs_url()),
            dw = json_str(&redact_webhook(&self.discord_webhook_url)),
            ws = !self.discord_webhook_url.is_empty(),
            ov = json_str(&self.overlays_dir.display().to_string()),
            te = self.tracing_enabled,
            aaoc = self.auto_arm_on_connect,
            aawr = self.auto_activate_when_ready,
            aadm = self.auto_arm_delay_ms,
            os = self.overlays_seeded,
            uce = self.update_check_enabled,
            utn = self.update_tray_notify,
            tc = json_str(&tray_color_hex(shown_tray_color())),
            tcc = self.tray_color,
            tcs = tray_colors,
            odol = self.open_dashboard_on_launch,
            ul = json_str(&self.ui_language),
            hotkeys = hotkeys,
            midi = midi,
            midid = json_str(&self.midi_device),
            tci = json_str(&self.twitch_client_id),
            tbi = !crate::integrations::twitch::default_client_id().is_empty(),
            cp = self.crash_protection.to_json(),
            dt_screen = self.delay_transition.to_json(),
            dests = dests,
        )
    }

    pub fn validate(&self) -> Vec<String> {
        let mut errs = Vec::new();
        if self.ingest_port == 0 {
            errs.push("ingest_port must be > 0".into());
        }
        if self.web_port == 0 {
            errs.push("web_port must be > 0".into());
        }
        if self.ingest_port == self.web_port {
            errs.push("ingest_port and web_port must differ: they share the same socket otherwise and one will silently fail to bind".into());
        }
        if self.buffer_mb < MIN_BUFFER_MB {
            errs.push(format!("buffer_mb must be at least {}", MIN_BUFFER_MB));
        }
        // The ingest key travels as an RTMP stream key and is matched after the
        // playpath query is stripped (OBS appends `?clientConfigId=...` under
        // Enhanced Broadcasting). A key with a '?', whitespace, or other char an
        // RTMP client can't carry verbatim could never match - reject it up front
        // rather than let it silently lock the owner out of their own ingest.
        if !self.ingest_key.is_empty()
            && !self
                .ingest_key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            errs.push(
                "the stream key for InstantClone may only contain letters, numbers, '-' and '_' (no spaces or '?')"
                    .into(),
            );
        }
        if !is_twitch_client_id(&self.twitch_client_id) {
            errs.push(
                "That Twitch Client ID doesn't look right: copy the Client ID (letters and numbers) from your app at dev.twitch.tv/console"
                    .into(),
            );
        }
        if self.destinations.len() > MAX_DESTINATIONS {
            errs.push(format!("too many destinations (max {})", MAX_DESTINATIONS));
        }
        // Validate each destination individually so the user sees which one
        // is the problem in a multi-dest setup.
        for d in &self.destinations {
            if d.name.trim().is_empty() {
                errs.push("destination is missing a name".into());
                continue;
            }
            // A switched-off destination is never streamed, so a half-filled
            // one (no server URL or key yet) must not block saving anything
            // else. Switching it on runs the checks below.
            if !d.enabled {
                continue;
            }
            if d.platform == "custom" || d.platform == "kick" {
                if d.custom_egress_url.is_empty() {
                    let need = if d.platform == "kick" {
                        "Kick Server URL required. Copy it from your Kick dashboard (Settings -> Stream)"
                    } else {
                        "custom RTMP URL required"
                    };
                    errs.push(format!("{}: {}", d.name, need));
                    continue;
                }
                if !is_rtmp_scheme(&d.custom_egress_url) {
                    errs.push(format!(
                        "{}: server URL must start with rtmp:// or rtmps://",
                        d.name
                    ));
                    continue;
                }
                // Kick shows Server and Key as separate fields, so its key
                // is required here. A custom URL may embed the key in the
                // path instead, so custom doesn't force a separate key.
                if d.platform == "kick" && d.stream_key.is_empty() {
                    errs.push(format!(
                        "{}: Kick stream key required. It's next to the Server field in your dashboard",
                        d.name
                    ));
                    continue;
                }
            } else if d.platform == "sink" {
                // Self-contained: fixed local URL, no key needed.
            } else if platform_base(&d.platform).is_none() {
                errs.push(format!("{}: unknown platform '{}'", d.name, d.platform));
                continue;
            } else if d.stream_key.is_empty() {
                errs.push(format!("{}: stream key required", d.name));
                continue;
            }
            if !d.is_well_formed() {
                errs.push(format!(
                    "{}: add the stream key, or paste the full URL with the key at the end (rtmp://host/app/key)",
                    d.name
                ));
            }
        }
        if !self.discord_webhook_url.is_empty() && !self.discord_webhook_url.starts_with("https://")
        {
            errs.push("Discord webhook URL must start with https://".into());
        }
        // Path-input sanity. Blocks `..` traversal and Windows system
        // directories. Local-only listener, so attacker would need code
        // exec already; this is just defence in depth so a casual POST
        // can't trick the proxy into writing a 300 MB .buf into System32.
        if !is_path_safe(&self.buffer_path) {
            errs.push(format!(
                "buffer_path looks unsafe: {}",
                self.buffer_path.display()
            ));
        }
        if !is_path_safe(&self.overlays_dir) {
            errs.push(format!(
                "overlays_dir looks unsafe: {}",
                self.overlays_dir.display()
            ));
        }
        errs
    }
}

/// Rejects paths that escape the project (`..`), are absolute into known
/// Windows system roots, or contain shell-injection markers. We don't
/// try to be exhaustive; we just block the obvious foot-guns.
pub fn is_path_safe(p: &std::path::Path) -> bool {
    let s = match p.to_str() {
        Some(s) => s,
        None => return false, // non-UTF8 path - refuse rather than guess
    };
    if s.is_empty() {
        return false;
    }
    if s.contains("..") {
        return false;
    }
    let lower = s.to_ascii_lowercase().replace('\\', "/");
    const BAD_PREFIXES: &[&str] = &[
        "c:/windows",
        "c:/program files",
        "c:/programdata",
        "/windows",
        "/etc",
        "/usr",
        "/bin",
        "/sbin",
        "/boot",
        "/sys",
        "/proc",
    ];
    for bad in BAD_PREFIXES {
        if lower.starts_with(bad) {
            return false;
        }
    }
    true
}

/// True when the URL uses an RTMP-family scheme the egress can dial
/// (`rtmp://` plaintext or `rtmps://` TLS). Used to validate custom
/// destination URLs - Kick, Facebook and other TLS-only ingests need
/// the `rtmps://` form.
pub fn is_rtmp_scheme(url: &str) -> bool {
    url.starts_with("rtmp://") || url.starts_with("rtmps://")
}

/// Strip an `rtmp://` or `rtmps://` scheme, returning the host/path
/// remainder. Tries the longer `rtmps://` first so it isn't shadowed by
/// the `rtmp://` prefix check.
fn strip_rtmp_scheme(url: &str) -> &str {
    url.strip_prefix("rtmps://")
        .or_else(|| url.strip_prefix("rtmp://"))
        .unwrap_or(url)
}

/// The host a typed server URL names, without its port. The page compares
/// them the same way (`serverHost` in destinations.js).
fn server_host(url: &str) -> String {
    let url = url.trim().to_ascii_lowercase();
    let host = strip_rtmp_scheme(&url).split('/').next().unwrap_or("");
    let port_at = host.rfind(':').filter(|at| {
        let port = &host[at + 1..];
        port.bytes().all(|b| b.is_ascii_digit())
    });
    host[..port_at.unwrap_or(host.len())].to_string()
}

/// Mapping of platform slug → RTMP ingest base. New platforms go here.
pub fn platform_base(slug: &str) -> Option<&'static str> {
    Some(match slug {
        "twitch" => "rtmp://live.twitch.tv/app",
        "youtube" => "rtmp://a.rtmp.youtube.com/live2",
        // Kick ingests over RTMPS (TLS) only - plain rtmp:// on 1935 is
        // not accepted, which is why the old rtmp:// value never
        // connected. The `global-contribute` host is Kick's shared geo-
        // router (a CNAME for g.contribute.live-video.net), not a per-
        // account endpoint, so one entry works for everyone. A streamer
        // whose dashboard shows a different host can use the Custom RTMP
        // platform with their full rtmps:// URL instead. Port defaults to
        // 443 for the rtmps scheme (see EgressUrl::parse).
        "kick" => "rtmps://fa723fc1b171.global-contribute.live-video.net/app",
        "trovo" => "rtmp://livepush.trovo.live/live",
        "restream" => "rtmp://live.restream.io/live",
        _ => return None,
    })
}

/// Human-facing name for a platform slug. Falls back to the slug itself so
/// an unknown value still renders as something rather than blank. Kept
/// beside `platform_base` because they describe the same table - a new
/// platform needs an entry in both.
pub fn platform_label(slug: &str) -> &'static str {
    match slug {
        "twitch" => "Twitch",
        "youtube" => "YouTube",
        "kick" => "Kick",
        "trovo" => "Trovo",
        "restream" => "Restream",
        "custom" => "Custom RTMP",
        "sink" => "Test destination",
        _ => "this destination",
    }
}

/// Twitch's own servers, as its public list (ingest.twitch.tv/ingests) names
/// them: slug, label. The slug is the host in `<slug>.contribute.live-video.net`.
/// Empty slug = auto (default - Twitch picks for you).
pub fn twitch_ingests() -> &'static [(&'static str, &'static str)] {
    &[
        ("", "Auto (recommended)"),
        ("use10", "US East: N. Virginia"),
        ("use20", "US East: Ohio"),
        ("usw20", "US West: Oregon"),
        ("sae10", "South America: São Paulo"),
        ("euw30", "Europe: Paris"),
        ("euc10", "Europe: Frankfurt"),
        ("euw10", "Europe: Ireland"),
        ("eun10", "Europe: Stockholm"),
        ("apn10", "Asia: Tokyo"),
        ("apn20", "Asia: Seoul"),
        ("aps10", "Asia: Singapore"),
        ("aps30", "Asia: Mumbai"),
        ("aps20", "Oceania: Sydney"),
    ]
}

/// A saved server as one Twitch runs today. Earlier versions saved city
/// codes (`live-<city>.twitch.tv`). Most of those names now lead to Ohio and
/// some to nothing, so each becomes the real server nearest that city.
/// Anything unknown is Auto.
pub fn current_twitch_ingest(saved: &str) -> &'static str {
    match saved {
        "jfk" => "use10",
        "ord" | "dfw" | "yto" => "use20",
        "den" | "sea" | "sfo" | "lax" => "usw20",
        "gru" => "sae10",
        "cdg" | "mad" => "euw30",
        "fra" | "ams" | "mxp" | "waw" => "euc10",
        "lhr" => "euw10",
        "arn" => "eun10",
        "hnd" => "apn10",
        "icn" => "apn20",
        "sin" | "hkg" => "aps10",
        "syd" => "aps20",
        _ => twitch_ingests()
            .iter()
            .find(|(slug, _)| *slug == saved)
            .map_or("", |(slug, _)| slug),
    }
}

fn redact_webhook(url: &str) -> String {
    // Discord webhook URLs are: https://discord.com/api/webhooks/<id>/<token>
    // Keep first 8 + last 4 of the token so the user can recognize it
    // without exposing it to a screen-share.
    elide_after_last_slash(url, 16, 8, 4)
}

/// Keep the first `head` and last `tail` CHARACTERS of the segment after the
/// last '/', eliding the middle. Anything `min_chars` or shorter is returned
/// unchanged - a short value is a placeholder, not a secret worth hiding.
///
/// Characters, never bytes. These are user-supplied strings that only have to
/// satisfy a scheme check, so a multi-byte character can sit at any offset.
/// Slicing one by byte offset panics, and under `panic = "abort"` that is the
/// whole process - mid-stream, and then again on every dashboard load, because
/// the offending value is already saved to disk. Three copies of this had the
/// bug; there is one now.
pub fn elide_after_last_slash(url: &str, min_chars: usize, head: usize, tail: usize) -> String {
    let Some(i) = url.rfind('/') else {
        return url.to_string();
    };
    let (base, secret) = url.split_at(i + 1);
    let chars: Vec<char> = secret.chars().collect();
    if chars.len() <= min_chars || chars.len() < head + tail {
        return url.to_string();
    }
    let front: String = chars[..head].iter().collect();
    let back: String = chars[chars.len() - tail..].iter().collect();
    format!("{base}{front}…{back}")
}

fn redact_key(url: &str) -> String {
    // Find last '/' and keep first 4 + last 4 of whatever follows.
    let elided = elide_after_last_slash(url, 12, 4, 4);
    if elided != url {
        return elided;
    }
    // Short but present: show the opening few characters only.
    if let Some(i) = url.rfind('/') {
        let (base, key) = url.split_at(i + 1);
        if !key.is_empty() {
            let front: String = key.chars().take(4).collect();
            return format!("{base}{front}…");
        }
    }
    url.to_string()
}

fn non_empty(s: &String) -> Option<&String> {
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Where a path from the settings file actually lives: a relative one sits
/// beside that settings file, an absolute one stays as it is.
///
/// Without this a relative path resolves against the working directory,
/// which is the settings folder in every normal launch but not when
/// `CONFIG_PATH` names a settings file elsewhere. Two such copies started
/// from one folder then both picked `./instantclone.buf` there: one buffer
/// file for two live delays, deleted by whichever quit first. The settings
/// folder is always writable (every save writes a `.tmp` beside it), so it
/// is also a place the buffer can always be created.
pub fn beside_config(config_path: &Path, path: &Path) -> PathBuf {
    match config_path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.join(path),
        _ => path.to_path_buf(),
    }
}

/// Compile-time OS tag the dashboard reads to pick platform-correct copy
/// (the start-at-login wording, the file-manager name, the tray mention).
pub fn os_name() -> &'static str {
    #[cfg(windows)]
    {
        "windows"
    }
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        "linux"
    }
}

/// Empty (use the built-in app) or a Twitch Client ID: Twitch issues 30
/// lowercase letters and digits; a little slack either way in case that
/// ever changes, but never spaces, quotes or anything else.
fn is_twitch_client_id(id: &str) -> bool {
    id.is_empty()
        || ((20..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// Strip control characters (notably CR/LF) from a value bound for the
/// line-based config file. The format is `key=value` per line, so a newline in
/// a value would inject a spurious second setting on the next load - e.g. a
/// webhook URL carrying `\ningest_bind_all=true` could flip an unrelated flag
/// and expose the ingest port. No legitimate config value is multi-line, so
/// dropping control chars on write is loss-free and closes the injection at the
/// serializer. Borrows unchanged when already clean.
fn one_line(s: &str) -> std::borrow::Cow<'_, str> {
    if s.chars().any(|c| c.is_control()) {
        std::borrow::Cow::Owned(s.chars().filter(|c| !c.is_control()).collect())
    } else {
        std::borrow::Cow::Borrowed(s)
    }
}

/// A secret's value for the settings file: one line, sealed (crate::secret).
fn sealed(s: &str) -> String {
    crate::secret::seal(&one_line(s))
}

pub(crate) fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Attempts at reading an existing config before startup treats it as
/// unreadable. Antivirus scans and sync clients hold a file for well under
/// a second, so a short retry rides those out without delaying a real
/// failure noticeably.
const STARTUP_READ_ATTEMPTS: u32 = 4;
const STARTUP_READ_RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(100);

/// What `Settings::load_for_startup` hands to `main`.
pub struct StartupConfig {
    pub settings: Settings,
    /// False when the settings are stand-in defaults for a file that exists
    /// but could not be read: startup must not save them over it.
    pub may_save: bool,
    /// Message the user must see before the app runs, if any.
    pub notice: Option<String>,
}

impl StartupConfig {
    fn loaded(settings: Settings) -> Self {
        Self {
            settings,
            may_save: true,
            notice: None,
        }
    }

    /// Settings read at startup. When sealed secrets in the file can't be
    /// opened (it was made on another PC or Windows account), a copy of the
    /// file is kept and the user is told what to enter again.
    fn opened(path: &Path, settings: Settings, unreadable_before: usize) -> Self {
        let mut loaded = Self::loaded(settings);
        if crate::secret::unreadable_count() == unreadable_before {
            return loaded;
        }
        let copy = match copy_aside(path, "sealed") {
            Ok(copy) => format!("A copy of the old file was saved as:\n{}", copy.display()),
            Err(e) => format!("A copy of the old file could not be saved: {e}"),
        };
        loaded.notice = Some(format!(
            "Some keys in your settings were encrypted on another PC or Windows account, \
             so InstantClone can't read them here.\n\nEnter them again: stream keys, \
             custom server addresses, Discord webhooks, the push alert topic and the access \
             keys.\n\n{copy}"
        ));
        loaded
    }
}

/// Copy `path` to the first free `<name>.<suffix>`, `<name>.<suffix>.2`, ...
/// so an earlier copy is never overwritten. Returns where it went.
fn copy_aside(path: &Path, suffix: &str) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "config path has no file name"))?
        .to_string_lossy()
        .into_owned();
    for n in 1..=99 {
        let candidate = if n == 1 {
            path.with_file_name(format!("{name}.{suffix}"))
        } else {
            path.with_file_name(format!("{name}.{suffix}.{n}"))
        };
        if !candidate.exists() {
            fs::copy(path, &candidate)?;
            return Ok(candidate);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("too many {name}.{suffix} copies already; move some away"),
    ))
}

/// Strict JSON validity check (RFC 8259, one value, nothing trailing). The
/// crate hand-writes every JSON document it emits, and a substring assert
/// cannot catch a stray comma or an unescaped newline, so tests parse what
/// they build with this. It also vets JSON read from OBS's files before it
/// goes back to OBS, which refuses to stream on a malformed config. No
/// dependency: a JSON crate would be pulled in for a yes or no.
pub(crate) fn is_valid_json(s: &str) -> bool {
    let mut parser = json_check::Parser {
        bytes: s.as_bytes(),
        pos: 0,
    };
    parser.skip_ws();
    let ok = parser.value(0);
    parser.skip_ws();
    ok && parser.pos == parser.bytes.len()
}

mod json_check {
    /// Deep enough for anything we emit, shallow enough that a runaway
    /// nesting bug fails the test instead of overflowing the stack.
    const MAX_DEPTH: usize = 64;

    pub(super) struct Parser<'a> {
        pub(super) bytes: &'a [u8],
        pub(super) pos: usize,
    }

    impl Parser<'_> {
        fn peek(&self) -> Option<u8> {
            self.bytes.get(self.pos).copied()
        }

        fn eat(&mut self, b: u8) -> bool {
            let hit = self.peek() == Some(b);
            if hit {
                self.pos += 1;
            }
            hit
        }

        pub(super) fn skip_ws(&mut self) {
            while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
                self.pos += 1;
            }
        }

        pub(super) fn value(&mut self, depth: usize) -> bool {
            if depth > MAX_DEPTH {
                return false;
            }
            match self.peek() {
                Some(b'{') => self.container(depth, b'}', true),
                Some(b'[') => self.container(depth, b']', false),
                Some(b'"') => self.string(),
                Some(b't') => self.literal(b"true"),
                Some(b'f') => self.literal(b"false"),
                Some(b'n') => self.literal(b"null"),
                _ => self.number(),
            }
        }

        /// Object (`keyed`) or array body, after the opening bracket.
        fn container(&mut self, depth: usize, close: u8, keyed: bool) -> bool {
            self.pos += 1;
            self.skip_ws();
            if self.eat(close) {
                return true;
            }
            loop {
                self.skip_ws();
                if keyed {
                    if !self.string() {
                        return false;
                    }
                    self.skip_ws();
                    if !self.eat(b':') {
                        return false;
                    }
                    self.skip_ws();
                }
                if !self.value(depth + 1) {
                    return false;
                }
                self.skip_ws();
                if self.eat(close) {
                    return true;
                }
                if !self.eat(b',') {
                    return false;
                }
            }
        }

        fn string(&mut self) -> bool {
            if !self.eat(b'"') {
                return false;
            }
            while let Some(b) = self.peek() {
                self.pos += 1;
                match b {
                    b'"' => return true,
                    b'\\' => {
                        let Some(esc) = self.peek() else { return false };
                        self.pos += 1;
                        if esc == b'u' {
                            let hex = self.bytes.get(self.pos..self.pos + 4);
                            if !hex.is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit)) {
                                return false;
                            }
                            self.pos += 4;
                        } else if !b"\"\\/bfnrt".contains(&esc) {
                            return false;
                        }
                    }
                    0x00..=0x1f => return false,
                    _ => {}
                }
            }
            false
        }

        fn literal(&mut self, word: &[u8]) -> bool {
            let hit = self.bytes[self.pos..].starts_with(word);
            if hit {
                self.pos += word.len();
            }
            hit
        }

        fn digits(&mut self) -> usize {
            let start = self.pos;
            while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                self.pos += 1;
            }
            self.pos - start
        }

        fn number(&mut self) -> bool {
            self.eat(b'-');
            if self.eat(b'0') {
                // A leading zero stands alone: `01` is not JSON.
            } else if self.digits() == 0 {
                return false;
            }
            if self.eat(b'.') && self.digits() == 0 {
                return false;
            }
            if self.eat(b'e') || self.eat(b'E') {
                let _ = self.eat(b'+') || self.eat(b'-');
                if self.digits() == 0 {
                    return false;
                }
            }
            true
        }
    }
}

/// Best-effort free space query. Returns None if the OS doesn't tell us
/// (in which case the caller keeps the default).
fn free_space_bytes(path: &Path) -> Option<u64> {
    let dir = path.parent().unwrap_or(Path::new("."));
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = dir
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free_bytes_available: u64 = 0;
        let mut total_bytes: u64 = 0;
        let mut total_free_bytes: u64 = 0;
        // SAFETY: passing well-formed wide null-terminated string + valid output pointers.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free_bytes_available,
                &mut total_bytes,
                &mut total_free_bytes,
            )
        };
        if ok != 0 {
            Some(free_bytes_available)
        } else {
            None
        }
    }
    #[cfg(not(windows))]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let c = CString::new(dir.as_os_str().as_bytes()).ok()?;
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: c is a valid C string; st is a valid out-param.
        if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
            return None;
        }
        Some((st.f_bavail as u64) * (st.f_frsize as u64))
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetDiskFreeSpaceExW(
        lpDirectoryName: *const u16,
        lpFreeBytesAvailableToCaller: *mut u64,
        lpTotalNumberOfBytes: *mut u64,
        lpTotalNumberOfFreeBytes: *mut u64,
    ) -> i32;
}

// ---- URL-decoded form-body parsing (used by the web layer) ----

pub fn parse_form(body: &str) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for pair in body.split('&') {
        let mut it = pair.splitn(2, '=');
        if let (Some(k), Some(v)) = (it.next(), it.next()) {
            out.insert(url_decode(k), url_decode(v));
        }
    }
    out
}

pub(crate) fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            // Decode `%XX` straight from the raw bytes. NEVER slice `s` here:
            // `&s[i+1..i+3]` panics when the offset lands inside a multi-byte
            // UTF-8 char (e.g. a `%` before `€`), which under panic=abort is a
            // remote process kill from any form field.
            b'%' if i + 2 < bytes.len() => {
                match (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                    (Some(hi), Some(lo)) => {
                        out.push((hi << 4) | lo);
                        i += 3;
                    }
                    // Not a valid `%XX`; keep the literal `%` and move on.
                    _ => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

/// Value of a single ASCII hex digit, or None. Used by `url_decode` so it can
/// decode `%XX` from bytes without ever slicing a `&str` on a non-char boundary.
fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    /// A delay nobody used before goes on at a press up to 2 minutes; the
    /// default and the last one used, up to 5.
    #[test]
    fn two_minutes_are_always_ready_and_a_longer_usual_delay_too() {
        let mut s = Settings::defaults();
        s.auto_arm_delay_ms = 5_000;
        assert_eq!(s.usual_delay_ms(), 120_000);
        s.last_delay_ms = 180_000;
        assert_eq!(s.usual_delay_ms(), 180_000);
        s.auto_arm_delay_ms = 900_000;
        assert_eq!(s.usual_delay_ms(), 300_000);
    }

    /// Two copies started from one folder with CONFIG_PATH pointing at two
    /// settings files each get the buffer beside their own settings, never
    /// one shared `./instantclone.buf`. The default launch is unchanged.
    #[test]
    fn a_relative_path_lives_beside_its_settings_file() {
        let default = PathBuf::from("./instantclone.buf");
        assert_eq!(
            super::beside_config(Path::new("C:/Streams/A/instantclone.config.json"), &default),
            Path::new("C:/Streams/A").join(&default)
        );
        assert_ne!(
            super::beside_config(Path::new("C:/Streams/A/c.json"), &default),
            super::beside_config(Path::new("C:/Streams/B/c.json"), &default)
        );
        assert_eq!(
            super::beside_config(Path::new("./instantclone.config.json"), &default),
            Path::new(".").join(&default),
            "the default layout resolves where it always did"
        );
        assert_eq!(
            super::beside_config(Path::new("instantclone.config.json"), &default),
            default
        );
        let absolute = if cfg!(windows) {
            "D:\\ring.buf"
        } else {
            "/srv/ring.buf"
        };
        assert_eq!(
            super::beside_config(Path::new("C:/Streams/A/c.json"), Path::new(absolute)),
            PathBuf::from(absolute),
            "an absolute path stays where the user put it"
        );
    }

    // Mirrors obs_register: what we tell the user to paste into OBS has to
    // resolve under either IP Family, so it stays a hostname.
    #[test]
    fn obs_url_uses_a_hostname_not_an_ipv4_literal() {
        let mut s = Settings::defaults();
        s.ingest_port = 1935;
        assert_eq!(s.obs_url(), "rtmp://localhost:1935/live");
    }
    use super::*;
    use std::path::PathBuf;

    /// HEVC or AV1 goes only where it is known to play; a wrong guess is a
    /// vertical stream that never starts, so the rest get H.264.
    #[test]
    fn only_known_platforms_are_sent_hevc_or_av1() {
        use crate::h264::VideoCodec::{Av1, Avc, Hevc, Unknown};
        let on = |platform: &str| test_destination("d", platform, "key");
        for platform in ["youtube", "restream", "kick", "trovo", "custom", "twitch"] {
            assert!(on(platform).plays(Avc), "{platform} plays H.264");
            assert!(!on(platform).plays(Unknown), "{platform}");
        }
        assert!(on("youtube").plays(Hevc) && on("restream").plays(Hevc));
        assert!(!on("kick").plays(Hevc) && !on("custom").plays(Hevc));
        assert!(on("youtube").plays(Av1));
        assert!(!on("restream").plays(Av1) && !on("kick").plays(Av1));
    }

    /// Both legs, IPv4 first, in both bind modes. Order is contractual:
    /// `spawn_ingest_legs` treats only the first address as required, so a
    /// reordering here would silently make the IPv4 listener give up after
    /// one failed bind and the IPv6 one retry forever.
    #[test]
    fn ingest_addrs_lists_ipv4_first_then_ipv6() {
        let mut s = Settings::defaults();
        s.ingest_port = 1935;

        s.ingest_bind_all = false;
        assert_eq!(s.ingest_addrs(), vec!["127.0.0.1:1935", "[::1]:1935"]);

        s.ingest_bind_all = true;
        assert_eq!(s.ingest_addrs(), vec!["0.0.0.0:1935", "[::]:1935"]);

        // Every entry has to parse as a SocketAddr, since the IPv6 leg
        // parses its address by hand before binding.
        for addr in s.ingest_addrs() {
            assert!(
                addr.parse::<std::net::SocketAddr>().is_ok(),
                "{addr} must parse"
            );
        }
    }

    /// `start_with_windows` is not a `Settings` field - it comes from the
    /// registry via the caller. This guards the wire contract the dashboard
    /// reads, which a signature change could otherwise drop silently.
    #[test]
    fn to_json_reflects_the_passed_autostart_state() {
        let s = Settings::defaults();
        assert!(s
            .to_json(true, true)
            .contains(r#""start_with_windows":true"#));
        assert!(s
            .to_json(false, true)
            .contains(r#""start_with_windows":false"#));
    }

    /// The auth + ingest secrets must survive a save/load round-trip, and the
    /// hash must NEVER appear in the client-facing JSON (only `auth_enabled`).
    #[test]
    fn secret_fields_round_trip_and_hash_stays_server_side() {
        let scratch = crate::test_support::TestDir::new("ic-cfg");
        let dir = scratch.path().to_path_buf();
        let path = dir.join("sec.config.json");

        let mut s = Settings::defaults();
        s.ingest_key = "streamsecret".into();
        s.dashboard_password_hash = "pbkdf2-sha256$210000$aa$bb".into();
        s.dock_token = "a1b2c3d4e5f60718".into();
        s.save(&path).unwrap();

        let loaded = Settings::load(&path).unwrap();
        assert_eq!(loaded.ingest_key, "streamsecret");
        assert_eq!(loaded.dashboard_password_hash, "pbkdf2-sha256$210000$aa$bb");
        assert_eq!(loaded.dock_token, "a1b2c3d4e5f60718");

        // Admin wire JSON: auth_enabled true, ingest_key + dock_token present,
        // but the password hash must not leak.
        let json = loaded.to_json(false, true);
        assert!(json.contains(r#""auth_enabled":true"#));
        assert!(json.contains(r#""dock_token":"a1b2c3d4e5f60718""#));
        assert!(!json.contains("pbkdf2-sha256"));
        assert!(!json.contains("dashboard_password_hash"));

        // Dock-token wire JSON: same shape, but the two raw secrets are blanked
        // so a dock-only caller can never read them.
        let redacted = loaded.to_json(false, false);
        assert!(redacted.contains(r#""auth_enabled":true"#));
        assert!(!redacted.contains("streamsecret"));
        assert!(!redacted.contains("a1b2c3d4e5f60718"));
        assert!(redacted.contains(r#""ingest_key":"""#));
        assert!(redacted.contains(r#""dock_token":"""#));

        // A default install writes neither secret line and reads auth as off.
        let plain = Settings::defaults();
        let plain_path = dir.join("plain.config.json");
        plain.save(&plain_path).unwrap();
        let plain_text = std::fs::read_to_string(&plain_path).unwrap();
        assert!(!plain_text.contains("dashboard_password_hash"));
        assert!(!plain_text.contains("ingest_key"));
        assert!(Settings::load(&plain_path)
            .unwrap()
            .dashboard_password_hash
            .is_empty());
    }

    /// A newline smuggled into a string setting must not inject a second
    /// `key=value` line on reload (which could flip an unrelated flag like
    /// ingest_bind_all). The writer strips control chars.
    #[test]
    fn config_write_blocks_newline_injection() {
        let scratch = crate::test_support::TestDir::new("ic-inj");
        let dir = scratch.path().to_path_buf();
        let path = dir.join("inj.config.json");

        let mut s = Settings::defaults();
        assert!(!s.ingest_bind_all);
        // The classic payload: try to append an unrelated setting via a newline.
        s.discord_webhook_url = "https://x/y\ningest_bind_all=true".into();
        s.save(&path).unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        // No standalone injected line, and the value is now single-line.
        assert!(!text.contains("\ningest_bind_all=true\n"));
        let loaded = Settings::load(&path).unwrap();
        assert!(!loaded.ingest_bind_all, "injection flipped ingest_bind_all");
        assert!(!loaded.discord_webhook_url.contains('\n'));
    }

    /// Zero or clashing ports, unsafe paths, and an ingest key that isn't one.
    #[test]
    fn settings_that_cannot_work_fail_validation() {
        // settings validate rejects zero ports and collisions
        {
            let mut s = Settings::defaults();
            s.ingest_port = 0;
            assert!(s.validate().iter().any(|e| e.contains("ingest_port")));

            let mut s2 = Settings::defaults();
            s2.web_port = s2.ingest_port;
            assert!(s2.validate().iter().any(|e| e.contains("must differ")));
        }
        // settings validate rejects unsafe paths
        {
            let mut s = Settings::defaults();
            s.buffer_path = PathBuf::from("../../system32/cmd.exe");
            let errs = s.validate();
            assert!(
                errs.iter().any(|e| e.contains("buffer_path looks unsafe")),
                "expected buffer_path validation error, got: {:?}",
                errs
            );
        }
        // validate rejects unsafe ingest key
        {
            let mut s = Settings::defaults();
            s.ingest_key = "good-key_123".into();
            assert!(!s.validate().iter().any(|e| e.contains("stream key")));
            for bad in ["has space", "has?query", "tab\tinside"] {
                s.ingest_key = bad.into();
                assert!(
                    s.validate().iter().any(|e| e.contains("stream key")),
                    "should reject {bad:?}"
                );
            }
        }
    }

    #[test]
    fn custom_egress_url_hidden_from_non_admin() {
        // A custom URL can carry the key in its path, so a dock-token caller
        // must not see it; a full session (the edit form) may.
        let mut s = Settings::defaults();
        s.destinations.push(Destination {
            id: "d1".into(),
            name: "Custom".into(),
            enabled: true,
            platform: "custom".into(),
            stream_key: String::new(),
            custom_egress_url: "rtmp://host/app/SECRETKEY".into(),
            twitch_ingest: String::new(),
            youtube_ingest: String::new(),
            vod_audio: false,
            vod_audio_inject_eb: false,
            stream_format: "horizontal".into(),
            audio_track: "auto".into(),
            key_platform: String::new(),
        });
        assert!(s.to_json(false, true).contains("SECRETKEY")); // admin sees it
        assert!(!s.to_json(false, false).contains("SECRETKEY")); // dock does not
    }

    #[test]
    fn buffer_mb_is_clamped_to_a_sane_ceiling() {
        let mut s = Settings::defaults();
        s.buffer_mb = u64::MAX;
        s.sanitize_load();
        assert_eq!(s.buffer_mb, MAX_BUFFER_MB);
        // And buffer_bytes no longer overflows.
        assert_eq!(s.buffer_bytes(), MAX_BUFFER_MB * 1024 * 1024);
    }

    /// The dashboard swaps platform-specific copy off this field, so it must
    /// always be present and non-empty.
    /// The page draws the tray colour picker from this list and marks the
    /// setup's choice in it.
    #[test]
    fn to_json_lists_the_tray_colours_and_the_one_chosen() {
        let mut settings = Settings::defaults();
        settings.tray_color = 3;
        let json = settings.to_json(false, true);
        assert!(json.contains(r#""tray_color_choice":3"#), "{json}");
        assert!(
            json.contains(r##""tray_colors":[{"name":"Blue","hex":"#5ac8fa"},"##),
            "{json}"
        );
    }

    #[test]
    fn to_json_carries_the_os_tag() {
        let json = Settings::defaults().to_json(false, true);
        assert!(
            json.contains(r#""os":"windows""#)
                || json.contains(r#""os":"linux""#)
                || json.contains(r#""os":"macos""#)
        );
    }

    #[test]
    fn platform_label_covers_every_known_platform() {
        // Any slug with an ingest base must also have a human label, or a
        // compatibility warning would read "this destination expects 2s".
        for slug in ["twitch", "youtube", "kick", "trovo", "restream"] {
            assert!(platform_base(slug).is_some(), "{slug} lost its base");
            assert_ne!(
                platform_label(slug),
                "this destination",
                "{slug} is missing a label"
            );
        }
    }

    /// Plain pairs, percent and plus encoding, empty values, and a stray percent before a multi-byte character.
    #[test]
    fn form_bodies_decode_like_a_browser_sends_them() {
        // parse form handles basic encoding
        {
            let h = parse_form("name=Test&platform=twitch&stream_key=abc");
            assert_eq!(h.get("name"), Some(&"Test".to_string()));
            assert_eq!(h.get("platform"), Some(&"twitch".to_string()));
            assert_eq!(h.get("stream_key"), Some(&"abc".to_string()));
        }
        // parse form handles percent and plus encoding
        {
            // `+` decodes to space, `%21` to `!`, `%C3%A9` to UTF-8 `é`.
            let h = parse_form("a=hello+world&b=%21&c=%C3%A9");
            assert_eq!(h.get("a"), Some(&"hello world".to_string()));
            assert_eq!(h.get("b"), Some(&"!".to_string()));
            assert_eq!(h.get("c"), Some(&"é".to_string()));
        }
        // parse form handles empty value
        {
            let h = parse_form("stream_key=&platform=custom");
            assert_eq!(h.get("stream_key"), Some(&"".to_string()));
            assert_eq!(h.get("platform"), Some(&"custom".to_string()));
        }
        // url decode survives percent before multibyte char
        // Regression: a bare `%` before a multi-byte UTF-8 char used to slice the
        // `&str` on a non-char boundary and panic (a remote process abort under
        // panic=abort). It must now decode losslessly and never panic.
        {
            // `%€`, a stray `%` at the very end, and a truncated `%A`.
            assert_eq!(url_decode("%€"), "%€");
            assert_eq!(url_decode("abc%"), "abc%");
            assert_eq!(url_decode("x%Ay"), "x%Ay");
            // A real escape still works, and mixed content round-trips.
            assert_eq!(url_decode("a%20b%E2%82%ACc"), "a b€c");
        }
    }

    /// Where the app may be told to write.
    #[test]
    fn paths_are_safe_unless_they_escape_or_hit_system_folders() {
        // is path safe blocks traversal and system dirs
        {
            assert!(!is_path_safe(&PathBuf::from("../../../etc/passwd")));
            assert!(!is_path_safe(&PathBuf::from(
                "C:\\Windows\\System32\\evil.dll"
            )));
            assert!(!is_path_safe(&PathBuf::from("/etc/shadow")));
            assert!(!is_path_safe(&PathBuf::from("")));
        }
        // is path safe allows normal paths
        {
            assert!(is_path_safe(&PathBuf::from("./instantclone.buf")));
            assert!(is_path_safe(&PathBuf::from("D:\\streams\\buffer.bin")));
            assert!(is_path_safe(&PathBuf::from("/home/user/buf")));
        }
    }

    /// Where a destination's stream is sent: per platform, with its key in the right place.
    #[test]
    fn each_platform_builds_its_egress_url() {
        // sink destination is self contained
        {
            // No stream key, no custom URL - the local test sink needs
            // neither. The URL is the fixed managed-child endpoint, and
            // validate() must not demand a key for it.
            let d = Destination {
                id: "x".into(),
                name: "Test sink".into(),
                enabled: true,
                platform: "sink".into(),
                stream_key: String::new(),
                custom_egress_url: String::new(),
                twitch_ingest: String::new(),
                youtube_ingest: String::new(),
                vod_audio: false,
                vod_audio_inject_eb: false,
                stream_format: "horizontal".into(),
                audio_track: "auto".into(),
                key_platform: String::new(),
            };
            assert_eq!(
                d.egress_url().as_deref(),
                Some(format!("rtmp://127.0.0.1:{}/live/test", SINK_RTMP_PORT).as_str())
            );
            assert!(d.is_well_formed());
            let mut s = Settings::defaults();
            s.destinations.push(d);
            assert!(
                s.validate().is_empty(),
                "sink destination must validate without a key: {:?}",
                s.validate()
            );
        }
        // destination egress url for twitch appends key
        {
            let d = Destination {
                id: "x".into(),
                name: "T".into(),
                enabled: true,
                platform: "twitch".into(),
                stream_key: "live_123_abc".into(),
                custom_egress_url: String::new(),
                twitch_ingest: String::new(),
                youtube_ingest: String::new(),
                vod_audio: false,
                vod_audio_inject_eb: false,
                stream_format: "horizontal".into(),
                audio_track: "auto".into(),
                key_platform: String::new(),
            };
            let url = d.egress_url().unwrap();
            assert!(url.starts_with("rtmp://live.twitch.tv/app/"));
            assert!(url.ends_with("/live_123_abc"));
        }
        // a pinned Twitch server is dialed by its own host
        {
            let d = Destination {
                id: "x".into(),
                name: "T".into(),
                enabled: true,
                platform: "twitch".into(),
                stream_key: "k".into(),
                custom_egress_url: String::new(),
                twitch_ingest: "euc10".into(),
                youtube_ingest: String::new(),
                vod_audio: false,
                vod_audio_inject_eb: false,
                stream_format: "horizontal".into(),
                audio_track: "auto".into(),
                key_platform: String::new(),
            };
            assert_eq!(
                d.egress_url().as_deref(),
                Some("rtmp://euc10.contribute.live-video.net/app/k")
            );
        }
        // destination custom url with embedded key is not double appended
        {
            // A custom URL that already includes app+key (2+ path segments)
            // must be passed through verbatim, even if stream_key is set.
            let d = Destination {
                id: "x".into(),
                name: "C".into(),
                enabled: true,
                platform: "custom".into(),
                stream_key: "ignored".into(),
                custom_egress_url: "rtmp://my.server/live/secret_key".into(),
                twitch_ingest: String::new(),
                youtube_ingest: String::new(),
                vod_audio: false,
                vod_audio_inject_eb: false,
                stream_format: "horizontal".into(),
                audio_track: "auto".into(),
                key_platform: String::new(),
            };
            assert_eq!(
                d.egress_url().as_deref(),
                Some("rtmp://my.server/live/secret_key"),
                "custom URL with app+key must not get an extra key appended"
            );
        }
        // destination youtube backup uses b ingest
        {
            let d = Destination {
                id: "x".into(),
                name: "Y".into(),
                enabled: true,
                platform: "youtube".into(),
                stream_key: "abcd".into(),
                custom_egress_url: String::new(),
                twitch_ingest: String::new(),
                youtube_ingest: "backup".into(),
                vod_audio: false,
                vod_audio_inject_eb: false,
                stream_format: "horizontal".into(),
                audio_track: "auto".into(),
                key_platform: String::new(),
            };
            assert_eq!(
                d.egress_url().as_deref(),
                Some("rtmp://b.rtmp.youtube.com/live2/abcd?backup=1"),
                "YouTube backup ingest needs the ?backup=1 suffix so their \
                 edge enables real fail-over, not just a duplicate stream"
            );
        }
        // destination egress url for kick uses pasted server plus key
        {
            // Kick gives each streamer a distinct Server URL (rtmps) in the
            // dashboard; we store it in custom_egress_url and append the key.
            // The rtmps scheme makes the egress socket upgrade to TLS - the
            // old hardcoded rtmp:// host connected on 1935 and silently failed.
            let d = Destination {
                id: "x".into(),
                name: "K".into(),
                enabled: true,
                platform: "kick".into(),
                stream_key: "sk_test_key".into(),
                custom_egress_url: "rtmps://fa723fc1b171.global-contribute.live-video.net:443/app"
                    .into(),
                twitch_ingest: String::new(),
                youtube_ingest: String::new(),
                vod_audio: false,
                vod_audio_inject_eb: false,
                stream_format: "horizontal".into(),
                audio_track: "auto".into(),
                key_platform: String::new(),
            };
            let url = d.egress_url().unwrap();
            assert!(url.starts_with("rtmps://"), "kick must use rtmps: {url}");
            assert!(url.ends_with("/app/sk_test_key"));
            assert!(d.is_well_formed());
        }
        // kick server url without app path gets app appended
        {
            // Streamer pastes just the host (or host with a trailing slash),
            // leaving off "/app". We add Kick's fixed app so it still resolves
            // to a well-formed host/app/key URL instead of erroring.
            for server in [
                "rtmps://fa723fc1b171.global-contribute.live-video.net/",
                "rtmps://fa723fc1b171.global-contribute.live-video.net",
            ] {
                let d = Destination {
                    id: "x".into(),
                    name: "K".into(),
                    enabled: true,
                    platform: "kick".into(),
                    stream_key: "sk_test_key".into(),
                    custom_egress_url: server.into(),
                    twitch_ingest: String::new(),
                    youtube_ingest: String::new(),
                    vod_audio: false,
                    vod_audio_inject_eb: false,
                    stream_format: "horizontal".into(),
                    audio_track: "auto".into(),
                    key_platform: String::new(),
                };
                assert_eq!(
                    d.egress_url().as_deref(),
                    Some("rtmps://fa723fc1b171.global-contribute.live-video.net/app/sk_test_key"),
                    "host-only Kick server URL '{server}' should gain /app"
                );
                assert!(d.is_well_formed());
            }
        }
        // destination custom rtmps url is accepted
        {
            // The Custom platform is the escape hatch for any TLS ingest
            // (a non-standard Kick host, Facebook, etc.). rtmps:// must
            // validate and pass through, well-formed with app+key.
            let d = Destination {
                id: "x".into(),
                name: "C".into(),
                enabled: true,
                platform: "custom".into(),
                stream_key: "ignored".into(),
                custom_egress_url: "rtmps://edge.example.net/app/streamkey".into(),
                twitch_ingest: String::new(),
                youtube_ingest: String::new(),
                vod_audio: false,
                vod_audio_inject_eb: false,
                stream_format: "horizontal".into(),
                audio_track: "auto".into(),
                key_platform: String::new(),
            };
            assert_eq!(
                d.egress_url().as_deref(),
                Some("rtmps://edge.example.net/app/streamkey")
            );
            assert!(d.is_well_formed());
            assert!(is_rtmp_scheme("rtmps://edge.example.net/app/k"));
            assert!(is_rtmp_scheme("rtmp://edge.example.net/app/k"));
            assert!(!is_rtmp_scheme("https://edge.example.net/app/k"));
        }
    }

    #[test]
    fn kick_without_server_url_fails_validation() {
        let mut s = Settings::defaults();
        s.destinations.push(Destination {
            id: "k".into(),
            name: "Kick".into(),
            enabled: true,
            platform: "kick".into(),
            stream_key: "sk_test".into(),
            custom_egress_url: String::new(),
            twitch_ingest: String::new(),
            youtube_ingest: String::new(),
            vod_audio: false,
            vod_audio_inject_eb: false,
            stream_format: "horizontal".into(),
            audio_track: "auto".into(),
            key_platform: String::new(),
        });
        assert!(
            s.validate().iter().any(|e| e.contains("Kick Server URL")),
            "kick with no server URL must report a clear error: {:?}",
            s.validate()
        );
    }

    /// A switched-off, half-filled destination must not block saving other
    /// settings (turning on crash protection failed on one); switching it
    /// on still needs its fields.
    #[test]
    fn a_disabled_incomplete_destination_does_not_block_saving() {
        let mut s = Settings::defaults();
        s.destinations.push(Destination {
            id: "k".into(),
            name: "test3".into(),
            enabled: false,
            platform: "kick".into(),
            stream_key: String::new(),
            custom_egress_url: String::new(),
            twitch_ingest: String::new(),
            youtube_ingest: String::new(),
            vod_audio: false,
            vod_audio_inject_eb: false,
            stream_format: "horizontal".into(),
            audio_track: "auto".into(),
            key_platform: String::new(),
        });
        assert!(s.validate().is_empty(), "{:?}", s.validate());
        s.destinations[0].enabled = true;
        assert!(s.validate().iter().any(|e| e.contains("Kick Server URL")));
    }

    #[test]
    fn destination_well_formed_requires_app_and_key() {
        let bad = Destination {
            id: "x".into(),
            name: "B".into(),
            enabled: true,
            platform: "custom".into(),
            stream_key: String::new(),
            // No app segment - just a bare host. Not a valid RTMP URL.
            custom_egress_url: "rtmp://my.server".into(),
            twitch_ingest: String::new(),
            youtube_ingest: String::new(),
            vod_audio: false,
            vod_audio_inject_eb: false,
            stream_format: "horizontal".into(),
            audio_track: "auto".into(),
            key_platform: String::new(),
        };
        assert!(!bad.is_well_formed());
        let no_key = Destination {
            custom_egress_url: "rtmp://my.server/app".into(),
            ..bad.clone()
        };
        assert!(!no_key.is_well_formed(), "an app with no key");
        let whole = Destination {
            custom_egress_url: "rtmp://my.server/app/key".into(),
            ..bad
        };
        assert!(whole.is_well_formed());
    }

    #[test]
    fn behavior_defaults_omitted_from_save_to_keep_config_lean() {
        // The save writer skips default values for the behaviour keys
        // so a fresh install's config file stays clean. Verify by
        // saving a defaults() snapshot and grepping the file.
        let scratch = crate::test_support::TestDir::new("ic-test-behavior-defaults");
        let path = scratch.join("settings.ini");

        let mut s = Settings::defaults();
        s.destinations.push(Destination {
            id: "test".into(),
            name: "Test".into(),
            enabled: true,
            platform: "twitch".into(),
            stream_key: "test".into(),
            custom_egress_url: String::new(),
            twitch_ingest: String::new(),
            youtube_ingest: String::new(),
            vod_audio: false,
            vod_audio_inject_eb: false,
            stream_format: "horizontal".into(),
            audio_track: "auto".into(),
            key_platform: String::new(),
        });
        s.save(&path).expect("save");

        let text = std::fs::read_to_string(&path).expect("read");
        assert!(
            !text.contains("auto_arm_on_connect"),
            "default off must not be written"
        );
        assert!(
            !text.contains("auto_activate_when_ready"),
            "default off must not be written"
        );
        assert!(
            !text.contains("auto_arm_delay_ms"),
            "default 15000 must not be written"
        );
    }

    #[test]
    fn behavior_sanitize_clamps_and_fills_zero() {
        // sanitize_load() runs after load(); it should clamp the
        // delay to MAX_DELAY_MS and replace a zero (e.g. from a hand-edited
        // legacy config or downgrade roundtrip) with the 15 s default
        // so auto-arm never tries to arm at 0 s (= disarm, confusing).
        let mut s = Settings::defaults();

        s.auto_arm_delay_ms = 0;
        s.sanitize_load();
        assert_eq!(
            s.auto_arm_delay_ms, 15_000,
            "zero must fall back to 15 s default"
        );

        s.auto_arm_delay_ms = 9_999_999;
        s.sanitize_load();
        assert_eq!(
            s.auto_arm_delay_ms, MAX_DELAY_MS,
            "above ceiling must clamp to 1 hour"
        );
    }

    #[test]
    fn save_replaces_existing_file_and_leaves_no_tmp_sibling() {
        // Atomic save invariant: after a successful save() the canonical
        // file holds the new contents AND no `.tmp` sibling is left on
        // disk. The latter is the visible sign of a successful rename
        // (vs. a hypothetical fallback path that wrote in place).
        let scratch = crate::test_support::TestDir::new("ic-test-atomic-save");
        let path = scratch.join("settings.ini");

        // First save: file didn't exist beforehand.
        let mut a = Settings::defaults();
        a.web_port = 9001;
        a.save(&path).expect("first save");
        let on_disk_a = std::fs::read_to_string(&path).expect("read after first save");
        assert!(on_disk_a.contains("web_port=9001"));

        // Second save over the same path with different contents.
        // After the atomic rename, the canonical file must reflect
        // the SECOND save, not the first.
        let mut b = Settings::defaults();
        b.web_port = 9002;
        b.save(&path).expect("second save");
        let on_disk_b = std::fs::read_to_string(&path).expect("read after second save");
        assert!(on_disk_b.contains("web_port=9002"));
        assert!(
            !on_disk_b.contains("web_port=9001"),
            "second save did not replace the first - file still mentions :9001"
        );

        // The .tmp sibling that save() writes to internally must be
        // renamed-away, never left on disk after a successful save.
        let tmp = {
            let mut name = path.file_name().unwrap().to_os_string();
            name.push(".tmp");
            path.with_file_name(name)
        };
        assert!(
            !tmp.exists(),
            "save() left a stale {} on disk",
            tmp.display()
        );
    }

    /// The actual atomicity guarantee: when the write cannot complete, the
    /// config on disk is the old one, byte for byte. A directory squatting
    /// on the `.tmp` name makes the temp write fail the way a full disk or
    /// an antivirus lock would. A save that wrote in place (truncate, then
    /// write) would already have destroyed the original at that point.
    #[test]
    fn a_failed_save_leaves_the_existing_file_untouched() {
        let (_scratch, path) = scratch_config("atomic");
        let mut s = Settings::defaults();
        s.web_port = 9001;
        s.save(&path).expect("first save");
        let before = std::fs::read(&path).unwrap();

        let mut tmp_name = path.file_name().unwrap().to_os_string();
        tmp_name.push(".tmp");
        std::fs::create_dir(path.with_file_name(tmp_name)).unwrap();
        s.web_port = 9002;
        let result = s.save(&path);

        let after = std::fs::read(&path).unwrap();
        assert!(result.is_err(), "the blocked temp write must surface");
        assert_eq!(after, before, "the original config must be untouched");
    }

    #[test]
    fn missing_config_file_falls_back_to_defaults() {
        // The cold-start case: nothing to read yet. Defaults, written out
        // at once so the user can find the file, and normal saving after.
        let (_scratch, path) = scratch_config("missing");
        let startup = Settings::load_for_startup(&path).expect("fresh install");
        let written = path.exists();
        let s = startup.settings;
        assert_eq!(s.ingest_port, 1935);
        assert_eq!(s.web_port, 7799);
        assert!(!s.configured);
        assert!(startup.may_save && startup.notice.is_none());
        assert!(written, "a fresh install writes its config file");
    }

    #[cfg(windows)]
    #[test]
    fn secrets_are_sealed_on_disk_and_read_back() {
        let (_scratch, path) = scratch_config("sealed");
        let mut s = Settings::defaults();
        s.destinations = vec![test_destination("a", "twitch", "live_SECRET_KEY_1")];
        s.ingest_key = "INGEST_SECRET_2".into();
        s.dock_token = "d0c5ec3e7d0c5ec3".into();
        s.phone.topic = "TOPIC_SECRET_4".into();
        s.save(&path).expect("save");
        let text = fs::read_to_string(&path).unwrap();
        for plain in [
            "SECRET_KEY_1",
            "INGEST_SECRET_2",
            "d0c5ec3e7d0c5ec3",
            "TOPIC_SECRET_4",
        ] {
            assert!(!text.contains(plain), "{plain} written in the clear");
        }
        assert!(text.contains("destination.0.stream_key=dpapi:"));
        let back = Settings::load(&path).expect("load");
        assert_eq!(back.destinations[0].stream_key, "live_SECRET_KEY_1");
        assert_eq!(back.ingest_key, "INGEST_SECRET_2");
        assert_eq!(back.dock_token, "d0c5ec3e7d0c5ec3");
        assert_eq!(back.phone.topic, "TOPIC_SECRET_4");
    }

    #[test]
    fn keys_sealed_elsewhere_start_with_a_notice_and_a_copy() {
        // A file from another PC: its sealed key can't be opened here.
        let (_scratch, path) = scratch_config("foreign");
        fs::write(
            &path,
            "configured=true\ndestination.0.id=a\ndestination.0.platform=twitch\n\
             destination.0.enabled=true\ndestination.0.stream_key=dpapi:AAAA\n",
        )
        .unwrap();
        let startup = Settings::load_for_startup(&path).expect("load");
        assert!(startup.may_save);
        assert_eq!(startup.settings.destinations[0].stream_key, "");
        let notice = startup.notice.expect("the user is told");
        assert!(notice.contains("another PC"), "{notice}");
        let copy = path.with_file_name("instantclone.cfg.sealed");
        assert!(fs::read_to_string(copy).unwrap().contains("dpapi:AAAA"));
    }

    #[test]
    fn plain_keys_from_older_versions_still_load() {
        let (_scratch, path) = scratch_config("plain");
        fs::write(
            &path,
            "destination.0.id=a\ndestination.0.stream_key=live_plain\n",
        )
        .unwrap();
        let startup = Settings::load_for_startup(&path).expect("load");
        assert!(startup.notice.is_none());
        assert_eq!(startup.settings.destinations[0].stream_key, "live_plain");
    }

    /// Stand-in for a file another process holds open: every read fails
    /// with something other than NotFound.
    fn locked_read(_: &Path) -> io::Result<Settings> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }

    /// The data-loss path: a config that exists but cannot be read must
    /// never be replaced by defaults at startup. Its bytes are copied
    /// aside first, the original is left alone, and startup is told not
    /// to save. Before this, a single failed read meant every destination
    /// and stream key was overwritten with defaults on launch.
    #[test]
    fn an_unreadable_config_is_copied_aside_and_not_overwritten() {
        let (_scratch, path) = scratch_config("locked");
        let original = b"configured=true\ndestination.0.stream_key=live_abc\n".to_vec();
        std::fs::write(&path, &original).unwrap();
        let earlier_copy = path.with_file_name("instantclone.cfg.unreadable");
        std::fs::write(&earlier_copy, b"an older copy").unwrap();

        let startup = Settings::load_for_startup_with(&path, locked_read).expect("copy made");

        let on_disk = std::fs::read(&path).unwrap();
        let first_copy = std::fs::read(&earlier_copy).unwrap();
        let new_copy = std::fs::read(path.with_file_name("instantclone.cfg.unreadable.2"));
        assert_eq!(on_disk, original, "the original must be untouched");
        assert_eq!(
            first_copy, b"an older copy",
            "an earlier copy is not clobbered"
        );
        assert_eq!(new_copy.expect("a second copy"), original);
        assert!(!startup.may_save, "startup must not save defaults over it");
        assert!(!startup.settings.configured, "runs on defaults meanwhile");
        assert!(startup.notice.is_some(), "and the user is told why");
    }

    /// No copy, no start: if the file cannot even be copied, running on
    /// defaults would let the first settings change destroy the only copy.
    #[test]
    fn an_unreadable_config_that_cannot_be_copied_stops_startup() {
        // A directory at the config path reads and copies as an error on
        // every OS, without needing a real lock.
        let (_scratch, path) = scratch_config("dir");
        std::fs::create_dir(&path).unwrap();
        let result = Settings::load_for_startup_with(&path, locked_read);
        let still_there = path.is_dir();
        assert!(result.is_err());
        assert!(still_there);
    }

    /// A lock that clears during the retry window loads normally, with no
    /// copy and no notice: a brief antivirus scan is not worth a dialog.
    #[test]
    fn a_briefly_locked_config_loads_after_a_retry() {
        let (_scratch, path) = scratch_config("brief");
        std::fs::write(&path, "configured=true\nweb_port=9124\n").unwrap();
        let reads = std::cell::Cell::new(0);
        let flaky = |p: &Path| {
            reads.set(reads.get() + 1);
            if reads.get() == 1 {
                locked_read(p)
            } else {
                Settings::load(p)
            }
        };
        let startup = Settings::load_for_startup_with(&path, flaky).expect("load");
        let copied = path.with_file_name("instantclone.cfg.unreadable").exists();
        assert_eq!(startup.settings.web_port, 9124);
        assert!(startup.may_save && startup.notice.is_none());
        assert!(!copied);
    }

    #[test]
    fn parse_hotkey_accepts_modifier_plus_key_and_canonicalizes() {
        // Order-independent, case-insensitive, alias-aware; canonical form
        // is a fixed modifier order so the same combo always renders alike.
        assert_eq!(
            canonicalize_hotkey("CONTROL + SHIFT + f8").as_deref(),
            Some("Ctrl+Shift+F8")
        );
        assert_eq!(canonicalize_hotkey("super+1").as_deref(), Some("Win+1"));
        let (mods, vk) = parse_hotkey("Ctrl+Alt+D").expect("valid");
        assert_eq!(mods, HK_MOD_CONTROL | HK_MOD_ALT);
        assert_eq!(vk, b'D' as u32);
        // Named keys (nav / numpad cluster) round-trip case-insensitively.
        assert_eq!(
            canonicalize_hotkey("ctrl+numpad5").as_deref(),
            Some("Ctrl+Numpad5")
        );
        assert_eq!(canonicalize_hotkey("alt+LEFT").as_deref(), Some("Alt+Left"));
        assert_eq!(
            canonicalize_hotkey("ctrl+pageup").as_deref(),
            Some("Ctrl+PageUp")
        );
        assert_eq!(
            canonicalize_hotkey("shift+numadd").as_deref(),
            Some("Shift+NumAdd")
        );
        assert_eq!(parse_hotkey("Ctrl+Home").expect("valid").1, 0x24);
    }

    /// `ACTIONS` is what the tray derives its RegisterHotKey ids from and
    /// what both `unbind_elsewhere` walks, so it has to stay in step with
    /// the two structs. A reorder here without one there would file a
    /// binding under one action and run another.
    #[test]
    fn action_list_matches_both_binding_tables() {
        let names: Vec<&str> = Hotkeys::default()
            .entries()
            .iter()
            .map(|(a, _)| *a)
            .collect();
        assert_eq!(names, ACTIONS.to_vec());
        let midi: Vec<&str> = MidiBindings::default()
            .entries()
            .iter()
            .map(|(a, _)| *a)
            .collect();
        assert_eq!(midi, ACTIONS.to_vec());
    }

    /// One control drives one action. Two actions on the same combo cannot
    /// both work (RegisterHotKey refuses the second), and two on the same
    /// MIDI signature cannot either (matching is first-hit), so binding one
    /// that is already taken moves it rather than leaving a dead entry the
    /// dashboard still shows as bound.
    #[test]
    fn binding_a_taken_control_moves_it_off_the_other_action() {
        let mut h = Hotkeys::default();
        h.set("toggle", "ctrl+alt+d");
        h.set("cut", "Ctrl+Alt+D");
        assert_eq!(h.cut, "Ctrl+Alt+D");
        assert!(h.toggle.is_empty(), "the combo moved to cut");

        let mut m = MidiBindings::default();
        m.set("toggle", "note:1:36");
        m.set("cut", "note:1:36");
        assert_eq!(m.cut, "note:1:36");
        assert!(m.toggle.is_empty(), "the pad moved to cut");
        assert_eq!(m.action_for("note:1:36"), Some("cut"));

        // Clearing one action must not touch the others, which are also
        // "empty" and would otherwise all match.
        let mut keep = Hotkeys::default();
        keep.set("toggle", "ctrl+alt+d");
        keep.set("cut", "ctrl+alt+c");
        keep.set("arm", "");
        assert_eq!(keep.toggle, "Ctrl+Alt+D");
        assert_eq!(keep.cut, "Ctrl+Alt+C");
    }

    /// The selected device name and the device name inside a signature are
    /// the same string from the same driver, so they have to survive the
    /// same abuse. The signature path caps and strips it; the selector must
    /// not be the one place an unbounded driver string reaches the file.
    #[test]
    fn the_selected_device_name_is_bounded_like_a_signature() {
        let mut s = Settings::defaults();
        s.apply_field("midi_device", &"y".repeat(500));
        assert!(
            s.midi_device.len() <= MIDI_DEVICE_NAME_MAX,
            "selector kept {} chars",
            s.midi_device.len()
        );

        s.apply_field("midi_device", "Deck\nA\tB");
        assert!(
            !s.midi_device.chars().any(|c| c.is_control()),
            "control characters reached the selector: {:?}",
            s.midi_device
        );
    }

    /// Every path that handles a device name has to produce the same string
    /// for the same driver: the list the dashboard shows, the value the user
    /// picks, the name an opened device is matched against, and the suffix a
    /// signature carries. A name that survives one and not another makes a
    /// device selectable but unmatchable, which looks like MIDI silently
    /// not working.
    #[test]
    fn a_device_name_means_the_same_thing_everywhere() {
        for raw in ["Launchpad MK2", "Deck@A", "Pad\u{7}One", "  spaced  "] {
            let listed = sanitize_device_name(raw);
            // Picking the listed name back out of the dashboard.
            let mut s = Settings::defaults();
            s.apply_field("midi_device", &listed);
            assert_eq!(s.midi_device, listed, "selecting {raw:?} changed it");

            // And binding a control on that device.
            let sig = canonicalize_midi(&format!("note:1:36@{listed}")).expect("a valid signature");
            let mut m = MidiBindings::default();
            m.set("arm", &sig);
            assert_eq!(
                m.action_for(&format!("note:1:36@{listed}")),
                Some("arm"),
                "a press on {raw:?} did not match its own binding"
            );
        }
    }

    /// The config file is newline-delimited and is parsed back as privileged
    /// state, so every free-text field written into it has to be flattened.
    /// A newline in one would inject whole settings lines of its own.
    #[test]
    fn no_destination_field_can_inject_a_config_line() {
        let mut s = Settings::defaults();
        let d = Destination {
            id: "d1".into(),
            name: "Main\nweb_bind_all=true".into(),
            enabled: true,
            platform: "twitch".into(),
            stream_key: "k\nauth_enabled=true".into(),
            custom_egress_url: String::new(),
            twitch_ingest: "fra\ndashboard_password_hash=pbkdf2-sha256$1$00$deadbeef".into(),
            youtube_ingest: "backup\nweb_port=9999".into(),
            vod_audio: false,
            vod_audio_inject_eb: false,
            stream_format: String::new(),
            audio_track: "auto".into(),
            key_platform: String::new(),
        };
        s.destinations = vec![d];

        let scratch = crate::test_support::TestDir::new("ic-inject");
        let path = scratch.join("settings.conf");
        s.save(&path).expect("save");
        let written = std::fs::read_to_string(&path).expect("read back");

        for injected in [
            "dashboard_password_hash=",
            "web_bind_all=true",
            "auth_enabled=true",
            "web_port=9999",
        ] {
            assert!(
                !written
                    .lines()
                    .any(|l| l.trim_start().starts_with(injected)),
                "a destination field injected `{injected}` as its own line:\n{written}"
            );
        }

        // And nothing it injected survives a reload as a real setting.
        let back = Settings::load(&path).expect("load");
        assert!(back.dashboard_password_hash.is_empty());
        assert!(!back.web_bind_all);
        assert_eq!(back.web_port, s.web_port);
    }

    /// Config files get hand-edited and half-written. Loading one must not
    /// panic, and must not let a broken line take a good setting with it.
    #[test]
    fn a_damaged_config_file_still_loads() {
        let scratch = crate::test_support::TestDir::new("ic-edge-cfg");
        let path = scratch.join("settings.conf");
        std::fs::write(
            &path,
            "\n\
             = no key\n\
             no equals sign at all\n\
             unknown_setting=1\n\
             ingest_port=not-a-number\n\
             web_port=8080\n\
             buffer_mb=\n\
             hotkey.toggle=Ctrl+Alt+D\n\
             hotkey.nonsense=Ctrl+Alt+E\n\
             midi.toggle=note:1:200\n\
             armed_delay_ms=99999999999999999999\n\
             target_delay_ms=99999999\n\
             a truncated final line",
        )
        .expect("write");

        let s = Settings::load(&path).expect("load");
        assert_eq!(s.web_port, 8080, "a good line after bad ones still loads");
        assert_eq!(s.hotkeys.toggle, "Ctrl+Alt+D", "and so does a good binding");
        assert!(
            s.midi.toggle.is_empty(),
            "an out-of-range signature is dropped, not stored"
        );
        assert_eq!(
            s.target_delay_ms, MAX_DELAY_MS,
            "a delay past the top is clamped to it"
        );
        assert_eq!(
            s.armed_delay_ms,
            Settings::defaults().armed_delay_ms,
            "a number too big to read is ignored"
        );
    }

    /// A stream key, webhook token or egress URL is user-supplied text that
    /// only has to satisfy a scheme check, so a multi-byte character can sit
    /// anywhere in it. Redaction used to slice at byte offsets: under
    /// `panic = "abort"` that ends the process mid-stream, and then again on
    /// every dashboard load, because the value is already on disk.
    #[test]
    fn redaction_survives_non_ascii_secrets() {
        // The exact shape that aborted the process.
        let jp = "rtmp://h/app/日本語テストテスト";
        let out = redact_key(jp);
        assert!(out.starts_with("rtmp://h/app/"), "{out}");
        assert!(out.contains('…'), "{out}");
        assert!(
            !out.contains("語テストテス"),
            "the middle must be hidden: {out}"
        );

        // Emoji are 4 bytes each, and combining marks push char != grapheme.
        assert!(redact_key("rtmp://h/app/🎥🎥🎥🎥🎥🎥🎥🎥🎥🎥🎥🎥🎥").contains('…'));
        // Both sides of the 16-CHARACTER threshold. The short one is the
        // sharper case: byte-length said 45 and sliced; char-length says 15
        // and leaves it alone.
        let short_token = "https://discord.com/api/webhooks/1/日本語テストテストテストテスト";
        assert_eq!(
            redact_webhook(short_token),
            short_token,
            "15 chars, untouched"
        );
        let long_token =
            "https://discord.com/api/webhooks/1/日本語テストテストテストテストテストテスト";
        assert!(redact_webhook(long_token).contains('…'), "21 chars, elided");

        // Short, non-empty, non-ASCII: the other branch that byte-sliced.
        let short = redact_key("rtmp://h/app/日本");
        assert!(short.ends_with('…'), "{short}");

        // Nothing after the slash, and no slash at all, stay unchanged.
        assert_eq!(redact_key("rtmp://h/app/"), "rtmp://h/app/");
        assert_eq!(redact_key("no-slashes-here"), "no-slashes-here");

        // ASCII behaviour is unchanged.
        assert_eq!(
            redact_key("rtmp://h/app/live_123456789_abcdefgh"),
            "rtmp://h/app/live…efgh"
        );
        assert_eq!(redact_key("rtmp://h/app/short"), "rtmp://h/app/shor…");
    }

    /// Signatures arrive from a driver string and from hand-edited config
    /// files, so the parser is a trust boundary, not a formality.
    #[test]
    fn midi_signature_parsing_rejects_the_awkward_shapes() {
        // Structurally short or empty.
        assert!(canonicalize_midi("").is_none());
        assert!(canonicalize_midi("note").is_none());
        assert!(canonicalize_midi("note:1").is_none());
        assert!(canonicalize_midi(":::").is_none());
        // Out of range on either field.
        assert!(canonicalize_midi("note:0:36").is_none(), "channel is 1-16");
        assert!(canonicalize_midi("note:17:36").is_none());
        assert!(canonicalize_midi("note:1:128").is_none(), "data is 0-127");
        // Not numbers at all, including ones that would overflow a parse.
        assert!(canonicalize_midi("note:one:36").is_none());
        assert!(canonicalize_midi("note:-1:36").is_none());
        assert!(canonicalize_midi("note:99999999999999999999:36").is_none());
        // Unknown kind.
        assert!(canonicalize_midi("pitch:1:36").is_none());
        // The boundaries themselves are valid.
        assert_eq!(canonicalize_midi("note:1:0").as_deref(), Some("note:1:0"));
        assert_eq!(canonicalize_midi("cc:16:127").as_deref(), Some("cc:16:127"));
        // A device marker with nothing after it is the no-device form.
        assert_eq!(
            canonicalize_midi("note:1:36@").as_deref(),
            Some("note:1:36")
        );
        assert_eq!(
            canonicalize_midi("note:1:36@   ").as_deref(),
            Some("note:1:36")
        );
        // An overlong driver name is truncated, not rejected, so a working
        // controller never becomes unbindable because of its name.
        let long = format!("note:1:36@{}", "x".repeat(300));
        let out = canonicalize_midi(&long).expect("still a valid signature");
        assert!(out.len() < 120, "device name is capped: {}", out.len());
        assert!(out.starts_with("note:1:36@x"));
    }

    /// Combos are typed by users and hand-edited in the config file.
    #[test]
    fn hotkey_parsing_rejects_the_awkward_shapes() {
        let refused = [
            // A modifier is mandatory: that requirement is the misclick guard.
            ("D", "a bare key"),
            ("F8", "a bare function key"),
            ("Ctrl", "a modifier alone"),
            ("Ctrl+Alt", "modifiers with no main key"),
            ("", "nothing"),
            ("+++", "only separators"),
            ("Ctrl+NotAKey", "an unknown key name"),
            ("Ctrl+Q1", "an unknown key token"),
            ("Ctrl+F25", "an F-key out of range"),
            // Two main keys is a chord RegisterHotKey cannot express.
            ("Ctrl+A+B", "two main keys"),
        ];
        for (combo, why) in refused {
            assert!(
                parse_hotkey(combo).is_none(),
                "{why} must be refused: {combo:?}"
            );
            assert!(canonicalize_hotkey(combo).is_none(), "{why}: {combo:?}");
        }
        // Order, case, repeats and stray whitespace all land on the one
        // canonical spelling. Compared against the literal, so a parser
        // that refused both sides cannot pass as None == None.
        for combo in [
            "Ctrl+Alt+D",
            "alt+CTRL+d",
            "Ctrl+Ctrl+Alt+D",
            " Ctrl + Alt + D ",
        ] {
            assert_eq!(
                canonicalize_hotkey(combo).as_deref(),
                Some("Ctrl+Alt+D"),
                "{combo:?}"
            );
        }
    }

    #[test]
    fn hotkeys_round_trip_through_save_and_load() {
        let scratch = crate::test_support::TestDir::new("ic-test-hotkeys-roundtrip");
        let path = scratch.join("settings.ini");

        let mut s = Settings::defaults();
        // A lowercase, out-of-order input must be stored canonicalized.
        s.hotkeys.set("toggle", "alt+ctrl+d");
        s.hotkeys.set("cut", "ctrl+shift+f8");
        // A malformed binding must be dropped, not persisted.
        s.hotkeys.set("arm", "just-nonsense");
        s.destinations.push(Destination {
            id: "test".into(),
            name: "Test".into(),
            enabled: true,
            platform: "twitch".into(),
            stream_key: "test".into(),
            custom_egress_url: String::new(),
            twitch_ingest: String::new(),
            youtube_ingest: String::new(),
            vod_audio: false,
            vod_audio_inject_eb: false,
            stream_format: "horizontal".into(),
            audio_track: "auto".into(),
            key_platform: String::new(),
        });
        s.save(&path).expect("save");

        let loaded = Settings::load(&path).expect("load");
        assert_eq!(loaded.hotkeys.toggle, "Ctrl+Alt+D");
        assert_eq!(loaded.hotkeys.cut, "Ctrl+Shift+F8");
        assert!(
            loaded.hotkeys.arm.is_empty(),
            "malformed binding must not persist"
        );
        assert!(loaded.hotkeys.activate.is_empty(), "unbound stays unbound");

        // A defaults() config must not write any hotkey line.
        let bare = scratch.join("bare.ini");
        let mut d = Settings::defaults();
        d.destinations = loaded.destinations;
        d.save(&bare).expect("save bare");
        let text = std::fs::read_to_string(&bare).expect("read bare");
        assert!(
            !text.contains("hotkey."),
            "unbound hotkeys must stay out of the config file"
        );
    }

    /// Note 36 on channel 1 is pad 1 on half the controllers ever made, so
    /// the device is what makes two decks two decks. A signature without one
    /// still matches anything, which is the hand-written / any-device form.
    #[test]
    fn midi_signatures_carry_their_device() {
        assert_eq!(
            canonicalize_midi("NOTE:1:36@Launchpad MK2").as_deref(),
            Some("note:1:36@Launchpad MK2")
        );
        assert_eq!(
            canonicalize_midi(" cc : 2 : 20 @ Deck B ").as_deref(),
            Some("cc:2:20@Deck B")
        );
        // Control characters and a second @ cannot ride in from a driver
        // string into a one-line config file.
        assert_eq!(
            canonicalize_midi(
                "note:1:36@Bad
Name@x"
            )
            .as_deref(),
            Some("note:1:36@BadNamex")
        );
        assert!(
            canonicalize_midi("note:1:200@Deck").is_none(),
            "range still checked"
        );

        // Two decks, same pad, different actions.
        let mut m = MidiBindings::default();
        m.set("arm", "note:1:36@Deck A");
        m.set("cut", "note:1:36@Deck B");
        assert_eq!(m.action_for("note:1:36@Deck A"), Some("arm"));
        assert_eq!(m.action_for("note:1:36@Deck B"), Some("cut"));
        assert_eq!(
            m.action_for("note:1:36@Deck C"),
            None,
            "a third deck is not either"
        );

        // A binding with no device is the any-device form.
        let mut any = MidiBindings::default();
        any.set("toggle", "note:1:36");
        assert_eq!(any.action_for("note:1:36@Anything"), Some("toggle"));
        assert_eq!(any.action_for("note:1:36"), Some("toggle"));
        assert_eq!(any.action_for("note:1:37@Anything"), None);
    }

    #[test]
    fn midi_bindings_keep_only_valid_signatures_and_route_them() {
        assert_eq!(
            canonicalize_midi(" cc : 10 : 20 ").as_deref(),
            Some("cc:10:20")
        );
        assert!(canonicalize_midi("note:1:1:1").is_none(), "trailing junk");

        let mut m = MidiBindings::default();
        m.set("toggle", "note:1:36");
        m.set("cut", "bad-signature");
        assert_eq!(m.toggle, "note:1:36");
        assert!(m.cut.is_empty(), "malformed signature must not persist");
        assert_eq!(m.action_for("note:1:36"), Some("toggle"));
        assert_eq!(m.action_for("note:1:99"), None);
        // An empty signature must never match an unbound action.
        assert_eq!(m.action_for(""), None);
    }

    /// A unique scratch config path, so parallel tests never share a file and
    /// none can reach the user's real settings. Keep the folder guard alive:
    /// dropping it removes the folder.
    fn scratch_config(tag: &str) -> (crate::test_support::TestDir, PathBuf) {
        let dir = crate::test_support::TestDir::new(&format!("cfg-{tag}"));
        let path = dir.join("instantclone.cfg");
        (dir, path)
    }

    fn test_destination(id: &str, platform: &str, key: &str) -> Destination {
        Destination {
            id: id.into(),
            name: id.into(),
            enabled: true,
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
        }
    }

    /// A key goes to its own platform or nowhere, whichever way there.
    #[test]
    fn a_key_never_follows_a_destination_to_another_platform() {
        let key_after = |moves: &[(&str, &str)]| {
            let mut d = test_destination("d", "twitch", "twitch-key");
            for (platform, key) in moves {
                d.move_to(platform.to_string(), String::new(), key.to_string());
            }
            d.stream_key
        };
        assert_eq!(key_after(&[("twitch", "")]), "twitch-key");
        assert_eq!(key_after(&[("twitch", "new")]), "new");
        assert_eq!(key_after(&[("kick", "")]), "");
        assert_eq!(key_after(&[("custom", "")]), "");
        assert_eq!(key_after(&[("kick", "kick-key")]), "kick-key");
        // Through a test: back to its own platform only.
        assert_eq!(key_after(&[("sink", ""), ("twitch", "")]), "twitch-key");
        let saved_twice = [("sink", ""), ("sink", ""), ("twitch", "")];
        assert_eq!(key_after(&saved_twice), "twitch-key");
        assert_eq!(key_after(&[("sink", ""), ("kick", "")]), "");
        let there_and_on = [("sink", ""), ("twitch", ""), ("kick", "")];
        assert_eq!(key_after(&there_and_on), "");
    }

    /// Each server typed in by hand is its own: a key given for one never
    /// goes to another, and correcting the rest of the address keeps it.
    #[test]
    fn a_key_never_follows_a_destination_to_another_server() {
        let key_after = |moves: &[(&str, &str)]| {
            let mut d = test_destination("d", "custom", "key");
            d.custom_egress_url = "rtmp://a.example/app".into();
            for (platform, server) in moves {
                d.move_to(platform.to_string(), server.to_string(), String::new());
            }
            d.stream_key
        };
        assert_eq!(key_after(&[("custom", "rtmp://b.example/app")]), "");
        assert_eq!(key_after(&[("custom", "")]), "");
        assert_eq!(key_after(&[("custom", "rtmp://a.example/live")]), "key");
        assert_eq!(key_after(&[("custom", "RTMPS://A.example:443/app")]), "key");
        // Through a test, whatever address the form sends along with it.
        let back = |server| [("sink", "rtmp://b.example/app"), ("custom", server)];
        assert_eq!(key_after(&back("rtmp://a.example/app")), "key");
        assert_eq!(key_after(&back("rtmp://b.example/app")), "");
        // A key saved before its server was known has no other server.
        let mut kick = test_destination("k", "kick", "key");
        kick.move_to("kick".into(), "rtmps://x.example".into(), String::new());
        assert_eq!(kick.stream_key, "key");
    }

    /// A `Settings` with EVERY field away from its default, built as a
    /// struct literal with no `..Default` so adding a field to `Settings`,
    /// `Destination`, `DelayProfile`, `Hotkeys` or `MidiBindings` does not
    /// compile until it is given a non-default value here. That is the
    /// point: the round-trip test below then fails until `save` writes the
    /// new field and `apply_field` reads it back.
    ///
    /// The legacy `platform`/`stream_key`/`custom_egress_url` fields mirror
    /// `destinations[0]`, as `save` writes them.
    fn every_field_non_default() -> Settings {
        let first = Destination {
            id: "d-main".into(),
            name: "Main custom".into(),
            enabled: false,
            platform: "custom".into(),
            stream_key: "key-one".into(),
            custom_egress_url: "rtmps://ingest.example.com/app".into(),
            twitch_ingest: "euc10".into(),
            youtube_ingest: "backup".into(),
            vod_audio: true,
            vod_audio_inject_eb: true,
            stream_format: "vertical".into(),
            audio_track: "2".into(),
            key_platform: "twitch".into(),
        };
        let second = Destination {
            id: "d-yt".into(),
            name: "YouTube".into(),
            enabled: true,
            platform: "youtube".into(),
            stream_key: "key-two".into(),
            custom_egress_url: String::new(),
            twitch_ingest: String::new(),
            youtube_ingest: String::new(),
            vod_audio: false,
            vod_audio_inject_eb: false,
            stream_format: "horizontal".into(),
            audio_track: "both".into(),
            key_platform: String::new(),
        };
        Settings {
            ingest_port: 1940,
            ingest_bind_all: true,
            ingest_key: "ingest-secret".into(),
            platform: first.platform.clone(),
            stream_key: first.stream_key.clone(),
            custom_egress_url: first.custom_egress_url.clone(),
            web_port: 7810,
            web_bind_all: true,
            dashboard_password_hash: "pbkdf2$1000$c2FsdA$aGFzaA".into(),
            dock_token: "0123abcd".into(),
            buffer_mb: 777,
            buffer_path: PathBuf::from("D:/buffers/ic.buf"),
            target_delay_ms: 45_000,
            armed_delay_ms: 60_000,
            configured: true,
            profiles: vec![
                DelayProfile {
                    name: "Scrim".into(),
                    delay_ms: 20_000,
                },
                DelayProfile {
                    name: "Finals".into(),
                    delay_ms: 180_000,
                },
            ],
            destinations: vec![first, second],
            // Migrated away on load (see `migrate_discord_webhook`), so a
            // round-trip only holds for the empty value.
            discord_webhook_url: String::new(),
            overlays_dir: PathBuf::from("D:/overlays"),
            tracing_enabled: true,
            auto_arm_on_connect: true,
            auto_activate_when_ready: true,
            auto_arm_delay_ms: 25_000,
            last_delay_ms: 40_000,
            update_check_enabled: false,
            open_dashboard_on_launch: false,
            ui_language: "es".into(),
            streamlabs_connect: true,
            update_tray_notify: false,
            tray_color: 3,
            update_notified: "0.1.17".into(),
            last_seen_version: "0.1.16".into(),
            last_seen_commit: "5493bf1".into(),
            overlays_seeded: true,
            // A layout value holding its own `=`: the line parser must split
            // on the first `=` only.
            docks: BTreeMap::from([
                ("main".to_string(), r#"{"w":["delay","cut"]}"#.to_string()),
                (
                    "gaming".to_string(),
                    r#"{"preset":"delay","eq":"a=b"}"#.to_string(),
                ),
            ]),
            hotkeys: Hotkeys {
                toggle: "Ctrl+Alt+D".into(),
                arm: "Ctrl+Alt+A".into(),
                activate: "Ctrl+Shift+F9".into(),
                cut: "Alt+Win+C".into(),
                cut_after: "Ctrl+PageUp".into(),
                end_hold: "Ctrl+Alt+E".into(),
            },
            midi: MidiBindings {
                toggle: "note:1:36".into(),
                arm: "note:2:37".into(),
                activate: "cc:1:20".into(),
                cut: "cc:16:21".into(),
                cut_after: "note:1:38".into(),
                end_hold: "note:3:40".into(),
            },
            midi_device: "Launchpad Mini".into(),
            crash_protection: crate::crash_protection::CrashProtection {
                enabled: true,
                hold_secs: 120,
                theme: crate::crash_protection::SlateTheme::Orbit,
                accent: crate::slate::Rgb {
                    r: 250,
                    g: 60,
                    b: 90,
                },
                background: Some(crate::slate::Rgb {
                    r: 10,
                    g: 20,
                    b: 30,
                }),
                headline: "Back in a sec".into(),
                subline: "OBS is restarting".into(),
                every_disconnect: true,
            },
            delay_transition: crate::delay_transition::DelayTransition {
                enabled: true,
                theme: crate::crash_protection::SlateTheme::Halftone,
                accent: crate::slate::Rgb::new(0x7e, 0xe0, 0x6b),
                background: Some(crate::slate::Rgb::new(0x10, 0x10, 0x10)),
                headline: "Hold tight".into(),
                subline: "Delay incoming".into(),
                catch_up: true,
                catch_up_headline: "Skipping ahead".into(),
                catch_up_subline: "Down to {delay}".into(),
            },
            integrations: vec![
                crate::integrations::presets::build("crash_alert", "alerts1".into(), "mods")
                    .unwrap(),
                crate::integrations::presets::build("mod_controls", "mods2".into(), "").unwrap(),
            ],
            user_values: vec![crate::integrations::model::UserValue {
                name: "coins".into(),
                label: "What coins = called".into(),
                value: "gems | \"shiny\"".into(),
            }],
            discord_channels: vec![DiscordChannel {
                id: "mods".into(),
                name: "Mods = team".into(),
                url: "https://discord.com/api/webhooks/1/abc".into(),
            }],
            phone: PhoneConnection {
                server: "https://ntfy.example".into(),
                topic: "texaz-alerts".into(),
            },
            alerts_look: crate::integrations::alerts::Look {
                theme: "signal".into(),
                position: "top".into(),
                align: "right".into(),
                scale: 140,
                font: "Orbitron".into(),
                accent: "#ff7eb6".into(),
                opacity: Some(80),
                radius: Some(0),
                sound: "media:ding.mp3".into(),
                css: ".card .text { letter-spacing: 1px }".into(),
                design: "my-alerts".into(),
                ..Default::default()
            },
            goals: vec![crate::integrations::goals::Goal {
                id: "subs".into(),
                name: "Sub goal = 50".into(),
                counts: crate::integrations::goals::Counts::Subs,
                target: 50,
                each_stream: true,
            }],
            timers: vec![crate::integrations::goals::Timer {
                id: "subathon".into(),
                name: "Subathon".into(),
                start_s: 3600,
                per_sub_s: 300,
                per_100_bits_s: 60,
                per_follow_s: 0,
                tiers: false,
                max_s: 86400,
            }],
            integrations_migrated: true,
            twitch_client_id: "abcdefghij0123456789klmnopqrst".into(),
            twitch_shared_chat: true,
            twitch_quiet_elsewhere: false,
            phone_port: 7820,
            phone_stay_on: true,
            phone_deck: r#"{"v":1,"tabs":[{"id":"live","name":"Live","tiles":[]}]}"#.into(),
            phone_devices: vec![PhoneDevice {
                id: "a1b2c3d4".into(),
                name: "iPhone, Safari".into(),
                token_hash: "ab".repeat(32),
                added_ms: 1_700_000_000_000,
            }],
            chats: r#"{"v":1,"kick":"nightowl"}"#.into(),
        }
    }

    /// A pasted Client ID is checked before it is saved, so a stray space
    /// or the client secret by mistake never reaches Twitch.
    #[test]
    fn a_twitch_client_id_must_look_like_one() {
        let twitch_errors = |id: &str| {
            let mut s = Settings::defaults();
            s.twitch_client_id = id.into();
            s.validate()
                .iter()
                .filter(|e| e.contains("Twitch Client ID"))
                .count()
        };
        assert_eq!(twitch_errors(""), 0);
        assert_eq!(twitch_errors("abcdefghij0123456789klmnopqrst"), 0);
        for bad in [
            "short",
            "has space in it 0123456789abc",
            "abc\"defghij0123456789klmnopq",
        ] {
            assert_eq!(twitch_errors(bad), 1, "{bad}");
        }
    }

    /// The old single webhook becomes a Discord connection plus a "Stream
    /// alerts" integration, once, and a config saved afterwards keeps them.
    #[test]
    fn old_discord_webhook_is_migrated_once() {
        let (_scratch, path) = scratch_config("webhook-migration");
        std::fs::write(
            &path,
            "discord_webhook_url=https://discord.com/api/webhooks/9/tok
",
        )
        .unwrap();
        let loaded = Settings::load(&path).unwrap();
        assert!(loaded.discord_webhook_url.is_empty());
        assert!(loaded.integrations_migrated);
        assert_eq!(loaded.discord_channels.len(), 1);
        assert_eq!(
            loaded.discord_channels[0].url,
            "https://discord.com/api/webhooks/9/tok"
        );
        assert_eq!(loaded.integrations.len(), 1);
        assert_eq!(loaded.integrations[0].preset, "stream_alerts");
        assert!(loaded.integrations[0].enabled);

        loaded.save(&path).unwrap();
        let again = Settings::load(&path).unwrap();
        assert_eq!(again.integrations.len(), 1, "migrated exactly once");
        assert_eq!(again.discord_channels, loaded.discord_channels);
    }

    /// A damaged integration line is skipped; everything else still loads.
    #[test]
    fn a_broken_integration_line_does_not_cost_the_rest() {
        let (_scratch, path) = scratch_config("broken-integration");
        let good = crate::integrations::presets::build("delay_command", "good".into(), "")
            .unwrap()
            .to_json()
            .to_json();
        std::fs::write(
            &path,
            format!(
                "web_port=7811
integration.bad={{not json
integration.good={good}
integrations_migrated=true
"
            ),
        )
        .unwrap();
        let loaded = Settings::load(&path).unwrap();
        assert_eq!(loaded.web_port, 7811);
        assert_eq!(loaded.integrations.len(), 1);
        assert_eq!(loaded.integrations[0].id, "good");
    }

    /// Every setting survives save then load unchanged. The one test that
    /// notices a field `save` forgets to write or `apply_field` forgets to
    /// read, which otherwise shows up as a setting that resets on restart.
    #[test]
    fn every_setting_round_trips_through_save_and_load() {
        let (_scratch, path) = scratch_config("full-roundtrip");
        let original = every_field_non_default();
        original.save(&path).unwrap();
        let loaded = Settings::load(&path);
        assert_eq!(loaded.unwrap(), original);
    }

    /// Guards the guard, spot-checking the fields most likely to drift: if
    /// `every_field_non_default` set one back to its default, the round trip
    /// would stop covering it.
    #[test]
    fn the_round_trip_fixture_really_is_non_default() {
        let s = every_field_non_default();
        let d = Settings::defaults();
        assert_ne!(s.ingest_port, d.ingest_port);
        assert_ne!(s.web_port, d.web_port);
        assert_ne!(s.buffer_mb, d.buffer_mb);
        assert_ne!(s.buffer_path, d.buffer_path);
        assert_ne!(s.overlays_dir, d.overlays_dir);
        assert_ne!(s.auto_arm_delay_ms, d.auto_arm_delay_ms);
        assert_ne!(s.profiles, d.profiles);
        assert_ne!(s.hotkeys, d.hotkeys);
        assert_ne!(s.midi, d.midi);
        for (action, combo) in s.hotkeys.entries() {
            assert_eq!(
                canonicalize_hotkey(combo).as_deref(),
                Some(combo),
                "{action}"
            );
        }
        for (action, sig) in s.midi.entries() {
            assert_eq!(canonicalize_midi(sig).as_deref(), Some(sig), "{action}");
        }
    }

    /// A config exactly as 0.1.14 wrote it (same `save` order and keys).
    /// Upgrading must keep every value, and anything added since must load
    /// at its default.
    #[test]
    fn a_0_1_14_config_loads_intact() {
        let (_scratch, path) = scratch_config("v0114");
        std::fs::write(
            &path,
            "# InstantClone - written by the app. Hand edits OK.\n\
             configured=true\n\
             platform=twitch\n\
             stream_key=live_123\n\
             custom_egress_url=\n\
             ingest_port=1935\n\
             ingest_bind_all=false\n\
             web_port=7799\n\
             web_bind_all=false\n\
             buffer_mb=500\n\
             buffer_path=./instantclone.buf\n\
             target_delay_ms=0\n\
             armed_delay_ms=30000\n\
             discord_webhook_url=\n\
             overlays_dir=./overlays\n\
             tracing_enabled=false\n\
             overlays_seeded=true\n\
             hotkey.toggle=Ctrl+Alt+D\n\
             profile.0.name=Quick\n\
             profile.0.delay_ms=15000\n\
             destination.0.id=main\n\
             destination.0.name=Main\n\
             destination.0.enabled=true\n\
             destination.0.platform=twitch\n\
             destination.0.stream_key=live_123\n\
             destination.0.custom_egress_url=\n\
             destination.0.twitch_ingest=\n\
             destination.0.youtube_ingest=\n\
             destination.0.vod_audio=true\n",
        )
        .unwrap();
        let loaded = Settings::load(&path);

        let mut expected = Settings::defaults();
        expected.configured = true;
        expected.stream_key = "live_123".into();
        expected.armed_delay_ms = 30_000;
        expected.overlays_seeded = true;
        expected.hotkeys.toggle = "Ctrl+Alt+D".into();
        expected.profiles.truncate(1);
        let mut main = test_destination("main", "twitch", "live_123");
        main.name = "Main".into();
        main.vod_audio = true;
        expected.destinations = vec![main];
        // Loading always completes the one-time webhook migration.
        expected.integrations_migrated = true;
        assert_eq!(loaded.unwrap(), expected);
    }

    /// Rolling back to this build after a newer one wrote the file: keys we
    /// do not know are skipped without disturbing the ones we do.
    #[test]
    fn unknown_keys_from_a_newer_build_do_not_disturb_known_ones() {
        let (_scratch, path) = scratch_config("newer");
        let original = every_field_non_default();
        original.save(&path).unwrap();
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.insert_str(0, "future=1\ncrash_protection.future_mode=on\n");
        text.push_str("destination.0.newfield=x\ndestination.1.another=y\nfuture_tail=2\n");
        std::fs::write(&path, &text).unwrap();

        let loaded = Settings::load(&path).unwrap();
        loaded.save(&path).unwrap();
        let resaved = std::fs::read_to_string(&path).unwrap();
        assert_eq!(loaded, original);
        // Pinned behavior: unknown lines are dropped on the next save, so a
        // rollback followed by any settings change loses the newer build's
        // extra settings. Change this deliberately if that ever changes.
        for unknown in [
            "future=",
            "future_mode",
            "newfield",
            "another=",
            "future_tail",
        ] {
            assert!(!resaved.contains(unknown), "{unknown} survived:\n{resaved}");
        }
    }

    /// A config hand-edited in Notepad and saved as ANSI turns an accented
    /// character into a byte that is not UTF-8. That used to fail the whole
    /// read, fall back to defaults, and have startup save the defaults over
    /// every stream key. The damaged character may be lost; nothing else is.
    #[test]
    fn a_config_with_non_utf8_bytes_still_loads_its_other_fields() {
        let (_scratch, path) = scratch_config("ansi");
        let mut bytes = b"configured=true\nweb_port=9123\ndestination.0.id=d1\n\
            destination.0.enabled=true\ndestination.0.platform=twitch\n\
            destination.0.stream_key=live_abc\ndestination.0.name=Espa"
            .to_vec();
        bytes.push(0xF1); // "ñ" in Windows-1252
        bytes.extend_from_slice(b"a\n");
        std::fs::write(&path, &bytes).unwrap();

        let s = Settings::load(&path);
        let s = s.expect("a non-UTF-8 byte must not fail the whole load");
        assert!(s.configured);
        assert_eq!(s.web_port, 9123);
        assert_eq!(s.destinations.len(), 1);
        assert_eq!(s.destinations[0].stream_key, "live_abc");
        assert!(s.destinations[0].name.starts_with("Espa"));
    }

    /// Deleting the last destination must stick. The legacy `stream_key=`
    /// line used to keep the old key after the delete, and the next load's
    /// single-destination migration rebuilt an ENABLED "Main" from it: a
    /// stream the user removed would go live again after a restart.
    #[test]
    fn deleting_the_last_destination_survives_a_restart() {
        let (_scratch, path) = scratch_config("last-dest");
        let mut s = Settings::defaults();
        s.destinations
            .push(test_destination("d1", "youtube", "secret-key"));
        s.save(&path).unwrap();

        let mut loaded = Settings::load(&path).unwrap();
        assert_eq!(loaded.destinations.len(), 1);
        loaded.destinations.clear();
        loaded.save(&path).unwrap();

        let reloaded = Settings::load(&path).unwrap();
        assert!(
            reloaded.destinations.is_empty(),
            "deleted destination came back: {:?}",
            reloaded.destinations
        );
    }

    /// The single-destination settings of the first versions become a destination.
    #[test]
    fn a_config_from_before_destinations_still_migrates() {
        // a pre destinations config still migrates
        // A config from before destinations existed (only the legacy
        // single-destination lines) still becomes one enabled destination.
        {
            let (_scratch, path) = scratch_config("legacy");
            std::fs::write(&path, "configured=true\nplatform=youtube\nstream_key=abc\n").unwrap();
            let s = Settings::load(&path).unwrap();
            assert_eq!(s.destinations.len(), 1);
            let d = &s.destinations[0];
            assert_eq!(
                (d.platform.as_str(), d.stream_key.as_str()),
                ("youtube", "abc")
            );
            assert!(d.enabled);
            assert_eq!(
                d.egress_url().as_deref(),
                Some("rtmp://a.rtmp.youtube.com/live2/abc")
            );
        }
        // a pre destinations custom url config still migrates
        // The custom-URL-only variant: a key embedded in the URL and no
        // `stream_key=` line must migrate too, and keep the URL intact.
        {
            let (_scratch, path) = scratch_config("legacy-custom");
            let url = "rtmp://ingest.example.com/app/embedded-key";
            std::fs::write(&path, format!("platform=custom\ncustom_egress_url={url}\n")).unwrap();
            let s = Settings::load(&path).unwrap();
            assert_eq!(s.destinations.len(), 1);
            assert_eq!(s.destinations[0].platform, "custom");
            assert_eq!(s.destinations[0].custom_egress_url, url);
            assert_eq!(s.destinations[0].egress_url().as_deref(), Some(url));
        }
    }

    /// Other tests trust `is_valid_json` to catch broken hand-written JSON,
    /// so it has to reject exactly the mistakes those writers can make.
    #[test]
    fn json_validator_accepts_json_and_rejects_the_usual_breakage() {
        let valid = [
            r#"{}"#,
            r#"[]"#,
            r#" {"a":[1,-2.5e3,true,false,null,"x\né"],"b":{}} "#,
            r#""plain string""#,
        ];
        for doc in valid {
            assert!(is_valid_json(doc), "should accept: {doc}");
        }
        let invalid = [
            "",
            r#"{"a":1,}"#,
            r#"[1,,2]"#,
            r#"[,1]"#,
            "{\"a\":\"raw\nnewline\"}",
            r#"{"a":1}{"b":2}"#,
            r#"{"a" 1}"#,
            r#"{a:1}"#,
            r#"[01]"#,
            r#"["\x"]"#,
            r#"[1"#,
        ];
        for doc in invalid {
            assert!(!is_valid_json(doc), "should reject: {doc}");
        }
    }

    /// The dashboard parses this on every poll; a stray comma or unescaped
    /// character in any field blanks the whole page.
    #[test]
    fn to_json_is_valid_json_with_awkward_values() {
        let mut s = Settings::defaults();
        s.midi_device = "Pad \"8\"\\\ttab".into();
        s.destinations.push(Destination {
            id: "d1".into(),
            name: "Main \"quoted\"".into(),
            enabled: true,
            platform: "custom".into(),
            stream_key: "k\\ey".into(),
            custom_egress_url: "rtmp://host/app".into(),
            twitch_ingest: String::new(),
            youtube_ingest: String::new(),
            vod_audio: false,
            vod_audio_inject_eb: false,
            stream_format: String::new(),
            audio_track: String::new(),
            key_platform: String::new(),
        });
        for secrets in [false, true] {
            let json = s.to_json(false, secrets);
            assert!(is_valid_json(&json), "invalid JSON: {json}");
        }
    }

    #[test]
    fn a_saved_twitch_server_is_always_one_twitch_runs_today() {
        let listed = |slug: &str| twitch_ingests().iter().any(|(s, _)| *s == slug);
        for old in [
            "jfk", "ord", "dfw", "den", "sea", "sfo", "lax", "yto", "fra", "ams", "lhr", "cdg",
            "arn", "mad", "mxp", "waw", "hnd", "icn", "sin", "hkg", "syd", "gru",
        ] {
            let now = current_twitch_ingest(old);
            assert!(!now.is_empty() && listed(now), "{old} became {now:?}");
        }
        for (slug, _) in twitch_ingests() {
            assert_eq!(current_twitch_ingest(slug), *slug);
        }
        assert_eq!(current_twitch_ingest("nowhere"), "");
    }
}
