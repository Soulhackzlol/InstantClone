//! Built-in web UI - first-run wizard, dashboard, settings, overlay, and
//! a small JSON state/config API. Hand-rolled HTTP/1.1 so we don't pull
//! hyper/axum into the RAM budget.
//!
//! Routes
//!     GET  /              - wizard (when !configured) or dashboard
//!     GET  /overlay       - OBS browser-source overlay
//!     GET  /state         - live JSON (delay, fill, alive, stats)
//!     GET  /config        - current settings (stream key NOT echoed)
//!     POST /config        - apply settings (form-encoded)
//!     POST /delay         - ms=NNN, sets target delay live
//!     POST /go-live       - convenience for delay=0
//!     POST /test-egress   - TCP-tests the configured platform endpoint
//!     GET  /platforms     - list of supported platforms (for UI dropdown)

use crate::config::{self, Settings};
use crate::controller::Controller;
use crate::rtmp::client::EgressUrl;
use crate::sysstat::SysStat;
use std::io;
use std::net::ToSocketAddrs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

/// Serializes read-modify-write cycles on the single per-process settings
/// channel. Each mutating handler does `settings.borrow().clone()` -> mutate
/// -> `settings.send(whole_struct)`; a connection runs per task, so without
/// this lock two overlapping POSTs each start from the same snapshot and the
/// later `send()` clobbers the other's change. That lost update used to
/// silently reset the `configured` flag and bounce users into the first-run
/// wizard. This is the one lock that deliberately keeps `std`'s poison
/// serializes the read-modify-write-send cycle so concurrent POSTs can't
/// clobber each other. Uses `crate::sync::Mutex` like the rest of the codebase:
/// under `panic = "abort"` a poisoned lock is unreachable in release, and the
/// fail-fast path in debug is the right signal (see `crate::sync`). The
/// critical section never `.await`s (the `!Send` guard makes that a compile
/// error), so it is safe to take from the sync persist/overlay handlers.
static SETTINGS_WRITE_LOCK: crate::sync::Mutex<()> = crate::sync::Mutex::new(());

/// Take the settings write lock for a full read-modify-write-send cycle. Hold
/// the guard from just before `settings.borrow().clone()` until after
/// `settings.send(..)`.
pub(crate) fn settings_write_guard() -> std::sync::MutexGuard<'static, ()> {
    SETTINGS_WRITE_LOCK.lock()
}

/// True when at least one destination is enabled and fully addressable (a
/// resolvable egress URL with a stream key). This is the "ready to stream"
/// condition first-run setup waits for, and the only thing that raises the
/// `configured` latch. It never lowers it: once setup is complete, turning
/// the last destination off or deleting it keeps the user on the dashboard
/// rather than reopening the wizard - only an explicit full reset clears the
/// flag. See `post_destination_toggle` / `post_destination_delete`.
fn has_streamable_dest(s: &Settings) -> bool {
    s.destinations
        .iter()
        .any(|d| d.enabled && d.is_well_formed())
}

pub async fn run(
    addr: String,
    ctrl: Arc<Controller>,
    settings: Arc<watch::Sender<Settings>>,
    cfg_path: PathBuf,
    auth: Arc<crate::auth::AuthState>,
) -> io::Result<()> {
    let listener = TcpListener::bind(&addr).await?;
    // Don't let a restart/self-update child inherit this listener, or the port
    // stays bound after we exit and the new instance can't reclaim it.
    crate::self_update::dont_inherit(&listener);
    log_line!("[web] listening on http://{}", addr);
    // Single shared sampler: CPU% needs the previous sample to compute a
    // delta, so we cannot construct one per request.
    let sysstat = Arc::new(SysStat::new());
    loop {
        let (sock, peer) = listener.accept().await?;
        let ctrl = ctrl.clone();
        let settings = settings.clone();
        let cfg_path = cfg_path.clone();
        let sysstat = sysstat.clone();
        let auth = auth.clone();
        // Peer IP keys the login rate limiter. Behind a reverse proxy every
        // request shares the proxy's IP, which just makes the limit global -
        // safe, since a spoofed X-Forwarded-For must never relax it.
        let peer_ip = peer.ip().to_string();
        tokio::spawn(async move {
            let _ = serve(sock, ctrl, settings, cfg_path, sysstat, auth, peer_ip).await;
        });
    }
}

async fn serve(
    mut sock: TcpStream,
    ctrl: Arc<Controller>,
    settings: Arc<watch::Sender<Settings>>,
    cfg_path: PathBuf,
    sysstat: Arc<SysStat>,
    auth: Arc<crate::auth::AuthState>,
    peer_ip: String,
) -> io::Result<()> {
    // Read until the headers terminator. For our POST bodies (config form,
    // <2 KB) this single read is enough - but be defensive about partials.
    let mut buf = vec![0u8; 16 * 1024];
    let mut used = 0usize;
    let head_end;
    // Total deadline for the whole request-head read, so a slowloris client
    // dripping one byte at a time can't pin a connection (and its buffers / FD)
    // open forever. A deadline bounds the aggregate, unlike a per-read timeout.
    let head_deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let n = match tokio::time::timeout_at(head_deadline, sock.read(&mut buf[used..])).await {
            Ok(r) => r?,
            Err(_) => return Ok(()), // headers took too long; drop
        };
        if n == 0 {
            return Ok(());
        }
        used += n;
        if let Some(idx) = find_subslice(&buf[..used], b"\r\n\r\n") {
            head_end = idx + 4;
            break;
        }
        if used >= buf.len() {
            // Header section larger than our buffer - refuse politely
            // instead of dropping the TCP connection without explanation.
            let _ = sock
                .write_all(
                    b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await;
            return Ok(());
        }
    }

    let head_str = std::str::from_utf8(&buf[..head_end]).unwrap_or("");
    let (method, path, content_length) = parse_request_head(head_str);
    // A body we cannot read honestly. Answering 400 keeps a malformed request
    // from being run as a well-formed one with no arguments - which for
    // `POST /arm` would mean dropping a live delay. See `parse_request_head`.
    let Some(content_length) = content_length else {
        let body =
            r#"{"ok":false,"error":"malformed Content-Length or unsupported Transfer-Encoding"}"#;
        write_simple(&mut sock, "400 Bad Request", "application/json", body, "").await?;
        return Ok(());
    };
    let (origin, host) = parse_origin_host(head_str);

    // CSRF guard - block cross-origin browser POSTs. See `allow_csrf`
    // for the policy. Pre-flight OPTIONS gets a generic 204 so browsers
    // doing a CORS preflight don't see this as a hard reject.
    if method == "OPTIONS" {
        let r = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\n\
                 Access-Control-Allow-Methods: GET, POST\r\n\
                 Access-Control-Allow-Headers: content-type\r\nConnection: close\r\n\r\n";
        sock.write_all(r.as_bytes()).await?;
        return Ok(());
    }
    if !allow_csrf(method, path, &origin, &host) {
        let body = r#"{"ok":false,"error":"cross-origin POSTs are blocked (CSRF guard)"}"#;
        let r = format!(
            "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        sock.write_all(r.as_bytes()).await?;
        return Ok(());
    }

    // Strip the query string once for ALL fast-path matches. Without this,
    // `GET /?utm=x` (browsers do this automatically when arriving from a
    // shared link) would fall through to the slow path and 404, because
    // `path` here still carries the `?...` suffix.
    let bare_path = path.split_once('?').map(|(p, _)| p).unwrap_or(path);

    // Request body: only POST routes (the config form, login, the auth
    // mutations) consume one, so we read a body for POST alone. A GET or HEAD
    // that advertises a large Content-Length therefore never makes us allocate
    // or block reading a body it has no business sending - it is served (or
    // gated) straight from the head we already have.
    const MAX_BODY: usize = 32 * 1024 * 1024;
    let body_buf = if method == "POST" {
        if content_length > MAX_BODY {
            let body = br#"{"ok":false,"error":"body too large (max 32 MB)"}"# as &[u8];
            let r = format!(
                "HTTP/1.1 413 Payload Too Large\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            sock.write_all(r.as_bytes()).await?;
            sock.write_all(body).await?;
            return Ok(());
        }
        let mut b = buf[head_end..used].to_vec();
        // Same idea as the header deadline: bound the whole body read so a
        // client advertising a large Content-Length can't feed it one slow
        // byte at a time.
        let body_deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
        while b.len() < content_length {
            let mut tmp = [0u8; 4096];
            let n = match tokio::time::timeout_at(body_deadline, sock.read(&mut tmp)).await {
                Ok(r) => r?,
                Err(_) => break, // body took too long; refused below
            };
            if n == 0 {
                break;
            }
            b.extend_from_slice(&tmp[..n]);
        }
        // The client stopped (EOF or the deadline) before the body it
        // announced. Running the route on the fragment would read a cut-off
        // `ms=30000` as `ms=3` and arm that, so refuse instead.
        if b.len() < content_length {
            let body = r#"{"ok":false,"error":"request body shorter than its Content-Length"}"#;
            write_simple(&mut sock, "400 Bad Request", "application/json", body, "").await?;
            return Ok(());
        }
        // Drop any pipelined bytes past this request (we always Connection:
        // close, so there is no next request on this socket anyway).
        b.truncate(content_length);
        b
    } else {
        Vec::new()
    };
    // Same reasoning as the Content-Length refusal: reading a body that is not
    // UTF-8 as "" would run `POST /arm` with no `ms`, which is a disarm.
    let Ok(body) = std::str::from_utf8(&body_buf) else {
        let body = r#"{"ok":false,"error":"request body is not valid UTF-8"}"#;
        write_simple(&mut sock, "400 Bad Request", "application/json", body, "").await?;
        return Ok(());
    };

    // Optional dashboard auth. Off by default (a single is_empty() inside),
    // fail-closed once a password is set. The whole security-critical surface
    // lives in one auditable function; a `Handled` result means it already
    // wrote a response (login page, 401, redirect, an /auth/* mutation).
    let (dock_set_cookie, is_admin) = match auth_gate(
        &mut sock, method, path, bare_path, head_str, body, &settings, &cfg_path, &auth, &peer_ip,
    )
    .await?
    {
        AuthDecision::Handled => return Ok(()),
        AuthDecision::Allow { cookie, is_admin } => (cookie, is_admin),
    };

    // Keep the test receiver private. Forward only its video, without cookies.
    if bare_path.starts_with("/preview/")
        && settings.borrow().dashboard_password_hash.is_empty()
        && !from_this_pc(&peer_ip, head_str)
    {
        return write_simple(
            &mut sock,
            "403 Forbidden",
            "text/plain",
            "Set a dashboard password to access the preview remotely.",
            "",
        )
        .await;
    }
    if method == "GET" && bare_path == "/preview/live.flv" {
        let Ok(mut upstream) =
            TcpStream::connect(("127.0.0.1", crate::config::SINK_WEB_PORT)).await
        else {
            return write_simple(
                &mut sock,
                "503 Service Unavailable",
                "text/plain",
                "Test receiver offline",
                "",
            )
            .await;
        };
        upstream
            .write_all(b"GET /live.flv HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await?;
        let (mut client_read, mut client_write) = sock.split();
        let mut closed = [0u8; 1];
        tokio::select! {
            result = tokio::io::copy(&mut upstream, &mut client_write) => { result?; }
            _ = client_read.read(&mut closed) => {}
        }
        return Ok(());
    }
    if method == "GET" && bare_path == "/preview/" {
        return write_simple(
            &mut sock,
            "200 OK",
            "text/html; charset=utf-8",
            crate::sink::PLAYER_HTML,
            "",
        )
        .await;
    }
    if method == "GET" && bare_path == "/preview/flv.min.js" {
        return write_simple(
            &mut sock,
            "200 OK",
            "text/javascript",
            include_str!("../web/vendor/flv/dist/flv.min.js"),
            "",
        )
        .await;
    }
    // Fast-path: the static dashboard + dock, embedded at build time and
    // written straight from the binary. Embedded as plain text, not gzip:
    // compressed blobs made the exe look packed to antivirus scanners
    // (issue #101), and every request is local, so compression saved
    // nothing on the wire.
    if method == "GET" && (bare_path == "/" || bare_path == "/dock" || bare_path == "/chat") {
        let blob: &'static [u8] = match bare_path {
            "/" => INDEX_HTML,
            "/dock" => DOCK_HTML,
            _ => CHAT_HTML,
        };
        let r = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\
             Content-Length: {}\r\n\
             Access-Control-Allow-Origin: *\r\n{}Cache-Control: no-store\r\nConnection: close\r\n\r\n",
            blob.len(),
            dock_set_cookie
        );
        sock.write_all(r.as_bytes()).await?;
        sock.write_all(blob).await?;
        return Ok(());
    }

    // The pages' static scripts, the same fast-path as the dashboard. The
    // Overlay Studio runtime goes to the dashboard tab only; baked overlays
    // inline what they need and never request it.
    if method == "GET"
        && (bare_path == "/overlay-runtime.js"
            || bare_path == "/dock.js"
            || bare_path == "/integrations.js"
            || bare_path == "/studio.js"
            || bare_path == "/chat-overlay.js")
    {
        let blob: &'static [u8] = match bare_path {
            "/dock.js" => DOCK_JS,
            "/integrations.js" => INTEGRATIONS_JS,
            "/studio.js" => STUDIO_JS,
            "/chat-overlay.js" => CHAT_OVERLAY_JS,
            _ => OVERLAY_RUNTIME_JS,
        };
        let r = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/javascript; charset=utf-8\r\n\
             Content-Length: {}\r\n\
             Access-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            blob.len()
        );
        sock.write_all(r.as_bytes()).await?;
        sock.write_all(blob).await?;
        return Ok(());
    }

    if method == "GET" && bare_path == "/chat-overlay.css" {
        let css = "text/css; charset=utf-8";
        return write_page(&mut sock, css, CHAT_OVERLAY_CSS).await;
    }
    // The chat overlay's editor, which the dashboard shows in a frame.
    if method == "GET" && bare_path == "/chat-editor" {
        let html = "text/html; charset=utf-8";
        return write_page(&mut sock, html, CHAT_EDITOR_HTML).await;
    }

    // The pages' strings: English needs none, so its file is the bare
    // translator; any other language's file carries its strings too.
    if method == "GET" && bare_path == "/i18n.js" {
        let blob = match page_language(&settings.borrow().ui_language, head_str) {
            "es" => I18N_ES_JS,
            _ => I18N_EN_JS,
        };
        let r = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/javascript; charset=utf-8\r\n\
             Content-Length: {}\r\n\
             Cache-Control: no-store\r\nConnection: close\r\n\r\n",
            blob.len()
        );
        sock.write_all(r.as_bytes()).await?;
        sock.write_all(blob).await?;
        return Ok(());
    }

    // Optional VOD-unlocker OBS script, handed to the browser as a Save-As
    // attachment. Serving it (rather than writing it server-side to a fixed
    // path) lets the user drop it wherever their OBS scripts folder actually
    // lives - portable installs vary, and OBS loads scripts by absolute path.
    // The bytes are embedded (see VOD_UNLOCKER_LUA), so this always matches
    // the running binary and needs no network round-trip.
    if method == "GET" && bare_path == "/obs/vod-script/download" {
        let blob = VOD_UNLOCKER_LUA.as_bytes();
        let r = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/x-lua; charset=utf-8\r\n\
             Content-Disposition: attachment; filename=\"optional-vod-unlocker.lua\"\r\n\
             Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            blob.len()
        );
        sock.write_all(r.as_bytes()).await?;
        sock.write_all(blob).await?;
        return Ok(());
    }

    // Server-Sent Events: long-lived stream of state JSON. Beats per-tab
    // 500 ms polling on idle CPU because (a) no HTTP/CSRF overhead per
    // tick and (b) the wire only carries frames when something actually
    // changed. Clients fall back to `GET /state` polling if EventSource
    // is unavailable or the connection drops.
    if method == "GET" && bare_path == "/events" {
        let feed = Feed::Dashboard {
            to_other_site: is_other_site(head_str),
        };
        return handle_sse(sock, ctrl, settings, sysstat, feed).await;
    }
    // The chat dock, popout and on-stream chat: each line the moment it is
    // heard, on one held connection.
    if method == "GET" && bare_path == "/dock/chat-events" {
        return handle_chat_sse(sock, ctrl, settings, path, head_str).await;
    }

    // The phone deck's editor on this PC (Integrations, Phone deck): the phone's
    // own page and calls, behind the dashboard's gate (`/phone/` is Admin).
    if let Some(rest) = bare_path.strip_prefix("/phone/deck") {
        if let (true, Some(phone)) = (
            rest.is_empty() || rest.starts_with('/'),
            crate::phone::service(),
        ) {
            return crate::phone::serve_pc(sock, phone.clone(), method, rest, body).await;
        }
    }

    // The overlay's own feed. Same machinery, a payload carrying nothing but
    // what a widget paints - see `overlay_state_json` for why an overlay gets
    // its own rather than a share of the dashboard's.
    if method == "GET" && bare_path == "/overlay-events" {
        return handle_sse(sock, ctrl, settings, sysstat, Feed::Overlay).await;
    }
    // Chat, the featured message and the vote, for an overlay's own layers.
    if method == "GET" && bare_path == "/overlay-chat-events" {
        let key = query_param(path, "key").unwrap_or_default();
        if !crate::crypto::constant_time_eq(key.as_bytes(), chat_key().as_bytes()) {
            // Readable, so a page from before a restart knows to load again.
            let body = r#"{"ok":false,"error":"only InstantClone's own overlays read this"}"#;
            let any = "Access-Control-Allow-Origin: *\r\n";
            return write_simple(&mut sock, "403 Forbidden", "application/json", body, any).await;
        }
        return handle_overlay_chat_sse(sock, ctrl, path, head_str).await;
    }
    // A sound or picture uploaded for alerts.
    if method == "GET" {
        if let Some(name) = bare_path.strip_prefix("/alerts/media/") {
            return serve_alert_media(&mut sock, &cfg_path, name).await;
        }
    }
    // The alerts browser source's feed: what "Show on stream" steps put up.
    if method == "GET" && bare_path == "/alerts-events" {
        let feed = Feed::Alerts {
            in_obs: from_obs_browser(head_str),
        };
        return handle_sse(sock, ctrl, settings, sysstat, feed).await;
    }

    // Lifecycle controls (admin-gated by auth_gate above): acknowledge and
    // flush the 200 to the client BEFORE tripping the shutdown signal. The main
    // loop can exit the process the instant its egress teardown finishes, so
    // signalling first would race our own exit and drop the response. Write,
    // half-close so the FIN follows the bytes, then signal.
    if method == "POST" && (bare_path == "/app/restart" || bare_path == "/app/quit") {
        let restart = bare_path == "/app/restart";
        let payload = if restart {
            r#"{"ok":true,"restarting":true}"#
        } else {
            r#"{"ok":true,"quitting":true}"#
        };
        write_simple(&mut sock, "200 OK", "application/json", payload, "").await?;
        let _ = sock.shutdown().await;
        if restart {
            ctrl.request_restart();
        } else {
            ctrl.request_quit();
        }
        return Ok(());
    }
    // One-click update: download and verify first, so any failure is a clean
    // JSON error and nothing changes. Then it is a restart like the one
    // above: the update is installed at the end of main's clean shutdown
    // (see `self_update::restart_now`), so destinations still get their
    // deleteStream and nothing is lost to a hard exit.
    if method == "POST" && bare_path == "/update/apply" {
        // One at a time, from the click until the restart: a second click or
        // tab while the first downloads would write the same staged file
        // under it, and the first install's checksum would then refuse it.
        use std::sync::atomic::{AtomicBool, Ordering};
        static APPLYING: AtomicBool = AtomicBool::new(false);
        let staged = if crate::self_update::is_staged() || APPLYING.swap(true, Ordering::SeqCst) {
            Err("An update is already installing.".to_string())
        } else {
            let prepared = tokio::task::spawn_blocking(crate::self_update::prepare)
                .await
                .unwrap_or_else(|_| Err("the update task stopped unexpectedly".into()));
            if prepared.is_err() {
                APPLYING.store(false, Ordering::SeqCst);
            }
            prepared
        };
        let payload = match &staged {
            Ok(s) => format!(
                r#"{{"ok":true,"restarting":true,"version":{},"rebuild":{}}}"#,
                crate::config::json_str(&s.version),
                s.rebuild
            ),
            Err(msg) => format!(r#"{{"ok":false,"error":{}}}"#, crate::config::json_str(msg)),
        };
        // The update goes ahead even if the page that asked is gone by now:
        // returning here would leave it unstaged with APPLYING still set, so
        // every later click would read "already installing".
        let _ = write_simple(&mut sock, "200 OK", "application/json", &payload, "").await;
        let _ = sock.shutdown().await;
        if let Ok(s) = staged {
            crate::self_update::stage(s);
            ctrl.request_restart();
        }
        return Ok(());
    }

    // The Stream Deck plugin's install files, as downloads: binary, so they
    // can't go through `route`. Admin-gated by auth_gate (classify_access's
    // default).
    if method == "GET"
        && (bare_path == "/streamdeck/elgato" || bare_path == "/streamdeck/streamdock")
    {
        let name = &bare_path["/streamdeck/".len()..];
        let app = crate::streamdeck::DeckApp::from_name(name).expect("one of the two paths above");
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {}\r\n\
             Content-Disposition: attachment; filename=\"{}\"\r\n\
             Cache-Control: no-store\r\nConnection: close\r\n\r\n",
            app.file().len(),
            app.file_name()
        );
        sock.write_all(head.as_bytes()).await?;
        sock.write_all(app.file()).await?;
        return Ok(());
    }

    // Crash-protection preview: the reconnect screen from the same renderer
    // the stream uses. Binary, so it can't go through `route`. Admin-gated
    // by auth_gate (classify_access's default). A 24-frame strip takes tens
    // of milliseconds to draw, so it renders on a blocking thread: on this
    // runtime's one thread it would stall every destination's egress.
    if method == "GET" && bare_path == "/crash-protection/preview" {
        let query = path.split_once('?').map_or("", |(_, q)| q).to_string();
        let saved = settings.borrow().crash_protection.clone();
        let is_live = ctrl.ingest_alive();
        let preview =
            tokio::task::spawn_blocking(move || crash_protection_preview(&query, &saved, is_live))
                .await
                .map_err(io::Error::other)?;
        let Some((content_type, image)) = preview else {
            // A newer preview for the same editor replaced this one.
            write_simple(&mut sock, "204 No Content", "text/plain", "", "").await?;
            return Ok(());
        };
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
             Cache-Control: no-store\r\nConnection: close\r\n\r\n",
            image.len()
        );
        sock.write_all(head.as_bytes()).await?;
        sock.write_all(&image).await?;
        return Ok(());
    }

    let local_steps_allowed = may_set_up_local_steps(&settings.borrow(), &peer_ip, head_str);
    let caller = RouteCaller {
        is_admin,
        local_steps_allowed,
        from_this_pc: from_this_pc(&peer_ip, head_str),
        is_other_site: is_other_site(head_str),
        may_be_rebound: may_be_rebound(&settings.borrow(), head_str),
    };
    let (status, ctype, payload) = route(
        method, path, body, &ctrl, &settings, &cfg_path, &sysstat, caller,
    )
    .await;
    if method == "POST" {
        log_failed_action(&ctrl, bare_path, status, &payload);
    }

    // ACAO is intentionally restrictive: only GETs that carry no secret, so
    // overlays and widgets loaded from other origins can still read state.
    // Everything else (config, destinations, integrations, logs) gets none,
    // or any website could read stream keys and webhooks from a dashboard
    // without a password. POSTs get none either, except a hook's.
    let acao = if readable_by_any_site(method, bare_path, &payload) {
        "Access-Control-Allow-Origin: *\r\n"
    } else {
        ""
    };
    // An overlay is a page from the overlays folder, which anyone can drop
    // files into. Sandboxed, it runs with an origin of its own: its scripts
    // still paint (the feeds it reads allow any origin), but it can't act
    // as the dashboard, whose API refuses a POST from a foreign origin.
    let sandbox = if method == "GET" && bare_path.starts_with("/overlay/") {
        "Content-Security-Policy: sandbox allow-scripts\r\n"
    } else {
        ""
    };
    let resp = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n{}{}Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        status, ctype, payload.len(), acao, sandbox
    );
    sock.write_all(resp.as_bytes()).await?;
    sock.write_all(payload.as_bytes()).await?;
    Ok(())
}

/// Render the preview for the saved crash-protection settings with any
/// unsaved `crash_protection.*` edits from the query applied on top, so
/// the dashboard can preview before Save. `orientation=vertical` flips it
/// to 9:16; `phase` (0..1) picks the moment of the loop a still shows;
/// `size=thumb` draws the small version the theme picker shows,
/// `size=full` the 1080p one the full-size view plays; `format=mp4`
/// encodes the whole loop as a video instead, the dashboard's preview;
/// `delay` (ms) writes out `{delay}` in the words. Answers the content
/// type with the bytes, or None for a video a newer request from the same
/// editor (`slot`) replaced before it was encoded (see `PreviewQueue`).
/// `is_live`: a stream is on, so a video encodes on one thread; `calm=yes`
/// asks for that too, for one nobody waits on.
fn crash_protection_preview(
    query: &str,
    saved: &crate::crash_protection::CrashProtection,
    is_live: bool,
) -> Option<(&'static str, Vec<u8>)> {
    const DEFAULT_PHASE: f32 = 0.25;
    // Twice the size each is shown at, so they stay sharp on high-DPI
    // screens; full size is what a 1080p stream carries.
    const PREVIEW: (usize, usize) = (960, 540);
    const THUMB: (usize, usize) = (384, 216);
    const FULL: (usize, usize) = (1920, 1080);
    let form = config::parse_form(query);
    let mut settings = saved.clone();
    for (key, value) in &form {
        if let Some(field) = key.strip_prefix(crate::crash_protection::KEY_PREFIX) {
            settings.set(field, value);
        }
    }
    // The delay transition's words, written out for an example delay as
    // the stream will write out the one turned on.
    if let Some(delay_ms) = form
        .get("delay")
        .and_then(|value| value.parse::<u32>().ok())
    {
        settings.headline = crate::delay_transition::with_delay(&settings.headline, delay_ms);
        settings.subline = crate::delay_transition::with_delay(&settings.subline, delay_ms);
    }
    let (long_side, short_side) = match form.get("size").map(String::as_str) {
        Some("thumb") => THUMB,
        Some("full") => FULL,
        _ => PREVIEW,
    };
    let (width, height) = if form.get("orientation").map(String::as_str) == Some("vertical") {
        (short_side, long_side)
    } else {
        (long_side, short_side)
    };
    if form.get("format").map(String::as_str) == Some("mp4") {
        let ticket = PREVIEWS.ticket(form.get("slot").map(String::as_str));
        let _turn = PREVIEWS.turn(ticket)?;
        let is_quiet = is_live || form.get("calm").map(String::as_str) == Some("yes");
        if let Some(video) = crate::slate::preview_mp4(&settings, width, height, is_quiet) {
            return Some(("video/mp4", video));
        }
    }
    let phase = form
        .get("phase")
        .and_then(|value| value.parse::<f32>().ok())
        .filter(|value| (0.0..1.0).contains(value))
        .unwrap_or(DEFAULT_PHASE);
    let image = crate::slate::preview_png(&settings, width, height, phase);
    Some(("image/png", image))
}

/// Video previews encode one at a time. Each is a whole loop, and an
/// editor asks for a new one 250 ms after each edit, so a streamer
/// dragging a colour picker while live would otherwise stack encodes and
/// take cores from OBS. A request that a newer one from the same editor
/// replaced while it waited is dropped before it encodes.
struct PreviewQueue {
    turn: std::sync::Mutex<()>,
    tickets: std::sync::atomic::AtomicU64,
    /// The newest ticket of each editor, in `PREVIEW_SLOTS` order.
    newest: [std::sync::atomic::AtomicU64; PREVIEW_SLOTS.len()],
}

/// The editors that ask for video previews: the crash screen's, the delay
/// transition's, and the full-size view.
const PREVIEW_SLOTS: [&str; 3] = ["crash", "transition", "full"];

static PREVIEWS: PreviewQueue = PreviewQueue::new();

/// A place in the `PreviewQueue`: its number and the editor it is for.
#[derive(Clone, Copy)]
struct PreviewTicket {
    number: u64,
    slot: Option<usize>,
}

impl PreviewQueue {
    const fn new() -> Self {
        use std::sync::atomic::AtomicU64;
        Self {
            turn: std::sync::Mutex::new(()),
            tickets: AtomicU64::new(0),
            newest: [const { AtomicU64::new(0) }; PREVIEW_SLOTS.len()],
        }
    }

    /// A ticket for the editor named `slot`: from now on its newest. A
    /// request naming no known editor is never replaced.
    fn ticket(&self, slot: Option<&str>) -> PreviewTicket {
        use std::sync::atomic::Ordering;
        let number = self.tickets.fetch_add(1, Ordering::Relaxed) + 1;
        let slot = slot.and_then(|name| PREVIEW_SLOTS.iter().position(|s| *s == name));
        if let Some(slot) = slot {
            self.newest[slot].store(number, Ordering::Relaxed);
        }
        PreviewTicket { number, slot }
    }

    /// Wait for the encode turn. None when a newer ticket for the same
    /// editor was taken meanwhile: that request will draw it instead.
    fn turn(&self, ticket: PreviewTicket) -> Option<std::sync::MutexGuard<'_, ()>> {
        use std::sync::atomic::Ordering;
        // A preview that panicked held it last; the lock guards no data.
        let turn = self.turn.lock().unwrap_or_else(|e| e.into_inner());
        let is_newest = ticket
            .slot
            .is_none_or(|slot| self.newest[slot].load(Ordering::Relaxed) == ticket.number);
        is_newest.then_some(turn)
    }
}

/// Result of the auth gate: either it already wrote a response (login page,
/// 401, redirect, or an /auth/* mutation) and the caller returns, or the
/// request is allowed through with an optional `/dock` Set-Cookie header.
enum AuthDecision {
    Handled,
    /// The request may proceed. `cookie` is an optional Set-Cookie line (the
    /// dock-token handoff); `is_admin` is true for a full dashboard session or
    /// when auth is off, false for a dock-token-only caller. Routes use it to
    /// redact secrets and refuse settings writes for the dock.
    Allow {
        cookie: String,
        is_admin: bool,
    },
}

/// The optional dashboard-auth gate, kept in one auditable place so `serve()`
/// stays readable and the entire security surface (login, logout, the
/// fail-closed public/control/admin gate, and the /auth/* management endpoints)
/// is reviewable together. Off by default: with no password set it returns
/// `Allow` after a single `is_empty()`.
#[allow(clippy::too_many_arguments)]
async fn auth_gate(
    sock: &mut TcpStream,
    method: &str,
    path: &str,
    bare_path: &str,
    head_str: &str,
    body: &str,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
    auth: &Arc<crate::auth::AuthState>,
    peer_ip: &str,
) -> io::Result<AuthDecision> {
    let mut dock_set_cookie = String::new();
    // True for a full dashboard session and (below) when auth is off entirely.
    // Flipped to the session state once a password is set, so a dock-token
    // caller is marked non-admin and routes can redact secrets from it.
    let mut is_admin = true;

    // OFF BY DEFAULT: with no password set this is a single is_empty() on the
    // borrow (no allocation, no clone) and we fall straight through. Once a
    // password is set it fails closed - see `classify_access` (default = admin).
    if !settings.borrow().dashboard_password_hash.is_empty() {
        let (pw_hash, dock_token) = {
            let s = settings.borrow();
            (s.dashboard_password_hash.clone(), s.dock_token.clone())
        };
        let names = cookie_names(cfg_path);
        let cookies = parse_cookies(head_str);
        // This setup's cookie first. The old shared name only counts when it
        // holds a session of ours (one from before the update); another
        // copy's token in it is simply not valid here.
        let ours = cookies
            .get(&names.session)
            .filter(|token| auth.validate_session(token));
        let legacy = cookies
            .get(LEGACY_SESSION_COOKIE)
            .filter(|token| auth.validate_session(token));
        let session_from_legacy = ours.is_none() && legacy.is_some();
        let session_cookie = ours.or(legacy).cloned().unwrap_or_default();
        let has_session = !session_cookie.is_empty();
        // Only a real session is admin; a dock token authorizes Control routes
        // but never confers admin, so it never sees a redacted-away secret.
        is_admin = has_session;

        // --- login page + login/logout (reachable without a session) ---
        if method == "GET" && bare_path == "/login" {
            write_simple(sock, "200 OK", "text/html; charset=utf-8", LOGIN_HTML, "").await?;
            return Ok(AuthDecision::Handled);
        }
        if method == "POST" && bare_path == "/login" {
            // Rate-limit BEFORE hashing so a locked-out or spamming client
            // burns no CPU. Vital on the single-threaded runtime, where a
            // 230ms hash on every attempt would otherwise stall the stream.
            // begin_login_attempt counts this try as it checks, so N concurrent
            // requests can't all clear the gate before the hash below resolves.
            if let Err(wait) = auth.begin_login_attempt(peer_ip) {
                let msg = format!(
                    r#"{{"ok":false,"error":"too many attempts, wait {}s"}}"#,
                    wait.as_secs() + 1
                );
                write_simple(sock, "429 Too Many Requests", "application/json", &msg, "").await?;
                return Ok(AuthDecision::Handled);
            }
            let password = crate::config::parse_form(body)
                .get("password")
                .cloned()
                .unwrap_or_default();
            // PBKDF2 off the runtime thread so the stream never hitches.
            let hash_for = pw_hash.clone();
            let ok = tokio::task::spawn_blocking(move || {
                crate::crypto::verify_password(&password, &hash_for)
            })
            .await
            .unwrap_or(false);
            if ok {
                auth.record_success(peer_ip);
                let token = auth.create_session();
                let set = format!(
                    "Set-Cookie: {}={}; HttpOnly; SameSite=Strict; Path=/{}\r\n",
                    names.session,
                    token,
                    secure_flag(head_str)
                );
                write_simple(sock, "200 OK", "application/json", r#"{"ok":true}"#, &set).await?;
                return Ok(AuthDecision::Handled);
            }
            // The attempt was already counted by begin_login_attempt above.
            write_simple(
                sock,
                "401 Unauthorized",
                "application/json",
                r#"{"ok":false,"error":"wrong password"}"#,
                "",
            )
            .await?;
            return Ok(AuthDecision::Handled);
        }
        if method == "POST" && bare_path == "/logout" {
            if !session_cookie.is_empty() {
                auth.revoke_session(&session_cookie);
            }
            let mut clear = clear_cookie(&names.session);
            if session_from_legacy {
                clear.push_str(&clear_cookie(LEGACY_SESSION_COOKIE));
            }
            write_simple(sock, "200 OK", "application/json", r#"{"ok":true}"#, &clear).await?;
            return Ok(AuthDecision::Handled);
        }

        // --- the gate for every other route ---
        let access = classify_access(method, bare_path);
        let is_dock_token = |supplied: &str| {
            !dock_token.is_empty()
                && crate::crypto::constant_time_eq(supplied.as_bytes(), dock_token.as_bytes())
        };
        let query_token = query_param(path, "token");
        let dock_cookie = cookies.get(&names.dock).is_some_and(|t| is_dock_token(t));
        let legacy_dock_cookie = cookies
            .get(LEGACY_DOCK_COOKIE)
            .is_some_and(|t| is_dock_token(t));
        // A ?token in the URL decides on its own, as it always has.
        let has_dock = match &query_token {
            Some(token) => is_dock_token(token),
            None => dock_cookie || legacy_dock_cookie,
        };
        let allowed = match access {
            Access::Public => true,
            Access::Control => has_session || has_dock,
            Access::Admin => has_session,
        };
        if !allowed {
            // Browser navigation to a protected page bounces to /login; an
            // API/XHR call gets a clean 401 the dashboard can react to.
            if method == "GET" && wants_html(head_str) {
                let r = "HTTP/1.1 302 Found\r\nLocation: /login\r\n\
                         Content-Length: 0\r\nConnection: close\r\n\r\n";
                sock.write_all(r.as_bytes()).await?;
                return Ok(AuthDecision::Handled);
            }
            write_simple(
                sock,
                "401 Unauthorized",
                "application/json",
                r#"{"ok":false,"error":"authentication required"}"#,
                "",
            )
            .await?;
            return Ok(AuthDecision::Handled);
        }
        // Dock authenticated via ?token: hand it a cookie so its later
        // same-origin control calls (which won't carry the query) are allowed.
        // Persistent (Max-Age), because OBS drops session cookies when it
        // closes: a second dock opened by a link without the token would
        // otherwise land on the login page after every OBS restart. Rotating
        // the token still retires it, as the gate compares against the new one.
        // A dock still on the old shared cookie moves to this setup's own.
        let is_dock_page = bare_path == "/dock" || bare_path == "/chat";
        if is_dock_page && has_dock && (query_token.is_some() || !dock_cookie) {
            dock_set_cookie = format!(
                "Set-Cookie: {}={}; HttpOnly; SameSite=Strict; Path=/; Max-Age={DOCK_COOKIE_MAX_AGE_SECS}{}\r\n",
                names.dock,
                dock_token,
                secure_flag(head_str)
            );
        }
    }

    // DNS rebinding guard. With no password, the browser's same-origin rule
    // is all that keeps a website away from this API, and a site whose name
    // re-resolves to 127.0.0.1 passes it: its pages become "same origin" with
    // the dashboard and could save an integration that runs a program. Such a
    // request names the attacker's domain in Host, while the dashboard is
    // reached by an IP or localhost. A password closes this on its own (the
    // session cookie never belongs to the attacker's origin), so names stay
    // allowed then, for reverse proxies and LAN host names.
    if classify_access(method, bare_path) != Access::Public
        && may_be_rebound(&settings.borrow(), head_str)
    {
        write_simple(
            sock,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            "Open InstantClone by its address (http://127.0.0.1:<port>), \
             or set a dashboard password to reach it by name.",
            "",
        )
        .await?;
        return Ok(AuthDecision::Handled);
    }

    // Auth management (cookie-bearing responses). Reached only after the gate
    // above (these classify as admin, so session-gated when auth is on); open
    // when auth is off so the very first password can be set locally.
    if method == "POST" && bare_path == "/auth/set-password" {
        // Bootstrapping the FIRST password is the one admin action reachable
        // without a session (there is no session to require yet), so restrict
        // that single case to loopback. On a bind-all box this stops a LAN peer
        // from seizing the dashboard before the owner sets a password; changing
        // an existing password already required an admin session at the gate.
        let first_time = settings.borrow().dashboard_password_hash.is_empty();
        if first_time && !from_this_pc(peer_ip, head_str) {
            write_simple(
                sock,
                "403 Forbidden",
                "application/json",
                r#"{"ok":false,"error":"the first password must be set from the local machine"}"#,
                "",
            )
            .await?;
            return Ok(AuthDecision::Handled);
        }
        let pw = crate::config::parse_form(body)
            .get("password")
            .cloned()
            .unwrap_or_default();
        // Enforce a minimum server-side, not just in the UI, so a short
        // password can't be set via a direct API call.
        if pw.chars().count() < 8 {
            write_simple(
                sock,
                "400 Bad Request",
                "application/json",
                r#"{"ok":false,"error":"password must be at least 8 characters"}"#,
                "",
            )
            .await?;
            return Ok(AuthDecision::Handled);
        }
        let hash = tokio::task::spawn_blocking(move || crate::crypto::hash_password(&pw))
            .await
            .unwrap_or_default();
        if hash.is_empty() {
            write_simple(
                sock,
                "500 Internal Server Error",
                "application/json",
                r#"{"ok":false,"error":"hashing failed"}"#,
                "",
            )
            .await?;
            return Ok(AuthDecision::Handled);
        }
        let saved = {
            let _wl = settings_write_guard();
            let mut ns = settings.borrow().clone();
            ns.dashboard_password_hash = hash;
            if ns.dock_token.is_empty() {
                ns.dock_token = crate::crypto::random_token();
            }
            crate::phone::forget_all_phones(&mut ns);
            save_settings(ns, settings, cfg_path)
        };
        if let Err((status, ctype, body)) = saved {
            write_simple(sock, status, ctype, &body, "").await?;
            return Ok(AuthDecision::Handled);
        }
        // Every prior session dies; issue a fresh one for whoever set it.
        auth.revoke_all();
        crate::phone::sign_out_all();
        let token = auth.create_session();
        let set = format!(
            "Set-Cookie: {}={}; HttpOnly; SameSite=Strict; Path=/{}\r\n",
            cookie_names(cfg_path).session,
            token,
            secure_flag(head_str)
        );
        write_simple(sock, "200 OK", "application/json", r#"{"ok":true}"#, &set).await?;
        return Ok(AuthDecision::Handled);
    }
    if method == "POST" && bare_path == "/auth/disable" {
        // Already disabled when no password is set: a no-op without a config
        // write (and there is no session this request could have proven). When
        // auth is on, the gate above already required an admin session to reach
        // this point.
        if settings.borrow().dashboard_password_hash.is_empty() {
            write_simple(sock, "200 OK", "application/json", r#"{"ok":true}"#, "").await?;
            return Ok(AuthDecision::Handled);
        }
        let saved = {
            let _wl = settings_write_guard();
            let mut ns = settings.borrow().clone();
            ns.dashboard_password_hash.clear();
            ns.dock_token.clear();
            crate::phone::forget_all_phones(&mut ns);
            save_settings(ns, settings, cfg_path)
        };
        if let Err((status, ctype, body)) = saved {
            write_simple(sock, status, ctype, &body, "").await?;
            return Ok(AuthDecision::Handled);
        }
        auth.revoke_all();
        crate::phone::sign_out_all();
        let clear = clear_cookie(&cookie_names(cfg_path).session);
        write_simple(sock, "200 OK", "application/json", r#"{"ok":true}"#, &clear).await?;
        return Ok(AuthDecision::Handled);
    }
    if method == "POST" && bare_path == "/auth/regen-dock" {
        // The dock token only gates anything once a password is set, so refuse
        // to rotate it (and churn config) from an unauthenticated request while
        // auth is off. When auth is on, the gate above already required an admin
        // session to reach this point.
        if settings.borrow().dashboard_password_hash.is_empty() {
            write_simple(
                sock,
                "400 Bad Request",
                "application/json",
                r#"{"ok":false,"error":"enable a dashboard password before rotating the dock token"}"#,
                "",
            )
            .await?;
            return Ok(AuthDecision::Handled);
        }
        let new_token;
        let saved = {
            let _wl = settings_write_guard();
            let mut ns = settings.borrow().clone();
            ns.dock_token = crate::crypto::random_token();
            new_token = ns.dock_token.clone();
            save_settings(ns, settings, cfg_path)
        };
        if let Err((status, ctype, body)) = saved {
            write_simple(sock, status, ctype, &body, "").await?;
            return Ok(AuthDecision::Handled);
        }
        let msg = format!(r#"{{"ok":true,"dock_token":"{}"}}"#, new_token);
        write_simple(sock, "200 OK", "application/json", &msg, "").await?;
        return Ok(AuthDecision::Handled);
    }

    Ok(AuthDecision::Allow {
        cookie: dock_set_cookie,
        is_admin,
    })
}

/// Who is asking, as far as `route` needs to know.
#[derive(Clone, Copy)]
struct RouteCaller {
    is_admin: bool,
    /// The request may set up integration steps that run programs or
    /// write files: it comes from this PC, or the dashboard has a password.
    local_steps_allowed: bool,
    /// The request comes from a browser on this PC (see `from_this_pc`), so
    /// a file opened here opens on the screen of whoever asked.
    from_this_pc: bool,
    /// A page of another origin is asking (see `is_other_site`).
    is_other_site: bool,
    /// The app was reached by a name that could be anyone's (see
    /// `may_be_rebound`).
    may_be_rebound: bool,
}

// The central request dispatcher genuinely needs all of these: the request
// parts, the shared runtime handles, and who the caller is. Bundling them
// into a struct would only move the argument list, not remove it.
#[allow(clippy::too_many_arguments)]
async fn route(
    method: &str,
    path: &str,
    body: &str,
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
    sysstat: &Arc<SysStat>,
    caller: RouteCaller,
) -> (&'static str, &'static str, String) {
    let is_admin = caller.is_admin;
    // Strip ?query - we only read it for /overlay.
    let (bare_path, query) = match path.split_once('?') {
        Some((p, q)) => (p, q),
        None => (path, ""),
    };
    // Pluggable overlays: any GET /overlay/<filename> reads from disk.
    if method == "GET" && bare_path.starts_with("/overlay/") {
        let name = overlay_file_name(&bare_path["/overlay/".len()..]);
        let (status, ctype, page) = serve_overlay_file(&name, settings);
        let page = overlay_page(page, query, !caller.may_be_rebound);
        return (status, ctype, page);
    }
    // Overlay Studio writes: POST /overlays/<slug> saves a baked overlay,
    // POST /overlays/<slug>/delete removes it. The slug is restricted to a
    // safe charset (no separators) so no path can escape overlays_dir.
    // POST /overlays/seeded marks the built-in presets as installed.
    if method == "POST" && bare_path.starts_with("/overlays/") {
        let answer = match overlay_post(&bare_path["/overlays/".len()..], body) {
            OverlayPost::MarkSeeded => overlays_mark_seeded(settings, cfg_path),
            OverlayPost::Delete(slug) => overlay_delete(slug, settings),
            OverlayPost::Save(slug) => overlay_save(slug, body, settings),
        };
        // The files aren't settings, so nothing else tells the pages.
        if answer.0.starts_with("200") {
            crate::revisions::bump(crate::revisions::Topic::Overlays);
        }
        return answer;
    }

    // Dock layouts: GET /docks/<id> returns the saved layout JSON (or
    // `null`); POST /docks/<id> saves the request body as that dock's
    // layout, or clears it when the body is empty. Persisted in settings
    // so a customized dock survives OBS wiping its browser cache.
    if let Some(id) = bare_path.strip_prefix("/docks/") {
        if method == "GET" {
            return dock_layout_get(id, settings);
        }
        if method == "POST" {
            return dock_layout_save(id, body, settings, cfg_path).await;
        }
    }

    // The phone deck card: admin only (`classify_access` lists none of it).
    if bare_path == "/phone" || bare_path.starts_with("/phone/") {
        if let Some(reply) = crate::phone::dashboard_route(method, bare_path, body) {
            return reply;
        }
    }

    // Integrations: `/hooks/<token>` is how outside apps trigger a web call
    // integration; the rest is the dashboard's integrations API.
    if let Some(token) = bare_path.strip_prefix("/hooks/") {
        return crate::integrations::api::hook(ctrl, token, body, query);
    }
    if bare_path.starts_with("/integrations")
        || bare_path.starts_with("/connections/")
        || bare_path.starts_with("/twitch/")
    {
        if let Some(reply) = crate::integrations::api::route(
            method,
            bare_path,
            body,
            ctrl,
            settings,
            cfg_path,
            caller.local_steps_allowed,
        )
        .await
        {
            return reply;
        }
    }

    match (method, bare_path) {
        // GET / and GET /dock are handled in serve() as a fast-path
        // (static embedded page, no allocation, no String round-trip).
        ("GET", "/overlay") => ("200 OK", "text/html; charset=utf-8", overlay_html(query)),
        ("GET", "/alerts") => (
            "200 OK",
            "text/html; charset=utf-8",
            crate::integrations::alerts::page_html(),
        ),
        ("GET", "/state") => {
            crate::revisions::note_poll();
            (
                "200 OK",
                "application/json",
                state_json_for(ctrl, settings, sysstat, caller.is_other_site),
            )
        }
        ("GET", "/overlay-state") => (
            "200 OK",
            "application/json",
            overlay_state_json(ctrl, settings),
        ),
        ("GET", "/config") => (
            "200 OK",
            "application/json",
            // A dock-token caller (is_admin == false) gets the config with the
            // raw ingest key and dock token blanked; a full session gets them.
            settings
                .borrow()
                .to_json(crate::autostart::is_enabled(), is_admin),
        ),
        ("GET", "/docks") => dock_list_json(settings),
        ("GET", "/platforms") => ("200 OK", "application/json", platforms_json()),
        // OBS sends a POST with a system-info payload (CPU/GPU/encoder
        // capabilities + the user's stream-key field as the auth
        // value). We proxy that payload to Twitch's real config
        // endpoint with the streamer's real Twitch key swapped in,
        // then rewrite the response's ingest URL to point back at us
        // so OBS sends multi-track to InstantClone instead of Twitch
        // directly. Falls back to a self-contained static config when
        // no Twitch destination is configured or the upstream call
        // fails. GET is supported as an escape hatch for poking the
        // static fallback from a browser address bar.
        ("POST", "/obs/multitrack-config") => {
            let authorized = {
                let s = settings.borrow();
                eb_request_authorized(body, &s.ingest_key, twitch_destination_key(&s).as_deref())
            };
            let config = obs_multitrack_config_proxy(body, query, ctrl, settings).await;
            // A refused request gets the static config and its publish is
            // turned away: it must not replace the live session's tracks.
            if authorized {
                ctrl.note_eb_config(&config);
            }
            ("200 OK", "application/json", config)
        }
        ("GET", "/obs/multitrack-config") => (
            "200 OK",
            "application/json",
            obs_multitrack_config_static(query, body, settings),
        ),
        ("GET", "/obs/register-status") => (
            "200 OK",
            "application/json",
            obs_register_status_json(settings),
        ),
        // Every OBS on this PC (installed and portable), each registered on
        // its own: the streamer ticks which, and an open one only stops itself.
        ("GET", "/obs/installs") => ("200 OK", "application/json", obs_installs_json(settings)),
        ("POST", "/obs/register") => change_obs_registrations(body, settings, true),
        ("POST", "/obs/unregister") => change_obs_registrations(body, settings, false),
        ("POST", "/obs/portable/pick") => pick_portable_obs(body).await,
        ("POST", "/obs/portable/forget") => forget_portable_obs(body),
        ("POST", "/obs/launch-with-eb") if crate::obs_register::is_obs_running() => {
            conflict(OBS_OPEN_LAUNCH)
        }
        ("POST", "/obs/setup-vod-eb") if crate::obs_register::is_obs_running() => (
            "409 Conflict",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"{e}","steps":[{{"name":"Close OBS","ok":false,"msg":"{e}"}}]}}"#,
                e = json_escape(OBS_OPEN_LAUNCH)
            ),
        ),
        ("POST", "/obs/launch-with-eb") => {
            let s = settings.borrow();
            match crate::obs_register::launch_obs_with_eb_config(s.web_port, &s.dock_token) {
                Ok(exe) => {
                    ctrl.log(format!(
                        "obs-eb-launch: spawned {} with --config-url",
                        exe.display()
                    ));
                    (
                        "200 OK",
                        "application/json",
                        format!(
                            r#"{{"ok":true,"message":"Launched OBS with Enhanced Broadcasting enabled. OBS will pick up multi-track video from InstantClone on this session only - if you close OBS and reopen normally, you'll need this button again.","exe":"{}"}}"#,
                            exe.display()
                                .to_string()
                                .replace('\\', "\\\\")
                                .replace('"', "'")
                        ),
                    )
                }
                Err(e) => (
                    "500 Internal Server Error",
                    "application/json",
                    format!(
                        r#"{{"ok":false,"error":"{}"}}"#,
                        e.to_string().replace('"', "'")
                    ),
                ),
            }
        }
        ("POST", "/obs/setup-vod-eb") => {
            // One-click VOD-audio + Enhanced Broadcasting setup. Runs the
            // three steps in order and reports each independently so the
            // dashboard can show a red-to-green checklist: a failure in one
            // step (e.g. OBS still open, so the flag write is blocked) is
            // surfaced with its own message instead of failing the whole
            // operation silently.
            let (web_port, dock_token) = {
                let s = settings.borrow();
                (s.web_port, s.dock_token.clone())
            };
            let (flag_ok, flag_msg) = match crate::obs_register::set_vod_audio_flag(true) {
                Ok(true) => (true, "VOD-track flag written to OBS config".to_string()),
                Ok(false) => (
                    false,
                    "OBS config not found - is OBS installed?".to_string(),
                ),
                Err(e) => (
                    false,
                    format!("could not write OBS config (close OBS and retry): {e}"),
                ),
            };
            let (launch_ok, launch_msg) =
                match crate::obs_register::launch_obs_with_eb_config(web_port, &dock_token) {
                    Ok(_) => {
                        ctrl.log("[vod-eb setup] launched OBS with --config-url");
                        (true, "OBS launched".to_string())
                    }
                    Err(e) => (false, e.to_string()),
                };
            let verified = crate::obs_register::vod_audio_flag_set();
            let verify_msg = if verified {
                "VOD-track flag confirmed in OBS config"
            } else {
                "VOD-track flag not present after write - close OBS and try again"
            };
            let all_ok = flag_ok && launch_ok && verified;
            (
                // Always 200: partial success is still a valid response;
                // the per-step `ok` flags carry the detail the UI renders.
                "200 OK",
                "application/json",
                format!(
                    r#"{{"ok":{ok},"steps":[{{"name":"VOD-track flag","ok":{f},"msg":"{fm}"}},{{"name":"Launch OBS (EB)","ok":{l},"msg":"{lm}"}},{{"name":"Verify flag","ok":{v},"msg":"{vm}"}}]}}"#,
                    ok = all_ok,
                    f = flag_ok,
                    fm = json_escape(&flag_msg),
                    l = launch_ok,
                    lm = json_escape(&launch_msg),
                    v = verified,
                    vm = json_escape(verify_msg),
                ),
            )
        }
        ("POST", "/shortcut/create-eb") => match crate::obs_register::create_eb_shortcut() {
            Ok(path) => {
                ctrl.log(format!(
                    "created VOD+EB desktop shortcut: {}",
                    path.display()
                ));
                let shown = crate::diagnostics::hide_home(&path.display().to_string());
                let kind = if path.extension().and_then(|e| e.to_str()) == Some("lnk") {
                    "shortcut"
                } else {
                    "launcher (.cmd fallback)"
                };
                (
                    "200 OK",
                    "application/json",
                    format!(
                        r#"{{"ok":true,"path":"{p}","kind":"{k}"}}"#,
                        p = json_escape(&shown),
                        k = kind,
                    ),
                )
            }
            Err(e) => (
                "500 Internal Server Error",
                "application/json",
                format!(
                    r#"{{"ok":false,"error":"{}"}}"#,
                    json_escape(&e.to_string())
                ),
            ),
        },
        ("GET", "/update-check") => {
            // check_update() uses blocking ureq with a ~10 s ceiling. Hand
            // it to a blocking thread so a slow GitHub doesn't pin the
            // single-threaded web runtime and stall unrelated requests
            // (most visibly: the About sub-tab's Check button would
            // freeze /destinations + /state for any open dashboard).
            let info = tokio::task::spawn_blocking(crate::update_check::check_update)
                .await
                .unwrap_or_else(|_| {
                    crate::update_check::UpdateInfo::failed("update check task panicked")
                });
            ("200 OK", "application/json", info.to_json())
        }
        // What changed since the build the user last saw: after an update,
        // in-app or by hand. Blocking, as it may ask GitHub for the commits.
        ("GET", "/whats-new") => {
            let saved = settings.borrow().clone();
            let json =
                tokio::task::spawn_blocking(move || crate::update_check::whats_new_json(&saved))
                    .await
                    .unwrap_or_else(|_| r#"{"show":false}"#.to_string());
            ("200 OK", "application/json", json)
        }
        ("POST", "/whats-new/dismiss") => {
            let _wl = settings_write_guard();
            let mut ns = settings.borrow().clone();
            crate::update_check::mark_seen(&mut ns);
            let _ = ns.save(cfg_path);
            let _ = settings.send(ns);
            ("200 OK", "application/json", r#"{"ok":true}"#.to_string())
        }
        // POST /app/restart, /app/quit and /update/apply are handled in
        // `serve` (they must flush their 200 before the shutdown signal exits
        // the process), so they never reach the router.

        // Reveal one of our known files in the OS file browser. The keyword
        // is fixed (not a client-supplied path), so this can only ever open
        // our own buffer / overlays / trace - never an arbitrary location.
        ("POST", "/reveal/buffer") => {
            reveal_path(&crate::config::beside_config(
                cfg_path,
                &settings.borrow().buffer_path,
            ));
            ("200 OK", "application/json", r#"{"ok":true}"#.to_string())
        }
        ("POST", "/reveal/overlays") => {
            reveal_path(&settings.borrow().overlays_dir.clone());
            ("200 OK", "application/json", r#"{"ok":true}"#.to_string())
        }
        ("POST", "/reveal/trace") => {
            reveal_path(Path::new("./instantclone-trace.log"));
            ("200 OK", "application/json", r#"{"ok":true}"#.to_string())
        }
        ("GET", "/obs/launch-status") => ("200 OK", "application/json", obs_launch_status_json()),
        // OBS on a second PC or a server streams to this address.
        ("GET", "/lan-address") => ("200 OK", "application/json", lan_address_json()),
        // The Stream Deck plugin: see `crate::streamdeck`.
        ("GET", "/streamdeck/status") => (
            "200 OK",
            "application/json",
            streamdeck_status_json(caller.from_this_pc),
        ),
        ("POST", "/streamdeck/install/elgato") => {
            streamdeck_install(crate::streamdeck::DeckApp::Elgato, caller.from_this_pc).await
        }
        ("POST", "/streamdeck/install/streamdock") => {
            streamdeck_install(crate::streamdeck::DeckApp::StreamDock, caller.from_this_pc).await
        }
        // Streamlabs Desktop: see `streamlabs`.
        ("GET", "/streamlabs/status") => (
            "200 OK",
            "application/json",
            streamlabs_status_json(settings),
        ),
        ("POST", "/streamlabs/connect") => set_streamlabs_connect(true, settings, cfg_path),
        ("POST", "/streamlabs/disconnect") => {
            let answer = set_streamlabs_connect(false, settings, cfg_path);
            // At once, not when the task next looks: Streamlabs may go live
            // before then.
            crate::streamlabs::restore_services(&[settings.borrow().web_port]);
            answer
        }
        ("POST", "/streamlabs/import-twitch") => {
            import_streamlabs_twitch_key(ctrl, settings, cfg_path).await
        }
        // "Get my key from Twitch": see `twitch_key`.
        ("POST", "/twitch-key/start") => start_twitch_key_login(settings).await,
        ("POST", "/twitch-key/check") => check_twitch_key_login(ctrl, settings, cfg_path).await,
        ("POST", "/twitch-key/cancel") => {
            crate::twitch_key::cancel();
            ("200 OK", "application/json", r#"{"ok":true}"#.to_string())
        }
        ("GET", "/twitch_ingests") => ("200 OK", "application/json", twitch_ingests_json()),
        ("GET", "/profiles") => ("200 OK", "application/json", profiles_json(settings)),
        ("GET", "/logs") => ("200 OK", "application/json", logs_json(ctrl)),
        // The Logs tab's "Copy diagnostics": plain text for a bug report,
        // scrubbed of every configured secret (see `diagnostics::report`).
        ("GET", "/diagnostics") => {
            let s = settings.borrow().clone();
            (
                "200 OK",
                "text/plain; charset=utf-8",
                crate::diagnostics::report(ctrl, &s, cfg_path),
            )
        }
        ("GET", "/overlays") => ("200 OK", "application/json", list_overlays(settings)),
        ("GET", "/destinations") => (
            "200 OK",
            "application/json",
            // Custom URLs raw for a full session only; see destinations_json.
            destinations_json(ctrl, settings, is_admin),
        ),

        ("POST", "/config") => post_config(body, ctrl, settings, cfg_path).await,
        ("POST", "/config/reset") => post_config_reset(query, ctrl, settings, cfg_path).await,
        ("GET", "/dock/settings") => ("200 OK", "application/json", dock_settings_json(settings)),
        ("POST", "/dock/settings") => post_dock_settings(body, settings, cfg_path),
        // The OBS dock's events list and the Stream Deck's Integration key
        // (see `integrations::api::dock`).
        ("GET", "/dock/events")
        | ("POST", "/dock/events/replay")
        | ("POST", "/dock/alerts/skip")
        | ("POST", "/dock/pins/done")
        | ("POST", "/dock/chat/feature")
        | ("GET", "/dock/deck")
        | ("POST", "/dock/deck/press") => {
            let s = settings.borrow();
            crate::integrations::api::dock(method, bare_path, body, ctrl, &s).unwrap_or_else(|| {
                (
                    "503 Service Unavailable",
                    "application/json",
                    r#"{"ok":false,"error":"Integrations aren't running"}"#.to_string(),
                )
            })
        }
        // The chat dock and popout: chat lines and how each chat is doing.
        ("GET", "/dock/chat") => {
            let s = settings.borrow();
            crate::integrations::api::chat_feed(ctrl, &s, query).unwrap_or_else(|| {
                (
                    "503 Service Unavailable",
                    "application/json",
                    r#"{"ok":false,"error":"Integrations aren't running"}"#.to_string(),
                )
            })
        }
        // Two-phase delay endpoints
        ("POST", "/arm") => post_arm(body, ctrl, settings, cfg_path, sysstat).await,
        ("POST", "/activate") => post_activate(ctrl, settings, cfg_path, sysstat).await,
        ("POST", "/stop") => post_stop(ctrl, settings, cfg_path, sysstat).await,
        ("POST", "/disarm") => post_disarm(ctrl, settings, cfg_path, sysstat).await,
        // Legacy one-shot endpoints (Stream Deck etc.)
        ("POST", "/delay") => post_delay(body, ctrl, settings, cfg_path, sysstat).await,
        ("POST", "/go-live") => post_stop(ctrl, settings, cfg_path, sysstat).await,
        ("POST", "/cut-after") => post_cut_after(ctrl, settings, sysstat).await,
        ("POST", "/cut-after/cancel") => post_cut_after_cancel(ctrl, settings, sysstat).await,
        ("POST", "/crash-protection/end") => {
            if !ctrl.end_hold_now() {
                return (
                    "409 Conflict",
                    "application/json",
                    r#"{"ok":false,"error":"Nothing to end: the stream already ended"}"#
                        .to_string(),
                );
            }
            (
                "200 OK",
                "application/json",
                state_json(ctrl, settings, sysstat),
            )
        }
        // MIDI mapping (Windows). Learn mode is server-side because the MIDI
        // events arrive at the backend, not the browser; the dashboard polls.
        #[cfg(windows)]
        ("POST", "/hotkeys/capture") => post_hotkey_capture(body, ctrl).await,
        ("POST", "/midi/learn") => post_midi_learn(body, ctrl).await,
        ("POST", "/midi/learn/cancel") => post_midi_learn_cancel(ctrl).await,
        ("POST", "/midi/poll") => post_midi_poll(ctrl, settings, cfg_path).await,
        ("POST", "/test-egress") => test_egress(settings).await,
        ("POST", "/logs/clear") => {
            ctrl.clear_logs();
            ("200 OK", "application/json", r#"{"ok":true}"#.into())
        }
        // Profiles CRUD
        ("POST", "/profiles") => post_profile_add(body, settings, cfg_path).await,
        ("POST", "/profiles/delete") => post_profile_del(body, settings, cfg_path).await,
        // Destinations CRUD
        ("POST", "/destinations") => post_destination_upsert(body, ctrl, settings, cfg_path).await,
        ("POST", "/destinations/toggle") => {
            post_destination_toggle(body, ctrl, settings, cfg_path).await
        }
        ("POST", "/destinations/delete") => {
            post_destination_delete(body, ctrl, settings, cfg_path).await
        }
        ("POST", "/destinations/retry") => post_destination_retry(body, ctrl),
        _ => (
            "404 Not Found",
            "text/plain; charset=utf-8",
            "not found".into(),
        ),
    }
}

// ---- Server-Sent Events (state stream) ----

/// Long-lived SSE handler. Sends a `data: <json>\n\n` frame whenever the
/// state JSON would actually change (string-diff against last sent), with
/// a heartbeat every 10 s to keep middleboxes from killing the socket.
///
/// Tick cadence is 250 ms - fine-grained enough for the bar/readout to
/// feel responsive, but only writes to the wire on change. With one tab
/// open this is the same compute as polling at 4 Hz; with N tabs it's N×
/// the compute but no per-request HTTP overhead. The win is upstream:
/// the dashboard JS no longer fires a fresh `fetch('/state')` every 500
/// ms, so connection-close churn and CSRF parsing disappear.
/// Which payload an SSE connection carries.
///
/// The dashboard is a logged-in operator surface and gets everything. An
/// overlay is a picture on a stream: it is served to anyone who can reach the
/// port, so it gets a payload that is only the numbers it draws.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Feed {
    /// `to_other_site` when a page of another origin reads it (see
    /// `is_other_site`).
    Dashboard {
        to_other_site: bool,
    },
    Overlay,
    /// The integrations' on-stream alerts: only the cards themselves, and
    /// where they go. `in_obs` when OBS's browser source is the one asking.
    Alerts {
        in_obs: bool,
    },
}

async fn handle_sse(
    mut sock: TcpStream,
    ctrl: Arc<Controller>,
    settings: Arc<watch::Sender<Settings>>,
    sysstat: Arc<SysStat>,
    feed: Feed,
) -> io::Result<()> {
    // SSE preamble. `X-Accel-Buffering: no` tells nginx-style proxies not
    // to buffer; `Cache-Control: no-store` keeps browsers from caching;
    // `Connection: keep-alive` is essential - our other routes use close.
    let headers = b"HTTP/1.1 200 OK\r\n\
                    Content-Type: text/event-stream\r\n\
                    Cache-Control: no-store\r\n\
                    Access-Control-Allow-Origin: *\r\n\
                    X-Accel-Buffering: no\r\n\
                    Connection: keep-alive\r\n\r\n";
    sock.write_all(headers).await?;
    // Initial retry hint - clients reconnect after 1 s if the socket drops.
    sock.write_all(b"retry: 1000\n\n").await?;

    // An alerts page counts as open, for the dashboard, while its feed is.
    let board = match feed {
        Feed::Alerts { .. } => ctrl.integrations().map(|h| h.alerts.clone()),
        _ => None,
    };
    let _page = match (feed, &board) {
        (Feed::Alerts { in_obs }, Some(board)) => Some(board.page_opened(in_obs)),
        _ => None,
    };
    // A dashboard or dock is open: what changes outside the app is watched.
    let _watching = matches!(feed, Feed::Dashboard { .. }).then(crate::revisions::watching);

    let mut last_payload = String::new();
    let mut last_send = std::time::Instant::now();
    let heartbeat = Duration::from_secs(10);
    let tick = Duration::from_millis(250);

    loop {
        let cur = match feed {
            Feed::Dashboard { to_other_site } => {
                state_json_for(&ctrl, &settings, &sysstat, to_other_site)
            }
            Feed::Overlay => overlay_state_json(&ctrl, &settings),
            Feed::Alerts { .. } => board.as_ref().map_or_else(
                || r#"{"boot":"","alerts":[]}"#.to_string(),
                |board| board.to_json(&settings.borrow().alerts_look),
            ),
        };
        let now = std::time::Instant::now();
        let changed = cur != last_payload;
        let beat_due = now.duration_since(last_send) >= heartbeat;
        if changed || beat_due {
            // SSE wire format: each data frame is `data: <line>\n\n`.
            // We pre-allocate to avoid two small writes for the common
            // small payloads, since TCP write coalescing isn't guaranteed.
            let mut frame = String::with_capacity(cur.len() + 8);
            frame.push_str("data: ");
            frame.push_str(&cur);
            frame.push_str("\n\n");
            if sock.write_all(frame.as_bytes()).await.is_err() {
                return Ok(()); // client gone - just exit, don't escalate
            }
            last_payload = cur;
            last_send = now;
        }
        tokio::time::sleep(tick).await;
    }
}

/// How often a chat page's feed checks how each chat is doing.
const CHAT_STATUS_EVERY: Duration = Duration::from_secs(1);
/// The least time between two frames of a chat page's feed: a busy chat
/// arrives in batches rather than one frame a message.
const CHAT_FRAME_GAP: Duration = Duration::from_millis(100);

/// The chat dock, popout and on-stream chat. A line goes out the moment it
/// is heard, and a quiet chat sends nothing but a heartbeat: no polling.
/// Each frame's `id:` is the newest line in it, so a page reconnecting by
/// itself (with `Last-Event-ID`) picks up where it left off.
async fn handle_chat_sse(
    mut sock: TcpStream,
    ctrl: Arc<Controller>,
    settings: Arc<watch::Sender<Settings>>,
    path: &str,
    head: &str,
) -> io::Result<()> {
    use crate::integrations::api::{
        chat_lines_after, chat_removed_after, chat_status, featured, CHAT_PAGE_LINES,
    };
    let Some(handle) = ctrl.integrations().cloned() else {
        // Not 200, so the page's EventSource stops and asks why.
        let reply =
            "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        return sock.write_all(reply.as_bytes()).await;
    };
    let headers = b"HTTP/1.1 200 OK\r\n\
                    Content-Type: text/event-stream\r\n\
                    Cache-Control: no-store\r\n\
                    X-Accel-Buffering: no\r\n\
                    Connection: keep-alive\r\n\r\n\
                    retry: 1000\n\n";
    sock.write_all(headers).await?;
    let mut after = last_event_id(head)
        .or_else(|| query_param(path, "after").and_then(|v| v.parse().ok()))
        .unwrap_or(0);
    let mut newest = handle.chat_log.subscribe();
    // From the start: lines taken down while this page was away go too.
    let mut heard_removed = 0;
    let mut last_status = String::new();
    let mut last_send = std::time::Instant::now();
    let heartbeat = Duration::from_secs(10);
    loop {
        let (chats, twitch) = chat_status(&handle, &settings.borrow());
        let featured = featured(&handle);
        let status = format!(
            "{}{}{}",
            chats.to_json(),
            twitch.to_json(),
            featured.to_json()
        );
        let (lines, sent_to) = chat_lines_after(&handle, after, CHAT_PAGE_LINES);
        let (removed, removed_now) = chat_removed_after(&handle, heard_removed);
        let fresh = sent_to != after || removed_now != heard_removed;
        if fresh || status != last_status || last_send.elapsed() >= heartbeat {
            // Line numbers start again with the app: a page left open drops
            // its old lines when this changes.
            let run = crate::json::Value::Num(f64::from(std::process::id()));
            let data = crate::json::obj([
                ("run", run),
                ("lines", lines),
                ("removed", removed),
                ("chats", chats),
                ("twitch", twitch),
                ("featured", featured),
            ]);
            let frame = format!("id: {sent_to}\ndata: {}\n\n", data.to_json());
            if sock.write_all(frame.as_bytes()).await.is_err() {
                return Ok(()); // the page closed
            }
            after = sent_to;
            heard_removed = removed_now;
            last_status = status;
            last_send = std::time::Instant::now();
        }
        tokio::select! {
            changed = newest.changed() => {
                if changed.is_err() {
                    tokio::time::sleep(CHAT_STATUS_EVERY).await;
                }
            }
            () = tokio::time::sleep(CHAT_STATUS_EVERY) => {}
        }
        if let Some(wait) = CHAT_FRAME_GAP.checked_sub(last_send.elapsed()) {
            tokio::time::sleep(wait).await;
        }
    }
}

/// Lines an overlay gets when it opens: more than any chat box fits.
const OVERLAY_CHAT_LINES: usize = 40;

/// What marks a baked chat layer. The feed's address does not: every overlay
/// carries the same script, chat or not.
const CHAT_LAYER: &str = " data-chat=\"";

/// What an overlay page shows to read chat: the app writes it into the
/// pages it serves, new each run. An overlay runs with no origin of its
/// own, so the feed has to be readable from any, and without a key any
/// website open on this PC could read the chat and learn whose it is.
fn chat_key() -> &'static str {
    static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    KEY.get_or_init(crate::crypto::random_token)
}

/// An overlay page with its key in it, when it has chat layers.
fn with_chat_key(html: String) -> String {
    if !html.contains(CHAT_LAYER) {
        return html;
    }
    let meta = format!("<head><meta name=\"ic-key\" content=\"{}\">", chat_key());
    html.replacen("<head>", &meta, 1)
}

/// What an `/overlay/<name>` address answers with. `?look=1` is the file as
/// saved, without the chat key a page needs to run: what the dashboard edits,
/// and what an overlay already on stream reads to take its new look.
/// Without `may_have_key` it goes without too (see `may_be_rebound`).
fn overlay_page(html: String, query: &str, may_have_key: bool) -> String {
    if !may_have_key || query.split('&').any(|pair| pair == "look=1") {
        return html;
    }
    with_chat_key(html)
}

/// What an overlay's Chat, Featured message and Chat vote layers draw. A
/// frame goes out when something changed, and a quiet chat costs nothing.
///
/// A chat overlay (`web/chat-overlay/`) names itself with `page`, and gets
/// more: subs, gifts and the like, how often it was saved, and what
/// integrations change on it (see `chat_look`).
async fn handle_overlay_chat_sse(
    mut sock: TcpStream,
    ctrl: Arc<Controller>,
    path: &str,
    head: &str,
) -> io::Result<()> {
    let Some(handle) = ctrl.integrations().cloned() else {
        let reply =
            "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        return sock.write_all(reply.as_bytes()).await;
    };
    let headers = b"HTTP/1.1 200 OK\r\n\
                    Content-Type: text/event-stream\r\n\
                    Cache-Control: no-store\r\n\
                    X-Accel-Buffering: no\r\n\
                    Access-Control-Allow-Origin: *\r\n\
                    Connection: keep-alive\r\n\r\n\
                    retry: 1000\n\n";
    sock.write_all(headers).await?;
    let _stage = (query_param(path, "featured").is_some()).then(|| handle.chat_log.stage());
    let page = query_param(path, "page").filter(|name| valid_slug(name));
    let extra: Vec<String> = query_param(path, "also")
        .map(|keys| keys.split(',').map(str::to_string).collect())
        .unwrap_or_default();
    let _events = page.as_ref().map(|_| {
        let wanted = query_param(path, "events").unwrap_or_default();
        handle.chat_log.watch_events(&wanted)
    });
    let looks = &handle.chat_looks;
    let mut heard_looks = looks.listen();
    let mut looks_news = looks.subscribe();
    let mut after = last_event_id(head)
        .or_else(|| query_param(path, "after").and_then(|id| id.parse().ok()))
        .unwrap_or(0);
    let mut heard_removed = 0;
    let (mut chat, mut votes) = (handle.chat_log.subscribe(), handle.votes.subscribe());
    let mut last = String::new();
    let mut last_send = std::time::Instant::now();
    let heartbeat = Duration::from_secs(10);
    loop {
        let now = crate::integrations::twitch::unix_ms();
        let own_look = page
            .as_deref()
            .map(|page| move |viewer: &str| looks.of(viewer, page));
        let (lines, newest) =
            handle
                .chat_log
                .overlay_after(after, OVERLAY_CHAT_LINES, &extra, own_look);
        let (removed, removed_now) =
            crate::integrations::api::chat_removed_after(&handle, heard_removed);
        let mut rest = vec![
            ("removed", removed),
            ("featured", handle.chat_log.featured_json(now)),
            ("vote", handle.votes.to_json(now)),
        ];
        // What happened once, so it is sent once; `rest` is how things are.
        let mut once = String::new();
        if let Some(page) = &page {
            let news = looks.news(page, &mut heard_looks, now);
            let wears = match news.has_worn() {
                true => news.wears_json(&handle.chat_log.viewers()),
                false => crate::json::Value::Null,
            };
            for (name, value) in [("cues", &news.cues), ("wears", &wears)] {
                if value.as_array().is_some_and(|all| !all.is_empty()) {
                    once += &format!("\"{name}\":{},", value.to_json());
                }
            }
            rest.push(("mood", news.mood));
            rest.push(("saves", crate::json::Value::Num(overlay_saves(page) as f64)));
        }
        let rest = rest.into_iter().map(|(name, v)| (name.to_string(), v));
        let rest = crate::json::Value::Obj(rest.collect()).to_json();
        let has_lines = lines.as_array().is_some_and(|l| !l.is_empty());
        if has_lines || !once.is_empty() || rest != last || last_send.elapsed() >= heartbeat {
            let frame = format!(
                "id: {newest}\ndata: {{\"now\":{now},\"lines\":{},{once}{}\n\n",
                lines.to_json(),
                &rest[1..]
            );
            if sock.write_all(frame.as_bytes()).await.is_err() {
                return Ok(()); // the overlay closed
            }
            last = rest;
            last_send = std::time::Instant::now();
        }
        after = newest;
        heard_removed = removed_now;
        tokio::select! {
            changed = chat.changed() => {
                if changed.is_err() {
                    tokio::time::sleep(heartbeat).await;
                }
            }
            _ = votes.changed() => {}
            _ = looks_news.changed(), if page.is_some() => {}
            // Something on screen may run out by itself meanwhile.
            () = tokio::time::sleep(CHAT_STATUS_EVERY) => {}
        }
        if let Some(wait) = CHAT_FRAME_GAP.checked_sub(last_send.elapsed()) {
            tokio::time::sleep(wait).await;
        }
    }
}

/// The `Last-Event-ID` a reconnecting EventSource sends: the last frame
/// it got.
fn last_event_id(head: &str) -> Option<u64> {
    head.lines()
        .find_map(|line| strip_prefix_icase(line, "last-event-id:"))
        .and_then(|id| id.trim().parse().ok())
}

// ---- Endpoints ----

/// Parse each cached video seq-header once per poll, not once per
/// destination: the res/codec readout depends only on which TrackId a
/// dest forwards, and horizontal dests all share track 0 while vertical
/// dests share the one detected portrait primary. Keeps the
/// frequently-polled `/state` and `/destinations` endpoints off a
/// per-dest lock + Exp-Golomb parse.
fn video_readouts(ctrl: &Controller) -> std::collections::BTreeMap<u8, (String, String)> {
    let headers = ctrl.ring.video_seq_headers.lock();
    headers
        .iter()
        .map(|(&track, h)| {
            let res = crate::h264::sps_dimensions(h)
                .map(|(w, hh)| format!("{}x{}", w, hh))
                .unwrap_or_default();
            let codec = match crate::h264::seq_header_codec(h) {
                crate::h264::VideoCodec::Unknown => String::new(),
                c => c.label().to_string(),
            };
            (track, (res, codec))
        })
        .collect()
}

/// Live video state for one destination: whether a vertical 9:16 canvas
/// is on the wire, whether this destination can forward yet, and the
/// resolution + codec of the track it actually sends.
///
/// Shared by `/state` and `/destinations` so the two endpoints cannot
/// drift. They previously derived this independently and `/state` omitted
/// it entirely, which froze the dashboard's format icon and res/codec
/// readout at whatever was true when the page last fetched
/// `/destinations`.
struct DestVideo {
    vertical_canvas_present: bool,
    vertical_ready: bool,
    res: String,
    codec: String,
}

fn dest_video(
    ctrl: &Controller,
    dest: &crate::config::Destination,
    readouts: &std::collections::BTreeMap<u8, (String, String)>,
) -> DestVideo {
    use std::sync::atomic::Ordering;
    // Detected globally and stored on every dest each supervisor tick, so
    // it is meaningful for Twitch cards too - that's what lets the format
    // icon show "both" only when Dual Format is actually on, rather than
    // just because the destination is Twitch.
    let track = ctrl
        .existing_destination_state(&dest.id)
        .map_or(0xFF, |state| {
            state.vertical_primary_track.load(Ordering::Relaxed)
        });
    // The sequence-header cache outlives the OBS session (it is cleared on
    // the next publish), so a canvas only counts while OBS is live.
    let vertical_canvas_present = track != 0xFF && ctrl.ingest_alive();
    let vertical = dest.wants_vertical();
    // The track this destination actually forwards: the detected portrait
    // primary for vertical dests, track 0 (horizontal primary) otherwise.
    // Misses resolve to empty when the track isn't cached yet (non-AVC we
    // can't measure, or an unresolved vertical canvas whose 0xFF sentinel
    // is never a map key).
    let target = if vertical { track } else { 0 };
    let (res, codec) = readouts.get(&target).cloned().unwrap_or_default();
    DestVideo {
        vertical_canvas_present,
        // Non-vertical destinations always report ready so the badge logic
        // stays simple; vertical ones wait for the canvas to resolve.
        vertical_ready: if vertical {
            vertical_canvas_present
        } else {
            true
        },
        res,
        codec,
    }
}

/// The crash-protection hold for `/state`: `null`, or why it is on air and
/// how long it has left.
fn hold_json(ctrl: &Controller) -> String {
    match ctrl.hold_status() {
        Some(status) => format!(
            r#"{{"reason":"{}","remaining_ms":{},"total_ms":{}}}"#,
            status.reason.id(),
            status.remaining.as_millis(),
            status.total.as_millis()
        ),
        None => "null".into(),
    }
}

/// A saved buffer size or path that the running ring isn't using yet: the
/// ring is created once at startup, so only a restart applies it. Read from
/// the server on every tick, so the dashboard's notice survives a reload.
fn buffer_restart_pending(ctrl: &Controller, s: &Settings) -> bool {
    ctrl.ring.capacity() != s.buffer_bytes() || !is_buffer_in_use(ctrl.ring.path(), &s.buffer_path)
}

/// Whether the buffer setting names the file the ring runs on. A relative
/// setting is resolved beside the settings file (or, as a fallback, in the
/// working directory), so the running path only ends with it.
fn is_buffer_in_use(running: &std::path::Path, setting: &std::path::Path) -> bool {
    running == setting
        || (setting.is_relative()
            && running.ends_with(setting.strip_prefix(".").unwrap_or(setting)))
}

fn state_json(
    ctrl: &Controller,
    settings: &Arc<watch::Sender<Settings>>,
    sysstat: &Arc<SysStat>,
) -> String {
    state_json_for(ctrl, settings, sysstat, false)
}

/// The state. Any website may read it, for widgets, so one gets only the
/// pins that are on stream anyway.
fn state_json_for(
    ctrl: &Controller,
    settings: &Arc<watch::Sender<Settings>>,
    sysstat: &Arc<SysStat>,
    to_other_site: bool,
) -> String {
    let s = settings.borrow();
    let (alive_count, total_count) = ctrl.destination_alive_summary();
    let (cpu_pct, rss_bytes) = sysstat.sample();
    let consumer_lag = ctrl.max_consumer_lag();
    // True backpressure: delivered delay has grown materially beyond
    // what the user asked for, sustained > 1.5 s. The old "tags-behind"
    // threshold falsely tripped for any active delay (a 5 s delay
    // intentionally keeps the consumer ~400 tags behind), so this is
    // now timestamp-based. See `Controller::is_backpressured`.
    let backpressure = ctrl.is_backpressured();

    // Per-destination summary array - joined from settings (the configured
    // list) with the controller's live runtime stats.
    let snap = ctrl.destination_snapshot();
    // `/state` is the dashboard's per-tick source of truth, so it carries
    // every per-dest field that can change mid-session. `/destinations` is
    // only refetched on config edits; anything live that lives solely
    // there freezes on the cards until the user reloads.
    let readouts = video_readouts(ctrl);
    let holding = ctrl.hold_active();
    let dest_list = s.destinations.iter().map(|d| {
        let st = snap.iter().find(|t| t.0 == d.id);
        let (alive, kbps, tags, bytes, cuts, recon) = st
            .map(|t| (t.1, t.3, t.4, t.5, t.6, t.7))
            .unwrap_or((false, 0u32, 0u64, 0u64, 0u32, 0u32));
        let v = dest_video(ctrl, d, &readouts);
        format!(
            r#"{{"id":{id},"name":{n},"enabled":{en},"alive":{al},"bitrate_kbps":{br},"tags_sent":{ts},"bytes_sent":{bs},"cuts":{cu},"reconnects":{rc},"vertical_ready":{vr},"vertical_canvas_present":{vcp},"video_res":{vres},"video_codec":{vcod},"on_hold":{oh},"failure":{fl}}}"#,
            id = json_escape_quoted(&d.id),
            n  = json_escape_quoted(&d.name),
            en = d.enabled, al = alive, br = kbps, ts = tags, bs = bytes, cu = cuts, rc = recon,
            vr = v.vertical_ready,
            vcp = v.vertical_canvas_present,
            vres = json_escape_quoted(&v.res),
            vcod = json_escape_quoted(&v.codec),
            oh = holding && alive && ctrl.existing_destination_state(&d.id)
                .is_some_and(|state| crate::crash_hold::covers(ctrl, &state)),
            fl = dest_failure_json(ctrl, &d.id),
        )
    }).collect::<Vec<_>>().join(",");

    // Encoder settings that will bite one of the enabled destinations.
    // Empty far more often than not - see `compat::compat_warning`. Only
    // computed while OBS is actually publishing: with no live stream the
    // measured params are stale or zero, and a warning about a session
    // that already ended is pure noise.
    let compat_warning = if ctrl.ingest_alive() {
        [
            crate::compat::compat_warning(&ctrl.stream_params(), &s.destinations),
            crate::compat::delay_keyframe_note(
                &ctrl.stream_params(),
                &s.destinations,
                ctrl.armed_delay_ms().max(ctrl.target_delay_ms()),
            ),
            eb_not_applied_warning(ctrl),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
    } else {
        String::new()
    };

    // A portrait canvas is on the wire right now (OBS's Additional canvas,
    // or Twitch Dual Format). Drives the header "Vertical" pill.
    let vertical_present = ctrl.ingest_alive() && ctrl.vertical_track_on_wire().is_some();

    format!(
        r#"{{"phase":"{ph}","armed_delay_ms":{ad},"target_delay_ms":{td},"current_delay_ms":{cd},"buffer_fill_ms":{bf},"buffer_target_ms":{btm},"buffer_capacity_ms_est":{bc},"capacity_kbps":{ck},"capacity_measured":{cm},"capacity_short":{cs},"buffer_mb_running":{bmr},"restart_pending":{rp},"ingest_alive":{ia},"egress_alive":{ea},"destinations_alive":{dla},"destinations_total":{dlt},"buffer_building":{bb},"configured":{cfg},"obs_url":"{ou}","webhook_set":{ws},"video_codec":"{vc}","video_res":"{vr}","keyframe_interval_ms":{ki},"audio_codec":"{ac}","multitrack_video":{mtv},"multitrack_audio":{mta},"vertical_present":{vp},"publisher_app":"{pa}","cpu_pct":{cp:.2},"rss_bytes":{rb},"uptime_secs":{up},"publisher_token":{pt},"consumer_lag":{cl},"backpressure":{bp},"auto_activates":{aa},"safe_cut_pending":{scp},"safe_cut_remaining_ms":{scr},"hold":{hold},"transition_screens_ready":{tsr},"tail_ms":{tail},"compat_warning":{cw},"hotkey_conflicts":[{hkc}],"last_action":{la},"feed":{fd},"pins":{pins},"deck_keys":{dk},"rev":{rev},"stats":{{"tags_sent":{ts},"bytes_sent":{bs},"cuts":{cu},"ingest_disconnects":{id},"egress_reconnects":{er},"bitrate_kbps":{br},"video_kbps":{vbr}}},"destinations":[{dl}]}}"#,
        ph = ctrl.phase(),
        // The dock's events list changed: it fetches the list again.
        fd = ctrl.integrations().map_or(0, |h| h.feed.changes()),
        pins = ctrl.integrations().map_or_else(
            || "[]".to_string(),
            |h| match to_other_site {
                true => h.pins.overlay_json().to_json(),
                false => h.pins.to_json().to_json(),
            }
        ),
        // Each kind of data the pages fetch on their own: one moved, the
        // pages showing it fetch it again (see `revisions`).
        rev = crate::revisions::json(),
        scp = ctrl.safe_cut_pending(),
        scr = ctrl.safe_cut_remaining_ms(),
        aa = ctrl.auto_activates(s.auto_activate_when_ready),
        hold = hold_json(ctrl),
        // Whether the delay transition's screens are encoded for the live
        // destinations yet (null while none are being kept).
        tsr = ctrl
            .transition_screens_ready()
            .map_or_else(|| "null".to_string(), |ready| ready.to_string()),
        tail = ctrl.tail_left().map_or(0, |left| left.as_millis()),
        cw = json_escape_quoted(&compat_warning),
        la = ctrl
            .last_action()
            .map(|a| {
                format!(
                    r#"{{"seq":{s},"action":"{ac}","source":"{src}","problem":{p}}}"#,
                    s = a.seq,
                    ac = json_escape(&a.action),
                    src = json_escape(&a.source),
                    p = a
                        .problem
                        .as_deref()
                        .map(json_escape_quoted)
                        .unwrap_or_else(|| "null".to_string()),
                )
            })
            .unwrap_or_else(|| "null".to_string()),
        hkc = ctrl
            .hotkey_conflicts()
            .iter()
            .map(|a| format!("\"{a}\""))
            .collect::<Vec<_>>()
            .join(","),
        ad = ctrl.armed_delay_ms(),
        td = ctrl.target_delay_ms(),
        cd = ctrl.current_delay_ms(),
        bf = ctrl.buffer_fill_ms(),
        btm = ctrl.target_buffer_ms(),
        bc = ctrl.delay_capacity_ms(),
        ck = ctrl.capacity_kbps(),
        // False while capacity_kbps is the reference bitrate (nothing
        // measured yet): the capacity is then a typical figure, not a limit.
        cm = ctrl.measured_capacity_kbps().is_some(),
        bmr = ctrl.ring.capacity() / (1024 * 1024),
        rp = buffer_restart_pending(ctrl, &s),
        // The armed delay is longer than the buffer holds at this bitrate, so
        // it runs at `holds_ms` (see `Controller::capacity_short`). null when
        // the armed delay fits or there is no verdict yet.
        cs = ctrl.capacity_short().map_or_else(
            || "null".to_string(),
            |short| format!(
                r#"{{"armed_ms":{},"holds_ms":{},"message":{}}}"#,
                short.armed_ms,
                short.holds_ms,
                json_escape_quoted(&short.message)
            )
        ),
        ia = ctrl.ingest_alive(),
        ea = ctrl.egress_alive(),
        dla = alive_count,
        dlt = total_count,
        pa = publisher_app(ctrl),
        bb = ctrl.buffer_building(),
        cfg = s.configured,
        ou = s.obs_url(),
        ws = !s.discord_webhook_url.is_empty(),
        ts = ctrl.tags_sent(),
        bs = ctrl.bytes_sent(),
        cu = ctrl.cuts_performed(),
        id = ctrl.ingest_disconnects(),
        er = ctrl.egress_reconnects(),
        br = ctrl.bitrate_kbps(),
        vbr = ctrl.video_bitrate_kbps(),
        vc = ctrl.video_codec().label(),
        // The main picture (the first track), as OBS sends it.
        vr = readouts.values().next().map_or("", |(res, _)| res.as_str()),
        ki = ctrl.keyframe_interval_ms(),
        ac = ctrl.audio_codec().label(),
        mtv = ctrl.multitrack_video(),
        mta = ctrl.multitrack_audio(),
        vp = vertical_present,
        cp = cpu_pct,
        rb = rss_bytes,
        up = ctrl.uptime_secs(),
        pt = ctrl.publisher_token(),
        cl = consumer_lag,
        bp = backpressure,
        dl = dest_list,
        dk = deck_keys_json(ctrl),
    )
}

/// What each deck key shows, by the integration it runs (lit, flashing, a
/// word, how its last run went), for the Stream Deck plugin. `{}` while
/// integrations aren't running.
fn deck_keys_json(ctrl: &Controller) -> String {
    ctrl.integrations().map_or_else(
        || "{}".to_string(),
        |handle| {
            let now_ms = crate::integrations::twitch::unix_ms();
            handle.deck_keys.to_json(now_ms).to_json()
        },
    )
}

/// Shown when OBS's saved profile asks for Enhanced Broadcasting but the
/// stream arriving is single-track. OBS rebuilds its stream output only
/// while nothing is running, so a Stream settings change applied while the
/// Replay Buffer or a recording runs never reaches the next stream.
const EB_NOT_APPLIED: &str = "OBS has Enhanced Broadcasting on but is not using it. \
    Stop the stream, Replay Buffer and recording (or restart OBS), then go live again.";

/// How long one read of OBS's saved profile is reused. `/state` is polled
/// several times a second; the setting changes at human speed.
const OBS_PROFILE_TTL: Duration = Duration::from_secs(10);

fn eb_not_applied_warning(ctrl: &Controller) -> Option<String> {
    // A measured keyframe interval means a few seconds of video arrived,
    // and an EB stream marks its very first video tag as multi-track, so
    // a stream that is just starting never trips this. A remote publisher
    // runs some other machine's OBS, whose profile isn't the one here.
    if ctrl.multitrack_video() || ctrl.keyframe_interval_ms() == 0 || !ctrl.publisher_local() {
        return None;
    }
    // Another app streaming through us, Streamlabs or ffmpeg, is the
    // publisher, not OBS: OBS's profile says nothing about it (and one track
    // there can be by choice).
    let streamlabs = crate::streamlabs::status();
    if !ctrl.publisher_is_obs() || (streamlabs.live && matches!(streamlabs.route, "eb" | "single"))
    {
        return None;
    }
    obs_profile_wants_eb().then(|| EB_NOT_APPLIED.to_string())
}

/// The app sending the stream, when it is certain: `streamlabs` while
/// Streamlabs is live through us, else empty. OBS and Streamlabs can both
/// stream here, so the dashboard names neither when it can't tell.
fn publisher_app(ctrl: &Controller) -> &'static str {
    let streamlabs = crate::streamlabs::status();
    let from_streamlabs =
        ctrl.ingest_alive() && streamlabs.live && matches!(streamlabs.route, "eb" | "single");
    if from_streamlabs {
        "streamlabs"
    } else {
        ""
    }
}

/// `obs_register::active_profile_wants_eb`, re-read at most once per
/// `OBS_PROFILE_TTL`.
fn obs_profile_wants_eb() -> bool {
    static CACHE: crate::sync::Mutex<Option<(std::time::Instant, bool)>> =
        crate::sync::Mutex::new(None);
    let mut cache = CACHE.lock();
    if let Some((read_at, wants)) = *cache {
        if read_at.elapsed() < OBS_PROFILE_TTL {
            return wants;
        }
    }
    let wants = crate::obs_register::active_profile_wants_eb();
    *cache = Some((std::time::Instant::now(), wants));
    wants
}

/// The state an overlay is allowed to see: the numbers it paints, and
/// nothing else.
///
/// An overlay is not an operator surface. It is a picture composited into a
/// live stream, loaded by an OBS browser source that cannot log in, so its
/// page and its data are reachable by anyone who can reach the port. That
/// makes `/state` the wrong feed for it twice over.
///
/// It carries too much. `/state` exists for a logged-in dashboard and
/// includes the ingest URL, the publisher token, host CPU and memory, the
/// compat warning, the hotkey conflict list, and every destination's id and
/// name - "Twitch main", "client backup". An overlay draws none of it, and
/// an overlay is on screen: whatever it holds is one bug away from being on
/// the stream.
///
/// And reaching it means being allowed to reach the routes beside it. The
/// only way to let an unauthenticated browser source read `/state` is to
/// open `Access::Control`, which is arm, activate, cut and go-live. A
/// picture would become a control path, and anyone who could see the overlay
/// could drive the delay.
///
/// So the fields below are the complete set the two overlay renderers
/// actually read (`overlay_html` here and `web/overlay-runtime.js` for saved
/// overlays), and the destination list is reduced to liveness flags with the
/// names dropped. Nothing here identifies the streamer, authorises anything,
/// or describes the machine. Adding a field is a decision to put it on
/// screen; there is a test that fails if a secret-shaped one appears.
fn overlay_state_json(ctrl: &Controller, settings: &Arc<watch::Sender<Settings>>) -> String {
    let (alive_count, total_count) = ctrl.destination_alive_summary();
    // Config order, so the dots keep their positions between ticks, joined
    // with live state the same way `/state` does it - but the id and name
    // that join them stay here.
    let snap = ctrl.destination_snapshot();
    let dots = settings
        .borrow()
        .destinations
        .iter()
        .map(|d| {
            let alive = snap.iter().find(|t| t.0 == d.id).map(|t| t.1) == Some(true);
            format!(r#"{{"alive":{alive}}}"#)
        })
        .collect::<Vec<_>>()
        .join(",");
    // Goals and timers: names and numbers the streamer made to be shown.
    let (goals, timers) = ctrl.integrations().map_or_else(
        || ("[]".to_string(), "[]".to_string()),
        |handle| handle.goals.overlay_json(),
    );
    // Only the pins their step lets on stream.
    let pins = ctrl
        .integrations()
        .map_or_else(|| "[]".to_string(), |h| h.pins.overlay_json().to_json());

    format!(
        r#"{{"phase":"{ph}","armed_delay_ms":{ad},"target_delay_ms":{td},"current_delay_ms":{cd},"buffer_fill_ms":{bf},"buffer_target_ms":{btm},"ingest_alive":{ia},"live_since_ms":{ls},"destinations_alive":{dla},"destinations_total":{dlt},"stats":{{"cuts":{cu},"bitrate_kbps":{br}}},"destinations":[{dl}],"goals":{gl},"timers":{tm},"pins":{pins},"saved":{sv}}}"#,
        ph = ctrl.phase(),
        ad = ctrl.armed_delay_ms(),
        td = ctrl.target_delay_ms(),
        cd = ctrl.current_delay_ms(),
        bf = ctrl.buffer_fill_ms(),
        btm = ctrl.target_buffer_ms(),
        ia = ctrl.ingest_alive(),
        ls = ctrl.live_since_ms(),
        dla = alive_count,
        dlt = total_count,
        cu = ctrl.cuts_performed(),
        br = ctrl.bitrate_kbps(),
        dl = dots,
        gl = goals,
        tm = timers,
        sv = overlay_saves_json(),
    )
}

fn platforms_json() -> String {
    // Per-platform first-run help: a deep-link to where the stream key
    // lives in that platform's dashboard, and a one-line quirk worth
    // surfacing before the user wastes a stream session on it (Kick's
    // no-B-frames rule is the prime example - without that hint, OBS's
    // default config gets dropped by AWS IVS within seconds).
    //
    // Hand-written rather than table-driven because the strings are
    // short, stable, and need careful copyediting per platform; a
    // generator would just add indirection. JSON-safe at source - no
    // string here contains an unescaped " or \.
    r#"[
  {"slug":"twitch","label":"Twitch","key_url":"https://dashboard.twitch.tv/settings/stream","key_help":"Twitch Creator Dashboard → Settings → Stream → Primary Stream Key","tip":"Twitch's transcoded quality ladder (1080p / 720p / 480p / 360p / 160p) is account-tier gated - non-Affiliates get Source-Only at any bitrate, Affiliate / Partner get the ladder. In Source-Only mode every viewer must decode your full source bitrate, and above ~8 Mbps mobile devices may fail (Error #1000 / black screen with audio). Stay ≤ 8 Mbps if your audience includes mobile and you're not sure your account gets transcoded."},
  {"slug":"youtube","label":"YouTube Live","key_url":"https://studio.youtube.com/channel/UC/livestreaming","key_help":"YouTube Studio → Go live → Stream tab → Stream key","tip":"First-time live: YouTube requires a 24h verification window after enabling live streaming."},
  {"slug":"kick","label":"Kick","key_url":"https://kick.com/dashboard/settings/stream","key_help":"Kick Creator Dashboard → Settings → Stream - copy BOTH the Server URL and the Stream key","tip":"Kick gives you a Server URL and a Stream key in Settings → Stream - paste both (the Server is per-streamer, so there is no single URL to hardcode). Kick takes streams over RTMPS (TLS on :443); InstantClone connects over it automatically. What Kick enforces: H.264, CBR, keyframe interval 2 s, bitrate ≤ 8000 kbps, up to 60 fps. B-frames: contrary to a lot of older guides, Kick's normal stream server accepts them - the strict no-B-frames rule is AWS IVS real-time/WHIP, which Kick doesn't use for OBS streaming, so you usually don't need to change anything. If Kick ever rejects your stream, set B-frames to 0 in OBS (Output → Advanced); that's safe for Twitch/YouTube too. InstantClone passes on one encode without re-encoding, so B-frames can't be stripped for Kick alone. And with Twitch Enhanced Broadcasting on, Twitch chooses the encode settings (including B-frames) for you."},
  {"slug":"trovo","label":"Trovo","key_url":"https://studio.trovo.live/channel/myinfo","key_help":"Trovo Studio → Channel → My Info → Stream Key","tip":null},
  {"slug":"restream","label":"Restream.io","key_url":"https://app.restream.io/channel-settings","key_help":"Restream → Channel Settings → Stream Key","tip":"Restream relays your single stream to multiple platforms - per-platform limits apply on the downstream side, not here."},
  {"slug":"custom","label":"Custom RTMP URL","key_url":null,"key_help":null,"tip":null},
  {"slug":"sink","label":"Test destination (nothing leaves your PC)","key_url":null,"key_help":null,"tip":"Enable the test destination and choose Watch output to preview the stream with its delay."}
]"#.to_string()
}

/// Serve the multi-track-video config endpoint OBS calls when its
/// service has a `multitrack_video_configuration_url`. The schema is
/// the 2024-06-04 revision documented in OBS's
/// `frontend/utility/models/multitrack-video.hpp` - every field name,
/// order, and the `framerate` substruct shape match what
/// `nlohmann::json::FromJson` deserialises into. Missing `config_id`
/// in the `meta` block is what rejected our first hand-written test
/// payload; OBS treats it as required even though some downstream
/// docs imply otherwise.
///
/// Query knobs (all optional):
///   * `encoder` = `x264` (default) | `nvenc` | `amd` | `qsv` - picks
///     the libobs encoder ID and an appropriate preset/profile bundle.
///   * `tracks` = 2 | 3 (default) - 1080p+720p or 1080p+720p+480p.
///   * `bandwidth` = total Kbps budget (default 10000). Split across
///     tracks with the high-rez track getting ~60 %, mid ~30 %,
///     low ~10 %.
///
/// `{stream_key}` in the `url_template` is OBS's substitution token -
/// it replaces with whatever the user typed in the Stream Key field at
/// stream start. Our ingest doesn't authenticate on the key; we just
/// accept whatever shows up after `/live/`.
/// Proxy OBS's multitrack-config POST through to Twitch's real
/// `GetClientConfiguration` endpoint and rewrite the response so the
/// stream lands at us instead of going straight to Twitch.
///
/// Flow:
///   1. OBS POSTs a JSON payload with system info + an `authentication`
///      field (the stream key the user typed in OBS's Stream Key
///      field). For a stream that's being proxied through us the
///      typed value won't authenticate with Twitch directly.
///   2. We look up the streamer's real Twitch key in our destinations
///      and string-replace the `authentication` value in the payload.
///   3. We POST the modified payload to
///      `https://ingest.twitch.tv/api/v3/GetClientConfiguration`.
///   4. Twitch returns its real tier-appropriate config (encoder
///      bitrates, track count, codec recommendations). We rewrite
///      every `url_template` field in the `ingest_endpoints` array to
///      point at our localhost RTMP ingest.
///   5. OBS encodes per Twitch's actual recommendations and sends the
///      multi-track stream to us. We forward it raw to Twitch via the
///      EB passthrough on this branch.
///
/// If anything in steps 2-4 fails (no Twitch destination configured,
/// Twitch API down, response unparseable) we fall back to the
/// hand-crafted static config from `obs_multitrack_config_static`.
/// That keeps the path usable for streamers who haven't put a Twitch
/// destination in our app yet, or who are testing without internet.
async fn obs_multitrack_config_proxy(
    body: &str,
    query: &str,
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
) -> String {
    // Enforce the InstantClone ingest key at the Enhanced Broadcasting entry
    // point. Under proxy EB, OBS publishes with the Twitch session token (which
    // we broker), so begin_publish never sees the user's key - the ONLY place it
    // is presented is the `authentication` field of THIS request (OBS puts its
    // Stream Key field there). If we don't check it here, a wrong key still gets
    // a brokered session and streams. Empty ingest key = open, same as
    // begin_publish. Strip any query the user appended, matching begin_publish.
    let twitch_key = twitch_destination_key(&settings.borrow());
    if !eb_request_authorized(body, &settings.borrow().ingest_key, twitch_key.as_deref()) {
        ctrl.log(
            "[OBS multitrack] rejected config request - wrong InstantClone key in the \
             OBS Stream Key field. Returning static config; the publish will be refused.",
        );
        crate::trace::log(
            "OBS_MULTITRACK",
            "wrong ingest key in request - refusing to broker an EB session",
        );
        return obs_multitrack_config_static(query, body, settings);
    }

    // OBS is back while crash protection keeps its Twitch session live on
    // the reconnect screen: hand it the same config, so it publishes the
    // same tracks with the same session token and the destination carries
    // on without a restart.
    if let Some(config) = ctrl.held_eb_config() {
        ctrl.log(
            "[OBS multitrack] crash protection: OBS is back - continuing the live \
             Twitch session",
        );
        crate::trace::log(
            "OBS_MULTITRACK",
            "hold active - reusing the live EB session",
        );
        return config;
    }

    // The streamer's real Twitch key lives in our destinations list.
    // Pick the first enabled Twitch destination with a non-empty key.
    // Also report what we found in the dashboard event log - the
    // 2026-06-01 EB test couldn't distinguish "proxy succeeded" from
    // "proxy silently fell back" because neither path was visible to
    // the user, and the symptom (Twitch's edge dropping us at ~60 s
    // because no transcoder session was provisioned via their API)
    // looked identical to a generic network drop.
    let Some(twitch_key) = twitch_key else {
        return obs_multitrack_config_local(body, query, ctrl, settings);
    };

    // Swap the `authentication` field in OBS's payload with the real
    // Twitch key. JSON-parser-free: the field is a flat top-level
    // string value, easy to splice on string boundaries.
    let modified_body = match replace_auth_field(body, &twitch_key) {
        Some(b) => b,
        None => {
            ctrl.log(
                "[OBS multitrack] OBS's POST body didn't expose an authentication \
                 field - schema may have changed. Returning static config. \
                 Send the next instantclone-trace.log for diagnosis.",
            );
            crate::trace::log(
                "OBS_MULTITRACK",
                "could not patch authentication field - static fallback",
            );
            return obs_multitrack_config_static(query, body, settings);
        }
    };

    // Twitch picks the main track's codec from the ones OBS offers: HEVC
    // for a 2K (1440p) channel on a GPU that has it. A horizontal
    // destination besides Twitch gets that same track, so while one is
    // enabled only H.264 is offered. Twitch keeps the vertical track's codec
    // whatever this list says, and refuses a session whose tracks don't
    // match its config, so the vertical track is forwarded as it comes.
    let needs_h264 = feeds_main_track_beyond_twitch(&settings.borrow().destinations, &twitch_key);
    let modified_body = match offer_only_h264(&modified_body) {
        Some(h264_only) if needs_h264 && h264_only != modified_body => {
            ctrl.log(
                "[OBS multitrack] asking Twitch for an H.264 main track - your \
                 other destinations can't play HEVC or AV1",
            );
            crate::trace::log("OBS_MULTITRACK", "supported_codecs narrowed to h264");
            h264_only
        }
        _ => modified_body,
    };

    // A Streamlabs stream the streamer wanted without Enhanced Broadcasting,
    // switched on only to come through us: one track, as they chose.
    let from_streamlabs = is_from_streamlabs(query);
    let modified_body = if from_streamlabs && crate::streamlabs::take_one_track_request() {
        match crate::streamlabs::ask_for_one_track(&modified_body) {
            Some(one_track) => {
                ctrl.log("[Streamlabs] asking Twitch for one video track");
                crate::trace::log(
                    "OBS_MULTITRACK",
                    "maximum_video_tracks set to 1 (Streamlabs)",
                );
                one_track
            }
            None => modified_body,
        }
    } else {
        modified_body
    };

    let ingest_port = settings.borrow().ingest_port;

    // ureq is sync - run it on a blocking thread so we don't stall
    // the tokio runtime. 15 s outer timeout matches OBS's own
    // GetClientConfiguration timeout; if it hits the wall we fall
    // back to the static config rather than make the streamer wait.
    //
    // We capture a discriminated outcome (transport vs HTTP status
    // vs body-read vs timeout) so the dashboard log can name the
    // failure mode instead of just saying "failed". The 2026-06-01
    // EB test couldn't tell DNS vs TLS vs HTTP 4xx vs slow-response
    // apart because we threw the original error away.
    enum ProxyOutcome {
        Ok(String),
        TransportError(String),
        HttpError(u16, String),
        ReadError(String),
        Timeout,
    }
    let twitch_response = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        tokio::task::spawn_blocking(move || -> ProxyOutcome {
            let agent = crate::https::https_agent();
            // Match OBS's user-agent shape so Twitch's API doesn't
            // route us through a different code path / WAF rule than
            // the OBS client. Mostly defensive - the API is
            // documented as content-type-only auth. Timeouts go on
            // the request, not the agent, so the shared agent stays
            // reusable for different policies (webhook etc.).
            let req = agent
                .post("https://ingest.twitch.tv/api/v3/GetClientConfiguration")
                .config()
                .timeout_connect(Some(std::time::Duration::from_secs(6)))
                .timeout_global(Some(std::time::Duration::from_secs(12)))
                .build()
                .header("Content-Type", "application/json")
                .header("User-Agent", "obs-studio/32.1.2 InstantClone-proxy");
            // `http_status_as_error(false)` on the agent keeps 4xx in
            // the Ok branch so we can pull the body before deciding.
            match req.send(&modified_body) {
                Ok(resp) => {
                    let code = resp.status().as_u16();
                    let mut body = resp.into_body();
                    match body.read_to_string() {
                        Ok(s) if (200..300).contains(&code) => ProxyOutcome::Ok(s),
                        Ok(s) => ProxyOutcome::HttpError(code, s),
                        Err(e) => ProxyOutcome::ReadError(e.to_string()),
                    }
                }
                Err(e) => ProxyOutcome::TransportError(e.to_string()),
            }
        }),
    )
    .await;

    let outcome = match twitch_response {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => ProxyOutcome::TransportError(format!("spawn_blocking panic: {e}")),
        Err(_) => ProxyOutcome::Timeout,
    };

    let twitch_json = match outcome {
        ProxyOutcome::Ok(s) => s,
        ProxyOutcome::Timeout => {
            ctrl.log(
                "[OBS multitrack] Twitch GetClientConfiguration timed out after 15 s - \
                 returning static config. Twitch's API may be slow or unreachable. \
                 Try `curl -v https://ingest.twitch.tv/api/v3/GetClientConfiguration` \
                 from this machine.",
            );
            crate::trace::log("OBS_MULTITRACK", "Twitch API timed out - static fallback");
            return obs_multitrack_config_static(query, body, settings);
        }
        ProxyOutcome::HttpError(code, response) => {
            // Truncate the body so a verbose Twitch error page doesn't
            // flood the dashboard log line.
            let snippet: String = response.chars().take(300).collect();
            ctrl.log(format!(
                "[OBS multitrack] Twitch API returned HTTP {code} - returning static \
                 config. Response body (first 300 chars): {snippet}"
            ));
            crate::trace::log(
                "OBS_MULTITRACK",
                &format!("Twitch API HTTP {code} - static fallback. body={snippet}"),
            );
            return obs_multitrack_config_static(query, body, settings);
        }
        ProxyOutcome::TransportError(e) => {
            ctrl.log(format!(
                "[OBS multitrack] Twitch API transport error - returning static config. \
                 Detail: {e}. Likely DNS / TLS / connectivity."
            ));
            crate::trace::log(
                "OBS_MULTITRACK",
                &format!("Twitch API transport error: {e} - static fallback"),
            );
            return obs_multitrack_config_static(query, body, settings);
        }
        ProxyOutcome::ReadError(e) => {
            ctrl.log(format!(
                "[OBS multitrack] Twitch API responded but the body couldn't be read - \
                 returning static config. Detail: {e}."
            ));
            crate::trace::log(
                "OBS_MULTITRACK",
                &format!("Twitch API read error: {e} - static fallback"),
            );
            return obs_multitrack_config_static(query, body, settings);
        }
    };

    apply_twitch_multitrack_config(&twitch_json, &twitch_key, ingest_port, ctrl, settings)
}

/// What the proxy does with a successful Twitch response: point OBS at our
/// ingest, remember the session tokens OBS will publish with, and aim the
/// matching Twitch destination at the session's IVS endpoint. Split from the
/// HTTP call in `obs_multitrack_config_proxy` so it can be tested without the
/// network; the behaviour is unchanged.
fn apply_twitch_multitrack_config(
    twitch_json: &str,
    twitch_key: &str,
    ingest_port: u16,
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
) -> String {
    // Twitch's response has one or more `ingest_endpoints` entries
    // with `url_template` values like
    // `rtmps://<region>.contribute.live-video.net/app/{stream_key}`.
    // Replace every rtmp:// or rtmps:// URL in url_template fields with our
    // localhost ingest so OBS sends the multi-track stream to us instead. We
    // keep `{stream_key}` as the literal token - OBS substitutes it with the
    // session `authentication` token from this config. When an ingest key is
    // set that token would not match it, so we remember the token below and
    // begin_publish accepts it (see Controller::remember_eb_key).
    let rewritten = rewrite_url_templates(
        twitch_json,
        &format!("rtmp://localhost:{}/live/{{stream_key}}", ingest_port),
    );
    // Extract the *original* IVS ingest URL from Twitch's response
    // BEFORE rewriting it to localhost, substitute the streamer's real
    // stream key into the `{stream_key}` placeholder, and stash it on
    // the Twitch destination state. The egress supervisor uses this
    // override to forward the multi-track stream to the
    // session-allocated IVS endpoint instead of the configured
    // `live.twitch.tv` URL - the IVS endpoint is the only one that
    // runs the EB transcoder pipeline, so without this swap the
    // stream reaches Twitch but no transcoder picks it up, and the
    // session dies at the TCP-retransmit-timeout boundary (~60 s).
    // Sanitize and trace the full Twitch response so we can see what
    // fields it actually returned - Status block (eligibility),
    // url_template placeholders, optional authentication tokens, and
    // any error html_en_us payload. The stream key gets redacted out
    // of any url_template via simple substring replacement so the
    // trace stays shareable.
    let sanitized = twitch_json.replace(twitch_key, "<STREAM_KEY>");
    crate::trace::log(
        "OBS_MULTITRACK_RESPONSE",
        &format!("(stream key redacted) {sanitized}"),
    );

    // Twitch's API returns each ingest_endpoint with TWO fields that
    // matter for our purposes: `url_template` (the dial-time host
    // path with a `{stream_key}` placeholder) and `authentication`
    // (optional - a session-bound token like
    // `v1_<hash>_<id>_<hex_profile>_<key>` that OBS substitutes into
    // the placeholder when present). The token encodes the
    // resolutions/bitrates Twitch provisioned for this session, and
    // without it the IVS edge accepts the publish but never binds it
    // to the transcoder pipeline - which is exactly what 60 s
    // disconnects + Inspector showing "x" for resolutions told us.
    //
    // When `authentication` is set we use it as the substitution
    // value. When absent (rare - non-IVS multitrack services), fall
    // back to the user's configured Twitch stream key so we at least
    // attempt a valid auth.
    let (ivs_template, ivs_auth) = first_ingest_endpoint(twitch_json)
        .map(|e| (Some(e.url_template), e.authentication))
        .unwrap_or((None, None));
    let substitution = ivs_auth.as_deref().unwrap_or(twitch_key);
    // OBS will publish the EB stream to our ingest using an endpoint's session
    // token as the stream key (it fills the {stream_key} token in the url_template
    // we returned). Remember EVERY endpoint's token, not just the first: OBS's
    // create_service picks the first endpoint matching its RTMP/RTMPS preference
    // and publishes with THAT one's token. Twitch currently returns the same
    // token for its RTMP and RTMPS endpoints, but we don't rely on that. Each is
    // remembered so begin_publish accepts the EB publish once an ingest key is set
    // - the token and the ingest key are different by design.
    let endpoint_auths = all_ingest_endpoint_auths(twitch_json);
    for auth in &endpoint_auths {
        ctrl.remember_eb_key(auth.clone());
    }
    // Non-IVS multitrack (no token on any endpoint): OBS falls back to its Stream
    // Key field, which our proxy swapped for the real Twitch key - remember that
    // so the publish is still accepted.
    if endpoint_auths.is_empty() {
        ctrl.remember_eb_key(twitch_key.to_string());
    }
    let ivs_url = ivs_template.map(|t| t.replace("{stream_key}", substitution));
    if let Some(ivs) = ivs_url.as_ref() {
        // Apply the override to EXACTLY one Twitch destination: the
        // one whose stream key we sent in the GetClientConfiguration
        // call. The IVS session-allocated `authentication` token
        // embeds resolutions + bitrates for one stream, and the IVS
        // edge enforces it - pointing two egresses at the same URL
        // with the same token would collide on Twitch's side and at
        // most one publish would survive. Settings-driven lookup
        // matches by stream key (not by id) to be robust across
        // wizard-vs-destinations-tab key edits.
        let (chosen_id, twitch_count) = {
            let s = settings.borrow();
            let twitch_count = s
                .destinations
                .iter()
                .filter(|d| d.enabled && d.platform == "twitch")
                .count();
            let chosen = s
                .destinations
                .iter()
                .find(|d| d.enabled && d.platform == "twitch" && d.stream_key == twitch_key)
                .map(|d| d.id.clone());
            (chosen, twitch_count)
        };
        if let Some(id) = chosen_id {
            let state = ctrl.destination_state(&id);
            *state.eb_override_url.lock() = Some(ivs.clone());
            let auths = if endpoint_auths.is_empty() {
                vec![twitch_key.to_string()]
            } else {
                endpoint_auths
            };
            ctrl.remember_eb_session(crate::controller::EbSession {
                config: rewritten.clone(),
                auths,
                dest_id: id,
                ivs_url: ivs.clone(),
            });
        }
        // Clean up any stale override on OTHER Twitch destinations -
        // the proxy might have run before and left stale state from a
        // previous session shape (e.g. the user removed one Twitch
        // dest and re-added it under a new id).
        {
            let other_ids: Vec<String> = settings
                .borrow()
                .destinations
                .iter()
                .filter(|d| d.enabled && d.platform == "twitch" && d.stream_key != twitch_key)
                .map(|d| d.id.clone())
                .collect();
            for id in &other_ids {
                let state = ctrl.destination_state(id);
                *state.eb_override_url.lock() = None;
            }
        }
        if twitch_count > 1 {
            ctrl.log(format!(
                "[OBS multitrack] {} enabled Twitch destinations detected. EB \
                 transcoder ladders are session-bound to one stream key - only \
                 the first Twitch destination will receive the multi-track \
                 ladder. Other Twitch destinations stream a single flattened \
                 track to live.twitch.tv (still works, no EB transcode).",
                twitch_count
            ));
        }
        ctrl.log(format!(
            "[OBS multitrack] Twitch GetClientConfiguration call succeeded - \
             multi-track session at {} (stream key hidden). Egress will switch \
             to the IVS endpoint for this session.",
            ivs.split("/app/").next().unwrap_or(ivs)
        ));
    } else {
        ctrl.log(
            "[OBS multitrack] Twitch GetClientConfiguration call succeeded but \
             we couldn't parse the ingest URL out of the response. Egress will \
             use the configured destination URL - this typically means EB \
             will reach Twitch's edge but no transcoder session.",
        );
    }
    crate::trace::log(
        "OBS_MULTITRACK",
        "Twitch config received + rewritten to localhost ingest",
    );
    if !crate::local_eb_config::names_additional_canvas(&rewritten) {
        log_vertical_destinations_waiting(
            ctrl,
            settings,
            "Twitch's config for this channel has no vertical track (Dual Format isn't on for it)",
        );
    }
    rewritten
}

/// The two fields we care about per `ingest_endpoints[i]` entry in
/// Twitch's `GetClientConfiguration` response. `url_template` always
/// contains the raw template still holding the `{stream_key}`
/// placeholder; `authentication` is the session-bound token Twitch
/// sometimes returns (IVS multitrack always does - it encodes the
/// resolutions/bitrates the API allocated for the session, and the
/// IVS edge expects it as the substitution value, not the user's
/// regular Twitch stream key).
struct IngestEndpoint {
    url_template: String,
    authentication: Option<String>,
}

/// Whether an OBS multitrack-config request may broker an Enhanced Broadcasting
/// session. Under proxy EB, OBS publishes with the Twitch session token (not the
/// user's key), so `begin_publish` can't enforce the ingest key - the user's key
/// is presented only here, as the request's `authentication` field (OBS's Stream
/// Key field). An empty ingest key means auth is off, so everything is allowed.
/// The query is stripped to match `Controller::begin_publish`; constant-time
/// compare matches the ingest-key / password / dock-token paths.
fn eb_request_authorized(body: &str, ingest_key: &str, twitch_key: Option<&str>) -> bool {
    if ingest_key.is_empty() {
        return true;
    }
    let presented = read_string_field(body, "authentication").unwrap_or_default();
    let presented = presented.split('?').next().unwrap_or("");
    // Streamlabs presents the streamer's real Twitch key, fetched from
    // Twitch itself: a stronger secret than the ingest key.
    crate::crypto::constant_time_eq(presented.as_bytes(), ingest_key.as_bytes())
        || twitch_key.is_some_and(|key| {
            crate::crypto::constant_time_eq(presented.as_bytes(), key.as_bytes())
        })
}

/// The streamer's real Twitch key: the first enabled Twitch destination's.
fn twitch_destination_key(s: &Settings) -> Option<String> {
    s.destinations
        .iter()
        .find(|d| d.enabled && d.platform == "twitch" && !d.stream_key.is_empty())
        .map(|d| d.stream_key.clone())
}

/// Pull the first `ingest_endpoints[…]` entry's `url_template` and
/// optional `authentication` out of Twitch's response. The parser is
/// scoped to the substring starting at the first `"ingest_endpoints"`
/// occurrence so we don't accidentally pick up an `authentication`
/// field from some other part of the response. None if the response
/// shape doesn't expose those fields, in which case the proxy logs
/// and falls back.
fn first_ingest_endpoint(json: &str) -> Option<IngestEndpoint> {
    let arr_pos = json.find("\"ingest_endpoints\"")?;
    let after_arr = &json[arr_pos..];
    let url_template = read_string_field(after_arr, "url_template")?;
    let authentication = read_string_field(after_arr, "authentication");
    Some(IngestEndpoint {
        url_template,
        authentication,
    })
}

/// Every `authentication` token inside the `ingest_endpoints` array. OBS may
/// publish with any endpoint's token (it picks the first matching its RTMP/RTMPS
/// preference), so the broker remembers all of them. Scoped to the array - the
/// endpoint objects hold only string fields, so the first `]` after the array
/// key closes it, which keeps us from scooping an `authentication` from
/// elsewhere in the response.
fn all_ingest_endpoint_auths(json: &str) -> Vec<String> {
    let Some(start) = json.find("\"ingest_endpoints\"") else {
        return Vec::new();
    };
    let region = &json[start..];
    let region = match region.find(']') {
        Some(end) => &region[..end],
        None => region,
    };
    let needle = "\"authentication\"";
    let mut auths = Vec::new();
    let mut cursor = 0;
    while let Some(pos) = region[cursor..].find(needle) {
        let abs = cursor + pos;
        if let Some(val) = read_string_field(&region[abs..], "authentication") {
            if !val.is_empty() {
                auths.push(val);
            }
        }
        cursor = abs + needle.len();
    }
    auths
}

/// Find `"<key>": "<value>"` in a JSON-ish substring and return the
/// value. JSON-parser-free string ops: handles both compact and
/// indented styles, requires the field's value to be a plain string
/// (no embedded escaped quotes - fine for everything Twitch returns
/// in this response).
fn read_string_field(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let key_pos = json.find(needle.as_str())?;
    let after_key = &json[key_pos + needle.len()..];
    let colon_off = after_key.find(':')?;
    let after_colon = &after_key[colon_off + 1..];
    let quote_off = after_colon.find('"')?;
    let after_quote = &after_colon[quote_off + 1..];
    let end_quote_off = after_quote.find('"')?;
    Some(after_quote[..end_quote_off].to_string())
}

/// Replace the value of a top-level `"authentication"` field in a JSON
/// string with `new_value`. Returns `None` if the field can't be
/// located unambiguously - we'd rather fall back to a static config
/// than ship a malformed payload to Twitch and have the streamer
/// puzzle over an opaque 4xx.
fn replace_auth_field(json: &str, new_value: &str) -> Option<String> {
    // Match both `"authentication":"..."` and `"authentication": "..."`.
    // We don't allow embedded whitespace inside the value because OBS
    // never emits one and a multi-line value would mean we're not
    // looking at the field we think we are.
    let key_pos = json.find(r#""authentication""#)?;
    let after_key = &json[key_pos + r#""authentication""#.len()..];
    // Skip whitespace + colon.
    let colon_offset = after_key.find(':')?;
    let after_colon = &after_key[colon_offset + 1..];
    let quote_offset = after_colon.find('"')?;
    let value_start_abs = key_pos + r#""authentication""#.len() + colon_offset + 1 + quote_offset;
    let after_quote = &json[value_start_abs + 1..];
    let end_quote_offset = after_quote.find('"')?;
    let value_end_abs = value_start_abs + 1 + end_quote_offset;
    Some(format!(
        "{}\"{}\"{}",
        &json[..value_start_abs],
        new_value.replace('\\', "\\\\").replace('"', "\\\""),
        &json[value_end_abs + 1..]
    ))
}

/// Whether an enabled horizontal destination other than the Twitch one
/// holding the EB session (`session_key`) gets the main EB track. Kick and
/// most ingests only decode H.264, and so does a second Twitch account,
/// which streams outside any EB session. The local test sink takes anything.
fn feeds_main_track_beyond_twitch(destinations: &[config::Destination], session_key: &str) -> bool {
    destinations.iter().any(|d| {
        let holds_session = d.platform == "twitch" && d.stream_key == session_key;
        d.enabled && !holds_session && d.platform != "sink" && !d.wants_vertical()
    })
}

/// OBS's config request with `client.supported_codecs` narrowed to
/// `["h264"]`, so Twitch builds every track as H.264. `None` when the list
/// is missing or has no H.264 to keep; the request then goes unchanged.
fn offer_only_h264(json: &str) -> Option<String> {
    const KEY: &str = r#""supported_codecs""#;
    let after_key = &json[json.find(KEY)? + KEY.len()..];
    let list = after_key.trim_start().strip_prefix(':')?.trim_start();
    if !list.starts_with('[') {
        return None;
    }
    let list_len = list.find(']')? + 1;
    if !list[..list_len].contains(r#""h264""#) {
        return None;
    }
    let list_start = json.len() - list.len();
    Some(format!(
        r#"{}["h264"]{}"#,
        &json[..list_start],
        &json[list_start + list_len..]
    ))
}

/// Self-triggered Twitch GetClientConfiguration for VOD-audio mode.
/// Called from the supervisor when a destination has `vod_audio=true`
/// but no eb_override_url yet. We construct a minimal POST body asking
/// for a VOD-audio slot (no multi-track video unless `want_eb` is set),
/// fire it to Twitch's API, and return the session-allocated IVS URL
/// with the auth token substituted. None on any failure - the
/// supervisor logs and the next tick retries.
pub async fn fetch_twitch_vod_session(stream_key: String, want_eb: bool) -> Option<String> {
    // Minimal request body. OBS sends a much larger envelope with
    // client info, encoder caps, etc., but Twitch's API accepts the
    // shape below for the VOD-only path (no multi-track video).
    // `vod_track_audio: true` is the only knob that actually allocates
    // the VOD slot; the rest is housekeeping. If `want_eb` is set we
    // also signal multi-track video so the response carries the EB
    // ladder (the Phase C path).
    let body = if want_eb {
        format!(
            r#"{{"schema_version":"2024-06-04","authentication":"{}","preferences":{{"vod_track_audio":true,"maximum_aggregate_bitrate":10000,"maximum_video_tracks":5}},"capabilities":{{"plugin":{{"name":"InstantClone-proxy","version":"1.0.0"}}}},"client":{{"name":"obs-studio","version":"32.1.2","os":"windows"}}}}"#,
            stream_key.replace('\\', "\\\\").replace('"', "\\\"")
        )
    } else {
        format!(
            r#"{{"schema_version":"2024-06-04","authentication":"{}","preferences":{{"vod_track_audio":true,"maximum_aggregate_bitrate":8000,"maximum_video_tracks":1}},"capabilities":{{"plugin":{{"name":"InstantClone-proxy","version":"1.0.0"}}}},"client":{{"name":"obs-studio","version":"32.1.2","os":"windows"}}}}"#,
            stream_key.replace('\\', "\\\\").replace('"', "\\\"")
        )
    };
    let twitch_response = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        tokio::task::spawn_blocking(move || -> Option<String> {
            let agent = crate::https::https_agent();
            let req = agent
                .post("https://ingest.twitch.tv/api/v3/GetClientConfiguration")
                .config()
                .timeout_connect(Some(std::time::Duration::from_secs(6)))
                .timeout_global(Some(std::time::Duration::from_secs(12)))
                .build()
                .header("Content-Type", "application/json")
                .header("User-Agent", "obs-studio/32.1.2 InstantClone-proxy");
            let resp = req.send(&body).ok()?;
            if !(200..300).contains(&resp.status().as_u16()) {
                return None;
            }
            resp.into_body().read_to_string().ok()
        }),
    )
    .await
    .ok()?
    .ok()??;

    let endpoint = first_ingest_endpoint(&twitch_response)?;
    let substitution = endpoint.authentication.as_deref().unwrap_or(&stream_key);
    Some(endpoint.url_template.replace("{stream_key}", substitution))
}

/// Replace every `"url_template":"<rtmp[s]://...>"` value in a JSON
/// blob with `new_value`. Twitch's response has one or more such
/// fields (one per region they offer) - every one of them needs to
/// point at us so OBS doesn't accidentally pick a Twitch URL.
fn rewrite_url_templates(json: &str, new_value: &str) -> String {
    let mut out = String::with_capacity(json.len());
    let mut cursor = 0;
    let key = "\"url_template\"";
    while let Some(rel_pos) = json[cursor..].find(key) {
        let key_pos = cursor + rel_pos;
        // Copy everything before the key verbatim.
        out.push_str(&json[cursor..key_pos]);
        // Walk through key + `:` + whitespace + opening quote. Only a key is
        // followed by a colon: the same text as a VALUE ("note":"url_template")
        // is followed by `,` `}` or `]`, and searching on for the next colon
        // would take the next field's value for ours and drop the key between.
        // Likewise a non-string value (`null`) is not a URL to replace. In both
        // cases copy the match verbatim and keep looking.
        let after_key = &json[key_pos + key.len()..];
        let colon_off = after_key.len() - after_key.trim_start().len();
        let after_colon = after_key[colon_off..].strip_prefix(':').unwrap_or("");
        let quote_off = after_colon.len() - after_colon.trim_start().len();
        if !after_key[colon_off..].starts_with(':') || !after_colon[quote_off..].starts_with('"') {
            out.push_str(key);
            cursor = key_pos + key.len();
            continue;
        }
        let value_start_abs = key_pos + key.len() + colon_off + 1 + quote_off;
        let after_quote = &json[value_start_abs + 1..];
        let Some(end_quote_off) = after_quote.find('"') else {
            out.push_str(&json[key_pos..]);
            return out;
        };
        let value_end_abs = value_start_abs + 1 + end_quote_off;
        // Emit the key, colon, opening quote, our new value, closing
        // quote - leaving the original `{stream_key}` placeholder
        // semantics intact via the `new_value` argument the caller
        // passes in.
        out.push_str(key);
        out.push_str(": \"");
        out.push_str(new_value);
        out.push('"');
        cursor = value_end_abs + 1;
    }
    // Tail.
    out.push_str(&json[cursor..]);
    out
}

/// `body` is OBS's config request when there is one (empty for GET): it
/// names the GPU, so the ladder uses its hardware encoder.
fn obs_multitrack_config_static(
    query: &str,
    body: &str,
    settings: &Arc<watch::Sender<Settings>>,
) -> String {
    let params = config::parse_form(query);
    let available = crate::obs_register::available_video_encoders();
    let encoder = choose_encoder(query, body, available.as_deref());
    let bandwidth = config_url_bandwidth(query).unwrap_or(10000);
    let tracks: u32 = params
        .get("tracks")
        .and_then(|s| s.parse().ok())
        .unwrap_or(3)
        .clamp(1, 3);

    let ingest_port = settings.borrow().ingest_port;

    let track = |index: u32| encoder_for(&encoder, bitrate_for_track(bandwidth, tracks, index));
    let (top, middle, bottom) = (track(0), track(1), track(2));
    let enc_type = top.encoder_type;
    let (settings_json_1080, settings_json_720, settings_json_480) = (
        top.settings_json,
        middle.settings_json,
        bottom.settings_json,
    );

    // Per-call config_id: a monotonic-ish value derived from the
    // process clock means OBS treats each config-fetch as fresh
    // (matches Twitch's behaviour - they hand out a new ID each call).
    // Format doesn't matter to OBS as long as it's a non-empty string.
    let config_id = format!(
        "instantclone-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    );

    // 1080p60 always present. 720p60 when tracks >= 2. 480p30 when
    // tracks == 3. The encoder_configurations array is emitted in
    // resolution-descending order - OBS reads track 0 as primary.
    let mut enc_configs = String::new();
    enc_configs.push_str(&format!(
        r#"{{"type":"{enc}","width":1920,"height":1080,"framerate":{{"numerator":60,"denominator":1}},"canvas_index":0,"settings":{s}}}"#,
        enc = enc_type,
        s = settings_json_1080,
    ));
    if tracks >= 2 {
        enc_configs.push(',');
        enc_configs.push_str(&format!(
            r#"{{"type":"{enc}","width":1280,"height":720,"framerate":{{"numerator":60,"denominator":1}},"canvas_index":0,"settings":{s}}}"#,
            enc = enc_type,
            s = settings_json_720,
        ));
    }
    if tracks >= 3 {
        enc_configs.push(',');
        enc_configs.push_str(&format!(
            r#"{{"type":"{enc}","width":854,"height":480,"framerate":{{"numerator":30,"denominator":1}},"canvas_index":0,"settings":{s}}}"#,
            enc = enc_type,
            s = settings_json_480,
        ));
    }

    let config = format!(
        r#"{{"meta":{{"service":"InstantClone","schema_version":"2024-06-04","config_id":"{cid}"}},"ingest_endpoints":[{{"protocol":"RTMP","url_template":"rtmp://localhost:{port}/live/{{stream_key}}"}}],"encoder_configurations":[{encs}],"audio_configurations":{{"live":[{{"codec":"aac","track_id":0,"channels":2,"settings":{{"bitrate":160}}}}]}}}}"#,
        cid = config_id,
        port = ingest_port,
        encs = enc_configs,
    );
    if crate::local_eb_config::wants_vod_audio(body) {
        return crate::local_eb_config::with_vod_audio(&config);
    }
    config
}

/// Split the user's total bandwidth budget across N tracks. With three
/// tracks the split is roughly 60 / 30 / 10 % (matches OBS's beta
/// Twitch defaults). With two tracks it's 67 / 33 %. Single track gets
/// everything. Returns an integer Kbps value clamped to ≥ 500.
fn bitrate_for_track(total_kbps: u32, tracks: u32, index: u32) -> u32 {
    let pct = match (tracks, index) {
        (1, 0) => 100,
        (2, 0) => 67,
        (2, _) => 33,
        (3, 0) => 60,
        (3, 1) => 30,
        (3, _) => 10,
        _ => 33,
    };
    ((total_kbps as u64 * pct as u64) / 100).max(500) as u32
}

fn encoder_settings_x264(bitrate: u32) -> String {
    format!(
        r#"{{"bitrate":{b},"rate_control":"CBR","keyint_sec":2,"profile":"main","preset":"veryfast"}}"#,
        b = bitrate
    )
}

fn encoder_settings_nvenc(bitrate: u32) -> String {
    format!(
        r#"{{"bitrate":{b},"rate_control":"CBR","keyint_sec":2,"profile":"main","preset":"p5","preset2":"p5","tune":"hq","multipass":"qres"}}"#,
        b = bitrate
    )
}

fn encoder_settings_amd(bitrate: u32) -> String {
    format!(
        r#"{{"bitrate":{b},"rate_control":"CBR","keyint_sec":2,"profile":"main","preset":"quality"}}"#,
        b = bitrate
    )
}

fn encoder_settings_qsv(bitrate: u32) -> String {
    format!(
        r#"{{"bitrate":{b},"rate_control":"CBR","keyint_sec":2,"profile":"main","target_usage":"balanced"}}"#,
        b = bitrate
    )
}

/// Encoder for InstantClone's own configs: the family (which settings
/// keys apply), the exact libobs id, and why, for the log.
struct EncoderChoice {
    family: &'static str,
    id: &'static str,
    reason: String,
}

/// libobs H.264 encoder ids per family, newest first. OBS 31 moved NVENC to
/// `obs_nvenc_h264_tex` and QSV to `obs_qsv11_v2`; OBS 30.2, the first with
/// Enhanced Broadcasting, only has `jim_nvenc` and `obs_qsv11`.
fn encoder_ids(family: &str) -> &'static [&'static str] {
    match family {
        "nvenc" => &["obs_nvenc_h264_tex", "jim_nvenc"],
        "amd" => &["h264_texture_amf"],
        "qsv" => &["obs_qsv11_v2", "obs_qsv11"],
        _ => &["obs_x264"],
    }
}

/// Canonical family name for a config URL's `encoder=` value.
fn encoder_family(name: &str) -> &'static str {
    match name {
        "nvenc" => "nvenc",
        "amd" => "amd",
        "qsv" => "qsv",
        _ => "x264",
    }
}

/// Whether a multi-track config request comes from Streamlabs, whose Twitch
/// config URL `streamlabs::ensure_pointed_at_us` tags this way.
fn is_from_streamlabs(query: &str) -> bool {
    query.split('&').any(|pair| pair == "from=streamlabs")
}

/// An explicit `encoder=` in the config URL wins, otherwise the GPU OBS
/// composites on. Either way the id must be one OBS's log lists as
/// available: naming an encoder OBS doesn't have stops the stream from
/// starting at all, which is worse than x264 being heavy. `available` is
/// None when no OBS log could be read; then an explicit choice is trusted
/// and a guessed one falls back to x264.
fn choose_encoder(query: &str, body: &str, available: Option<&[String]>) -> EncoderChoice {
    let x264 = |reason: String| EncoderChoice {
        family: "x264",
        id: "obs_x264",
        reason,
    };
    let explicit = config::parse_form(query)
        .get("encoder")
        .map(|name| encoder_family(name));
    // Streamlabs logs no encoder list, and OBS's log is another app's. It
    // ships every encoder OBS has, the oldest ids included, so its GPU is
    // trusted the way an explicit choice is.
    let from_streamlabs = is_from_streamlabs(query);
    let available = if from_streamlabs { None } else { available };
    let (family, source) = match explicit {
        Some(family) => (family, "set in the config URL"),
        None => match crate::local_eb_config::gpu_encoder_family(body) {
            Some(family) if from_streamlabs => (family, "the GPU Streamlabs runs on"),
            Some(family) => (family, "the GPU OBS runs on"),
            None => return x264("the app reported no NVIDIA, AMD or Intel GPU".into()),
        },
    };
    if family == "x264" {
        return x264(source.into());
    }
    let listed = |id: &str| available.is_some_and(|list| list.iter().any(|e| e == id));
    match (
        available,
        encoder_ids(family).iter().copied().find(|id| listed(id)),
    ) {
        (_, Some(id)) => EncoderChoice {
            family,
            id,
            reason: format!("{source}; {id} is available in OBS"),
        },
        // Can't check: the oldest id, which every OBS with Enhanced
        // Broadcasting still registers (newer ones as a compatibility alias).
        (None, None) if explicit.is_some() || from_streamlabs => EncoderChoice {
            family,
            id: encoder_ids(family).last().copied().unwrap_or("obs_x264"),
            reason: source.into(),
        },
        (Some(_), None) => x264(format!("OBS lists no {family} encoder")),
        (None, None) => x264("OBS's log couldn't be read to check GPU encoders".into()),
    }
}

/// `bandwidth` from the config URL's query, in kbps, when it has one.
fn config_url_bandwidth(query: &str) -> Option<u32> {
    config::parse_form(query)
        .get("bandwidth")
        .and_then(|s| s.parse::<u32>().ok())
        .map(|kbps| kbps.clamp(1500, 50000))
}

/// Log, once per config request, which enabled vertical destinations will
/// get nothing this stream and why, so a streamer isn't left guessing.
fn log_vertical_destinations_waiting(
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    why: &str,
) {
    let names: Vec<String> = settings
        .borrow()
        .destinations
        .iter()
        .filter(|d| d.enabled && d.wants_vertical())
        .map(|d| d.name.clone())
        .collect();
    if names.is_empty() {
        return;
    }
    ctrl.log(format!(
        "[OBS multitrack] {} set to Vertical, but {why}, so it gets nothing this stream.",
        names.join(", ")
    ));
}

/// Encoder id and settings for one track. x264 uses `preset` strings like
/// "veryfast"; nvenc uses "p1"-"p7"; AMD uses similar tier names.
/// `profile=main` is what every Twitch / YouTube / Kick decoder accepts;
/// baseline would drop B-frames entirely and main+high are functionally
/// equivalent on the wire for ~1080p60.
fn encoder_for(choice: &EncoderChoice, kbps: u32) -> crate::local_eb_config::TrackEncoder {
    let settings_json = match choice.family {
        "nvenc" => encoder_settings_nvenc(kbps),
        "amd" => encoder_settings_amd(kbps),
        "qsv" => encoder_settings_qsv(kbps),
        _ => encoder_settings_x264(kbps),
    };
    crate::local_eb_config::TrackEncoder {
        encoder_type: choice.id.into(),
        settings_json,
    }
}

/// No Twitch destination, so there is no Twitch config to proxy: build one
/// from the canvases OBS described (see `local_eb_config`). The main canvas
/// gets one track, and OBS's Additional canvas gets one when it sends one,
/// which is what feeds destinations set to Vertical. Falls back to the
/// static ladder when OBS didn't describe its canvases.
fn obs_multitrack_config_local(
    body: &str,
    query: &str,
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
) -> String {
    let offered = crate::local_eb_config::parse_canvases(body);
    let canvases = canvases_to_encode(&offered, &settings.borrow().destinations);
    if canvases.len() < offered.len() {
        ctrl.log(
            "[OBS multitrack] OBS's Additional canvas is not encoded: no destination is set \
             to Vertical",
        );
    }
    let available = crate::obs_register::available_video_encoders();
    let choice = choose_encoder(query, body, available.as_deref());
    // Explicit URL value, then OBS's own bandwidth cap, then a default
    // that keeps the main track at a normal 1080p60 bitrate.
    let bandwidth = config_url_bandwidth(query)
        .or_else(|| crate::local_eb_config::requested_budget_kbps(body))
        .unwrap_or_else(|| crate::local_eb_config::default_budget_kbps(&canvases));
    // The main track is what OBS streams with Enhanced Broadcasting off, so
    // turning EB on changes nothing about it (see `StreamerSettings`). Not
    // for Streamlabs: those settings are OBS's, a different app's.
    let from_streamlabs = is_from_streamlabs(query);
    let streamer = if from_streamlabs {
        None
    } else {
        crate::obs_register::active_stream_settings()
    };
    match &streamer {
        None if from_streamlabs => {
            ctrl.log("[Streamlabs] no Twitch destination: building the stream's tracks here")
        }
        Some(own) => ctrl.log(format!(
            "[OBS multitrack] main track uses your OBS stream settings: {}, {} kbps",
            own.encoder
                .as_ref()
                .map_or("your bitrate with InstantClone's encoder", |e| {
                    e.encoder_type.as_str()
                }),
            own.bitrate_kbps
        )),
        None => ctrl.log(
            "[OBS multitrack] couldn't read your OBS stream settings (Settings > Output) - \
             using InstantClone's defaults",
        ),
    }
    let own_encoder = streamer.as_ref().and_then(|own| own.encoder.as_ref());
    let vertical_own = own_encoder_for_vertical(own_encoder, &settings.borrow().destinations);
    if canvases.len() > 1 {
        ctrl.log(match vertical_own {
            Some(own) => format!(
                "[OBS multitrack] vertical track uses your encoder ({})",
                own.codec().label()
            ),
            None => "[OBS multitrack] vertical track uses H.264, which every vertical \
                     destination plays"
                .to_string(),
        });
    }
    let ingest_port = settings.borrow().ingest_port;
    let built = crate::local_eb_config::build(
        &canvases,
        bandwidth,
        streamer.as_ref(),
        ingest_port,
        |kbps| picked_encoder(vertical_own, &choice, kbps),
    );
    let Some((config, plan)) = built else {
        ctrl.log(
            "[OBS multitrack] no Twitch destination, and OBS didn't describe its canvases - \
             using the default 1080p ladder.",
        );
        crate::trace::log(
            "OBS_MULTITRACK",
            "no twitch destination, no canvases - static fallback",
        );
        return obs_multitrack_config_static(query, body, settings);
    };
    let budget = match streamer {
        Some(_) => String::new(),
        None => format!("{bandwidth} kbps total, "),
    };
    ctrl.log(format!(
        "[OBS multitrack] no Twitch destination - building the config here: {}, \
         {budget}InstantClone's encoder: {} ({})",
        plan.describe(),
        choice.family,
        choice.reason
    ));
    crate::trace::log("OBS_MULTITRACK", "local config built from OBS's canvases");
    if !plan.feeds_vertical() {
        log_vertical_destinations_waiting(
            ctrl,
            settings,
            "OBS sent no 9:16 canvas (in OBS: Settings → Stream → Enhanced Broadcasting → \
             Additional canvas, pick your vertical canvas, for example Aitum Vertical)",
        );
    }
    if crate::local_eb_config::wants_vod_audio(body) {
        return crate::local_eb_config::with_vod_audio(&config);
    }
    config
}

/// The canvases OBS offered that are worth encoding. The Additional canvas
/// only feeds destinations set to Vertical, so with none enabled it would
/// cost a whole encode (and, on the defaults, a share of the bitrate) for a
/// track nobody receives.
fn canvases_to_encode(
    offered: &[crate::local_eb_config::ObsCanvas],
    destinations: &[config::Destination],
) -> Vec<crate::local_eb_config::ObsCanvas> {
    let streams_vertical = destinations.iter().any(|d| d.enabled && d.wants_vertical());
    let keep = if streams_vertical { offered.len() } else { 1 };
    offered.iter().take(keep).copied().collect()
}

/// The encoder for a track InstantClone fills in: the streamer's own at
/// `kbps` when it suits every vertical destination (see
/// `own_encoder_for_vertical`), otherwise InstantClone's choice.
fn picked_encoder(
    own_for_vertical: Option<&crate::local_eb_config::TrackEncoder>,
    choice: &EncoderChoice,
    kbps: u32,
) -> crate::local_eb_config::TrackEncoder {
    match own_for_vertical {
        Some(own) => own.at_bitrate(kbps),
        None => encoder_for(choice, kbps),
    }
}

/// The streamer's own encoder when every enabled vertical destination plays
/// its codec (HEVC to YouTube, say), so the vertical track matches the main
/// one; None means InstantClone's H.264, which plays everywhere.
fn own_encoder_for_vertical<'a>(
    own: Option<&'a crate::local_eb_config::TrackEncoder>,
    destinations: &[config::Destination],
) -> Option<&'a crate::local_eb_config::TrackEncoder> {
    own.filter(|own| {
        let codec = own.codec();
        destinations
            .iter()
            .filter(|d| d.enabled && d.wants_vertical())
            .all(|d| d.plays(codec))
    })
}

fn twitch_ingests_json() -> String {
    let mut out = String::from("[");
    for (i, (slug, label)) in config::twitch_ingests().iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(r#"{{"slug":"{}","label":"{}"}}"#, slug, label));
    }
    out.push(']');
    out
}

/// Exact config keys `POST /config` will write, besides the `hotkey.<action>`
/// and `midi.<action>` families. Every other field has its own route
/// (destinations, auth, profiles) or is not user-settable at all, and the
/// default is refusal.
///
/// This list and `apply_field_str` must cover the same keys: a key allowed
/// here that the applier does not know is silently dropped, which is how the
/// MIDI clear button spent 0.1.14 pretending to work. A named list rather than
/// a `matches!` so a test can walk every key through save and load.
const SETTABLE_KEYS: &[&str] = &[
    "ingest_port",
    "ingest_bind_all",
    "ingest_key",
    "web_port",
    "web_bind_all",
    "buffer_mb",
    "buffer_path",
    "overlays_dir",
    "tracing_enabled",
    "auto_arm_on_connect",
    "auto_activate_when_ready",
    "auto_arm_delay_ms",
    "update_check_enabled",
    "update_tray_notify",
    "tray_color",
    "open_dashboard_on_launch",
    "ui_language",
    "midi_device",
    "twitch_client_id",
];

/// Whether `POST /config` may write key `k`. See `SETTABLE_KEYS`.
fn is_settable_key(k: &str) -> bool {
    SETTABLE_KEYS.contains(&k)
        || k.starts_with("hotkey.")
        || k.starts_with("midi.")
        || k.starts_with(crate::crash_protection::KEY_PREFIX)
        || k.starts_with(crate::delay_transition::KEY_PREFIX)
}

async fn post_config(
    body: &str,
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) -> (&'static str, &'static str, String) {
    let form = config::parse_form(body);
    // Held across the whole clone -> mutate -> save -> send below so a
    // concurrent POST can't clobber this write. See SETTINGS_WRITE_LOCK.
    let _wl = settings_write_guard();
    let mut new_settings = settings.borrow().clone();

    // Network + buffer + overlay-dir + webhook URL are applied directly.
    // EXCEPT the webhook: an empty submission means "keep the existing
    // value". The dashboard leaves the field blank for security (so the
    // server-side redacted value isn't shown to the user), so any empty
    // POST without an explicit "delete webhook" intent must be a no-op
    // for that field - otherwise saving any other setting would wipe it.
    for (k, v) in form.iter() {
        if is_settable_key(k) {
            apply_field_str(&mut new_settings, k, v);
        }
    }

    // Autostart lives in the registry, not in Settings, so it is applied
    // here rather than through `apply_field_str`. A failure is logged and
    // surfaced but must not abort the save - the rest of the settings the
    // user just edited are unrelated and should still land.
    if let Some(v) = form.get("start_with_windows") {
        let want = v == "on" || v == "true";
        if let Err(e) = crate::autostart::set(want) {
            ctrl.log(format!(
                "start with Windows: could not {} the startup entry - {e}",
                if want { "create" } else { "remove" }
            ));
        }
    }

    // Backward-compat wizard fields: when the wizard POSTs
    // platform/stream_key/custom_egress_url, write them into
    // destinations[0] (creating "Main" if the list is empty). This keeps
    // the first-run setup flow working without UI changes.
    let wizard_platform = form.get("platform").cloned();
    let wizard_key = form.get("stream_key").cloned();
    let wizard_custom = form.get("custom_egress_url").cloned();
    if wizard_platform.is_some() || wizard_key.is_some() || wizard_custom.is_some() {
        if new_settings.destinations.is_empty() {
            new_settings.destinations.push(config::Destination {
                id: "main".into(),
                name: "Main".into(),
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
        let d = &mut new_settings.destinations[0];
        let platform = wizard_platform.unwrap_or_else(|| d.platform.clone());
        let server = wizard_custom.unwrap_or_else(|| d.custom_egress_url.clone());
        d.move_to(platform, server, wizard_key.unwrap_or_default());
        // The Twitch step of the wizard can opt into VOD audio mode. Only
        // meaningful for Twitch; the wizard only shows the toggle there, so
        // whatever it posts is already platform-correct.
        if let Some(v) = form.get("vod_audio") {
            d.vod_audio = v == "on" || v == "true";
        }
    }

    let errors = new_settings.validate();
    if !errors.is_empty() {
        let msg = errors.join("; ");
        return (
            "400 Bad Request",
            "application/json",
            format!(r#"{{"ok":false,"error":"{}"}}"#, json_escape(&msg)),
        );
    }
    if let Some(msg) = binding_taken_by_integration(&form, &new_settings) {
        return (
            "409 Conflict",
            "application/json",
            format!(r#"{{"ok":false,"error":"{}"}}"#, json_escape(&msg)),
        );
    }

    let old = settings.borrow().clone();
    let needs_restart =
        old.buffer_mb != new_settings.buffer_mb || old.buffer_path != new_settings.buffer_path;
    let ports_changed =
        old.web_port != new_settings.web_port || old.ingest_port != new_settings.ingest_port;

    // Mark as configured the moment we have at least one usable destination.
    if has_streamable_dest(&new_settings) {
        new_settings.configured = true;
    }

    if let Err(e) = new_settings.save(cfg_path) {
        return (
            "500 Internal Server Error",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"save failed: {}"}}"#,
                json_escape(&e.to_string())
            ),
        );
    }
    // Same for the ingest key: mirror it inline so locking down the ingest port
    // takes effect this instant. Waiting for the supervisor tick would leave a
    // brief window where begin_publish still enforces the previous (usually
    // empty) key and accepts any publisher - exactly the exposure the user just
    // moved to close.
    ctrl.update_ingest_key(new_settings.ingest_key.clone());
    // Flip the trace switch right away so a toggle in the System tab
    // takes effect this instant - no need to wait for a restart.
    crate::trace::set_enabled(new_settings.tracing_enabled);
    send_settings(new_settings.clone(), ctrl, settings);
    crate::obs_register::set_own_web_port(new_settings.web_port);
    // Both ports rebind live, so a registered OBS service would point at the
    // old ones. Refreshed now while OBS is shut (it only rewrites an entry
    // that is already there); with OBS open the OBS tab says to close it.
    // Never from a test: that would be the real OBS install.
    if ports_changed && !cfg!(test) && !crate::obs_register::is_obs_running() {
        let _ = crate::obs_register::refresh_stale_registration(
            new_settings.web_port,
            new_settings.ingest_port,
        );
    }

    let restart_msg = if needs_restart {
        ",\"restart_required\":true,\"restart_reason\":\"buffer size/path changed\""
    } else {
        ""
    };
    (
        "200 OK",
        "application/json",
        format!(r#"{{"ok":true{}}}"#, restart_msg),
    )
}

/// A delay hotkey or pad being set that an enabled integration starts from.
/// The delay action would take it over without a word, so it's refused the
/// way the Integrations tab refuses the reverse.
fn binding_taken_by_integration(
    form: &std::collections::HashMap<String, String>,
    s: &Settings,
) -> Option<String> {
    let owner = |wanted: &str, is_pad: bool| {
        let (key, pad) = if is_pad { ("", wanted) } else { (wanted, "") };
        crate::integrations::model::shortcut_owner(&s.integrations, key, pad)
    };
    let bindings = [
        ("hotkey.", s.hotkeys.entries(), false),
        ("midi.", s.midi.entries(), true),
    ];
    for (prefix, entries, is_pad) in bindings {
        for (action, bound) in entries {
            if bound.is_empty() || !form.contains_key(&format!("{prefix}{action}")) {
                continue;
            }
            if let Some(name) = owner(bound, is_pad) {
                let what = if is_pad { "That pad" } else { bound };
                return Some(format!(
                    "{what} already starts the integration \"{name}\"; pick another, or change it there"
                ));
            }
        }
    }
    None
}

/// Reset the persisted config to defaults. Two scopes:
///
/// - `scope=settings`: app-level knobs (ports, buffer, webhook,
///   overlays dir, diagnostics) go back to defaults. Destinations,
///   profiles, and the `configured` flag stay so the user doesn't get
///   booted back into the wizard or lose stream keys.
/// - `scope=all`: full `Settings::defaults()` - destinations and
///   profiles are wiped, `configured=false` so the next page load
///   shows the wizard. The OBS service registration in
///   `services.json` is intentionally NOT touched here: it lives
///   outside our config and has its own surface on the OBS tab.
///
/// In both cases the controller's webhook + trace toggle are
/// updated in-process so the change is immediate, not next-restart.
async fn post_config_reset(
    query: &str,
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) -> (&'static str, &'static str, String) {
    let scope = config::parse_form(query)
        .get("scope")
        .cloned()
        .unwrap_or_else(|| "settings".to_string());
    let _wl = settings_write_guard();
    let mut next = Settings::defaults();
    // What the user was already told about updates is not a setting: after
    // any reset the running build must not be announced again as new.
    {
        let prev = settings.borrow();
        next.update_notified = prev.update_notified.clone();
        next.last_seen_version = prev.last_seen_version.clone();
        next.last_seen_commit = prev.last_seen_commit.clone();
    }
    if scope == "settings" {
        // Carry over the user's stream destinations and profiles -
        // a settings reset must not silently lose their stream keys.
        let prev = settings.borrow().clone();
        next.destinations = prev.destinations;
        next.profiles = prev.profiles;
        next.configured = prev.configured;
        // Integrations and their connections are the user's own work too.
        next.integrations = prev.integrations;
        next.user_values = prev.user_values;
        next.goals = prev.goals;
        next.timers = prev.timers;
        next.discord_channels = prev.discord_channels;
        next.phone = prev.phone;
        next.phone_deck = prev.phone_deck;
        next.chats = prev.chats;
        next.integrations_migrated = prev.integrations_migrated;
        // Resetting it would silently log out of Twitch.
        next.twitch_client_id = prev.twitch_client_id;
    } else if scope != "all" {
        return (
            "400 Bad Request",
            "application/json",
            r#"{"ok":false,"error":"unknown scope (use 'settings' or 'all')"}"#.to_string(),
        );
    }
    if let Err(e) = next.save(cfg_path) {
        return (
            "500 Internal Server Error",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"save failed: {}"}}"#,
                json_escape(&e.to_string())
            ),
        );
    }
    crate::trace::set_enabled(next.tracing_enabled);
    if scope == "all" {
        // Nuke the controller's live delay state too. Settings on
        // disk going back to 0 isn't enough - the in-memory atoms
        // would otherwise keep an armed delay alive past the reset
        // and confuse the wizard reload. clear_logs makes the
        // event-log tab match the "fresh install" feel.
        ctrl.arm_delay(0);
        ctrl.clear_logs();
        // Wipe the Studio overlays (from the still-current dir, before the
        // send below swaps in defaults). The seeded flag is back to false in
        // `next`, so the dashboard re-bakes the presets on its next load.
        wipe_studio_overlays(&settings.borrow().overlays_dir);
        // A factory reset forgets the Twitch logins as well.
        if let Some(integrations) = ctrl.integrations() {
            integrations.twitch_logout(crate::integrations::twitch::Which::Main);
            integrations.twitch_logout(crate::integrations::twitch::Which::Bot);
        }
    }
    ctrl.log(format!("config reset (scope={})", scope));
    reconcile_obs_vod_files(&next, ctrl);
    // The dashboard moves to the default port at once: the page follows it.
    let web_port = next.web_port;
    let _ = settings.send(next);
    // The password went back to none: phones get in again with a new code.
    crate::phone::sign_out_all();
    (
        "200 OK",
        "application/json",
        format!(r#"{{"ok":true,"scope":"{scope}","web_port":{web_port}}}"#),
    )
}

/// Legacy one-shot delay endpoint - semantically the same as arming and
/// immediately activating. Used by Stream Deck / API integrations that
/// don't care about the two-phase UX.
async fn post_delay(
    body: &str,
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
    sysstat: &Arc<SysStat>,
) -> (&'static str, &'static str, String) {
    let form = config::parse_form(body);
    let ms: u32 = form.get("ms").and_then(|v| v.parse().ok()).unwrap_or(0);
    let ms = ms.min(config::MAX_DELAY_MS);
    if let Some(refusal) = arm_refusal(ctrl, ms) {
        return refusal;
    }
    ctrl.arm_delay(ms);
    if ms > 0 && ctrl.activate_delay().is_err() {
        // Not buffered yet. This endpoint is "arm, and go on as soon as it
        // is ready" in one call, so the supervisor switches it on then,
        // with "Activate when ready" off too.
        ctrl.activate_once_ready();
    }
    persist_delay_state(ctrl, settings, cfg_path);
    (
        "200 OK",
        "application/json",
        state_json(ctrl, settings, sysstat),
    )
}

// ---- Two-phase delay endpoints ----

/// Why this arm cannot be granted, as a ready-to-send response - or None
/// when it can. Shared by `/arm` and `/delay`, which ask the same question
/// and used to answer it twice.
///
/// `ms == 0` is disarm and is always allowed.
fn arm_refusal(ctrl: &Arc<Controller>, ms: u32) -> Option<(&'static str, &'static str, String)> {
    if ms == 0 {
        return None;
    }
    // Nothing publishing: the buffer cannot fill, so arming would sit in
    // "preparing" forever. The hotkey and MIDI paths refuse this too, so every
    // surface behaves the same. Auto-arm-on-connect is unaffected: it fires on
    // the connect itself, when a publisher is already there.
    if !ctrl.ingest_alive() {
        return Some(conflict(crate::controller::NO_INGEST));
    }
    // Capacity guard. A delay bigger than the ring can hold at the current
    // bitrate would only ever run at what the ring holds. The dashboard and
    // dock gate this from the same estimate (buffer_capacity_ms_est), but a
    // stale page, a second dock, or a scripted call could still ask for it.
    ctrl.capacity_problem(ms).map(|problem| conflict(&problem))
}

/// OBS rewrites its service list from memory when it quits, so a change made
/// while it runs is undone on exit.
/// Every OBS on this PC and where its registration stands: the list the OBS
/// tab and the wizard tick from. An install's id is its settings folder.
/// `GET /obs/register-status`: OBS's service entry and the OBS around it.
fn obs_register_status_json(settings: &Arc<watch::Sender<Settings>>) -> String {
    // Copied out: the settings stay unlocked while OBS's files are read.
    let (web_port, ingest_port) = {
        let s = settings.borrow();
        (s.web_port, s.ingest_port)
    };
    // Another InstantClone (another folder, its own ports) owns the
    // entry in OBS and is running: Register here would move OBS off it.
    let other = crate::obs_register::registered_to_other_instance(web_port, ingest_port);
    format!(
        r#"{{"registered":{},"registered_to_other_instance":{},"other_instance_web_port":{},"has_entry":{},"update_pending":{},"obs_running":{},"vod_audio_flag":{},"vod_eb_injected":{},"obs_version":{},"active_profile":{},"path":{}}}"#,
        crate::obs_register::is_registered(web_port, ingest_port),
        other.is_some(),
        other
            .filter(|&port| port != 0)
            .map_or("null".to_string(), |port| port.to_string()),
        crate::obs_register::has_entry(),
        crate::obs_register::refresh_waiting(),
        crate::obs_register::is_obs_running(),
        crate::obs_register::vod_audio_flag_set(),
        crate::obs_register::vod_eb_injection_present(web_port),
        match crate::obs_register::obs_version() {
            Some((a, b, c)) => format!(r#""{a}.{b}.{c}""#),
            None => "null".to_string(),
        },
        match crate::obs_register::active_profile() {
            Some(p) => format!(r#""{}""#, p.replace('\\', "\\\\").replace('"', "\\\"")),
            None => "null".to_string(),
        },
        match crate::obs_register::services_json_path() {
            Some(p) => format!(r#""{}""#, p.display().to_string().replace('\\', "\\\\")),
            None => "null".to_string(),
        }
    )
}

/// `GET /obs/launch-status`: whether OBS is installed where it can be launched.
fn obs_launch_status_json() -> String {
    let exe = crate::obs_register::find_obs_executable();
    format!(
        r#"{{"installed":{},"exe":{}}}"#,
        exe.is_some(),
        match exe {
            Some(p) => format!(
                "\"{}\"",
                p.display()
                    .to_string()
                    .replace('\\', "\\\\")
                    .replace('"', "'")
            ),
            None => "null".to_string(),
        }
    )
}

/// `GET /streamlabs/status`, with the settings unlocked while it looks.
fn streamlabs_status_json(settings: &Arc<watch::Sender<Settings>>) -> String {
    let (enabled, web_port) = {
        let s = settings.borrow();
        (s.streamlabs_connect, s.web_port)
    };
    crate::streamlabs::status_json(enabled, web_port)
}

/// What the pages show of OBS and Streamlabs, as their endpoints answer it
/// now. `revisions::follow_outside` bumps a topic when its answer changes,
/// so an OBS opened or Streamlabs installed shows without a reload.
pub fn outside_snapshot(
    settings: &Arc<watch::Sender<Settings>>,
) -> Vec<(crate::revisions::Topic, String)> {
    use crate::revisions::Topic;
    let obs = [
        obs_register_status_json(settings),
        obs_installs_json(settings),
        obs_launch_status_json(),
    ]
    .concat();
    vec![
        (Topic::Obs, obs),
        (Topic::Streamlabs, streamlabs_status_json(settings)),
        (Topic::Overlays, overlay_files_snapshot(settings)),
    ]
}

/// The overlays folder's names, sizes and times: files dropped in or deleted
/// by hand reach no endpoint, so this is how the pages hear of them.
fn overlay_files_snapshot(settings: &Arc<watch::Sender<Settings>>) -> String {
    let dir = settings.borrow().overlays_dir.clone();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return String::new();
    };
    let mut files: Vec<String> = entries
        .flatten()
        .map(|entry| {
            let meta = entry.metadata().ok();
            let size = meta.as_ref().map_or(0, |m| m.len());
            let time = meta.and_then(|m| m.modified().ok());
            format!("{:?} {size} {time:?}", entry.file_name())
        })
        .collect();
    files.sort();
    files.join("\n")
}

fn obs_installs_json(settings: &Arc<watch::Sender<Settings>>) -> String {
    use crate::json::{self, Value};
    use crate::obs_register::{self, Registration};
    let (web_port, ingest_port) = {
        let s = settings.borrow();
        (s.web_port, s.ingest_port)
    };
    let installs = obs_register::obs_installs()
        .iter()
        .map(|install| {
            let registration = obs_register::registration_of(install, web_port, ingest_port);
            let other_port = match registration {
                Registration::OtherInstance(port) if port != 0 => Value::Num(f64::from(port)),
                _ => Value::Null,
            };
            let shown = install.root.as_ref().unwrap_or(&install.config_dir);
            json::obj([
                ("id", json::str(install.config_dir.display().to_string())),
                ("portable", Value::Bool(install.portable)),
                (
                    "path",
                    json::str(crate::diagnostics::hide_home(&shown.display().to_string())),
                ),
                (
                    "running",
                    Value::Bool(obs_register::is_install_running(install)),
                ),
                ("state", json::str(registration.as_str())),
                ("other_port", other_port),
                // Its profile streams to InstantClone: nothing left to pick.
                (
                    "selected",
                    Value::Bool(obs_register::service_selected_in(&install.config_dir)),
                ),
            ])
        })
        .collect();
    json::obj([
        ("installs", Value::Arr(installs)),
        (
            "update_pending",
            Value::Bool(obs_register::refresh_waiting()),
        ),
        // Portable OBS is a Windows build: elsewhere there's nothing to pick.
        ("portable_pick", Value::Bool(cfg!(windows))),
    ])
    .to_json()
}

/// Register InstantClone in (or remove it from) the OBS installs the
/// dashboard ticked: `ids`, one install id per line. Each OBS answers for
/// itself, so an open one doesn't hold back the others.
fn change_obs_registrations(
    body: &str,
    settings: &Arc<watch::Sender<Settings>>,
    register: bool,
) -> (&'static str, &'static str, String) {
    use crate::obs_register;
    let form = config::parse_form(body);
    let ids: Vec<&str> = form
        .get("ids")
        .map(|v| v.lines().filter(|id| !id.is_empty()).collect())
        .unwrap_or_default();
    let installs = obs_register::obs_installs();
    let chosen: Vec<_> = installs
        .iter()
        .filter(|i| ids.contains(&i.config_dir.display().to_string().as_str()))
        .collect();
    if chosen.is_empty() {
        return (
            "400 Bad Request",
            "application/json",
            r#"{"ok":false,"error":"Pick at least one OBS."}"#.into(),
        );
    }
    // The key OBS sends: the InstantClone stream key when one is set
    // (System > Access), else any word.
    let (web_port, ingest_port, obs_key) = {
        let s = settings.borrow();
        let key = if s.ingest_key.is_empty() {
            "main".to_string()
        } else {
            s.ingest_key.clone()
        };
        (s.web_port, s.ingest_port, key)
    };
    let mut problems = Vec::new();
    let mut pointed = 0;
    for install in chosen {
        let name = if install.portable {
            format!(
                "The portable OBS in {}",
                install
                    .root
                    .as_ref()
                    .unwrap_or(&install.config_dir)
                    .display()
            )
        } else {
            "OBS".to_string()
        };
        let path = install.services_json();
        let done = if obs_register::is_install_running(install) {
            Err(format!(
                "{name} is open. Close it first: it rewrites its service list when it quits."
            ))
        } else if register {
            obs_register::register_in(&path, web_port, ingest_port)
                .and_then(|()| {
                    obs_register::select_service_in(&install.config_dir, ingest_port, &obs_key)
                })
                .map(|switched| pointed += usize::from(switched))
                .map_err(|e| format!("{name}: {e}"))
        } else {
            obs_register::unregister_in(&path)
                .and_then(|()| obs_register::restore_service_in(&install.config_dir))
                .map(|back| pointed += back)
                .map_err(|e| format!("{name}: {e}"))
        };
        if let Err(problem) = done {
            problems.push(problem);
        }
    }
    if !problems.is_empty() {
        return (
            "409 Conflict",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"{}"}}"#,
                json_escape(&problems.join(" "))
            ),
        );
    }
    let message = if register && pointed > 0 {
        "Registered, and OBS now streams to InstantClone, key included. Open OBS and press Start Streaming."
    } else if register {
        "Registered. Open OBS and pick InstantClone in Settings → Stream → Service."
    } else if pointed > 0 {
        "Unregistered. OBS no longer lists InstantClone and streams with your old settings again."
    } else {
        "Unregistered. OBS no longer lists InstantClone."
    };
    (
        "200 OK",
        "application/json",
        format!(r#"{{"ok":true,"message":"{message}"}}"#),
    )
}

/// Ask for a portable OBS's obs64.exe with Windows' Open dialog (on this PC)
/// and add it, in place of `replace` (an install id) when the OBS moved. A
/// cancelled dialog answers `cancelled`, which is no error.
async fn pick_portable_obs(body: &str) -> (&'static str, &'static str, String) {
    let replacing = config::parse_form(body)
        .get("replace")
        .filter(|id| !id.is_empty())
        .map(PathBuf::from);
    let picked = tokio::task::spawn_blocking(move || {
        crate::obs_register::pick_portable_obs(replacing.as_deref())
    })
    .await;
    match picked {
        Ok(Some(Ok(root))) => (
            "200 OK",
            "application/json",
            format!(
                r#"{{"ok":true,"message":"Added the portable OBS in {}."}}"#,
                json_escape(&crate::diagnostics::hide_home(&root.display().to_string()))
            ),
        ),
        Ok(Some(Err(e))) => (
            "400 Bad Request",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"{}"}}"#,
                json_escape(&e.to_string())
            ),
        ),
        Ok(None) => (
            "200 OK",
            "application/json",
            r#"{"ok":true,"cancelled":true}"#.into(),
        ),
        Err(_) => (
            "500 Internal Server Error",
            "application/json",
            r#"{"ok":false,"error":"The file picker closed unexpectedly."}"#.into(),
        ),
    }
}

/// Take a portable OBS (`id`, its settings folder) off the list, after
/// removing InstantClone from its service list.
fn forget_portable_obs(body: &str) -> (&'static str, &'static str, String) {
    let form = config::parse_form(body);
    let Some(id) = form.get("id").filter(|id| !id.is_empty()) else {
        return (
            "400 Bad Request",
            "application/json",
            r#"{"ok":false,"error":"Which OBS?"}"#.into(),
        );
    };
    match crate::obs_register::forget_portable_obs(Path::new(id)) {
        Ok(()) => (
            "200 OK",
            "application/json",
            r#"{"ok":true,"message":"Removed. That OBS no longer lists InstantClone."}"#.into(),
        ),
        Err(e) => (
            "409 Conflict",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"{}"}}"#,
                json_escape(&e.to_string())
            ),
        ),
    }
}

/// These launch a fresh OBS with a one-time flag; a second OBS next to an
/// open one never gets it.
const OBS_OPEN_LAUNCH: &str =
    "OBS is already open. Close it, then launch it from here so it starts with Enhanced Broadcasting.";

/// A 409 carrying one human-readable reason.
fn conflict(error: &str) -> (&'static str, &'static str, String) {
    (
        "409 Conflict",
        "application/json",
        format!(r#"{{"ok":false,"error":"{}"}}"#, json_escape(error)),
    )
}

async fn post_arm(
    body: &str,
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
    sysstat: &Arc<SysStat>,
) -> (&'static str, &'static str, String) {
    let form = config::parse_form(body);
    let ms: u32 = form
        .get("ms")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
        .min(config::MAX_DELAY_MS);

    if let Some(refusal) = arm_refusal(ctrl, ms) {
        return refusal;
    }
    ctrl.arm_delay(ms);
    persist_delay_state(ctrl, settings, cfg_path);
    (
        "200 OK",
        "application/json",
        state_json(ctrl, settings, sysstat),
    )
}

async fn post_activate(
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
    sysstat: &Arc<SysStat>,
) -> (&'static str, &'static str, String) {
    match ctrl.activate_delay() {
        Ok(_) => {
            persist_delay_state(ctrl, settings, cfg_path);
            (
                "200 OK",
                "application/json",
                state_json(ctrl, settings, sysstat),
            )
        }
        Err(e) => (
            "409 Conflict",
            "application/json",
            format!(r#"{{"ok":false,"error":"{}"}}"#, json_escape(&e.message())),
        ),
    }
}

async fn post_stop(
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
    sysstat: &Arc<SysStat>,
) -> (&'static str, &'static str, String) {
    ctrl.stop_delay();
    persist_delay_state(ctrl, settings, cfg_path);
    (
        "200 OK",
        "application/json",
        state_json(ctrl, settings, sysstat),
    )
}

async fn post_disarm(
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
    sysstat: &Arc<SysStat>,
) -> (&'static str, &'static str, String) {
    ctrl.arm_delay(0); // arm(0) also resets target
    persist_delay_state(ctrl, settings, cfg_path);
    (
        "200 OK",
        "application/json",
        state_json(ctrl, settings, sysstat),
    )
}

// ---- "Cut after this airs" (scheduled safe cut) ----
//
// No persist_delay_state here: scheduling doesn't change armed/target,
// and when the mark fires it goes through the same stop_delay path the
// supervisor behaviours use - the next explicit delay action persists.

async fn post_cut_after(
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    sysstat: &Arc<SysStat>,
) -> (&'static str, &'static str, String) {
    match ctrl.schedule_safe_cut() {
        Ok(_) => (
            "200 OK",
            "application/json",
            state_json(ctrl, settings, sysstat),
        ),
        Err(e) => (
            "409 Conflict",
            "application/json",
            format!(r#"{{"ok":false,"error":"{}"}}"#, json_escape(e)),
        ),
    }
}

async fn post_cut_after_cancel(
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    sysstat: &Arc<SysStat>,
) -> (&'static str, &'static str, String) {
    ctrl.cancel_safe_cut();
    (
        "200 OK",
        "application/json",
        state_json(ctrl, settings, sysstat),
    )
}

/// Stand global hotkeys down while the dashboard records a combo, and put
/// them back when it is done (`on=0`).
///
/// Without this, recording is impossible for any combo that is already
/// bound: `RegisterHotKey` takes the keypress system-wide, so the browser
/// never sees it and the action fires instead. The backend holds a deadline
/// rather than a flag, so a dashboard that is closed mid-capture cannot
/// leave the user with no hotkeys.
#[cfg(windows)]
async fn post_hotkey_capture(
    body: &str,
    ctrl: &Arc<Controller>,
) -> (&'static str, &'static str, String) {
    /// Long enough for someone to think about which combo they want, short
    /// enough that a browser that vanishes costs one window and no more.
    const CAPTURE_WINDOW_MS: u32 = 30_000;

    let form = config::parse_form(body);
    let on = !matches!(
        form.get("on").map(String::as_str).unwrap_or("1"),
        "" | "0" | "false" | "off"
    );
    ctrl.suspend_hotkeys(if on { CAPTURE_WINDOW_MS } else { 0 });
    #[cfg(windows)]
    crate::tray::request_hotkey_reload();
    ("200 OK", "application/json", r#"{"ok":true}"#.into())
}

// ---- MIDI mapping ----
//
// The listener thread (see crate::midi) receives controller messages and,
// in learn mode, captures the next one for a chosen action. Because those
// events land at the backend, the whole learn flow is server-side and the
// dashboard drives it over these routes.

/// Arm learn mode for one action: the next MIDI press is captured for it.
async fn post_midi_learn(
    body: &str,
    ctrl: &Arc<Controller>,
) -> (&'static str, &'static str, String) {
    let form = config::parse_form(body);
    let action = form.get("action").map(String::as_str).unwrap_or("");
    if !config::ACTIONS.contains(&action) {
        return (
            "400 Bad Request",
            "application/json",
            r#"{"ok":false,"error":"unknown action"}"#.into(),
        );
    }
    // Deliberately `connected` and not `available`: nothing is held open
    // until a binding exists, so gating on "a device is open" would make the
    // very first binding impossible to record. Arming the learn is what
    // causes the device to be opened.
    if !ctrl.midi().connected() {
        // Two different problems wear the same "not available" flag, and
        // telling someone to connect a controller they can see plugged in
        // is the least useful thing we could say.
        let selected = ctrl.midi().selected_device();
        let error = if selected.is_empty() {
            "No MIDI device detected. Connect a controller and try again.".to_string()
        } else {
            format!("\"{selected}\" isn't connected. Plug it in, or pick every device again.")
        };
        // Escaped once, over the whole message: the device name is quoted
        // inside it, and those quotes would otherwise close the JSON string.
        return (
            "409 Conflict",
            "application/json",
            format!(r#"{{"ok":false,"error":"{}"}}"#, json_escape(&error)),
        );
    }
    ctrl.midi().start_learn(action);
    ("200 OK", "application/json", r#"{"ok":true}"#.into())
}

/// Drop a pending learn without binding anything.
async fn post_midi_learn_cancel(ctrl: &Arc<Controller>) -> (&'static str, &'static str, String) {
    ctrl.midi().cancel_learn();
    ("200 OK", "application/json", r#"{"ok":true}"#.into())
}

/// Poll during learn: commit a freshly-captured binding (through the same
/// guarded save path the settings form uses) and return the runtime state
/// the dashboard renders (device availability, names, and what is learning).
async fn post_midi_poll(
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) -> (&'static str, &'static str, String) {
    let mut refused = None;
    if let Some((action, signature)) = ctrl.midi().take_captured_for(&config::ACTIONS) {
        let _wl = settings_write_guard();
        let mut new_settings = settings.borrow().clone();
        // The pad an integration starts from: taking it for the delay would
        // leave that integration deaf without a word.
        let owner =
            crate::integrations::model::shortcut_owner(&new_settings.integrations, "", &signature);
        if let Some(name) = owner {
            refused = Some(format!(
                "That pad already starts the integration \"{name}\". Press another, or change it there."
            ));
        } else {
            new_settings.midi.set(&action, &signature);
            if new_settings.save(cfg_path).is_ok() {
                ctrl.midi().update_from_settings(&new_settings);
                let _ = settings.send(new_settings);
            }
        }
    }
    (
        "200 OK",
        "application/json",
        ctrl.midi().to_json(refused.as_deref()),
    )
}

/// Write the current delay state (armed / target, and the "last manually
/// armed" preference) back to the config file. Called by every route that
/// moves it, and by the runtime on behalf of the hotkey / MIDI paths, which
/// run outside the web layer entirely.
pub(crate) fn persist_delay_state(
    ctrl: &Controller,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) {
    let _wl = settings_write_guard();
    let mut ns = settings.borrow().clone();
    let armed = ctrl.armed_delay_ms();
    let target = ctrl.target_delay_ms();
    // A disarm (0) is not a delay used: the last one stays.
    let last = if armed > 0 { armed } else { ns.last_delay_ms };
    if (ns.armed_delay_ms, ns.target_delay_ms, ns.last_delay_ms) != (armed, target, last) {
        ns.armed_delay_ms = armed;
        ns.target_delay_ms = target;
        ns.last_delay_ms = last;
        let _ = ns.save(cfg_path);
        let _ = settings.send(ns);
    }
}

// ---- Profiles ----

fn profiles_json(settings: &Arc<watch::Sender<Settings>>) -> String {
    let s = settings.borrow();
    let mut out = String::from("[");
    for (i, p) in s.profiles.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            r#"{{"name":"{}","delay_ms":{}}}"#,
            json_escape(&p.name),
            p.delay_ms
        ));
    }
    out.push(']');
    out
}

async fn post_profile_add(
    body: &str,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) -> (&'static str, &'static str, String) {
    let form = config::parse_form(body);
    let name = form.get("name").cloned().unwrap_or_default();
    if name.trim().is_empty() {
        return (
            "400 Bad Request",
            "application/json",
            r#"{"ok":false,"error":"name required"}"#.into(),
        );
    }
    // A missing or mistyped delay used to save a 0 s profile that arms
    // nothing; past the hour, one no way of arming accepts.
    let Some(delay_ms) = form
        .get("delay_ms")
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|ms| (1..=config::MAX_DELAY_MS).contains(ms))
    else {
        return (
            "400 Bad Request",
            "application/json",
            r#"{"ok":false,"error":"Set a delay between 1 second and 1 hour."}"#.into(),
        );
    };
    // `was`: the profile being edited, which keeps its place in the list
    // under its new name.
    let was = form.get("was").map(|w| w.trim()).filter(|w| !w.is_empty());
    let _wl = settings_write_guard();
    let mut ns = settings.borrow().clone();
    if was.is_some_and(|w| w != name) && ns.profiles.iter().any(|p| p.name == name) {
        return (
            "409 Conflict",
            "application/json",
            r#"{"ok":false,"error":"Another profile already has that name."}"#.into(),
        );
    }
    let key = was.unwrap_or(&name).to_string();
    // Replace the one edited (or the one by that name), else append.
    if let Some(p) = ns.profiles.iter_mut().find(|p| p.name == key) {
        p.name = name;
        p.delay_ms = delay_ms;
    } else {
        ns.profiles.push(config::DelayProfile { name, delay_ms });
    }
    if let Err(answer) = save_settings(ns, settings, cfg_path) {
        return answer;
    }
    ("200 OK", "application/json", profiles_json(settings))
}

async fn post_profile_del(
    body: &str,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) -> (&'static str, &'static str, String) {
    let form = config::parse_form(body);
    let name = form.get("name").cloned().unwrap_or_default();
    let _wl = settings_write_guard();
    let mut ns = settings.borrow().clone();
    ns.profiles.retain(|p| p.name != name);
    if let Err(answer) = save_settings(ns, settings, cfg_path) {
        return answer;
    }
    ("200 OK", "application/json", profiles_json(settings))
}

// ---- Logs viewer ----

/// The log, and when (Unix ms) the clock of its `[+s]` stamps started, so
/// the dashboard can show each line's time of day.
fn logs_json(ctrl: &Controller) -> String {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let started_ms = now_ms.saturating_sub(crate::controller::process_now_ms());
    let q = ctrl.logs.lock();
    let mut out = String::from(r#"{"lines":["#);
    for (i, line) in q.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('"');
        out.push_str(&json_escape(line));
        out.push('"');
    }
    out.push_str(&format!(r#"],"started_ms":{started_ms}}}"#));
    out
}

async fn test_egress(
    settings: &Arc<watch::Sender<Settings>>,
) -> (&'static str, &'static str, String) {
    let url_str = match settings.borrow().egress_url() {
        Some(u) => u,
        None => {
            return (
                "200 OK",
                "application/json",
                r#"{"ok":false,"error":"set platform + stream key first"}"#.into(),
            );
        }
    };
    let parsed = match EgressUrl::parse(&url_str) {
        Ok(p) => p,
        Err(e) => {
            return (
                "200 OK",
                "application/json",
                format!(
                    r#"{{"ok":false,"error":"{}"}}"#,
                    json_escape(&e.to_string())
                ),
            )
        }
    };
    // DNS + TCP connect with 3 s timeout. We deliberately don't run the
    // full RTMP handshake - that would burn a "slot" on the platform.
    let connect = async {
        let _addrs: Vec<_> = (parsed.host.as_str(), parsed.port)
            .to_socket_addrs()
            .map(|i| i.collect())
            .unwrap_or_default();
        TcpStream::connect((parsed.host.as_str(), parsed.port)).await
    };
    let res = tokio::time::timeout(Duration::from_secs(3), connect).await;
    let payload = match res {
        Ok(Ok(_)) => format!(
            r#"{{"ok":true,"message":"reached {}:{}"}}"#,
            parsed.host, parsed.port
        ),
        Ok(Err(e)) => format!(
            r#"{{"ok":false,"error":"{}"}}"#,
            json_escape(&e.to_string())
        ),
        Err(_) => r#"{"ok":false,"error":"timed out after 3s"}"#.into(),
    };
    ("200 OK", "application/json", payload)
}

// ---- Helpers ----

// ----------------------------------------------------------------------
// Destinations CRUD
// ----------------------------------------------------------------------
//
// POST /destinations with form fields:
//   id (optional)  - if present and matches existing, edit; else create new
//   name           - display label
//   enabled        - "on"/"off"
//   platform       - slug
//   stream_key     - empty string leaves existing untouched (security)
//   custom_egress_url
//
// POST /destinations/delete with `id=<id>` to remove.

async fn post_destination_upsert(
    body: &str,
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) -> (&'static str, &'static str, String) {
    let form = config::parse_form(body);
    let id = form.get("id").cloned().unwrap_or_else(generate_dest_id);
    let name = form.get("name").cloned().unwrap_or_default();
    let enabled = matches!(
        form.get("enabled").map(String::as_str),
        Some("on" | "true" | "1")
    );
    let platform = form
        .get("platform")
        .cloned()
        .unwrap_or_else(|| "twitch".into());
    let stream_key = form.get("stream_key").cloned().unwrap_or_default();
    let custom = form.get("custom_egress_url").cloned().unwrap_or_default();
    let twitch_ingest =
        config::current_twitch_ingest(form.get("twitch_ingest").map_or("", String::as_str))
            .to_string();
    let youtube_ingest = form.get("youtube_ingest").cloned().unwrap_or_default();
    let vod_audio = matches!(
        form.get("vod_audio").map(String::as_str),
        Some("on" | "true" | "1")
    );
    // Present only when a caller explicitly sends it (the dedicated EB-inject
    // flow does; the dashboard's save/toggle deliberately don't). `None` means
    // "leave it alone" on an edit, so a plain save or enable/disable toggle
    // can't silently blank this Twitch EB-inject flag; a fresh insert falls
    // back to false.
    let vod_audio_inject_eb = form
        .get("vod_audio_inject_eb")
        .map(|v| matches!(v.as_str(), "on" | "true" | "1"));
    let stream_format =
        normalize_stream_format(&platform, form.get("stream_format").map(String::as_str));
    let audio_track = normalize_audio_track(form.get("audio_track").map(String::as_str));

    if name.trim().is_empty() {
        return (
            "400 Bad Request",
            "application/json",
            r#"{"ok":false,"error":"name required"}"#.into(),
        );
    }

    let _wl = settings_write_guard();
    let mut ns = settings.borrow().clone();
    if let Some(existing) = ns.destinations.iter_mut().find(|d| d.id == id) {
        existing.name = name;
        existing.enabled = enabled;
        existing.move_to(platform, custom, stream_key);
        existing.twitch_ingest = twitch_ingest;
        existing.youtube_ingest = youtube_ingest;
        existing.vod_audio = vod_audio;
        if let Some(v) = vod_audio_inject_eb {
            existing.vod_audio_inject_eb = v;
        }
        existing.stream_format = stream_format;
        existing.audio_track = audio_track;
    } else {
        ns.destinations.push(config::Destination {
            id,
            name,
            enabled,
            platform,
            stream_key,
            custom_egress_url: custom,
            twitch_ingest,
            youtube_ingest,
            vod_audio,
            vod_audio_inject_eb: vod_audio_inject_eb.unwrap_or(false),
            stream_format,
            audio_track,
            key_platform: String::new(),
        });
    }

    // Validate the new full state - return all errors so the UI can show
    // "destination 'Backup' is missing a stream key" specifically.
    let errs = ns.validate();
    if !errs.is_empty() {
        return (
            "400 Bad Request",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"{}"}}"#,
                json_escape(&errs.join("; "))
            ),
        );
    }
    if has_streamable_dest(&ns) {
        ns.configured = true;
    }
    if let Err(e) = ns.save(cfg_path) {
        return (
            "500 Internal Server Error",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"{}"}}"#,
                json_escape(&e.to_string())
            ),
        );
    }
    reconcile_obs_vod_files(&ns, ctrl);
    send_settings(ns, ctrl, settings);
    ("200 OK", "application/json", r#"{"ok":true}"#.into())
}

/// Hand the app its new settings. A destination with another key now lets
/// go of the Twitch session its old key opened: it would keep sending there.
/// After the settings are in, so no new session is asked for with the old key.
fn send_settings(new: Settings, ctrl: &Controller, settings: &watch::Sender<Settings>) {
    let old = settings.send_replace(new);
    for before in &old.destinations {
        let has_new_key = settings
            .borrow()
            .destinations
            .iter()
            .any(|d| d.id == before.id && d.stream_key != before.stream_key);
        if has_new_key {
            ctrl.destination_state(&before.id)
                .invalidate_session_override();
        }
    }
}

/// Turn the Streamlabs connection on or off and save it. The `streamlabs`
/// task follows the setting; the answer is its status as it stands.
fn set_streamlabs_connect(
    on: bool,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) -> (&'static str, &'static str, String) {
    let _wl = settings_write_guard();
    let mut ns = settings.borrow().clone();
    // Connect points Streamlabs here at once, and is turned away while
    // another open copy (another channel) streams through it.
    if on {
        if let Err(e) = crate::streamlabs::claim(ns.web_port) {
            return (
                "409 Conflict",
                "application/json",
                format!(r#"{{"ok":false,"error":"{}"}}"#, json_escape(&e)),
            );
        }
    }
    ns.streamlabs_connect = on;
    if let Err(e) = ns.save(cfg_path) {
        return (
            "500 Internal Server Error",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"{}"}}"#,
                json_escape(&e.to_string())
            ),
        );
    }
    let _ = settings.send(ns);
    (
        "200 OK",
        "application/json",
        crate::streamlabs::status_json(on, settings.borrow().web_port),
    )
}

/// Fill the Twitch destination's key from Streamlabs, which fetches it from
/// Twitch with the account it is signed in with. Nothing to copy or paste.
async fn import_streamlabs_twitch_key(
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) -> (&'static str, &'static str, String) {
    match crate::streamlabs::twitch_stream_key().await {
        Ok(key) => match save_twitch_key(ctrl, settings, cfg_path, key, "Streamlabs") {
            Ok(import) => (
                "200 OK",
                "application/json",
                key_import_json(&import, "", false),
            ),
            Err(e) => error_answer("500 Internal Server Error", &e),
        },
        Err(e) => error_answer("409 Conflict", &e),
    }
}

/// Start the one-time Twitch login that reads the stream key.
async fn start_twitch_key_login(
    settings: &Arc<watch::Sender<Settings>>,
) -> (&'static str, &'static str, String) {
    let client_id =
        crate::integrations::twitch::effective_client_id(&settings.borrow().twitch_client_id);
    let started = tokio::task::spawn_blocking(move || crate::twitch_key::start(&client_id))
        .await
        .unwrap_or_else(|_| Err("InstantClone couldn't ask Twitch.".into()));
    match started {
        Ok(code) => (
            "200 OK",
            "application/json",
            format!(
                r#"{{"ok":true,"user_code":"{}","uri":"{}","expires_in":{}}}"#,
                json_escape(&code.user_code),
                json_escape(&code.uri),
                code.expires_in
            ),
        ),
        Err(e) => error_answer("409 Conflict", &e),
    }
}

/// Whether the streamer approved on Twitch yet; on approval the key goes
/// straight into the Twitch destination, never through the page.
async fn check_twitch_key_login(
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) -> (&'static str, &'static str, String) {
    use crate::twitch_key::Check;
    let checked = tokio::task::spawn_blocking(crate::twitch_key::check)
        .await
        .unwrap_or_else(|_| Check::Ended("InstantClone couldn't ask Twitch.".into()));
    match checked {
        Check::Waiting => (
            "200 OK",
            "application/json",
            r#"{"ok":true,"state":"waiting"}"#.to_string(),
        ),
        Check::Ended(why) => error_answer("409 Conflict", &why),
        Check::Done { key, signed_in } => {
            // The same approval connects Twitch in Integrations, unless an
            // account is connected there already: then it goes back.
            let kept = ctrl.integrations().is_some_and(|i| {
                i.twitch
                    .adopt_main(&signed_in.client_id, &signed_in.tokens, &signed_in.who)
            });
            let login = signed_in.who.login.clone();
            if kept {
                ctrl.log(format!("[Twitch] {login} connected for Integrations too"));
            } else {
                tokio::task::spawn_blocking(move || signed_in.revoke());
            }
            match save_twitch_key(ctrl, settings, cfg_path, key, "Twitch") {
                Ok(import) => (
                    "200 OK",
                    "application/json",
                    key_import_json(&import, &login, kept),
                ),
                Err(e) => error_answer("500 Internal Server Error", &e),
            }
        }
    }
}

/// Save changed settings, then put them to use. Settings that can't be
/// written stay as they were: a password that only held until the next
/// restart would leave the dashboard open without a word.
fn save_settings(
    ns: Settings,
    settings: &watch::Sender<Settings>,
    cfg_path: &Path,
) -> Result<(), (&'static str, &'static str, String)> {
    ns.save(cfg_path).map_err(|why| {
        let why = format!("Your settings couldn't be saved: {why}");
        error_answer("500 Internal Server Error", &why)
    })?;
    let _ = settings.send(ns);
    Ok(())
}

fn error_answer(status: &'static str, why: &str) -> (&'static str, &'static str, String) {
    (
        status,
        "application/json",
        format!(r#"{{"ok":false,"error":"{}"}}"#, json_escape(why)),
    )
}

/// `integrations`: the login that read the key stays, for Integrations.
fn key_import_json(import: &KeyImport, login: &str, integrations: bool) -> String {
    format!(
        r#"{{"ok":true,"state":"done","destination":"{}","outcome":"{}","enabled":{},"login":"{}","integrations":{}}}"#,
        json_escape(&import.name),
        import.outcome,
        import.enabled,
        json_escape(login),
        integrations
    )
}

/// Put a Twitch key fetched from `from` (Streamlabs, Twitch) into the Twitch
/// destination and save. The key itself is never logged or sent back.
fn save_twitch_key(
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
    key: String,
    from: &str,
) -> Result<KeyImport, String> {
    let _wl = settings_write_guard();
    let mut ns = settings.borrow().clone();
    let import = put_twitch_key(&mut ns, key);
    if import.outcome == "unchanged" {
        return Ok(import);
    }
    if has_streamable_dest(&ns) {
        ns.configured = true;
    }
    ns.save(cfg_path).map_err(|e| e.to_string())?;
    reconcile_obs_vod_files(&ns, ctrl);
    send_settings(ns, ctrl, settings);
    ctrl.log(format!(
        "[{from}] Twitch key {} destination '{}'",
        if import.outcome == "added" {
            "put in a new"
        } else {
            "imported into"
        },
        import.name
    ));
    Ok(import)
}

/// What importing the Twitch key did, for the dashboard to say.
#[derive(Debug, PartialEq)]
struct KeyImport {
    /// The Twitch destination that has the key now.
    name: String,
    /// `added` (a new destination), `updated` or `unchanged` (it had it).
    outcome: &'static str,
    /// Whether that destination is switched on.
    enabled: bool,
}

/// The first Twitch destination takes `key`; with none, a new one named
/// "Twitch" is added, switched on.
fn put_twitch_key(s: &mut Settings, key: String) -> KeyImport {
    if let Some(twitch) = s.destinations.iter_mut().find(|d| d.platform == "twitch") {
        let outcome = if twitch.stream_key == key {
            "unchanged"
        } else {
            "updated"
        };
        twitch.stream_key = key;
        return KeyImport {
            name: twitch.name.clone(),
            outcome,
            enabled: twitch.enabled,
        };
    }
    s.destinations.push(config::Destination {
        id: generate_dest_id(),
        name: "Twitch".into(),
        enabled: true,
        platform: "twitch".into(),
        stream_key: key,
        custom_egress_url: String::new(),
        twitch_ingest: String::new(),
        youtube_ingest: String::new(),
        vod_audio: false,
        vod_audio_inject_eb: false,
        stream_format: normalize_stream_format("twitch", None),
        audio_track: normalize_audio_track(None),
        key_platform: String::new(),
    });
    KeyImport {
        name: "Twitch".into(),
        outcome: "added",
        enabled: true,
    }
}

/// Reconcile OBS's external files (user.ini) against the current
/// destinations. Idempotent. A failed write does NOT abort the
/// upstream destination save - we still want the user's config to
/// land - but we log it to the dashboard event log so the user sees
/// why their toggle didn't take effect. The expected failure mode is
/// OBS holding the files open: PermissionDenied, recoverable by
/// closing OBS and toggling once more.
///
/// Also runs a best-effort cleanup pass that strips any stale
/// `multitrack_video_configuration_url` injection from the active
/// profile's service.json. v0.1.0..0.1.2 wrote that on every
/// `vod_audio_inject_eb` toggle, but we now know OBS's `rtmp_custom`
/// plugin discards the key on load (see `obs_register.rs` comment
/// block), so the injection was always dead code. The cleanup means
/// upgraders end up with a clean file.
fn reconcile_obs_vod_files(s: &Settings, ctrl: &Arc<Controller>) {
    let any_vod = s
        .destinations
        .iter()
        .any(|d| d.enabled && d.platform == "twitch" && d.vod_audio);
    // user.ini flag tracks "any VOD-audio destination wants it".
    if let Err(e) = crate::obs_register::set_vod_audio_flag(any_vod) {
        ctrl.log(format!(
            "vod-audio: couldn't write OBS user config ({}). \
             Close OBS, then toggle the destination off and back on to retry.",
            e
        ));
    }
    // One-time cleanup of legacy v0.1.0..0.1.2 service.json injection.
    // Phase C now uses the --config-url CLI flag via the
    // /obs/launch-with-eb button instead of file injection, since OBS's
    // rtmp_custom plugin discards unknown settings keys at load time.
    if let Err(e) = crate::obs_register::revert_vod_eb(s.web_port) {
        ctrl.log(format!(
            "vod-eb cleanup: couldn't strip legacy injection from \
             service.json ({}). Harmless - the injection never reached \
             OBS anyway.",
            e
        ));
    }
}

/// Flip a single destination's `enabled` flag and nothing else. The dock's
/// quick-toggle strip calls this instead of `/destinations` because the full
/// upsert rebuilds the destination from its form and would blank the fields
/// the dock doesn't send (stream key, custom URL, VOD-audio, etc.).
async fn post_destination_toggle(
    body: &str,
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) -> (&'static str, &'static str, String) {
    let form = config::parse_form(body);
    let id = form.get("id").cloned().unwrap_or_default();
    let enabled = matches!(
        form.get("enabled").map(String::as_str),
        Some("on" | "true" | "1")
    );

    let _wl = settings_write_guard();
    let mut ns = settings.borrow().clone();
    let Some(dest) = ns.destinations.iter_mut().find(|d| d.id == id) else {
        return (
            "404 Not Found",
            "application/json",
            r#"{"ok":false,"error":"no such destination"}"#.into(),
        );
    };
    dest.enabled = enabled;
    // Switching on a half-filled destination would stream nothing and, once
    // on, fail every later save. Say what's missing instead.
    if enabled {
        let errors = ns.validate();
        if !errors.is_empty() {
            return (
                "400 Bad Request",
                "application/json",
                format!(
                    r#"{{"ok":false,"error":"{}"}}"#,
                    json_escape(&errors.join("; "))
                ),
            );
        }
    }

    // `configured` is a first-run setup latch, not a live "has an active
    // destination" flag. Toggling your last destination off must not bounce
    // you back into the wizard - only an explicit full reset clears it. So
    // this only ever raises the latch, never lowers it.
    if has_streamable_dest(&ns) {
        ns.configured = true;
    }
    if let Err(e) = ns.save(cfg_path) {
        return (
            "500 Internal Server Error",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"{}"}}"#,
                json_escape(&e.to_string())
            ),
        );
    }
    reconcile_obs_vod_files(&ns, ctrl);
    let _ = settings.send(ns);
    ("200 OK", "application/json", r#"{"ok":true}"#.into())
}

async fn post_destination_delete(
    body: &str,
    ctrl: &Arc<Controller>,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) -> (&'static str, &'static str, String) {
    let form = config::parse_form(body);
    let id = form.get("id").cloned().unwrap_or_default();
    let _wl = settings_write_guard();
    let mut ns = settings.borrow().clone();
    let before = ns.destinations.len();
    ns.destinations.retain(|d| d.id != id);
    if ns.destinations.len() == before {
        return (
            "404 Not Found",
            "application/json",
            r#"{"ok":false,"error":"no such destination"}"#.into(),
        );
    }
    // Deleting the last destination leaves `configured` alone: setup was
    // already completed once, so we keep the user on the dashboard (empty
    // Destinations tab) rather than reopening the first-run wizard. Only an
    // explicit `scope=all` reset returns them to the wizard.
    if let Err(e) = ns.save(cfg_path) {
        return (
            "500 Internal Server Error",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"{}"}}"#,
                json_escape(&e.to_string())
            ),
        );
    }
    reconcile_obs_vod_files(&ns, ctrl);
    let _ = settings.send(ns);
    ("200 OK", "application/json", r#"{"ok":true}"#.into())
}

/// "Retry now" on a destination's card: skip the rest of its backoff wait.
fn post_destination_retry(body: &str, ctrl: &Controller) -> (&'static str, &'static str, String) {
    let form = config::parse_form(body);
    let id = form.get("id").map(String::as_str).unwrap_or_default();
    if ctrl.retry_destination_now(id) {
        ("200 OK", "application/json", r#"{"ok":true}"#.into())
    } else {
        conflict("It isn't waiting to retry: it's connecting, live, or not set up.")
    }
}

/// Restrict a dock slot id to a filesystem/config-safe charset so it can
/// key a `dock.<id>=` line without needing escaping. Returns the trimmed
/// id or None if it is empty, too long, or has a disallowed character.
fn sanitize_dock_id(id: &str) -> Option<String> {
    let id = id.trim();
    if id.is_empty() || id.len() > 40 {
        return None;
    }
    if id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        Some(id.to_string())
    } else {
        None
    }
}

/// JSON array of the saved dock slot ids, so the editor can show which docks
/// exist and offer to copy their URLs.
fn dock_list_json(settings: &Arc<watch::Sender<Settings>>) -> (&'static str, &'static str, String) {
    let s = settings.borrow();
    let mut out = String::from("[");
    for (i, id) in s.docks.keys().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('"');
        out.push_str(&json_escape(id));
        out.push('"');
    }
    out.push(']');
    ("200 OK", "application/json", out)
}

fn dock_layout_get(
    id: &str,
    settings: &Arc<watch::Sender<Settings>>,
) -> (&'static str, &'static str, String) {
    let Some(id) = sanitize_dock_id(id) else {
        return (
            "400 Bad Request",
            "application/json",
            r#"{"ok":false,"error":"bad dock id"}"#.into(),
        );
    };
    // Return the opaque layout blob verbatim, or JSON null so the dock
    // falls back to its built-in default preset.
    match settings.borrow().docks.get(&id) {
        Some(layout) => ("200 OK", "application/json", layout.clone()),
        None => ("200 OK", "application/json", "null".into()),
    }
}

async fn dock_layout_save(
    id: &str,
    body: &str,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) -> (&'static str, &'static str, String) {
    let Some(id) = sanitize_dock_id(id) else {
        return (
            "400 Bad Request",
            "application/json",
            r#"{"ok":false,"error":"bad dock id"}"#.into(),
        );
    };
    let body = body.trim();
    if body.len() > config::MAX_DOCK_LAYOUT_LEN {
        return (
            "413 Payload Too Large",
            "application/json",
            r#"{"ok":false,"error":"layout too large"}"#.into(),
        );
    }
    // The blob lives on one line of the key=value config file, so a
    // newline would corrupt the next parse. Compact JSON never has one.
    if body.contains('\n') || body.contains('\r') {
        return (
            "400 Bad Request",
            "application/json",
            r#"{"ok":false,"error":"layout must be single-line json"}"#.into(),
        );
    }
    let _wl = settings_write_guard();
    let mut ns = settings.borrow().clone();
    if body.is_empty() {
        ns.docks.remove(&id); // empty body resets the slot to default
    } else {
        if !ns.docks.contains_key(&id) && ns.docks.len() >= config::MAX_DOCKS {
            return (
                "400 Bad Request",
                "application/json",
                r#"{"ok":false,"error":"too many saved docks"}"#.into(),
            );
        }
        ns.docks.insert(id, body.to_string());
    }
    if let Err(e) = ns.save(cfg_path) {
        return (
            "500 Internal Server Error",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"{}"}}"#,
                json_escape(&e.to_string())
            ),
        );
    }
    let _ = settings.send(ns);
    ("200 OK", "application/json", r#"{"ok":true}"#.into())
}

/// The settings the OBS dock may change, through `POST /dock/settings`:
/// on/off switches that steer the stream the dock already controls. Nothing
/// here touches a port, a file, a key, a destination or the password, so the
/// dock token can hold this without reaching `POST /config` (Admin).
const DOCK_SETTABLE_KEYS: &[&str] = &[
    "auto_arm_on_connect",
    "auto_activate_when_ready",
    "tracing_enabled",
    "crash_protection.enabled",
];

/// The dock's switches, plus whether a password is set (the dock then knows
/// a link it copies needs the access token) and the language picked (the
/// dock loads again in a new one).
fn dock_settings_json(settings: &Arc<watch::Sender<Settings>>) -> String {
    let s = settings.borrow();
    format!(
        r#"{{"auto_arm_on_connect":{},"auto_activate_when_ready":{},"tracing_enabled":{},"crash_protection.enabled":{},"auth_enabled":{},"ui_language":{}}}"#,
        s.auto_arm_on_connect,
        s.auto_activate_when_ready,
        s.tracing_enabled,
        s.crash_protection.enabled,
        !s.dashboard_password_hash.is_empty(),
        config::json_str(&s.ui_language),
    )
}

/// Flip dock switches (`DOCK_SETTABLE_KEYS`, values true/false). Any other
/// key or value refuses the whole request, so a dock link can never be
/// stretched into a settings write, not even partly.
fn post_dock_settings(
    body: &str,
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) -> (&'static str, &'static str, String) {
    let refuse = |msg: String| {
        (
            "400 Bad Request",
            "application/json",
            format!(r#"{{"ok":false,"error":"{}"}}"#, json_escape(&msg)),
        )
    };
    let form = config::parse_form(body);
    if form.is_empty() {
        return refuse("nothing to change".into());
    }
    let mut changes = Vec::with_capacity(form.len());
    for (k, v) in form.iter() {
        if !DOCK_SETTABLE_KEYS.contains(&k.as_str()) {
            return refuse(format!("the dock can't change {k}"));
        }
        let on = match v.as_str() {
            "true" | "on" | "1" => true,
            "false" | "off" | "0" => false,
            _ => return refuse(format!("{k} takes true or false")),
        };
        changes.push((k.as_str(), on));
    }
    let _wl = settings_write_guard();
    let mut ns = settings.borrow().clone();
    for (k, on) in changes {
        apply_field_str(&mut ns, k, if on { "true" } else { "false" });
    }
    if let Err(e) = ns.save(cfg_path) {
        return (
            "500 Internal Server Error",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"save failed: {}"}}"#,
                json_escape(&e.to_string())
            ),
        );
    }
    // Same as POST /config: the trace switch takes effect this instant.
    crate::trace::set_enabled(ns.tracing_enabled);
    let _ = settings.send(ns);
    ("200 OK", "application/json", dock_settings_json(settings))
}

/// Live per-destination snapshot: id, name, status, bitrate, frames, etc.
/// Joins settings (the user's configured list) with the controller's
/// runtime stats (only present for destinations that were spawned).
///
/// `include_secrets` is the caller's admin flag. A custom URL can carry the
/// stream key in its path (rtmp://host/app/SECRET), so only a full dashboard
/// session (whose edit form needs it) gets it raw; a dock-token caller gets it
/// blank plus `custom_egress_url_set`, the same rule `GET /config` applies.
fn destinations_json(
    ctrl: &Controller,
    settings: &Arc<watch::Sender<Settings>>,
    include_secrets: bool,
) -> String {
    let s = settings.borrow();
    let snap = ctrl.destination_snapshot();
    let stats_for = |id: &str| {
        snap.iter()
            .find(|t| t.0 == id)
            .cloned()
            .unwrap_or_else(|| (id.into(), false, 0, 0, 0, 0, 0, 0))
    };
    let readouts = video_readouts(ctrl);
    let chats = crate::integrations::chats::Config::parse(&s.chats);
    // The chat each card names: a Kick or YouTube channel, or how many
    // channels a Restream or custom server reaches.
    let chat_of = |platform: &str| match platform {
        "kick" => chats.kick.clone(),
        "youtube" => chats.youtube.clone(),
        "restream" | "custom" if !chats.via.is_empty() => chats.via.len().to_string(),
        _ => String::new(),
    };
    let mut out = String::from("[");
    for (i, d) in s.destinations.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let url = d.egress_url().unwrap_or_default();
        let (_id, alive, _seq, kbps, tags, bytes, cuts, reconnects) = stats_for(&d.id);
        // Vertical destinations report whether their canvas is resolved
        // yet (Twitch Dual Format live + a portrait track detected). The
        // dashboard turns this into a green "Vertical" badge vs an amber
        // "waiting for Dual Format" hint.
        let v = dest_video(ctrl, d, &readouts);
        let custom_url_shown = if include_secrets {
            d.custom_egress_url.as_str()
        } else {
            ""
        };
        out.push_str(&format!(
            r#"{{"id":{id},"name":{n},"enabled":{en},"platform":{p},"custom_egress_url":{cu},"custom_egress_url_set":{cus},"twitch_ingest":{ti},"youtube_ingest":{yi},"vod_audio":{va},"vod_audio_inject_eb":{vie},"stream_format":{sf},"audio_track":{at},"vertical_ready":{vr},"vertical_canvas_present":{vcp},"video_res":{vres},"video_codec":{vcod},"stream_key_set":{ks},"key_platform":{kp},"url_redacted":{ur},"alive":{al},"bitrate_kbps":{br},"tags_sent":{ts},"bytes_sent":{bs},"cuts":{ct},"reconnects":{rc},"failure":{fl},"chat":{chat}}}"#,
            id = json_escape_quoted(&d.id),
            n  = json_escape_quoted(&d.name),
            en = d.enabled,
            p  = json_escape_quoted(&d.platform),
            cu = json_escape_quoted(custom_url_shown),
            cus = !d.custom_egress_url.is_empty(),
            ti = json_escape_quoted(&d.twitch_ingest),
            yi = json_escape_quoted(&d.youtube_ingest),
            va = d.vod_audio,
            vie = d.vod_audio_inject_eb,
            sf = json_escape_quoted(&d.stream_format),
            at = json_escape_quoted(&d.audio_track),
            vr = v.vertical_ready,
            vcp = v.vertical_canvas_present,
            vres = json_escape_quoted(&v.res),
            vcod = json_escape_quoted(&v.codec),
            ks = !d.stream_key.is_empty(),
            kp = json_escape_quoted(&d.key_platform),
            ur = json_escape_quoted(&redact_url(&url)),
            al = alive,
            br = kbps,
            ts = tags,
            bs = bytes,
            ct = cuts,
            rc = reconnects,
            fl = dest_failure_json(ctrl, &d.id),
            chat = json_escape_quoted(&chat_of(&d.platform)),
        ));
    }
    out.push(']');
    out
}

/// A destination's last failed attempt for its card, or `null`. The retry
/// time is relative so a phone or a LAN browser with a wrong clock still
/// counts down right. No age: it would change the state on every SSE tick
/// for as long as the reason stays up. The detail was scrubbed of the
/// stream key when it was recorded.
fn dest_failure_json(ctrl: &Controller, id: &str) -> String {
    let Some(f) = ctrl.destination_failure(id) else {
        return "null".into();
    };
    let now = std::time::Instant::now();
    let retry_in = f.retry_at.map_or_else(
        || "null".to_string(),
        |at| at.saturating_duration_since(now).as_millis().to_string(),
    );
    format!(
        r#"{{"advice":{},"detail":{},"retries":{},"retry_in_ms":{}}}"#,
        json_escape_quoted(f.advice),
        json_escape_quoted(&f.detail),
        f.retries,
        retry_in,
    )
}

fn redact_url(url: &str) -> String {
    crate::config::elide_after_last_slash(url, 12, 4, 4)
}

fn json_escape_quoted(s: &str) -> String {
    format!(r#""{}""#, json_escape(s))
}

fn generate_dest_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("d{:x}", nanos as u64)
}

/// Normalize the destination form's `stream_format` field. Only "vertical"
/// on a non-Twitch platform is honored; everything else (absent, "horizontal",
/// a typo, or ANY value on Twitch - which gets native dual-canvas passthrough)
/// resolves to the safe horizontal default.
fn normalize_stream_format(platform: &str, raw: Option<&str>) -> String {
    if platform != "twitch" && raw == Some("vertical") {
        "vertical".to_string()
    } else {
        "horizontal".to_string()
    }
}

/// Normalize the destination form's `audio_track` field. Known routing modes
/// ("both", "1", "2") pass through; everything else (absent, "auto", a typo)
/// resolves to the "auto" default. The platform-specific meaning is applied
/// later by the egress supervisor (see main.rs), not here.
fn normalize_audio_track(raw: Option<&str>) -> String {
    match raw {
        Some("both") | Some("1") | Some("2") => raw.unwrap().to_string(),
        _ => "auto".to_string(),
    }
}

// ----------------------------------------------------------------------
// Pluggable overlays - files under settings.overlays_dir
// ----------------------------------------------------------------------

/// List overlays on disk for the Studio. Each entry carries the slug
/// (filename without extension), a display name (the overlay's `<title>`,
/// which the baker sets to the doc name), and `studio` - whether the file
/// is a Studio-authored overlay (carries an `ic-doc` comment) versus a
/// legacy hand-dropped `.html`. Studio overlays can be re-edited; legacy
/// ones are still listed and usable as browser sources. `kind` is the page
/// of the Overlay tab it is on (see `overlay_kind`).
fn list_overlays(settings: &Arc<watch::Sender<Settings>>) -> String {
    let dir = settings.borrow().overlays_dir.clone();
    let mut items: Vec<(String, String, bool, bool, bool, &'static str, String)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let fname = match e.file_name().into_string() {
                Ok(s) => s,
                Err(_) => continue,
            };
            let slug = if let Some(s) = fname.strip_suffix(".html") {
                s.to_string()
            } else if let Some(s) = fname.strip_suffix(".htm") {
                s.to_string()
            } else {
                continue;
            };
            // Files are small; reading them whole to pull the title and
            // detect the ic-doc marker is cheap and keeps the list honest.
            let content = std::fs::read_to_string(e.path()).unwrap_or_default();
            let studio = content.contains("<!--ic-doc:");
            // `autohide` gives the overlay the "Auto-hide when live" switch;
            // `stays` is that switch turned off, written by the baker.
            let autohide = hides_itself(&content);
            let stays = content.contains(" data-stays-up>");
            let name = extract_title(&content).unwrap_or_else(|| slug.clone());
            let kind = overlay_kind(&content, &slug);
            let build = overlay_build(&content).to_string();
            items.push((slug, name, studio, autohide, stays, kind, build));
        }
    }
    items.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = String::from("[");
    for (i, (slug, name, studio, autohide, stays, kind, build)) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            r#"{{"slug":{},"name":{},"studio":{},"autohide":{},"stays":{},"kind":"{}","build":"{}"}}"#,
            json_escape_quoted(slug),
            json_escape_quoted(name),
            studio,
            autohide,
            stays,
            kind,
            build
        ));
    }
    out.push(']');
    out
}

/// The page of the Overlay tab an overlay is on: "delay" (it shows the
/// delay), "alerts" (an alert design), "chat" (made by the chat overlay's
/// editor, which also marks it), "goals" (a goal's or a timer's own, on its
/// card) or "custom" (anything else). This is the one place that decides: the dashboard takes
/// it as given. A goal's or a timer's own overlay is the file its card
/// makes, `goal-<id>` or `timer-<id>`; anything else marked as one (a copy)
/// is custom. Otherwise the Studio writes the page into the file as
/// `<meta name="ic-kind">`; a file from before that is a delay overlay if
/// the Studio made it, and a hand-written one is custom.
fn overlay_kind(content: &str, slug: &str) -> &'static str {
    let studio = content.contains("<!--ic-doc:");
    if studio && (slug.starts_with("goal-") || slug.starts_with("timer-")) {
        return "goals";
    }
    const MARK: &str = r#"<meta name="ic-kind" content=""#;
    if let Some(at) = content.find(MARK) {
        let rest = &content[at + MARK.len()..];
        let known = if studio { "alerts" } else { "chat" };
        for kind in ["delay", "custom", known] {
            if rest.starts_with(kind) && rest[kind.len()..].starts_with('"') {
                return kind;
            }
        }
    }
    if studio && !content.contains(r#"<meta name="ic-kind" content="goals""#) {
        "delay"
    } else {
        "custom"
    }
}

/// Whether any widget of an overlay hides after a while: it carries
/// `data-ah-<state>="ms"`. The runtime in every Studio file also names the
/// attribute, but never with a state right after it.
fn hides_itself(content: &str) -> bool {
    content
        .split("data-ah-")
        .skip(1)
        .any(|rest| rest.starts_with(|c: char| c.is_ascii_lowercase()))
}

/// The Studio build that baked an overlay (`<meta name="ic-build">`, a
/// fingerprint of overlay-runtime.js), or empty for a file from before
/// builds were written down. Only hex digits: it goes in the list as is.
fn overlay_build(content: &str) -> &str {
    const MARK: &str = r#"<meta name="ic-build" content=""#;
    content
        .find(MARK)
        .map(|at| &content[at + MARK.len()..])
        .and_then(|rest| rest.find('"').map(|end| &rest[..end]))
        .filter(|b| b.len() <= 16 && b.bytes().all(|c| c.is_ascii_hexdigit()))
        .unwrap_or("")
}

/// Pull the text between the first `<title>` and `</title>`. Used by the
/// overlay list to show a friendly name without parsing the whole doc.
fn extract_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let s = lower.find("<title>")?;
    let start = s + "<title>".len();
    let end_rel = lower[start..].find("</title>")?;
    let title = html[start..start + end_rel].trim();
    if title.is_empty() {
        None
    } else {
        Some(crate::integrations::chats::net::html_unescape(title))
    }
}

/// Open the OS file browser highlighting `path` (or opening it, when it's a
/// directory). Backs the System tab's reveal buttons. Callers map a fixed
/// keyword to a known app path - never a client-supplied one - so this can
/// only ever surface our own files.
fn reveal_path(path: &Path) {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|d| d.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    // Open the folder that holds the target (or the folder itself). We open
    // the directory rather than `/select`-ing the file: explorer's
    // `/select,PATH` switch is unreliable to spawn (its comma syntax fights
    // both Rust's arg-escaping and cmd-style quoting, so it tends to land on
    // a default location), whereas a plain folder path - auto-quoted by
    // `arg` so spaces are safe - opens reliably.
    let dir = if abs.is_dir() {
        abs
    } else {
        abs.parent().map(|p| p.to_path_buf()).unwrap_or(abs.clone())
    };
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(&dir).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
    }
}

/// A user overlay slug: ASCII alphanumerics plus `-`/`_`, max 64 chars.
/// The served artifact is `<slug>.html` inside overlays_dir. Stricter than
/// `serve_overlay_file`'s filename check (no dots, no separators) because a
/// slug never carries an extension - the `.html` is appended here, so no
/// crafted slug can escape the overlays directory.
fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 64
        && slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Save a Studio-baked overlay. The body is the full self-contained HTML
/// the Studio produced (lean live overlay + the editable doc embedded as
/// an `ic-doc` comment). Writes `overlays_dir/<slug>.html`.
/// What a POST under `/overlays/` asks for.
#[derive(Debug, PartialEq)]
enum OverlayPost<'a> {
    MarkSeeded,
    Delete(&'a str),
    Save(&'a str),
}

/// `seeded` is the dashboard's own call and comes without a body; a save
/// always has one (the overlay's page). So an overlay the user names
/// "Seeded" is saved under that name, where it used to be dropped and still
/// answer "Saved".
fn overlay_post<'a>(rest: &'a str, body: &str) -> OverlayPost<'a> {
    match rest {
        "seeded" if body.is_empty() => OverlayPost::MarkSeeded,
        _ => match rest.strip_suffix("/delete") {
            Some(slug) => OverlayPost::Delete(slug),
            None => OverlayPost::Save(rest),
        },
    }
}

/// Saves of each overlay since the app started, by `overlay_key`. An overlay
/// open in OBS sees its own count change in the feed and reloads itself, so
/// a Studio save shows at once instead of after a manual refresh.
static OVERLAY_SAVES: std::sync::Mutex<std::collections::BTreeMap<String, u64>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// A short key for an overlay's file name: FNV-1a 32, as hex. The page works
/// out the same from its own address (overlay-runtime.js `SELF`), and the
/// public feed carries no names.
fn overlay_key(slug: &str) -> String {
    let hash = slug.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    format!("{hash:08x}")
}

fn overlay_saved(slug: &str) {
    let mut saves = OVERLAY_SAVES.lock().unwrap_or_else(|e| e.into_inner());
    *saves.entry(overlay_key(slug)).or_insert(0) += 1;
}

/// How often one overlay was saved since the app started.
fn overlay_saves(slug: &str) -> u64 {
    let saves = OVERLAY_SAVES.lock().unwrap_or_else(|e| e.into_inner());
    saves.get(&overlay_key(slug)).copied().unwrap_or(0)
}

/// The save counts as a JSON object, for the overlay feed.
fn overlay_saves_json() -> String {
    let saves = OVERLAY_SAVES.lock().unwrap_or_else(|e| e.into_inner());
    let fields: Vec<String> = saves.iter().map(|(k, n)| format!(r#""{k}":{n}"#)).collect();
    format!("{{{}}}", fields.join(","))
}

fn overlay_save(
    slug: &str,
    body: &str,
    settings: &Arc<watch::Sender<Settings>>,
) -> (&'static str, &'static str, String) {
    if !valid_slug(slug) {
        return (
            "400 Bad Request",
            "application/json",
            r#"{"ok":false,"error":"invalid overlay name - use letters, numbers, - or _ (max 64)"}"#
                .into(),
        );
    }
    // Nothing to show is no overlay. (A dashboard from before the reset
    // call went away still sends /overlays/reset with no body.)
    if body.trim().is_empty() {
        return (
            "400 Bad Request",
            "application/json",
            r#"{"ok":false,"error":"an overlay needs its HTML"}"#.into(),
        );
    }
    let dir = settings.borrow().overlays_dir.clone();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return (
            "500 Internal Server Error",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"{}"}}"#,
                e.to_string().replace('"', "'")
            ),
        );
    }
    let path = dir.join(format!("{slug}.html"));
    match std::fs::write(&path, body.as_bytes()) {
        Ok(()) => {
            overlay_saved(slug);
            (
                "200 OK",
                "application/json",
                format!(
                    r#"{{"ok":true,"slug":"{}","url":"/overlay/{}.html"}}"#,
                    slug, slug
                ),
            )
        }
        Err(e) => (
            "500 Internal Server Error",
            "application/json",
            format!(
                r#"{{"ok":false,"error":"{}"}}"#,
                e.to_string().replace('"', "'")
            ),
        ),
    }
}

/// Delete a Studio overlay and its per-overlay assets directory.
fn overlay_delete(
    slug: &str,
    settings: &Arc<watch::Sender<Settings>>,
) -> (&'static str, &'static str, String) {
    if !valid_slug(slug) {
        return (
            "400 Bad Request",
            "application/json",
            r#"{"ok":false,"error":"invalid overlay name"}"#.into(),
        );
    }
    let dir = settings.borrow().overlays_dir.clone();
    // Removing a non-existent file is not an error worth surfacing - the end
    // state (overlay gone) is what the caller wants. A file that stays (in
    // use, read-only) is: the dashboard would otherwise say "Deleted".
    match std::fs::remove_file(dir.join(format!("{slug}.html"))) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            return (
                "500 Internal Server Error",
                "application/json",
                format!(
                    r#"{{"ok":false,"error":"{}"}}"#,
                    json_escape(&e.to_string())
                ),
            );
        }
        _ => {}
    }
    let _ = std::fs::remove_dir_all(dir.join(slug));
    ("200 OK", "application/json", r#"{"ok":true}"#.into())
}

/// Delete every overlay made in the dashboard (the Studio's carry the
/// `ic-doc` marker, the chat editor's their `ic-look`) in `dir`, plus each one's per-overlay assets directory. Hand-written legacy
/// `.html` files (no marker) are left alone - they ship with the app and aren't
/// user data the dashboard can recreate.
fn wipe_studio_overlays(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let path = e.path();
        let is_html = path
            .extension()
            .and_then(|x| x.to_str())
            .map(|x| x.eq_ignore_ascii_case("html") || x.eq_ignore_ascii_case("htm"))
            .unwrap_or(false);
        if !is_html {
            continue;
        }
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        if content.contains("<!--ic-doc:") || content.contains(r#"id="ic-look">"#) {
            let _ = std::fs::remove_file(&path);
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                let _ = std::fs::remove_dir_all(dir.join(stem));
            }
        }
    }
}

/// Mark the built-in preset overlays as seeded (the dashboard calls this once,
/// after it bakes them on first run), so deleted ones don't reappear.
fn overlays_mark_seeded(
    settings: &Arc<watch::Sender<Settings>>,
    cfg_path: &Path,
) -> (&'static str, &'static str, String) {
    let _wl = settings_write_guard();
    let mut next = settings.borrow().clone();
    if !next.overlays_seeded {
        next.overlays_seeded = true;
        if let Err(e) = next.save(cfg_path) {
            return (
                "500 Internal Server Error",
                "application/json",
                format!(
                    r#"{{"ok":false,"error":"{}"}}"#,
                    json_escape(&e.to_string())
                ),
            );
        }
        let _ = settings.send(next);
    }
    ("200 OK", "application/json", r#"{"ok":true}"#.into())
}

/// The file an `/overlay/<name>` address asks for: a hand-written
/// "My Overlay.html" is asked for as "My%20Overlay.html". A `+` stays one, as
/// in any path.
fn overlay_file_name(asked: &str) -> String {
    crate::config::url_decode(&asked.replace('+', "%2B"))
}

fn serve_overlay_file(
    name: &str,
    settings: &Arc<watch::Sender<Settings>>,
) -> (&'static str, &'static str, String) {
    // First-pass name sanity (cheap): no separators, no parent refs, no
    // Windows drive markers. Catches the common "?file=../../etc/passwd"
    // probe before we hit the filesystem.
    if name.is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
        || name.contains(':')
    {
        return (
            "400 Bad Request",
            "text/plain; charset=utf-8",
            "invalid overlay name".into(),
        );
    }
    let dir = settings.borrow().overlays_dir.clone();
    let path = dir.join(name);

    // Second-pass: canonicalize and confirm the resolved file is still
    // inside the overlays dir. Without this, a symlink inside overlays/
    // pointing at C:\Users\…\.ssh\id_rsa would be served as text. The
    // name-only check above can't catch that - the path string is clean,
    // the filesystem does the redirect.
    // Neither 404 names the folder: any web page can read this one, and the
    // folder's path has the Windows user's name in it.
    let canon_path = match path.canonicalize() {
        Ok(p) => p,
        Err(_) => {
            return (
                "404 Not Found",
                "text/plain; charset=utf-8",
                format!("overlay '{name}' not found"),
            )
        }
    };
    let canon_dir = match dir.canonicalize() {
        Ok(p) => p,
        // If the overlays dir itself can't be canonicalized, refuse
        // rather than risk serving anything: misconfigured state.
        Err(_) => {
            return (
                "500 Internal Server Error",
                "text/plain; charset=utf-8",
                "overlays_dir is misconfigured".into(),
            )
        }
    };
    if !canon_path.starts_with(&canon_dir) {
        return (
            "403 Forbidden",
            "text/plain; charset=utf-8",
            "overlay path escapes the overlays directory".into(),
        );
    }

    match std::fs::read_to_string(&canon_path) {
        Ok(content) => ("200 OK", "text/html; charset=utf-8", content),
        Err(_) => (
            "404 Not Found",
            "text/plain; charset=utf-8",
            format!("overlay '{name}' not found"),
        ),
    }
}

fn apply_field_str(s: &mut Settings, key: &str, value: &str) {
    // Wraps Settings::apply_field but is callable from outside the module.
    // Implementing here avoids exposing it on Settings.
    match key {
        "platform" => s.platform = value.into(),
        "stream_key" => s.stream_key = value.into(),
        "custom_egress_url" => s.custom_egress_url = value.into(),
        "ingest_port" => {
            if let Ok(v) = value.parse() {
                s.ingest_port = v;
            }
        }
        "ingest_bind_all" => s.ingest_bind_all = value == "on" || value == "true" || value == "1",
        "ingest_key" => s.ingest_key = value.into(),
        "web_port" => {
            if let Ok(v) = value.parse() {
                s.web_port = v;
            }
        }
        "web_bind_all" => s.web_bind_all = value == "on" || value == "true" || value == "1",
        "buffer_mb" => {
            if let Ok(v) = value.parse() {
                s.buffer_mb = v;
            }
        }
        "buffer_path" => s.buffer_path = std::path::PathBuf::from(value),
        "overlays_dir" => s.overlays_dir = std::path::PathBuf::from(value),
        "tracing_enabled" => {
            // Form encoding: checkbox sends "true"/"false" or "on"/"" -
            // treat anything non-empty-non-false as truthy.
            let on = !matches!(value, "" | "false" | "0" | "off");
            s.tracing_enabled = on;
        }
        "auto_arm_on_connect" => {
            s.auto_arm_on_connect = !matches!(value, "" | "false" | "0" | "off");
        }
        "auto_activate_when_ready" => {
            s.auto_activate_when_ready = !matches!(value, "" | "false" | "0" | "off");
        }
        "auto_arm_delay_ms" => {
            if let Ok(v) = value.parse() {
                s.auto_arm_delay_ms = v;
            }
        }
        "update_check_enabled" => {
            s.update_check_enabled = !matches!(value, "" | "false" | "0" | "off");
        }
        "update_tray_notify" => {
            s.update_tray_notify = !matches!(value, "" | "false" | "0" | "off");
        }
        "tray_color" => {
            let colors = crate::instance_lock::TRAY_COLORS.len();
            if let Some(v) = value
                .parse::<u8>()
                .ok()
                .filter(|v| usize::from(*v) < colors)
            {
                s.tray_color = v;
            }
        }
        "open_dashboard_on_launch" => {
            s.open_dashboard_on_launch = !matches!(value, "" | "false" | "0" | "off");
        }
        "ui_language" => {
            if config::UI_LANGUAGES.contains(&value) {
                s.ui_language = value.into();
            }
        }
        // hotkey.<action>=<combo> and midi.<action>=<signature>. Both
        // `set`s canonicalize and drop anything malformed, so an empty or
        // bad value simply clears the binding - which is exactly how the
        // dashboard's clear button asks for an unbind.
        k if k.starts_with("hotkey.") => {
            s.hotkeys.set(&k["hotkey.".len()..], value);
        }
        k if k.starts_with("midi.") => {
            s.midi.set(&k["midi.".len()..], value);
        }
        // crash_protection.<field>=<value>. `set` clamps and drops anything
        // malformed, same contract as the config loader.
        k if k.starts_with(crate::crash_protection::KEY_PREFIX) => {
            s.crash_protection
                .set(&k[crate::crash_protection::KEY_PREFIX.len()..], value);
        }
        k if k.starts_with(crate::delay_transition::KEY_PREFIX) => {
            s.delay_transition
                .set(&k[crate::delay_transition::KEY_PREFIX.len()..], value);
        }
        // Empty means "every device", which is also what an unknown name
        // amounts to - the listener simply finds nothing to open and the
        // dashboard says so.
        //
        // Sanitised the same way the loader and the device lister do it. The
        // dashboard only ever sends a name it got from the enumerated list,
        // so this is about the two appliers agreeing rather than about a
        // reachable bug: a name that survives one path and not the other
        // matches no device, and the user sees a pick that silently does
        // nothing until the next restart tidies it up.
        "midi_device" => s.midi_device = config::sanitize_device_name(value),
        "twitch_client_id" => s.twitch_client_id = value.trim().to_string(),
        _ => {}
    }
}

/// Split the request line into method + path, and resolve the body length.
///
/// The length is `None` when the request describes a body we cannot read
/// honestly: a `Content-Length` that is not a number, two that disagree, or a
/// `Transfer-Encoding` we do not implement. The caller answers 400 rather than
/// guessing.
///
/// Guessing was the old behaviour - `parse().unwrap_or(0)` - and it read as an
/// empty body, which is not a neutral choice here. Every POST route takes its
/// arguments from that body, and several treat "no argument" as a real
/// instruction: `POST /arm` with no `ms` is a disarm. So a request that was
/// merely malformed did not fail, it dropped the streamer's delay. Absent is
/// still `Some(0)` - a POST with no body is ordinary and must keep working.
pub(crate) fn parse_request_head(head: &str) -> (&str, &str, Option<usize>) {
    let mut lines = head.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/");
    let mut content_length: Option<usize> = None;
    let mut seen_length = false;
    let mut bad = false;
    for line in lines {
        if let Some(v) = strip_prefix_icase(line, "content-length:") {
            match v.trim().parse::<usize>() {
                // A second, disagreeing Content-Length is the classic
                // request-smuggling shape. We never proxy and always close,
                // so it cannot be smuggled past us - but there is no honest
                // reading of two lengths, so refuse rather than pick one.
                Ok(n) if !seen_length || content_length == Some(n) => {
                    content_length = Some(n);
                    seen_length = true;
                }
                _ => bad = true,
            }
        } else if let Some(v) = strip_prefix_icase(line, "transfer-encoding:") {
            // We do not implement chunked. Ignoring it would hand the route an
            // empty body and run it with no arguments; saying so is honest.
            if !v.trim().eq_ignore_ascii_case("identity") {
                bad = true;
            }
        }
    }
    if bad {
        return (method, path, None);
    }
    (method, path, Some(content_length.unwrap_or(0)))
}

/// Extract the Origin and Host headers verbatim (or empty strings).
/// Used by the CSRF guard on state-changing endpoints.
fn parse_origin_host(head: &str) -> (String, String) {
    let mut origin = String::new();
    let mut host = String::new();
    for line in head.split("\r\n") {
        if let Some(v) = strip_prefix_icase(line, "origin:") {
            origin = v.trim().to_string();
        } else if let Some(v) = strip_prefix_icase(line, "host:") {
            host = v.trim().to_string();
        }
    }
    (origin, host)
}

/// CSRF guard for POST endpoints. Returns true if the request should be
/// allowed.
///
/// Policy:
///   * GET / HEAD: always allowed (read-only).
///   * POST with NO Origin header: allowed (CLI tools like curl,
///     Stream Deck "Web Request" action, and most server-to-server
///     callers don't send Origin - we'd break legitimate use-cases by
///     rejecting these).
///   * POST WITH an Origin header: must match the Host header (i.e.
///     same-origin from the user's own dashboard). Cross-origin browser
///     POSTs (the actual CSRF surface) are blocked here - a tab on
///     evil.com `fetch('http://127.0.0.1:7799/stop', {method:'POST'})`
///     sends `Origin: https://evil.com`, which won't match Host.
///   * POST to `/hooks/<token>`: allowed from any Origin. The secret token
///     in the path is the credential, so a page that doesn't know it can't
///     run anything, and hooks exist to be called from other pages, such
///     as an overlay that OBS loads from a file (`Origin: null` or
///     `http://absolute`).
///
/// This is the cheapest defense that closes the CSRF browser surface
/// without breaking headless API users. A token-based scheme would be
/// strictly stronger but requires UI plumbing - punt unless asked.
fn allow_csrf(method: &str, path: &str, origin: &str, host: &str) -> bool {
    if !matches!(method, "POST" | "PUT" | "DELETE" | "PATCH") {
        return true;
    }
    if origin.is_empty() || (method == "POST" && path.starts_with("/hooks/")) {
        return true;
    }
    is_own_origin(origin, host)
}

/// Whether `origin` (`scheme://host[:port]`) is the address asked.
fn is_own_origin(origin: &str, host: &str) -> bool {
    let origin_host = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
        .unwrap_or(origin)
        .split('/')
        .next()
        .unwrap_or("");
    !host.is_empty() && origin_host.eq_ignore_ascii_case(host)
}

/// Whether a page of another origin is asking. A browser says so on every
/// answer such a page could read, and leaves `Origin` out when the app's own
/// pages read theirs; tools send none.
fn is_other_site(head: &str) -> bool {
    let (origin, host) = parse_origin_host(head);
    !origin.is_empty() && !is_own_origin(&origin, &host)
}

/// An upload for the alerts page, with the type its extension names and
/// `nosniff`, so a file can only ever be a sound or a picture. No
/// `Access-Control-Allow-Origin`: the page plays it as a plain `<img>`,
/// `<audio>` or `<video>`, which needs none, and other websites have no
/// business reading the streamer's files.
async fn serve_alert_media(sock: &mut TcpStream, cfg_path: &Path, name: &str) -> io::Result<()> {
    let folder = crate::integrations::alert_media::folder(cfg_path);
    let found = crate::integrations::alert_media::locate(&folder, name);
    let data = match &found {
        Some((path, _)) => tokio::fs::read(path).await.ok(),
        None => None,
    };
    let (Some((_, ctype)), Some(data)) = (found, data) else {
        return write_simple(sock, "404 Not Found", "text/plain", "no such file", "").await;
    };
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Cache-Control: no-cache\r\nConnection: close\r\n\r\n",
        data.len()
    );
    sock.write_all(head.as_bytes()).await?;
    sock.write_all(&data).await
}

/// OBS's browser sources name OBS in their User-Agent (`... OBS/32.2.2`).
fn from_obs_browser(head: &str) -> bool {
    head.split(
        "
",
    )
    .any(|line| {
        strip_prefix_icase(line, "user-agent:").is_some_and(|agent| agent.contains(" OBS/"))
    })
}

fn strip_prefix_icase<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() < prefix.len() {
        return None;
    }
    if s.as_bytes()
        .iter()
        .zip(prefix.as_bytes())
        .all(|(a, b)| a.eq_ignore_ascii_case(b))
    {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

pub(crate) fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

// ---- Optional dashboard auth: request classification + helpers -----------

/// Access level a route requires WHEN auth is enabled. The default is `Admin`,
/// so any route not explicitly listed below is protected (fail closed): a new
/// endpoint is locked down unless someone deliberately opens it here.
#[derive(Debug, PartialEq, Eq)]
enum Access {
    /// No auth: the login page and overlay DISPLAY (OBS browser sources).
    Public,
    /// Session cookie OR the least-privilege dock token: status, delay
    /// control, and the dock itself. Never anything that reveals a secret.
    Control,
    /// Session cookie only: everything that changes config, destinations,
    /// files, or the app lifecycle, or that could disclose a stream key.
    Admin,
}

fn classify_access(method: &str, path: &str) -> Access {
    if path == "/login" {
        return Access::Public;
    }
    // Web call integrations: outside apps (a Stream Deck, a script) can't log
    // in. The secret token in the path is the credential, and all a caller
    // can do is run the integrations that hold that exact token.
    if path.starts_with("/hooks/") && (method == "GET" || method == "POST") {
        return Access::Public;
    }
    // Overlay DISPLAY only (browser sources can't log in); saving overlays is
    // a POST to /overlays/ which stays Admin. GET only: nothing writes under
    // /overlay, and a future route that does must not inherit this exemption.
    if method == "GET" && (path == "/overlay" || path.starts_with("/overlay/")) {
        return Access::Public;
    }
    // OBS fetches the multitrack (Enhanced Broadcasting) config when it starts
    // streaming, with no session cookie and often no token - the config URL is
    // saved in OBS before any password is set. It returns only the encoder
    // ladder plus a local ingest template ("rtmp://localhost:<port>/live/
    // {stream_key}"), never a secret, and cannot control anything, so it stays
    // public like the overlay display. Gating it would break Start Streaming the
    // moment a dashboard password is enabled.
    if path == "/obs/multitrack-config" {
        return Access::Public;
    }
    // The pages' strings: the same for everyone, and the login page needs
    // them before anyone has logged in.
    if method == "GET" && path == "/i18n.js" {
        return Access::Public;
    }
    // What a chat overlay is drawn with: the same for everyone.
    if method == "GET" && (path == "/chat-overlay.js" || path == "/chat-overlay.css") {
        return Access::Public;
    }
    // The overlay's read-only feed, and only by GET. An OBS browser source
    // cannot log in, so without this an overlay stops updating the moment a
    // dashboard password is set - it paints once and freezes, silently,
    // because both its fetch and its EventSource swallow the 401.
    //
    // Public is safe here only because the payload is: `overlay_state_json`
    // carries the numbers a widget draws and nothing else. The alternative -
    // letting overlays reach `/state` - would mean opening `Access::Control`
    // to unauthenticated callers, and Control is arm, activate, cut and
    // go-live. A picture must not be a way to drive the delay.
    if method == "GET" && (path == "/overlay-state" || path == "/overlay-events") {
        return Access::Public;
    }
    // An overlay's chat, for the same reason: the streamer's own chats, as
    // anyone in them reads them. Which chat that is names the streamer, so
    // the route answers InstantClone's own pages only (`chat_key`).
    if method == "GET" && path == "/overlay-chat-events" {
        return Access::Public;
    }
    // The alerts browser source, for the same reason, and safe for the same
    // reason: its feed is only the cards integrations chose to put on
    // stream. Nothing there identifies the streamer or controls anything.
    // Its uploaded sounds and pictures too: they play on stream anyway.
    if method == "GET"
        && (path == "/alerts" || path == "/alerts-events" || path.starts_with("/alerts/media/"))
    {
        return Access::Public;
    }
    match (method, path) {
        ("GET", "/state")
        | ("GET", "/events")
        | ("GET", "/dock")
        | ("GET", "/dock.js")
        // The chat dock and popout, and what they read: chat lines only.
        | ("GET", "/chat")
        | ("GET", "/dock/chat")
        | ("GET", "/dock/chat-events")
        | ("GET", "/docks")
        | ("GET", "/profiles")
        | ("GET", "/platforms")
        // Read + operational routes the OBS dock needs so it can render and run
        // the stream. GET /config is redacted for a dock caller (no raw ingest
        // key or dock token - see route + to_json); GET /destinations is already
        // redacted (a "key set" boolean, never the raw key); toggling a
        // destination on/off is operational, not a settings change. Editing
        // settings, upserting destinations, and every secret write stay Admin.
        | ("GET", "/config")
        | ("GET", "/destinations")
        | ("GET", "/overlays")
        | ("POST", "/destinations/toggle")
        | ("POST", "/destinations/retry")
        | ("POST", "/arm")
        | ("POST", "/activate")
        | ("POST", "/stop")
        | ("POST", "/disarm")
        | ("POST", "/delay")
        | ("POST", "/go-live")
        | ("POST", "/cut-after")
        | ("POST", "/cut-after/cancel")
        // Ending a crash-protection hold is operational, like a cut.
        | ("POST", "/crash-protection/end")
        // The dock's own switches: a fixed allow-list of on/off settings
        // (DOCK_SETTABLE_KEYS), refused as a whole if anything else is sent.
        | ("GET", "/dock/settings")
        | ("POST", "/dock/settings")
        // The dock's events list: reading it, replaying an alert that was
        // on stream already, and skipping the one on now.
        | ("GET", "/dock/events")
        | ("POST", "/dock/events/replay")
        | ("POST", "/dock/alerts/skip")
        | ("POST", "/dock/pins/done")
        // Putting a chat message on stream, from the chat dock.
        | ("POST", "/dock/chat/feature")
        // A Stream Deck key that runs an integration: the list to pick
        // from (ids and names only) and the press, like a hotkey's.
        | ("GET", "/dock/deck")
        | ("POST", "/dock/deck/press") => Access::Control,
        ("POST", p) if p.starts_with("/docks/") => Access::Control,
        // GET a saved dock layout (the dock loads its own persisted layout).
        ("GET", p) if p.starts_with("/docks/") => Access::Control,
        _ => Access::Admin,
    }
}

/// This setup's login cookie names. Browsers keep cookies per host, not per
/// port, so with one fixed name two InstantClones on 127.0.0.1 shared it:
/// logging in to one replaced the other's cookie, and the two kept logging
/// each other out (docks too). The names carry a short id of this setup's
/// settings file, which stays the same when its ports change.
struct CookieNames {
    session: String,
    dock: String,
}

fn cookie_names(cfg_path: &Path) -> CookieNames {
    let path = std::path::absolute(cfg_path).unwrap_or_else(|_| cfg_path.to_path_buf());
    let digest = crate::sha256::hex(path.to_string_lossy().to_lowercase().as_bytes());
    let id = &digest[..8];
    CookieNames {
        session: format!("ic_session_{id}"),
        dock: format!("ic_dock_{id}"),
    }
}

/// The phone deck's cookie, per config like the dashboard's, so two copies
/// of the app on one PC never share a phone's pass.
pub(crate) fn phone_cookie_name(cfg_path: &Path) -> String {
    let session = cookie_names(cfg_path).session;
    let id = session.rsplit('_').next().unwrap_or("");
    format!("ic_phone_{id}")
}

/// The shared names every earlier build used. Still read, so updating logs
/// nobody out; a token in them only counts if this copy issued it.
const LEGACY_SESSION_COOKIE: &str = "ic_session";
const LEGACY_DOCK_COOKIE: &str = "ic_dock";

/// A Set-Cookie line that deletes `name`.
fn clear_cookie(name: &str) -> String {
    format!("Set-Cookie: {name}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0\r\n")
}

/// How long the dock cookie lives: 400 days, the longest Chromium (and
/// so OBS's browser) keeps any cookie.
const DOCK_COOKIE_MAX_AGE_SECS: u32 = 400 * 24 * 60 * 60;

/// Parse the Cookie header into name -> value (`a=b; c=d`).
pub(crate) fn parse_cookies(head: &str) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for line in head.split("\r\n") {
        if let Some(v) = strip_prefix_icase(line, "cookie:") {
            for pair in v.split(';') {
                if let Some((k, val)) = pair.split_once('=') {
                    out.insert(k.trim().to_string(), val.trim().to_string());
                }
            }
        }
    }
    out
}

/// First value of query parameter `name` in a `path?a=b&c=d` string. Tokens
/// are hex, so no URL-decoding is needed.
fn query_param(path: &str, name: &str) -> Option<String> {
    let q = path.split_once('?')?.1;
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == name {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// "; Secure" when the request reached us over HTTPS (a reverse proxy sets
/// `X-Forwarded-Proto: https`), so the auth cookie is never sent in the clear
/// once TLS is in front. Empty over plain HTTP so local use still works.
///
/// This trusts the header, which is correct because it is fail-safe in the only
/// two ways that matter: a spoofed `https` from a direct plain-HTTP client only
/// makes the cookie MORE restrictive (a `Secure` cookie the browser then won't
/// resend over that same plain connection), and a proxy that omits the header
/// over real TLS merely drops `Secure` (the cookie still works, just without
/// that one hardening bit). Neither weakens auth; the documented deployment is
/// a proxy that sets the header.
fn secure_flag(head: &str) -> &'static str {
    for line in head.split("\r\n") {
        if let Some(v) = strip_prefix_icase(line, "x-forwarded-proto:") {
            if v.trim().eq_ignore_ascii_case("https") {
                return "; Secure";
            }
        }
    }
    ""
}

/// True when the client prefers HTML (a browser navigation), so an
/// unauthorized response should redirect to the login page rather than 401.
fn wants_html(head: &str) -> bool {
    for line in head.split("\r\n") {
        if let Some(v) = strip_prefix_icase(line, "accept:") {
            return v.contains("text/html");
        }
    }
    false
}

/// Whether another origin may read this answer: one of the routes below, but
/// never an overlay page with its chat key in it.
fn readable_by_any_site(method: &str, path: &str, payload: &str) -> bool {
    let keyed = path.starts_with("/overlay/") && payload.contains(chat_key());
    readable_cross_origin(method, path) && !keyed
}

/// GET routes another origin may read: the public ones (overlays, alerts)
/// and the delay status widgets poll. None of them carries a secret.
///
/// A POST to a hook is readable too: its answer is the same for any token, and
/// a page that can't read it takes a call that worked for a failed one, and
/// may send it again.
fn readable_cross_origin(method: &str, path: &str) -> bool {
    match method {
        "GET" => classify_access("GET", path) == Access::Public || path == "/state",
        "POST" => path.starts_with("/hooks/"),
        _ => false,
    }
}

/// True when a `Host` header names an IP address or localhost rather than a
/// domain. An empty Host (HTTP/1.0 tools) is a local tool, not a browser.
fn host_is_address(host: &str) -> bool {
    let name = match host.strip_prefix('[') {
        // [::1]:7799
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => host.rsplit_once(':').map_or(host, |(name, _)| name),
    };
    let name = name.to_ascii_lowercase();
    host.is_empty()
        || name == "localhost"
        || name.ends_with(".localhost")
        || name.parse::<std::net::IpAddr>().is_ok()
}

/// Whether a website could be behind this request by pointing its own name
/// at this PC: only without a password, and never when reached by address.
fn may_be_rebound(settings: &Settings, head: &str) -> bool {
    settings.dashboard_password_hash.is_empty() && !host_is_address(&parse_origin_host(head).1)
}

/// Whether a request may set up integration steps that run programs or
/// write files. A password always may. Without one, only while the
/// dashboard is closed to the network: then nothing but this PC can reach
/// it. Open to the network, anyone on it could plant a page that the
/// streamer's own browser or OBS loads from this PC (an overlay, say), and
/// a check on who connected would let that page through.
fn may_set_up_local_steps(settings: &Settings, peer_ip: &str, head: &str) -> bool {
    !settings.dashboard_password_hash.is_empty()
        || (!settings.web_bind_all && from_this_pc(peer_ip, head))
}

/// Whether a request comes from this PC itself: a loopback connection,
/// addressed to a loopback name, not relayed. A port forwarder on this PC
/// (netsh portproxy, ssh -R) connects from loopback too, but keeps the
/// address the remote side dialled in Host.
fn from_this_pc(peer_ip: &str, head: &str) -> bool {
    let host = parse_origin_host(head).1;
    let name = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or("").to_string(),
        None => host
            .rsplit_once(':')
            .map_or(host.as_str(), |(n, _)| n)
            .to_ascii_lowercase(),
    };
    let loopback_name = name == "localhost"
        || name
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    is_loopback(peer_ip) && loopback_name && !is_proxied(head)
}

/// Whether the request came through a reverse proxy, which connects from
/// this PC on behalf of someone who may be anywhere.
fn is_proxied(head: &str) -> bool {
    head.lines().skip(1).any(|line| {
        let name = line.split(':').next().unwrap_or("").trim();
        ["x-forwarded-for", "forwarded", "via", "x-real-ip"]
            .iter()
            .any(|h| name.eq_ignore_ascii_case(h))
    })
}

/// This PC's address on its network, for the Server URL of an OBS on
/// another PC or a server: `{"ip":"192.168.1.20"}`, or `null` with no network.
fn lan_address_json() -> String {
    match crate::lan::local_ipv4() {
        Some(ip) => format!(r#"{{"ip":"{ip}"}}"#),
        None => r#"{"ip":null}"#.to_string(),
    }
}

/// What the Stream Deck card shows: the bundled plugin's version, the one
/// each deck app has installed (Elgato, Stream Dock; null when none),
/// whether Install can open the file here (Windows, asked from this PC),
/// and whether a deck on this PC finds InstantClone with nothing pasted.
fn streamdeck_status_json(from_this_pc: bool) -> String {
    use crate::streamdeck::{installed_version, DeckApp};
    let installed = |app| {
        installed_version(app).map_or_else(|| "null".to_string(), |v| crate::config::json_str(&v))
    };
    format!(
        r#"{{"version":{},"elgato_installed":{},"streamdock_installed":{},"can_open":{},"finds_itself":{}}}"#,
        crate::config::json_str(crate::streamdeck::VERSION),
        installed(DeckApp::Elgato),
        installed(DeckApp::StreamDock),
        cfg!(windows) && from_this_pc,
        crate::streamdeck::keeps_address_file()
    )
}

/// Open a deck app's install file on this PC, where its app installs the
/// plugin. Only for a browser on this PC: for anyone else it would open
/// on the wrong screen, so the dashboard downloads the file there instead.
async fn streamdeck_install(
    app: crate::streamdeck::DeckApp,
    from_this_pc: bool,
) -> (&'static str, &'static str, String) {
    if !from_this_pc {
        let body = r#"{"ok":false,"error":"open the dashboard on the PC with your deck to install from here"}"#;
        return ("403 Forbidden", "application/json", body.to_string());
    }
    let opened = tokio::task::spawn_blocking(move || crate::streamdeck::open_installer(app))
        .await
        .unwrap_or_else(|_| Err("the install stopped unexpectedly".to_string()));
    let body = match opened {
        Ok(()) => r#"{"ok":true}"#.to_string(),
        Err(why) => format!(
            r#"{{"ok":false,"error":{}}}"#,
            crate::config::json_str(&why)
        ),
    };
    ("200 OK", "application/json", body)
}

/// How long the same failure stays out of the log after it was written:
/// a page retrying or polling an action adds nothing new.
const FAILURE_LOG_QUIET: Duration = Duration::from_secs(600);

/// Write a failed action to the log, where the dashboard's error toast
/// points ("See logs"). Failed means a non-2xx status or `{"ok":false}`.
/// `/hooks/<token>` is skipped: its path is a secret, and outside apps
/// calling it read their own answer.
fn log_failed_action(ctrl: &Controller, path: &str, status: &str, payload: &str) {
    if path.starts_with("/hooks/") {
        return;
    }
    if status.starts_with('2') && !payload.contains(r#""ok":false"#) {
        return;
    }
    let answer = crate::json::parse(payload).ok();
    let error = answer
        .as_ref()
        .and_then(|a| a.get("error"))
        .and_then(|e| e.as_str());
    // A 2xx answer without an error carries its own report (a checklist),
    // which the page shows: there is nothing for the log to add.
    let why = match error {
        Some(text) => text,
        None if status.starts_with('2') => return,
        None => status,
    };
    let line = format!("[web] {path} failed: {why}");
    static LAST: crate::sync::Mutex<Option<(String, std::time::Instant)>> =
        crate::sync::Mutex::new(None);
    let mut last = LAST.lock();
    if let Some((said, at)) = last.as_ref() {
        if *said == line && at.elapsed() < FAILURE_LOG_QUIET {
            return;
        }
    }
    *last = Some((line.clone(), std::time::Instant::now()));
    ctrl.log(line);
}

/// True if `ip` (a peer address string like "127.0.0.1" or "::1") is an
/// IPv4/IPv6 loopback address. Used to keep first-time password bootstrap on
/// the local machine. An unparseable value is treated as non-loopback so the
/// restriction fails closed.
fn is_loopback(ip: &str) -> bool {
    ip.parse::<std::net::IpAddr>()
        .map(|a| a.is_loopback())
        .unwrap_or(false)
}

/// Write a page or a file of one, never cached.
async fn write_page(sock: &mut TcpStream, ctype: &str, body: &[u8]) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    sock.write_all(head.as_bytes()).await?;
    sock.write_all(body).await
}

/// Write a small response with an optional extra header block (Set-Cookie).
pub(crate) async fn write_simple(
    sock: &mut TcpStream,
    status: &str,
    ctype: &str,
    body: &str,
    extra_headers: &str,
) -> io::Result<()> {
    let resp = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n{}Cache-Control: no-store\r\nConnection: close\r\n\r\n{}",
        status, ctype, body.len(), extra_headers, body
    );
    sock.write_all(resp.as_bytes()).await
}

/// Self-contained login page (no external assets, so it renders before any
/// authenticated request). Served at GET /login only when auth is enabled.
const LOGIN_HTML: &str = r##"<!doctype html><html lang="en"><head><meta charset="utf-8">
<script src="/i18n.js"></script>
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>InstantClone - Sign in</title>
<style>
:root{color-scheme:dark}
body{margin:0;height:100vh;display:flex;align-items:center;justify-content:center;background:#07080a;color:#e8edf3;font:15px/1.5 system-ui,-apple-system,Segoe UI,Roboto,sans-serif}
.card{width:320px;max-width:88vw;background:#11141a;border:1px solid #1f242d;border-radius:14px;padding:26px}
h1{margin:0 0 4px;font-size:18px}
p{margin:0 0 18px;color:#8b95a3;font-size:13px}
input{width:100%;box-sizing:border-box;padding:11px 12px;border-radius:9px;border:1px solid #2a313c;background:#0c0e12;color:#e8edf3;font-size:14px}
input:focus{outline:none;border-color:#5ac8fa}
button{width:100%;margin-top:12px;padding:11px;border:0;border-radius:9px;background:#5ac8fa;color:#04121a;font-weight:700;font-size:14px;cursor:pointer}
button:disabled{opacity:.6;cursor:default}
.err{margin-top:12px;color:#ff6b6b;font-size:13px;min-height:1.2em}
.dot{display:inline-block;width:8px;height:8px;border-radius:50%;background:#5ac8fa;margin-right:8px}
</style></head><body>
<form class="card" onsubmit="return signIn(event)">
<h1><span class="dot"></span>InstantClone</h1>
<p>Enter the dashboard password to continue.</p>
<input id="pw" type="password" placeholder="Password" autocomplete="current-password" autofocus>
<button id="btn" type="submit">Sign in</button>
<div class="err" id="err"></div>
</form>
<script>
async function signIn(e){
  e.preventDefault();
  var btn=document.getElementById('btn'),err=document.getElementById('err');
  btn.disabled=true;btn.textContent='Signing in...';err.textContent='';
  try{
    var r=await fetch('/login',{method:'POST',headers:{'Content-Type':'application/x-www-form-urlencoded'},body:'password='+encodeURIComponent(document.getElementById('pw').value)});
    if(r.ok){location.href='/';return false;}
    var j=await r.json().catch(function(){return {};});
    err.textContent=(j&&j.error)?j.error:'Sign in failed';
  }catch(_){err.textContent='Network error';}
  btn.disabled=false;btn.textContent='Sign in';
  return false;
}
</script></body></html>"##;

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

// ----------------------------------------------------------------------
// HTML  -  one page, conditional setup / dashboard, all CSS+JS inline.
// ----------------------------------------------------------------------

/// Compact view for OBS browser-dock embedding. ~280x340 looks decent.
/// Reuses the same `/state` + `/arm` + `/activate` + `/stop` endpoints
/// as the main dashboard so behavior stays identical. Source lives in
/// `web/dock.html` - minified at build time (see `build.rs`).
static DOCK_HTML: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dock.html"));
/// `web/chat.html`: every chat in one view, for an OBS dock, a popout
/// window or a browser source.
static CHAT_HTML: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/chat.html"));

/// Dock logic (widget rendering, gear editor, state polling). Split out of
/// `dock.html` so the page stays markup+CSS; source in `web/dock.js`,
/// embedded at build time (see `build.rs`).
static DOCK_JS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dock.js"));

/// Main dashboard / first-run wizard. Source lives in `web/dashboard/`
/// (its skeleton `index.html` includes the pieces); joined and
/// minified at build time (see `build.rs`).
static INDEX_HTML: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/index.html"));
/// The dashboard's Integrations tab; source in `web/integrations/`
/// (its skeleton `integrations.js` includes the pieces), joined at build
/// time like the dashboard.
static INTEGRATIONS_JS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/integrations.js"));
/// The Overlay Studio editor; source in `web/studio.js`, embedded the same way.
static STUDIO_JS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/studio.js"));

/// The chat overlay: what draws it on stream and in its editor
/// (`web/chat-overlay/`), and the editor itself (`web/chat-editor/`).
static CHAT_OVERLAY_JS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/chat-overlay.js"));
static CHAT_OVERLAY_CSS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/chat-overlay.css"));
static CHAT_EDITOR_HTML: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/chat-editor.html"));

/// Overlay Studio author-time runtime + baker. Loaded only by the
/// dashboard (never by a live overlay in OBS). Source lives in
/// `web/overlay-runtime.js`; embedded at build time (see `build.rs`).
static OVERLAY_RUNTIME_JS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/overlay-runtime.js"));

/// `web/i18n.js` alone (English), and with the Spanish strings ahead of it.
/// Built from `web/i18n/` (see `build.rs`).
static I18N_EN_JS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/i18n-en.js"));
static I18N_ES_JS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/i18n-es.js"));

/// The strings script (`/i18n.js`) for this setting and browser.
pub(crate) fn i18n_script(setting: &str, head: &str) -> &'static [u8] {
    match page_language(setting, head) {
        "es" => I18N_ES_JS,
        _ => I18N_EN_JS,
    }
}

/// The language the pages show: the one picked in System, or for "auto" the
/// first one in the browser's `Accept-Language` list that has strings.
fn page_language(setting: &str, head: &str) -> &'static str {
    match setting {
        "es" => return "es",
        "en" => return "en",
        _ => {}
    }
    let wanted = head
        .split("\r\n")
        .find_map(|line| strip_prefix_icase(line, "accept-language:"))
        .unwrap_or("");
    // Browsers list languages most wanted first; a q=0 entry is a refusal.
    for entry in wanted.split(',') {
        let mut parts = entry.split(';');
        let tag = parts.next().unwrap_or("").trim().to_ascii_lowercase();
        if parts.any(|p| p.trim().replace(' ', "") == "q=0") {
            continue;
        }
        match tag.split('-').next() {
            Some("es") => return "es",
            Some("en") => return "en",
            _ => {}
        }
    }
    "en"
}

/// Optional VOD-unlocker OBS Lua script, embedded from `obs/`. Served by
/// `GET /obs/vod-script/download` as a Save-As attachment. Embedding keeps it
/// in lockstep with the running binary (no release-asset version skew) and
/// needs no network.
static VOD_UNLOCKER_LUA: &str = include_str!("../obs/instantclone-vod-track.lua");
/// Render the OBS browser-source overlay. Supports two query knobs:
///   ?lang=en|es|pt|fr|de                         - label localization
///   ?style=minimal|corner|strip|focus|broadcast|ticker  - visual variant
///
/// All six styles share the same DOM skeleton and `/state` polling
/// loop. The differences are spatial density + position, applied via a
/// `body.<style>` class hook. Three shared behaviours:
///   * 4 s idle auto-dim - overlay fades to ~22% opacity during
///     `idle`/`passthrough`, wakes back on the next phase transition.
///   * Phase-change halo - brief accent-glow bloom on any phase change.
///   * Tweened delay readout - the big number animates between values
///     instead of snapping, so arming reads as a building number.
fn overlay_html(query: &str) -> String {
    let params = config::parse_form(query);
    let lang = params.get("lang").map(String::as_str).unwrap_or("en");
    let style = params.get("style").map(String::as_str).unwrap_or("minimal");

    // Sanitise so a malformed URL can't break the variant selector.
    let style = match style {
        "minimal" | "corner" | "strip" | "focus" | "broadcast" | "ticker" => style,
        _ => "minimal",
    };
    // Same treatment, and for a sharper reason: `lang` is written into the
    // page's own `<html lang="...">` attribute below. This route is public
    // and needs no auth, so an unvalidated value is a reflected-XSS hole -
    // one clicked link and script runs on our origin, which is same-origin
    // for the CSRF check and can read the stream key or repoint the egress.
    // An allow-list, not escaping: these are the languages we have strings
    // for, so anything else has no business reaching the page.
    let lang = match lang {
        "en" | "es" | "pt" | "fr" | "de" => lang,
        _ => "en",
    };

    let (l_delay, _l_live, l_preparing, l_ready, l_active, l_passthrough) = match lang {
        "es" => (
            "Retraso",
            "EN VIVO",
            "Preparando",
            "Listo",
            "Activo",
            "Sin retraso",
        ),
        "pt" => (
            "Atraso",
            "AO VIVO",
            "Preparando",
            "Pronto",
            "Ativo",
            "Sem atraso",
        ),
        "fr" => (
            "Délai",
            "EN DIRECT",
            "Préparation",
            "Prêt",
            "Actif",
            "Sans délai",
        ),
        "de" => ("Verz.", "LIVE", "Aufbau", "Bereit", "Aktiv", "Ohne Verz."),
        _ => (
            "Delay",
            "LIVE",
            "Preparing",
            "Ready",
            "Active",
            "Passthrough",
        ),
    };

    format!(
        r##"<!doctype html><html lang="{lang}"><head><meta charset="utf-8">
<title>InstantClone overlay</title><style>
/* Shared tokens. The OBS / LIVE dot row that used to live next to the
   number is GONE -its three states (idle / armed-cool / warn-pulse)
   now live on the number itself, conveyed by the current colour
   class on <body>. The colour class is the status. */
:root{{
  --idle:rgba(255,255,255,.55);
  --amber:#ffb73a;
  --cyan:#5ac8fa;
  --red:#ff5a5a;
  --surface:rgba(10,12,16,.62);
  --surface-strong:rgba(10,12,16,.86);
  --line:rgba(255,255,255,.10);
  --ease-out:cubic-bezier(.16,1,.3,1);
}}
*{{box-sizing:border-box}}
html,body{{margin:0;padding:0;background:transparent;color:var(--idle);
  font-family:'Inter','SF Pro Display',-apple-system,Segoe UI,Roboto,sans-serif;
  font-feature-settings:"tnum" 1;width:100%;height:100%;overflow:hidden;
  -webkit-font-smoothing:antialiased}}

/* Colour state lives on <body>. Each class sets `color: <hue>`; child
   text uses `color: inherit` and `text-shadow: 0 0 N currentColor` so
   the hue + glow track together with one declaration. */
body.state-idle  {{color:var(--idle)}}
body.state-amber {{color:var(--amber)}}
body.state-ok    {{color:var(--cyan)}}
body.state-red   {{color:var(--red)}}

/* Soft entrance. The overlay arrives rather than pops. */
.box{{animation:boxIn .42s var(--ease-out) both;
  transition:color .55s ease,opacity .55s ease,filter .55s ease,box-shadow .42s ease}}
@keyframes boxIn{{from{{opacity:0;filter:blur(8px)}}to{{opacity:1;filter:blur(0)}}}}

/* Idle / passthrough fades the whole overlay down after 4 s of nothing
   happening, so the viewer's eye stops snagging on a static number. */
body.idle-dim .box{{opacity:.32;filter:blur(.3px)}}

/* Phase-change halo. Brief bloom in the current state colour on every
   transition, so 'I just armed' / 'I just activated' / 'I just cut'
   read as a moment instead of a slide. */
body.phase-flash .box{{box-shadow:0 0 0 1px color-mix(in oklch,currentColor 40%,transparent),
  0 0 36px 8px color-mix(in oklch,currentColor 35%,transparent)}}

/* The strip layout reuses .track / .fill / .label DOM nodes; every
   other style hides them so the corner / focus / minimal etc. boxes
   don't end up with a duplicate number or a stray progress line. */
.track,.fill,.label{{display:none}}
body.strip .track,body.strip .fill,body.strip .label{{display:block}}

/* Number + breathing pulse. The "live" body class adds a subtle 3 s
   breath to the number's text-shadow, signalling the clock is
   running on a delayed feed without strobing the viewer. */
.v{{font-variant-numeric:tabular-nums;font-weight:700;letter-spacing:-1px;
  color:inherit;text-shadow:0 0 18px currentColor;
  transition:text-shadow .35s ease}}
body.live .v{{animation:breathe 3.2s ease-in-out infinite}}
@keyframes breathe{{0%,100%{{text-shadow:0 0 16px currentColor}}
  50%{{text-shadow:0 0 28px currentColor}}}}

/* ── minimal: top-left whisper ─────────────────────────────── */
body.minimal .box{{position:fixed;left:24px;top:24px;
  display:flex;align-items:baseline;gap:6px}}
body.minimal .l{{display:none}} /* label hidden - the colour is the label */
body.minimal .v{{font-size:38px;letter-spacing:-1.5px;line-height:1}}
body.minimal .u{{font-size:18px;font-weight:500;opacity:.7;letter-spacing:-.2px}}

/* ── corner: bottom-right block ────────────────────────────── */
body.corner .box{{position:fixed;right:28px;bottom:28px;
  background:var(--surface-strong);
  backdrop-filter:blur(16px);-webkit-backdrop-filter:blur(16px);
  padding:18px 24px;border-radius:14px;
  border:1px solid var(--line);min-width:200px;text-align:right;
  display:flex;flex-direction:column;align-items:flex-end;gap:2px}}
body.corner .box::before{{content:"";position:absolute;left:20px;right:20px;top:0;
  height:1px;background:linear-gradient(90deg,transparent,currentColor,transparent);
  opacity:.6;transition:opacity .42s ease}}
body.corner .l{{font-size:11px;text-transform:uppercase;letter-spacing:2px;
  font-weight:700;color:currentColor;opacity:.78;text-shadow:0 0 12px currentColor}}
body.corner .v{{font-size:46px;font-weight:800;letter-spacing:-2px;
  margin-top:2px;line-height:1}}
body.corner .u{{font-size:22px;opacity:.6;font-weight:400;margin-left:3px}}

/* ── strip: a glowing line across the bottom edge ────────── */
body.strip{{display:block}}
/* Strip uses the .label DOM node (with #v2) for its number on the
   right side. Hide the primary .group entirely so we don't render two
   copies of the number. */
body.strip .group{{display:none}}
body.strip .box{{position:fixed;left:0;right:0;bottom:0;height:38px;
  display:flex;align-items:flex-end;animation:none;
  background:none;border:0;padding:0}}
body.strip .track{{position:absolute;left:0;right:0;bottom:0;height:2px;
  background:rgba(255,255,255,.04)}}
body.strip .fill{{position:absolute;left:0;bottom:0;height:2px;width:0;
  background:currentColor;
  box-shadow:0 0 12px currentColor,0 -2px 22px currentColor;
  transition:width .42s var(--ease-out),background-color .35s ease,opacity .35s ease;
  opacity:0}}
body.strip.has-fill .fill{{opacity:1}}
body.strip.live .fill{{animation:stripPulse 3s ease-in-out infinite}}
@keyframes stripPulse{{0%,100%{{box-shadow:0 0 12px currentColor,0 -2px 22px currentColor}}
  50%{{box-shadow:0 0 24px currentColor,0 -2px 36px currentColor}}}}
body.strip .label{{position:absolute;right:24px;bottom:10px;
  display:flex;align-items:baseline;gap:4px;
  opacity:0;transform:translateY(4px);
  transition:opacity .42s ease,transform .42s ease}}
body.strip.has-fill .label{{opacity:1;transform:none}}
body.strip .l{{display:none}}
body.strip .v{{font-size:22px;letter-spacing:-.6px;line-height:1}}
body.strip .u{{font-size:11px;font-weight:600;letter-spacing:2px;
  text-transform:uppercase;opacity:.65}}

/* ── focus: dead-centre intermission card ─────────────────── */
body.focus{{display:flex;align-items:center;justify-content:center}}
body.focus .box{{background:rgba(0,0,0,.78);
  backdrop-filter:blur(18px);-webkit-backdrop-filter:blur(18px);
  padding:40px 64px;border-radius:24px;
  border:1px solid color-mix(in oklch,currentColor 22%,transparent);
  text-align:center;box-shadow:0 30px 80px rgba(0,0,0,.55);
  animation:focusIn .5s var(--ease-out) both}}
@keyframes focusIn{{from{{transform:scale(.94);opacity:0;filter:blur(10px)}}
  to{{transform:scale(1);opacity:1;filter:blur(0)}}}}
body.focus .l{{font-size:12.5px;text-transform:uppercase;letter-spacing:3.5px;
  color:currentColor;opacity:.78;font-weight:600}}
body.focus .v{{font-size:96px;font-weight:800;letter-spacing:-3px;
  margin-top:10px;line-height:.95}}
body.focus .u{{font-size:34px;opacity:.55;font-weight:400;margin-left:6px}}

/* ── broadcast: TV-news red bar at top. State colour applied to a
   trailing accent strip so the red brand stays even when the
   underlying state goes amber/cyan. ─────────────────────────── */
body.broadcast .box{{position:fixed;left:0;right:0;top:0;height:44px;
  background:linear-gradient(180deg,#c81e1e,#a31616);color:#fff;
  padding:10px 22px;display:flex;align-items:center;gap:18px;
  box-shadow:0 2px 0 rgba(0,0,0,.45),
    inset 0 1px 0 rgba(255,255,255,.25),
    inset 0 -1px 0 rgba(0,0,0,.25);
  animation:bcastIn .45s var(--ease-out) both}}
@keyframes bcastIn{{from{{transform:translateY(-46px)}}to{{transform:translateY(0)}}}}
/* Group lives inside a 44 px bar, so label + number must sit on a
   single baseline rather than stack. */
body.broadcast .group{{display:flex;align-items:baseline;gap:14px}}
body.broadcast .l{{font-size:13px;text-transform:uppercase;letter-spacing:3px;
  font-weight:700;font-family:Georgia,'Times New Roman',serif;color:#fff;
  opacity:.9}}
body.broadcast .v{{font-size:22px;color:#fff;letter-spacing:-.4px;
  text-shadow:0 0 8px rgba(0,0,0,.4)}}
body.broadcast .u{{font-size:14px;opacity:.85;margin-left:1px;color:#fff}}
/* Accent strip on the bottom of the bar carries the state colour. */
body.broadcast .box::after{{content:"";position:absolute;left:0;right:0;bottom:0;
  height:2px;background:currentColor;
  box-shadow:0 0 12px currentColor;opacity:.85;
  transition:background-color .35s ease}}

/* ── ticker: scrolling marquee, seamless wrap ─────────────── */
body.ticker .box{{position:fixed;left:0;right:0;bottom:0;height:38px;
  background:rgba(0,0,0,.88);display:flex;align-items:center;
  border-top:1px solid currentColor;overflow:hidden;
  transition:border-color .35s ease}}
body.ticker .group,body.ticker .v,body.ticker .l,body.ticker .u{{display:none}}
body.ticker .ticker-track{{display:flex;flex-shrink:0;
  animation:tickerScroll 32s linear infinite;
  white-space:nowrap}}
@keyframes tickerScroll{{from{{transform:translateX(0)}}to{{transform:translateX(-50%)}}}}
body.ticker .ticker-cell{{display:inline-flex;align-items:center;gap:14px;
  padding:0 38px;font-size:13px;letter-spacing:.4px;flex-shrink:0;color:#fff}}
body.ticker .ticker-cell .label{{display:inline-flex;text-transform:uppercase;
  letter-spacing:1.6px;font-weight:700;font-size:11px;color:currentColor;
  opacity:.78}}
body.ticker .ticker-cell .value{{font-weight:700;letter-spacing:-.3px;
  color:#fff;text-shadow:0 0 10px currentColor}}
body.ticker .ticker-cell .unit{{opacity:.55;margin-left:1px}}
body.ticker .ticker-cell .sep{{opacity:.3}}
</style></head><body class="{style} state-idle">
<div class="box">
  <div class="track" aria-hidden="true"></div>
  <div class="fill" aria-hidden="true"></div>
  <div class="group">
    <div class="l" id="l">{l_delay}</div>
    <div class="v"><span id="v">0.0</span><span class="u">s</span></div>
  </div>
  <div class="label" aria-hidden="true"><span class="v" id="v2">0.0</span><span class="u">s</span></div>
  <div class="ticker-track" id="ticker-track" aria-hidden="true"></div>
</div>
<script>
'use strict';
const L = {{
  delay:       "{l_delay}",
  preparing:   "{l_preparing}",
  ready:       "{l_ready}",
  active:      "{l_active}",
  passthrough: "{l_passthrough}",
}};
const STYLE = document.body.className.split(/\s+/)[0];
const body = document.body;
const fillEl = document.querySelector('.fill');
const labelEl = document.getElementById('l');
const vEls = document.querySelectorAll('.v #v, .label #v2, .v#v, span#v, span#v2');
const vMain = document.getElementById('v');
const vAlt  = document.getElementById('v2');

function fmtDelay(secs){{
  if (!isFinite(secs) || secs < 0.05) return '0.0';
  return secs.toFixed(1);
}}

// Ease-out cubic tween between numbers - phase changes read as a build
// rather than a snap. Reused for both the main number and the strip's
// label number; they stay in lockstep because the same value flows in.
const tweens = new WeakMap();
function tweenNumber(el, to, dur){{
  if (!el) return;
  const prev = tweens.get(el);
  const from = prev ? prev.target : parseFloat(el.textContent) || 0;
  if (Math.abs(to - from) < 0.005){{ el.textContent = fmtDelay(to); tweens.set(el,{{target:to}}); return; }}
  if (prev && prev.raf) cancelAnimationFrame(prev.raf);
  const start = performance.now();
  const rec = {{ target: to, raf: 0 }};
  function step(now){{
    const t = Math.min(1, (now - start) / dur);
    const e = 1 - Math.pow(1 - t, 3);
    el.textContent = fmtDelay(from + (to - from) * e);
    if (t < 1) rec.raf = requestAnimationFrame(step);
  }}
  rec.raf = requestAnimationFrame(step);
  tweens.set(el, rec);
}}

// `?autohide=off` disables the 4 s idle-dim entirely so the overlay
// stays at full opacity even during passthrough. Default behaviour
// (no param, or `?autohide=on`) is the original dim-after-4s.
const AUTOHIDE = !new URLSearchParams(location.search).get('autohide')
  || new URLSearchParams(location.search).get('autohide') !== 'off';
let idleTimer = null;
function setIdleDim(idle){{
  if (!AUTOHIDE){{ body.classList.remove('idle-dim'); return; }}
  if (idle){{
    if (!idleTimer && !body.classList.contains('idle-dim')){{
      idleTimer = setTimeout(() => {{ body.classList.add('idle-dim'); idleTimer = null; }}, 4000);
    }}
  }} else {{
    if (idleTimer){{ clearTimeout(idleTimer); idleTimer = null; }}
    body.classList.remove('idle-dim');
  }}
}}

let lastPhase = null;
function maybeFlashPhase(phase){{
  if (lastPhase !== null && lastPhase !== phase){{
    body.classList.add('phase-flash');
    setTimeout(() => body.classList.remove('phase-flash'), 480);
  }}
  lastPhase = phase;
}}

// Replace all state-* and live classes in one swap so the body's
// colour class stays consistent (no flash of multiple colours during a
// transition).
function setState(stateClass, opts){{
  body.classList.remove('state-idle','state-amber','state-ok','state-red','live','has-fill');
  body.classList.add(stateClass);
  if (opts && opts.live)    body.classList.add('live');
  if (opts && opts.hasFill) body.classList.add('has-fill');
}}

function renderTicker(parts){{
  const track = document.getElementById('ticker-track');
  if (!track) return;
  const cell = ''
    + '<span class="label">' + parts.label + '</span>'
    + '<span class="value">' + parts.valueText + '<span class="unit">s</span></span>'
    + '<span class="sep">·</span>'
    + '<span class="label">' + parts.status + '</span>';
  track.innerHTML =
    '<span class="ticker-cell">' + cell + '</span>' +
    '<span class="ticker-cell">' + cell + '</span>';
}}

function paint(s){{
  let displayMs = 0, fillFrac = 0;
  let stateClass = 'state-idle';
  let live = false, hasFill = false;
  let label = L.delay, status = L.passthrough;

  if (!s.ingest_alive){{
    stateClass = 'state-idle';
    status = '-';
  }} else if (s.phase === 'idle'){{
    stateClass = 'state-idle';
    status = L.passthrough;
  }} else if (s.phase === 'preparing'){{
    stateClass = 'state-amber'; hasFill = true;
    displayMs = s.buffer_fill_ms || 0;
    fillFrac = Math.max(0, Math.min(1, displayMs / (s.armed_delay_ms || 1)));
    label = L.preparing; status = L.preparing;
  }} else if (s.phase === 'ready'){{
    stateClass = 'state-ok'; hasFill = true;
    displayMs = s.armed_delay_ms || 0;
    fillFrac = 1;
    label = L.ready; status = L.ready;
  }} else {{
    stateClass = 'state-ok'; hasFill = true; live = true;
    displayMs = s.target_delay_ms || s.armed_delay_ms || s.current_delay_ms || 0;
    fillFrac = 1;
    label = L.delay; status = L.active;
  }}
  if (s.ingest_alive && s.destinations_total > 0 && s.destinations_alive === 0){{
    stateClass = 'state-red'; hasFill = true; live = false;
  }}
  setState(stateClass, {{ live, hasFill }});

  if (fillEl) fillEl.style.width = (fillFrac * 100).toFixed(2) + '%';
  const secs = displayMs / 1000;
  if (STYLE === 'ticker'){{
    renderTicker({{ label, valueText: fmtDelay(secs), status }});
  }} else {{
    if (labelEl) labelEl.textContent = label;
    tweenNumber(vMain, secs, 380);
    tweenNumber(vAlt,  secs, 380);
  }}

  setIdleDim(!s.ingest_alive || s.phase === 'idle');
  maybeFlashPhase(s.phase);
}}

function start(){{
  // /overlay-events, not /events: an OBS browser source has no session, and
  // the overlay feed is the read-only one it is allowed to have.
  if (window.EventSource){{
    try {{
      const es = new EventSource('/overlay-events');
      es.onmessage = e => {{ try {{ paint(JSON.parse(e.data)); }} catch(_){{}} }};
      es.onerror = () => {{ es.close(); setTimeout(startPolling, 1000); }};
      return;
    }} catch(_){{}}
  }}
  startPolling();
}}
function startPolling(){{
  async function tick(){{ try {{ paint(await (await fetch('/overlay-state')).json()); }} catch(_){{}} }}
  tick(); setInterval(tick, 500);
}}
start();
</script></body></html>
"##
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A controller with a real ring, so `arm_refusal` can be asked the
    /// question the HTTP handlers ask it.
    fn refusal_harness() -> (
        Arc<Controller>,
        Arc<watch::Sender<Settings>>,
        std::path::PathBuf,
    ) {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!("ic-arm-refusal-{nanos}.buf"));
        let _ = std::fs::remove_file(&path);
        let ring =
            Arc::new(crate::buffer::DiskRing::create(&path, 4 * 1024 * 1024).expect("ring create"));
        let ctrl = Arc::new(Controller::new(ring, 0));
        (ctrl, Arc::new(watch::channel(Settings::defaults()).0), path)
    }

    /// The wizard reads `ip` for the Server URL of an OBS on another PC:
    /// the answer is JSON with that field, a string or null.
    #[test]
    fn the_lan_address_answer_carries_an_ip_field() {
        let answer = crate::json::parse(&lan_address_json()).expect("valid JSON");
        let ip = answer.get("ip").expect("an ip field");
        assert!(ip.as_str().is_some() || matches!(ip, crate::json::Value::Null));
    }

    /// A failed action reaches the log once, where the dashboard's error
    /// toast points; successes, self-reporting checklists, repeats and the
    /// secret `/hooks/` paths stay out.
    #[test]
    fn a_failed_action_is_logged_once() {
        let (ctrl, _settings, path) = refusal_harness();
        let logged = |needle: &str| {
            ctrl.logs
                .lock()
                .iter()
                .filter(|l| l.contains(needle))
                .count()
        };
        log_failed_action(&ctrl, "/log-test", "200 OK", r#"{"ok":true}"#);
        log_failed_action(&ctrl, "/log-test", "200 OK", r#"{"ok":false,"steps":[]}"#);
        assert_eq!(
            logged("/log-test"),
            0,
            "a success or a checklist adds nothing"
        );

        let failure = r#"{"ok":false,"error":"bad key"}"#;
        log_failed_action(&ctrl, "/log-test", "400 Bad Request", failure);
        log_failed_action(&ctrl, "/log-test", "400 Bad Request", failure);
        assert_eq!(
            logged("[web] /log-test failed: bad key"),
            1,
            "said once, not per retry"
        );

        log_failed_action(&ctrl, "/hooks/secret-token", "404 Not Found", failure);
        assert_eq!(logged("secret-token"), 0, "a hook's path is its secret");
        let _ = std::fs::remove_file(&path);
    }

    /// An overlay is a picture, not a control surface.
    ///
    /// The feed it reads has to be public, because an OBS browser source
    /// cannot log in and an overlay that stops updating under a dashboard
    /// password is a broken overlay. Public is only acceptable while the
    /// payload stays a picture's worth of data, so this pins both halves:
    /// the fields the renderers need are present, and nothing that names the
    /// streamer, describes the machine, or authorises anything is.
    #[test]
    fn the_overlay_feed_carries_only_what_an_overlay_paints() {
        let (ctrl, settings, path) = refusal_harness();
        {
            let mut s = settings.borrow().clone();
            s.destinations.push(crate::config::Destination {
                id: "dest-secret-id".into(),
                name: "Twitch main - client account".into(),
                enabled: true,
                platform: "custom".into(),
                stream_key: "SECRETKEY".into(),
                custom_egress_url: "rtmp://host/app".into(),
                twitch_ingest: String::new(),
                youtube_ingest: String::new(),
                vod_audio: false,
                vod_audio_inject_eb: false,
                stream_format: "horizontal".into(),
                audio_track: "auto".into(),
                key_platform: String::new(),
            });
            // `send_replace`, not `send`: the harness drops its receiver, and
            // `send` is a no-op with no receivers - the destination would
            // never land and the leak assertions below would all pass on an
            // empty list, proving nothing.
            settings.send_replace(s);
        }
        let json = overlay_state_json(&ctrl, &settings);
        // The fixture has to reach the payload or every leak assertion below
        // passes on an empty list and proves nothing. Anchored on the entry
        // opening rather than the whole entry, so a field smuggled in beside
        // `alive` still satisfies this and is caught where it should be.
        //
        // (`destinations_total` would be the wrong anchor: like `/state`, it
        // counts the controller's live destinations, not the configured ones.)
        assert!(
            json.contains(r#""destinations":[{"alive""#),
            "the fixture destination never landed: {json}"
        );

        // Everything the two renderers read, or a widget silently blanks.
        for field in [
            "phase",
            "armed_delay_ms",
            "target_delay_ms",
            "current_delay_ms",
            "buffer_fill_ms",
            "buffer_target_ms",
            "ingest_alive",
            "live_since_ms",
            "destinations_alive",
            "destinations_total",
            "cuts",
            "bitrate_kbps",
            "goals",
            "timers",
            "pins",
            "saved",
        ] {
            assert!(json.contains(field), "overlays render {field}: {json}");
        }

        // And nothing else. A destination's name is the sharpest case: it is
        // the streamer's own words ("client account"), and an overlay is on
        // screen, so `/state`'s list would have put it one bug from air.
        for leak in [
            "Twitch main",
            "dest-secret-id",
            "obs_url",
            "publisher_token",
            "cpu_pct",
            "rss_bytes",
            "uptime_secs",
            "webhook",
            "compat_warning",
            "hotkey_conflicts",
            "last_action",
            "ingest_key",
            "dock_token",
            "SECRETKEY",
        ] {
            assert!(
                !json.contains(leak),
                "an overlay has no use for {leak}: {json}"
            );
        }
        let _ = std::fs::remove_file(path);
    }

    /// Reading `/state` must not register destinations: a switched-off one
    /// would count in the header's "0/2 live" until the supervisor dropped
    /// it, and the pill flickered between that and "Nothing yet".
    #[test]
    fn the_state_feed_counts_only_destinations_that_run() {
        let (ctrl, settings, path) = refusal_harness();
        let mut s = settings.borrow().clone();
        s.destinations.push(crate::config::Destination {
            id: "switched-off".into(),
            name: "Twitch".into(),
            enabled: false,
            platform: "custom".into(),
            stream_key: "KEY".into(),
            custom_egress_url: "rtmp://host/app".into(),
            twitch_ingest: String::new(),
            youtube_ingest: String::new(),
            vod_audio: false,
            vod_audio_inject_eb: false,
            stream_format: "horizontal".into(),
            audio_track: "auto".into(),
            key_platform: String::new(),
        });
        settings.send_replace(s);
        let json = state_json(&ctrl, &settings, &Arc::new(SysStat::new()));
        assert!(json.contains(r#""id":"switched-off""#), "listed: {json}");
        assert!(json.contains(r#""destinations_total":0"#), "{json}");
        assert_eq!(ctrl.destination_alive_summary(), (0, 0));
        let _ = std::fs::remove_file(path);
    }

    /// The page and the server key an overlay the same way, or a save would
    /// never reach it (overlay-runtime.js computes this same FNV-1a 32).
    #[test]
    fn an_overlay_save_is_counted_under_the_key_its_page_computes() {
        assert_eq!(overlay_key(""), "811c9dc5");
        assert_eq!(overlay_key("goal-subs"), "ed61e276");
        let before = overlay_saves_json();
        overlay_saved("goal-subs");
        let after = overlay_saves_json();
        assert_ne!(before, after);
        assert!(after.contains(&format!(r#""{}":"#, overlay_key("goal-subs"))));
        assert!(!after.contains("goal-subs"), "the feed carries no names");
    }

    #[test]
    fn the_sign_in_page_speaks_the_language_too() {
        assert!(LOGIN_HTML.contains(r#"<script src="/i18n.js"></script>"#));
        assert_eq!(classify_access("GET", "/i18n.js"), Access::Public);
    }

    #[test]
    fn the_pages_speak_the_picked_language_or_the_browsers() {
        let asks = |list: &str| format!("GET /i18n.js HTTP/1.1\r\nAccept-Language: {list}\r\n");
        assert_eq!(page_language("es", &asks("en-US,en")), "es");
        assert_eq!(page_language("en", &asks("es-ES,es")), "en");
        // Auto: the first listed language there are strings for.
        assert_eq!(
            page_language("auto", &asks("es-ES,es;q=0.9,en;q=0.8")),
            "es"
        );
        assert_eq!(page_language("auto", &asks("ca,es;q=0.9")), "es");
        assert_eq!(
            page_language("auto", &asks("fr-FR,en;q=0.5,es;q=0.3")),
            "en"
        );
        assert_eq!(page_language("auto", &asks("es;q=0, en")), "en");
        assert_eq!(page_language("auto", &asks("de")), "en");
        assert_eq!(page_language("auto", "GET /i18n.js HTTP/1.1\r\n"), "en");
    }

    /// The phone deck's editor on the PC can change the deck and press its
    /// keys: a signed-in dashboard only, never the dock token.
    #[test]
    fn the_deck_editor_on_the_pc_is_for_a_signed_in_dashboard() {
        for (method, path) in [
            ("GET", "/phone/deck"),
            ("GET", "/phone/deck/events"),
            ("POST", "/phone/deck/deck"),
            ("POST", "/phone/deck/press"),
            ("POST", "/phone/deck/icon"),
        ] {
            assert_eq!(
                classify_access(method, path),
                Access::Admin,
                "{method} {path}"
            );
        }
    }

    /// Reading the overlay feed must never imply being able to drive the
    /// delay. `/state` is Control, and Control is arm / activate / cut /
    /// go-live - so pointing overlays at it, or widening it to reach them,
    /// would have turned a picture into a way to cut someone's stream.
    #[test]
    fn the_overlay_feed_is_readable_but_not_a_control_path() {
        assert_eq!(classify_access("GET", "/overlay-state"), Access::Public);
        assert_eq!(classify_access("GET", "/overlay-events"), Access::Public);

        // GET only. Nothing writes through these paths today, and if
        // something ever tries it lands on the admin default rather than
        // inheriting the read exemption.
        assert_eq!(classify_access("POST", "/overlay-state"), Access::Admin);
        assert_eq!(classify_access("POST", "/overlay-events"), Access::Admin);
        assert_eq!(
            classify_access("POST", "/overlay-chat-events"),
            Access::Admin
        );
        assert_eq!(classify_access("GET", "/alerts-events"), Access::Public);
        // Alert uploads play on stream; adding, deleting and the look are
        // the dashboard's.
        assert_eq!(
            classify_access("GET", "/alerts/media/ding.mp3"),
            Access::Public
        );
        assert_eq!(
            classify_access("POST", "/alerts/media/ding.mp3"),
            Access::Admin
        );
        for path in [
            "/integrations/alerts/media/upload",
            "/integrations/alerts/media/delete",
            "/integrations/alerts/look",
            "/integrations/alerts/add-to-obs",
        ] {
            assert_eq!(classify_access("POST", path), Access::Admin, "{path}");
        }
        assert_eq!(classify_access("POST", "/alerts-events"), Access::Admin);
        // Putting a test card up is a dashboard action.
        assert_eq!(
            classify_access("POST", "/integrations/alerts/test"),
            Access::Admin
        );

        // The dashboard's own feed stays behind a login. If this ever
        // relaxes to Public, the overlay split above has been undone and
        // every control route went with it.
        assert_eq!(classify_access("GET", "/state"), Access::Control);
        assert_eq!(classify_access("GET", "/events"), Access::Control);
        assert_eq!(classify_access("POST", "/arm"), Access::Control);
    }

    /// An overlay's chat names the streamer, so only a page this app served
    /// may read it: a page with chat layers is given the key, and no website
    /// may read that page.
    #[test]
    fn an_overlays_chat_key_goes_only_into_pages_with_chat() {
        let chat = "<html><head></head><div data-chat=\"{}\"></div></html>";
        let served = with_chat_key(chat.to_string());
        assert!(served.contains(&format!("content=\"{}\"", chat_key())));
        assert_eq!(chat_key().len(), 64);
        assert!(!readable_by_any_site("GET", "/overlay/chat.html", &served));

        // Asked for its look alone, it carries no key, so any page may.
        let look = overlay_page(chat.to_string(), "v=2&look=1", true);
        assert_eq!(look, chat);
        assert!(readable_by_any_site("GET", "/overlay/chat.html", &look));
        assert_eq!(overlay_page(chat.to_string(), "look=10", true), served);
        // Reached by a name that could be a website's, it carries none.
        assert_eq!(overlay_page(chat.to_string(), "", false), chat);
        let mut s = Settings::defaults();
        let by = |host: &str| format!("GET /overlay/chat.html HTTP/1.1\r\nHost: {host}\r\n");
        assert!(may_be_rebound(&s, &by("site.example:7799")));
        assert!(!may_be_rebound(&s, &by("127.0.0.1:7799")));
        s.dashboard_password_hash = "set".into();
        assert!(!may_be_rebound(&s, &by("studio-pc:7799")));

        let plain = "<html><head></head></html>";
        assert_eq!(with_chat_key(plain.to_string()), plain);
        assert!(readable_by_any_site("GET", "/overlay/main.html", plain));
        assert!(!readable_by_any_site("GET", "/config", plain));
    }

    /// The shipped overlay JS must ask for the overlay feed, not the
    /// dashboard's. This is the half a Rust test cannot otherwise see: the
    /// renderers are JavaScript, and pointing one back at `/state` would
    /// compile, pass every other test, and freeze every overlay the first
    /// time a user set a dashboard password.
    #[test]
    fn neither_overlay_renderer_asks_for_the_dashboard_feed() {
        // Matching one exact spelling (`fetch('/state')`) let every other
        // spelling through: double quotes, a template literal, a query string,
        // an origin prefix. So the check is "a URL string that ends in this
        // path", whatever surrounds it. Prose in comments ("not /events and
        // /state.") is not a URL string and must not count.
        for (js, want) in [
            (r#"fetch("/state")"#, 1),
            ("new EventSource(`/events`)", 1),
            ("fetch('/state?t=1')", 1),
            ("fetch(location.origin + '/events#x')", 1),
            ("// read /overlay-events, not /events and /state.", 0),
        ] {
            assert_eq!(
                feed_references(js, "/events") + feed_references(js, "/state"),
                want,
                "{js}"
            );
        }

        let saved = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/web/overlay-runtime.js"
        ));
        let builtin = overlay_html("");
        for (what, js) in [
            ("saved overlays", saved),
            ("the built-in overlay", builtin.as_str()),
        ] {
            assert!(
                feed_references(js, "/overlay-events") > 0
                    && feed_references(js, "/overlay-state") > 0,
                "{what} must read the overlay feed"
            );
            assert_eq!(
                feed_references(js, "/events") + feed_references(js, "/state"),
                0,
                "{what} must not read the dashboard feed - it needs a session"
            );
        }
    }

    /// How many times `js` uses `path` as a URL: the path followed by a
    /// string's closing quote, a query or a fragment. `/overlay-state` does not
    /// contain `/state`, so the two feeds never match each other.
    fn feed_references(js: &str, path: &str) -> usize {
        js.match_indices(path)
            .filter(|(at, _)| {
                matches!(
                    js[at + path.len()..].chars().next(),
                    Some('\'' | '"' | '`' | '?' | '#')
                )
            })
            .count()
    }

    /// The dashboard's copy of the offline guard. The hotkey and MIDI paths
    /// refuse to build a delay with nothing publishing; `/arm` and `/delay`
    /// have to refuse it too, or the browser is a way around the rule.
    #[test]
    fn arm_refusal_matches_the_hotkey_rules() {
        let (ctrl, _settings, path) = refusal_harness();

        // Nothing publishing: arming is refused, and says why.
        let refused = arm_refusal(&ctrl, 5_000).expect("offline arm is refused");
        assert_eq!(refused.0, "409 Conflict");
        assert!(
            refused.2.contains(crate::controller::NO_INGEST),
            "the reason has to reach the user: {}",
            refused.2
        );

        // Disarming is never refused - it frees the buffer, and OBS dying
        // mid-delay is exactly when someone reaches for it.
        assert!(arm_refusal(&ctrl, 0).is_none(), "disarm offline");

        // With a publisher, a sane delay goes through.
        ctrl.mark_ingest_alive_for_test();
        assert!(arm_refusal(&ctrl, 5_000).is_none());

        // Once the bitrate is measured, more delay than the buffer holds is
        // refused with the size it would need. 4 MB at 8 Mbps is under 4 s.
        ctrl.note_inbound_kbps_for_test(8_000);
        let too_big = arm_refusal(&ctrl, 600_000).expect("over capacity");
        assert_eq!(too_big.0, "409 Conflict");
        assert!(
            too_big.2.contains("too long for the buffer") && too_big.2.contains("Make it at least"),
            "the message has to read as a sentence: {}",
            too_big.2
        );
        assert!(
            !too_big.2.contains("  "),
            "no stray whitespace in a user-facing string: {}",
            too_big.2
        );

        let _ = std::fs::remove_file(&path);
    }

    /// The whitelist and the applier have to agree, in both directions, for
    /// every binding key. This is the pair that broke: `midi.<action>` was
    /// missing from both, so the dashboard's clear button reported success
    /// and changed nothing.
    #[test]
    fn binding_keys_are_settable_and_actually_applied() {
        for action in config::ACTIONS {
            let hotkey = format!("hotkey.{action}");
            let midi = format!("midi.{action}");
            assert!(is_settable_key(&hotkey), "{hotkey} must be settable");
            assert!(is_settable_key(&midi), "{midi} must be settable");

            let mut s = Settings::defaults();
            apply_field_str(&mut s, &hotkey, "ctrl+alt+d");
            apply_field_str(&mut s, &midi, "note:1:36");
            let hotkeys: Vec<(&str, String)> = s
                .hotkeys
                .entries()
                .iter()
                .map(|(a, combo)| (*a, combo.to_string()))
                .collect();
            let signatures: Vec<(&str, String)> = s
                .midi
                .entries()
                .iter()
                .map(|(a, sig)| (*a, sig.to_string()))
                .collect();
            for (bound_action, combo) in &hotkeys {
                let expected = if *bound_action == action {
                    "Ctrl+Alt+D"
                } else {
                    ""
                };
                assert_eq!(combo, expected, "{hotkey} landed on {bound_action}");
            }
            for (bound_action, sig) in &signatures {
                let expected = if *bound_action == action {
                    "note:1:36"
                } else {
                    ""
                };
                assert_eq!(sig, expected, "{midi} landed on {bound_action}");
            }

            // And the clear the × button sends must actually clear it.
            apply_field_str(&mut s, &hotkey, "");
            apply_field_str(&mut s, &midi, "");
            assert!(s.hotkeys.entries().iter().all(|(_, c)| c.is_empty()));
            assert!(s.midi.entries().iter().all(|(_, sig)| sig.is_empty()));
        }

        // Secrets and per-route fields stay out of this door.
        assert!(!is_settable_key("dock_token"));
        assert!(!is_settable_key("dashboard_password_hash"));
        assert!(!is_settable_key("configured"));
    }

    #[test]
    fn normalize_stream_format_rules() {
        // Vertical honored on non-Twitch platforms.
        assert_eq!(
            normalize_stream_format("youtube", Some("vertical")),
            "vertical"
        );
        assert_eq!(
            normalize_stream_format("kick", Some("vertical")),
            "vertical"
        );
        assert_eq!(
            normalize_stream_format("custom", Some("vertical")),
            "vertical"
        );
        // Twitch is always horizontal (native dual-canvas), even if the form
        // somehow carried "vertical".
        assert_eq!(
            normalize_stream_format("twitch", Some("vertical")),
            "horizontal"
        );
        // Everything else falls back to horizontal.
        assert_eq!(
            normalize_stream_format("youtube", Some("horizontal")),
            "horizontal"
        );
        assert_eq!(normalize_stream_format("youtube", None), "horizontal");
        assert_eq!(
            normalize_stream_format("youtube", Some("garbage")),
            "horizontal"
        );
    }

    /// One settable key in the save round trip below: what the form posts to
    /// set it, what the field then reads as, what the form posts to put it
    /// back, and how to read the field.
    struct SettableRow {
        key: &'static str,
        set: &'static str,
        reads_as: &'static str,
        reset: &'static str,
        read: fn(&Settings) -> String,
    }

    /// A form value, percent-encoded so `parse_form` hands the route exactly
    /// this string (a raw `+` in a hotkey would otherwise arrive as a space).
    fn form_encode(value: &str) -> String {
        value
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect()
    }

    /// Every key `POST /config` accepts, driven through the real handler, the
    /// config file, and `Settings::load`, then set back the same way.
    ///
    /// This is the regression class that kept recurring: a key missing from
    /// the whitelist, from `apply_field_str`, or from save/load is dropped
    /// without an error, and the dashboard shows "Saved" for a setting that
    /// reverts on the next launch (tracing_enabled, ingest_key and the MIDI
    /// clear button all shipped like that). Calling `apply_field_str` alone
    /// skipped the whitelist, so removing a key from it still passed.
    #[tokio::test]
    async fn every_settable_key_survives_post_config_save_and_load() {
        let rows: &[SettableRow] = &[
            SettableRow {
                key: "crash_protection.enabled",
                set: "on",
                reads_as: "true",
                reset: "off",
                read: |s| s.crash_protection.enabled.to_string(),
            },
            SettableRow {
                key: "delay_transition.enabled",
                set: "on",
                reads_as: "true",
                reset: "off",
                read: |s| s.delay_transition.enabled.to_string(),
            },
            SettableRow {
                key: "delay_transition.headline",
                set: "Be right back",
                reads_as: "Be right back",
                reset: "Going back in time",
                read: |s| s.delay_transition.headline.clone(),
            },
            SettableRow {
                key: "delay_transition.subline",
                set: "Grab a drink",
                reads_as: "Grab a drink",
                reset: "Back in a moment",
                read: |s| s.delay_transition.subline.clone(),
            },
            SettableRow {
                key: "delay_transition.catch_up",
                set: "on",
                reads_as: "true",
                reset: "off",
                read: |s| s.delay_transition.catch_up.to_string(),
            },
            SettableRow {
                key: "delay_transition.catch_up_headline",
                set: "Skipping ahead",
                reads_as: "Skipping ahead",
                reset: "Going back to the present",
                read: |s| s.delay_transition.catch_up_headline.clone(),
            },
            SettableRow {
                key: "delay_transition.catch_up_subline",
                set: "Back to live",
                reads_as: "Back to live",
                reset: "Catching up with the stream",
                read: |s| s.delay_transition.catch_up_subline.clone(),
            },
            SettableRow {
                key: "crash_protection.hold_secs",
                set: "45",
                reads_as: "45",
                reset: "120",
                read: |s| s.crash_protection.hold_secs.to_string(),
            },
            SettableRow {
                key: "ingest_port",
                set: "19350",
                reads_as: "19350",
                reset: "1935",
                read: |s| s.ingest_port.to_string(),
            },
            SettableRow {
                key: "ingest_bind_all",
                set: "on",
                reads_as: "true",
                reset: "false",
                read: |s| s.ingest_bind_all.to_string(),
            },
            SettableRow {
                key: "ingest_key",
                set: "loop_key-1",
                reads_as: "loop_key-1",
                reset: "",
                read: |s| s.ingest_key.clone(),
            },
            SettableRow {
                key: "web_port",
                set: "17799",
                reads_as: "17799",
                reset: "7799",
                read: |s| s.web_port.to_string(),
            },
            SettableRow {
                key: "web_bind_all",
                set: "1",
                reads_as: "true",
                reset: "",
                read: |s| s.web_bind_all.to_string(),
            },
            SettableRow {
                key: "buffer_mb",
                set: "640",
                reads_as: "640",
                reset: "500",
                read: |s| s.buffer_mb.to_string(),
            },
            SettableRow {
                key: "buffer_path",
                set: "loop-ring.buf",
                reads_as: "loop-ring.buf",
                reset: "./instantclone.buf",
                read: |s| s.buffer_path.display().to_string(),
            },
            SettableRow {
                key: "overlays_dir",
                set: "loop-overlays",
                reads_as: "loop-overlays",
                reset: "./overlays",
                read: |s| s.overlays_dir.display().to_string(),
            },
            SettableRow {
                key: "tracing_enabled",
                set: "true",
                reads_as: "true",
                reset: "false",
                read: |s| s.tracing_enabled.to_string(),
            },
            // A checkbox posts "on" when ticked; it must read as true.
            SettableRow {
                key: "auto_arm_on_connect",
                set: "on",
                reads_as: "true",
                reset: "off",
                read: |s| s.auto_arm_on_connect.to_string(),
            },
            SettableRow {
                key: "auto_activate_when_ready",
                set: "true",
                reads_as: "true",
                reset: "0",
                read: |s| s.auto_activate_when_ready.to_string(),
            },
            SettableRow {
                key: "auto_arm_delay_ms",
                set: "30000",
                reads_as: "30000",
                reset: "15000",
                read: |s| s.auto_arm_delay_ms.to_string(),
            },
            SettableRow {
                key: "update_check_enabled",
                set: "false",
                reads_as: "false",
                reset: "true",
                read: |s| s.update_check_enabled.to_string(),
            },
            SettableRow {
                key: "update_tray_notify",
                set: "off",
                reads_as: "false",
                reset: "true",
                read: |s| s.update_tray_notify.to_string(),
            },
            SettableRow {
                key: "tray_color",
                set: "2",
                reads_as: "2",
                reset: "0",
                read: |s| s.tray_color.to_string(),
            },
            SettableRow {
                key: "open_dashboard_on_launch",
                set: "off",
                reads_as: "false",
                reset: "on",
                read: |s| s.open_dashboard_on_launch.to_string(),
            },
            SettableRow {
                key: "ui_language",
                set: "es",
                reads_as: "es",
                reset: "auto",
                read: |s| s.ui_language.clone(),
            },
            SettableRow {
                key: "midi_device",
                set: "LoopDevice",
                reads_as: "LoopDevice",
                reset: "",
                read: |s| s.midi_device.clone(),
            },
            SettableRow {
                key: "twitch_client_id",
                set: " abcdefghij0123456789klmnopqrst ",
                reads_as: "abcdefghij0123456789klmnopqrst",
                reset: "",
                read: |s| s.twitch_client_id.clone(),
            },
        ];

        // The table and the whitelist must list the same keys, so a new
        // settable key cannot skip this test and a dropped one cannot hide.
        for key in SETTABLE_KEYS {
            assert!(
                rows.iter().any(|r| r.key == *key),
                "{key} is settable but has no row here - add one"
            );
        }
        for row in rows {
            assert!(is_settable_key(row.key), "{} is not settable", row.key);
        }

        let defaults = Settings::defaults();
        for row in rows {
            // Precondition: the new value differs from the default, or the
            // round trip would pass on a key that never landed.
            assert_ne!(
                (row.read)(&defaults),
                row.reads_as,
                "{}: pick a non-default",
                row.key
            );
        }

        // Every binding, too: `hotkey.<action>` and `midi.<action>`, each
        // action on its own key and note.
        let bindings: Vec<(String, String, String)> = config::ACTIONS
            .iter()
            .enumerate()
            .flat_map(|(i, action)| {
                let letter = char::from(b'A' + i as u8);
                [
                    (
                        action.to_string(),
                        format!("hotkey.{action}"),
                        format!("Ctrl+Alt+{letter}"),
                    ),
                    (
                        action.to_string(),
                        format!("midi.{action}"),
                        format!("note:1:{}", 36 + i),
                    ),
                ]
            })
            .collect();

        let live = Live::new(Settings::defaults());
        let post = |pairs: Vec<(String, String)>| {
            pairs
                .iter()
                .map(|(k, v)| format!("{k}={}", form_encode(v)))
                .collect::<Vec<_>>()
                .join("&")
        };

        let set_body = post(
            rows.iter()
                .map(|r| (r.key.to_string(), r.set.to_string()))
                .chain(bindings.iter().map(|(_, k, v)| (k.clone(), v.clone())))
                .collect(),
        );
        let (status, _, body) =
            post_config(&set_body, &live.ctrl, &live.settings, &live.cfg_path).await;
        assert_eq!(status, "200 OK", "{body}");
        let loaded = Settings::load(&live.cfg_path).expect("config was written");
        for row in rows {
            assert_eq!((row.read)(&loaded), row.reads_as, "{} after load", row.key);
            assert_eq!(
                (row.read)(&live.settings.borrow()),
                row.reads_as,
                "{} live",
                row.key
            );
        }
        for (action, key, value) in &bindings {
            let bound = if key.starts_with("hotkey.") {
                loaded.hotkeys.entries()
            } else {
                loaded.midi.entries()
            };
            let got = bound
                .iter()
                .find(|(a, _)| *a == action.as_str())
                .map(|(_, v)| *v);
            assert_eq!(got, Some(value.as_str()), "{key} after load");
        }

        let reset_body = post(
            rows.iter()
                .map(|r| (r.key.to_string(), r.reset.to_string()))
                .chain(bindings.iter().map(|(_, k, _)| (k.clone(), String::new())))
                .collect(),
        );
        let (status, _, body) =
            post_config(&reset_body, &live.ctrl, &live.settings, &live.cfg_path).await;
        assert_eq!(status, "200 OK", "{body}");
        let loaded = Settings::load(&live.cfg_path).expect("config was written");
        for row in rows {
            assert_eq!(
                (row.read)(&loaded),
                (row.read)(&defaults),
                "{} back to default",
                row.key
            );
        }
        assert!(loaded.hotkeys.entries().iter().all(|(_, c)| c.is_empty()));
        assert!(loaded.midi.entries().iter().all(|(_, m)| m.is_empty()));
    }

    /// A video preview that a newer one from the same editor replaced while
    /// it waited is never encoded; other editors' previews are untouched.
    #[test]
    fn a_replaced_preview_gives_its_turn_away() {
        let queue = PreviewQueue::new();
        let older = queue.ticket(Some("transition"));
        let crash = queue.ticket(Some("crash"));
        let newer = queue.ticket(Some("transition"));
        let unnamed = queue.ticket(None);
        assert!(queue.turn(older).is_none(), "replaced: skipped");
        assert!(queue.turn(newer).is_some(), "the newest draws");
        assert!(queue.turn(crash).is_some(), "another editor's stays");
        assert!(
            queue.turn(unnamed).is_some(),
            "no editor named: never replaced"
        );
    }

    #[test]
    fn crash_protection_preview_applies_unsaved_edits() {
        let saved = crate::crash_protection::CrashProtection::default();
        let image = |query: &str| {
            let (content_type, bytes) =
                crash_protection_preview(query, &saved, false).expect("a still");
            assert_eq!(content_type, "image/png", "{query}");
            bytes
        };
        let landscape = image("");
        let arcade = image("crash_protection.theme=arcade");
        let vertical = image("orientation=vertical");
        // PNG: width and height sit big-endian at bytes 16 and 20.
        let size = |png: &[u8]| {
            let read = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
            (read(16), read(20))
        };
        assert_eq!(&landscape[1..4], b"PNG");
        assert_ne!(landscape, arcade, "query edits reach the render");
        assert_eq!(size(&vertical), (540, 960));
        let thumb = image("size=thumb");
        assert_eq!(size(&thumb), (384, 216));
        assert_eq!(size(&image("size=full")), (1920, 1080));
        assert_ne!(
            image("phase=0.1"),
            image("phase=0.6"),
            "phase picks the moment"
        );
        // The video preview: an MP4, starting with its ftyp box.
        for theme in ["halo", "whisper"] {
            let query = format!("crash_protection.theme={theme}&size=thumb&format=mp4");
            for is_live in [false, true] {
                let (content_type, video) =
                    crash_protection_preview(&query, &saved, is_live).expect("a video");
                assert_eq!(content_type, "video/mp4", "{theme}");
                assert_eq!(&video[4..8], b"ftyp", "{theme}");
            }
        }
        // The delay transition's words name an example delay.
        let named =
            image("crash_protection.headline=Loading%20a%20%7Bdelay%7D%20delay&delay=60000");
        let written = image("crash_protection.headline=Loading%20a%201%20min%20delay");
        assert_eq!(named, written, "{{delay}} written out");
        for preview_only in ["orientation", "size", "phase", "format", "delay", "slot"] {
            assert!(
                !is_settable_key(preview_only),
                "preview-only params never persist"
            );
        }
    }

    #[test]
    fn a_delay_hotkey_cannot_take_an_integrations_key() {
        use crate::integrations::model::Trigger;
        let mut s = Settings::defaults();
        let mut clip = crate::integrations::presets::build("clip_button", "c".into(), "").unwrap();
        clip.enabled = true;
        clip.handlers[0].trigger = Trigger::Shortcut {
            hotkey: "Ctrl+Alt+K".into(),
            midi: String::new(),
            token: String::new(),
            only_live: false,
        };
        s.integrations.push(clip);
        let form = config::parse_form("hotkey.cut=ctrl%2Balt%2Bk");
        apply_field_str(&mut s, "hotkey.cut", "ctrl+alt+k");
        let refused = binding_taken_by_integration(&form, &s).unwrap();
        assert!(refused.contains("Clip button"), "{refused}");
        // A form that doesn't touch that binding isn't refused for it.
        assert!(binding_taken_by_integration(&config::parse_form("buffer_mb=300"), &s).is_none());
        // A pad bound for any device overlaps the same pad on one deck.
        s.integrations[0].handlers[0].trigger = Trigger::Shortcut {
            hotkey: String::new(),
            midi: "note:1:36".into(),
            token: String::new(),
            only_live: false,
        };
        apply_field_str(&mut s, "midi.arm", "note:1:36@Deck A");
        let form = config::parse_form("midi.arm=note%3A1%3A36%40Deck%20A");
        assert!(binding_taken_by_integration(&form, &s).is_some());
    }

    #[test]
    fn apply_field_str_reads_crash_protection_fields() {
        let mut s = crate::config::Settings::defaults();
        assert!(is_settable_key("crash_protection.enabled"));
        apply_field_str(&mut s, "crash_protection.enabled", "on");
        apply_field_str(&mut s, "crash_protection.theme", "arcade");
        apply_field_str(&mut s, "crash_protection.hold_secs", "45");
        assert!(s.crash_protection.enabled);
        assert_eq!(
            s.crash_protection.theme,
            crate::crash_protection::SlateTheme::Arcade
        );
        assert_eq!(s.crash_protection.hold_secs, 45);
    }

    /// A value that isn't a number leaves the field alone, so a hand-edited
    /// form doesn't reset the delay to zero.
    #[test]
    fn apply_field_str_ignores_a_garbage_number() {
        let mut s = crate::config::Settings::defaults();
        let before = s.auto_arm_delay_ms;
        apply_field_str(&mut s, "auto_arm_delay_ms", "not-a-number");
        assert_eq!(s.auto_arm_delay_ms, before);
    }

    /// Only a colour the tray icon comes in can be picked.
    #[test]
    fn apply_field_str_ignores_a_tray_colour_outside_the_list() {
        let mut s = crate::config::Settings::defaults();
        apply_field_str(&mut s, "tray_color", "2");
        assert_eq!(s.tray_color, 2);
        apply_field_str(&mut s, "tray_color", "9");
        apply_field_str(&mut s, "tray_color", "purple");
        assert_eq!(s.tray_color, 2);
    }

    // ── OBS multitrack-config proxy helpers ──────────────────────
    //
    // The proxy path forwards OBS's POST to Twitch with our
    // destination's stream key swapped in, then rewrites the response
    // to point the multi-track ingest at us. Both string helpers run
    // without a JSON parser, so they're easy to get subtly wrong -
    // these tests pin down the invariants we depend on.

    #[test]
    fn replace_auth_field_swaps_value_in_typical_obs_body() {
        // OBS's actual payload has many top-level keys before/after
        // `authentication`. Verify our string ops cope with both
        // orderings and don't touch sibling fields.
        let body = r#"{"authentication":"live_typed_in_obs","capabilities":{"cpu":{"name":"AMD"}},"client":{"name":"obs-studio"}}"#;
        let patched = replace_auth_field(body, "live_real_twitch_key").unwrap();
        assert!(patched.contains(r#""authentication":"live_real_twitch_key""#));
        assert!(!patched.contains("live_typed_in_obs"));
        // Sibling keys must survive untouched.
        assert!(patched.contains(r#""capabilities":{"cpu":{"name":"AMD"}}"#));
        assert!(patched.contains(r#""client":{"name":"obs-studio"}"#));
    }

    #[test]
    fn replace_auth_field_tolerates_whitespace_around_colon() {
        // OBS's encoder formats with `"key": "value"` indent; some
        // libs emit compact `"key":"value"` instead. Both must work.
        let indented = r#"{ "authentication" : "old" , "x": 1 }"#;
        let patched = replace_auth_field(indented, "new").unwrap();
        assert!(patched.contains(r#""new""#));
        assert!(!patched.contains(r#""old""#));
    }

    #[test]
    fn replace_auth_field_returns_none_when_absent() {
        // If OBS ever changes their schema and drops `authentication`,
        // we must NOT silently emit a half-modified body that Twitch
        // accepts but with wrong values. `None` triggers the static
        // fallback at the caller.
        let body = r#"{"client":"obs-studio"}"#;
        assert!(replace_auth_field(body, "x").is_none());
    }

    #[test]
    fn offer_only_h264_narrows_the_codecs_obs_offers() {
        // OBS 32 serialises the request with nlohmann (compact, keys sorted).
        let body = r#"{"client":{"name":"obs-studio","supported_codecs":["av1","h265","h264"],"version":"32.2.2"},"preferences":{"canvases":[{"width":1080}]}}"#;
        assert_eq!(
            offer_only_h264(body).unwrap(),
            r#"{"client":{"name":"obs-studio","supported_codecs":["h264"],"version":"32.2.2"},"preferences":{"canvases":[{"width":1080}]}}"#
        );
        let spaced = r#"{"client": {"supported_codecs" : [ "h265", "h264" ] }}"#;
        assert_eq!(
            offer_only_h264(spaced).unwrap(),
            r#"{"client": {"supported_codecs" : ["h264"] }}"#
        );
    }

    #[test]
    fn offer_only_h264_leaves_requests_it_cannot_narrow() {
        // No list, no H.264 in it, or a list that isn't an array: Twitch
        // must still get a request, so the caller keeps the original.
        assert!(offer_only_h264(r#"{"client":{"name":"obs-studio"}}"#).is_none());
        assert!(offer_only_h264(r#"{"client":{"supported_codecs":["h265"]}}"#).is_none());
        assert!(offer_only_h264(r#"{"supported_codecs":"h264","x":["h264"]}"#).is_none());
    }

    #[test]
    fn only_a_horizontal_destination_besides_twitch_narrows_the_codecs() {
        let dest = |platform: &str, enabled: bool, format: &str| config::Destination {
            id: platform.into(),
            name: platform.into(),
            enabled,
            platform: platform.into(),
            stream_key: "k".into(),
            custom_egress_url: String::new(),
            twitch_ingest: String::new(),
            youtube_ingest: String::new(),
            vod_audio: false,
            vod_audio_inject_eb: false,
            stream_format: format.into(),
            audio_track: "auto".into(),
            key_platform: String::new(),
        };
        let twitch = dest("twitch", true, "horizontal");
        let test_sink = dest("sink", true, "horizontal");
        let kick = dest("kick", true, "horizontal");
        let kick_off = dest("kick", false, "horizontal");
        let tiktok = dest("restream", true, "vertical");
        let second_twitch = config::Destination {
            stream_key: "other-account".into(),
            ..twitch.clone()
        };
        assert!(!feeds_main_track_beyond_twitch(
            &[twitch.clone(), test_sink],
            "k"
        ));
        assert!(!feeds_main_track_beyond_twitch(
            &[twitch.clone(), kick_off],
            "k"
        ));
        assert!(!feeds_main_track_beyond_twitch(
            &[twitch.clone(), tiktok],
            "k"
        ));
        assert!(feeds_main_track_beyond_twitch(
            &[twitch.clone(), second_twitch],
            "k"
        ));
        assert!(feeds_main_track_beyond_twitch(&[twitch, kick], "k"));
    }

    #[test]
    fn rewrite_url_templates_replaces_every_endpoint() {
        // Twitch returns multiple `ingest_endpoints` for regional
        // load-balancing. Every one of them must end up pointing at
        // our localhost ingest - missing even one leaves a chance
        // OBS picks a Twitch URL and bypasses our proxy.
        let response = r#"{"ingest_endpoints":[{"url_template":"rtmps://fra.contribute.live-video.net/app/{stream_key}"},{"url_template":"rtmps://jfk.contribute.live-video.net/app/{stream_key}"}]}"#;
        let rewritten = rewrite_url_templates(response, "rtmp://127.0.0.1:1935/live/{stream_key}");
        assert_eq!(rewritten.matches("contribute.live-video.net").count(), 0);
        assert_eq!(
            rewritten
                .matches("rtmp://127.0.0.1:1935/live/{stream_key}")
                .count(),
            2
        );
    }

    #[test]
    fn rewrite_url_templates_preserves_unrelated_fields() {
        // The function must not corrupt other fields that happen to
        // contain `url_template` as a substring of their value (e.g.
        // a `"description": "url_template is the field..."`).
        // Our matcher requires the full quoted `"url_template"` key
        // marker, so adjacent text is safe.
        let response = r#"{"description":"see url_template","ingest_endpoints":[{"url_template":"rtmp://old"}]}"#;
        let rewritten = rewrite_url_templates(response, "rtmp://new");
        assert!(rewritten.contains(r#""description":"see url_template""#));
        assert!(rewritten.contains(r#""rtmp://new""#));

        // The sharper decoy: a VALUE that is exactly "url_template", quotes
        // and all. Only a key is followed by a colon; the matcher used to take
        // the next field's value for this one's and drop the key in between.
        let response = r#"{"note":"url_template","keep":"rtmp://decoy","ingest_endpoints":[{"url_template":"rtmp://old"}]}"#;
        let rewritten = rewrite_url_templates(response, "rtmp://new");
        assert!(
            rewritten.contains(r#""note":"url_template","keep":"rtmp://decoy""#),
            "{rewritten}"
        );
        assert_eq!(rewritten.matches("rtmp://new").count(), 1, "{rewritten}");
        assert!(!rewritten.contains("rtmp://old"), "{rewritten}");

        // A non-string value is not a URL to replace either.
        let response = r#"{"url_template":null,"keep":"rtmp://decoy"}"#;
        assert_eq!(rewrite_url_templates(response, "rtmp://new"), response);
    }

    #[test]
    fn rewrite_url_templates_handles_zero_matches_gracefully() {
        // If Twitch ever changes the response shape, the function
        // must return the input verbatim rather than corrupt it.
        let response = r#"{"ingest_endpoints":[]}"#;
        let rewritten = rewrite_url_templates(response, "rtmp://new");
        assert_eq!(rewritten, response);
    }

    #[test]
    fn obs_browser_sources_are_told_apart() {
        let obs = "GET /alerts-events HTTP/1.1
User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64)                    AppleWebKit/537.36 (KHTML, like Gecko) Chrome/127.0.0.0 Safari/537.36 OBS/32.2.2
";
        assert!(from_obs_browser(obs));
        let chrome = "GET /alerts-events HTTP/1.1
user-agent: Mozilla/5.0 Chrome/141.0 Safari/537.36
";
        assert!(!from_obs_browser(chrome));
        assert!(!from_obs_browser(
            "GET /alerts-events HTTP/1.1
"
        ));
    }

    /// `/overlay` needs no auth, and its `lang` is written into the page's
    /// own `<html lang="...">`. An unvalidated value there is reflected XSS
    /// on our own origin: script that runs there passes the same-origin CSRF
    /// check, so it can read the stream key or repoint the egress. Both
    /// query parameters are allow-listed; neither is escaped and reflected.
    #[test]
    fn overlay_query_parameters_cannot_reach_the_page() {
        for probe in [
            r#"en"><script>alert(1)</script>"#,
            r#"en" onload="evil()"#,
            "../../etc/passwd",
            "<img src=x onerror=y>",
            "en'",
        ] {
            let enc: String = probe
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_string()
                    } else {
                        format!("%{:02X}", c as u32)
                    }
                })
                .collect();
            for key in ["lang", "style"] {
                let html = overlay_html(&format!("{key}={enc}"));
                assert!(
                    !html.contains(probe),
                    "{key}={probe:?} was reflected into the page"
                );
                assert!(
                    !html.contains("<script>alert"),
                    "{key}={probe:?} injected a script tag"
                );
            }
        }

        // The languages we do have strings for still work.
        assert!(overlay_html("lang=es").contains(r#"<html lang="es""#));
        assert!(
            overlay_html("lang=zz").contains(r#"<html lang="en""#),
            "unknown falls back"
        );
    }

    #[test]
    fn redact_url_hides_long_keys() {
        let redacted = redact_url("rtmp://live.twitch.tv/app/live_123456789_abcdefgh");
        assert!(redacted.starts_with("rtmp://live.twitch.tv/app/"));
        assert!(redacted.contains("…"));
        assert!(
            !redacted.contains("live_123456789_abcdefgh"),
            "the actual key must not appear in the redacted form"
        );
    }

    #[test]
    fn redact_url_leaves_short_keys_alone() {
        // < 12 char tail isn't worth redacting (probably a fake/test key).
        let url = "rtmp://my.server/live/short";
        assert_eq!(redact_url(url), url);
    }

    // ── HTTP request-head parsing ────────────────────────────────────

    /// A malformed body length must not read as "no body".
    ///
    /// Every POST route takes its arguments from the body, and several treat
    /// an absent argument as an instruction: `POST /arm` with no `ms` is a
    /// disarm. So `parse().unwrap_or(0)` meant a merely corrupt request did
    /// not fail - it dropped the streamer's delay. Found by fuzzing the live
    /// HTTP surface, which got a 200 for `Content-Length: -5`.
    #[test]
    fn an_unreadable_body_length_is_refused_not_guessed() {
        let bad = [
            ("POST /arm HTTP/1.1\r\nContent-Length: -5\r\n", "negative"),
            (
                "POST /arm HTTP/1.1\r\nContent-Length: abc\r\n",
                "not a number",
            ),
            ("POST /arm HTTP/1.1\r\nContent-Length: \r\n", "empty"),
            (
                "POST /arm HTTP/1.1\r\nContent-Length: 12x\r\n",
                "trailing junk",
            ),
            (
                "POST /arm HTTP/1.1\r\nContent-Length: 5\r\nContent-Length: 9\r\n",
                "two that disagree - the request-smuggling shape",
            ),
            (
                "POST /arm HTTP/1.1\r\nTransfer-Encoding: chunked\r\n",
                "an encoding we do not implement",
            ),
        ];
        for (head, why) in bad {
            let (_, _, len) = parse_request_head(head);
            assert_eq!(len, None, "{why} must be refused, not read as empty");
        }
    }

    /// The ordinary shapes still work. A POST with no body is normal, and two
    /// Content-Length headers that agree are merely redundant.
    #[test]
    fn ordinary_body_lengths_still_parse() {
        for (head, want, why) in [
            (
                "POST /x HTTP/1.1\r\nContent-Length: 0\r\n",
                Some(0),
                "explicit zero",
            ),
            (
                "POST /x HTTP/1.1\r\nHost: y\r\n",
                Some(0),
                "absent is a real zero",
            ),
            ("GET / HTTP/1.1\r\nHost: y\r\n", Some(0), "GET with no body"),
            (
                "POST /x HTTP/1.1\r\nContent-Length: 7\r\nContent-Length: 7\r\n",
                Some(7),
                "duplicates that agree",
            ),
            (
                "POST /x HTTP/1.1\r\nTransfer-Encoding: identity\r\n",
                Some(0),
                "identity is the no-op encoding",
            ),
        ] {
            let (_, _, len) = parse_request_head(head);
            assert_eq!(len, want, "{why}");
        }
    }

    #[test]
    fn parse_request_head_extracts_method_path_and_length() {
        let head = "POST /arm?x=1 HTTP/1.1\r\n\
                    Host: 127.0.0.1:7799\r\n\
                    Content-Length: 42\r\n\
                    Connection: close\r\n";
        let (method, path, len) = parse_request_head(head);
        assert_eq!(method, "POST");
        assert_eq!(path, "/arm?x=1");
        assert_eq!(len, Some(42));
    }

    #[test]
    fn parse_request_head_is_case_insensitive_on_header_name() {
        let head = "POST /x HTTP/1.1\r\ncontent-length: 7\r\n";
        let (_, _, len) = parse_request_head(head);
        assert_eq!(len, Some(7));
    }

    #[test]
    fn parse_origin_host_pulls_both_headers() {
        let head = "POST / HTTP/1.1\r\n\
                    Host: 127.0.0.1:7799\r\n\
                    Origin: http://127.0.0.1:7799\r\n";
        let (o, h) = parse_origin_host(head);
        assert_eq!(o, "http://127.0.0.1:7799");
        assert_eq!(h, "127.0.0.1:7799");
    }

    // ── CSRF policy ──────────────────────────────────────────────────

    #[test]
    fn programs_need_a_password_once_the_dashboard_is_on_the_network() {
        let head = "POST /integrations/save HTTP/1.1\r\nHost: 127.0.0.1:7799\r\n";
        let proxied = "POST /integrations/save HTTP/1.1\r\nHost: 127.0.0.1:7799\r\nX-Forwarded-For: 203.0.113.9\r\n";
        let mut s = Settings::defaults();
        assert!(
            may_set_up_local_steps(&s, "127.0.0.1", head),
            "closed to the network"
        );
        assert!(
            !may_set_up_local_steps(&s, "127.0.0.1", proxied),
            "a proxy on this PC"
        );
        s.web_bind_all = true;
        assert!(
            !may_set_up_local_steps(&s, "127.0.0.1", head),
            "open to the network, even from this PC"
        );
        assert!(!may_set_up_local_steps(&s, "192.168.1.50", head));
        s.web_bind_all = false;
        let forwarded = "POST /integrations/save HTTP/1.1\r\nHost: 192.168.1.20:8080\r\n";
        assert!(
            !may_set_up_local_steps(&s, "127.0.0.1", forwarded),
            "a port forwarder"
        );
        let own =
            "POST /integrations/save HTTP/1.1\r\nHost: 127.0.0.1:7799\r\nVia: 1.1 instantclone\r\n";
        assert!(
            !may_set_up_local_steps(&s, "127.0.0.1", own),
            "a web request step"
        );
        let localhost = "POST /integrations/save HTTP/1.1\r\nHost: localhost:7799\r\n";
        assert!(may_set_up_local_steps(&s, "127.0.0.1", localhost));
        s.dashboard_password_hash = "pbkdf2$1000$c2FsdA$aGFzaA".into();
        assert!(
            may_set_up_local_steps(&s, "192.168.1.50", head),
            "a password"
        );
    }

    /// A request that changes something must come from our own page, or
    /// from a tool that sends no Origin at all.
    #[test]
    fn only_our_own_page_may_send_a_changing_request() {
        const HOST: &str = "127.0.0.1:7799";
        for (method, origin, allowed, why) in [
            // GETs only read: never gated.
            ("GET", "", true, "a GET"),
            ("GET", "https://evil.com", true, "a GET from anywhere"),
            // CLI tools and a Stream Deck send no Origin: they keep working.
            ("POST", "", true, "a POST with no Origin"),
            ("POST", "http://127.0.0.1:7799", true, "our own page"),
            // The real attack: a tab on evil.com fetching our local API.
            ("POST", "https://evil.com", false, "another site"),
            ("POST", "null", false, "a sandboxed page"),
            (
                "POST",
                "http://127.0.0.1:8080",
                false,
                "another app on this PC",
            ),
            (
                "POST",
                "http://127.0.0.1:7799.evil.com",
                false,
                "a host that only starts like ours",
            ),
        ] {
            assert_eq!(allow_csrf(method, "/stop", origin, HOST), allowed, "{why}");
        }
        assert!(allow_csrf("GET", "/", "", ""), "a GET with no Host either");
    }

    /// A web call hook answers pages on other origins, such as an overlay
    /// OBS loads from a file; its secret path is what authenticates it.
    #[test]
    fn a_hook_accepts_a_post_from_any_page() {
        const HOST: &str = "127.0.0.1:7799";
        for origin in ["null", "http://absolute", "https://evil.com"] {
            assert!(allow_csrf("POST", "/hooks/x", origin, HOST), "{origin}");
            assert!(
                allow_csrf("POST", "/hooks/x?user=a", origin, HOST),
                "{origin} with a query"
            );
            assert!(
                !allow_csrf("POST", "/stop", origin, HOST),
                "control: {origin}"
            );
            assert!(
                !allow_csrf("POST", "/hooks", origin, HOST),
                "no token: {origin}"
            );
            assert!(
                !allow_csrf("PUT", "/hooks/x", origin, HOST),
                "only POST: {origin}"
            );
        }
    }

    // ── Misc helpers ─────────────────────────────────────────────────

    #[test]
    fn find_subslice_finds_header_terminator() {
        let buf = b"GET / HTTP/1.1\r\nHost: x\r\n\r\nBODY";
        let idx = find_subslice(buf, b"\r\n\r\n").unwrap();
        assert_eq!(&buf[idx..idx + 4], b"\r\n\r\n");
        assert_eq!(&buf[idx + 4..], b"BODY");
    }

    #[test]
    fn find_subslice_returns_none_when_absent() {
        assert!(find_subslice(b"abc", b"xy").is_none());
    }

    // ── `configured` first-run latch ─────────────────────────────────
    //
    // `has_streamable_dest` is the sole condition that raises the
    // `configured` latch. If it ever counted a disabled or key-less
    // destination as streamable - or missed a real one - the toggle/upsert
    // handlers would flip `configured` wrongly and bounce users into (or out
    // of) the first-run wizard. This pins the exact contract.

    fn twitch_dest(enabled: bool, stream_key: &str) -> crate::config::Destination {
        crate::config::Destination {
            id: "d1".into(),
            name: "Main".into(),
            enabled,
            platform: "twitch".into(),
            stream_key: stream_key.into(),
            custom_egress_url: String::new(),
            twitch_ingest: String::new(),
            youtube_ingest: String::new(),
            vod_audio: false,
            vod_audio_inject_eb: false,
            stream_format: String::new(),
            audio_track: "auto".into(),
            key_platform: String::new(),
        }
    }

    /// The vertical track takes the streamer's own encoder only when every
    /// enabled vertical destination plays its codec; one that doesn't (or an
    /// unknown encoder) means H.264 for the whole vertical track.
    #[test]
    fn the_vertical_track_uses_the_streamers_codec_only_where_it_plays() {
        let hevc = crate::local_eb_config::TrackEncoder {
            encoder_type: "h265_texture_amf".into(),
            settings_json: "{}".into(),
        };
        let own = Some(&hevc);
        let to = |dests: &[crate::config::Destination]| own_encoder_for_vertical(own, dests);
        assert!(
            to(&[vertical_dest("youtube", true)]).is_some(),
            "YouTube plays HEVC"
        );
        assert!(to(&[vertical_dest("youtube", true), vertical_dest("kick", true)]).is_none());
        assert!(
            to(&[vertical_dest("youtube", true), vertical_dest("kick", false)]).is_some(),
            "a disabled destination doesn't hold the codec back"
        );
        assert!(
            to(&[vertical_dest("custom", true)]).is_none(),
            "unknown server"
        );
        let h264 = crate::local_eb_config::TrackEncoder {
            encoder_type: "h264_texture_amf".into(),
            settings_json: "{}".into(),
        };
        let kick_only = [vertical_dest("kick", true)];
        assert!(
            own_encoder_for_vertical(Some(&h264), &kick_only).is_some(),
            "the streamer's own H.264 plays everywhere"
        );
        assert!(own_encoder_for_vertical(None, &kick_only).is_none());
    }

    fn vertical_dest(platform: &str, enabled: bool) -> crate::config::Destination {
        crate::config::Destination {
            platform: platform.into(),
            stream_format: "vertical".into(),
            enabled,
            ..twitch_dest(true, "key")
        }
    }

    /// OBS's Additional canvas is encoded only while an enabled destination
    /// streams vertical; otherwise it is a whole encode nobody receives.
    #[test]
    fn the_additional_canvas_is_encoded_only_for_a_vertical_destination() {
        use crate::local_eb_config::ObsCanvas;
        let at = |width, height| ObsCanvas {
            width,
            height,
            fps_num: 60,
            fps_den: 1,
        };
        let offered = [at(2560, 1440), at(1080, 1920)];
        let horizontal_only = [twitch_dest(true, "key")];
        assert_eq!(canvases_to_encode(&offered, &horizontal_only).len(), 1);
        assert_eq!(
            canvases_to_encode(&offered, &[]).len(),
            1,
            "no destinations"
        );
        let off = [vertical_dest("youtube", false)];
        assert_eq!(canvases_to_encode(&offered, &off).len(), 1, "disabled");
        let twitch_set_vertical = [crate::config::Destination {
            stream_format: "vertical".into(),
            ..twitch_dest(true, "key")
        }];
        assert_eq!(
            canvases_to_encode(&offered, &twitch_set_vertical).len(),
            1,
            "Twitch never takes the vertical feed from here"
        );
        let on = [twitch_dest(true, "key"), vertical_dest("kick", true)];
        assert_eq!(canvases_to_encode(&offered, &on), offered.to_vec());
        assert!(canvases_to_encode(&[], &on).is_empty());
    }

    /// End to end past OBS's files: the streamer's own HEVC settings, and a
    /// vertical destination. YouTube plays HEVC, so the vertical track is
    /// the streamer's encoder at the main track's quality per pixel; Kick
    /// doesn't, so it is InstantClone's H.264 at that same bitrate. The main
    /// track is the streamer's untouched either way.
    #[test]
    fn a_vertical_destination_gets_the_streamers_codec_only_if_it_plays_it() {
        use crate::local_eb_config::{build, parse_canvases, StreamerSettings, TrackEncoder};
        let own_settings = r#"{"bitrate":6000,"rate_control":"CBR","preset":"quality"}"#;
        let streamer = StreamerSettings {
            encoder: Some(TrackEncoder {
                encoder_type: "h265_texture_amf".into(),
                settings_json: own_settings.into(),
            }),
            bitrate_kbps: 6000,
            rescale: None,
        };
        let request = r#"{"preferences":{"canvases":[
            {"width":2560,"height":1440,"framerate":{"numerator":60,"denominator":1}},
            {"width":1080,"height":1920,"framerate":{"numerator":60,"denominator":1}}]}}"#;
        let choice = EncoderChoice {
            family: "amd",
            id: "h264_texture_amf",
            reason: String::new(),
        };
        let config_for = |vertical: &str| {
            let dests = [vertical_dest(vertical, true)];
            let canvases = canvases_to_encode(&parse_canvases(request), &dests);
            let own = streamer.encoder.as_ref();
            let vertical_own = own_encoder_for_vertical(own, &dests);
            let (config, _) = build(&canvases, 10_000, Some(&streamer), 1935, |kbps| {
                picked_encoder(vertical_own, &choice, kbps)
            })
            .expect("canvases were sent");
            assert!(crate::config::is_valid_json(&config), "{config}");
            config
        };

        let youtube = config_for("youtube");
        assert!(youtube.contains(r#""type":"h265_texture_amf","width":2560"#));
        assert!(
            youtube.contains(own_settings),
            "main track untouched: {youtube}"
        );
        assert!(
            youtube.contains(r#""type":"h265_texture_amf","width":1080"#),
            "{youtube}"
        );
        assert!(youtube.contains(r#"{"bitrate":3375,"rate_control":"CBR","preset":"quality"}"#));

        let kick = config_for("kick");
        assert!(kick.contains(own_settings), "main track untouched: {kick}");
        assert!(
            kick.contains(r#""type":"h264_texture_amf","width":1080"#),
            "{kick}"
        );
        assert!(kick.contains(r#""bitrate":3375"#), "{kick}");
    }

    fn settings_with_dests(dests: Vec<crate::config::Destination>) -> Settings {
        let mut s = Settings::defaults();
        s.destinations = dests;
        s
    }

    #[test]
    fn has_streamable_dest_requires_enabled_and_addressable() {
        // No destinations at all: not streamable.
        assert!(!has_streamable_dest(&settings_with_dests(vec![])));
        // Enabled + real stream key: streamable.
        assert!(has_streamable_dest(&settings_with_dests(vec![
            twitch_dest(true, "livekey123")
        ])));
        // Disabled, even with a key: does NOT count - toggling the last
        // destination off must not make setup look incomplete.
        assert!(!has_streamable_dest(&settings_with_dests(vec![
            twitch_dest(false, "livekey123")
        ])));
        // Enabled but no key: not addressable yet, so not streamable.
        assert!(!has_streamable_dest(&settings_with_dests(vec![
            twitch_dest(true, "")
        ])));
    }

    /// The latch through the real settings handler: a completed setup whose
    /// only destination is now disabled saves an unrelated setting, and must
    /// stay configured (no wizard reopen); a fresh install saving a usable
    /// destination through the wizard fields must become configured.
    ///
    /// `post_destination_toggle` and `post_destination_delete` carry the same
    /// latch but are not driven here: both call `reconcile_obs_vod_files`,
    /// which rewrites the developer's real OBS `user.ini` (it has no test
    /// seam), and a test must never flip someone's VOD-track flag.
    #[tokio::test]
    async fn arming_by_hand_keeps_the_default_delay() {
        let mut s = Settings::defaults();
        s.auto_arm_delay_ms = 30_000;
        let live = Live::new(s);
        live.ctrl.arm_delay(120_000);
        persist_delay_state(&live.ctrl, &live.settings, &live.cfg_path);
        live.ctrl.arm_delay(0);
        persist_delay_state(&live.ctrl, &live.settings, &live.cfg_path);
        let saved = Settings::load(&live.cfg_path).unwrap();
        assert_eq!(saved.auto_arm_delay_ms, 30_000);
        assert_eq!(saved.last_delay_ms, 120_000, "a disarm keeps it");
    }

    #[tokio::test]
    async fn configured_latch_only_rises() {
        let mut s = settings_with_dests(vec![twitch_dest(false, "livekey123")]);
        s.configured = true;
        assert!(!has_streamable_dest(&s), "precondition: not streamable");
        let live = Live::new(s);
        let (status, _, body) = post_config(
            "auto_arm_delay_ms=20000",
            &live.ctrl,
            &live.settings,
            &live.cfg_path,
        )
        .await;
        assert_eq!(status, "200 OK", "{body}");
        assert!(
            live.settings.borrow().configured,
            "a completed setup must never re-open the wizard"
        );
        assert!(Settings::load(&live.cfg_path).unwrap().configured);

        let fresh = Live::new(Settings::defaults());
        let (status, _, body) = post_config(
            "platform=twitch&stream_key=livekey123",
            &fresh.ctrl,
            &fresh.settings,
            &fresh.cfg_path,
        )
        .await;
        assert_eq!(status, "200 OK", "{body}");
        assert!(
            fresh.settings.borrow().configured,
            "a usable destination raises it"
        );
    }

    /// Setup opened again for a server of one's own, with the key left
    /// blank: Twitch's key must not end up in that server's URL.
    #[tokio::test]
    async fn setup_for_another_platform_leaves_the_old_key_behind() {
        let live = Live::new(settings_with_dests(vec![twitch_dest(true, "livekey123")]));
        let (status, _, body) = post_config(
            "platform=custom&stream_key=&custom_egress_url=rtmp://example.test/live/room",
            &live.ctrl,
            &live.settings,
            &live.cfg_path,
        )
        .await;
        assert_eq!(status, "200 OK", "{body}");
        let saved = Settings::load(&live.cfg_path).unwrap();
        assert_eq!(saved.destinations[0].platform, "custom");
        assert_eq!(saved.destinations[0].stream_key, "");
    }

    /// The Twitch session opened with a destination's old key goes with that
    /// key, and one still being asked for is not taken: the stream would go
    /// on to the old channel. Any other change keeps it, live.
    #[test]
    fn a_new_key_lets_go_of_the_old_keys_session() {
        let live = Live::new(settings_with_dests(vec![
            twitch_dest_with("a", "key_a"),
            twitch_dest_with("b", "key_b"),
        ]));
        let session = |id: &str| {
            let state = live.ctrl.destination_state(id);
            let url = state.eb_override_url.lock().clone();
            (url, state.session_epoch())
        };
        for id in ["a", "b"] {
            *live.ctrl.destination_state(id).eb_override_url.lock() = Some("rtmps://ivs".into());
        }
        let (a, b) = (session("a"), session("b"));
        let change = |to: &str, key: &str| {
            let mut s = live.settings.borrow().clone();
            s.destinations[0].name = format!("on {to}");
            s.destinations[0].move_to(to.into(), String::new(), key.into());
            send_settings(s, &live.ctrl, &live.settings);
        };
        change("twitch", "");
        change("sink", "");
        change("twitch", "key_a");
        assert_eq!(session("a"), a, "a new name, a test and the same key");
        change("youtube", "yt-key");
        assert_eq!(live.settings.borrow().destinations[0].stream_key, "yt-key");
        let after = session("a");
        assert!(after.0.is_none() && after.1 > a.1);
        assert_eq!(session("b"), b, "the other destination streams on");
    }

    /// The app's own pages and tools send no `Origin` when they read; a
    /// website's request always names its own.
    #[test]
    fn only_a_page_of_another_origin_counts_as_another_site() {
        let from = |origin: &str| {
            is_other_site(&format!(
                "GET /state HTTP/1.1\r\nHost: 127.0.0.1:7799\r\n{origin}"
            ))
        };
        assert!(!from(""));
        assert!(!from("Origin: http://127.0.0.1:7799\r\n"));
        assert!(from("Origin: https://site.example\r\n"));
        assert!(from("Origin: http://127.0.0.1:3000\r\n"));
        assert!(from("Origin: null\r\n"));
    }

    // ── Overlay Studio CRUD ──────────────────────────────────────
    //
    // The Studio writes a baked overlay to overlays_dir/<slug>.html and
    // reads it back through the same list endpoint. These pin the slug
    // guard (no crafted name escapes the directory), the save/list/delete
    // round-trip, and back-compat with hand-dropped (non-Studio) .html.

    fn settings_with_overlays_dir(dir: &std::path::Path) -> Arc<watch::Sender<Settings>> {
        let mut s = crate::config::Settings::defaults();
        s.overlays_dir = dir.to_path_buf();
        let (tx, _rx) = watch::channel(s);
        Arc::new(tx)
    }

    fn unique_tmp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("ic-overlay-test-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn multitrack_config_keeps_stream_key_token() {
        // The ingest url_template we hand OBS always keeps the {stream_key}
        // token; OBS fills it (with its Stream Key field, or the EB session
        // token). EB publishes are accepted via Controller::remember_eb_key, not
        // by embedding a key in this URL.
        let mut s = crate::config::Settings::defaults();
        s.ingest_port = 1935;
        s.ingest_key = "abc123def".into();
        let (tx, _rx) = watch::channel(s);
        let cfg = obs_multitrack_config_static("encoder=x264&tracks=1", "", &Arc::new(tx));
        assert!(cfg.contains("/live/{stream_key}"));
        // This route is public (OBS fetches it with no session), so the
        // ingest key it would otherwise protect must never ride along.
        assert!(
            !cfg.contains("abc123def"),
            "public config leaked the ingest key"
        );
    }

    #[test]
    fn own_configs_use_the_gpu_encoder_only_when_obs_has_it() {
        let amd_request = r#"{"capabilities":{"gpu":[{"vendor_id":4098}]}}"#;
        let with_amf = vec!["h264_texture_amf".to_string(), "obs_x264".to_string()];
        let without_amf = vec!["obs_x264".to_string()];
        assert_eq!(
            choose_encoder("", amd_request, Some(&with_amf)).family,
            "amd"
        );
        let nvidia_request = r#"{"capabilities":{"gpu":[{"vendor_id":4318}]}}"#;
        let obs_30_2 = vec!["jim_nvenc".to_string(), "obs_x264".to_string()];
        assert_eq!(
            choose_encoder("", nvidia_request, Some(&obs_30_2)).id,
            "jim_nvenc",
            "OBS 30.2 has only the old NVENC id"
        );
        assert_eq!(
            choose_encoder("encoder=nvenc", "", Some(&with_amf)).family,
            "x264",
            "an explicit encoder OBS doesn't list must not stop the stream"
        );
        assert_eq!(
            choose_encoder("", amd_request, Some(&without_amf)).family,
            "x264",
            "an AMD card without AMF in OBS must not get an encoder OBS can't create"
        );
        assert_eq!(choose_encoder("", amd_request, None).family, "x264");
        assert_eq!(choose_encoder("", "", Some(&with_amf)).family, "x264");
        assert_eq!(
            choose_encoder("encoder=qsv", amd_request, None).id,
            "obs_qsv11",
            "with no log to check, an explicit encoder is trusted"
        );
    }

    #[test]
    fn streamlabs_gets_its_gpu_encoder_whatever_obs_lists() {
        let nvidia_request = r#"{"capabilities":{"gpu":[{"vendor_id":4318}]}}"#;
        let obs_without_nvenc = vec!["obs_x264".to_string()];
        let from_streamlabs = "from=streamlabs";
        assert_eq!(
            choose_encoder(from_streamlabs, nvidia_request, None).id,
            "jim_nvenc",
            "no OBS on the PC: Streamlabs' GPU decides, with the oldest id"
        );
        assert_eq!(
            choose_encoder(from_streamlabs, nvidia_request, Some(&obs_without_nvenc)).id,
            "jim_nvenc",
            "another app's encoder list says nothing about Streamlabs"
        );
        assert_eq!(choose_encoder(from_streamlabs, "", None).family, "x264");
    }

    #[test]
    fn static_ladder_keeps_encoder_ids_and_bitrate_split() {
        let (tx, _rx) = watch::channel(crate::config::Settings::defaults());
        let cfg = obs_multitrack_config_static(
            "encoder=x264&tracks=3&bandwidth=10000",
            "",
            &Arc::new(tx),
        );
        assert_eq!(cfg.matches(r#""type":"obs_x264""#).count(), 3);
        assert!(
            cfg.contains(r#""bitrate":6000"#),
            "top rung keeps its 60% share"
        );
        assert!(
            !cfg.contains(r#""canvas_index":1"#),
            "the ladder never names a second canvas"
        );
    }

    #[test]
    fn all_ingest_endpoint_auths_collects_every_endpoint() {
        // Real Twitch shape: an RTMP and an RTMPS endpoint. OBS picks one by its
        // RTMPS preference, so the broker must remember both tokens. (Twitch here
        // returns the same token for both, but distinct tokens must also work.)
        let json = r#"{"meta":{"config_id":"x"},"ingest_endpoints":[
            {"protocol":"RTMP","url_template":"rtmp://a/app/{stream_key}","authentication":"tok_rtmp"},
            {"protocol":"RTMPS","url_template":"rtmps://a/app/{stream_key}","authentication":"tok_rtmps"}
        ],"encoder_configurations":[{"authentication":"NOT_AN_ENDPOINT_TOKEN"}]}"#;
        let auths = all_ingest_endpoint_auths(json);
        assert_eq!(auths, vec!["tok_rtmp".to_string(), "tok_rtmps".to_string()]);
        // The `authentication` in encoder_configurations is outside the array and
        // must not be scooped up.
        assert!(!auths.iter().any(|a| a.contains("NOT_AN_ENDPOINT")));

        // No endpoints / no tokens -> empty, and the proxy's twitch-key fallback
        // covers it.
        assert!(all_ingest_endpoint_auths(r#"{"meta":{}}"#).is_empty());
        assert!(all_ingest_endpoint_auths(
            r#"{"ingest_endpoints":[{"protocol":"RTMP","url_template":"rtmp://a/{stream_key}"}]}"#
        )
        .is_empty());
    }

    #[test]
    fn eb_request_authorized_enforces_ingest_key() {
        // OBS presents the user's Stream Key field as the request's
        // `authentication`. This is the ONLY place the ingest key is checkable
        // under proxy EB (the publish itself carries the Twitch token).
        let body = r#"{"schema_version":"2024-06-04","authentication":"secretkey","client":{}}"#;

        // No ingest key configured: auth off, anything allowed.
        assert!(eb_request_authorized(body, "", None));

        // Correct key allowed; wrong key (the reported bug) refused.
        assert!(eb_request_authorized(body, "secretkey", None));
        assert!(!eb_request_authorized(body, "wrongkey", None));

        // A user-appended query on the key field is stripped before matching.
        let body_q = r#"{"authentication":"secretkey?bandwidthtest=true","client":{}}"#;
        assert!(eb_request_authorized(body_q, "secretkey", None));

        // Missing authentication field with a key set: refused, not allowed.
        assert!(!eb_request_authorized(
            r#"{"client":{}}"#,
            "secretkey",
            None
        ));
    }

    /// Streamlabs presents the streamer's real Twitch key (it fetches it from
    /// Twitch), never the ingest key: that key is let through too.
    #[test]
    fn eb_request_with_the_twitch_key_is_authorized() {
        let body = r#"{"authentication":"live_1_abc","client":{"name":"streamlabs"}}"#;
        assert!(eb_request_authorized(body, "ingestkey", Some("live_1_abc")));
        assert!(!eb_request_authorized(
            body,
            "ingestkey",
            Some("live_2_xyz")
        ));
        assert!(!eb_request_authorized(body, "ingestkey", None));
    }

    #[test]
    fn an_imported_twitch_key_fills_the_twitch_destination_or_adds_one() {
        let mut s = Settings::defaults();
        s.destinations.clear();
        let added = put_twitch_key(&mut s, "live_1_abc".into());
        assert_eq!((added.name.as_str(), added.outcome), ("Twitch", "added"));
        let twitch = &s.destinations[0];
        assert!(twitch.enabled && twitch.platform == "twitch" && twitch.stream_key == "live_1_abc");

        s.destinations[0].name = "Main".into();
        s.destinations[0].enabled = false;
        assert_eq!(
            put_twitch_key(&mut s, "live_1_abc".into()),
            KeyImport {
                name: "Main".into(),
                outcome: "unchanged",
                enabled: false
            },
            "the same key again changes nothing, and says the destination is off"
        );
        assert_eq!(
            put_twitch_key(&mut s, "live_1_new".into()).outcome,
            "updated"
        );
        assert_eq!(
            s.destinations.len(),
            1,
            "the existing Twitch destination takes it"
        );
        assert_eq!(s.destinations[0].stream_key, "live_1_new");
    }

    #[test]
    fn valid_slug_accepts_safe_names_rejects_traversal() {
        assert!(valid_slug("my-overlay"));
        assert!(valid_slug("Tournament_2"));
        assert!(valid_slug("a"));
        assert!(!valid_slug(""));
        assert!(!valid_slug("../evil"));
        assert!(!valid_slug("a/b"));
        assert!(!valid_slug("a\\b"));
        assert!(!valid_slug("c:evil"));
        assert!(!valid_slug("dot.name")); // no extension/dots - we append .html
        assert!(!valid_slug("space name"));
        assert!(!valid_slug(&"x".repeat(65))); // over the 64-char cap
    }

    /// An overlay named like the app's own call is saved, not run.
    #[test]
    fn an_overlay_named_like_an_app_call_is_saved_not_run() {
        assert_eq!(overlay_post("seeded", ""), OverlayPost::MarkSeeded);
        assert_eq!(overlay_post("reset", "<html>"), OverlayPost::Save("reset"));
        assert_eq!(
            overlay_post("seeded", "<html>"),
            OverlayPost::Save("seeded")
        );
        assert_eq!(
            overlay_post("tourney", "<html>"),
            OverlayPost::Save("tourney")
        );
        assert_eq!(
            overlay_post("tourney/delete", ""),
            OverlayPost::Delete("tourney")
        );
    }

    #[test]
    fn overlay_save_list_delete_round_trip() {
        let dir = unique_tmp_dir("crud");
        let settings = settings_with_overlays_dir(&dir);

        // A baked overlay carries the ic-doc marker + a <title>.
        let html = "<!doctype html><!--ic-doc:%7B%22name%22%3A%22Tourney%22%7D-->\
                    <html><head><title>Tourney</title></head><body>x</body></html>";
        let (status, _, _) = overlay_save("tourney", html, &settings);
        assert_eq!(status, "200 OK");
        assert!(dir.join("tourney.html").is_file());

        // It shows up in the list as a Studio overlay with the title name.
        let listed = list_overlays(&settings);
        assert!(listed.contains(r#""slug":"tourney""#));
        assert!(listed.contains(r#""name":"Tourney""#));
        assert!(listed.contains(r#""studio":true"#));

        // It serves verbatim from /overlay/<slug>.html.
        let (sstatus, sctype, sbody) = serve_overlay_file("tourney.html", &settings);
        assert_eq!(sstatus, "200 OK");
        assert_eq!(sctype, "text/html; charset=utf-8");
        assert!(sbody.contains("ic-doc:"));

        // Delete removes the file and drops it from the list.
        let (dstatus, _, _) = overlay_delete("tourney", &settings);
        assert_eq!(dstatus, "200 OK");
        assert!(!dir.join("tourney.html").exists());
        assert!(!list_overlays(&settings).contains(r#""slug":"tourney""#));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_overlay_named_with_spaces_is_found_and_an_escape_is_not() {
        assert_eq!(overlay_file_name("My%20Overlay.html"), "My Overlay.html");
        assert_eq!(overlay_file_name("C++.html"), "C++.html");
        let dir = unique_tmp_dir("spaced");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("My Overlay.html"), "<p>hi</p>").unwrap();
        let settings = settings_with_overlays_dir(&dir);
        let (status, _, _) = serve_overlay_file(&overlay_file_name("My%20Overlay.html"), &settings);
        assert_eq!(status, "200 OK");
        let (status, _, _) = serve_overlay_file(&overlay_file_name("..%2Fsecret.html"), &settings);
        assert_eq!(status, "400 Bad Request");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_overlay_with_nothing_in_it_is_not_saved() {
        let dir = unique_tmp_dir("empty");
        let settings = settings_with_overlays_dir(&dir);
        let (status, _, body) = overlay_save("reset", "", &settings);
        assert_eq!(status, "400 Bad Request");
        assert!(body.contains("needs its HTML"));
        assert!(!dir.join("reset.html").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn overlay_save_rejects_bad_slug_and_writes_nothing() {
        let dir = unique_tmp_dir("badslug");
        let settings = settings_with_overlays_dir(&dir);
        let (status, _, body) = overlay_save("../escape", "x", &settings);
        assert_eq!(status, "400 Bad Request");
        assert!(body.contains("invalid overlay name"));
        // Nothing leaked outside the dir, and the dir stayed empty.
        let count = std::fs::read_dir(&dir).map(|d| d.count()).unwrap_or(0);
        assert_eq!(count, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_overlays_marks_handwritten_html_as_legacy() {
        let dir = unique_tmp_dir("legacy");
        std::fs::write(
            dir.join("classic.html"),
            "<!doctype html><html><head><title>Classic</title></head><body>hi</body></html>",
        )
        .unwrap();
        let settings = settings_with_overlays_dir(&dir);
        let listed = list_overlays(&settings);
        assert!(listed.contains(r#""slug":"classic""#));
        assert!(listed.contains(r#""name":"Classic""#));
        assert!(listed.contains(r#""studio":false"#));
        assert!(listed.contains(r#""build":"""#));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The dashboard bakes again what an older Studio baked: the list says
    /// which build made each file, and nothing that could break out of it.
    #[test]
    fn an_overlay_says_which_build_baked_it() {
        let meta = |b: &str| format!(r#"<meta name="ic-build" content="{b}"><title>x</title>"#);
        assert_eq!(overlay_build(&meta("0a1b2c3d")), "0a1b2c3d");
        assert_eq!(overlay_build("<title>old</title>"), "");
        assert_eq!(overlay_build(&meta(r#"x","studio":false,"#)), "");
        assert_eq!(overlay_build(&meta("0123456789abcdef0")), "", "too long");
    }

    #[test]
    fn wipe_keeps_legacy_and_list_reports_autohide() {
        let dir = unique_tmp_dir("wipe");
        // A Studio overlay (ic-doc marker) that bakes an auto-hide (data-ah-).
        std::fs::write(
            dir.join("studio.html"),
            "<!doctype html><!--ic-doc:%7B%7D--><html><head><title>S</title></head>\
             <body><div class=\"icw\" data-ah-active=\"4000\"></div></body></html>",
        )
        .unwrap();
        // A hand-written legacy file: no marker, no auto-hide.
        std::fs::write(
            dir.join("legacy.html"),
            "<!doctype html><html><head><title>L</title></head><body>hi</body></html>",
        )
        .unwrap();

        // The list reports studio, autohide and the page per file.
        let settings = settings_with_overlays_dir(&dir);
        let listed = list_overlays(&settings);
        assert!(listed.contains(
            r#""slug":"studio","name":"S","studio":true,"autohide":true,"stays":false,"kind":"delay""#
        ));
        assert!(listed.contains(
            r#""slug":"legacy","name":"L","studio":false,"autohide":false,"stays":false,"kind":"custom""#
        ));
        // "Auto-hide when live" turned off, as the baker writes it.
        std::fs::write(
            dir.join("studio.html"),
            "<!--ic-doc:%7B%7D--><body data-state=\"idle\" data-stays-up>\
             <div class=\"icw\" data-ah-active=\"4000\"></div></body>",
        )
        .unwrap();
        assert!(list_overlays(&settings).contains(r#""autohide":true,"stays":true"#));

        // A factory reset wipes only the Studio (ic-doc) file; legacy stays.
        wipe_studio_overlays(&dir);
        assert!(!dir.join("studio.html").exists());
        assert!(dir.join("legacy.html").is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The page an overlay is on: what the Studio wrote in it, or for a file
    /// from before that, what it must be.
    #[test]
    fn an_overlay_is_listed_on_the_page_it_belongs_to() {
        let studio = |meta: &str| format!("<!--ic-doc:%7B%7D--><html><head>{meta}</head></html>");
        let marked = |kind: &str| studio(&format!(r#"<meta name="ic-kind" content="{kind}">"#));
        assert_eq!(overlay_kind(&marked("custom"), "badge"), "custom");
        assert_eq!(overlay_kind(&marked("delay"), "badge"), "delay");
        assert_eq!(overlay_kind(&marked("alerts"), "follow-alert"), "alerts");
        // The chat overlay's editor marks its files; the Studio's layers
        // on a chat stay in the Studio.
        let chat = r#"<html><head><meta name="ic-kind" content="chat"></head></html>"#;
        assert_eq!(overlay_kind(chat, "my-chat"), "chat");
        assert_eq!(overlay_kind(&marked("chat"), "my-chat"), "delay");
        // A card's own file is its card's, whatever it says; a copy of one
        // under another name is an overlay of its own.
        assert_eq!(overlay_kind(&marked("goals"), "goal-subs"), "goals");
        assert_eq!(overlay_kind(&marked("delay"), "timer-subathon"), "goals");
        assert_eq!(overlay_kind(&marked("goals"), "sub-goal-copy"), "custom");
        // Unknown words are not taken at their word.
        assert_eq!(overlay_kind(&marked("delayed"), "badge"), "delay");
        // From before the mark.
        assert_eq!(overlay_kind(&studio(""), "badge"), "delay");
        assert_eq!(overlay_kind(&studio(""), "goal-subs"), "goals");
        assert_eq!(overlay_kind("<html>my own</html>", "goal-mine"), "custom");
        assert!(hides_itself(r#"<div id="w1" data-ah-active="4000">"#));
        assert!(
            !hides_itself("querySelectorAll('[data-ah-'+stateKey+']')"),
            "the runtime naming it"
        );
    }

    #[test]
    fn extract_title_pulls_first_title() {
        assert_eq!(
            extract_title("<html><head><title>Hello</title></head>"),
            Some("Hello".to_string())
        );
        assert_eq!(extract_title("<html><body>no title</body></html>"), None);
        assert_eq!(
            extract_title("<title>  spaced  </title>"),
            Some("spaced".to_string())
        );
        assert_eq!(
            extract_title("<title>Tom &amp; &quot;J&quot; &amp;lt; 3</title>"),
            Some("Tom & \"J\" &lt; 3".to_string())
        );
    }

    // ── Live HTTP surface ────────────────────────────────────────────
    //
    // These drive the real `serve` (head parse, CSRF guard, auth gate,
    // router) over a loopback socket: the bugs they pin live in the glue
    // between those pieces, which no helper-level test reaches.

    /// Removes a test's temp directory when dropped. Kept as the last field of
    /// `Live` so it drops after the controller, whose ring file lives inside
    /// and cannot be deleted on Windows while it is open.
    struct TempDir(PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Everything `serve` and the handlers need, confined to a private temp
    /// directory. Holds a settings receiver because `watch::Sender::send` is a
    /// silent no-op without one: a handler would "save" nothing and every
    /// assertion about the live settings would pass without testing anything.
    struct Live {
        ctrl: Arc<Controller>,
        settings: Arc<watch::Sender<Settings>>,
        _rx: watch::Receiver<Settings>,
        cfg_path: PathBuf,
        auth: Arc<crate::auth::AuthState>,
        _dir: TempDir,
    }

    impl Live {
        fn new(mut s: Settings) -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("ic-live-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("temp dir");
            // Nothing a request does may land outside the temp directory.
            s.overlays_dir = dir.join("overlays");
            s.buffer_path = dir.join("ring.buf");
            let ring = crate::buffer::DiskRing::create(&dir.join("ctrl.buf"), 4 * 1024 * 1024)
                .expect("ring create");
            let (tx, rx) = watch::channel(s);
            Live {
                ctrl: Arc::new(Controller::new(Arc::new(ring), 0)),
                settings: Arc::new(tx),
                _rx: rx,
                cfg_path: dir.join("instantclone.cfg"),
                auth: Arc::new(crate::auth::AuthState::new()),
                _dir: TempDir(dir),
            }
        }

        async fn send(&self, raw: &[u8]) -> Response {
            self.send_from("127.0.0.1", raw).await
        }

        /// One request through the real `serve`, as if from `peer_ip`. The
        /// write half is closed after the request, so a body shorter than its
        /// Content-Length reaches EOF instead of waiting out the body deadline.
        async fn send_from(&self, peer_ip: &str, raw: &[u8]) -> Response {
            Response::parse(&self.send_raw_from(peer_ip, raw).await)
        }

        /// The response bytes as they came, for a test that reads only the head
        /// (the dashboard and dock pages are large).
        async fn send_raw_from(&self, peer_ip: &str, raw: &[u8]) -> Vec<u8> {
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let addr = listener.local_addr().expect("addr");
            let mut client = TcpStream::connect(addr).await.expect("connect");
            let (sock, _) = listener.accept().await.expect("accept");
            let server = tokio::spawn(serve(
                sock,
                self.ctrl.clone(),
                self.settings.clone(),
                self.cfg_path.clone(),
                Arc::new(SysStat::new()),
                self.auth.clone(),
                peer_ip.to_string(),
            ));
            client.write_all(raw).await.expect("write request");
            client.shutdown().await.expect("half-close");
            let mut out = Vec::new();
            // Windows can end a loopback connection with a reset instead of
            // a close once the whole response is out (seen under load). A
            // client reading by Content-Length never notices, and `parse`
            // below still fails on a response the reset cut short.
            match client.read_to_end(&mut out).await {
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::ConnectionReset && !out.is_empty() => {}
                Err(e) => {
                    let got = String::from_utf8_lossy(&out);
                    panic!(
                        "read response failed after {} bytes: {e:?}\n{got}",
                        out.len()
                    );
                }
            }
            server.await.expect("serve task").expect("serve");
            out
        }
    }

    struct Response {
        status: u16,
        headers: Vec<(String, String)>,
        body: String,
    }

    impl Response {
        /// Parse, asserting on the way that the bytes are a well-formed
        /// HTTP/1.1 response: CRLF line ends, no folded header lines, a status
        /// code, and a Content-Length that matches the body. Every live test
        /// gets this check for free.
        fn parse(raw: &[u8]) -> Self {
            let text = std::str::from_utf8(raw).expect("response is UTF-8");
            let (head, body) = text
                .split_once("\r\n\r\n")
                .unwrap_or_else(|| panic!("no CRLF blank line ends the head: {text:?}"));
            assert!(
                !head.replace("\r\n", "").contains(['\r', '\n']),
                "bare CR or LF in the head: {head:?}"
            );
            let mut lines = head.split("\r\n");
            let status_line = lines.next().unwrap_or_default();
            let status = status_line
                .strip_prefix("HTTP/1.1 ")
                .and_then(|s| s.get(..3))
                .and_then(|code| code.parse().ok())
                .unwrap_or_else(|| panic!("bad status line: {status_line:?}"));
            let mut headers = Vec::new();
            for line in lines {
                assert!(
                    !line.starts_with([' ', '\t']),
                    "folded (obsolete) header line: {line:?}"
                );
                let (name, value) = line
                    .split_once(':')
                    .unwrap_or_else(|| panic!("header without a colon: {line:?}"));
                headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
            }
            let response = Response {
                status,
                headers,
                body: body.to_string(),
            };
            let length: usize = response
                .header("content-length")
                .and_then(|v| v.parse().ok())
                .expect("a numeric Content-Length");
            assert_eq!(
                length,
                response.body.len(),
                "Content-Length must match the body"
            );
            response
        }

        fn header(&self, name: &str) -> Option<&str> {
            self.headers
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.as_str())
        }

        /// The session token a Set-Cookie on this response hands out, under
        /// this setup's own cookie name (`ic_session_<id>`).
        fn session_cookie(&self) -> String {
            self.header("set-cookie")
                .and_then(|c| c.split(';').next())
                .and_then(|c| c.strip_prefix("ic_session_"))
                .and_then(|c| c.split_once('='))
                .map(|(_, token)| token)
                .expect("a session cookie")
                .to_string()
        }
    }

    /// A request with a correct Content-Length. `headers` is zero or more
    /// complete `Name: value\r\n` lines.
    fn request(method: &str, path: &str, headers: &str, body: &[u8]) -> Vec<u8> {
        let mut raw = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n{headers}Content-Length: {}\r\n\r\n",
            body.len()
        )
        .into_bytes();
        raw.extend_from_slice(body);
        raw
    }

    /// A request whose body length cannot be read gets a 400 that is itself a
    /// valid HTTP response. It used to be built from a multi-line raw string:
    /// bare LF line ends and an indented `Content-Length:` line, which reads as
    /// an obsolete folded header, so a client got garbage instead of the error.
    #[tokio::test]
    async fn a_malformed_content_length_gets_a_well_formed_400() {
        let live = Live::new(Settings::defaults());
        let r = live
            .send(b"POST /arm HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: abc\r\n\r\n")
            .await;
        assert_eq!(r.status, 400);
        assert!(r.body.contains("malformed Content-Length"), "{}", r.body);
    }

    /// A publisher connected and a 5 s delay armed: the state a bad request
    /// must leave alone.
    fn armed_live() -> Live {
        let live = Live::new(Settings::defaults());
        live.ctrl.mark_ingest_alive_for_test();
        live.ctrl.arm_delay(5_000);
        live
    }

    /// One byte that is not UTF-8 used to turn the whole body into "", and
    /// `POST /arm` with no `ms` is a disarm: a corrupt request dropped the
    /// streamer's delay. Same bug class as the Content-Length fix.
    #[tokio::test]
    async fn a_body_that_is_not_utf8_is_refused_not_read_as_empty() {
        let live = armed_live();
        let r = live
            .send(&request("POST", "/arm", "", b"ms=9000\xff"))
            .await;
        assert_eq!(r.status, 400, "{}", r.body);
        assert_eq!(
            live.ctrl.armed_delay_ms(),
            5_000,
            "the armed delay must survive"
        );
    }

    /// A client that stops before the body it announced (EOF or the body
    /// deadline) must not have the fragment run: `ms=30000` cut after four
    /// bytes is `ms=3`, a 3 ms delay armed in place of a 30 s one.
    #[tokio::test]
    async fn a_body_shorter_than_its_content_length_is_refused_not_run_truncated() {
        let live = armed_live();
        let r = live
            .send(b"POST /arm HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 8\r\n\r\nms=3")
            .await;
        assert_eq!(r.status, 400, "{}", r.body);
        assert_eq!(
            live.ctrl.armed_delay_ms(),
            5_000,
            "the armed delay must survive"
        );
    }

    /// Over 32 MB is refused from the head alone, before any body is read or
    /// buffered. Exactly 32 MB passes the size check, which the short-body
    /// refusal then shows without the test sending 32 MB.
    #[tokio::test]
    async fn an_oversized_body_is_refused_before_any_of_it_is_read() {
        const LIMIT: usize = 32 * 1024 * 1024;
        let live = Live::new(Settings::defaults());
        let head = |len: usize| {
            format!("POST /config HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {len}\r\n\r\n")
        };
        let over = live.send(head(LIMIT + 1).as_bytes()).await;
        assert_eq!(over.status, 413, "{}", over.body);
        let at_limit = live.send(head(LIMIT).as_bytes()).await;
        assert_eq!(
            at_limit.status, 400,
            "the limit itself is not too large: {}",
            at_limit.body
        );
    }

    /// A head that fills the 16 KB buffer without ending is answered with a
    /// 400, not a silently dropped connection.
    #[tokio::test]
    async fn a_request_head_larger_than_the_buffer_is_refused() {
        let live = Live::new(Settings::defaults());
        let mut raw = b"GET /state HTTP/1.1\r\nX-Pad: ".to_vec();
        raw.resize(16 * 1024, b'a');
        let r = live.send(&raw).await;
        assert_eq!(r.status, 400);
    }

    // ── Route access: the regression net ────────────────────────────
    //
    // With a dashboard password set, every route is Public, Control (session
    // or the dock token) or Admin (session only), and anything unlisted in
    // `classify_access` falls to Admin. The net below reads this file's own
    // source, so a new route fails the build's tests until someone writes
    // down which level it should have.

    /// Routes answered before the access gate runs. They skip auth entirely,
    /// so this list is exact: the login page and the login/logout actions.
    const BEFORE_GATE: &[(&str, &str)] =
        &[("GET", "/login"), ("POST", "/login"), ("POST", "/logout")];

    /// Every exact route and the level it must have once a password is set.
    const ROUTE_ACCESS: &[(&str, &str, Access)] = &[
        // Fast paths in `serve`.
        ("GET", "/", Access::Admin),
        ("GET", "/dock", Access::Control),
        ("GET", "/dock.js", Access::Control),
        ("GET", "/chat", Access::Control),
        ("GET", "/overlay-runtime.js", Access::Admin),
        ("GET", "/integrations.js", Access::Admin),
        ("GET", "/studio.js", Access::Admin),
        ("GET", "/chat-editor", Access::Admin),
        ("GET", "/chat-overlay.js", Access::Public),
        ("GET", "/chat-overlay.css", Access::Public),
        ("GET", "/obs/vod-script/download", Access::Admin),
        ("GET", "/i18n.js", Access::Public),
        ("GET", "/events", Access::Control),
        ("GET", "/overlay-events", Access::Public),
        ("GET", "/overlay-chat-events", Access::Public),
        ("GET", "/alerts-events", Access::Public),
        // Renders arbitrary settings from the query: a settings page tool.
        ("GET", "/crash-protection/preview", Access::Admin),
        ("GET", "/preview/", Access::Admin),
        ("GET", "/preview/live.flv", Access::Admin),
        ("GET", "/preview/flv.min.js", Access::Admin),
        ("POST", "/app/restart", Access::Admin),
        ("POST", "/app/quit", Access::Admin),
        ("POST", "/update/apply", Access::Admin),
        // Auth management in `auth_gate`, after the gate.
        ("POST", "/auth/set-password", Access::Admin),
        ("POST", "/auth/disable", Access::Admin),
        ("POST", "/auth/regen-dock", Access::Admin),
        // The router.
        ("GET", "/overlay", Access::Public),
        ("GET", "/state", Access::Control),
        ("GET", "/overlay-state", Access::Public),
        ("GET", "/alerts", Access::Public),
        // Ending a hold is operational, like a cut: the dock has the button.
        ("POST", "/crash-protection/end", Access::Control),
        ("GET", "/config", Access::Control),
        ("GET", "/docks", Access::Control),
        ("GET", "/platforms", Access::Control),
        ("POST", "/obs/multitrack-config", Access::Public),
        ("GET", "/obs/multitrack-config", Access::Public),
        ("GET", "/obs/register-status", Access::Admin),
        ("GET", "/obs/installs", Access::Admin),
        ("POST", "/obs/register", Access::Admin),
        ("POST", "/obs/unregister", Access::Admin),
        ("POST", "/obs/portable/pick", Access::Admin),
        ("POST", "/obs/portable/forget", Access::Admin),
        ("POST", "/obs/launch-with-eb", Access::Admin),
        ("POST", "/obs/setup-vod-eb", Access::Admin),
        ("POST", "/shortcut/create-eb", Access::Admin),
        ("GET", "/update-check", Access::Admin),
        ("GET", "/whats-new", Access::Admin),
        ("POST", "/whats-new/dismiss", Access::Admin),
        ("POST", "/reveal/buffer", Access::Admin),
        ("POST", "/reveal/overlays", Access::Admin),
        ("POST", "/reveal/trace", Access::Admin),
        ("GET", "/obs/launch-status", Access::Admin),
        ("GET", "/lan-address", Access::Admin),
        ("GET", "/streamdeck/elgato", Access::Admin),
        ("GET", "/streamdeck/streamdock", Access::Admin),
        ("GET", "/streamdeck/status", Access::Admin),
        ("POST", "/streamdeck/install/elgato", Access::Admin),
        ("POST", "/streamdeck/install/streamdock", Access::Admin),
        ("GET", "/streamlabs/status", Access::Admin),
        ("POST", "/streamlabs/connect", Access::Admin),
        ("POST", "/streamlabs/disconnect", Access::Admin),
        ("POST", "/streamlabs/import-twitch", Access::Admin),
        ("POST", "/twitch-key/start", Access::Admin),
        ("POST", "/twitch-key/check", Access::Admin),
        ("POST", "/twitch-key/cancel", Access::Admin),
        ("GET", "/twitch_ingests", Access::Admin),
        ("GET", "/profiles", Access::Control),
        ("GET", "/logs", Access::Admin),
        ("GET", "/diagnostics", Access::Admin),
        ("GET", "/overlays", Access::Control),
        ("GET", "/destinations", Access::Control),
        ("POST", "/config", Access::Admin),
        ("POST", "/config/reset", Access::Admin),
        ("GET", "/dock/settings", Access::Control),
        ("POST", "/dock/settings", Access::Control),
        ("GET", "/dock/events", Access::Control),
        ("POST", "/dock/events/replay", Access::Control),
        ("POST", "/dock/alerts/skip", Access::Control),
        ("POST", "/dock/pins/done", Access::Control),
        ("POST", "/dock/chat/feature", Access::Control),
        ("GET", "/dock/deck", Access::Control),
        ("POST", "/dock/deck/press", Access::Control),
        ("GET", "/dock/chat", Access::Control),
        ("GET", "/dock/chat-events", Access::Control),
        ("POST", "/arm", Access::Control),
        ("POST", "/activate", Access::Control),
        ("POST", "/stop", Access::Control),
        ("POST", "/disarm", Access::Control),
        ("POST", "/delay", Access::Control),
        ("POST", "/go-live", Access::Control),
        ("POST", "/cut-after", Access::Control),
        ("POST", "/cut-after/cancel", Access::Control),
        ("POST", "/hotkeys/capture", Access::Admin),
        ("POST", "/midi/learn", Access::Admin),
        ("POST", "/midi/learn/cancel", Access::Admin),
        ("POST", "/midi/poll", Access::Admin),
        ("POST", "/test-egress", Access::Admin),
        ("POST", "/logs/clear", Access::Admin),
        ("POST", "/profiles", Access::Admin),
        ("POST", "/profiles/delete", Access::Admin),
        ("POST", "/destinations", Access::Admin),
        ("POST", "/destinations/toggle", Access::Control),
        ("POST", "/destinations/delete", Access::Admin),
        ("POST", "/destinations/retry", Access::Control),
    ];

    /// Prefix routes in the router, checked with a sample path beneath each.
    const PREFIX_ACCESS: &[(&str, &str, Access)] = &[
        ("GET", "/overlay/", Access::Public),
        ("POST", "/overlays/", Access::Admin),
        ("GET", "/docks/", Access::Control),
        ("POST", "/docks/", Access::Control),
        // Web call integrations: the token in the path is the credential.
        ("GET", "/hooks/", Access::Public),
        ("POST", "/hooks/", Access::Public),
        // The integrations API (see `integrations::api`): settings and
        // secrets, so a session only.
        ("GET", "/integrations", Access::Admin),
        ("POST", "/integrations", Access::Admin),
        ("POST", "/connections/", Access::Admin),
        ("POST", "/twitch/", Access::Admin),
        // The Phone deck card: GET /phone holds the one-time code.
        ("GET", "/phone/", Access::Admin),
        ("POST", "/phone/", Access::Admin),
    ];

    /// The production half of this file, so the tables above are never
    /// mistaken for routes.
    fn production_source() -> &'static str {
        let src = include_str!("web.rs");
        &src[..src.find("mod tests {").expect("the test module")]
    }

    /// The body of `fn <name>(`, up to the first line that is a lone `}`.
    fn fn_body<'a>(src: &'a str, name: &str) -> &'a str {
        let start = src
            .find(&format!("fn {name}("))
            .unwrap_or_else(|| panic!("fn {name} not found"));
        let rest = &src[start..];
        let end = rest
            .match_indices("\n}")
            .map(|(at, _)| at)
            .find(|at| matches!(rest[at + 2..].chars().next(), None | Some('\r' | '\n')))
            .unwrap_or_else(|| panic!("end of fn {name} not found"));
        &rest[..end]
    }

    /// The text of the string literal starting at `s` (just past its quote).
    fn literal(s: &str) -> &str {
        &s[..s.find('"').unwrap_or(0)]
    }

    /// `("METHOD", "/path")` match arms, for any upper-case method.
    fn match_arm_routes(body: &str) -> Vec<(String, String)> {
        let mut routes = Vec::new();
        for (at, _) in body.match_indices("(\"") {
            let rest = &body[at + 2..];
            let method = literal(rest);
            if method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase()) {
                continue;
            }
            let Some(after) = rest[method.len()..].strip_prefix("\", \"") else {
                continue;
            };
            let path = literal(after);
            if path.starts_with('/') {
                routes.push((method.to_string(), path.to_string()));
            }
        }
        routes
    }

    /// Paths compared with `bare_path` via `needle` (`bare_path == "`, or a
    /// prefix test), each with the method its statement checks, if any. The
    /// statement runs back to the previous `{`, `}` or `;`, so a condition
    /// rustfmt wraps over several lines is still read whole.
    fn bare_path_tests(body: &str, needle: &str) -> Vec<(Option<String>, String)> {
        let method_marker = "method == \"";
        let mut found = Vec::new();
        for (at, _) in body.match_indices(needle) {
            let path = literal(&body[at + needle.len()..]).to_string();
            let statement_start = body[..at].rfind(['{', '}', ';']).map_or(0, |i| i + 1);
            let statement = &body[statement_start..at];
            let method = statement
                .find(method_marker)
                .map(|m| literal(&statement[m + method_marker.len()..]).to_string());
            found.push((method, path));
        }
        found
    }

    /// `method == "M" && bare_path == "/p"` fast paths. A comparison with no
    /// method in its statement (`let restart = bare_path == ...`) is not a
    /// route of its own.
    fn guarded_routes(body: &str) -> Vec<(String, String)> {
        bare_path_tests(body, "bare_path == \"")
            .into_iter()
            .filter_map(|(method, path)| Some((method?, path)))
            .collect()
    }

    fn route_set<'a>(
        routes: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> std::collections::BTreeSet<(String, String)> {
        routes
            .into_iter()
            .map(|(m, p)| (m.to_string(), p.to_string()))
            .collect()
    }

    #[test]
    fn every_route_has_a_deliberate_access_level() {
        let src = production_source();
        let gate = fn_body(src, "auth_gate");
        let (before_gate, after_gate) =
            gate.split_at(gate.find("classify_access(").expect("the gate classifies"));

        let answered_before = route_set(
            guarded_routes(before_gate)
                .iter()
                .map(|(m, p)| (m.as_str(), p.as_str())),
        );
        assert_eq!(
            answered_before,
            route_set(BEFORE_GATE.iter().copied()),
            "a route answered before the access gate needs no login at all"
        );

        let mut found = route_set(
            match_arm_routes(fn_body(src, "route"))
                .iter()
                .map(|(m, p)| (m.as_str(), p.as_str())),
        );
        for body in [fn_body(src, "serve"), after_gate] {
            for (m, p) in guarded_routes(body) {
                found.insert((m, p));
            }
        }
        let table = route_set(ROUTE_ACCESS.iter().map(|(m, p, _)| (*m, *p)));
        for (m, p) in &found {
            assert!(
                table.contains(&(m.clone(), p.clone())),
                "unclassified route {m} {p}: add it to ROUTE_ACCESS with the access \
                 level it must have once a dashboard password is set"
            );
        }
        for (m, p) in &table {
            assert!(
                found.contains(&(m.clone(), p.clone())),
                "ROUTE_ACCESS lists {m} {p}, which no longer exists: remove the row"
            );
        }

        let route = fn_body(src, "route");
        let mut prefixes: Vec<String> = ["bare_path.starts_with(\"", "bare_path.strip_prefix(\""]
            .iter()
            .flat_map(|needle| bare_path_tests(route, needle))
            .map(|(_, p)| p)
            .collect();
        prefixes.sort();
        prefixes.dedup();
        let mut listed: Vec<String> = PREFIX_ACCESS
            .iter()
            .map(|(_, p, _)| p.to_string())
            .collect();
        listed.sort();
        listed.dedup();
        assert_eq!(
            prefixes, listed,
            "a prefix route was added or removed: update PREFIX_ACCESS"
        );

        for (m, p, want) in ROUTE_ACCESS {
            assert_eq!(&classify_access(m, p), want, "{m} {p}");
        }
        for (m, prefix, want) in PREFIX_ACCESS {
            assert_eq!(
                &classify_access(m, &format!("{prefix}sample")),
                want,
                "{m} {prefix}*"
            );
        }
        for p in ["/overlays/seeded", "/overlays/sample/delete"] {
            assert_eq!(classify_access("POST", p), Access::Admin, "POST {p}");
        }
        // Fail closed: whatever nobody listed needs a session.
        for m in ["GET", "POST", "PUT", "DELETE", "HEAD"] {
            assert_eq!(classify_access(m, "/not-a-route"), Access::Admin, "{m}");
        }
    }

    /// The overlay display is public because an OBS browser source cannot log
    /// in, and it only ever GETs. Public for any method would hand a future
    /// `POST /overlay/...` to anyone who can reach the port, so the exemption
    /// is GET only. The multitrack config is public for both methods on
    /// purpose: OBS POSTs it, and GET is the browser escape hatch.
    #[test]
    fn public_exemptions_cover_only_the_methods_their_callers_use() {
        assert_eq!(classify_access("GET", "/overlay"), Access::Public);
        assert_eq!(classify_access("GET", "/overlay/x.html"), Access::Public);
        assert_eq!(classify_access("POST", "/overlay"), Access::Admin);
        assert_eq!(classify_access("POST", "/overlay/x.html"), Access::Admin);
        assert_eq!(
            classify_access("GET", "/obs/multitrack-config"),
            Access::Public
        );
        assert_eq!(
            classify_access("POST", "/obs/multitrack-config"),
            Access::Public
        );
    }

    /// A valid stored hash for the password "password" (the published PBKDF2
    /// vector, one iteration), so a test can turn auth on without paying for
    /// 210 000 iterations of an unoptimized hash.
    const TEST_PASSWORD_HASH: &str = "pbkdf2-sha256$1$73616c74$\
        120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b";
    const TEST_DOCK_TOKEN: &str = "dock0token0under0test";

    /// Auth on, with a known dock token.
    fn locked_live() -> Live {
        let mut s = Settings::defaults();
        s.dashboard_password_hash = TEST_PASSWORD_HASH.into();
        s.dock_token = TEST_DOCK_TOKEN.into();
        Live::new(s)
    }

    impl Live {
        /// A session cookie under this setup's own name, as a login sets it.
        fn session_header(&self, token: &str) -> String {
            let name = super::cookie_names(&self.cfg_path).session;
            format!("Cookie: {name}={token}\r\n")
        }
    }

    /// The right password opens a session under this setup's cookie, a
    /// wrong one is refused, and logging out ends the session for good.
    #[tokio::test]
    async fn logging_in_and_out_opens_and_closes_a_session() {
        let live = locked_live();
        let wrong = live
            .send(&request("POST", "/login", "", b"password=nope"))
            .await;
        assert_eq!(wrong.status, 401);
        assert!(wrong.header("set-cookie").is_none());

        let ok = live
            .send(&request("POST", "/login", "", b"password=password"))
            .await;
        assert_eq!(ok.status, 200, "{}", ok.body);
        let cookie = ok.header("set-cookie").expect("a session cookie");
        assert!(
            cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"),
            "{cookie}"
        );
        let token = ok.session_cookie();
        let admin = live
            .send(&request("GET", "/logs", &live.session_header(&token), b""))
            .await;
        assert_eq!(admin.status, 200);

        let out = live
            .send(&request(
                "POST",
                "/logout",
                &live.session_header(&token),
                b"",
            ))
            .await;
        assert_eq!(out.status, 200);
        let after = live
            .send(&request("GET", "/logs", &live.session_header(&token), b""))
            .await;
        assert_eq!(after.status, 401, "the session ended with the logout");
    }

    /// Five wrong passwords lock that client out before the hash runs, even
    /// for the right one; another client is not affected.
    #[tokio::test]
    async fn guessing_the_password_locks_the_guesser_out() {
        let live = locked_live();
        let login = |password: &str| {
            request(
                "POST",
                "/login",
                "",
                format!("password={password}").as_bytes(),
            )
        };
        for _ in 0..5 {
            let r = live.send_from("10.0.0.7", &login("nope")).await;
            assert_eq!(r.status, 401);
        }
        let locked = live.send_from("10.0.0.7", &login("password")).await;
        assert_eq!(locked.status, 429, "{}", locked.body);
        let other = live.send_from("10.0.0.8", &login("password")).await;
        assert_eq!(other.status, 200, "another client still logs in");
    }

    /// The server refuses a password shorter than 8 characters, whatever the
    /// page checks, and the old one stays.
    #[tokio::test]
    async fn a_short_new_password_is_refused() {
        let live = locked_live();
        let session = live.auth.create_session();
        let r = live
            .send(&request(
                "POST",
                "/auth/set-password",
                &live.session_header(&session),
                b"password=1234567",
            ))
            .await;
        assert_eq!(r.status, 400, "{}", r.body);
        assert_eq!(
            live.settings.borrow().dashboard_password_hash,
            TEST_PASSWORD_HASH
        );
    }

    /// Two setups on one PC get their own cookie names (a browser shares
    /// cookies across ports, so one name had them log each other out), and
    /// a setup's names don't change from one request to the next.
    #[test]
    fn each_setup_names_its_own_login_cookies() {
        let main = super::cookie_names(Path::new("C:/Streams/Main/instantclone.config.json"));
        let second = super::cookie_names(Path::new("C:/Streams/Second/instantclone.config.json"));
        assert!(main.session.starts_with("ic_session_") && main.session.len() == 19);
        assert!(main.dock.starts_with("ic_dock_") && main.dock.len() == 16);
        assert_ne!(main.session, second.session);
        assert_ne!(main.dock, second.dock);
        let again = super::cookie_names(Path::new("C:/Streams/Main/instantclone.config.json"));
        assert_eq!(main.session, again.session);
    }

    /// A session opens the dashboard under this setup's cookie name, and
    /// under the old shared name for a session from before the update. The
    /// same token under another setup's name opens nothing, and a stale
    /// cookie of ours doesn't hide a good one under the old name.
    #[tokio::test]
    async fn a_session_cookie_is_read_under_this_setups_name() {
        let live = locked_live();
        let token = live.auth.create_session();
        let ours = super::cookie_names(&live.cfg_path).session;
        for (header, status) in [
            (format!("Cookie: {ours}={token}\r\n"), 200),
            (format!("Cookie: ic_session={token}\r\n"), 200),
            (format!("Cookie: ic_session_00000000={token}\r\n"), 401),
            (format!("Cookie: {ours}=stale; ic_session={token}\r\n"), 200),
        ] {
            let r = live.send(&request("GET", "/state", &header, b"")).await;
            assert_eq!(r.status, status, "{header}");
        }
    }

    /// The dock token opens Control routes and nothing more. Only routes that
    /// are harmless even if the gate broke are sent for real: a regression
    /// here must fail the test, not register with the developer's OBS or open
    /// a file browser. The rest of the Admin list is pinned by the
    /// classification table above.
    #[tokio::test]
    async fn the_dock_token_cannot_reach_admin_routes() {
        let live = locked_live();
        let by_query = |path: &str| {
            let sep = if path.contains('?') { '&' } else { '?' };
            format!("{path}{sep}token={TEST_DOCK_TOKEN}")
        };
        let by_cookie = format!("Cookie: ic_dock={TEST_DOCK_TOKEN}\r\n");

        // The token itself is good: it opens a Control route both ways.
        let ok = live
            .send(&request("GET", &by_query("/state"), "", b""))
            .await;
        assert_eq!(ok.status, 200, "{}", ok.body);
        let ok = live.send(&request("GET", "/state", &by_cookie, b"")).await;
        assert_eq!(ok.status, 200, "{}", ok.body);

        for (method, path) in [
            ("GET", "/"),
            ("GET", "/logs"),
            ("POST", "/config"),
            ("POST", "/config/reset"),
            ("POST", "/auth/set-password"),
            ("POST", "/auth/disable"),
            ("POST", "/auth/regen-dock"),
            ("POST", "/app/quit"),
            ("POST", "/app/restart"),
            ("POST", "/whats-new/dismiss"),
            ("POST", "/destinations"),
            ("POST", "/destinations/delete"),
            ("POST", "/logs/clear"),
            ("POST", "/profiles"),
            ("POST", "/overlays/probe"),
        ] {
            let r = live.send(&request(method, &by_query(path), "", b"")).await;
            assert_eq!(r.status, 401, "{method} {path} via ?token=");
            let r = live.send(&request(method, path, &by_cookie, b"")).await;
            assert_eq!(r.status, 401, "{method} {path} via the ic_dock cookie");
        }
        let s = live.settings.borrow();
        assert_eq!(
            s.dashboard_password_hash, TEST_PASSWORD_HASH,
            "auth untouched"
        );
        assert_eq!(s.dock_token, TEST_DOCK_TOKEN, "dock token untouched");
    }

    /// An empty stored dock token means "no dock access", never "an empty
    /// token matches": `?token=` must not open anything.
    #[tokio::test]
    async fn an_empty_dock_token_grants_nothing() {
        let mut s = Settings::defaults();
        s.dashboard_password_hash = TEST_PASSWORD_HASH.into();
        s.dock_token.clear();
        let live = Live::new(s);
        for (path, headers) in [
            ("/state?token=", ""),
            ("/state?token=anything", ""),
            ("/state", "Cookie: ic_dock=\r\n"),
        ] {
            let r = live.send(&request("GET", path, headers, b"")).await;
            assert_eq!(r.status, 401, "{path} {headers:?}");
        }
    }

    /// The dock's switches are the only settings a dock link can change. A
    /// request naming anything else, or a value that isn't on/off, changes
    /// nothing at all, not even the allowed keys sent alongside it.
    #[tokio::test]
    async fn the_dock_token_flips_only_the_dock_switches() {
        let live = locked_live();
        let by_cookie = format!("Cookie: ic_dock={TEST_DOCK_TOKEN}\r\n");
        let post =
            |body: &'static str| request("POST", "/dock/settings", &by_cookie, body.as_bytes());

        let r = live
            .send(&post(
                "auto_arm_on_connect=true&auto_activate_when_ready=on&crash_protection.enabled=1",
            ))
            .await;
        assert_eq!(r.status, 200, "{}", r.body);
        assert!(
            r.body.contains(r#""crash_protection.enabled":true"#),
            "{}",
            r.body
        );
        {
            let s = live.settings.borrow();
            assert!(s.auto_arm_on_connect && s.auto_activate_when_ready);
            assert!(s.crash_protection.enabled);
        }
        let saved = Settings::load(&live.cfg_path).expect("saved config");
        assert!(saved.auto_arm_on_connect && saved.crash_protection.enabled);

        let before = live.settings.borrow().to_json(false, true);
        for body in [
            "",
            "ingest_port=1",
            "buffer_mb=1",
            "ingest_key=",
            "dock_token=x",
            "dashboard_password_hash=x",
            "crash_protection.hold_secs=45",
            "hotkey.arm=F1",
            "auto_arm_on_connect=false&web_bind_all=true",
            "auto_arm_on_connect=yes",
        ] {
            let r = live.send(&post(body)).await;
            assert_eq!(r.status, 400, "{body:?}: {}", r.body);
        }
        assert_eq!(
            live.settings.borrow().to_json(false, true),
            before,
            "nothing changed"
        );

        // No token, no switches.
        let r = live
            .send(&request(
                "POST",
                "/dock/settings",
                "",
                b"auto_arm_on_connect=false",
            ))
            .await;
        assert_eq!(r.status, 401);
        assert!(live.settings.borrow().auto_arm_on_connect);
    }

    /// The dock reads its switches and learns a password is on, and never
    /// the token itself.
    #[tokio::test]
    async fn the_dock_reads_its_switches_without_the_token() {
        let live = locked_live();
        let r = live
            .send(&request(
                "GET",
                &format!("/dock/settings?token={TEST_DOCK_TOKEN}"),
                "",
                b"",
            ))
            .await;
        assert_eq!(r.status, 200, "{}", r.body);
        assert!(r.body.contains(r#""auth_enabled":true"#), "{}", r.body);
        assert!(
            r.body.contains(r#""auto_arm_on_connect":false"#),
            "{}",
            r.body
        );
        assert!(!r.body.contains(TEST_DOCK_TOKEN), "{}", r.body);
    }

    /// Opening the dock by its token link leaves a cookie that outlives an
    /// OBS restart, so a second dock opened without the token keeps working.
    #[tokio::test]
    async fn the_dock_cookie_outlives_the_browser_session() {
        let live = locked_live();
        let path = format!("/dock?token={TEST_DOCK_TOKEN}");
        let raw = live
            .send_raw_from("127.0.0.1", &request("GET", &path, "", b""))
            .await;
        // Only the head matters here; the page itself is large.
        let head_end = find_subslice(&raw, b"\r\n\r\n").expect("a response head");
        let head = std::str::from_utf8(&raw[..head_end]).expect("a text head");
        assert!(head.starts_with("HTTP/1.1 200 "), "{head}");
        let cookie = head
            .split("\r\n")
            .find_map(|l| l.strip_prefix("Set-Cookie: "))
            .expect("a dock cookie");
        let ours = super::cookie_names(&live.cfg_path).dock;
        assert!(
            cookie.starts_with(&format!("{ours}={TEST_DOCK_TOKEN};")),
            "{cookie}"
        );
        assert!(cookie.contains("Max-Age=34560000"), "{cookie}");
        assert!(
            cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"),
            "{cookie}"
        );
    }

    /// Changing the password ends every earlier session, so a stolen cookie
    /// dies with the old password; whoever changed it gets a fresh one.
    #[tokio::test]
    async fn changing_the_password_ends_every_old_session() {
        let live = locked_live();
        let old = live.auth.create_session();
        let r = live
            .send(&request("GET", "/logs", &live.session_header(&old), b""))
            .await;
        assert_eq!(r.status, 200, "precondition: the session is admin");

        let r = live
            .send(&request(
                "POST",
                "/auth/set-password",
                &live.session_header(&old),
                b"password=a-new-password",
            ))
            .await;
        assert_eq!(r.status, 200, "{}", r.body);
        let fresh = r.session_cookie();

        let r = live
            .send(&request("GET", "/logs", &live.session_header(&old), b""))
            .await;
        assert_eq!(r.status, 401, "the old session must be dead");
        let r = live
            .send(&request("GET", "/logs", &live.session_header(&fresh), b""))
            .await;
        assert_eq!(r.status, 200, "the new session works");
        assert_ne!(
            live.settings.borrow().dashboard_password_hash,
            TEST_PASSWORD_HASH
        );
    }

    /// Turning auth off clears the dock token too, in memory and on disk, so
    /// switching auth back on later cannot revive an old token.
    #[tokio::test]
    async fn disabling_auth_clears_the_dock_token() {
        let live = locked_live();
        let session = live.auth.create_session();
        let r = live
            .send(&request(
                "POST",
                "/auth/disable",
                &live.session_header(&session),
                b"",
            ))
            .await;
        assert_eq!(r.status, 200, "{}", r.body);
        for s in [
            live.settings.borrow().clone(),
            Settings::load(&live.cfg_path).expect("saved"),
        ] {
            assert!(s.dashboard_password_hash.is_empty());
            assert!(s.dock_token.is_empty());
        }
    }

    /// Rotating the dock token retires the old one at once.
    #[tokio::test]
    async fn regenerating_the_dock_token_retires_the_old_one() {
        let live = locked_live();
        let session = live.auth.create_session();
        let r = live
            .send(&request(
                "POST",
                "/auth/regen-dock",
                &live.session_header(&session),
                b"",
            ))
            .await;
        assert_eq!(r.status, 200, "{}", r.body);
        let fresh = read_string_field(&r.body, "dock_token").expect("the new token");
        assert!(!fresh.is_empty() && fresh != TEST_DOCK_TOKEN);

        let old = live
            .send(&request(
                "GET",
                &format!("/state?token={TEST_DOCK_TOKEN}"),
                "",
                b"",
            ))
            .await;
        assert_eq!(old.status, 401, "the old token must stop working");
        let new = live
            .send(&request("GET", &format!("/state?token={fresh}"), "", b""))
            .await;
        assert_eq!(new.status, 200, "{}", new.body);
    }

    /// The first password is the one admin action reachable without a
    /// session, so it is local-only: a LAN peer on a bind-all box must not be
    /// able to claim the dashboard before its owner does. An IPv4-mapped IPv6
    /// loopback is not recognised as local and is refused too (fail closed).
    #[tokio::test]
    async fn the_first_password_must_be_set_from_this_machine() {
        let live = Live::new(Settings::defaults());
        for peer in ["192.168.1.50", "::ffff:127.0.0.1"] {
            let r = live
                .send_from(
                    peer,
                    &request("POST", "/auth/set-password", "", b"password=long-enough-pw"),
                )
                .await;
            assert_eq!(r.status, 403, "from {peer}: {}", r.body);
            assert!(live.settings.borrow().dashboard_password_hash.is_empty());
        }
    }

    #[test]
    fn only_addresses_pass_the_rebinding_guard() {
        for host in [
            "127.0.0.1:7799",
            "localhost:7799",
            "LOCALHOST",
            "dock.localhost:7799",
            "192.168.1.50:7799",
            "[::1]:7799",
            "",
        ] {
            assert!(host_is_address(host), "{host}");
        }
        for host in [
            "evil.example:7799",
            "evil.example",
            "127.0.0.1.nip.io:7799",
            "localhost.evil.com",
        ] {
            assert!(!host_is_address(host), "{host}");
        }
    }

    #[test]
    fn secrets_are_never_readable_cross_origin() {
        for path in ["/overlay", "/overlay-state", "/alerts", "/state"] {
            assert!(readable_cross_origin("GET", path), "{path}");
            assert!(!readable_cross_origin("POST", path), "POST {path}");
        }
        for method in ["GET", "POST"] {
            assert!(readable_cross_origin(method, "/hooks/x"), "{method} a hook");
        }
        for path in [
            "/config",
            "/destinations",
            "/integrations",
            "/integrations/activity",
            "/logs",
            "/diagnostics",
            "/docks",
        ] {
            assert!(!readable_cross_origin("GET", path), "{path}");
            assert!(!readable_cross_origin("POST", path), "POST {path}");
        }
    }

    #[test]
    fn is_loopback_fails_closed() {
        for ip in ["127.0.0.1", "127.8.9.10", "::1"] {
            assert!(is_loopback(ip), "{ip}");
        }
        for ip in [
            "::ffff:127.0.0.1",
            "192.168.1.50",
            "0.0.0.0",
            "",
            "localhost",
            "garbage",
        ] {
            assert!(!is_loopback(ip), "{ip}");
        }
    }

    /// A custom URL can carry the stream key in its path, so `/destinations`
    /// shows it raw only to a full session (the edit form needs it). The dock
    /// token reads this route too, and gets it blank plus a "set" flag.
    #[tokio::test]
    async fn the_dock_token_cannot_read_a_custom_egress_url() {
        const SECRET: &str = "SECRETKEY1234567890";
        let mut s = Settings::defaults();
        s.dashboard_password_hash = TEST_PASSWORD_HASH.into();
        s.dock_token = TEST_DOCK_TOKEN.into();
        s.destinations.push(crate::config::Destination {
            platform: "custom".into(),
            stream_key: String::new(),
            custom_egress_url: format!("rtmp://host/app/{SECRET}"),
            ..twitch_dest(true, "")
        });
        let live = Live::new(s);

        let dock = live
            .send(&request(
                "GET",
                &format!("/destinations?token={TEST_DOCK_TOKEN}"),
                "",
                b"",
            ))
            .await;
        assert_eq!(dock.status, 200, "{}", dock.body);
        assert!(
            !dock.body.contains(SECRET),
            "the dock read the key: {}",
            dock.body
        );
        assert!(
            dock.body.contains(r#""custom_egress_url":"""#),
            "{}",
            dock.body
        );
        assert!(
            dock.body.contains(r#""custom_egress_url_set":true"#),
            "{}",
            dock.body
        );

        let session = live.auth.create_session();
        let admin = live
            .send(&request(
                "GET",
                "/destinations",
                &live.session_header(&session),
                b"",
            ))
            .await;
        assert_eq!(admin.status, 200, "{}", admin.body);
        assert!(
            admin.body.contains(&format!(
                r#""custom_egress_url":"rtmp://host/app/{SECRET}""#
            )),
            "the dashboard's edit form needs the raw URL: {}",
            admin.body
        );
        assert!(admin.body.contains(r#""custom_egress_url_set":true"#));
    }

    // ── OBS multitrack config ────────────────────────────────────────

    /// A usable Twitch destination with id `id` and stream key `key`.
    fn twitch_dest_with(id: &str, key: &str) -> crate::config::Destination {
        crate::config::Destination {
            id: id.into(),
            name: format!("Twitch {id}"),
            ..twitch_dest(true, key)
        }
    }

    /// A buffer saved but not yet in use reads as a pending restart until the
    /// running ring matches the settings again; /state carries both.
    #[tokio::test]
    async fn a_saved_buffer_change_is_pending_until_restart() {
        let live = Live::new(Settings::defaults());
        let mut s = live.settings.borrow().clone();
        s.buffer_path = live.ctrl.ring.path().to_path_buf();
        s.buffer_mb = live.ctrl.ring.capacity() / (1024 * 1024);
        assert!(!buffer_restart_pending(&live.ctrl, &s));
        s.buffer_mb += 100;
        assert!(buffer_restart_pending(&live.ctrl, &s), "a bigger size");
        s.buffer_mb -= 100;
        s.buffer_path = s.buffer_path.with_file_name("elsewhere.buf");
        assert!(buffer_restart_pending(&live.ctrl, &s), "another file");

        let state = live.send(&request("GET", "/state", "", b"")).await;
        assert!(
            state.body.contains(r#""buffer_mb_running":4,"#),
            "{}",
            state.body
        );
        assert!(
            state.body.contains(r#""restart_pending":true"#),
            "{}",
            state.body
        );
    }

    /// A profile needs a delay that some way of arming accepts: a missing,
    /// zero or over-the-hour one is refused, not saved as 0 s.
    #[tokio::test]
    async fn a_profile_needs_a_delay_between_a_second_and_an_hour() {
        let live = Live::new(Settings::defaults());
        for body in [
            &b"name=A"[..],
            b"name=A&delay_ms=0",
            b"name=A&delay_ms=3600001",
            b"name=A&delay_ms=x",
        ] {
            let r = live.send(&request("POST", "/profiles", "", body)).await;
            assert_eq!(r.status, 400, "{body:?}: {}", r.body);
            assert!(r.body.contains("between 1 second and 1 hour"), "{}", r.body);
        }
        let r = live
            .send(&request(
                "POST",
                "/profiles",
                "",
                b"name=A&delay_ms=3600000",
            ))
            .await;
        assert_eq!(r.status, 200, "{}", r.body);
        assert!(
            r.body.contains(r#""name":"A","delay_ms":3600000"#),
            "{}",
            r.body
        );
    }

    /// Editing a profile renames it in place, and never onto another one.
    #[tokio::test]
    async fn a_profile_is_renamed_in_place() {
        let live = Live::new(Settings::defaults());
        for body in [&b"name=A&delay_ms=15000"[..], b"name=B&delay_ms=30000"] {
            let r = live.send(&request("POST", "/profiles", "", body)).await;
            assert_eq!(r.status, 200, "{}", r.body);
        }
        let r = live
            .send(&request(
                "POST",
                "/profiles",
                "",
                b"name=B&delay_ms=20000&was=A",
            ))
            .await;
        assert_eq!(r.status, 409, "{}", r.body);
        let r = live
            .send(&request(
                "POST",
                "/profiles",
                "",
                b"name=Esports&delay_ms=20000&was=A",
            ))
            .await;
        assert_eq!(r.status, 200, "{}", r.body);
        let renamed = r.body.find(r#""name":"Esports","delay_ms":20000"#);
        let b = r.body.find(r#""name":"B","delay_ms":30000"#);
        assert!(
            renamed.is_some() && b.is_some() && renamed < b,
            "kept its place: {}",
            r.body
        );
        assert!(!r.body.contains(r#""name":"A""#), "{}", r.body);
    }

    /// The default relative setting resolves beside the settings file, so
    /// the running ring sits in another folder: that's the same file, not a
    /// change waiting for a restart.
    #[test]
    fn a_relative_buffer_setting_matches_where_it_resolved() {
        let running = std::path::Path::new("D:/setups/a/instantclone.buf");
        let in_use = |setting: &str| is_buffer_in_use(running, std::path::Path::new(setting));
        assert!(in_use("./instantclone.buf"));
        assert!(in_use("instantclone.buf"));
        assert!(in_use("D:/setups/a/instantclone.buf"));
        assert!(!in_use("./other.buf"), "another file");
        assert!(!in_use("D:/elsewhere/instantclone.buf"), "another folder");
    }

    /// A failing destination's reason reaches the card through /state and
    /// /destinations, and "Retry now" is only accepted while it waits.
    #[tokio::test]
    async fn a_destination_failure_reaches_the_card_and_can_be_retried() {
        let live = Live::new(settings_with_dests(vec![twitch_dest_with(
            "a",
            "live_real_key_123",
        )]));
        let state = live.send(&request("GET", "/state", "", b"")).await;
        assert!(state.body.contains(r#""failure":null"#), "{}", state.body);
        let early = live
            .send(&request("POST", "/destinations/retry", "", b"id=a"))
            .await;
        assert_eq!(early.status, 409, "nothing to retry yet");

        let dest = live.ctrl.destination_state("a");
        *dest.failure.lock() = Some(crate::egress_failure::EgressFailure::new(
            crate::egress_failure::KEY_REJECTED,
            "RTMP NetStream.Publish.BadName: denied",
            Some(std::time::Duration::from_secs(30)),
        ));
        for path in ["/state", "/destinations"] {
            let r = live.send(&request("GET", path, "", b"")).await;
            assert!(
                r.body.contains(r#""advice":"Stream key rejected."#),
                "{path}: {}",
                r.body
            );
            assert!(r.body.contains(r#""retry_in_ms":"#), "{path}: {}", r.body);
            assert!(!r.body.contains("live_real_key_123"), "{path}: {}", r.body);
        }
        let retry = live
            .send(&request("POST", "/destinations/retry", "", b"id=a"))
            .await;
        assert_eq!(retry.status, 200, "{}", retry.body);
        assert!(dest.retry_now.load(std::sync::atomic::Ordering::Relaxed));
    }

    /// During a crash-protection hold the kept config carries the live
    /// Twitch session's token. A wrong ingest key must not get it, nor move
    /// the destination off that session; the right key gets it back as is.
    #[tokio::test]
    async fn a_wrong_ingest_key_never_gets_the_config_a_hold_keeps() {
        let mut s = settings_with_dests(vec![twitch_dest_with("a", "live_real_key_123")]);
        s.ingest_key = "right-key".into();
        let live = Live::new(s);
        let ctrl = &live.ctrl;
        ctrl.update_crash_protection(crate::crash_protection::CrashProtection {
            enabled: true,
            ..Default::default()
        });
        let dest = ctrl.destination_state("a");
        dest.egress_alive
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let held_ivs = "rtmps://ivs/app/held-token";
        *dest.eb_override_url.lock() = Some(held_ivs.into());
        ctrl.remember_eb_session(crate::controller::EbSession {
            config: "{held-config}".into(),
            auths: vec!["held-token".into()],
            dest_id: "a".into(),
            ivs_url: held_ivs.into(),
        });
        ctrl.begin_publish("right-key", "127.0.0.1").await.unwrap();
        ctrl.on_tag(9, 0, &[0x17, 0, 0, 0, 0, 1], false, true);
        ctrl.mark_ingest_dead();
        assert!(ctrl.hold_active());

        let wrong = r#"{"authentication":"wrong-key","client":{}}"#;
        let cfg = obs_multitrack_config_proxy(wrong, "", ctrl, &live.settings).await;
        assert!(!cfg.contains("{held-config}"), "{cfg}");
        assert_eq!(dest.eb_override_url.lock().as_deref(), Some(held_ivs));

        let right = r#"{"authentication":"right-key","client":{}}"#;
        let cfg = obs_multitrack_config_proxy(right, "", ctrl, &live.settings).await;
        assert_eq!(cfg, "{held-config}");
    }

    /// The dashboard turns each line's `[+s]` stamp into a time of day from
    /// `started_ms`, which must be a real moment no later than now.
    #[test]
    fn the_log_says_when_its_clock_started() {
        let live = Live::new(settings_with_dests(vec![]));
        live.ctrl.log("hello");
        let log = crate::json::parse(&logs_json(&live.ctrl)).expect("valid JSON");
        let started = log
            .path("started_ms")
            .and_then(|v| v.as_f64())
            .expect("started_ms");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as f64;
        assert!(started > 1.7e12 && started <= now, "{started}");
        assert!(log.path("lines").is_some());
    }

    /// The ingest key is the only thing standing between a stranger's OBS and
    /// a brokered Twitch session. A wrong key gets the static config and
    /// nothing else: no Twitch key, no session, no egress override.
    #[tokio::test]
    async fn a_wrong_ingest_key_brokers_nothing() {
        let mut s = settings_with_dests(vec![twitch_dest_with("a", "live_real_key_123")]);
        s.ingest_key = "right-key".into();
        let live = Live::new(s);
        let body = r#"{"authentication":"wrong-key","client":{}}"#;
        let query = "encoder=x264&tracks=1";
        let cfg = obs_multitrack_config_proxy(body, query, &live.ctrl, &live.settings).await;
        assert_eq!(
            cfg,
            obs_multitrack_config_static(query, body, &live.settings)
        );
        assert!(!cfg.contains("live_real_key_123") && !cfg.contains("right-key"));
        assert!(live
            .ctrl
            .destination_state("a")
            .eb_override_url
            .lock()
            .is_none());
        assert!(logs_json(&live.ctrl).contains("rejected config request"));
    }

    /// With no usable Twitch destination there is nothing to broker: the
    /// static config comes back and the log says why. Asserting the log line,
    /// not just the output, matters: were a bad destination ever picked, the
    /// Twitch call would fail and fall back to the same static config.
    #[tokio::test]
    async fn no_usable_twitch_destination_falls_back_to_the_static_config() {
        let youtube = crate::config::Destination {
            platform: "youtube".into(),
            ..twitch_dest(true, "yt_key")
        };
        for (dests, why) in [
            (vec![], "no destinations"),
            (vec![twitch_dest(false, "livekey123")], "disabled"),
            (vec![twitch_dest(true, "")], "no stream key"),
            (vec![youtube], "not Twitch"),
        ] {
            let live = Live::new(settings_with_dests(dests));
            let body = r#"{"authentication":"anything"}"#;
            let cfg = obs_multitrack_config_proxy(body, "", &live.ctrl, &live.settings).await;
            assert_eq!(
                cfg,
                obs_multitrack_config_static("", body, &live.settings),
                "{why}"
            );
            assert!(
                logs_json(&live.ctrl).contains("no Twitch destination, and OBS didn't describe"),
                "{why}"
            );
        }
    }

    /// OBS's body without an `authentication` field cannot be patched with
    /// the real key, so the proxy falls back rather than send Twitch a body
    /// it did not mean to.
    #[tokio::test]
    async fn a_body_without_authentication_falls_back_to_the_static_config() {
        let live = Live::new(settings_with_dests(vec![twitch_dest_with("a", "live_key")]));
        let body = r#"{"client":{}}"#;
        let cfg = obs_multitrack_config_proxy(body, "", &live.ctrl, &live.settings).await;
        assert_eq!(cfg, obs_multitrack_config_static("", body, &live.settings));
        assert!(logs_json(&live.ctrl).contains("didn't expose an authentication"));
    }

    /// A real-shaped Twitch answer: OBS is pointed at us on every endpoint,
    /// the Twitch destination whose key was sent gets the session's IVS URL
    /// with the session token, and a stale override on another Twitch
    /// destination is cleared (two egresses on one session token collide).
    #[tokio::test]
    async fn a_twitch_session_is_applied_to_exactly_the_matching_destination() {
        let switched_off = crate::config::Destination {
            enabled: false,
            ..twitch_dest_with("off", "key_a")
        };
        let not_twitch = crate::config::Destination {
            platform: "kick".into(),
            ..twitch_dest_with("kick", "key_a")
        };
        let live = Live::new(settings_with_dests(vec![
            switched_off,
            not_twitch,
            twitch_dest_with("b", "key_b"),
            twitch_dest_with("a", "key_a"),
        ]));
        *live.ctrl.destination_state("b").eb_override_url.lock() = Some("rtmps://stale".into());
        let twitch = r#"{"meta":{"config_id":"x"},"ingest_endpoints":[
            {"protocol":"RTMP","url_template":"rtmp://jfk.contribute.live-video.net/app/{stream_key}","authentication":"v1_session"},
            {"protocol":"RTMPS","url_template":"rtmps://jfk.contribute.live-video.net:443/app/{stream_key}","authentication":"v1_session"}
        ],"encoder_configurations":[]}"#;

        let out = apply_twitch_multitrack_config(twitch, "key_a", 1935, &live.ctrl, &live.settings);

        assert_eq!(out.matches("contribute.live-video.net").count(), 0, "{out}");
        assert_eq!(
            out.matches("rtmp://localhost:1935/live/{stream_key}")
                .count(),
            2
        );
        assert_eq!(
            *live.ctrl.destination_state("a").eb_override_url.lock(),
            Some("rtmp://jfk.contribute.live-video.net/app/v1_session".to_string())
        );
        assert!(live
            .ctrl
            .destination_state("b")
            .eb_override_url
            .lock()
            .is_none());
        assert!(logs_json(&live.ctrl).contains("2 enabled Twitch destinations"));
    }

    /// Endpoints without a session token (non-IVS multitrack): the user's own
    /// Twitch key fills the template instead.
    #[tokio::test]
    async fn endpoints_without_a_token_use_the_twitch_key() {
        let live = Live::new(settings_with_dests(vec![twitch_dest_with("a", "key_a")]));
        let twitch = r#"{"ingest_endpoints":[{"url_template":"rtmp://x.contribute.live-video.net/app/{stream_key}"}]}"#;
        apply_twitch_multitrack_config(twitch, "key_a", 1935, &live.ctrl, &live.settings);
        assert_eq!(
            *live.ctrl.destination_state("a").eb_override_url.lock(),
            Some("rtmp://x.contribute.live-video.net/app/key_a".to_string())
        );
    }

    /// A 200 with no ingest endpoints carries no session to switch to: no
    /// override is set and the response passes through unchanged.
    #[tokio::test]
    async fn a_response_without_endpoints_sets_no_override() {
        let live = Live::new(settings_with_dests(vec![twitch_dest_with("a", "key_a")]));
        let twitch = r#"{"meta":{"config_id":"x"},"encoder_configurations":[]}"#;
        let out = apply_twitch_multitrack_config(twitch, "key_a", 1935, &live.ctrl, &live.settings);
        assert_eq!(out, twitch);
        assert!(live
            .ctrl
            .destination_state("a")
            .eb_override_url
            .lock()
            .is_none());
        assert!(logs_json(&live.ctrl).contains("couldn't parse the ingest URL"));
    }

    // ── Overlay files ────────────────────────────────────────────────

    /// `/overlay/<name>` is public, so its name check is the first line of
    /// defence against reading files outside the overlays folder.
    #[test]
    fn overlay_names_that_could_leave_the_folder_are_refused() {
        let dir = unique_tmp_dir("names");
        let settings = settings_with_overlays_dir(&dir);
        for name in [
            "",
            "..",
            "../x",
            "..\\x",
            "a/b",
            "a\\b",
            "c:x",
            "C:\\Windows\\win.ini",
        ] {
            let (status, _, body) = serve_overlay_file(name, &settings);
            assert_eq!(status, "400 Bad Request", "{name:?}");
            assert_eq!(body, "invalid overlay name", "{name:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The second line of defence: a clean name that is a symlink to a file
    /// outside the folder must not be served. Creating a symlink on Windows
    /// needs Developer Mode or admin rights; without them a desktop run skips
    /// it with a note, while CI must run it.
    #[test]
    fn an_overlay_symlink_cannot_escape_the_folder() {
        let dir = unique_tmp_dir("symlink-in");
        let outside = unique_tmp_dir("symlink-out");
        let secret = outside.join("secret.txt");
        std::fs::write(&secret, "PRIVATE-MATERIAL").unwrap();
        let link = dir.join("escape.html");
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&secret, &link);
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&secret, &link);
        match made {
            // CI can always make one: a skip there would hide a regression.
            Err(e) if std::env::var_os("CI").is_some() => {
                panic!("cannot create a symlink in CI: {e}")
            }
            Err(e) => log_line!(
                "NOTE: skipped the overlay symlink-escape check: cannot create a symlink \
                 here ({e}). On Windows this needs Developer Mode or admin rights."
            ),
            Ok(()) => {
                let (status, _, body) =
                    serve_overlay_file("escape.html", &settings_with_overlays_dir(&dir));
                assert_eq!(status, "403 Forbidden", "{body}");
                assert!(!body.contains("PRIVATE"));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
    }
}
