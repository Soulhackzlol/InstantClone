//! The Twitch connection: logins, token upkeep, chat, markers and clips.
//!
//! "Log in once and forget it" is this module's job:
//! - Logging in is the Device Code flow (see `auth`), no secret, no server.
//! - Access tokens are refreshed before they run out, and validated hourly
//!   as Twitch asks. A refresh keeps the 30-day unused window from ever
//!   closing while InstantClone is in use.
//! - Refresh tokens are single-use, so the new pair is saved before the old
//!   one could be needed again.
//! - Chat reconnects on its own; a refused token triggers a refresh and a
//!   reconnect instead of a dead chat.
//! - If Twitch really has logged us out, the dashboard says so with a
//!   one-click reconnect. Nothing here ever touches the stream.
//! - Follows, subs, bits, raids, redemptions and ad breaks arrive over
//!   EventSub (see `eventsub`) while an integration listens for them.

pub mod auth;
pub mod eventsub;
pub mod helix;
pub mod irc;

use super::event::{Event, EventKind};
use super::store::{Store, TwitchAccount};
use crate::json::{self, Value};
use crate::sync::Mutex;
use irc::{ChatMessage, ChatNews, ChatState, Delivery, Outgoing};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch, Notify};

/// The app's Twitch client id, baked in at build time. A build without one
/// (a fork, a dev build) can still set it at run time.
const BUILT_IN_CLIENT_ID: Option<&str> = option_env!("INSTANTCLONE_TWITCH_CLIENT_ID");
const CLIENT_ID_ENV: &str = "INSTANTCLONE_TWITCH_CLIENT_ID";

/// The Twitch app used when the user hasn't set their own: the environment
/// variable, else the one built into releases. Empty when there is none.
pub fn default_client_id() -> String {
    std::env::var(CLIENT_ID_ENV)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .or_else(|| BUILT_IN_CLIENT_ID.map(str::to_string))
        .unwrap_or_default()
}

/// The user's own app (System settings) wins over the default.
pub fn effective_client_id(custom: &str) -> String {
    let custom = custom.trim();
    if custom.is_empty() {
        default_client_id()
    } else {
        custom.to_string()
    }
}

/// Refresh an access token when it has less than this left.
const REFRESH_MARGIN: Duration = Duration::from_secs(20 * 60);
const UPKEEP_EVERY: Duration = Duration::from_secs(5 * 60);
const VALIDATE_EVERY: Duration = Duration::from_secs(55 * 60);
/// Every call to Twitch gives up after this: the token upkeep runs them in
/// one loop, and a stalled one would stop every later refresh.
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
/// How long a chat message may wait behind Twitch's rate limit (20 per 30 s)
/// before its step stops waiting; it still goes out.
const SEND_WAIT: Duration = Duration::from_secs(35);
/// How long Twitch gets to confirm or refuse a message once it's sent.
const ANSWER_WAIT: Duration = Duration::from_secs(3);
/// How long a call Twitch refused for its token waits for the upkeep loop to
/// refresh that token, before it gives up and reports the refusal.
const RENEW_WAIT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Main,
    Bot,
}

impl Which {
    pub fn from_id(id: &str) -> Which {
        if id == "bot" {
            Which::Bot
        } else {
            Which::Main
        }
    }

    fn scopes(self) -> &'static str {
        match self {
            Which::Main => auth::MAIN_SCOPES,
            Which::Bot => auth::BOT_SCOPES,
        }
    }
}

struct LoginFlow {
    which: Which,
    user_code: String,
    uri: String,
    expires_at: Instant,
    error: Option<String>,
    /// Bumped per attempt so a superseded poll loop stops quietly.
    attempt: u64,
}

#[derive(Default)]
struct Conn {
    /// The running connection's state. Each start gets a fresh one, so a
    /// stopped connection still winding down can't overwrite the new one's.
    state: Mutex<Arc<Mutex<ChatState>>>,
    /// The token the running connection logs in with, kept fresh.
    token: Mutex<Option<Arc<Mutex<String>>>>,
    out: Mutex<Option<mpsc::Sender<Outgoing>>>,
    stop: Mutex<Option<watch::Sender<bool>>>,
}

impl Conn {
    fn state(&self) -> ChatState {
        self.state.lock().lock().clone()
    }

    fn stop(&self) {
        if let Some(stop) = self.stop.lock().take() {
            let _ = stop.send(true);
        }
        self.out.lock().take();
        self.token.lock().take();
        *self.state.lock() = Arc::default();
    }
}

pub struct Twitch {
    /// Changes when the user sets or clears their own app in System.
    client_id: Mutex<String>,
    store: Arc<Store>,
    login: Mutex<Option<LoginFlow>>,
    login_attempts: std::sync::atomic::AtomicU64,
    main: Conn,
    bot: Conn,
    incoming: mpsc::Sender<ChatNews>,
    /// Shown on the dashboard when Twitch logged us out.
    notice: Mutex<Option<String>>,
    /// What the main login allows, once Twitch said (at login, at each
    /// refresh and check): what it lacks, the dashboard asks for.
    main_scopes: Mutex<Option<Vec<String>>>,
    upkeep_now: Arc<Notify>,
    /// Set by `check_tokens_soon`: validate on the next upkeep round.
    validate_soon: AtomicBool,
    /// Writes a line to the dashboard log.
    log: Box<dyn Fn(String) + Send + Sync>,
    /// The Twitch events enabled integrations listen for.
    events_wanted: watch::Sender<Vec<EventKind>>,
    /// Bumped when the main account logs in or out, so EventSub starts
    /// over with the new login (a token refresh keeps the session).
    main_logins: watch::Sender<u64>,
    event_status: Mutex<eventsub::Status>,
    events_out: mpsc::Sender<Event>,
    own_posts: Mutex<OwnPosts>,
}

/// What was just posted in another channel's chat. Its reader isn't logged
/// in, so Twitch sends our own words back like anyone's.
#[derive(Default)]
struct OwnPosts(VecDeque<(Instant, String)>);

impl OwnPosts {
    /// Longer than a post takes to come back.
    const KEEP: Duration = Duration::from_secs(60);

    /// As it reads once posted: `/me` gone, spaces evened out.
    fn plain(text: &str) -> String {
        let text = text.strip_prefix("/me ").unwrap_or(text);
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn add(&mut self, text: &str, now: Instant) {
        self.0
            .retain(|(at, _)| now.duration_since(*at) < Self::KEEP);
        self.0.push_back((now, Self::plain(text)));
    }

    /// Whether `said` is one of them, which is then done with. A reply comes
    /// back with the viewer's `@name` in front.
    fn take(&mut self, said: &str, now: Instant) -> bool {
        let said = Self::plain(said);
        let is_it = |(at, text): &(Instant, String)| {
            now.duration_since(*at) < Self::KEEP
                && said.strip_suffix(text.as_str()).is_some_and(|before| {
                    before.is_empty() || (before.starts_with('@') && before.ends_with(' '))
                })
        };
        let found = self.0.iter().position(is_it);
        found.is_some_and(|at| self.0.remove(at).is_some())
    }
}

impl Twitch {
    /// `incoming` hears chat, `events` the Twitch events (see `eventsub`).
    pub fn new(
        store: Arc<Store>,
        (incoming, events): (mpsc::Sender<ChatNews>, mpsc::Sender<Event>),
        log: Box<dyn Fn(String) + Send + Sync>,
        custom_client_id: &str,
    ) -> Twitch {
        Twitch {
            client_id: Mutex::new(effective_client_id(custom_client_id)),
            store,
            login: Mutex::new(None),
            login_attempts: Default::default(),
            main: Conn::default(),
            bot: Conn::default(),
            incoming,
            notice: Mutex::new(None),
            main_scopes: Mutex::new(None),
            upkeep_now: Arc::new(Notify::new()),
            validate_soon: AtomicBool::new(false),
            log,
            events_wanted: watch::Sender::new(Vec::new()),
            main_logins: watch::Sender::new(0),
            event_status: Mutex::new(eventsub::Status::default()),
            events_out: events,
            own_posts: Mutex::default(),
        }
    }

    /// Changes when the main account logs in or out.
    pub fn main_logins(&self) -> watch::Receiver<u64> {
        self.main_logins.subscribe()
    }

    /// Listen for exactly these Twitch events (none: close EventSub).
    pub fn want_events(&self, kinds: Vec<EventKind>) {
        self.events_wanted.send_if_modified(|wanted| {
            let changed = *wanted != kinds;
            *wanted = kinds;
            changed
        });
    }

    fn set_event_status(&self, change: impl FnOnce(&mut eventsub::Status)) {
        change(&mut self.event_status.lock());
    }

    /// The main account logged in or out: EventSub starts over.
    fn main_login_changed(&self) {
        self.main_logins.send_modify(|n| *n += 1);
    }

    /// Subscribe an EventSub session to one event, as the main account.
    /// Blocks: call from a blocking thread.
    fn subscribe_event(
        &self,
        kind_type: &str,
        version: &str,
        session_id: &str,
    ) -> eventsub::SubState {
        let condition = eventsub::condition(kind_type, &self.main_user_id());
        let result = self.helix_call(|a| {
            helix::subscribe_event(a, (kind_type, version), condition.clone(), session_id)
        });
        match result {
            Ok(helix::Subscribed::Yes) => eventsub::SubState::Listening,
            Ok(helix::Subscribed::NeedsConsent) => eventsub::SubState::NeedsConsent,
            Err(e) => eventsub::SubState::Failed(e),
        }
    }

    pub fn available(&self) -> bool {
        !self.client_id.lock().is_empty()
    }

    fn client_id(&self) -> String {
        self.client_id.lock().clone()
    }

    /// Switch to the user's own Twitch app, or back to the default one.
    /// Logins belong to the app that made them, so a real change logs both
    /// accounts out (revoking them with the old app) and says so.
    pub fn use_client_id(&self, custom: &str) {
        let next = effective_client_id(custom);
        if next == self.client_id() {
            return;
        }
        self.cancel_login();
        let had_accounts =
            self.account(Which::Main).is_some() || self.account(Which::Bot).is_some();
        self.logout(Which::Main);
        self.logout(Which::Bot);
        *self.client_id.lock() = next;
        let which_app = if custom.trim().is_empty() {
            "InstantClone's Twitch app"
        } else {
            "your own Twitch app"
        };
        (self.log)(format!("[twitch] now using {which_app}"));
        *self.notice.lock() = had_accounts.then(|| {
            format!("InstantClone now uses {which_app}. Connect your Twitch accounts again.")
        });
    }

    fn conn(&self, which: Which) -> &Conn {
        match which {
            Which::Main => &self.main,
            Which::Bot => &self.bot,
        }
    }

    /// The logged-in main account's Twitch user id, empty when logged out.
    pub fn main_user_id(&self) -> String {
        self.account(Which::Main)
            .map(|a| a.user_id)
            .unwrap_or_default()
    }

    fn account(&self, which: Which) -> Option<TwitchAccount> {
        let accounts = self.store.accounts.lock();
        match which {
            Which::Main => accounts.main.clone(),
            Which::Bot => accounts.bot.clone(),
        }
    }

    fn set_account(&self, which: Which, account: Option<TwitchAccount>) {
        {
            let mut accounts = self.store.accounts.lock();
            match which {
                Which::Main => accounts.main = account,
                Which::Bot => accounts.bot = account,
            }
        }
        if let Err(e) = self.store.save() {
            // The refresh token rotates: one only in memory is a logout at
            // the next start, so say so while it can still be fixed.
            (self.log)(format!("[twitch] couldn't save the Twitch login: {e}"));
        }
    }

    /// Whether the streamer's account is signed in: cheaper than `channel`.
    pub fn signed_in(&self) -> bool {
        self.store.accounts.lock().main.is_some()
    }

    /// The streamer's channel login, or empty.
    pub fn channel(&self) -> String {
        self.account(Which::Main)
            .map(|a| a.login)
            .unwrap_or_default()
    }

    /// Start chat and the token upkeep. Call from the engine's runtime.
    pub fn start(self: &Arc<Self>) {
        self.restart_chat(Which::Main);
        self.restart_chat(Which::Bot);
        let me = self.clone();
        tokio::spawn(async move { me.upkeep().await });
        tokio::spawn(eventsub::run(
            self.clone(),
            self.events_wanted.subscribe(),
            self.main_logins.subscribe(),
            self.events_out.clone(),
        ));
    }

    fn restart_chat(&self, which: Which) {
        let conn = self.conn(which);
        conn.stop();
        let (Some(account), Some(main)) = (self.account(which), self.account(Which::Main)) else {
            return;
        };
        let (out_tx, out_rx) = mpsc::channel(64);
        let (stop_tx, stop_rx) = watch::channel(false);
        *conn.out.lock() = Some(out_tx);
        *conn.stop.lock() = Some(stop_tx);
        let token = Arc::new(Mutex::new(account.access));
        *conn.token.lock() = Some(token.clone());
        let login = irc::Login {
            login: account.login,
            token,
            channel: main.login,
        };
        let incoming = (which == Which::Main).then(|| self.incoming.clone());
        let state = Arc::new(Mutex::new(ChatState::Connecting));
        *conn.state.lock() = state.clone();
        let upkeep_now = self.upkeep_now.clone();
        tokio::spawn(async move {
            irc::run(login, incoming, out_rx, state.clone(), stop_rx).await;
            // Twitch refused the token: refresh now rather than leaving chat
            // down until the next upkeep round.
            if *state.lock() == ChatState::AuthFailed {
                upkeep_now.notify_one();
            }
        });
    }

    /// Begin a Device Code login. The dashboard shows the code from
    /// `status_json` and the user enters it on twitch.tv/activate.
    pub fn begin_login(self: &Arc<Self>, which: Which) {
        let attempt = self
            .login_attempts
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        *self.login.lock() = Some(LoginFlow {
            which,
            user_code: String::new(),
            uri: String::new(),
            expires_at: Instant::now() + Duration::from_secs(600),
            error: (!self.available()).then(|| {
                "This copy of InstantClone has no Twitch app. Add your own in System > Twitch & OBS."
                    .to_string()
            }),
            attempt,
        });
        if !self.available() {
            return;
        }
        let me = self.clone();
        tokio::spawn(async move { me.run_login(which, attempt).await });
    }

    pub fn cancel_login(&self) {
        self.login_attempts
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        *self.login.lock() = None;
    }

    fn login_current(&self, attempt: u64) -> bool {
        self.login
            .lock()
            .as_ref()
            .is_some_and(|f| f.attempt == attempt)
    }

    fn login_failed(&self, attempt: u64, error: String) {
        if let Some(flow) = self.login.lock().as_mut().filter(|f| f.attempt == attempt) {
            flow.error = Some(error);
        }
    }

    async fn run_login(self: Arc<Self>, which: Which, attempt: u64) {
        let client_id = self.client_id();
        let started = tokio::task::spawn_blocking({
            let client_id = client_id.clone();
            move || auth::start_device(&client_id, which.scopes())
        })
        .await
        .unwrap_or_else(|_| Err("login crashed".to_string()));
        let code = match started {
            Ok(code) => code,
            Err(e) => return self.login_failed(attempt, e),
        };
        if let Some(flow) = self.login.lock().as_mut().filter(|f| f.attempt == attempt) {
            flow.user_code = code.user_code.clone();
            flow.uri = code.verification_uri.clone();
            flow.expires_at = Instant::now() + Duration::from_secs(code.expires_in);
        }
        let mut interval = Duration::from_secs(code.interval);
        let deadline = Instant::now() + Duration::from_secs(code.expires_in);
        let tokens = loop {
            tokio::time::sleep(interval).await;
            if !self.login_current(attempt) {
                return;
            }
            if Instant::now() >= deadline {
                return self.login_failed(
                    attempt,
                    "The code expired before it was entered. Try again.".into(),
                );
            }
            let (id, device) = (client_id.clone(), code.device_code.clone());
            let poll = tokio::task::spawn_blocking(move || {
                auth::poll_device(&id, which.scopes(), &device)
            })
            .await
            .unwrap_or(auth::Poll::Pending);
            match poll {
                auth::Poll::Pending => {}
                auth::Poll::SlowDown => interval += Duration::from_secs(5),
                auth::Poll::Done(tokens) => break tokens,
                auth::Poll::Ended(e) => return self.login_failed(attempt, e),
            }
        };
        let access = tokens.access.clone();
        let validated = tokio::task::spawn_blocking(move || auth::validate(&access)).await;
        let who = match validated {
            Ok(Ok(v)) => v,
            _ => {
                return self.login_failed(
                    attempt,
                    "Twitch logged you in but would not say who you are. Try again.".into(),
                )
            }
        };
        if !self.login_current(attempt) {
            return;
        }
        *self.login.lock() = None;
        self.sign_in(which, &tokens, &who);
    }

    /// A streamer's login made elsewhere: the wizard's "Get my key from
    /// Twitch" asks for these permissions too, so one approval also connects
    /// Integrations. Taken only when no streamer account is connected yet
    /// and it came through the same Twitch app; false when it wasn't.
    /// Also false while a login of its own is under way: that one would
    /// replace the adopted account when it finishes.
    pub fn adopt_main(
        self: &Arc<Self>,
        client_id: &str,
        tokens: &auth::Tokens,
        who: &auth::Validated,
    ) -> bool {
        if self.account(Which::Main).is_some()
            || client_id != self.client_id()
            || self.login.lock().is_some()
        {
            return false;
        }
        self.sign_in(Which::Main, tokens, who);
        true
    }

    fn sign_in(self: &Arc<Self>, which: Which, tokens: &auth::Tokens, who: &auth::Validated) {
        self.note_scopes(which, who.scopes.clone().or(tokens.scopes.clone()));
        self.set_account(
            which,
            Some(TwitchAccount {
                login: who.login.clone(),
                user_id: who.user_id.clone(),
                access: tokens.access.clone(),
                refresh: tokens.refresh.clone(),
                expires_at_ms: unix_ms() + tokens.expires_in * 1000,
            }),
        );
        *self.notice.lock() = None;
        self.restart_chat(which);
        if which == Which::Main {
            // The bot joins the streamer's channel, which may have changed.
            self.restart_chat(Which::Bot);
            self.main_login_changed();
        }
    }

    /// Forget an account and revoke its token at Twitch.
    pub fn logout(&self, which: Which) {
        self.conn(which).stop();
        if let Some(account) = self.account(which) {
            let client_id = self.client_id();
            std::thread::spawn(move || {
                let form = [
                    ("client_id", client_id.as_str()),
                    ("token", account.access.as_str()),
                ];
                let _ = crate::https::https_agent_with_timeout(HTTP_TIMEOUT)
                    .post("https://id.twitch.tv/oauth2/revoke")
                    .header("Content-Type", "application/x-www-form-urlencoded")
                    .send(auth::form_encode(&form));
            });
        }
        self.set_account(which, None);
        self.note_scopes(which, None);
        if which == Which::Main {
            // No channel to join any more.
            self.bot.stop();
            self.main_login_changed();
        }
    }

    async fn upkeep(self: Arc<Self>) {
        // None until the first check. Not `now - VALIDATE_EVERY`: Windows
        // counts Instant from boot, so that panics in the first hour after it.
        let mut last_validate: Option<Instant> = None;
        loop {
            let validate_now = self.validate_soon.swap(false, Ordering::Relaxed)
                || last_validate.is_none_or(|at| at.elapsed() >= VALIDATE_EVERY);
            if validate_now {
                last_validate = Some(Instant::now());
            }
            for which in [Which::Main, Which::Bot] {
                self.keep_fresh(which, validate_now).await;
            }
            tokio::select! {
                _ = tokio::time::sleep(UPKEEP_EVERY) => {}
                _ = self.upkeep_now.notified() => {}
            }
        }
    }

    async fn keep_fresh(&self, which: Which, validate: bool) {
        let Some(account) = self.account(which) else {
            return;
        };
        let auth_failed = self.conn(which).state() == ChatState::AuthFailed;
        let expiring = account.expires_at_ms <= unix_ms() + REFRESH_MARGIN.as_millis() as u64;
        if validate && !expiring && !auth_failed {
            let access = account.access.clone();
            match tokio::task::spawn_blocking(move || auth::validate(&access)).await {
                Ok(Err(auth::TokenError::Revoked)) => {}
                // Only while it is still this login: one made meanwhile
                // (to allow more) has its own list.
                Ok(Ok(valid)) => {
                    if self
                        .account(which)
                        .is_some_and(|now| now.access == account.access)
                    {
                        self.note_scopes(which, valid.scopes);
                    }
                    return;
                }
                _ => return,
            }
        } else if !expiring && !auth_failed {
            return;
        }
        let (id, refresh) = (self.client_id(), account.refresh.clone());
        let result = tokio::task::spawn_blocking({
            let id = id.clone();
            move || auth::refresh(&id, &refresh)
        })
        .await
        .unwrap_or_else(|_| Err(auth::TokenError::Temporary("refresh crashed".into())));
        // The account changed while Twitch answered: the user logged out,
        // logged in again, or switched apps (which logs out). Applying this
        // answer would bring the old login back or wipe the new one.
        let unchanged = self
            .account(which)
            .is_some_and(|now| now.refresh == account.refresh);
        if self.client_id() != id || !unchanged {
            return;
        }
        match result {
            Ok(tokens) => {
                if let Some(token) = &*self.conn(which).token.lock() {
                    *token.lock() = tokens.access.clone();
                }
                if tokens.scopes.is_some() {
                    self.note_scopes(which, tokens.scopes.clone());
                }
                self.set_account(
                    which,
                    Some(TwitchAccount {
                        access: tokens.access,
                        refresh: tokens.refresh,
                        expires_at_ms: unix_ms() + tokens.expires_in * 1000,
                        ..account
                    }),
                );
                if auth_failed || self.conn(which).state() == ChatState::Off {
                    self.restart_chat(which);
                }
            }
            Err(auth::TokenError::Revoked) => {
                self.conn(which).stop();
                if which == Which::Main {
                    // The bot posts in the streamer's channel: no channel now.
                    self.bot.stop();
                }
                self.set_account(which, None);
                if which == Which::Main {
                    self.main_login_changed();
                }
                let who = if which == Which::Main {
                    "your Twitch account"
                } else {
                    "the bot account"
                };
                (self.log)(format!(
                    "[twitch] Twitch logged out {who}; connect it again in Integrations"
                ));
                *self.notice.lock() = Some(format!(
                    "Twitch logged out {who} (it was revoked, or InstantClone went unused for 30 days). Connect it again."
                ));
            }
            // Offline or Twitch hiccup: the next upkeep round tries again.
            Err(auth::TokenError::Temporary(e)) => {
                (self.log)(format!(
                    "[twitch] couldn't refresh the login yet, will retry: {e}"
                ));
            }
        }
    }

    /// What Twitch says the main login allows (None: logged out, or not
    /// known yet). The bot only chats: its scopes are never short.
    fn note_scopes(&self, which: Which, scopes: Option<Vec<String>>) {
        if which == Which::Main {
            *self.main_scopes.lock() = scopes;
        }
    }

    /// Ask the upkeep loop to check tokens now (after a refused call):
    /// Twitch may have revoked one that isn't due for a refresh yet.
    pub fn check_tokens_soon(&self) {
        self.validate_soon.store(true, Ordering::Relaxed);
        self.upkeep_now.notify_one();
    }

    /// Post in chat and wait for Twitch's answer, so a message it refused
    /// (slow mode, a duplicate, a ban) fails its step instead of passing.
    /// `channel` is another one than the logged-in account's, if any.
    /// Blocks: call from a blocking thread.
    pub fn send(
        &self,
        text: &str,
        as_bot: bool,
        (channel, reply_to): (Option<&str>, Option<&str>),
    ) -> Result<(), String> {
        let connected = |c: &Conn| c.state() == ChatState::Connected;
        let conn = if as_bot && connected(&self.bot) {
            &self.bot
        } else {
            &self.main
        };
        if !connected(conn) {
            return Err(match self.account(Which::Main) {
                None => "connect Twitch first".to_string(),
                Some(_) => "Twitch chat is reconnecting; try again in a moment".to_string(),
            });
        }
        let out = conn
            .out
            .lock()
            .clone()
            .ok_or("Twitch chat is not running")?;
        if channel.is_some() {
            self.own_posts.lock().add(text, Instant::now());
        }
        let (delivery, outcome) = std::sync::mpsc::sync_channel(2);
        out.try_send(Outgoing {
            text: text.to_string(),
            channel: channel.map(str::to_string),
            reply_to: reply_to.map(str::to_string),
            delivery: Some(delivery),
        })
        .map_err(|_| "too many chat messages queued; slow down".to_string())?;
        // Queued behind the rate limit at worst, then answered within a
        // second or so. No answer in time (or a reconnect) isn't a refusal.
        match outcome.recv_timeout(SEND_WAIT) {
            Ok(Delivery::Written) => {}
            Ok(Delivery::Refused(why)) => return Err(format!("Twitch didn't post it: {why}")),
            _ => return Ok(()),
        }
        match outcome.recv_timeout(ANSWER_WAIT) {
            Ok(Delivery::Refused(why)) => Err(format!("Twitch didn't post it: {why}")),
            _ => Ok(()),
        }
    }

    /// Whether InstantClone itself posted `msg`, read in another channel's
    /// chat than the logged-in one's: from the bot, or from the main account
    /// with the words just sent there.
    pub fn is_own_post(&self, msg: &ChatMessage) -> bool {
        let is_from = |which| {
            let account = self.account(which);
            account.is_some_and(|a| a.login.eq_ignore_ascii_case(&msg.user_login))
        };
        let is_main = is_from(Which::Main);
        (is_main && self.own_posts.lock().take(&msg.text, Instant::now()))
            || (!is_main && is_from(Which::Bot))
    }

    /// A Helix call as the main account. Blocks for up to `RENEW_WAIT` when
    /// Twitch refuses the token: call from a blocking thread.
    fn helix_call<T>(&self, call: impl Fn(&helix::Auth) -> Result<T, String>) -> Result<T, String> {
        let account = self.account(Which::Main).ok_or("connect Twitch first")?;
        let client_id = self.client_id();
        with_renewal(
            account,
            |account| {
                call(&helix::Auth {
                    client_id: &client_id,
                    token: &account.access,
                    user_id: &account.user_id,
                })
            },
            || self.check_tokens_soon(),
            || self.account(Which::Main),
        )
    }

    /// The login of the channel with this id. Blocking, as every Helix call.
    pub fn login_of(&self, user_id: &str) -> Result<String, String> {
        self.helix_call(|a| helix::user_login(a, user_id))
    }

    pub fn marker(&self, description: &str) -> Result<(), String> {
        self.helix_call(|a| helix::create_marker(a, description))
    }

    pub fn clip(&self) -> Result<String, String> {
        self.helix_call(helix::create_clip)
    }

    /// Run a chat step's Twitch command in the channel.
    pub fn run_command(&self, command: &super::host::ChatCommand) -> Result<(), String> {
        self.helix_call(|a| helix::run_command(a, command))
    }

    /// Set the stream's title, its category, or both. `category` is a name
    /// as someone types it ("valo"); the answer is the name Twitch has for
    /// the category it found, when one was asked for.
    pub fn set_channel(
        &self,
        title: Option<&str>,
        category: Option<&str>,
    ) -> Result<Option<String>, String> {
        let found = match category {
            Some(name) => Some(self.helix_call(|a| helix::find_category(a, name))?),
            None => None,
        };
        let edit = helix::ChannelEdit {
            title: title.map(str::to_string),
            category_id: found.as_ref().map(|c| c.id.clone()),
        };
        self.helix_call(|a| helix::update_channel(a, &edit))?;
        Ok(found.map(|c| c.name))
    }

    /// The channel points rewards this app made on the channel.
    pub fn rewards(&self) -> Result<Vec<helix::Reward>, String> {
        self.helix_call(helix::rewards)
    }

    pub fn create_reward(&self, spec: &helix::RewardEdit) -> Result<helix::Reward, String> {
        self.helix_call(|a| helix::create_reward(a, spec))
    }

    pub fn update_reward(&self, id: &str, edit: &helix::RewardEdit) -> Result<(), String> {
        self.helix_call(|a| helix::update_reward(a, id, edit))
    }

    pub fn delete_reward(&self, id: &str) -> Result<(), String> {
        self.helix_call(|a| helix::delete_reward(a, id))
    }

    /// Switch the reward called `title` (any case) on or off.
    pub fn set_reward_named(&self, title: &str, enabled: bool) -> Result<(), String> {
        let wanted = title.trim().to_lowercase();
        let rewards = self.rewards()?;
        let found = rewards.iter().find(|r| r.title.to_lowercase() == wanted);
        match found {
            Some(reward) => {
                let switch = helix::RewardEdit {
                    enabled: Some(enabled),
                    ..helix::RewardEdit::default()
                };
                self.update_reward(&reward.id, &switch)
            }
            None => Err(format!(
                "no reward called \"{}\" was made here: make it under Channel points first",
                title.trim()
            )),
        }
    }

    pub fn status_json(&self) -> Value {
        let conn_json = |which: Which| {
            let account = self.account(which);
            let state = match self.conn(which).state() {
                _ if account.is_none() => "off".to_string(),
                ChatState::Off => "off".to_string(),
                ChatState::Connecting => "connecting".to_string(),
                ChatState::Connected => "connected".to_string(),
                ChatState::AuthFailed => "reconnecting".to_string(),
                ChatState::Error(e) => format!("error: {e}"),
            };
            // What a login from before a permission was asked for can't do
            // yet: logging in again once allows it.
            let missing = match (which, &*self.main_scopes.lock()) {
                (Which::Main, Some(granted)) if account.is_some() => auth::missing_uses(granted),
                _ => Vec::new(),
            };
            json::obj([
                (
                    "login",
                    json::str(account.map(|a| a.login).unwrap_or_default()),
                ),
                ("chat", json::str(state)),
                (
                    "missing",
                    Value::Arr(missing.into_iter().map(json::str).collect()),
                ),
            ])
        };
        let flow = match &*self.login.lock() {
            Some(f) => json::obj([
                (
                    "which",
                    json::str(if f.which == Which::Bot { "bot" } else { "main" }),
                ),
                ("user_code", json::str(&f.user_code)),
                ("uri", json::str(&f.uri)),
                (
                    "expires_in_s",
                    Value::Num(
                        f.expires_at
                            .saturating_duration_since(Instant::now())
                            .as_secs() as f64,
                    ),
                ),
                ("error", f.error.as_deref().map_or(Value::Null, json::str)),
            ]),
            None => Value::Null,
        };
        let id = self.client_id();
        let app = if id.is_empty() {
            "none"
        } else if id == default_client_id() {
            "built_in"
        } else {
            "custom"
        };
        json::obj([
            ("available", Value::Bool(self.available())),
            ("app", json::str(app)),
            ("main", conn_json(Which::Main)),
            ("bot", conn_json(Which::Bot)),
            ("login", flow),
            (
                "notice",
                self.notice.lock().as_deref().map_or(Value::Null, json::str),
            ),
            ("events", self.event_status.lock().to_json()),
        ])
    }
}

/// The channel id in a Twitch stream key, `live_<digits>_<secret>`. Keys in
/// another shape don't say.
pub fn key_channel(key: &str) -> Option<&str> {
    let (id, _) = key.trim().strip_prefix("live_")?.split_once('_')?;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then_some(id)
}

/// The Twitch channels, by id, that the enabled destinations stream to.
/// Empty when one can't say (Restream, a custom server, a key in another
/// shape), as the stream may then reach any channel.
pub fn streamed_channels(destinations: &[crate::config::Destination]) -> Vec<String> {
    destinations
        .iter()
        .filter(|d| d.enabled)
        .filter_map(|d| match d.platform.as_str() {
            "twitch" => Some(key_channel(&d.stream_key).map(str::to_string)),
            "restream" | "custom" => Some(None),
            _ => None,
        })
        .collect::<Option<_>>()
        .unwrap_or_default()
}

/// Whether a stream to `channels` (`streamed_channels`) certainly leaves out
/// `main`, the logged-in account's own channel.
pub fn is_elsewhere(main: &str, channels: &[String]) -> bool {
    !main.is_empty() && !channels.is_empty() && !channels.iter().any(|c| c == main)
}

/// Run `call` as `account`. Refused with "log in to Twitch again", the token
/// most likely ran out a moment ago, as it does when the app starts after
/// hours off and calls Twitch before its first refresh. `renew` asks the
/// upkeep loop to refresh it (a refresh token works once, so only that loop
/// may use it), and once `current` holds a new token the call is tried once
/// more with it. No new token within `RENEW_WAIT`, or the account gone
/// (logged out, revoked): the refusal stands.
fn with_renewal<T>(
    account: TwitchAccount,
    call: impl Fn(&TwitchAccount) -> Result<T, String>,
    renew: impl Fn(),
    current: impl Fn() -> Option<TwitchAccount>,
) -> Result<T, String> {
    let result = call(&account);
    if !matches!(&result, Err(e) if e.contains("log in to Twitch again")) {
        return result;
    }
    renew();
    let deadline = Instant::now() + RENEW_WAIT;
    while Instant::now() < deadline {
        match current() {
            None => return result,
            Some(now) if now.access != account.access => return call(&now),
            Some(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    result
}

pub fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A line InstantClone posted in another channel comes back once; the
    /// same words typed by hand are the streamer's.
    #[test]
    fn own_posts_are_told_apart_from_typed_ones() {
        let now = Instant::now();
        let mut posts = OwnPosts::default();
        posts.add("/me  waves at  Ana", now);
        posts.add("The delay is 30 s", now);
        assert!(!posts.take("the delay", now));
        assert!(
            !posts.take("so The delay is 30 s", now),
            "someone quoting it"
        );
        assert!(posts.take("@Ana The delay is 30 s", now), "a reply");
        assert!(!posts.take("The delay is 30 s", now), "only once");
        assert!(posts.take("waves at Ana", now));
        posts.add("late", now);
        assert!(!posts.take("late", now + OwnPosts::KEEP));
    }

    const REFUSED: &str = "Twitch refused to listen for it: log in to Twitch again";

    fn account(access: &str) -> TwitchAccount {
        TwitchAccount {
            access: access.to_string(),
            ..TwitchAccount::default()
        }
    }

    /// Twitch as it answers each token: refused for "old", fine otherwise.
    /// Records the tokens it was called with.
    fn twitch<'a>(
        tokens: &'a RefCell<Vec<String>>,
    ) -> impl Fn(&TwitchAccount) -> Result<u8, String> + 'a {
        move |a| {
            tokens.borrow_mut().push(a.access.clone());
            if a.access == "old" {
                Err(REFUSED.to_string())
            } else {
                Ok(7)
            }
        }
    }

    /// The app started after hours off: its first call meets an expired
    /// token. It used to fail for good (follows stayed off until a restart);
    /// now it waits for the refresh and goes through with the new token.
    #[test]
    fn a_call_refused_for_its_token_goes_through_once_it_is_refreshed() {
        let tokens = RefCell::new(Vec::new());
        let renewed = Cell::new(0);
        // The upkeep loop answers the second time it is looked at.
        let looks = Cell::new(0);
        let current = || {
            looks.set(looks.get() + 1);
            Some(account(if looks.get() < 2 { "old" } else { "new" }))
        };
        let result = with_renewal(
            account("old"),
            twitch(&tokens),
            || renewed.set(renewed.get() + 1),
            current,
        );
        assert_eq!(result, Ok(7));
        assert_eq!(
            *tokens.borrow(),
            ["old", "new"],
            "tried once more, with the new token"
        );
        assert_eq!(renewed.get(), 1, "the refresh is asked for once");
    }

    /// Nothing to retry: a call that worked, or one that failed for any
    /// other reason, runs once and never waits.
    #[test]
    fn only_a_refused_token_is_retried() {
        for (token, answer) in [
            ("new", Ok(7)),
            (
                "broken",
                Err("Twitch couldn't create a clip: offline".to_string()),
            ),
        ] {
            let tokens = RefCell::new(Vec::new());
            let renewed = Cell::new(false);
            let call = |a: &TwitchAccount| {
                tokens.borrow_mut().push(a.access.clone());
                answer.clone()
            };
            let started = Instant::now();
            let result = with_renewal(account(token), call, || renewed.set(true), || None);
            assert_eq!(result, answer);
            assert_eq!(tokens.borrow().len(), 1, "{token}: called once");
            assert!(!renewed.get(), "{token}: no refresh asked for");
            assert!(
                started.elapsed() < Duration::from_millis(50),
                "{token}: no wait"
            );
        }
    }

    /// Logged out or revoked while waiting: the refusal stands at once,
    /// with no second call and no wait for a token that won't come.
    #[test]
    fn a_login_that_is_gone_is_not_waited_for() {
        let tokens = RefCell::new(Vec::new());
        let started = Instant::now();
        let result = with_renewal(account("old"), twitch(&tokens), || {}, || None);
        assert_eq!(result, Err(REFUSED.to_string()));
        assert_eq!(tokens.borrow().len(), 1);
        assert!(started.elapsed() < Duration::from_millis(50));
    }
}
