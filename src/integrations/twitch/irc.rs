//! Twitch chat over IRC (TLS, port 6697).
//!
//! IRC is line-based and runs over the TLS stack the crate already links,
//! so chat needs no websocket dependency. One connection per account:
//! the streamer's reads chat and posts, a bot account only posts.
//!
//! The connection lives until the stop signal fires. It reconnects on its
//! own with a growing backoff, answers PINGs, and paces sends under
//! Twitch's limit so a busy integration never gets the account muted.

use crate::integrations::chat_log::{push_emote, Emote, Removed};
use crate::sync::Mutex;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, watch};

const HOST: &str = "irc.chat.twitch.tv";
const PORT: u16 = 6697;
/// Twitch's limit for a regular account: 20 messages per 30 seconds.
const SEND_WINDOW: Duration = Duration::from_secs(30);
const SEND_LIMIT: usize = 20;
const MAX_BACKOFF: Duration = Duration::from_secs(60);
/// A connection that stays up this long resets the backoff.
const STABLE: Duration = Duration::from_secs(60);
/// No line from Twitch for this long means the socket is dead.
const READ_TIMEOUT: Duration = Duration::from_secs(360);

/// A chat message as integrations see it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatMessage {
    pub id: String,
    /// The platform's id for who sent it, empty where it gives none.
    pub user_id: String,
    pub user_login: String,
    pub display_name: String,
    pub text: String,
    pub is_broadcaster: bool,
    pub is_mod: bool,
    pub is_vip: bool,
    pub is_sub: bool,
    /// Sent in a partner channel during a Shared Chat session: Twitch
    /// shows it here too, tagged with the room it came from.
    pub from_shared_chat: bool,
    /// The emotes in `text`, for chat views to show as pictures.
    pub emotes: Vec<Emote>,
    /// Whose 7TV, BetterTTV and FrankerFaceZ emotes it may use:
    /// `twitch:<channel id>` or `kick:<user id>`, empty elsewhere.
    pub room: String,
    /// The colour they gave their name, as the platform says it; empty
    /// where it has none.
    pub color: String,
    /// The name of who this message answers, empty when nobody.
    pub reply_to: String,
    /// The first message this viewer ever sent here, where the platform
    /// says so.
    pub is_first: bool,
    /// Sent by a bot, where the platform says so.
    pub is_bot: bool,
    /// What came with the message, if it is more than talk.
    pub event: Option<ChatEvent>,
}

/// Something a viewer did that chat shows: a sub, a gift, money, a raid,
/// a channel points reward or a follow. Chat overlays draw these.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatEvent {
    /// `subev`, `gift`, `paid`, `raid`, `points` or `follow`.
    pub kind: &'static str,
    /// Months, gifts or people, as the kind counts them; 0 when unknown.
    pub count: u64,
    /// Money as the platform writes it (`5,00 €`, `100 bits`).
    pub amount: String,
    /// The gift's or the reward's name.
    pub what: String,
}

/// What a chat tells the engine: a message, something that happened without
/// being one (a raid, a gift: only chat overlays show it), or that a
/// moderator took some down.
#[derive(Clone, Debug, PartialEq)]
pub enum ChatNews {
    Said(ChatMessage),
    Happened(ChatMessage),
    Removed(Removed),
}

/// Longest a chat waits to hand over a removal when the engine is behind:
/// a lost one would leave a banned message on screen.
const REMOVAL_WAIT: Duration = Duration::from_secs(2);

/// Hand the engine a chat's news. A full queue drops a message (a stalled
/// engine must not stall chat), and holds a removal for a moment.
pub(crate) async fn tell<T>(out: &mpsc::Sender<T>, news: T, is_removal: bool) {
    if is_removal {
        let _ = tokio::time::timeout(REMOVAL_WAIT, out.send(news)).await;
    } else {
        let _ = out.try_send(news);
    }
}

/// A line to post, optionally as a reply. `delivery` hears what became of
/// it: Twitch confirms a posted message (USERSTATE) and says why it refused
/// one (a NOTICE: slow mode, a duplicate, a ban...).
pub struct Outgoing {
    pub text: String,
    /// The channel to post in; `None` for the logged-in one.
    pub channel: Option<String>,
    pub reply_to: Option<String>,
    pub delivery: Option<std::sync::mpsc::SyncSender<Delivery>>,
}

/// What became of an outgoing message, in the order it happens.
#[derive(Debug, PartialEq, Eq)]
pub enum Delivery {
    /// Written to the connection, past the rate limit.
    Written,
    Posted,
    /// Twitch refused it; its own words for why.
    Refused(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ChatState {
    #[default]
    Off,
    Connecting,
    Connected,
    /// Twitch refused the token; the manager refreshes it and restarts us.
    AuthFailed,
    Error(String),
}

/// What a connection needs to log in.
#[derive(Clone)]
pub struct Login {
    pub login: String,
    /// Shared with the manager, which swaps in each refreshed token: a
    /// reconnect hours later must not log in with the one we started with.
    pub token: Arc<Mutex<String>>,
    /// Channel to join (the streamer's login).
    pub channel: String,
}

/// Run one account's chat connection until `stop` flips to true.
/// `incoming` is `None` for a send-only (bot) connection.
pub async fn run(
    login: Login,
    incoming: Option<mpsc::Sender<ChatNews>>,
    mut outgoing: mpsc::Receiver<Outgoing>,
    state: Arc<Mutex<ChatState>>,
    mut stop: watch::Receiver<bool>,
) {
    let mut backoff = Duration::from_secs(1);
    let mut sent: VecDeque<Instant> = VecDeque::new();
    loop {
        if *stop.borrow() {
            break;
        }
        *state.lock() = ChatState::Connecting;
        let started = Instant::now();
        let result = session(
            &login,
            incoming.as_ref(),
            &mut outgoing,
            &state,
            &mut stop,
            &mut sent,
        )
        .await;
        if *stop.borrow() {
            break;
        }
        match result {
            Err(SessionEnd::AuthFailed) => {
                *state.lock() = ChatState::AuthFailed;
                return;
            }
            Err(SessionEnd::Io(e)) => *state.lock() = ChatState::Error(e),
            Ok(()) => {}
        }
        if started.elapsed() >= STABLE {
            backoff = Duration::from_secs(1);
        }
        tokio::select! {
            _ = tokio::time::sleep(backoff) => {}
            _ = stop.changed() => {}
        }
        backoff = (backoff * 2).min(MAX_BACKOFF);
    }
    // No state write here: whoever stopped us owns the state now.
}

enum SessionEnd {
    AuthFailed,
    Io(String),
}

async fn session(
    login: &Login,
    incoming: Option<&mpsc::Sender<ChatNews>>,
    outgoing: &mut mpsc::Receiver<Outgoing>,
    state: &Arc<Mutex<ChatState>>,
    stop: &mut watch::Receiver<bool>,
    sent: &mut VecDeque<Instant>,
) -> Result<(), SessionEnd> {
    let io = |e: std::io::Error| SessionEnd::Io(e.to_string());
    // Messages written and not yet confirmed or refused, oldest first:
    // Twitch answers each in the order it was sent.
    let mut awaiting: VecDeque<std::sync::mpsc::SyncSender<Delivery>> = VecDeque::new();
    let tcp = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect((HOST, PORT)))
        .await
        .map_err(|_| SessionEnd::Io("Twitch chat did not answer".to_string()))?
        .map_err(io)?;
    let connector = native_tls::TlsConnector::new().map_err(|e| SessionEnd::Io(e.to_string()))?;
    let tls = tokio_native_tls::TlsConnector::from(connector)
        .connect(HOST, tcp)
        .await
        .map_err(|e| SessionEnd::Io(format!("TLS: {e}")))?;
    let (reader, mut writer) = tokio::io::split(tls);
    let mut lines = BufReader::new(reader).lines();

    let channel = login.channel.to_lowercase();
    let hello = format!(
        "CAP REQ :twitch.tv/tags twitch.tv/commands\r\nPASS oauth:{}\r\nNICK {}\r\nJOIN #{}\r\n",
        login.token.lock(),
        login.login.to_lowercase(),
        channel
    );
    writer.write_all(hello.as_bytes()).await.map_err(io)?;

    loop {
        tokio::select! {
            line = tokio::time::timeout(READ_TIMEOUT, lines.next_line()) => {
                let line = match line {
                    Ok(Ok(Some(line))) => line,
                    Ok(Ok(None)) => return Err(SessionEnd::Io("Twitch closed the chat connection".into())),
                    Ok(Err(e)) => return Err(io(e)),
                    Err(_) => return Err(SessionEnd::Io("chat went quiet; reconnecting".into())),
                };
                let msg = parse_line(&line);
                match msg.command {
                    "PING" => {
                        let pong = format!("PONG :{}\r\n", msg.trailing);
                        writer.write_all(pong.as_bytes()).await.map_err(io)?;
                    }
                    "001" => *state.lock() = ChatState::Connected,
                    "NOTICE" if is_auth_failure(msg.trailing) => return Err(SessionEnd::AuthFailed),
                    "RECONNECT" => return Ok(()),
                    "USERSTATE" | "NOTICE" => {
                        if let Some(outcome) = delivery_for(&msg) {
                            if let Some(waiting) = awaiting.pop_front() {
                                let _ = waiting.try_send(outcome);
                            }
                        }
                    }
                    _ => {
                        if let (Some(tx), Some(news)) = (incoming, chat_news(&msg)) {
                            let is_removal = matches!(news, ChatNews::Removed(_));
                            tell(tx, news, is_removal).await;
                        }
                    }
                }
            }
            out = outgoing.recv() => {
                let Some(out) = out else { return Ok(()) };
                pace(sent).await;
                let line = privmsg_line(out.channel.as_deref().unwrap_or(&channel), &out);
                writer.write_all(line.as_bytes()).await.map_err(io)?;
                if let Some(delivery) = out.delivery {
                    let _ = delivery.try_send(Delivery::Written);
                    awaiting.push_back(delivery);
                }
            }
            _ = stop.changed() => return Ok(()),
        }
    }
}

/// Wait until one more message fits in Twitch's rate window.
async fn pace(sent: &mut VecDeque<Instant>) {
    loop {
        while sent.front().is_some_and(|t| t.elapsed() >= SEND_WINDOW) {
            sent.pop_front();
        }
        if sent.len() < SEND_LIMIT {
            sent.push_back(Instant::now());
            return;
        }
        let oldest = *sent.front().expect("window is full");
        tokio::time::sleep(SEND_WINDOW.saturating_sub(oldest.elapsed())).await;
    }
}

fn privmsg_line(channel: &str, out: &Outgoing) -> String {
    let text: String = out
        .text
        .chars()
        .filter(|c| *c != '\r' && *c != '\n')
        .collect();
    match &out.reply_to {
        Some(id) if valid_msg_id(id) => {
            format!("@reply-parent-msg-id={id} PRIVMSG #{channel} :{text}\r\n")
        }
        _ => format!("PRIVMSG #{channel} :{text}\r\n"),
    }
}

fn valid_msg_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// The answer to a message we sent, if this line is one: USERSTATE follows
/// a posted message, and a NOTICE with a `msg_*` id refuses one.
fn delivery_for(line: &Line) -> Option<Delivery> {
    match line.command {
        "USERSTATE" => Some(Delivery::Posted),
        "NOTICE" if line.tag("msg-id").starts_with("msg_") => {
            Some(Delivery::Refused(line.trailing.to_string()))
        }
        _ => None,
    }
}

fn is_auth_failure(text: &str) -> bool {
    let t = text.to_ascii_lowercase();
    t.contains("login authentication failed") || t.contains("improperly formatted auth")
}

/// One IRC line, split into its parts. Borrowed from the line.
#[derive(Debug, Default, PartialEq)]
pub struct Line<'a> {
    pub tags: Vec<(&'a str, String)>,
    pub nick: &'a str,
    pub command: &'a str,
    pub target: &'a str,
    pub trailing: &'a str,
}

impl Line<'_> {
    fn tag(&self, name: &str) -> &str {
        self.tags
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    }
}

pub fn parse_line(line: &str) -> Line<'_> {
    let mut rest = line.trim_end_matches(['\r', '\n']);
    let mut out = Line::default();
    if let Some(tagged) = rest.strip_prefix('@') {
        let (tags, after) = tagged.split_once(' ').unwrap_or((tagged, ""));
        out.tags = tags
            .split(';')
            .filter_map(|kv| {
                let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
                (!k.is_empty()).then(|| (k, unescape_tag(v)))
            })
            .collect();
        rest = after;
    }
    if let Some(prefixed) = rest.strip_prefix(':') {
        let (prefix, after) = prefixed.split_once(' ').unwrap_or((prefixed, ""));
        out.nick = prefix.split('!').next().unwrap_or("");
        rest = after;
    }
    let (head, trailing) = match rest.split_once(" :") {
        Some((head, trailing)) => (head, trailing),
        None => (rest, ""),
    };
    let mut parts = head.split(' ').filter(|p| !p.is_empty());
    out.command = parts.next().unwrap_or("");
    out.target = parts.next().unwrap_or("");
    out.trailing = trailing;
    if out.command == "PING" && out.trailing.is_empty() {
        out.trailing = out.target;
    }
    out
}

/// IRCv3 tag value escapes.
fn unescape_tag(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some(':') => out.push(';'),
            Some('s') => out.push(' '),
            Some('r') => out.push('\r'),
            Some('n') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// What a line says about the chat, if anything: a message, one deleted
/// (CLEARMSG), or a viewer's or everyone's cleared (CLEARCHAT).
pub(crate) fn chat_news(line: &Line) -> Option<ChatNews> {
    let removed = match line.command {
        "PRIVMSG" => return chat_message(line).map(ChatNews::Said),
        "USERNOTICE" => return notice(line).map(ChatNews::Happened),
        "CLEARMSG" => Removed::Message(line.tag("target-msg-id").to_string()),
        "CLEARCHAT" if line.trailing.is_empty() => Removed::Everything,
        "CLEARCHAT" => Removed::From {
            id: line.tag("target-user-id").to_string(),
            login: line.trailing.to_string(),
        },
        _ => return None,
    };
    Some(ChatNews::Removed(removed))
}

fn chat_message(line: &Line) -> Option<ChatMessage> {
    if line.trailing.is_empty() {
        return None;
    }
    Some(ChatMessage {
        event: match (line.tag("bits"), line.tag("custom-reward-id")) {
            ("", "") => None,
            ("", _) => Some(ChatEvent {
                kind: "points",
                ..ChatEvent::default()
            }),
            (bits, _) => Some(ChatEvent {
                kind: "paid",
                amount: format!("{bits} bits"),
                ..ChatEvent::default()
            }),
        },
        ..spoken(line, line.nick)
    })
}

/// A sub, a gift or a raid, with the words its viewer added to it.
fn notice(line: &Line) -> Option<ChatMessage> {
    let number = |tag: &str| line.tag(tag).parse::<u64>().unwrap_or(0);
    let (kind, count) = match line.tag("msg-id") {
        "sub" | "resub" => ("subev", number("msg-param-cumulative-months")),
        "giftpaidupgrade" | "anongiftpaidupgrade" | "primepaidupgrade" => ("subev", 0),
        // Each gift of a batch is told again on its own: the batch is enough.
        "subgift" if line.tag("msg-param-community-gift-id").is_empty() => ("gift", 1),
        "submysterygift" => ("gift", number("msg-param-mass-gift-count").max(1)),
        "raid" => ("raid", number("msg-param-viewerCount")),
        _ => return None,
    };
    Some(ChatMessage {
        event: Some(ChatEvent {
            kind,
            count,
            ..ChatEvent::default()
        }),
        ..spoken(line, line.tag("login"))
    })
}

/// Who a line is from and what it says, from its tags.
fn spoken(line: &Line, login: &str) -> ChatMessage {
    let badges = line.tag("badges");
    let has_badge = |name: &str| badges.split(',').any(|b| b.split('/').next() == Some(name));
    let display = line.tag("display-name");
    // `/me` arrives as a CTCP ACTION; integrations see the text.
    let text = line
        .trailing
        .strip_prefix("\u{1}ACTION ")
        .map(|t| t.trim_end_matches('\u{1}'))
        .unwrap_or(line.trailing);
    ChatMessage {
        id: line.tag("id").to_string(),
        user_id: line.tag("user-id").to_string(),
        user_login: login.to_string(),
        display_name: if display.is_empty() {
            login.to_string()
        } else {
            display.to_string()
        },
        text: text.to_string(),
        is_broadcaster: has_badge("broadcaster"),
        is_mod: line.tag("mod") == "1" || has_badge("moderator"),
        is_vip: has_badge("vip") || line.tag("vip") == "1",
        is_sub: line.tag("subscriber") == "1" || has_badge("subscriber") || has_badge("founder"),
        from_shared_chat: {
            let source = line.tag("source-room-id");
            !source.is_empty() && source != line.tag("room-id")
        },
        emotes: twitch_emotes(line.tag("emotes"), text),
        room: {
            // A Shared Chat partner's line uses the partner's emotes.
            let source = line.tag("source-room-id");
            let room = if source.is_empty() {
                line.tag("room-id")
            } else {
                source
            };
            if room.is_empty() {
                String::new()
            } else {
                format!("twitch:{room}")
            }
        },
        color: line.tag("color").to_string(),
        reply_to: line.tag("reply-parent-display-name").to_string(),
        is_first: line.tag("first-msg") == "1",
        is_bot: has_badge("bot-badge"),
        event: None,
    }
}

/// The `emotes` tag (`25:0-4,6-10/1902:12-16`: an emote's id, then where
/// it is in the text, counted in characters) as names and pictures.
fn twitch_emotes(tag: &str, text: &str) -> Vec<Emote> {
    let mut emotes = Vec::new();
    if tag.is_empty() {
        return emotes;
    }
    let chars: Vec<char> = text.chars().collect();
    for entry in tag.split('/') {
        let Some((id, places)) = entry.split_once(':') else {
            continue;
        };
        let id_ok = !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        // One place names it: every other place is the same word.
        let first = places.split(',').next().and_then(|p| p.split_once('-'));
        let (Some((start, end)), true) = (first, id_ok) else {
            continue;
        };
        let (Ok(start), Ok(end)) = (start.parse::<usize>(), end.parse::<usize>()) else {
            continue;
        };
        let Some(name) = chars.get(start..=end) else {
            continue;
        };
        let name: String = name.iter().collect();
        let url = format!("https://static-cdn.jtvnw.net/emoticons/v2/{id}/default/dark/2.0");
        push_emote(&mut emotes, Emote::new(&name, url));
    }
    emotes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twitch_emotes_are_named_by_where_they_sit_in_the_text() {
        let emotes = twitch_emotes("25:0-4,12-16/emotesv2_abc:6-10", "Kappa héllo Kappa");
        let names: Vec<&str> = emotes.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            ["Kappa", "héllo"],
            "counted in characters, each once"
        );
        assert_eq!(
            emotes[1].url,
            "https://static-cdn.jtvnw.net/emoticons/v2/emotesv2_abc/default/dark/2.0"
        );
        assert!(
            twitch_emotes("25:40-44", "short").is_empty(),
            "past the text"
        );
        assert!(twitch_emotes("a.b:0-1", "hi").is_empty(), "an odd id");
        assert!(twitch_emotes("", "hi").is_empty());
    }

    /// Chat messages with their tags and badges, shared-chat partners, pings and login failures.
    #[test]
    fn incoming_lines_are_read_for_what_they_are() {
        // parses a tagged privmsg
        {
            let raw = "@badge-info=;badges=moderator/1,subscriber/12;display-name=Ana\\sB;id=b34ccfc7-4977-403a-8a94-33c6bac34fb8;mod=1;subscriber=1 :ana!ana@ana.tmi.twitch.tv PRIVMSG #texaz :!delay please\r\n";
            let line = parse_line(raw);
            assert_eq!(line.command, "PRIVMSG");
            assert_eq!(line.target, "#texaz");
            let msg = chat_message(&line).unwrap();
            assert_eq!(msg.display_name, "Ana B");
            assert_eq!(msg.user_login, "ana");
            assert_eq!(msg.text, "!delay please");
            assert!(msg.is_mod && msg.is_sub && !msg.is_vip && !msg.is_broadcaster);
            assert_eq!(msg.id, "b34ccfc7-4977-403a-8a94-33c6bac34fb8");
        }
        // notices messages from a shared chat partner
        {
            let partner = "@badges=;display-name=Bo;room-id=111;source-room-id=222 :bo!bo@bo.tmi.twitch.tv PRIVMSG #texaz :!delay";
            assert!(chat_message(&parse_line(partner)).unwrap().from_shared_chat);
            let ours = "@badges=;display-name=Al;room-id=111;source-room-id=111 :al!al@al.tmi.twitch.tv PRIVMSG #texaz :!delay";
            assert!(!chat_message(&parse_line(ours)).unwrap().from_shared_chat);
            let plain =
                "@badges=;display-name=Al;room-id=111 :al!al@al.tmi.twitch.tv PRIVMSG #texaz :!delay";
            assert!(!chat_message(&parse_line(plain)).unwrap().from_shared_chat);
        }
        // reads me actions and broadcaster badges
        {
            let raw = "@badges=broadcaster/1;display-name=Texaz :texaz!texaz@texaz.tmi.twitch.tv PRIVMSG #texaz :\u{1}ACTION waves\u{1}";
            let msg = chat_message(&parse_line(raw)).unwrap();
            assert_eq!(msg.text, "waves");
            assert!(msg.is_broadcaster);
        }
        // parses ping in both shapes
        {
            assert_eq!(parse_line("PING :tmi.twitch.tv").trailing, "tmi.twitch.tv");
            assert_eq!(parse_line("PING tmi.twitch.tv").trailing, "tmi.twitch.tv");
        }
        // spots auth failures
        {
            let line = parse_line(":tmi.twitch.tv NOTICE * :Login authentication failed");
            assert_eq!(line.command, "NOTICE");
            assert!(is_auth_failure(line.trailing));
        }
    }

    /// A deleted message, a timeout and /clear, as Twitch sends them.
    #[test]
    fn removals_say_what_was_taken_down() {
        let removed = |raw: &str| match chat_news(&parse_line(raw)) {
            Some(ChatNews::Removed(what)) => what,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            removed("@login=foo;room-id=;target-msg-id=94e6c7ff-bf98-4faa-af5d-7ad633a158a9;tmi-sent-ts=1642720582342 :tmi.twitch.tv CLEARMSG #texaz :what a great day"),
            Removed::Message("94e6c7ff-bf98-4faa-af5d-7ad633a158a9".into())
        );
        assert_eq!(
            removed("@ban-duration=350;room-id=12345678;target-user-id=87654321;tmi-sent-ts=1642719320727 :tmi.twitch.tv CLEARCHAT #texaz :ronni"),
            Removed::From {
                id: "87654321".into(),
                login: "ronni".into()
            }
        );
        assert_eq!(
            removed("@room-id=12345678;tmi-sent-ts=1642715695392 :tmi.twitch.tv CLEARCHAT #texaz"),
            Removed::Everything
        );
        assert_eq!(chat_news(&parse_line("PING :tmi.twitch.tv")), None);
    }

    #[test]
    fn twitch_answers_say_whether_a_message_was_posted() {
        let posted = parse_line("@badges=;mod=0 :tmi.twitch.tv USERSTATE #texaz");
        assert_eq!(delivery_for(&posted), Some(Delivery::Posted));
        let slow = parse_line(
            "@msg-id=msg_slowmode :tmi.twitch.tv NOTICE #texaz :This room is in slow mode.",
        );
        assert_eq!(
            delivery_for(&slow),
            Some(Delivery::Refused("This room is in slow mode.".into()))
        );
        let other = parse_line("@msg-id=host_on :tmi.twitch.tv NOTICE #texaz :Now hosting.");
        assert_eq!(delivery_for(&other), None, "not about a message");
    }

    #[test]
    fn outgoing_lines_are_single_line_and_reply_safely() {
        let out = Outgoing {
            text: "hi\r\nPRIVMSG #x :spam".into(),
            channel: None,
            reply_to: Some("abc-123".into()),
            delivery: None,
        };
        assert_eq!(
            privmsg_line("texaz", &out),
            "@reply-parent-msg-id=abc-123 PRIVMSG #texaz :hiPRIVMSG #x :spam\r\n"
        );
        let hostile = Outgoing {
            text: "x".into(),
            channel: None,
            reply_to: Some("1; evil".into()),
            delivery: None,
        };
        assert_eq!(privmsg_line("texaz", &hostile), "PRIVMSG #texaz :x\r\n");
    }

    #[tokio::test]
    async fn pacing_admits_the_limit_then_holds() {
        let mut sent = VecDeque::new();
        for _ in 0..SEND_LIMIT {
            pace(&mut sent).await;
        }
        assert_eq!(sent.len(), SEND_LIMIT);
        let next = tokio::time::timeout(Duration::from_millis(50), pace(&mut sent)).await;
        assert!(next.is_err(), "the 21st message must wait");

        // Once the window has passed, the next one goes at once.
        let long_ago = Instant::now() - SEND_WINDOW;
        let mut old: VecDeque<Instant> = std::iter::repeat_n(long_ago, SEND_LIMIT).collect();
        let next = tokio::time::timeout(Duration::from_millis(50), pace(&mut old)).await;
        assert!(next.is_ok(), "a full but expired window frees up");
    }

    /// Subs, gifts, raids and bits, with a gift bomb told once.
    #[test]
    fn notices_and_bits_become_events() {
        let read = |line: &str| match chat_news(&parse_line(line)) {
            Some(ChatNews::Happened(msg) | ChatNews::Said(msg)) => {
                let event = msg.event.unwrap();
                (
                    event.kind,
                    event.count,
                    event.amount,
                    msg.display_name,
                    msg.text,
                )
            }
            other => panic!("{line}: {other:?}"),
        };
        let was = |kind, count, amount: &str, user: &str, text: &str| {
            (
                kind,
                count,
                amount.to_string(),
                user.to_string(),
                text.to_string(),
            )
        };
        assert_eq!(
            read("@display-name=Ana;login=ana;msg-id=resub;msg-param-cumulative-months=6 :tmi.twitch.tv USERNOTICE #me :hi all"),
            was("subev", 6, "", "Ana", "hi all")
        );
        assert_eq!(
            read("@display-name=;login=bo;msg-id=submysterygift;msg-param-mass-gift-count=5 :tmi.twitch.tv USERNOTICE #me"),
            was("gift", 5, "", "bo", "")
        );
        assert_eq!(
            read("@display-name=Cy;login=cy;msg-id=raid;msg-param-viewerCount=42 :tmi.twitch.tv USERNOTICE #me"),
            was("raid", 42, "", "Cy", "")
        );
        assert_eq!(
            read("@display-name=Di;bits=100 :di!di@di.tmi.twitch.tv PRIVMSG #me :Cheer100 gg"),
            was("paid", 0, "100 bits", "Di", "Cheer100 gg")
        );
        assert_eq!(
            read(
                "@display-name=Di;custom-reward-id=ab-1 :di!di@di.tmi.twitch.tv PRIVMSG #me :water"
            )
            .0,
            "points"
        );
        for quiet in [
            "@login=bo;msg-id=subgift;msg-param-community-gift-id=9 :tmi.twitch.tv USERNOTICE #me",
            "@login=bo;msg-id=sharedchatnotice :tmi.twitch.tv USERNOTICE #me",
            "@login=bo;msg-id=unraid :tmi.twitch.tv USERNOTICE #me",
        ] {
            assert_eq!(chat_news(&parse_line(quiet)), None, "{quiet}");
        }
    }
}
