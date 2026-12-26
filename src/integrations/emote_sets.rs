//! Emotes from 7TV, BetterTTV and FrankerFaceZ: the ones most Twitch and
//! Kick chats use besides the platform's own. Chat views show them as
//! pictures, like the platform's own emotes.
//!
//! A channel's sets load the first time one of its lines is heard (the
//! line itself shows them once they are in), then again every hour. The
//! global sets load once with the first channel. Nothing loads for a chat
//! no one opens: no line, no request.

use super::chat_log::{push_emote, Emote};
use super::chats::net::Request;
use crate::json::{self, Value};
use crate::sync::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long a channel's sets are kept before they load again.
const REFRESH: Duration = Duration::from_secs(60 * 60);
/// How long before a set that failed to load is tried again.
const RETRY: Duration = Duration::from_secs(5 * 60);
/// Channels kept at once: the streamer's own and a few extra chats.
const MAX_ROOMS: usize = 32;
/// A big channel's 7TV set runs to a few megabytes.
const MAX_ANSWER: usize = 8 * 1024 * 1024;
/// Global sets, under this key in `rooms`.
const GLOBAL: &str = "global";

/// Fields nothing here reads: every size of each picture, who made it.
/// Unpacked, a big set of them takes ten times its size in memory.
const UNREAD: &[&str] = &["data", "host", "owner", "user", "urls", "animated"];

type Names = HashMap<String, String>;
/// Reads one service's answer into names and pictures.
type ReadSet = fn(&Value) -> Vec<(String, String)>;

#[derive(Default)]
pub struct EmoteSets {
    rooms: Mutex<HashMap<String, Room>>,
}

struct Room {
    emotes: Arc<Names>,
    /// When it last loaded (or started to), to know when to load again.
    since: Instant,
    /// Kept until then: a failed load waits less.
    keep: Duration,
}

impl EmoteSets {
    /// Pictures for the words in `text` that the room's sets know, after
    /// the ones already in `emotes` (the platform's own win). `room` is
    /// `twitch:<channel id>` or `kick:<user id>`; any other line gets none.
    pub fn add_to(self: &Arc<Self>, room: &str, text: &str, emotes: &mut Vec<Emote>) {
        if room_source(room).is_none() {
            return;
        }
        let (channel, global) = {
            let mut rooms = self.rooms.lock();
            (self.ready(&mut rooms, room), self.ready(&mut rooms, GLOBAL))
        };
        for word in text.split_whitespace() {
            let url = channel.get(word).or_else(|| global.get(word));
            if let Some(url) = url {
                push_emote(emotes, Emote::new(word, url.clone()));
            }
        }
    }

    /// The room's emotes as loaded so far, starting a load when there are
    /// none yet or they are due again.
    fn ready(self: &Arc<Self>, rooms: &mut HashMap<String, Room>, room: &str) -> Arc<Names> {
        if let Some(have) = rooms.get(room) {
            if have.since.elapsed() < have.keep {
                return have.emotes.clone();
            }
        }
        // Without a runtime (a test), nothing loads.
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return Arc::default();
        };
        let emotes = rooms
            .get(room)
            .map(|r| r.emotes.clone())
            .unwrap_or_default();
        if rooms.len() >= MAX_ROOMS && !rooms.contains_key(room) {
            forget_oldest(rooms);
        }
        // Marked as loading: lines meanwhile don't start another.
        rooms.insert(
            room.to_string(),
            Room {
                emotes: emotes.clone(),
                since: Instant::now(),
                keep: REFRESH,
            },
        );
        let sets = self.clone();
        let room = room.to_string();
        runtime.spawn(async move {
            let loaded = load(&room).await;
            sets.loaded(&room, loaded);
        });
        emotes
    }

    fn loaded(&self, room: &str, loaded: Result<Names, String>) {
        let mut rooms = self.rooms.lock();
        let Some(entry) = rooms.get_mut(room) else {
            return;
        };
        match loaded {
            Ok(names) => entry.emotes = Arc::new(names),
            Err(why) => {
                log_line!("[chat] emotes for {room} didn't load: {why}");
                entry.keep = RETRY;
            }
        }
    }
}

fn forget_oldest(rooms: &mut HashMap<String, Room>) {
    let oldest = rooms
        .iter()
        .filter(|(key, _)| key.as_str() != GLOBAL)
        .min_by_key(|(_, room)| room.since)
        .map(|(key, _)| key.clone());
    if let Some(oldest) = oldest {
        rooms.remove(&oldest);
    }
}

/// `twitch:123` as ("twitch", "123"), for a room the sets know.
fn room_source(room: &str) -> Option<(&str, &str)> {
    if room == GLOBAL {
        return Some((GLOBAL, ""));
    }
    let (platform, id) = room.split_once(':')?;
    let id_ok = !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    (id_ok && matches!(platform, "twitch" | "kick")).then_some((platform, id))
}

/// Every set a room has. One that answers "none here" adds nothing; one
/// that can't be reached fails the load, so it is tried again sooner.
async fn load(room: &str) -> Result<Names, String> {
    let mut names = Names::new();
    let sources: Vec<(String, ReadSet)> = match room_source(room) {
        Some((GLOBAL, _)) => vec![
            (format!("{SEVEN_TV}/emote-sets/global"), seven_tv_set),
            (format!("{BTTV}/cached/emotes/global"), bttv_list),
            (format!("{FFZ}/set/global"), ffz_sets),
        ],
        Some(("twitch", id)) => vec![
            (format!("{SEVEN_TV}/users/twitch/{id}"), seven_tv_user),
            (format!("{BTTV}/cached/users/twitch/{id}"), bttv_user),
            (format!("{FFZ}/room/id/{id}"), ffz_sets),
        ],
        Some(("kick", id)) => vec![(format!("{SEVEN_TV}/users/kick/{id}"), seven_tv_user)],
        _ => return Ok(names),
    };
    // 7TV first: where two sets share a name, the first one wins.
    for (url, read) in sources {
        for (name, picture) in fetch(&url).await?.as_ref().map(read).unwrap_or_default() {
            names.entry(name).or_insert(picture);
        }
    }
    Ok(names)
}

const SEVEN_TV: &str = "https://7tv.io/v3";
const BTTV: &str = "https://api.betterttv.net/3";
const FFZ: &str = "https://api.frankerfacez.com/v1";

/// The answer, or None when the service has no sets for this channel.
async fn fetch(url: &str) -> Result<Option<Value>, String> {
    let answer = Request::new(url.to_string(), MAX_ANSWER)
        .header("User-Agent", super::chats::net::APP)
        .header("Accept", "application/json")
        .send("an emote service")
        .await?;
    match answer.status {
        200 => json::parse_without(&answer.text(), UNREAD)
            .map(Some)
            .map_err(|_| format!("{url} sent something unreadable")),
        404 => Ok(None),
        status => Err(format!("{url} answered {status}")),
    }
}

fn picture_id_ok(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// A 7TV set's emotes: `{"emotes":[{"name","id"}]}`.
fn seven_tv_set(set: &Value) -> Vec<(String, String)> {
    let emotes = set.get("emotes").and_then(Value::as_array).unwrap_or(&[]);
    emotes
        .iter()
        .map(|e| (e.str_or("name", ""), e.str_or("id", "")))
        .filter(|(_, id)| picture_id_ok(id))
        .map(|(name, id)| {
            (
                name.to_string(),
                format!("https://cdn.7tv.app/emote/{id}/2x.webp"),
            )
        })
        .collect()
}

/// A 7TV user: the set they use now.
fn seven_tv_user(user: &Value) -> Vec<(String, String)> {
    user.get("emote_set").map(seven_tv_set).unwrap_or_default()
}

/// BetterTTV's list: `[{"id","code"}]`.
fn bttv_list(list: &Value) -> Vec<(String, String)> {
    list.as_array()
        .unwrap_or(&[])
        .iter()
        .map(|e| (e.str_or("code", ""), e.str_or("id", "")))
        .filter(|(_, id)| picture_id_ok(id))
        .map(|(name, id)| {
            (
                name.to_string(),
                format!("https://cdn.betterttv.net/emote/{id}/2x"),
            )
        })
        .collect()
}

/// A BetterTTV channel: its own emotes and the ones it shares in.
fn bttv_user(user: &Value) -> Vec<(String, String)> {
    let mut emotes = user.get("channelEmotes").map(bttv_list).unwrap_or_default();
    emotes.extend(user.get("sharedEmotes").map(bttv_list).unwrap_or_default());
    emotes
}

/// FrankerFaceZ's sets (a room's, or the global ones): each set's
/// `emoticons`, `[{"id","name"}]`. The global answer names which sets
/// everyone gets in `default_sets`; a room's are all its own.
fn ffz_sets(answer: &Value) -> Vec<(String, String)> {
    let defaults: Option<Vec<String>> =
        answer
            .get("default_sets")
            .and_then(Value::as_array)
            .map(|ids| {
                ids.iter()
                    .filter_map(Value::as_f64)
                    .map(|id| (id as u64).to_string())
                    .collect()
            });
    let Some(Value::Obj(sets)) = answer.get("sets") else {
        return Vec::new();
    };
    sets.iter()
        .filter(|(id, _)| defaults.as_ref().is_none_or(|d| d.contains(id)))
        .flat_map(|(_, set)| {
            set.get("emoticons")
                .and_then(Value::as_array)
                .unwrap_or(&[])
        })
        .map(|e| (e.str_or("name", ""), e.u64_or("id", 0)))
        .filter(|(_, id)| *id > 0)
        .map(|(name, id)| {
            (
                name.to_string(),
                format!("https://cdn.frankerfacez.com/emote/{id}/2"),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_service_answer_reads_into_names_and_pictures() {
        let seven = json::parse_without(
            r#"{"user":{"id":"9"},"emote_set":{"emotes":[
               {"name":"peepoClap","data":{"name":"other","id":"x"},"id":"01FNEXWQJG000FZADBM40VPG4E"},
               {"name":"bad","id":"../x"}]}}"#,
            UNREAD,
        )
        .unwrap();
        assert_eq!(
            seven_tv_user(&seven),
            [(
                "peepoClap".to_string(),
                "https://cdn.7tv.app/emote/01FNEXWQJG000FZADBM40VPG4E/2x.webp".to_string()
            )]
        );
        let bttv = json::parse_without(
            r#"{"channelEmotes":[{"id":"5ada077451d4120ea3918426","code":"blobDance"}],
                "sharedEmotes":[{"id":"566ca04265dbbdab32ec054a","code":"cdL","user":{"id":"1"}}]}"#,
            UNREAD,
        )
        .unwrap();
        let names: Vec<String> = bttv_user(&bttv).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["blobDance", "cdL"]);
        let ffz = json::parse_without(
            r#"{"default_sets":[3],"sets":{"3":{"emoticons":[{"id":25927,"name":"CatBag"}]},
                "99":{"emoticons":[{"id":1,"name":"NotForEveryone"}]}}}"#,
            UNREAD,
        )
        .unwrap();
        assert_eq!(
            ffz_sets(&ffz),
            [(
                "CatBag".to_string(),
                "https://cdn.frankerfacez.com/emote/25927/2".to_string()
            )]
        );
    }

    #[test]
    fn only_twitch_and_kick_rooms_have_sets() {
        assert_eq!(room_source("twitch:71092938"), Some(("twitch", "71092938")));
        assert_eq!(room_source("kick:668"), Some(("kick", "668")));
        assert_eq!(room_source("youtube:UC1"), None);
        assert_eq!(room_source("twitch:../x"), None);
        assert_eq!(room_source(""), None);
    }

    #[test]
    fn known_words_get_pictures_after_the_platforms_own() {
        let sets = Arc::new(EmoteSets::default());
        let mut names = Names::new();
        names.insert("KEKW".into(), "https://cdn.7tv.app/emote/A1/2x.webp".into());
        names.insert(
            "Kappa".into(),
            "https://cdn.7tv.app/emote/B2/2x.webp".into(),
        );
        sets.rooms.lock().insert(
            "twitch:1".into(),
            Room {
                emotes: Arc::new(names),
                since: Instant::now(),
                keep: REFRESH,
            },
        );
        let twitch_kappa = "https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/2.0";
        let mut emotes = vec![Emote::new("Kappa", twitch_kappa.into()).unwrap()];
        sets.add_to("twitch:1", "Kappa KEKW KEKW hi", &mut emotes);
        let got: Vec<(&str, &str)> = emotes
            .iter()
            .map(|e| (e.name.as_str(), e.url.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("Kappa", twitch_kappa),
                ("KEKW", "https://cdn.7tv.app/emote/A1/2x.webp")
            ]
        );
        let mut none = Vec::new();
        sets.add_to("youtube:x", "KEKW", &mut none);
        assert!(none.is_empty(), "a YouTube line gets no Twitch sets");
    }
}
