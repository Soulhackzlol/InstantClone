//! The phone deck's own small web server, on this PC's network address
//! only while the deck is on. It is not the dashboard: it answers the few
//! things a phone needs and nothing else, so even a phone that is in can't
//! reach a setting, a key or a destination.
//!
//! Guards, in order: the Host must be this listener's own address (no DNS
//! rebinding), a POST must come from this page's origin (no cross-site
//! requests), and everything past the page and `/join` needs the phone's
//! cookie (HttpOnly, SameSite=Strict).

use super::deck::{self, KEYS_FOLDER};
use super::{Join, Phone, Refused, SOURCE};
use crate::controller::Controller;
use crate::integrations::deck::DeckSource;
use crate::json::{self, Value};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

static PHONE_HTML: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/phone.html"));

/// Largest request body: a whole deck, with room.
const MAX_BODY: usize = 128 * 1024;
const HEAD_LIMIT: usize = 8 * 1024;
const READ_DEADLINE: Duration = Duration::from_secs(15);
/// How often a phone's feed looks for changes, and the longest it stays
/// quiet before a heartbeat.
const FEED_TICK: Duration = Duration::from_millis(250);
const FEED_HEARTBEAT: Duration = Duration::from_secs(10);
/// A chat line wakes a phone's feed before its tick, at most this often,
/// so a busy chat arrives in batches.
const FEED_CHAT_GAP: Duration = Duration::from_millis(100);
/// How long a phone's cookie lives in the browser. The server decides
/// whether it still works: it stops when the deck switches off.
const COOKIE_MAX_AGE_SECS: u32 = 400 * 24 * 60 * 60;
/// What the delay keys' plus and minus change it by.
const DELAY_STEP_MS: u32 = 5_000;
/// Chat lines a phone gets when its feed opens, and events the Alerts
/// panel gets: enough to fill the tallest panel.
const CHAT_LINES: usize = 40;
const ALERT_LINES: usize = 20;
/// Locks the page to itself: no other site's scripts, frames or posts.
const PAGE_HEADERS: &str = "Content-Security-Policy: default-src 'self'; \
     script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; \
     img-src 'self' data: https://static-cdn.jtvnw.net https://files.kick.com \
     https://yt3.ggpht.com https://yt4.ggpht.com \
     https://cdn.7tv.app https://cdn.betterttv.net https://cdn.frankerfacez.com; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; \
     form-action 'self'\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\n\
     X-Content-Type-Options: nosniff\r\n";

type Reply = (&'static str, String, String);

fn ok(v: Value) -> Reply {
    ("200 OK", v.to_json(), String::new())
}

fn fail(status: &'static str, why: impl Into<String>) -> Reply {
    let body = json::obj([("ok", Value::Bool(false)), ("error", json::str(why))]);
    (status, body.to_json(), String::new())
}

fn done() -> Reply {
    ok(json::obj([("ok", Value::Bool(true))]))
}

/// Bind the configured port, or the next free one after it.
pub async fn bind(
    ip: Ipv4Addr,
    port: u16,
    tries: u16,
) -> Result<(TcpListener, SocketAddrV4), String> {
    for offset in 0..=tries {
        let Some(port) = port.checked_add(offset) else {
            break;
        };
        if let Ok(listener) = TcpListener::bind((ip, port)).await {
            crate::self_update::dont_inherit(&listener);
            return Ok((listener, SocketAddrV4::new(ip, port)));
        }
    }
    Err(format!(
        "Ports {port} to {} are all taken on this PC. Pick another in System, Access.",
        port.saturating_add(tries)
    ))
}

pub async fn accept(listener: TcpListener, phone: Arc<Phone>) {
    let Ok(SocketAddr::V4(local)) = listener.local_addr() else {
        return;
    };
    loop {
        let Ok((sock, peer)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        let phone = phone.clone();
        tokio::spawn(async move {
            let _ = serve(sock, phone, peer.ip().to_string(), local).await;
        });
    }
}

struct Request {
    method: String,
    path: String,
    head: String,
    body: String,
}

/// Read one request, or None when it is too slow, too big or malformed.
async fn read_request(sock: &mut TcpStream) -> io::Result<Option<Request>> {
    let deadline = tokio::time::Instant::now() + READ_DEADLINE;
    let mut buf = vec![0u8; HEAD_LIMIT];
    let mut used = 0;
    let head_end = loop {
        let n = match tokio::time::timeout_at(deadline, sock.read(&mut buf[used..])).await {
            Ok(r) => r?,
            Err(_) => return Ok(None),
        };
        if n == 0 {
            return Ok(None);
        }
        used += n;
        if let Some(at) = crate::web::find_subslice(&buf[..used], b"\r\n\r\n") {
            break at + 4;
        }
        if used == buf.len() {
            return Ok(None);
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let (method, path, length) = crate::web::parse_request_head(&head);
    let (method, path) = (method.to_string(), path.to_string());
    let Some(length) = length.filter(|n| *n <= MAX_BODY) else {
        return Ok(None);
    };
    let mut body = buf[head_end..used].to_vec();
    while body.len() < length {
        let mut more = [0u8; 4096];
        let n = match tokio::time::timeout_at(deadline, sock.read(&mut more)).await {
            Ok(r) => r?,
            Err(_) => return Ok(None),
        };
        if n == 0 {
            return Ok(None);
        }
        body.extend_from_slice(&more[..n]);
    }
    body.truncate(length);
    let Ok(body) = String::from_utf8(body) else {
        return Ok(None);
    };
    let path = path
        .split_once('?')
        .map_or(path.clone(), |(p, _)| p.to_string());
    Ok(Some(Request {
        method,
        path,
        head,
        body,
    }))
}

fn header<'a>(head: &'a str, name: &str) -> &'a str {
    head.split("\r\n")
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
        })
        .unwrap_or("")
}

/// This address as a browser writes it in Host and Origin: without the
/// port when it is 80, the one browsers leave out.
fn own_host(local: SocketAddrV4) -> String {
    match local.port() {
        80 => local.ip().to_string(),
        _ => local.to_string(),
    }
}

async fn serve(
    mut sock: TcpStream,
    phone: Arc<Phone>,
    peer_ip: String,
    local: SocketAddrV4,
) -> io::Result<()> {
    let Some(req) = read_request(&mut sock).await? else {
        let bad = "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        return sock.write_all(bad.as_bytes()).await;
    };
    // Only this address, as typed or scanned: a name pointing here (DNS
    // rebinding) is turned away.
    let own = own_host(local);
    if header(&req.head, "host") != own {
        return write(&mut sock, fail("421 Misdirected Request", "Wrong address.")).await;
    }
    if req.method == "POST" && header(&req.head, "origin") != format!("http://{own}") {
        return write(
            &mut sock,
            fail("403 Forbidden", "Only the deck's own page can do that."),
        )
        .await;
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") => return write_page(&mut sock, PAGE_HEADERS).await,
        ("GET", "/i18n.js") => {
            let setting = phone.settings.borrow().ui_language.clone();
            let blob = crate::web::i18n_script(&setting, &req.head);
            return write_bytes(
                &mut sock,
                "text/javascript; charset=utf-8",
                "no-store",
                blob,
            )
            .await;
        }
        ("GET", "/favicon.ico") => {
            return write(&mut sock, fail("404 Not Found", "Not here.")).await;
        }
        ("POST", "/join") => {
            let reply = join(&phone, &req, &peer_ip).await;
            return write(&mut sock, reply).await;
        }
        _ => {}
    }
    let cookies = crate::web::parse_cookies(&req.head);
    let session = cookies
        .get(&phone.cookie)
        .and_then(|token| phone.session_for(token));
    // A pass that ended stays in the browser, harmless: clearing it here
    // could land after a join and wipe the new one (a favicon request sent
    // before the join, answered after it).
    let Some(session) = session else {
        let reply = fail("401 Unauthorized", "Scan the code on your PC to get in.");
        return write(&mut sock, reply).await;
    };
    if (req.method.as_str(), req.path.as_str()) == ("POST", "/leave") {
        let _ = phone.end(&session);
        let mut reply = done();
        reply.2 = format!(
            "Set-Cookie: {}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0\r\n",
            phone.cookie
        );
        return write(&mut sock, reply).await;
    }
    match route(&phone, &req.method, &req.path, &req.body, &session).await {
        Route::Feed => feed(sock, phone, Some(session)).await,
        Route::Icon(name) => write_icon(&mut sock, &phone, &name).await,
        Route::Reply(reply) => write(&mut sock, reply).await,
    }
}

/// What a deck call needs written: an answer, the live feed, or a picture.
enum Route {
    Reply(Reply),
    Feed,
    Icon(String),
}

/// The deck's calls, the same from a phone and from the PC's editor.
async fn route(phone: &Phone, method: &str, path: &str, body: &str, session: &str) -> Route {
    Route::Reply(match (method, path) {
        ("GET", "/events") => return Route::Feed,
        ("GET", "/deck") => ok(deck_json(phone)),
        ("POST", "/deck") => save_deck(phone, body),
        ("POST", "/pin-done") => pin_done(phone, body),
        ("POST", "/feature") => feature(phone, body),
        ("POST", "/press") => press(phone, session, body).await,
        ("POST", "/make") => make_key(phone, body),
        ("POST", "/template") => use_template(phone, body),
        ("POST", "/icon") => save_icon(phone, body),
        ("GET", path) if path.starts_with("/icon/") => {
            return Route::Icon(path["/icon/".len()..].to_string());
        }
        _ => fail("404 Not Found", "Not here."),
    })
}

/// The PC's own session name: no phone has it, so the PC never counts as a
/// phone that is in.
const PC_SESSION: &str = "pc";
/// The PC's editor shows in a frame on the dashboard, and only there.
const PC_PAGE_HEADERS: &str = "Content-Security-Policy: default-src 'self'; \
     script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; \
     img-src 'self' data: https://static-cdn.jtvnw.net https://files.kick.com \
     https://yt3.ggpht.com https://yt4.ggpht.com \
     https://cdn.7tv.app https://cdn.betterttv.net https://cdn.frankerfacez.com; connect-src 'self'; frame-ancestors 'self'; base-uri 'none'; \
     form-action 'self'\r\nX-Frame-Options: SAMEORIGIN\r\nReferrer-Policy: no-referrer\r\n\
     X-Content-Type-Options: nosniff\r\n";

/// The deck's editor on this PC: the phone page and its calls under
/// `/phone/deck`, on the dashboard's own port. web.rs lets only a signed-in
/// dashboard here (Admin), so it needs no deck switched on and no code.
pub async fn serve_pc(
    mut sock: TcpStream,
    phone: Arc<Phone>,
    method: &str,
    path: &str,
    body: &str,
) -> io::Result<()> {
    if method == "GET" && (path.is_empty() || path == "/") {
        return write_page(&mut sock, PC_PAGE_HEADERS).await;
    }
    match route(&phone, method, path, body, PC_SESSION).await {
        Route::Feed => feed(sock, phone, None).await,
        Route::Icon(name) => write_icon(&mut sock, &phone, &name).await,
        Route::Reply(reply) => write(&mut sock, reply).await,
    }
}

async fn write(sock: &mut TcpStream, (status, body, headers): Reply) -> io::Result<()> {
    crate::web::write_simple(sock, status, "application/json", &body, &headers).await
}

async fn write_bytes(
    sock: &mut TcpStream,
    ctype: &str,
    cache: &str,
    blob: &[u8],
) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\
         Cache-Control: {cache}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        blob.len()
    );
    sock.write_all(head.as_bytes()).await?;
    sock.write_all(blob).await
}

async fn write_page(sock: &mut TcpStream, headers: &str) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         {headers}Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        PHONE_HTML.len()
    );
    sock.write_all(head.as_bytes()).await?;
    sock.write_all(PHONE_HTML).await
}

async fn join(phone: &Phone, req: &Request, peer_ip: &str) -> Reply {
    let Ok(asked) = json::parse(&req.body) else {
        return fail("400 Bad Request", "That didn't read.");
    };
    let join = Join {
        code: asked.str_or("code", ""),
        password: asked.str_or("password", ""),
        remember: asked.bool_or("remember", false),
        user_agent: header(&req.head, "user-agent"),
        peer_ip,
    };
    match phone.join(join).await {
        Ok(token) => {
            let mut reply = done();
            reply.2 = format!(
                "Set-Cookie: {}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={COOKIE_MAX_AGE_SECS}\r\n",
                phone.cookie
            );
            reply
        }
        Err(Refused::NeedPassword) => ask_password("Type your dashboard password."),
        Err(Refused::WrongPassword) => ask_password("That isn't your dashboard password."),
        Err(Refused::Why(why)) => fail("403 Forbidden", why),
    }
}

/// The page shows its password form, with why.
fn ask_password(why: &str) -> Reply {
    let body = json::obj([
        ("ok", Value::Bool(false)),
        ("need", json::str("password")),
        ("error", json::str(why)),
    ]);
    ("403 Forbidden", body.to_json(), String::new())
}

// ---- The deck ----

/// The deck as saved, or None before the first one is made.
fn saved_deck(phone: &Phone) -> Option<Value> {
    let text = phone.settings.borrow().phone_deck.clone();
    if text.is_empty() {
        return None;
    }
    json::parse(&text).ok()
}

/// Names a saved deck by its text, for a screen to notice it changed and to
/// say which one its edits started from. The same deck keeps its name when
/// InstantClone restarts. 13 hex digits: a JSON number holds them exactly.
fn deck_rev(deck_text: &str) -> u64 {
    let hash = crate::sha256::hex(deck_text.as_bytes());
    u64::from_str_radix(&hash[..13], 16).unwrap_or_default()
}

/// Everything the page needs to draw and edit the deck: the deck, what can
/// go on it, and the templates for a first deck.
fn deck_json(phone: &Phone) -> Value {
    let handle = phone.ctrl.integrations();
    let (scenes, sources) = handle.map(|h| h.obs_names()).unwrap_or_default();
    let obs = handle.map_or("off", |h| h.obs_scene(true).0);
    let s = phone.settings.borrow();
    let keys = s
        .integrations
        .iter()
        .filter(|i| i.has_key_trigger())
        .map(|i| {
            json::obj([
                ("id", json::str(&i.id)),
                ("name", json::str(&i.name)),
                ("folder", json::str(&i.folder)),
                ("enabled", Value::Bool(i.enabled)),
                ("made", Value::Bool(i.folder == KEYS_FOLDER)),
            ])
        });
    let named =
        |id: &str, name: &str| json::obj([("id", json::str(id)), ("name", json::str(name))]);
    let goals = s.goals.iter().map(|g| named(&g.id, &g.name));
    let timers = s.timers.iter().map(|t| named(&t.id, &t.name));
    let counters = handle.map(|h| h.counter_names()).unwrap_or_default();
    let templates = deck::TEMPLATES.iter().map(|t| {
        let found = deck::matched_scenes(t, &scenes);
        // The layout this PC would get, for the picker's preview.
        let cells = deck::plan(t.id, &scenes, &sources)
            .map_or_else(|| Value::Arr(Vec::new()), |plan| plan.cells());
        json::obj([
            ("id", json::str(t.id)),
            ("name", json::str(t.name)),
            ("fits", Value::Bool(found.iter().all(Option::is_some))),
            (
                "scenes",
                Value::Arr(found.into_iter().flatten().map(json::str).collect()),
            ),
            ("cells", cells),
        ])
    });
    let ready = deck::ready_list(&sources)
        .iter()
        .map(deck::Ready::to_json)
        .collect();
    json::obj([
        // From `s`: reading the settings again while it is held waits for
        // good on a save in between.
        ("deck", json::parse(&s.phone_deck).unwrap_or(Value::Null)),
        ("rev", Value::Num(deck_rev(&s.phone_deck) as f64)),
        ("now_ms", Value::Num(super::now_ms() as f64)),
        ("obs", json::str(obs)),
        ("scenes", Value::Arr(scenes.iter().map(json::str).collect())),
        ("ready", Value::Arr(ready)),
        ("integrations", Value::Arr(keys.collect())),
        (
            "counters",
            Value::Arr(counters.into_iter().map(json::str).collect()),
        ),
        ("goals", Value::Arr(goals.collect())),
        ("timers", Value::Arr(timers.collect())),
        ("templates", Value::Arr(templates.collect())),
    ])
}

/// Save the deck a phone edited. `rev` is the deck it started from: when
/// another phone saved in between, this one reloads instead of undoing it.
fn save_deck(phone: &Phone, body: &str) -> Reply {
    let Ok(asked) = json::parse(body) else {
        return fail("400 Bad Request", "That didn't read.");
    };
    let clean = match asked.get("deck").map(deck::sanitize) {
        Some(Ok(clean)) => clean,
        Some(Err(why)) => return fail("400 Bad Request", why),
        None => return fail("400 Bad Request", "No deck to save."),
    };
    store_deck(phone, &clean, Some(asked.u64_or("rev", 0)))
}

/// Save the deck. `from`: the one its edits started from, None to replace
/// whatever is there. Checked as it is written, so of two screens saving at
/// once only one wins.
fn store_deck(phone: &Phone, clean: &Value, from: Option<u64>) -> Reply {
    let text = clean.to_json();
    let rev = deck_rev(&text);
    let names_before = deck::key_names(&phone.settings.borrow().phone_deck);
    let names_changed = deck::key_names(&text) != names_before;
    let mut is_stale = false;
    if let Err(why) = phone.change_settings(|s| {
        is_stale = from.is_some_and(|from| from != deck_rev(&s.phone_deck));
        if is_stale {
            return Err("The deck changed on another screen. It reloads now.".to_string());
        }
        s.phone_deck = text;
        Ok(())
    }) {
        let status = match is_stale {
            true => "409 Conflict",
            false => "500 Internal Server Error",
        };
        return fail(status, why);
    }
    // The builder names the keys that run each integration.
    if names_changed {
        crate::revisions::bump(crate::revisions::Topic::Integrations);
    }
    ok(json::obj([
        ("ok", Value::Bool(true)),
        ("rev", Value::Num(rev as f64)),
        ("deck", clean.clone()),
    ]))
}

/// A key's picture, sent shrunk by the phone as base64url in `data`.
fn save_icon(phone: &Phone, body: &str) -> Reply {
    let asked = json::parse(body).unwrap_or(Value::Null);
    let bytes = crate::integrations::recipe::base64url_decode(asked.str_or("data", ""));
    let Some(bytes) = bytes else {
        return fail(
            "400 Bad Request",
            "That picture didn't arrive whole. Try again.",
        );
    };
    let deck = saved_deck(phone).unwrap_or(Value::Null);
    match super::icons::save(&super::icons::folder(&phone.cfg_path), &bytes, &deck) {
        Ok(name) => ok(json::obj([
            ("ok", Value::Bool(true)),
            ("name", json::str(name)),
        ])),
        Err(why) => fail("400 Bad Request", why),
    }
}

/// A key's picture. Named by its hash, so the phone may keep it forever.
async fn write_icon(sock: &mut TcpStream, phone: &Phone, name: &str) -> io::Result<()> {
    let found = super::icons::valid_name(name)
        .then(|| std::fs::read(super::icons::folder(&phone.cfg_path).join(name)).ok())
        .flatten();
    match found {
        Some(blob) => {
            let cache = "private, max-age=31536000, immutable";
            write_bytes(sock, super::icons::content_type(name), cache, &blob).await
        }
        None => write(sock, fail("404 Not Found", "That picture is gone.")).await,
    }
}

/// Make the integration a ready key runs, in the Phone deck keys folder.
fn make_key(phone: &Phone, body: &str) -> Reply {
    let asked = json::parse(body).unwrap_or(Value::Null);
    let ready_id = asked.str_or("ready", "");
    let sources = phone
        .ctrl
        .integrations()
        .map(|h| h.obs_names().1)
        .unwrap_or_default();
    let Some(ready) = deck::ready_list(&sources)
        .into_iter()
        .find(|r| r.id == ready_id)
    else {
        return fail("400 Bad Request", "That key can't be made here.");
    };
    let id = crate::integrations::api::new_id();
    let Some(built) = deck::build_ready(&ready.id, id.clone()) else {
        return fail("400 Bad Request", "That key can't be made here.");
    };
    let made = phone.change_settings(|s| {
        if !deck::room_for(s.integrations.len(), 1) {
            return Err(
                "You have the most integrations InstantClone keeps. Delete one first.".into(),
            );
        }
        s.integrations.push(built);
        Ok(())
    });
    if let Err(why) = made {
        return fail("409 Conflict", why);
    }
    crate::revisions::bump(crate::revisions::Topic::Integrations);
    ok(json::obj([
        ("ok", Value::Bool(true)),
        ("ig", json::str(id)),
        ("tile", ready.to_json()),
    ]))
}

/// A first deck from a template (or empty). A ready key the template needs
/// that was made before, in the keys folder, is used again.
fn use_template(phone: &Phone, body: &str) -> Reply {
    let asked = json::parse(body).unwrap_or(Value::Null);
    let template = asked.str_or("template", "");
    let mut tile_id = deck::new_tile_id;
    if template == "empty" {
        let Ok(clean) = deck::sanitize(&deck::empty_deck(&mut tile_id)) else {
            return fail("500 Internal Server Error", "The empty deck didn't build.");
        };
        return store_deck(phone, &clean, None);
    }
    let (scenes, sources) = phone
        .ctrl
        .integrations()
        .map(|h| h.obs_names())
        .unwrap_or_default();
    let Some(plan) = deck::plan(template, &scenes, &sources) else {
        return fail("400 Bad Request", "That template doesn't exist.");
    };
    let mut made = Vec::new();
    let saved = phone.change_settings(|s| {
        let mut fresh = Vec::new();
        for ready_id in &plan.ready {
            let built = deck::build_ready(ready_id, crate::integrations::api::new_id())
                .ok_or("a key in the template can't be made")?;
            let again = s
                .integrations
                .iter()
                .find(|i| i.folder == KEYS_FOLDER && i.name == built.name);
            match again {
                Some(existing) => made.push(existing.id.clone()),
                None => {
                    made.push(built.id.clone());
                    fresh.push(built);
                }
            }
        }
        if !deck::room_for(s.integrations.len(), fresh.len()) {
            return Err(
                "You have the most integrations InstantClone keeps. Delete some first.".into(),
            );
        }
        s.integrations.extend(fresh);
        Ok(())
    });
    if let Err(why) = saved {
        return fail("409 Conflict", why);
    }
    crate::revisions::bump(crate::revisions::Topic::Integrations);
    match deck::sanitize(&deck::deck_from_plan(&plan, &made, &mut tile_id)) {
        Ok(clean) => store_deck(phone, &clean, None),
        Err(why) => fail("500 Internal Server Error", why),
    }
}

// ---- Pressing ----

/// A pin marked done on the phone. One that just ended is done too.
fn pin_done(phone: &Phone, body: &str) -> Reply {
    let id = json::parse(body).map_or(0, |v| v.u64_or("id", 0));
    if let Some(handle) = phone.ctrl.integrations() {
        handle.pins.done(id);
    }
    done()
}

/// Put a chat line on stream, or take it down.
fn feature(phone: &Phone, body: &str) -> Reply {
    let id = json::parse(body).map_or(0, |v| v.u64_or("id", 0));
    let Some(handle) = phone.ctrl.integrations() else {
        return fail("503 Service Unavailable", "Integrations aren't running.");
    };
    as_reply(crate::integrations::api::feature(handle, id))
}

/// The dashboard's answer, as this server sends one.
fn as_reply((status, _kind, body): (&'static str, &'static str, String)) -> Reply {
    (status, body, String::new())
}

async fn press(phone: &Phone, session: &str, body: &str) -> Reply {
    let asked = json::parse(body).unwrap_or(Value::Null);
    let action = asked.str_or("action", "");
    let Some(deck) = saved_deck(phone) else {
        return fail("409 Conflict", "Your deck isn't saved yet.");
    };
    let Some(tile) = deck::find_tile(&deck, asked.str_or("tile", "")) else {
        return fail("409 Conflict", "That key isn't on your deck anymore.");
    };
    let label = tile.str_or("label", "");
    let src = tile.str_or("src", "");
    let Some(handle) = phone.ctrl.integrations() else {
        return fail("503 Service Unavailable", "Integrations aren't running.");
    };
    let outcome = match (tile.str_or("type", ""), tile.str_or("act", "")) {
        ("key", act) if !act.is_empty() => delay(phone, act),
        ("delay", _) => delay(phone, action),
        ("key" | "toggle", _) => match key_refusal(phone, tile) {
            Some(why) => Err(why.to_string()),
            None => handle.press_deck_key(
                tile.str_or("ig", ""),
                label,
                tile.str_or("type", "") == "toggle",
                DeckSource::Phone,
            ),
        },
        ("scene", _) => {
            let scene = crate::integrations::obsws::Action::Scene(src.to_string());
            handle.obs_now(scene).await
        }
        ("counter", _) => {
            let (by, reset) = match action {
                "sub" => (-1, false),
                "reset" => (0, true),
                _ => (1, false),
            };
            handle.change_counter(src, by, reset).map(drop)
        }
        ("mixer", _) => mix(handle, action, &asked).await,
        ("alerts", _) => replay(handle, action, &asked),
        ("timer", _) => {
            use crate::integrations::goals::TimerChange;
            let change = match action {
                "pause" => TimerChange::Pause,
                "reset" => TimerChange::Reset,
                _ => TimerChange::Start,
            };
            handle
                .goals
                .change_timer(src, change, super::now_ms())
                .map(drop)
        }
        _ => Err("Nothing to press here.".to_string()),
    };
    phone.note_press(session, label);
    match outcome {
        Ok(()) => done(),
        Err(why) => fail("409 Conflict", why),
    }
}

/// A Mixer panel's change: mute or unmute a source, or set its volume.
/// Only a source OBS lists with sound can be changed.
async fn mix(
    handle: &crate::integrations::Handle,
    action: &str,
    asked: &Value,
) -> Result<(), String> {
    use crate::integrations::obsws::Action;
    let source = asked.str_or("src", "").to_string();
    if !handle.obs_audio().iter().any(|(name, _)| *name == source) {
        return Err("That source isn't in OBS's mixer anymore.".to_string());
    }
    let value = asked.get("value");
    let change = match (action, value) {
        ("mute", Some(Value::Bool(muted))) => Action::Mute {
            source,
            muted: Some(*muted),
        },
        ("volume", Some(Value::Num(mul))) if mul.is_finite() => {
            Action::Volume { source, mul: *mul }
        }
        _ => return Err("That isn't a mixer change.".to_string()),
    };
    handle.obs_now(change).await
}

/// An Alerts panel's press: show an event's alert again, or skip the one
/// on screen.
fn replay(handle: &crate::integrations::Handle, action: &str, asked: &Value) -> Result<(), String> {
    if action == "skip" {
        handle.alerts.skip();
        return Ok(());
    }
    let card = handle.feed.card(asked.u64_or("id", 0));
    let card = card.ok_or("That event has no alert to play again.")?;
    handle.alerts.show(card);
    Ok(())
}

/// Why a key's integration can't run now (gone, or switched off), before
/// a toggle flips. See `integrations::deck::key_refusal`.
fn key_refusal(phone: &Phone, tile: &Value) -> Option<&'static str> {
    let settings = phone.settings.borrow();
    crate::integrations::deck::key_refusal(&settings.integrations, tile.str_or("ig", ""))
}

/// The delay from the phone: on, cut to live, disarm, or a few seconds
/// more or less.
fn delay(phone: &Phone, action: &str) -> Result<(), String> {
    let ctrl = &phone.ctrl;
    let default_ms = phone.settings.borrow().auto_arm_delay_ms.max(1000);
    let problem = match action {
        // Already on is fine: a second press never cuts by surprise.
        "on" if ctrl.target_delay_ms() > 0 => None,
        // Armed and going on by itself once the buffer fills: it worked, and
        // the tile shows it filling.
        "on" => ctrl
            .run_named_action("toggle", default_ms, SOURCE)
            .filter(|_| !(ctrl.ingest_alive() && ctrl.auto_activates(false))),
        "cut" => ctrl.run_named_action("cut", default_ms, SOURCE),
        "off" if ctrl.target_delay_ms() > 0 => {
            Some("The delay is on air. Cut to live first.".to_string())
        }
        "off" => {
            ctrl.disarm(SOURCE);
            None
        }
        "plus" | "minus" => {
            let now = ctrl.armed_delay_ms().max(ctrl.target_delay_ms());
            match (now, action) {
                (0, _) => Some("Arm the delay first.".to_string()),
                (now, "plus") => ctrl.set_delay_to(now.saturating_add(DELAY_STEP_MS), SOURCE),
                (now, _) => ctrl.set_delay_to(now.saturating_sub(DELAY_STEP_MS), SOURCE),
            }
        }
        _ => Some("That isn't a delay action.".to_string()),
    };
    match problem {
        None => Ok(()),
        Some(why) => Err(why),
    }
}

// ---- The live feed ----

/// Marks the phone connected while its feed is open.
struct FeedOpen<'a> {
    phone: &'a Phone,
    session: &'a str,
}

impl Drop for FeedOpen<'_> {
    fn drop(&mut self) {
        self.phone.feed_open(self.session, false);
    }
}

/// What a phone's feed sends: sent again whenever any of it changes. Chat
/// lines go on their own (`event: chat`), each once, so a frame sent for
/// anything else never carries them again. The PC's editor has no
/// `session`: its feed runs until its page closes.
async fn feed(mut sock: TcpStream, phone: Arc<Phone>, session: Option<String>) -> io::Result<()> {
    let headers = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
                   Cache-Control: no-store\r\nX-Accel-Buffering: no\r\nConnection: keep-alive\r\n\r\n\
                   retry: 1500\n\n";
    sock.write_all(headers.as_bytes()).await?;
    let _open = session.as_deref().map(|session| {
        phone.feed_open(session, true);
        FeedOpen {
            phone: &phone,
            session,
        }
    });
    let mut cached = (String::new(), Value::Null);
    let mut rev = deck_rev("");
    let mut shows_chat = false;
    let handle = phone.ctrl.integrations().cloned();
    let mut chat_news = handle.as_ref().map(|h| h.chat_log.subscribe());
    let mut chat_sent_to = 0;
    let mut chat_heard_removed = 0;
    let mut chat_sent_at = tokio::time::Instant::now();
    let mut last = String::new();
    let mut last_sent = tokio::time::Instant::now();
    loop {
        if session.as_deref().is_some_and(|s| !phone.is_in(s)) {
            let _ = sock.write_all(b"event: out\ndata: {}\n\n").await;
            return Ok(());
        }
        // Read again only when it changed: no copy of the deck every tick.
        {
            let settings = phone.settings.borrow();
            if settings.phone_deck != cached.0 {
                let parsed = json::parse(&settings.phone_deck).unwrap_or(Value::Null);
                shows_chat = deck::tiles(&parsed).any(|t| t.str_or("type", "") == "chat");
                rev = deck_rev(&settings.phone_deck);
                cached = (settings.phone_deck.clone(), parsed);
            }
        }
        let now = feed_json(&phone, &cached.1, rev);
        if now != last || last_sent.elapsed() >= FEED_HEARTBEAT {
            let frame = format!("data: {now}\n\n");
            if sock.write_all(frame.as_bytes()).await.is_err() {
                return Ok(());
            }
            last = now;
            last_sent = tokio::time::Instant::now();
        }
        if let (true, Some(handle)) = (shows_chat, &handle) {
            let (lines, newest) =
                crate::integrations::api::chat_lines_after(handle, chat_sent_to, CHAT_LINES);
            if newest != chat_sent_to {
                let frame = format!("event: chat\ndata: {}\n\n", lines.to_json());
                if sock.write_all(frame.as_bytes()).await.is_err() {
                    return Ok(());
                }
                chat_sent_to = newest;
                chat_sent_at = tokio::time::Instant::now();
            }
            let (removed, heard) =
                crate::integrations::api::chat_removed_after(handle, chat_heard_removed);
            if heard != chat_heard_removed {
                let frame = format!("event: chat-removed\ndata: {}\n\n", removed.to_json());
                if sock.write_all(frame.as_bytes()).await.is_err() {
                    return Ok(());
                }
                chat_heard_removed = heard;
            }
        }
        match (&mut chat_news, shows_chat) {
            (Some(news), true) => {
                tokio::select! {
                    changed = news.changed() => {
                        let wait = match changed {
                            Ok(()) => FEED_CHAT_GAP.saturating_sub(chat_sent_at.elapsed()),
                            Err(_) => FEED_TICK,
                        };
                        tokio::time::sleep(wait).await;
                    }
                    () = tokio::time::sleep(FEED_TICK) => {}
                }
            }
            _ => tokio::time::sleep(FEED_TICK).await,
        }
    }
}

/// The delay, the keys' looks, and what the deck's tiles show. Only what
/// the deck uses is read: OBS stays connected for scene keys alone.
fn feed_json(phone: &Phone, deck: &Value, rev: u64) -> String {
    let ctrl = &phone.ctrl;
    let phase = ctrl.phase();
    let tiles: Vec<&Value> = deck::tiles(deck).collect();
    let uses = |kind: &str| tiles.iter().any(|t| t.str_or("type", "") == kind);
    let counter_names: Vec<&str> = tiles
        .iter()
        .filter(|t| t.str_or("type", "") == "counter")
        .map(|t| t.str_or("src", ""))
        .collect();
    let now = super::now_ms();
    let handle = ctrl.integrations();
    let (obs, scene) = match handle {
        Some(h) if uses("scene") || uses("mixer") => h.obs_scene(true),
        _ => ("off", String::new()),
    };
    let has_chats = uses("chat") && !phone.settings.borrow().chats.is_empty();
    let panels = handle.map_or(Value::Null, |h| panels_json(h, &uses, has_chats));
    let counters = handle
        .map(|h| h.counter_values(&counter_names))
        .unwrap_or_default()
        .into_iter()
        .map(|(name, n)| (name, Value::Num(n as f64)));
    let goals = match handle {
        Some(h) if uses("goal") || uses("timer") => h.goals.to_json(),
        _ => Value::Null,
    };
    let keys = handle.map_or(Value::Null, |h| h.deck_keys.to_json(now));
    let pins = handle.map_or(Value::Null, |h| h.pins.to_json());
    // The buffer filling only matters while it fills: sent then, the feed
    // stays quiet the rest of the time.
    let fill = if phase == "preparing" {
        ctrl.buffer_fill_ms()
    } else {
        0
    };
    // Whole seconds: finer would send the whole feed several times a second.
    let seconds = |ms: u32| Value::Num(f64::from(ms.div_ceil(1000)));
    // OBS sends and nobody can see it, as `noneLive` on the dashboard.
    let none_live = ctrl.ingest_alive()
        && ctrl.hold_status().is_none()
        && !phone.settings.borrow().destinations.iter().any(|d| {
            d.enabled
                && (ctrl.destination_failure(&d.id).is_none()
                    || ctrl
                        .existing_destination_state(&d.id)
                        .is_some_and(|state| state.egress_alive.load(Ordering::Relaxed)))
        });
    let hold = ctrl.hold_status().map_or(Value::Null, |hold| {
        json::obj([
            ("reason", json::str(hold.reason.id())),
            ("left_s", Value::Num(hold.remaining.as_secs_f64().ceil())),
        ])
    });
    let tail_s = ctrl
        .tail_left()
        .map_or(0.0, |left| left.as_secs_f64().ceil());
    let auto = ctrl.auto_activates(phone.settings.borrow().auto_activate_when_ready);
    json::obj([
        ("rev", Value::Num(rev as f64)),
        ("phase", json::str(phase)),
        ("auto", Value::Bool(auto)),
        ("hold", hold),
        ("tail_s", Value::Num(tail_s)),
        ("live", Value::Bool(ctrl.ingest_alive())),
        ("armed_ms", Value::Num(ctrl.armed_delay_ms() as f64)),
        ("target_ms", Value::Num(ctrl.target_delay_ms() as f64)),
        // Tenths of a second, as the phone shows it: finer only churns.
        (
            "current_ms",
            Value::Num((ctrl.current_delay_ms() / 100 * 100) as f64),
        ),
        ("fill_ms", Value::Num(fill as f64)),
        ("wait_s", seconds(still_to_save_ms(ctrl))),
        ("on_air", Value::Bool(ctrl.any_destination_alive())),
        ("none", Value::Bool(none_live)),
        ("cut_pending", Value::Bool(ctrl.safe_cut_pending())),
        ("cut_s", seconds(ctrl.safe_cut_remaining_ms())),
        ("obs", json::str(obs)),
        ("scene", json::str(scene)),
        ("counters", Value::Obj(counters.collect())),
        ("goals", goals),
        ("keys", keys),
        ("pins", pins),
        ("panels", panels),
    ])
    .to_json()
}

/// How much video the delay that is on still waits for: a longer one just
/// set, or OBS back after a drop. 0 when it has all it needs.
fn still_to_save_ms(ctrl: &Controller) -> u32 {
    let target = ctrl.target_delay_ms();
    if target == 0 || !ctrl.ingest_alive() || ctrl.hold_status().is_some() {
        return 0;
    }
    ctrl.delay_runs_ms(target)
        .saturating_sub(ctrl.buffer_fill_ms())
}

/// What the deck's panels show: chat, the events list, OBS's mixer. Each
/// only when a tile on the deck shows it. `has_chats`: chats besides
/// Twitch are set up.
fn panels_json(
    handle: &crate::integrations::Handle,
    uses: &dyn Fn(&str) -> bool,
    has_chats: bool,
) -> Value {
    let chat = match uses("chat") {
        true => json::obj([
            (
                "signed_in",
                Value::Bool(handle.twitch.signed_in() || has_chats),
            ),
            ("featured", crate::integrations::api::featured(handle)),
        ]),
        false => Value::Null,
    };
    let alerts = match uses("alerts") {
        true => handle.feed.newest_json(ALERT_LINES),
        false => Value::Null,
    };
    let mixer = match uses("mixer") {
        true => Value::Arr(
            handle
                .obs_audio()
                .into_iter()
                .map(|(name, audio)| {
                    json::obj([
                        ("name", json::str(name)),
                        ("muted", Value::Bool(audio.muted)),
                        // Thousandths: a fader can't show finer.
                        ("mul", Value::Num((audio.mul * 1000.0).round() / 1000.0)),
                    ])
                })
                .collect(),
        ),
        false => Value::Null,
    };
    json::obj([("chat", chat), ("alerts", alerts), ("mixer", mixer)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deck_pages_allow_every_emote_host_and_no_other() {
        for headers in [PAGE_HEADERS, PC_PAGE_HEADERS] {
            let img = headers
                .split("img-src")
                .nth(1)
                .unwrap()
                .split(';')
                .next()
                .unwrap();
            let hosts: Vec<&str> = img
                .split_whitespace()
                .filter_map(|h| h.strip_prefix("https://"))
                .collect();
            assert_eq!(hosts, crate::integrations::chat_log::EMOTE_HOSTS);
        }
    }

    /// The dashboard answers (status, type, body), this server (status,
    /// body, cookie): mixed up, the phone reads "application/json" as JSON.
    #[test]
    fn show_on_stream_answers_the_phone_with_json() {
        let body = r#"{"ok":true,"shown":false}"#;
        let (status, sent, cookie) = as_reply(("200 OK", "application/json", body.into()));
        assert_eq!((status, cookie.as_str()), ("200 OK", ""));
        assert!(json::parse(&sent).is_ok_and(|v| v.bool_or("ok", false)));
    }

    #[test]
    fn a_deck_keeps_its_name_until_it_changes() {
        let deck = r#"{"v":1,"tabs":[]}"#;
        assert_eq!(deck_rev(deck), deck_rev(deck));
        assert_ne!(deck_rev(deck), deck_rev(""));
        let exact = 1u64 << 53;
        assert!(deck_rev(deck) < exact, "a page reads it back exactly");
    }

    #[test]
    fn the_address_is_the_one_a_browser_sends() {
        let at = |port| own_host(SocketAddrV4::new([192, 168, 1, 5].into(), port));
        assert_eq!(at(7801), "192.168.1.5:7801");
        assert_eq!(at(80), "192.168.1.5", "browsers leave :80 out");
    }

    #[test]
    fn headers_are_read_by_name_whatever_their_case() {
        let head = "GET / HTTP/1.1\r\nHOST: 192.168.1.5:7801\r\nOrigin: http://x\r\n\r\n";
        assert_eq!(header(head, "host"), "192.168.1.5:7801");
        assert_eq!(header(head, "origin"), "http://x");
        assert_eq!(header(head, "cookie"), "");
    }
}
