//! What integrations keep between runs, in its own file next to the config:
//! the Twitch logins, the counters, what each viewer holds, saved texts,
//! when viewers last used a command with a long cooldown, where each goal
//! and timer stands, and how often each integration ran.
//!
//! Kept apart from the settings on purpose. Tokens change on their own
//! every few hours and counters on every crash; routing those through the
//! settings would rewrite the whole config and race the dashboard's own
//! saves. This file has one writer (the integrations engine), is written
//! atomically, and never leaves the machine.

use super::viewers::ViewerValues;
use crate::json::{self, Value};
use crate::sync::Mutex;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const FILE_NAME: &str = "instantclone.integrations-data.json";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TwitchAccount {
    pub login: String,
    pub user_id: String,
    pub access: String,
    pub refresh: String,
    /// When the access token runs out, in Unix milliseconds.
    pub expires_at_ms: u64,
}

impl TwitchAccount {
    /// The tokens are sealed on disk (crate::secret). A login whose refresh
    /// token can't be opened here is dropped: the user logs in again.
    fn to_json(&self) -> Value {
        json::obj([
            ("login", json::str(&self.login)),
            ("user_id", json::str(&self.user_id)),
            ("access", json::str(crate::secret::seal(&self.access))),
            ("refresh", json::str(crate::secret::seal(&self.refresh))),
            ("expires_at_ms", Value::Num(self.expires_at_ms as f64)),
        ])
    }

    fn from_json(v: &Value) -> Option<TwitchAccount> {
        let account = TwitchAccount {
            login: v.str_or("login", "").to_string(),
            user_id: v.str_or("user_id", "").to_string(),
            access: crate::secret::open(v.str_or("access", "")).unwrap_or_default(),
            refresh: crate::secret::open(v.str_or("refresh", "")).unwrap_or_default(),
            expires_at_ms: v.u64_or("expires_at_ms", 0),
        };
        (!account.login.is_empty() && !account.refresh.is_empty()).then_some(account)
    }
}

#[derive(Default)]
pub struct Accounts {
    pub main: Option<TwitchAccount>,
    pub bot: Option<TwitchAccount>,
}

pub struct Store {
    path: PathBuf,
    pub accounts: Mutex<Accounts>,
    pub counters: Arc<Mutex<BTreeMap<String, i64>>>,
    /// A number per viewer under each name (`coins`): see `viewers`.
    pub viewers: Arc<Mutex<ViewerValues>>,
    /// Texts a "Remember a value" step was told to keep (`{saved.name}`).
    pub saved: Arc<Mutex<BTreeMap<String, String>>>,
    /// When each viewer last used each chat command, in Unix milliseconds,
    /// by `engine::viewer_key`. Saved so a daily bonus stays daily across a
    /// restart.
    pub cooldowns: Mutex<BTreeMap<String, u64>>,
    /// A counter, viewer value, saved text or cooldown worth keeping
    /// changed since the file was last written.
    pub dirty: Arc<std::sync::atomic::AtomicBool>,
    /// Where each goal and timer stands (see `goals`).
    pub goals: Arc<super::goals::Tracker>,
    pub pins: Arc<super::pins::Pins>,
    /// The look each viewer picked for their messages on stream.
    pub chat_looks: Arc<super::chat_look::ChatLooks>,
    /// Runs per integration id, for `{uses}`.
    pub uses: Mutex<BTreeMap<String, u64>>,
    /// Serialises writes so two savers never interleave.
    write_lock: Mutex<()>,
}

impl Store {
    /// Load from `dir`, starting empty if the file is missing or unreadable.
    /// A file that doesn't parse is kept beside it (`.bad`) rather than
    /// overwritten by the first save, so the logins in it can be recovered.
    pub fn open(dir: &Path) -> Store {
        let path = dir.join(FILE_NAME);
        let doc = match std::fs::read_to_string(&path) {
            Ok(text) => json::parse(&text).unwrap_or_else(|_| {
                let _ = std::fs::rename(&path, path.with_extension("json.bad"));
                Value::Null
            }),
            Err(_) => Value::Null,
        };
        let account = |key: &str| doc.path(key).and_then(TwitchAccount::from_json);
        let counters = match doc.get("counters") {
            Some(Value::Obj(fields)) => fields
                .iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_f64()? as i64)))
                .collect(),
            _ => BTreeMap::new(),
        };
        let whole_numbers = |key: &str| match doc.get(key) {
            Some(Value::Obj(fields)) => fields
                .iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_f64()? as u64)))
                .collect(),
            _ => BTreeMap::new(),
        };
        let saved = match doc.get("saved") {
            Some(Value::Obj(fields)) => fields
                .iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                .collect(),
            _ => BTreeMap::new(),
        };
        let dirty: Arc<std::sync::atomic::AtomicBool> = Default::default();
        let goals = super::goals::Tracker::new(doc.get("tracking"), dirty.clone());
        let pins = super::pins::Pins::new(doc.get("pins"), dirty.clone());
        let looks = super::chat_look::ChatLooks::new(doc.get("chat_looks"), dirty.clone());
        Store {
            path,
            accounts: Mutex::new(Accounts {
                main: account("twitch.main"),
                bot: account("twitch.bot"),
            }),
            counters: Arc::new(Mutex::new(counters)),
            viewers: Arc::new(Mutex::new(ViewerValues::from_json(doc.get("viewers")))),
            saved: Arc::new(Mutex::new(saved)),
            cooldowns: Mutex::new(whole_numbers("cooldowns")),
            dirty,
            goals: Arc::new(goals),
            pins: Arc::new(pins),
            chat_looks: Arc::new(looks),
            uses: Mutex::new(whole_numbers("uses")),
            write_lock: Mutex::new(()),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let _guard = self.write_lock.lock();
        let doc = {
            let accounts = self.accounts.lock();
            let twitch = json::obj([
                (
                    "main",
                    accounts
                        .main
                        .as_ref()
                        .map_or(Value::Null, TwitchAccount::to_json),
                ),
                (
                    "bot",
                    accounts
                        .bot
                        .as_ref()
                        .map_or(Value::Null, TwitchAccount::to_json),
                ),
            ]);
            let counters = Value::Obj(
                self.counters
                    .lock()
                    .iter()
                    .map(|(k, v)| (k.clone(), Value::Num(*v as f64)))
                    .collect(),
            );
            let whole_numbers = |map: &BTreeMap<String, u64>| {
                Value::Obj(
                    map.iter()
                        .map(|(k, v)| (k.clone(), Value::Num(*v as f64)))
                        .collect(),
                )
            };
            let saved = Value::Obj(
                self.saved
                    .lock()
                    .iter()
                    .map(|(k, v)| (k.clone(), json::str(v)))
                    .collect(),
            );
            json::obj([
                ("twitch", twitch),
                ("counters", counters),
                ("viewers", self.viewers.lock().to_json()),
                ("saved", saved),
                ("cooldowns", whole_numbers(&self.cooldowns.lock())),
                ("uses", whole_numbers(&self.uses.lock())),
                ("tracking", self.goals.state_json()),
                ("pins", self.pins.state_json()),
                ("chat_looks", self.chat_looks.saved_json()),
            ])
        };
        // On disk before the rename: after a power cut the file is the old
        // one or the new one, never a truncated one.
        let tmp = self.path.with_extension("json.tmp");
        let mut file = std::fs::File::create(&tmp)?;
        std::io::Write::write_all(&mut file, doc.to_json().as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_reloads_accounts_and_counters() {
        let scratch = crate::test_support::TestDir::new("ic-store");
        let dir = scratch.path().to_path_buf();
        let store = Store::open(&dir);
        store.accounts.lock().main = Some(TwitchAccount {
            login: "texaz".into(),
            user_id: "42".into(),
            access: "a".into(),
            refresh: "r".into(),
            expires_at_ms: 123,
        });
        store.counters.lock().insert("crashes".into(), 3);
        store.uses.lock().insert("i1".into(), 41);
        let paid = super::super::viewers::Change::Add(250);
        store.viewers.lock().apply("coins", "ana", paid).unwrap();
        store.saved.lock().insert("winner".into(), "Ana".into());
        store.cooldowns.lock().insert("i1#0#ana".into(), 99);
        let subs = json::parse(r#"{"id":"subs","name":"Subs","target":50}"#).unwrap();
        let subs = [super::super::goals::Goal::from_json(&subs).unwrap()];
        store.goals.configure(&subs, &[], 0);
        let seven = super::super::goals::GoalChange::Set(7);
        store.goals.change_goal("subs", seven).unwrap();
        let pin = super::super::pins::NewPin {
            text: "No scope",
            from: "",
            seconds: 0,
            on_stream: false,
            test: false,
        };
        store.pins.put(&pin, 5).unwrap();
        store.save().unwrap();

        let back = Store::open(&dir);
        assert_eq!(back.pins.to_json(), store.pins.to_json());
        assert_eq!(back.accounts.lock().main.as_ref().unwrap().login, "texaz");
        assert!(back.accounts.lock().bot.is_none());
        assert_eq!(back.counters.lock().get("crashes"), Some(&3));
        assert_eq!(back.uses.lock().get("i1"), Some(&41));
        assert_eq!(back.viewers.lock().get("coins", "ana"), 250);
        assert_eq!(back.saved.lock().get("winner").unwrap(), "Ana");
        assert_eq!(back.cooldowns.lock().get("i1#0#ana"), Some(&99));
        back.goals.configure(&subs, &[], 0);
        assert_eq!(back.goals.goal_text("subs").unwrap(), "7");
    }

    #[test]
    fn a_broken_file_starts_empty_and_is_kept_aside() {
        let scratch = crate::test_support::TestDir::new("ic-store-bad");
        let dir = scratch.path().to_path_buf();
        std::fs::write(dir.join(FILE_NAME), "{not json").unwrap();
        let store = Store::open(&dir);
        assert!(store.accounts.lock().main.is_none());
        assert!(store.counters.lock().is_empty());
        store.save().unwrap();
        let kept = dir.join(FILE_NAME).with_extension("json.bad");
        assert_eq!(std::fs::read_to_string(kept).unwrap(), "{not json");
    }
}
