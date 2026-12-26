//! TikTok LIVE chat, read only and only when the streamer turns it on.
//!
//! TikTok has no public chat API. The free Euler Stream service signs the
//! connection (it gets the room number, never a login); the chat itself
//! then comes straight from TikTok's socket, as protobuf. Euler allows
//! about 100 connections a day per address: past that only TikTok pauses.

use super::net::{self, Request};
use super::{Sink, Stop};
use crate::integrations::twitch::irc::{ChatEvent, ChatMessage};
use crate::integrations::ws;
use crate::json::{self, Value};
use crate::sync::Mutex;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

const SIGNER: &str = "https://api.eulerstream.com";
/// Euler's free limit was reached: asking again sooner only fails again.
const LIMIT_WAIT: Duration = Duration::from_secs(600);
const HEARTBEAT: Duration = Duration::from_secs(10);
/// No message (TikTok answers each heartbeat) for this long: the link died.
const QUIET: Duration = Duration::from_secs(60);
/// Each signing spends one of Euler's free connections (100 a day): one
/// channel signs at most this often, even when TikTok still calls a
/// stream that just ended live, or its socket keeps dropping.
const SIGN_GAP: Duration = Duration::from_secs(180);
const LOOKUP_LIMIT: usize = 512 * 1024;
const SIGN_LIMIT: usize = 4 * 1024 * 1024;

/// What `lookup` learns about a TikTok user.
pub struct Room {
    pub id: String,
    pub name: String,
    pub live: bool,
}

/// The user's live room, name and whether they are live.
pub async fn lookup(handle: &str) -> Result<Room, String> {
    let url = format!(
        "https://www.tiktok.com/api-live/user/room/?aid=1988&app_name=tiktok_web\
         &device_platform=web_pc&sourceType=54&uniqueId={}",
        net::query_escape(handle)
    );
    let answer = Request::new(url, LOOKUP_LIMIT)
        .header("Accept", "application/json")
        .header("Referer", "https://www.tiktok.com/")
        .send("TikTok")
        .await?;
    let v =
        json::parse(&answer.text()).map_err(|_| "TikTok refused the lookup for now".to_string())?;
    if v.str_or("message", "") == "user_not_found" {
        return Err(format!("TikTok has no user \"{handle}\""));
    }
    let data = v.get("data").ok_or("TikTok refused the lookup for now")?;
    Ok(Room {
        id: data
            .path("user.roomId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        name: data
            .path("user.nickname")
            .and_then(Value::as_str)
            .unwrap_or(handle)
            .to_string(),
        // 2 is live; 4 ended.
        live: data.path("liveRoom.status").and_then(Value::as_f64) == Some(2.0),
    })
}

pub(super) async fn read(sink: &Sink) -> Stop {
    let room = match lookup(&sink.channel).await {
        Ok(room) if room.live && !room.id.is_empty() => room,
        Ok(_) => return Stop::Offline,
        Err(why) => return Stop::Failed(why),
    };
    if let Some(wait) = sign_wait(&sink.channel, Instant::now()) {
        return Stop::Limited(
            "waiting a few minutes to save TikTok's free connections".to_string(),
            wait,
        );
    }
    let signed = match sign(&room.id).await {
        Ok(signed) => signed,
        Err(stop) => return stop,
    };
    match follow(sink, &room.id, &signed).await {
        Ok(()) => Stop::Offline,
        Err(why) => Stop::Failed(why),
    }
}

/// How long `channel` must wait before it may sign again; None (and the
/// signing noted) when it may now.
fn sign_wait(channel: &str, now: Instant) -> Option<Duration> {
    static SIGNED_AT: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
    let mut signed = SIGNED_AT.lock();
    let signed = signed.get_or_insert_with(HashMap::new);
    if let Some(at) = signed.get(channel) {
        let since = now.saturating_duration_since(*at);
        if since < SIGN_GAP {
            return Some(SIGN_GAP - since);
        }
    }
    signed.insert(channel.to_string(), now);
    None
}

/// The socket address and cookie Euler signed for the room.
struct Signed {
    url: String,
    cookie: String,
}

async fn sign(room: &str) -> Result<Signed, Stop> {
    let url = format!(
        "{SIGNER}/webcast/rooms/{room}/connect?client=instantclone&client_enter=true\
         &platform=web&user_agent={}",
        net::query_escape(net::BROWSER)
    );
    let mut request = Request::new(url, SIGN_LIMIT).header("Accept", "application/protobuf");
    request.keep = &["x-set-tt-cookie"];
    let answer = request.send("Euler Stream").await.map_err(Stop::Failed)?;
    match answer.status {
        200 => {}
        429 => {
            let why = "free connection limit reached; retrying in 10 min".to_string();
            return Err(Stop::Limited(why, LIMIT_WAIT));
        }
        status => return Err(Stop::Failed(format!("Euler Stream answered {status}"))),
    }
    let first = Fetch::parse(&answer.body);
    if first.push_server.is_empty() {
        return Err(Stop::Failed("Euler Stream gave no chat server".to_string()));
    }
    let mut query: Vec<String> = first
        .route
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("{k}={}", net::query_escape(v)))
        .collect();
    query.extend(
        [
            "aid=1988",
            "app_name=tiktok_web",
            "browser_platform=Win32",
            "browser_name=Mozilla",
            "browser_online=true",
            "cookie_enabled=true",
            "device_platform=web",
            "identity=audience",
            "live_id=12",
            "sup_ws_ds_opt=1",
            "update_version_code=2.0.0",
            "version_code=180800",
            "client_enter=1",
            "ws_direct=1",
            "did_rule=3",
            "heartbeat_duration=10000",
            "resp_content_type=protobuf",
            "history_comment_count=0",
            // Empty: frames come uncompressed.
            "compress=",
        ]
        .map(str::to_string),
    );
    query.push(format!("room_id={room}"));
    Ok(Signed {
        url: format!("{}?{}", first.push_server, query.join("&")),
        cookie: cookie_header(answer.headers.first().map_or("", String::as_str)),
    })
}

async fn follow(sink: &Sink, room: &str, signed: &Signed) -> Result<(), String> {
    let headers = format!(
        "Cookie: {}\r\nOrigin: https://www.tiktok.com\r\nUser-Agent: {}\r\n\
         Sec-WebSocket-Protocol: echo-protocol\r\n",
        signed.cookie,
        net::BROWSER
    );
    let (mut reader, mut writer) = net::open_wss(&signed.url, &headers, "TikTok").await?;
    let room_id: u64 = room.parse().unwrap_or(0);
    let mut enter = Vec::new();
    put_varint_field(&mut enter, 1, room_id);
    put_varint_field(&mut enter, 4, 12);
    put_bytes_field(&mut enter, 5, b"audience");
    put_bytes_field(&mut enter, 9, b"0");
    send(&mut writer, "im_enter_room", &enter, 0).await?;
    // A task reads, so a heartbeat never cuts a frame in half.
    let (inbox_tx, mut inbox) = mpsc::channel(64);
    let reading = tokio::spawn(async move {
        loop {
            let message = ws::read_message(&mut reader, "TikTok").await;
            let lost = message.is_err();
            if inbox_tx.send(message).await.is_err() || lost {
                return;
            }
        }
    });
    let outcome = talk(sink, room_id, &mut writer, &mut inbox).await;
    reading.abort();
    outcome
}

async fn talk(
    sink: &Sink,
    room_id: u64,
    writer: &mut net::Writer,
    inbox: &mut mpsc::Receiver<Result<ws::Message, String>>,
) -> Result<(), String> {
    let mut heartbeat = tokio::time::interval(HEARTBEAT);
    let mut seq = 0u64;
    let mut joined = false;
    let mut heard_at = std::time::Instant::now();
    loop {
        let message = tokio::select! {
            _ = heartbeat.tick() => {
                if heard_at.elapsed() > QUIET {
                    return Err("TikTok's chat went quiet".to_string());
                }
                seq += 1;
                let mut beat = Vec::new();
                put_varint_field(&mut beat, 1, room_id);
                put_varint_field(&mut beat, 2, seq);
                send(writer, "hb", &beat, 0).await?;
                continue;
            }
            message = inbox.recv() => message.ok_or("lost TikTok")??,
        };
        heard_at = std::time::Instant::now();
        let frame = match message {
            ws::Message::Binary(frame) => frame,
            ws::Message::Ping(payload) => {
                ws::write_frame(writer, 10, &payload, "TikTok").await?;
                continue;
            }
            ws::Message::Close(_) => return Err("TikTok closed the chat".to_string()),
            ws::Message::Text(_) => continue,
        };
        if !joined {
            joined = true;
            sink.reading();
        }
        let Some(push) = Push::parse(&frame) else {
            continue;
        };
        if push.kind != "msg" {
            continue;
        }
        if !matches!(push.compress.as_str(), "" | "none") {
            return Err(format!("TikTok sent its chat packed ({})", push.compress));
        }
        let fetch = Fetch::parse(push.payload);
        if fetch.need_ack {
            let ext = if fetch.internal_ext.is_empty() {
                "-"
            } else {
                &fetch.internal_ext
            };
            send(writer, "ack", ext.as_bytes(), push.log_id).await?;
        }
        for (method, payload) in fetch.events {
            match method.as_str() {
                "WebcastChatMessage" => {
                    if let Some(msg) = chat_message(payload) {
                        sink.heard(msg).await;
                    }
                }
                "WebcastControlMessage" if stream_ended(payload) => return Ok(()),
                other => {
                    if let Some(msg) = happened(other, payload) {
                        sink.happened(msg).await;
                    }
                }
            }
        }
    }
}

/// One frame to TikTok: `kind` with its payload, as protobuf.
async fn send(
    writer: &mut net::Writer,
    kind: &str,
    payload: &[u8],
    log_id: u64,
) -> Result<(), String> {
    let mut frame = Vec::new();
    if log_id != 0 {
        put_varint_field(&mut frame, 2, log_id);
    }
    put_bytes_field(&mut frame, 6, b"pb");
    put_bytes_field(&mut frame, 7, kind.as_bytes());
    put_bytes_field(&mut frame, 8, payload);
    ws::write_frame(writer, 2, &frame, "TikTok").await
}

/// `a=1; Path=/, b=2; Domain=...` as a Cookie header: the values only,
/// with the data center TikTok expects.
fn cookie_header(set_cookie: &str) -> String {
    const ATTRIBUTES: [&str; 5] = ["path", "domain", "expires", "max-age", "samesite"];
    let mut out: Vec<String> = Vec::new();
    if !set_cookie.contains("tt-target-idc=") {
        out.push("tt-target-idc=useast1a".to_string());
    }
    for part in set_cookie.split([';', ',']).map(str::trim) {
        let Some((name, _)) = part.split_once('=') else {
            continue;
        };
        if !name.is_empty() && !ATTRIBUTES.contains(&name.trim().to_lowercase().as_str()) {
            out.push(part.to_string());
        }
    }
    out.join("; ")
}

/// A frame from TikTok's socket.
struct Push<'a> {
    log_id: u64,
    compress: String,
    kind: String,
    payload: &'a [u8],
}

impl<'a> Push<'a> {
    fn parse(frame: &'a [u8]) -> Option<Push<'a>> {
        let mut push = Push {
            log_id: 0,
            compress: String::new(),
            kind: String::new(),
            payload: &[],
        };
        for (no, field) in Proto::new(frame) {
            match (no, field) {
                (2, Field::Varint(v)) => push.log_id = v,
                (5, Field::Bytes(header)) => {
                    let (mut key, mut value) = ("", "");
                    for (no, field) in Proto::new(header) {
                        if let Field::Bytes(b) = field {
                            let text = std::str::from_utf8(b).unwrap_or("");
                            if no == 1 {
                                key = text
                            } else {
                                value = text
                            }
                        }
                    }
                    if key == "compress_type" {
                        push.compress = value.to_string();
                    }
                }
                (7, Field::Bytes(b)) => push.kind = String::from_utf8_lossy(b).into_owned(),
                (8, Field::Bytes(b)) => push.payload = b,
                _ => {}
            }
        }
        (!push.kind.is_empty()).then_some(push)
    }
}

/// A batch of room events (Euler's first answer, or a socket "msg").
#[derive(Default)]
struct Fetch<'a> {
    events: Vec<(String, &'a [u8])>,
    internal_ext: String,
    route: Vec<(String, String)>,
    need_ack: bool,
    push_server: String,
}

impl<'a> Fetch<'a> {
    fn parse(data: &'a [u8]) -> Fetch<'a> {
        let mut fetch = Fetch::default();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        for (no, field) in Proto::new(data) {
            match (no, field) {
                (1, Field::Bytes(event)) => {
                    let (mut method, mut payload) = (String::new(), &[][..]);
                    for (no, field) in Proto::new(event) {
                        match (no, field) {
                            (1, Field::Bytes(b)) => method = text(b),
                            (2, Field::Bytes(b)) => payload = b,
                            _ => {}
                        }
                    }
                    fetch.events.push((method, payload));
                }
                (5, Field::Bytes(b)) => fetch.internal_ext = text(b),
                (7, Field::Bytes(entry)) => {
                    let (mut key, mut value) = (String::new(), String::new());
                    for (no, field) in Proto::new(entry) {
                        if let Field::Bytes(b) = field {
                            if no == 1 {
                                key = text(b)
                            } else {
                                value = text(b)
                            }
                        }
                    }
                    fetch.route.push((key, value));
                }
                (9, Field::Varint(v)) => fetch.need_ack = v != 0,
                (10, Field::Bytes(b)) => fetch.push_server = text(b),
                _ => {}
            }
        }
        fetch
    }
}

fn chat_message(data: &[u8]) -> Option<ChatMessage> {
    let (mut from, mut text) = (ChatMessage::default(), String::new());
    let (mut owner, mut moderator, mut subscriber) = (false, false, false);
    for (no, field) in Proto::new(data) {
        match (no, field) {
            (2, Field::Bytes(user)) => from = sender(user),
            (3, Field::Bytes(b)) => text = utf8(b),
            (18, Field::Bytes(identity)) => {
                for (no, field) in Proto::new(identity) {
                    let on = matches!(field, Field::Varint(v) if v != 0);
                    match no {
                        6 => owner |= on,
                        5 => moderator |= on,
                        2 => subscriber |= on,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    if text.trim().is_empty() {
        return None;
    }
    Some(ChatMessage {
        text,
        is_broadcaster: owner,
        is_mod: moderator,
        is_sub: subscriber,
        ..from
    })
}

fn utf8(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// Who a room event is from: their name, or their handle when they have
/// none.
fn sender(user: &[u8]) -> ChatMessage {
    let (mut nickname, mut handle) = (String::new(), String::new());
    for (no, field) in Proto::new(user) {
        match (no, field) {
            (3, Field::Bytes(b)) => nickname = utf8(b),
            (38, Field::Bytes(b)) => handle = utf8(b),
            _ => {}
        }
    }
    ChatMessage {
        user_login: handle.to_lowercase(),
        display_name: match nickname.is_empty() {
            true => handle,
            false => nickname,
        },
        ..ChatMessage::default()
    }
}

/// A gift, a follow or a sub. Field numbers from the open source readers
/// of TikTok's live chat.
fn happened(method: &str, data: &[u8]) -> Option<ChatMessage> {
    let (mut from, mut event) = (ChatMessage::default(), ChatEvent::default());
    match method {
        "WebcastGiftMessage" => {
            event.kind = "gift";
            let (mut streaks, mut ended) = (false, false);
            for (no, field) in Proto::new(data) {
                match (no, field) {
                    (5, Field::Varint(v)) => event.count = v,
                    (7, Field::Bytes(user)) => from = sender(user),
                    (9, Field::Varint(v)) => ended = v == 1,
                    (15, Field::Bytes(gift)) => {
                        for (no, field) in Proto::new(gift) {
                            match (no, field) {
                                (11, Field::Varint(v)) => streaks = v == 1,
                                (16, Field::Bytes(b)) => event.what = utf8(b),
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
            // Tapping a small gift over and over tells every tap: only the
            // last one, with the count, is worth a line.
            if streaks && !ended {
                return None;
            }
            event.count = event.count.max(1);
        }
        "WebcastSocialMessage" => {
            event.kind = "follow";
            let mut follows = false;
            for (no, field) in Proto::new(data) {
                match (no, field) {
                    (1, Field::Bytes(common)) => follows = display_type(common).contains("follow"),
                    (2, Field::Bytes(user)) => from = sender(user),
                    _ => {}
                }
            }
            if !follows {
                return None;
            }
        }
        "WebcastSubNotifyMessage" => {
            event.kind = "subev";
            for (no, field) in Proto::new(data) {
                match (no, field) {
                    (2, Field::Bytes(user)) => from = sender(user),
                    (4, Field::Varint(v)) => event.count = v,
                    _ => {}
                }
            }
        }
        _ => return None,
    }
    if from.display_name.is_empty() {
        return None;
    }
    Some(ChatMessage {
        event: Some(event),
        ..from
    })
}

/// What a social event is, from its common part: `..._follow_message...`
/// for a follow, `..._share...` for a share.
fn display_type(common: &[u8]) -> String {
    let inside = |data, want| {
        Proto::new(data).find_map(|(no, field)| match field {
            Field::Bytes(b) if no == want => Some(b),
            _ => None,
        })
    };
    inside(common, 8)
        .and_then(|details| inside(details, 1))
        .map_or(String::new(), utf8)
}

/// A control message saying the live ended (3) or was cut (4).
fn stream_ended(data: &[u8]) -> bool {
    Proto::new(data).any(|(no, field)| no == 2 && matches!(field, Field::Varint(3 | 4)))
}

/// One protobuf field's value.
enum Field<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed,
}

/// The fields of a protobuf message, in order. Stops at anything broken.
struct Proto<'a> {
    buf: &'a [u8],
    at: usize,
}

impl<'a> Proto<'a> {
    fn new(buf: &'a [u8]) -> Proto<'a> {
        Proto { buf, at: 0 }
    }

    fn varint(&mut self) -> Option<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = *self.buf.get(self.at)?;
            self.at += 1;
            value |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Some(value);
            }
        }
        None
    }
}

impl<'a> Iterator for Proto<'a> {
    type Item = (u32, Field<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        if self.at >= self.buf.len() {
            return None;
        }
        let key = self.varint()?;
        let no = (key >> 3) as u32;
        let field = match key & 7 {
            0 => Field::Varint(self.varint()?),
            2 => {
                let len = usize::try_from(self.varint()?).ok()?;
                let end = self
                    .at
                    .checked_add(len)
                    .filter(|end| *end <= self.buf.len())?;
                let bytes = &self.buf[self.at..end];
                self.at = end;
                Field::Bytes(bytes)
            }
            1 => {
                self.at += 8;
                Field::Fixed
            }
            5 => {
                self.at += 4;
                Field::Fixed
            }
            _ => return None,
        };
        (self.at <= self.buf.len()).then_some((no, field))
    }
}

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn put_varint_field(out: &mut Vec<u8>, no: u32, v: u64) {
    put_varint(out, u64::from(no) << 3);
    put_varint(out, v);
}

fn put_bytes_field(out: &mut Vec<u8>, no: u32, bytes: &[u8]) {
    put_varint(out, (u64::from(no) << 3) | 2);
    put_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A channel signs once per gap; another channel isn't held back.
    #[test]
    fn a_channel_signs_at_most_once_per_gap() {
        let start = Instant::now();
        assert_eq!(sign_wait("gap_test_a", start), None);
        let soon = start + Duration::from_secs(60);
        assert_eq!(
            sign_wait("gap_test_a", soon),
            Some(SIGN_GAP - Duration::from_secs(60))
        );
        assert_eq!(sign_wait("gap_test_b", soon), None, "its own gap");
        assert_eq!(
            sign_wait("gap_test_a", start + SIGN_GAP),
            None,
            "after the gap"
        );
    }

    fn bytes(no: u32, b: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        put_bytes_field(&mut out, no, b);
        out
    }

    /// A socket frame carrying one chat message, read end to end.
    #[test]
    fn a_frame_unpacks_into_a_chat_message() {
        let mut user = bytes(3, "Luna ✨".as_bytes());
        user.extend(bytes(38, b"Luna.Plays"));
        let mut identity = Vec::new();
        put_varint_field(&mut identity, 5, 1);
        let mut chat = bytes(2, &user);
        chat.extend(bytes(3, b"!hug"));
        chat.extend(bytes(18, &identity));
        let mut event = bytes(1, b"WebcastChatMessage");
        event.extend(bytes(2, &chat));
        let mut fetch = bytes(1, &event);
        fetch.extend(bytes(5, b"ext"));
        put_varint_field(&mut fetch, 9, 1);
        let mut frame = Vec::new();
        put_varint_field(&mut frame, 2, 77);
        frame.extend(bytes(7, b"msg"));
        frame.extend(bytes(8, &fetch));

        let push = Push::parse(&frame).unwrap();
        assert_eq!(
            (push.kind.as_str(), push.log_id, push.compress.as_str()),
            ("msg", 77, "")
        );
        let fetch = Fetch::parse(push.payload);
        assert!(fetch.need_ack);
        assert_eq!(fetch.internal_ext, "ext");
        let msg = chat_message(fetch.events[0].1).unwrap();
        assert_eq!(
            (msg.display_name.as_str(), msg.user_login.as_str()),
            ("Luna ✨", "luna.plays")
        );
        assert_eq!(msg.text, "!hug");
        assert!(msg.is_mod && !msg.is_broadcaster && !msg.is_sub);
    }

    /// Broken bytes end the reading, never panic.
    #[test]
    fn broken_protobuf_stops_quietly() {
        assert_eq!(Proto::new(&[0x0a, 0x05, 0x01]).count(), 0);
        assert_eq!(Proto::new(&[0xff, 0xff]).count(), 0);
        assert!(Push::parse(&[]).is_none());
        let mut ended = Vec::new();
        put_varint_field(&mut ended, 2, 3);
        assert!(stream_ended(&ended));
    }

    #[test]
    fn set_cookie_becomes_a_cookie_header() {
        assert_eq!(
            cookie_header("ttwid=1%7Cabc; Path=/; Domain=tiktok.com, x=2; Max-Age=5"),
            "tt-target-idc=useast1a; ttwid=1%7Cabc; x=2"
        );
    }

    #[test]
    fn gifts_follows_and_subs_become_events() {
        let user = bytes(3, b"Luna");
        let gift = |streaks: u64, ended: u64| {
            let mut details = bytes(16, b"Rose");
            put_varint_field(&mut details, 11, streaks);
            let mut data = bytes(7, &user);
            put_varint_field(&mut data, 5, 8);
            put_varint_field(&mut data, 9, ended);
            data.extend(bytes(15, &details));
            happened("WebcastGiftMessage", &data)
        };
        let msg = gift(1, 1).unwrap();
        let event = msg.event.unwrap();
        assert_eq!(
            (event.kind, event.count, event.what.as_str()),
            ("gift", 8, "Rose")
        );
        assert_eq!(msg.display_name, "Luna");
        assert!(gift(1, 0).is_none(), "still tapping");
        assert!(gift(2, 0).is_some(), "a big gift has no streak");
        let social = |kind: &[u8]| {
            let mut data = bytes(1, &bytes(8, &bytes(1, kind)));
            data.extend(bytes(2, &user));
            happened("WebcastSocialMessage", &data).map(|m| m.event.unwrap().kind)
        };
        assert_eq!(social(b"pm_main_follow_message_viewer_2"), Some("follow"));
        assert_eq!(social(b"pm_mt_guidance_share"), None);
        assert!(happened("WebcastLikeMessage", &[]).is_none());
        assert!(happened("WebcastGiftMessage", &[0xff]).is_none());
    }
}
