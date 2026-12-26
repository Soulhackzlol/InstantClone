//! Chat votes: a question with a few answers, counted from the chats that
//! are this stream's (Twitch, Kick, YouTube, TikTok together).
//!
//! A "Chat vote" step opens one and waits for its result. A vote is a
//! message that says one answer, by name or number, however people write
//! it: "JETT!!", "2 2 2", "vote jett pls". One that says anything else too
//! is ordinary talk and never counts. One vote per viewer: another one
//! changes it. An overlay's Chat vote layer shows it live.

use super::alerts::{bare_words, one_line};
use crate::json::{self, Value};
use crate::sync::Mutex;
use std::collections::{BTreeSet, HashMap};
use tokio::sync::watch;

pub const MIN_ANSWERS: usize = 2;
pub const MAX_ANSWERS: usize = 6;
const MAX_ANSWER: usize = 40;
const MAX_QUESTION: usize = 100;
/// Viewers counted in one vote: past it their votes are left out rather
/// than growing the list for good.
const MAX_VOTERS: usize = 200_000;
/// How long the result stays for overlays once the vote is over.
const RESULT_MS: u64 = 12_000;
/// Longer than any chat takes to hand over a message sent at the last
/// second.
pub const LATE_MS: u64 = 2_500;
/// How long a vote whose time is up still belongs to the run that opened
/// it. That run closes it at once; past this it ended some other way.
const UNCLOSED_MS: u64 = 5_000;

struct Vote {
    /// Tells this vote from the one after it, for the run closing it.
    id: u64,
    /// The integration that asks.
    asker: String,
    closed: bool,
    question: String,
    answers: Vec<String>,
    /// Each answer as `bare_words`, for reading votes.
    names: Vec<Vec<String>>,
    /// Viewer (`platform:id`) to the answer they picked, until it closes.
    votes: HashMap<String, usize>,
    /// How many picked each answer. One each, so together the voters.
    counts: Vec<usize>,
    /// When the clock on stream reaches zero.
    ends_at_ms: u64,
    /// When counting stops: later by the delay, as viewers see that clock
    /// late.
    closes_at_ms: u64,
}

/// How a vote came out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally {
    /// The answer with the most votes: the first of them on a tie, blank
    /// when nobody voted.
    pub winner: String,
    pub votes: usize,
    pub total: usize,
    pub tie: bool,
}

impl Tally {
    pub fn percent(&self) -> usize {
        (self.votes * 100 + self.total / 2)
            .checked_div(self.total)
            .unwrap_or(0)
    }
}

#[derive(Default)]
struct Inner {
    now: Option<Vote>,
    last_id: u64,
    /// The integrations that may ask, once the engine has said which.
    askers: Option<BTreeSet<String>>,
}

#[derive(Default)]
pub struct Votes {
    inner: Mutex<Inner>,
    /// Bumped on each change, so feeds send it on at once.
    news: watch::Sender<u64>,
}

/// Words people put around their pick, which change nothing about it.
const AROUND_A_PICK: [&str; 28] = [
    "vote", "votes", "voting", "for", "i", "my", "is", "the", "a", "option", "number", "team",
    "go", "please", "pls", "plz", "voto", "vota", "votar", "por", "el", "la", "opcion", "numero",
    "equipo", "porfa", "porfi", "vamos",
];

/// The answers in `text`: one per line, or separated by commas or `|`.
/// The same one twice counts once.
pub fn answers_in(text: &str) -> Vec<String> {
    let mut answers: Vec<String> = Vec::new();
    for answer in text.split(['\n', ',', '|']) {
        let answer = one_line(answer, MAX_ANSWER);
        let known = |a: &String| a.to_lowercase() == answer.to_lowercase();
        if !answer.is_empty() && !answers.iter().any(known) {
            answers.push(answer);
        }
    }
    answers
}

impl Vote {
    /// Whether another vote has to wait for this one.
    fn is_running(&self, now_ms: u64) -> bool {
        let grace = if self.closed { 0 } else { UNCLOSED_MS };
        self.closes_at_ms + grace > now_ms
    }

    /// The answer `message` votes for.
    fn answer_in(&self, message: &str) -> Option<usize> {
        let said = message.trim().to_lowercase();
        let by_name = self.answers.iter().position(|a| a.to_lowercase() == said);
        by_name.or_else(|| {
            let words = bare_words(&said);
            match (said.is_empty(), words.is_empty()) {
                (true, _) => None,
                (_, true) => self.repeated_sign(&said),
                _ => self.only_answer(&words),
            }
        })
    }

    /// The one answer `words` name, once or over and over. None when they
    /// name two, or hold a word that belongs to no answer.
    fn only_answer(&self, words: &[String]) -> Option<usize> {
        let mut picked = None;
        let mut rest = words;
        while let [word, after @ ..] = rest {
            let named = self
                .names
                .iter()
                .enumerate()
                .filter(|(_, name)| !name.is_empty() && rest.starts_with(name))
                .max_by_key(|(_, name)| name.len());
            let number = || {
                let number: usize = word.parse().ok()?;
                (1..=self.answers.len())
                    .contains(&number)
                    .then(|| number - 1)
            };
            let answer = match named {
                Some((answer, name)) => {
                    rest = &rest[name.len()..];
                    Some(answer)
                }
                None => {
                    rest = after;
                    number()
                }
            };
            match answer {
                Some(answer) if picked.is_some_and(|p| p != answer) => return None,
                Some(answer) => picked = Some(answer),
                None if AROUND_A_PICK.contains(&word.as_str()) => {}
                None => return None,
            }
        }
        picked
    }

    /// The answer that is only signs ("👍") and all that `said` repeats.
    fn repeated_sign(&self, said: &str) -> Option<usize> {
        let is_all = |answer: &String| {
            !answer.is_empty() && said.replace(answer.as_str(), "").trim().is_empty()
        };
        self.answers.iter().position(is_all)
    }
}

impl Votes {
    fn changed(&self) {
        self.news.send_modify(|n| *n += 1);
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.news.subscribe()
    }

    /// Only these integrations ask from now on: the vote of one that was
    /// switched off or deleted leaves the stream at once, uncounted.
    pub fn allow(&self, askers: BTreeSet<String>) {
        let is_canceled = {
            let mut inner = self.inner.lock();
            let gone = inner.now.take_if(|v| !askers.contains(&v.asker));
            inner.askers = Some(askers);
            gone.is_some()
        };
        if is_canceled {
            self.changed();
        }
    }

    pub fn may_ask(&self, asker: &str) -> bool {
        let inner = self.inner.lock();
        inner.askers.as_ref().is_none_or(|all| all.contains(asker))
    }

    /// Whether the vote `id` is still the one on: not canceled (`allow`).
    fn is_on(&self, id: u64) -> bool {
        self.inner.lock().now.as_ref().is_some_and(|v| v.id == id)
    }

    /// Ends when the vote `id` is canceled.
    pub async fn canceled(&self, id: u64) {
        let mut news = self.news.subscribe();
        while self.is_on(id) {
            if news.changed().await.is_err() {
                return;
            }
        }
    }

    /// Open a vote for the integration `asker`: `show_ms` on the clock
    /// viewers see, and `extra_ms` more for the votes of those who see it
    /// late. Its id, for `close`.
    pub fn open(
        &self,
        asker: &str,
        question: &str,
        answers: Vec<String>,
        (show_ms, extra_ms): (u64, u64),
        now_ms: u64,
    ) -> Result<u64, String> {
        if !(MIN_ANSWERS..=MAX_ANSWERS).contains(&answers.len()) {
            return Err(format!(
                "a vote needs {MIN_ANSWERS} to {MAX_ANSWERS} answers, separated by commas"
            ));
        }
        let id = {
            let mut inner = self.inner.lock();
            if inner.now.as_ref().is_some_and(|v| v.is_running(now_ms)) {
                return Err("another vote is still running".to_string());
            }
            inner.last_id += 1;
            let id = inner.last_id;
            inner.now = Some(Vote {
                id,
                names: answers.iter().map(|a| bare_words(a)).collect(),
                asker: asker.to_string(),
                closed: false,
                counts: vec![0; answers.len()],
                question: one_line(question, MAX_QUESTION),
                answers,
                votes: HashMap::new(),
                ends_at_ms: now_ms + show_ms,
                closes_at_ms: now_ms + show_ms + extra_ms,
            });
            id
        };
        self.changed();
        Ok(id)
    }

    /// A message in one of this stream's chats: a vote, when it is one.
    /// `viewer` is what tells them apart there: their id, or their login.
    pub fn heard(&self, platform: &str, viewer: &str, message: &str, now_ms: u64) {
        let changed = {
            let mut inner = self.inner.lock();
            let Some(vote) = inner.now.as_mut().filter(|v| v.closes_at_ms > now_ms) else {
                return;
            };
            let Some(picked) = vote.answer_in(message) else {
                return;
            };
            let voter = format!("{platform}:{viewer}");
            if vote.votes.len() >= MAX_VOTERS && !vote.votes.contains_key(&voter) {
                return;
            }
            let before = vote.votes.insert(voter, picked);
            if let Some(before) = before {
                vote.counts[before] -= 1;
            }
            vote.counts[picked] += 1;
            before != Some(picked)
        };
        if changed {
            self.changed();
        }
    }

    /// End the vote `id` now and count it. Nothing when another took its
    /// place.
    pub fn close(&self, id: u64, now_ms: u64) -> Tally {
        let tally = {
            let mut inner = self.inner.lock();
            let Some(vote) = inner.now.as_mut().filter(|v| v.id == id) else {
                return Tally::default();
            };
            vote.ends_at_ms = vote.ends_at_ms.min(now_ms);
            vote.closes_at_ms = now_ms;
            vote.closed = true;
            // Who voted for what is of no use from here on.
            vote.votes = HashMap::new();
            let counts = &vote.counts;
            let most = counts.iter().copied().max().unwrap_or(0);
            let first = counts.iter().position(|c| *c == most && most > 0);
            Tally {
                winner: first.map_or_else(String::new, |i| vote.answers[i].clone()),
                votes: most,
                total: counts.iter().sum(),
                tie: most > 0 && counts.iter().filter(|c| **c == most).count() > 1,
            }
        };
        self.changed();
        tally
    }

    /// What an overlay draws: the vote on now, or the one that just ended.
    /// Counts only, never who voted.
    pub fn to_json(&self, now_ms: u64) -> Value {
        let inner = self.inner.lock();
        let Some(vote) = inner
            .now
            .as_ref()
            .filter(|v| v.closes_at_ms + RESULT_MS > now_ms)
        else {
            return Value::Null;
        };
        let answers = vote.answers.iter().zip(&vote.counts);
        let answers = answers.map(|(text, votes)| {
            json::obj([
                ("text", json::str(text)),
                ("votes", Value::Num(*votes as f64)),
            ])
        });
        json::obj([
            ("question", json::str(&vote.question)),
            ("answers", Value::Arr(answers.collect())),
            (
                "total",
                Value::Num(vote.counts.iter().sum::<usize>() as f64),
            ),
            ("ends_at_ms", Value::Num(vote.ends_at_ms as f64)),
            ("over", Value::Bool(vote.closes_at_ms <= now_ms)),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(votes: &Votes, answers: &str) -> Result<u64, String> {
        let clock = (30_000, 5_000);
        votes.open("asker", "Which agent?", answers_in(answers), clock, 1_000)
    }

    #[test]
    fn answers_are_split_and_told_apart() {
        assert_eq!(answers_in("Jett, Reyna,jett,"), ["Jett", "Reyna"]);
        assert_eq!(
            answers_in("Red Bull\nWater | Tea"),
            ["Red Bull", "Water", "Tea"]
        );
        let votes = Votes::default();
        assert!(open(&votes, "only one").is_err());
        assert!(open(&votes, "a,b,c,d,e,f,g").is_err());
    }

    /// A number or the answer's own words, one per viewer, the last one
    /// counting; talk isn't a vote, and neither is a number past the list.
    #[test]
    fn each_viewer_votes_once_on_every_platform() {
        let votes = Votes::default();
        let id = open(&votes, "Jett, Reyna, Sova").unwrap();
        for (platform, login, said) in [
            ("twitch", "ana", "1"),
            ("kick", "ana", "2"),
            ("youtube", "bo", " reyna "),
            ("twitch", "cy", "3"),
            ("twitch", "cy", "!2"),
            ("twitch", "dan", "1 more round"),
            ("twitch", "eve", "4"),
            ("twitch", "fay", "0"),
        ] {
            votes.heard(platform, login, said, 2_000);
        }
        let tally = votes.close(id, 36_000);
        assert_eq!(tally.winner, "Reyna");
        assert_eq!((tally.votes, tally.total, tally.tie), (3, 4, false));
        assert_eq!(tally.percent(), 75);
    }

    /// The clock on stream ends before the count does: with a delay on,
    /// viewers see it late. The result then stays up for a moment.
    /// A vote counts however it is written, and talk about it never does.
    #[test]
    fn a_vote_is_read_the_way_people_write_it() {
        for (answers, message, picked) in [
            ("Jett, Reyna", "JETT!!", Some(0)),
            ("Jett, Reyna", "jett jett jett", Some(0)),
            ("Jett, Reyna", "voto Reyna porfa", Some(1)),
            ("Jett, Reyna", "2 2 2", Some(1)),
            ("Jett, Reyna", "2️⃣", Some(1)),
            ("Jett, Reyna", "1, jett", Some(0)),
            ("Jett, Reyna", "option #2.", Some(1)),
            ("Jett, Reyna", "jett or reyna?", None),
            ("Jett, Reyna", "1 2", None),
            ("Jett, Reyna", "not jett", None),
            ("Jett, Reyna", "3", None),
            ("Jett, Reyna", "vote", None),
            ("Jett, Reyna", "", None),
            ("¡Sí!, No", "si", Some(0)),
            ("Sí, No", "SÍ SÍ", Some(0)),
            ("Go, Stop", "go go", Some(0)),
            ("Red Bull, Red", "red bull", Some(0)),
            ("Red Bull, Red", "red red", Some(1)),
            ("3, 5", "3", Some(0)),
            ("👍, 👎", "👎👎👎", Some(1)),
            ("👍, 👎", "👍 👎", None),
        ] {
            let votes = Votes::default();
            open(&votes, answers).unwrap();
            let inner = votes.inner.lock();
            let vote = inner.now.as_ref().unwrap();
            assert_eq!(vote.answer_in(message), picked, "{message:?} for {answers}");
        }
    }

    #[test]
    fn votes_count_until_late_viewers_have_seen_the_clock_end() {
        let votes = Votes::default();
        let id = open(&votes, "yes, no").unwrap();
        assert!(open(&votes, "a, b").is_err(), "one at a time");
        votes.heard("twitch", "ana", "yes", 33_000);
        votes.heard("twitch", "bo", "no", 36_001);
        let shown = votes.to_json(33_000);
        assert_eq!(shown.u64_or("ends_at_ms", 0), 31_000);
        assert!(!shown.bool_or("over", true));
        let tally = votes.close(id, 36_100);
        assert_eq!((tally.votes, tally.total), (1, 1));
        assert!(votes.to_json(36_200).bool_or("over", false));
        assert_eq!(votes.to_json(36_200).u64_or("total", 0), 1, "still told");
        assert_eq!(votes.to_json(36_100 + RESULT_MS), Value::Null);
        assert!(open(&votes, "a, b").is_err(), "opened at 1 s, not over yet");
        let next = votes
            .open("asker", "Next?", answers_in("a, b"), (1_000, 0), 40_000)
            .unwrap();
        assert_eq!(votes.close(next, 41_000), Tally::default(), "nobody voted");
    }

    /// Switched off or deleted, an integration's vote is gone at once and
    /// another can open; saving anything else leaves it alone.
    #[test]
    fn a_vote_goes_with_its_integration() {
        let only = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
        let votes = Votes::default();
        votes.allow(only(&["asker", "other"]));
        let id = open(&votes, "a, b").unwrap();
        votes.allow(only(&["asker"]));
        assert!(votes.is_on(id));
        votes.allow(only(&["other"]));
        assert_eq!(votes.to_json(2_000), Value::Null);
        assert!(!votes.may_ask("asker"));
        let next = votes
            .open("other", "Q", answers_in("c, d"), (1_000, 0), 2_000)
            .unwrap();
        votes.heard("twitch", "ana", "1", 2_100);
        assert_eq!(votes.close(id, 2_200), Tally::default(), "not its vote");
        assert_eq!(votes.close(next, 2_300).votes, 1);
    }

    /// The run that opened a vote always gets to close it, and never closes
    /// the one after it. One whose run ended some other way makes way.
    #[test]
    fn a_vote_is_closed_only_by_its_own_run() {
        let votes = Votes::default();
        let open_at = |now| votes.open("asker", "Q", answers_in("a, b"), (1_000, 0), now);
        let first = open_at(0).unwrap();
        votes.heard("twitch", "ana", "1", 500);
        assert!(open_at(1_000).is_err(), "its run is about to close it");
        assert_eq!(votes.close(first, 1_010).votes, 1);
        let second = open_at(1_010).unwrap();
        votes.heard("twitch", "bo", "2", 1_500);
        assert_eq!(votes.close(first, 1_600), Tally::default());
        assert!(!votes.to_json(1_700).bool_or("over", true));
        assert!(open_at(2_010 + UNCLOSED_MS).is_ok(), "nobody closed it");
        assert_eq!(votes.close(second, 9_000), Tally::default());
    }
}
