//! Integrations: react to what happens in InstantClone (a crash, a cut, a
//! chat command) by posting to Discord or Twitch chat, pushing to a phone,
//! calling a web service, running a program, or acting on the stream.
//!
//! Layout:
//! - `event`: what can happen, with the variables each event carries.
//! - `model`: integrations, their triggers and steps, and how they save.
//! - `presets`: the catalog of ready-made integrations and packs.
//! - `template`: `{var}` / `{var|fallback}` message templates.
//! - `botcmd`: Nightbot / StreamElements / Fossabot / Streamlabs commands
//!   converted into a "command from a website".
//! - `runner`: runs one handler's steps against a `host::Host`.
//! - `alerts`: what "Show on stream" steps put on the alerts page in OBS.
//! - `feed`: the OBS dock's events list, which "Dock event" steps add to.
//! - `goals`: goals and timers, counted from events and drawn by overlays.
//! - `pins`: lines kept big on the dock and the phone until they are done.
//! - `votes`: a question chat answers, counted across every platform.
//! - `host` / `effects`: the live state and I/O a run needs, and the real
//!   implementation of both.
//! - `engine`: the isolated thread that matches events to integrations.
//! - `twitch`: login, token upkeep, chat, markers and clips.
//! - `store`: Twitch logins and counters, kept apart from the settings.
//! - `timeline`: this stream's timeline and YouTube chapters.
//! - `activity`: the chat activity trigger's sliding window.
//! - `obsws`: the obs-websocket connection scene triggers listen on.
//! - `ws`: the small WebSocket client `obsws` and Twitch EventSub share.
//! - `lights`: smart lights and plugs on the local network, no hub needed.

pub mod activity;
pub mod alert_media;
pub mod alerts;
pub mod api;
pub mod botcmd;
pub mod chat_log;
pub mod chat_look;
pub mod chat_room;
pub mod chats;
pub mod clock;
pub mod deck;
pub mod effects;
pub mod emote_sets;
pub mod engine;
pub mod event;
pub mod feed;
pub mod goals;
pub mod host;
pub mod lights;
pub mod model;
pub mod obsws;
pub mod pins;
pub mod presets;
pub mod recipe;
pub mod runner;
pub mod session;
pub mod store;
pub mod template;
pub mod timeline;
pub mod twitch;
pub mod viewers;
pub mod votes;
pub mod ws;

pub use engine::Handle;
/// Only the tray (hotkeys) and the MIDI listener press shortcuts: Windows.
#[cfg(windows)]
pub use engine::Shortcut;
pub use event::{Event, EventKind};
