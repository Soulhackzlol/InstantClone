// Release builds on Windows run without a console - the tray icon is
// the user-facing exit affordance. Debug builds keep the console so
// `cargo run` still prints log output.
// The test program keeps its console: without one, every helper a test
// runs (ffmpeg, mostly) would open a console window of its own.
#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]

//! InstantClone entry point.
//!
//! Settings live in a single file (default `./instantclone.config.json`).
//! On first launch - when `configured=false` - we open the user's browser
//! at the setup wizard. The web UI is the configuration surface; almost
//! nothing comes from env vars.
//!
//! Three supervisors run forever:
//!
//! * `supervise_ingest` owns the RTMP listener task; restarts it when
//!   `ingest_port` / `ingest_bind_all` change.
//! * `supervise_egress` owns the outbound publisher; reconnects when
//!   platform/key change OR when the egress URL becomes valid for the
//!   first time.
//! * `supervise_web` owns the HTTP server; restarts on `web_port` change
//!   so the user can move it without a binary restart.
//!
//! Changing buffer_mb / buffer_path is the one thing that still requires a
//! full restart (the DiskRing is immutable once mapped). The UI shows a
//! sticky "restart required" banner when those are pending.

/// `eprintln!` that can't take the app down. `eprintln!` panics when stderr
/// is gone (a Linux server whose terminal closed, or whose `| tee` exited),
/// and a release build aborts on any panic: one log line would end every
/// stream. A line nobody can read is dropped instead. Defined above the
/// modules so all of them can use it; clippy.toml keeps `eprintln!` out.
macro_rules! log_line {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

mod auth;
mod autostart;
mod buffer;
mod compat;
mod config;
mod controller;
mod crash_hold;
mod crash_protection;
mod crypto;
mod delay_transition;
mod diagnostics;
mod egress_failure;
mod h264;
mod https;
mod instance_lock;
mod integrations;
mod json;
mod lan;
mod local_eb_config;
mod midi;
// Build-time only (build.rs includes it); here so its rules are tested.
#[cfg(test)]
mod minify;
mod obs_register;
mod phone;
// Build-time only (build.rs includes it); here so its rules are tested.
#[cfg(test)]
mod pieced;
mod portcheck;
mod revisions;
mod rtmp;
mod secret;
mod self_update;
mod sha256;
#[cfg(windows)]
mod shell_link;
mod sink;
mod slate;
mod streamdeck;
mod streamlabs;
mod sync;
mod sysstat;
#[cfg(test)]
mod test_support;
mod trace;
#[cfg(windows)]
mod tray;
mod twitch_key;
mod update_check;
mod web;
#[cfg(windows)]
mod winget_record;

use crate::config::Settings;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::watch;

fn main() -> std::io::Result<()> {
    // Subcommand dispatch - keeps the proxy + sink in one binary so users
    // don't need two `cargo run` recipes to test end-to-end locally.
    let raw_args: Vec<String> = std::env::args().collect();
    if raw_args.get(1).map(String::as_str) == Some("sink") {
        // The release binary builds with `windows_subsystem = "windows"`
        // so double-clicking the proxy doesn't flash a console window.
        // That same flag silences the sink CLI: its `println!` calls
        // would write into a null stdout. Try to attach to the parent
        // console (e.g. the PowerShell that launched us); fall back to
        // allocating a fresh one when there is no parent console (the
        // user double-clicked the .exe). Skip both when stdout is
        // already a valid handle - that means a caller already piped or
        // redirected us, and stealing it would break their capture.
        #[cfg(all(windows, not(debug_assertions)))]
        unsafe {
            use windows_sys::Win32::System::Console::{
                AllocConsole, AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE,
            };
            let h = GetStdHandle(STD_OUTPUT_HANDLE);
            if h.is_null() && AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
                AllocConsole();
            }
        }
        return sink::run_cli(&raw_args[2..]);
    }

    // `--no-browser` (or `INSTANTCLONE_NO_BROWSER=1`) suppresses the
    // first-paint browser pop, useful for autostart / headless setups.
    let suppress_browser = raw_args.iter().any(|a| a == "--no-browser")
        || std::env::var("INSTANTCLONE_NO_BROWSER").ok().as_deref() == Some("1");

    // `--launch-eb` cold-starts straight into VOD-audio + Enhanced
    // Broadcasting mode: once the web server is up we write OBS's
    // VOD-track unlock flag and launch OBS with the `--config-url` flag.
    // This is what the "Create desktop shortcut" button targets, so a
    // double-click brings up the whole VOD+EB setup with no dashboard
    // clicks. Idempotent and safe to pass on every launch.
    let launch_eb = raw_args.iter().any(|a| a == "--launch-eb");

    // Relaunch handshake: a restart / self-update spawns us with
    // `--await-pid <old>`. Wait for that instance to fully exit (and release
    // the ingest/web ports) before the port pre-flight + bind below, so the
    // two never collide. Capped so a stuck old process can't wedge us.
    let relaunched = raw_args.iter().any(|a| a == "--await-pid");
    if let Some(i) = raw_args.iter().position(|a| a == "--await-pid") {
        if let Some(pid) = raw_args.get(i + 1).and_then(|s| s.parse::<u32>().ok()) {
            self_update::wait_for_pid_exit(pid, 10_000);
        }
    }

    // Every default path below is relative, so where we're "standing"
    // decides where InstantClone keeps its files. Pin that to the exe's
    // own folder before the first one is touched.
    anchor_working_dir_to_exe();

    let cfg_path: PathBuf = std::env::var("CONFIG_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("./instantclone.config.json"));

    // One running copy per setup, decided before anything below reads or
    // writes a file of it (see `instance_lock`). Copies in other folders
    // are welcome; a second copy of THIS setup, almost always a
    // double-click on the exe while it sits in the tray, opens the running
    // one's dashboard instead and leaves without touching anything. A
    // restart waits for the outgoing copy to let go of the lock.
    let lock_wait = if relaunched {
        Duration::from_secs(20)
    } else {
        Duration::ZERO
    };
    let _instance_lock = match instance_lock::acquire(&cfg_path, lock_wait) {
        instance_lock::Acquired::Locked(lock) => Some(lock),
        instance_lock::Acquired::HeldElsewhere => {
            show_running_instance(&cfg_path, suppress_browser);
            return Ok(());
        }
        instance_lock::Acquired::Unavailable(e) => {
            log_line!(
                "[startup] could not lock {} ({e}); not guarding against a second copy",
                instance_lock::lock_path(&cfg_path).display()
            );
            None
        }
    };

    // Sweep any `.old` / `.new` exe left over from a self-update swap. When
    // we got here via the relauncher, this deletes the previous version we
    // just replaced; otherwise it's a harmless no-op. After the lock: a
    // second launch during an update's restart must not delete the `.new`
    // the update is about to swap in.
    self_update::sweep_leftovers();
    #[cfg(windows)]
    self_update::sync_winget_record();

    // A portable OBS is only found while it runs, so the folder last seen
    // is kept beside the settings for starts that come before OBS's.
    #[cfg(windows)]
    obs_register::remember_portable_obs_in(config::beside_config(
        &cfg_path,
        std::path::Path::new(obs_register::PORTABLE_OBS_FILE_NAME),
    ));

    // Egress trace - wire-level append-only log next to the config.
    // Captures handshake details, sequence headers, every video tag,
    // and every cut so any "Twitch live looks broken but VOD is fine"
    // class of bug can be diagnosed by diffing the file against a known-
    // good capture. Opt-out via INSTANTCLONE_NO_TRACE=1.
    trace::init("./instantclone-trace.log");

    // A missing file is a fresh install (defaults, written out at once). A
    // file that exists but can't be read is never replaced at startup: see
    // `Settings::load_for_startup` for the copy-aside rule.
    let startup = match Settings::load_for_startup(&cfg_path) {
        Ok(startup) => startup,
        Err(e) => {
            let msg = format!(
                "InstantClone couldn't read its settings file, and couldn't make a \
                 safety copy of it either, so it did not start (starting on defaults \
                 could overwrite your settings).\n\nFile:  {}\nError: {e}\n\n\
                 Close whatever is holding the file (antivirus, OneDrive, an editor) \
                 and start InstantClone again.",
                cfg_path.display()
            );
            notify_fatal("InstantClone settings error", &msg);
            return Err(e);
        }
    };
    if let Some(notice) = &startup.notice {
        notify_fatal("InstantClone settings reset", notice);
    }
    let may_save_at_startup = startup.may_save;
    let mut settings = startup.settings;
    // Honour the persisted tracing toggle from disk. init() defaults to
    // enabled; if the user disabled it last session, flip it off before
    // any code path starts writing.
    trace::set_enabled(settings.tracing_enabled);

    // Port pre-flight. Without this, a busy port leaves us in a silent
    // retry loop - the worst possible first-run UX (no console on Windows,
    // no one watching on a headless VPS). If either port is taken we resolve
    // the conflict: a native "switch or quit" modal on Windows, an automatic
    // fall-forward to the next free port with a loud stderr line elsewhere
    // (see `resolve_port_conflict`).
    //
    // Each port is reserved as it is settled and held until exit (see
    // `instance_lock::reserve_port`), so two copies starting at the same
    // moment can't both find a shared port free and take it.
    let _port_reservations = {
        let host_ingest = if settings.ingest_bind_all {
            "0.0.0.0"
        } else {
            "127.0.0.1"
        };
        let Some(ingest) = settle_port(
            portcheck::PortRole::Stream,
            &mut settings.ingest_port,
            host_ingest,
            relaunched,
        ) else {
            return Ok(());
        };
        let host_web = if settings.web_bind_all {
            "0.0.0.0"
        } else {
            "127.0.0.1"
        };
        let Some(web) = settle_port(
            portcheck::PortRole::Dashboard,
            &mut settings.web_port,
            host_web,
            relaunched,
        ) else {
            return Ok(());
        };
        // Persist any chosen replacement port so the user doesn't get
        // re-prompted on every launch. Not over a file we couldn't read.
        if may_save_at_startup {
            let _ = settings.save(&cfg_path);
        }
        (ingest, web)
    };
    // Tells this copy's OBS from one a copy for another channel uses.
    obs_register::set_own_web_port(settings.web_port);

    // After an update (in-app or by hand) the dashboard says what changed
    // since the build the user last saw. A fresh install starts from this
    // one, so its first run isn't announced as an update.
    if may_save_at_startup && update_check::start_from_this_build(&mut settings) {
        let _ = settings.save(&cfg_path);
    }

    // The tray colour: the one picked in System settings, or for this run a
    // free one when another running copy already shows it (see
    // `show_tray_color`). A restart waits a moment for the outgoing copy's.
    instance_lock::show_tray_color(settings.tray_color, lock_wait.min(Duration::from_secs(2)));

    // Create overlays/ directory and write the three built-in templates if
    // any are missing. Users can edit them or drop in their own .html files.
    ensure_overlays_dir(&settings.overlays_dir);

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;

    // The buffer lives beside this setup's settings, so two setups never
    // share one (see `config::beside_config`). Resolved once: the cleanup at
    // quit removes exactly the file created here.
    let buffer_file = config::beside_config(&cfg_path, &settings.buffer_path);

    rt.block_on(async move {
        let (ring, buffer_file) = match open_buffer(&buffer_file, &settings) {
            Ok(opened) => opened,
            Err(e) => {
                // Cold-start showstopper. Under windows_subsystem=windows
                // there's no console to print this to, so pop a native
                // dialog before exiting - otherwise the binary appears
                // to do nothing and the user has no path to diagnose.
                // Mirrors how `resolve_port_conflict` surfaces port
                // conflicts before the runtime starts.
                // Report where the path actually resolved to: the default
                // is relative, and "./instantclone.buf" names no folder the
                // user could go and check.
                let shown = std::path::absolute(&buffer_file).unwrap_or_else(|_| buffer_file.clone());
                let msg = format!(
                    "InstantClone couldn't open or create the delay buffer file.\n\n\
                     Path:  {}\n\
                     Size:  {} MB\n\
                     Error: {}\n\n\
                     Common causes:\n\
                     {}\n\n\
                     Fix one of the above and relaunch, or change \
                     'buffer_path' in instantclone.config.json to a writable folder.",
                    shown.display(),
                    settings.buffer_mb,
                    e,
                    buffer_failure_causes(),
                );
                notify_fatal("InstantClone buffer error", &msg);
                return Err(e);
            }
        };
        // The new model: cold-start *arms* a delay so the buffer rebuilds
        // toward what the user had before, but doesn't yank the viewer
        // back the moment the stream resumes. They explicitly hit
        // "Activate" once the buffer is ready (or auto-activate via the
        // config flag, if we add one later).
        let initial_armed = settings.armed_delay_ms.max(settings.target_delay_ms);
        let ctrl = Arc::new(controller::Controller::new(ring, initial_armed));
        // Seed the ingest key from config now, before the ingest listener is
        // spawned below, so a publisher connecting in the first moments of
        // startup can never slip in with any key while the mirror is still
        // pending. supervise_egress keeps it in sync on later edits.
        ctrl.update_ingest_key(settings.ingest_key.clone());
        // Seed the MIDI listener's live view (bindings + default delay)
        // before it starts, so a mapped controller works from the first tick.
        ctrl.midi().update_from_settings(&settings);

        let (tx, rx) = watch::channel(settings.clone());
        let tx = Arc::new(tx);

        // Crash log: release builds abort on a panic with no console, so
        // leave a scrubbed report beside the settings, and say so once on
        // the next start. The hook reads secrets from its own copy, kept
        // current here, never from the settings channel (see diagnostics).
        let crash_log = diagnostics::crash_log_path(&cfg_path);
        diagnostics::remember_secrets(&settings);
        diagnostics::install_panic_hook(ctrl.clone(), crash_log.clone());
        diagnostics::announce_previous_crash(&crash_log, &ctrl);
        {
            let mut secrets_rx = rx.clone();
            tokio::spawn(async move {
                while secrets_rx.changed().await.is_ok() {
                    diagnostics::remember_secrets(&secrets_rx.borrow());
                }
            });
        }

        // A Stream Deck on this PC finds the dashboard through this file,
        // whatever port or password it has.
        streamdeck::keep_address_file(rx.clone(), ctrl.clone());

        // Integrations run on their own thread, so nothing they do can
        // delay the stream. Their data file sits next to the config.
        let data_dir = cfg_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        match integrations::engine::start(ctrl.clone(), rx.clone(), data_dir) {
            Ok(handle) => ctrl.attach_integrations(handle),
            Err(e) => ctrl.log(format!("[integrations] could not start: {e}")),
        }

        // An update can leave the OBS entry we wrote pointing at the old shape
        // of things, and on an in-app update the user never saw the dashboard
        // button change back to ask them about it. Repair it for them.
        //
        // The wait matters as much as the repair: updating with OBS still open
        // is the ordinary case, and OBS rewrites services.json from memory when
        // it exits, so a repair now would simply be undone. We keep the
        // question open until OBS closes and fix it then, which lands before
        // the next time OBS reads the file - the only moment it could matter.
        {
            let ctrl = ctrl.clone();
            let rx = rx.clone();
            tokio::spawn(async move {
                use obs_register::RegistrationRefresh as Refresh;
                let mut said_waiting = false;
                loop {
                    let (web_port, ingest_port) = {
                        let s = rx.borrow();
                        (s.web_port, s.ingest_port)
                    };
                    match obs_register::refresh_stale_registration(web_port, ingest_port) {
                        Refresh::NotNeeded => return,
                        Refresh::Repaired => {
                            ctrl.log(
                                "[obs] the registered InstantClone service was out of date and \
                                 has been refreshed - it takes effect next time OBS starts",
                            );
                            return;
                        }
                        Refresh::OtherInstance(port) => {
                            let owner = if port == 0 {
                                "another InstantClone that is running".to_string()
                            } else {
                                format!("the InstantClone running with dashboard :{port}")
                            };
                            ctrl.log(format!(
                                "[obs] the InstantClone service in OBS belongs to {owner}, so it \
                                 was left as it is. Register in the OBS tab points it at this \
                                 copy instead."
                            ));
                            return;
                        }
                        Refresh::Failed(e) => {
                            ctrl.log(format!(
                                "[obs] could not refresh the registered service ({e}); the \
                                 dashboard's Register button will repair it"
                            ));
                            return;
                        }
                        Refresh::Deferred => {
                            if !said_waiting {
                                said_waiting = true;
                                ctrl.log(
                                    "[obs] the registered InstantClone service is out of date; \
                                     waiting for OBS to close to refresh it",
                                );
                            }
                        }
                    }
                    tokio::time::sleep(Duration::from_secs(30)).await;
                }
            });
        }

        // (Banner removed: with windows_subsystem=windows there is no
        // attached console for the user to read it, and debug builds
        // already get per-supervisor log lines below.)

        // Auto-open the browser on every launch so the user always sees
        // the dashboard within a second of double-clicking the exe. The
        // tray icon stays running in the background - closing the tab
        // doesn't kill the proxy. `--no-browser` skips this for autostart
        // / headless setups; the persisted `open_dashboard_on_launch`
        // toggle (System -> General) does the same from the UI, so a
        // tray-resident user isn't forced into a tab every launch.
        if !suppress_browser && settings.open_dashboard_on_launch {
            let url = format!("http://127.0.0.1:{}/", settings.web_port);
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(300)).await;
                open_browser(&url);
            });
        }

        // `--launch-eb` (the desktop-shortcut entry point): once the web
        // server has had a moment to bind, write OBS's VOD-track flag and
        // launch OBS pointed at our multitrack-config endpoint. Runs on a
        // blocking thread so the file write + process spawn don't stall
        // the async runtime, and degrades quietly (a missing OBS just logs
        // a line) so a stale shortcut never crashes the app.
        if launch_eb {
            let web_port = settings.web_port;
            let dock_token = settings.dock_token.clone();
            let ctrl_eb = ctrl.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(600)).await;
                let _ =
                    tokio::task::spawn_blocking(move || {
                        // On OBS 32.2+ this shortcut's Custom RTMP path is dead:
                        // --config-url is no longer read for Custom RTMP, so the
                        // VOD flag would only switch on a track that never gets
                        // Enhanced Broadcasting. Leave OBS's config alone.
                        let modern_obs =
                            obs_register::obs_version().is_some_and(|v| v >= (32, 2, 0));
                        if modern_obs {
                            ctrl_eb.log(
                                "[--launch-eb] this shortcut is the old VOD + Enhanced Broadcasting \
                                 path for OBS before 32.2, so on your OBS it only opens OBS. For \
                                 Enhanced Broadcasting pick the InstantClone service in OBS's Stream \
                                 settings; for VOD audio use the VOD unlocker script in System.",
                            );
                        } else {
                            match obs_register::set_vod_audio_flag(true) {
                                Ok(true) => ctrl_eb.log("[--launch-eb] VOD-track flag written"),
                                Ok(false) => ctrl_eb
                                    .log("[--launch-eb] OBS config not found - is OBS installed?"),
                                Err(e) => {
                                    ctrl_eb.log(format!("[--launch-eb] flag write failed: {e}"));
                                }
                            }
                        }
                        match obs_register::launch_obs_with_eb_config(web_port, &dock_token) {
                            Ok(exe) => ctrl_eb
                                .log(format!("[--launch-eb] launched OBS ({})", exe.display())),
                            Err(e) => ctrl_eb.log(format!("[--launch-eb] OBS launch failed: {e}")),
                        }
                    })
                    .await;
            });
        }

        // System-tray icon (Windows): a hidden window in its own OS thread.
        // Its Quit, and Windows ending the session (logoff, shutdown), call
        // straight into the controller's shutdown signal - the same path the
        // web Quit route uses - so all converge on the one graceful-teardown
        // epilogue below. The tray also reaches into the controller for
        // status + Cut delay, and into settings for its links and the RTMP
        // URL clipboard action. Labelled with this setup's folder, so two
        // copies side by side are told apart.
        #[cfg(windows)]
        tray::spawn(rx.clone(), ctrl.clone(), setup_label(&cfg_path));

        // MIDI listener: a background thread that maps a controller's pads /
        // knobs to the delay actions. No-op on platforms with no MIDI
        // backend (the dashboard hides the section there).
        midi::spawn(ctrl.clone(), ctrl.midi().clone(), rx.clone());

        // Live-apply global hotkey + MIDI edits: every settings change nudges
        // the tray to re-register its hotkeys and refreshes the MIDI
        // listener's bindings view, so a combo or mapping set in the
        // dashboard takes effect without a restart. Cheap and Windows-only,
        // matching the tray. `changed()` ends only when the sender drops.
        #[cfg(windows)]
        {
            let mut hk_rx = rx.clone();
            let hk_ctrl = ctrl.clone();
            // The MIDI half of this is (bindings, chosen device): both live
            // in the listener's mirror, and a device change with the same
            // bindings still has to reach it or the pick is inert.
            // Integrations started from a hotkey register through the tray
            // too, so their combos count as hotkey bindings here.
            let bindings = |s: &config::Settings| {
                (
                    (
                        s.hotkeys.clone(),
                        integrations::model::shortcuts(&s.integrations).0,
                    ),
                    (s.midi.clone(), s.midi_device.clone()),
                )
            };
            let (mut bound_hotkeys, mut bound_midi) = bindings(&hk_rx.borrow());
            let mut shown_ports = (hk_rx.borrow().ingest_port, hk_rx.borrow().web_port);
            let mut chosen_color = hk_rx.borrow().tray_color;
            tokio::spawn(async move {
                while hk_rx.changed().await.is_ok() {
                    let (hotkeys, midi) = bindings(&hk_rx.borrow());
                    if midi != bound_midi {
                        hk_ctrl.midi().update_from_settings(&hk_rx.borrow());
                        bound_midi = midi;
                    }
                    // Only when a binding actually changed. Arming,
                    // activating and cutting each persist the delay state, so
                    // most settings changes carry no binding edit at all, and
                    // re-registering on those would drop every hotkey for an
                    // instant and repeat the "combo already in use" line on
                    // every cut.
                    if hotkeys != bound_hotkeys {
                        tray::request_hotkey_reload();
                        bound_hotkeys = hotkeys;
                    }
                    // The tooltip names the ports, which can move live.
                    let ports = (hk_rx.borrow().ingest_port, hk_rx.borrow().web_port);
                    if ports != shown_ports {
                        tray::request_tooltip_refresh();
                        shown_ports = ports;
                    }
                    // A colour picked in System settings shows at once.
                    let color = hk_rx.borrow().tray_color;
                    if color != chosen_color {
                        instance_lock::show_tray_color(color, Duration::ZERO);
                        tray::request_icon_refresh();
                        chosen_color = color;
                    }
                }
            });
        }

        // Hotkey, MIDI, tray and integration actions live outside the web
        // layer, so nothing would otherwise write the delay state they
        // change. Persist on their behalf, event-driven so an idle session
        // costs nothing. On every platform: a Linux server has no hotkeys,
        // but its chat `!setdelay` changes the delay all the same.
        {
            let persist_ctrl = ctrl.clone();
            let persist_tx = tx.clone();
            let persist_path = cfg_path.clone();
            tokio::spawn(async move {
                loop {
                    persist_ctrl.state_dirty().notified().await;
                    // Coalesce a burst before writing. Every save rewrites
                    // the whole config file, and a mashed pad or a held key
                    // would otherwise do that once per press; the delay
                    // costs nothing, since this only has to survive a
                    // restart.
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    web::persist_delay_state(&persist_ctrl, &persist_tx, &persist_path);
                }
            });
        }

        // Shared dashboard-auth state (sessions + login rate limiter). Created
        // here, not inside the web supervisor, so a web restart (port change)
        // does not log everyone out. Inert until a password is set.
        let auth = Arc::new(auth::AuthState::new());

        // Update checks shortly after start and then daily, for users who
        // never open the dashboard (tray, autostart, headless).
        tokio::spawn(update_check::watch_for_updates(
            tx.clone(),
            may_save_at_startup.then(|| cfg_path.clone()),
            ctrl.clone(),
        ));

        // Streamlabs Desktop: idle until the streamer connects
        // it, then routes its Twitch streams through us while it runs.
        tokio::spawn(streamlabs::run(ctrl.clone(), rx.clone()));

        // The change counters the pages refetch by (see `revisions`).
        tokio::spawn(revisions::follow_settings(rx.clone()));
        tokio::spawn(revisions::follow_outside({
            let settings = tx.clone();
            move || web::outside_snapshot(&settings)
        }));

        // The phone deck: off until switched on in the dashboard, or on at
        // once when a remembered phone keeps it on.
        phone::start(ctrl.clone(), tx.clone(), cfg_path.clone());

        let ingest_sup = tokio::spawn(supervise_ingest(rx.clone(), ctrl.clone()));
        let egress_sup = tokio::spawn(supervise_egress(rx.clone(), ctrl.clone()));
        let web_sup = tokio::spawn(supervise_web(
            rx.clone(),
            ctrl.clone(),
            tx.clone(),
            cfg_path.clone(),
            auth.clone(),
        ));

        let shutdown_reason: &str;
        // Default to Quit; only an explicit restart request flips this.
        let mut exit_kind = controller::ShutdownKind::Quit;
        tokio::select! {
            _ = ingest_sup => { shutdown_reason = "ingest supervisor exited"; }
            _ = egress_sup => { shutdown_reason = "egress supervisor exited"; }
            _ = web_sup    => { shutdown_reason = "web supervisor exited"; }
            signal = stop_signal() => { shutdown_reason = signal; }
            kind = ctrl.wait_shutdown() => {
                exit_kind = kind;
                shutdown_reason = match kind {
                    controller::ShutdownKind::Restart => "restart requested",
                    controller::ShutdownKind::Quit => "quit requested",
                };
            }
        }
        log_line!("\nShutting down ({shutdown_reason}) - closing active streams cleanly...");
        // Flush the egress trace so the last few thousand events make
        // it to disk before the BufWriter is dropped on process exit.
        trace::flush();
        // Integration run counts (`{uses}`) are saved a few seconds late;
        // write the latest now or a restart replays numbers.
        if let Some(integrations) = ctrl.integrations() {
            integrations.flush();
        }
        // Flip shutdown on every active destination so each pump sends
        // `deleteStream` to its upstream before the runtime drops them.
        // Tiny window - if a pump is mid-await it'll just exit on next
        // loop tick.
        for (_id, st) in ctrl.all_destination_states() {
            st.shutdown_requested
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        tokio::time::sleep(Duration::from_millis(800)).await;

        // Clean up the pre-allocated ring file. Its contents are never
        // reused across runs (OBS reconnects → new publisher token, the
        // write cursor resets to 0 and overwrites everything), so leaving
        // a 300 MB file sitting on disk between sessions is just clutter.
        // We only remove it if it looks like our own ring file (the file
        // this process created and still holds locked, at the configured
        // capacity), never one a buffer_path edit points at since.
        let cleanup_cap = settings.buffer_bytes();
        if let Ok(meta) = std::fs::metadata(&buffer_file) {
            if meta.is_file() && meta.len() == cleanup_cap {
                let _ = std::fs::remove_file(&buffer_file);
            }
        }
        // Windows ending the session waits on this before it lets the
        // process go (see `tray`), so the teardown above gets to finish.
        #[cfg(windows)]
        tray::note_shutdown_done();

        // Restart request: now that egress has been torn down cleanly, relaunch
        // a fresh process in place. `restart_now` installs a staged update
        // first (the one-click updater ends here too), spawns the relauncher
        // (which waits for our PID to release the ports) and hard-exits, so
        // this never returns on the restart path. A plain Quit just falls
        // through.
        if let controller::ShutdownKind::Restart = exit_kind {
            self_update::restart_now();
        }
        Ok::<_, std::io::Error>(())
    })
}

async fn supervise_ingest(mut rx: watch::Receiver<Settings>, ctrl: Arc<controller::Controller>) {
    let mut current = rx.borrow().ingest_addrs();
    let mut legs = spawn_ingest_legs(&current, &ctrl);
    loop {
        if rx.changed().await.is_err() {
            return;
        }
        let next = rx.borrow().ingest_addrs();
        if next == current {
            continue;
        }
        log_line!("[ingest] hot-restart {:?} -> {:?}", current, next);
        ctrl.log(format!(
            "ingest: rebinding {} -> {}",
            current.join(", "),
            next.join(", ")
        ));
        // Abort AND await every leg before rebinding. A listener that has
        // been aborted but not yet dropped still holds the port, so binding
        // the replacement first would fail and fall into the retry loop.
        for mut leg in legs.drain(..) {
            leg.abort();
            let _ = (&mut leg).await;
        }
        current = next;
        legs = spawn_ingest_legs(&current, &ctrl);
    }
}

/// One supervisor task per address. `ingest_addrs` documents IPv4 first,
/// and only that first leg is required: the IPv6 leg is a bonus that lets
/// an OBS configured for IP Family = IPv6 reach us at all, and a machine
/// with IPv6 disabled is expected to fail it.
fn spawn_ingest_legs(
    addrs: &[String],
    ctrl: &Arc<controller::Controller>,
) -> Vec<tokio::task::JoinHandle<()>> {
    addrs
        .iter()
        .enumerate()
        .map(|(i, addr)| {
            let required = i == 0;
            tokio::spawn(supervise_ingest_leg(addr.clone(), ctrl.clone(), required))
        })
        .collect()
}

/// How long an optional leg keeps retrying an address that is still held.
/// Long enough to cover a restart handoff, where the outgoing instance can
/// still own `[::1]` for a moment after it has released `127.0.0.1` and the
/// IPv4-only port pre-flight has already waved us through. Short enough that
/// an address somebody else owns for good does not leave a task retrying for
/// the rest of the session.
const OPTIONAL_BIND_GRACE: Duration = Duration::from_secs(30);

/// Bind and serve one ingest address, retrying on failure.
///
/// The required leg is IPv4, where all but a handful of setups connect, and
/// it retries forever: giving up there would mean no ingest at all. The IPv6
/// leg exists only for an OBS set to IP Family = IPv6, so it is never allowed
/// to cost the other users anything. It retries a held address for
/// `OPTIONAL_BIND_GRACE` and then stops for good, and any other error stops
/// it immediately (that is the shape a machine with IPv6 disabled gives,
/// where the bind can never succeed). Either way it says so once, in the
/// dashboard log, and the task ends instead of looping in the background.
async fn supervise_ingest_leg(addr: String, ctrl: Arc<controller::Controller>, required: bool) {
    let mut deadline = std::time::Instant::now() + OPTIONAL_BIND_GRACE;
    loop {
        match rtmp::server::bind(&addr).await {
            Ok(listener) => {
                if let Err(e) = rtmp::server::serve(listener, ctrl.clone()).await {
                    log_line!("[ingest] {} stopped serving: {}", addr, e);
                }
                // It bound once, so the family works here: a listener that
                // stops serving gets a fresh window to reclaim the address.
                deadline = std::time::Instant::now() + OPTIONAL_BIND_GRACE;
            }
            Err(e) => {
                let still_settling = e.kind() == std::io::ErrorKind::AddrInUse
                    && std::time::Instant::now() < deadline;
                if !required && !still_settling {
                    log_line!("[ingest] optional listener {} unavailable: {}", addr, e);
                    ctrl.log(format!(
                        "ingest: IPv6 listener {addr} unavailable ({e}). IPv4 ingest is \
                         unaffected; only an OBS set to IP Family = IPv6 needs this one."
                    ));
                    return;
                }
                log_line!("[ingest] bind {} failed: {}", addr, e);
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// How long a vertical destination's 9:16 canvas must be missing, within
/// one OBS session, before the log says so.
const VERTICAL_WAIT_GRACE: Duration = Duration::from_secs(3);

/// Decides when to log that a vertical destination has no 9:16 canvas: once
/// per OBS session, and only after `VERTICAL_WAIT_GRACE`, so a vertical
/// sequence header landing a moment after the main one (or a settings
/// change waking the supervisor early) never raises a false alarm.
#[derive(Default)]
struct VerticalWaitLog {
    /// Destination id -> (publisher session, first seen missing, logged).
    seen: std::collections::HashMap<String, (u64, Instant, bool)>,
}

impl VerticalWaitLog {
    /// Note that `dest_id` has no canvas at `now` during `session`. True
    /// exactly once per session: when the grace period has run out.
    fn missing(&mut self, dest_id: &str, session: u64, now: Instant) -> bool {
        match self.seen.get_mut(dest_id) {
            Some((seen_session, since, logged)) if *seen_session == session => {
                if *logged || now.duration_since(*since) < VERTICAL_WAIT_GRACE {
                    return false;
                }
                *logged = true;
                true
            }
            _ => {
                self.seen.insert(dest_id.to_string(), (session, now, false));
                false
            }
        }
    }

    /// Forget destinations that no longer exist.
    fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.seen.retain(|id, _| keep(id));
    }
}

/// How long into an OBS session the armed delay is checked against the
/// measured bitrate. The meter reads after a second, but the first seconds
/// of a stream run light or heavy while the encoder settles.
const CAPACITY_CHECK_AFTER: Duration = Duration::from_secs(10);

/// Why no destination is sending, for the console. Destinations can be set
/// up and switched on while OBS simply isn't streaming, so "add a
/// destination" is only the answer when there is none.
fn idle_reason(has_destinations: bool, obs_live: bool) -> &'static str {
    match (has_destinations, obs_live) {
        (false, _) => "no destination is switched on; add or enable one in the dashboard",
        (true, false) => "waiting for OBS to start streaming",
        (true, true) => "OBS is live but no destination could start yet (see the log)",
    }
}

/// The delay transition's screens worth having encoded ahead, the
/// likeliest first: the delay going on at the armed delay and the catch-up
/// screen to no delay, then each profile's.
fn transition_screens(
    ctrl: &controller::Controller,
    settings: &delay_transition::DelayTransition,
    profiles: &[config::DelayProfile],
) -> Vec<crash_protection::CrashProtection> {
    let into: Vec<_> = match settings.enabled {
        true => ctrl.transition_delays(profiles),
        false => Vec::new(),
    }
    .into_iter()
    // Words that fit the next change: from the delay on now.
    .map(|delay_ms| ctrl.transition_screen(delay_ms, ctrl.target_delay_ms() > 0))
    .collect();
    let catch_up: Vec<_> = match settings.catch_up {
        true => ctrl.catch_up_delays(profiles),
        false => Vec::new(),
    }
    .into_iter()
    .map(|delay_ms| ctrl.catch_up_screen(delay_ms))
    .collect();
    let (into_first, into_rest) = into.split_at(into.len().min(1));
    let (catch_up_first, catch_up_rest) = catch_up.split_at(catch_up.len().min(1));
    [into_first, catch_up_first, into_rest, catch_up_rest].concat()
}

/// One egress pump per destination. Owns a map { dest_id → (url, JoinHandle) }
/// and diffs it against the active-destinations list whenever settings
/// change. Adds/removes/restarts as needed.
async fn supervise_egress(mut rx: watch::Receiver<Settings>, ctrl: Arc<controller::Controller>) {
    // Currently-running egress pumps, indexed by Destination.id, with the
    // signature each started with (see `pump_signature`).
    let mut running: std::collections::HashMap<
        String,
        (String, tokio::task::JoinHandle<std::io::Result<()>>),
    > = std::collections::HashMap::new();
    let mut vertical_wait = VerticalWaitLog::default();
    // Destination id -> when its running pump first found no 9:16 canvas.
    let mut vertical_gone_since: std::collections::HashMap<String, Instant> =
        std::collections::HashMap::new();

    // Mirror the ingest key into the controller on every settings change
    // (the ingest task enforces the key but has no settings handle).
    ctrl.update_ingest_key(rx.borrow().ingest_key.clone());

    // Managed "Local test sink" child process. Spawned while any
    // enabled destination has platform "sink"; killed when the last
    // one is disabled or removed. Lives here (not in the pump) because
    // several sink destinations share the one child, exactly like
    // several Twitch destinations share the one Twitch edge.
    let mut sink_child: Option<tokio::process::Child> = None;
    let mut sink_last_spawn: Option<std::time::Instant> = None;

    // Behaviour-toggle state. Auto-arm uses the `prev_ingest_alive`
    // edge detector (fires once per publisher session, on the false ->
    // true transition). Auto-activate reads the controller's
    // `auto_activate_pending` slot which fires once per arm action -
    // arm sets it, cut clears it. See Controller::auto_activate_pending
    // for the full state semantics.
    //
    // Initialised pessimistically (assume the worst-case prior state)
    // so the first iteration's transition detection is accurate even
    // on a fresh process start where ingest is already live from a
    // tight relaunch.
    let mut prev_ingest_alive = ctrl.ingest_alive();
    // When the current OBS session started (None while OBS isn't sending),
    // for the capacity check a few seconds in.
    let mut live_since: Option<Instant> = prev_ingest_alive.then(Instant::now);
    // The last short-delay report a tray notice went out for.
    let mut noticed_short = ctrl.capacity_short_seq();
    // What the console last said about having nothing to send, so it says
    // it once per change instead of every tick.
    let mut idle_said: Option<&'static str> = None;

    loop {
        // Snapshot the current desired destinations.
        let desired: Vec<(config::Destination, String)> = { rx.borrow().active_destinations() };
        // Crash protection reads its settings from the controller, which
        // decides whether to open a hold the instant OBS drops.
        let crash_settings = rx.borrow().crash_protection.clone();
        ctrl.update_crash_protection(crash_settings.clone());
        let transition_settings = rx.borrow().delay_transition.clone();
        ctrl.update_delay_transition(transition_settings.clone());

        // Keep the managed test-sink child in sync with the desired set
        // BEFORE the pump diff below, so a freshly enabled sink
        // destination has its receiver listening by the time its pump
        // dials 127.0.0.1.
        let wants_sink = desired.iter().any(|(d, _)| d.platform == "sink");
        manage_test_sink(&mut sink_child, &mut sink_last_spawn, wants_sink, &ctrl).await;

        // 1) Stop any pump whose dest is no longer desired (or whose URL changed).
        let desired_ids: std::collections::HashSet<String> =
            desired.iter().map(|(d, _)| d.id.clone()).collect();
        let to_remove: Vec<String> = running
            .keys()
            .filter(|id| !desired_ids.contains(*id))
            .cloned()
            .collect();
        for id in to_remove {
            if let Some((_signature, handle)) = running.remove(&id) {
                stop_pump(&ctrl, &id, handle).await;
                ctrl.remove_destination_state(&id);
                ctrl.log(format!("[{}] removed", id));
            }
        }
        ctrl.retain_destination_states(&desired_ids);

        // 2) For each desired dest: spawn if missing, or restart if URL
        //    changed, OR if the previous pump has finished (e.g. it
        //    bailed out cleanly when ingest went away - we want a fresh
        //    pump now that ingest is back).
        let ingest_alive = ctrl.ingest_alive();
        // Vertical-canvas detection runs once per supervisor tick (~2 s)
        // off the shared seq-header cache, so it self-heals as Twitch Dual
        // Format turns on/off mid-stream. `None` until a portrait track is
        // seen; we map that to the 0xFF "unresolved" sentinel each tick so
        // a vanished vertical canvas reverts vertical destinations to
        // "waiting" without a restart. Only H.264 headers can be measured;
        // for any other codec, the vertical track the Enhanced Broadcasting
        // config named counts once OBS is actually sending it.
        let vertical_track = ctrl.vertical_track_on_wire();
        vertical_wait.retain(|id| desired.iter().any(|(d, _)| d.id == id));
        vertical_gone_since.retain(|id, _| desired.iter().any(|(d, _)| &d.id == id));
        for (dest, url) in &desired {
            // Keep each destination's vertical policy in sync with its
            // current settings and the detected canvas every tick - this
            // is cheap (atomic stores) and means a format edit or a newly
            // appearing vertical canvas takes effect without waiting for
            // an egress restart.
            {
                let state = ctrl.destination_state(&dest.id);
                state
                    .egress_vertical
                    .store(dest.wants_vertical(), std::sync::atomic::Ordering::Relaxed);
                state.is_test_sink.store(
                    dest.platform == "sink",
                    std::sync::atomic::Ordering::Relaxed,
                );
                state.vertical_primary_track.store(
                    vertical_track.unwrap_or(0xFF),
                    std::sync::atomic::Ordering::Relaxed,
                );
            }
            // A vertical destination with no 9:16 canvas on the wire yet has
            // nothing to send. Don't open the upstream connection - it would
            // just sit idle, get dropped on the platform's inactivity
            // timeout, and churn reconnects. Tear down any pump and wait for
            // the canvas; the card says what's missing. It spawns the
            // moment detection resolves (self-heals within a tick).
            // A running pump gets `VERTICAL_WAIT_GRACE` first: OBS coming
            // back from a crash publishes before its vertical encoder sends
            // a sequence header, and ending the session in that gap would
            // drop this destination off the stream it was being held on.
            if dest.wants_vertical() && vertical_track.is_none() {
                let gone_since = *vertical_gone_since
                    .entry(dest.id.clone())
                    .or_insert_with(Instant::now);
                let settled = gone_since.elapsed() >= VERTICAL_WAIT_GRACE && !ctrl.hold_active();
                if settled {
                    if let Some((_signature, handle)) = running.remove(&dest.id) {
                        stop_pump(&ctrl, &dest.id, handle).await;
                        ctrl.log(format!(
                            "[{}] vertical: the 9:16 canvas stopped - holding off connecting",
                            dest.name
                        ));
                    }
                }
                // Say so once per OBS session, and only once video is
                // flowing: before the first sequence header there is no way
                // to know whether a vertical canvas is coming. Without this
                // the destination sits silent for the whole stream.
                let video_known = !ctrl.ring.video_seq_headers.lock().is_empty();
                if ingest_alive
                    && video_known
                    && vertical_wait.missing(&dest.id, ctrl.publisher_token(), Instant::now())
                {
                    ctrl.log(format!(
                        "[{}] vertical: OBS isn't sending a 9:16 canvas, so nothing goes out. \
                         In OBS: Settings → Stream → Enhanced Broadcasting on, then pick your \
                         vertical canvas under Additional canvas. Or set this destination's \
                         Stream format to Horizontal.",
                        dest.name
                    ));
                }
                continue;
            }
            vertical_gone_since.remove(&dest.id);
            // Enhanced Broadcasting override: when the
            // /obs/multitrack-config proxy gets back a real
            // session-allocated IVS URL from Twitch's API, it stashes
            // it on the destination state. The egress MUST connect to
            // that IVS endpoint instead of the user's configured
            // `live.twitch.tv` - only the IVS edge runs the EB
            // transcoder pipeline. Pull the override (if any) here so
            // a change to it triggers the same URL-changed restart
            // path as a user editing the destination.
            let override_url = ctrl
                .destination_state(&dest.id)
                .eb_override_url
                .lock()
                .clone();
            // VOD-audio mode: when this is a Twitch destination with
            // vod_audio=true and we haven't yet fetched an IVS session
            // for it, fire one off in the background. The fetch task
            // populates eb_override_url; the next supervisor tick
            // (~2 s) reads it and restarts egress with the IVS URL.
            // Only triggers once ingest is alive - no point burning
            // Twitch API quota for a stream that hasn't started.
            if ingest_alive
                && override_url.is_none()
                && dest.platform == "twitch"
                && dest.vod_audio
                && !dest.stream_key.is_empty()
            {
                let state = ctrl.destination_state(&dest.id);
                // Single-flight: only one session fetch runs at a time.
                // Without this the supervisor would spawn a new API call
                // every ~2 s while no override is set, each allocating a
                // different IVS session and each triggering its own egress
                // restart. try_claim_vod_fetch also re-checks the override
                // under its mutex, so a fetch that just completed on the
                // previous tick can't race a redundant second one in.
                if state.try_claim_vod_fetch() {
                    let key = dest.stream_key.clone();
                    let want_eb = dest.vod_audio_inject_eb;
                    let ctrl_for_log = ctrl.clone();
                    let dest_id = dest.id.clone();
                    // Capture the session this fetch belongs to. If OBS
                    // disconnects before it returns, the epoch moves on and
                    // apply_vod_session_if_current drops the stale result.
                    let epoch = state.session_epoch();
                    tokio::spawn(async move {
                        let result = web::fetch_twitch_vod_session(key, want_eb).await;
                        // complete_vod_fetch applies the URL only if we're
                        // still in the session that asked for it, then releases
                        // the latch whatever the outcome. A tick that then
                        // observes the latch free re-checks the override (now
                        // Some on success) and skips, so no duplicate spawns.
                        match state.complete_vod_fetch(result, epoch) {
                            controller::VodFetchOutcome::Applied => ctrl_for_log.log(format!(
                                "[{}] VOD-audio session allocated by Twitch{}",
                                dest_id,
                                if want_eb { " (with EB ladder)" } else { "" }
                            )),
                            controller::VodFetchOutcome::DiscardedStale => {
                                ctrl_for_log.log(format!(
                                    "[{}] VOD-audio: discarded stale session - publisher \
                                 reconnected while the request was in flight",
                                    dest_id
                                ))
                            }
                            controller::VodFetchOutcome::Failed => ctrl_for_log.log(format!(
                                "[{}] VOD-audio: Twitch API call failed - retrying on next tick",
                                dest_id
                            )),
                        }
                    });
                }
            }
            let effective_url = override_url.as_deref().unwrap_or(url.as_str()).to_string();
            let url = &effective_url;
            let signature = pump_signature(url, &dest.stream_format, &dest.audio_track);
            // A change during a crash-protection hold, or while the delay
            // still airs after OBS left, waits: dropping OBS clears Twitch's
            // session URL, and restarting now would take the destination off
            // the reconnect screen or cut the rest of the delay.
            let settled = !ctrl.hold_active() && ctrl.tail_left().is_none();
            let needs_restart = match running.get(&dest.id) {
                Some((running_signature, handle)) => {
                    (running_signature != &signature && settled) || handle.is_finished()
                }
                None => true,
            };
            if needs_restart {
                if let Some((_old_signature, handle)) = running.remove(&dest.id) {
                    stop_pump(&ctrl, &dest.id, handle).await;
                }
                // Don't open a fresh egress while OBS isn't sending -
                // we'd either burn TCP to Twitch / YouTube for an empty
                // publish slot, or sit blocked in next_or_wait. The
                // pump itself bails out cleanly on ingest loss; here we
                // just refuse to spawn its replacement until ingest is
                // back. The next supervisor tick (~2 s) re-checks.
                // During a crash-protection hold it starts anyway: a
                // destination switched on mid-hold goes onto the
                // reconnect screen with the others (`pump_dest`).
                if !ingest_alive && !ctrl.hold_active() {
                    continue;
                }
                let state = ctrl.destination_state(&dest.id);
                // Defensive: a previous teardown may have left the
                // shutdown flag set on the (cached) Arc. Reset it before
                // the new pump enters its loop or it would immediately
                // send deleteStream and exit.
                state
                    .shutdown_requested
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                // Enhanced Broadcasting (multi-track video) pass-through
                // follows the per-destination IVS session, not the
                // platform. The /obs/multitrack-config proxy sets
                // eb_override_url on exactly one Twitch destination
                // (the one whose stream key it sent to Twitch's API);
                // ONLY that destination owns a session-allocated
                // transcoder ladder. A second Twitch destination -
                // simulcasting to a different Twitch account - has no
                // IVS session here, so it must NOT receive raw
                // multi-track tags (they'd collide on Twitch's edge
                // with the first dest's session). It falls back to the
                // single-track flatten just like a YouTube destination.
                let has_eb_session = override_url.is_some();
                state
                    .pass_through_multitrack_video
                    .store(has_eb_session, std::sync::atomic::Ordering::Relaxed);
                // Audio egress policy from the destination's audio_track
                // setting + platform. Multi-track passthrough is decoupled
                // from EB: Twitch's regular ingest (live.twitch.tv) has
                // accepted VOD audio (OBS "Pista VOD de Twitch", wire
                // TrackId 1) bit-faithfully for years, so any Twitch dest
                // passes through by default. Only Twitch consumes a second
                // audio track, so every other platform keeps a single track
                // (the live track by default, or the clean track 1 for
                // copyright-safe routing to YouTube / Kick).
                let is_twitch = dest.platform == "twitch";
                let (audio_passthrough, audio_track) = match dest.audio_track.as_str() {
                    // Live track only, on every platform.
                    "1" => (false, 0u8),
                    // The clean / second track only, flattened to one track.
                    "2" => (false, 1u8),
                    // "both" is meaningful only on Twitch; elsewhere it
                    // degrades to the single live track.
                    "both" => (is_twitch, 0u8),
                    // "auto" (and any legacy value): Twitch keeps both tracks,
                    // everyone else keeps the live track.
                    _ => (is_twitch, 0u8),
                };
                state
                    .audio_passthrough
                    .store(audio_passthrough, std::sync::atomic::Ordering::Relaxed);
                state
                    .audio_track
                    .store(audio_track, std::sync::atomic::Ordering::Relaxed);
                let label = dest.name.clone();
                let handle = tokio::spawn(controller::run_egress(
                    ctrl.clone(),
                    label,
                    url.clone(),
                    state,
                ));
                running.insert(dest.id.clone(), (signature, handle));
                ctrl.log(format!("[{}] starting egress", dest.name));
            }
        }

        // Close a hold whose time ran out, and keep a reconnect loop encoded
        // for each live destination's resolution, so a hold starts without
        // waiting a second or two on the encoder.
        ctrl.expire_hold();
        ctrl.check_ingest_freeze();
        if ingest_alive && crash_settings.enabled {
            for id in running.keys() {
                let dest = ctrl.destination_state(id);
                crash_hold::prebuild_for(&ctrl, &dest, &ctrl.slate_cache, &crash_settings);
            }
        }
        // Likewise the delay transition's screens, so a delay turned on, up,
        // down or off plays its own at once: one per delay likely to come
        // when its words name it, the likeliest first and one at a time.
        // The dashboard is told whether they are all ready; with none to
        // build (no delay armed or in a profile to name, or no destination
        // whose video a screen can stand in for) it is told nothing.
        let screens = match ingest_alive && transition_settings.any_screen() && !running.is_empty()
        {
            true => transition_screens(&ctrl, &transition_settings, &rx.borrow().profiles),
            false => Vec::new(),
        };
        let mut screens_ready = None;
        if !screens.is_empty() {
            let (mut all_ready, mut shapes) = (true, std::collections::HashSet::new());
            for id in running.keys() {
                match crash_hold::screen_targets(&ctrl, &ctrl.destination_state(id)) {
                    // Its video isn't known yet: nothing is ready for it.
                    None => all_ready = false,
                    Some(targets) => {
                        shapes.extend(targets.iter().copied());
                        all_ready &= crash_hold::prebuild_screens(
                            &ctrl.transition_cache,
                            &screens,
                            &targets,
                        );
                    }
                }
            }
            ctrl.transition_cache
                .keep_room_for(screens.len() * shapes.len());
            screens_ready = (!shapes.is_empty() || !all_ready).then_some(all_ready);
        }
        ctrl.set_transition_screens_ready(screens_ready);

        let idle = running
            .is_empty()
            .then(|| idle_reason(!desired.is_empty(), ingest_alive));
        if idle != idle_said {
            if let Some(reason) = idle {
                log_line!("[egress] idle - {reason}");
            }
            idle_said = idle;
        }

        // Wake at most every 2 s to re-check ingest_alive, finished
        // pumps, and desired-set membership. Important: this MUST fire
        // even when `running` is empty, otherwise the supervisor blocks
        // forever after refusing to spawn while ingest was dead, and
        // OBS connecting wouldn't wake anything. (Before this change,
        // users had to toggle a destination off+on to get the supervisor
        // to look at the world again.) Settings changes still preempt
        // the wait via `rx.changed()` for instant response.
        // ── Behaviour: auto-pre-arm on stream start ───────────────
        //
        // Edge-detect ingest_alive going false -> true. That's the
        // moment OBS's publisher handshake just completed. Pre-arm
        // fires once per publisher session (the edge condition
        // self-limits) and only when nothing is already armed (so a
        // user who pre-armed and then manually disarmed in the same
        // session doesn't get auto-rearmed).
        {
            let s = rx.borrow();
            let armed_now = ctrl.armed_delay_ms();
            if !prev_ingest_alive
                && ingest_alive
                && s.auto_arm_on_connect
                && armed_now == 0
                && s.auto_arm_delay_ms > 0
            {
                // arm_delay sets target=0 -> non-active, so it'll also
                // flip Controller's auto_activate_pending slot true.
                // That means a pre-arm + auto-activate combo auto-goes-
                // live without the streamer touching anything.
                ctrl.arm_delay(s.auto_arm_delay_ms);
                ctrl.log(format!(
                    "pre-arm: stream started -> armed {} s of delay",
                    s.auto_arm_delay_ms / 1000
                ));
            }
        }

        // ── Behaviour: auto-activate when ready ────────────────────
        //
        // Fires once per arm action, gated by Controller's
        // `auto_activate_pending` slot (set by arm_delay when arming
        // from a non-active state, cleared by activate_delay /
        // stop_delay / begin_publish). This makes Cut actually stick:
        // after the streamer cuts, the slot is clear and the next
        // phase-reverts-to-ready tick doesn't snap us back to active.
        // A subsequent re-arm refills the slot, so the NEXT arm cycle
        // still auto-activates as expected.
        //
        // Phase check stays as the readiness signal - we fire when the
        // buffer's actually full enough, not the instant the slot is
        // pending. If the slot is pending but activate_delay returns
        // BufferShort (a transient race where phase reports ready but
        // the stricter buffer check disagrees), we quietly skip; the
        // slot stays true so the next tick retries.
        {
            let s = rx.borrow();
            if ctrl.auto_activates(s.auto_activate_when_ready)
                && ctrl.phase() == "ready"
                && ctrl.target_delay_ms() == 0
            {
                match ctrl.activate_delay() {
                    Ok(ms) => ctrl.log(format!(
                        "auto-activate: buffer ready -> live with {} s delay",
                        ctrl.delay_runs_ms(ms) / 1000
                    )),
                    Err(_) => {
                        // Phase said "ready" but activate_delay's
                        // stricter buffer check disagreed. Quietly skip;
                        // next 2 s tick re-evaluates. The pending slot
                        // stays set (activate_delay didn't reach the
                        // Ok arm) so the retry actually happens.
                    }
                }
            }
        }
        // ── Capacity: does the armed delay fit this stream? ────────────
        //
        // Auto-arm above, and the delay saved from last time, were armed
        // before there was a bitrate to check them against. A few seconds
        // in, the meter has settled; check then, and say so if it doesn't
        // fit (log, /state, and a quiet tray notice).
        if ingest_alive && !prev_ingest_alive {
            live_since = Some(Instant::now());
        } else if !ingest_alive {
            live_since = None;
        }
        if live_since.is_some_and(|since| since.elapsed() >= CAPACITY_CHECK_AFTER) {
            ctrl.check_armed_capacity();
        }
        let short_seq = ctrl.capacity_short_seq();
        if short_seq != noticed_short {
            noticed_short = short_seq;
            #[cfg(windows)]
            if let Some(short) = ctrl.capacity_short() {
                tray::notify_notice(&short.message);
            }
        }
        prev_ingest_alive = ingest_alive;

        let periodic_wake = tokio::time::sleep(Duration::from_secs(2));
        tokio::select! {
            ch = rx.changed() => {
                if ch.is_err() { return; }
                // Mirror the ingest key on every settings change.
                ctrl.update_ingest_key(rx.borrow().ingest_key.clone());
            }
            _ = periodic_wake => {
                // One or more pumps exited unexpectedly. Drop dead ones
                // so the diff loop above respawns them.
                running.retain(|_, (_, h)| !h.is_finished());
            }
        }
    }
}

/// Spawn / reap / kill the `instantclone sink` child that backs "Local
/// test sink" destinations. Called every supervisor tick.
///
/// Lifecycle rules:
/// * want && not running  → spawn (throttled to one attempt / 10 s so a
///   port conflict doesn't respawn-spam every 2 s tick)
/// * want && running      → no-op (one child serves all sink dests)
/// * !want && running     → kill; the destination was disabled/removed
/// * child died on its own → reap + log, next tick may respawn
///
/// The child's `[sink]`-prefixed lines are forwarded into the dashboard
/// log ring, so "publish accepted" and the 1 Hz stat lines show up in
/// the Logs tab - that's the whole point of a testing destination.
/// What a running pump was started with: its URL, and the settings a pump
/// reads only when it starts (stream format, audio track). A change to any
/// of them restarts it: switching a live destination between horizontal and
/// vertical mid-stream would otherwise send the new canvas's frames against
/// the old canvas's sequence header until the next cut.
fn pump_signature(url: &str, stream_format: &str, audio_track: &str) -> String {
    format!("{url}\n{stream_format}\n{audio_track}")
}

/// Stop a destination's pump: ask it to close its session cleanly (the
/// platform gets its goodbye instead of a dropped connection), give it 1.5 s,
/// then abort whatever is left - a pump stuck in a connect loop would
/// otherwise run on detached. A pump cut off mid-send never clears its own
/// state, so it is cleared here: it no longer reads as live, and its read
/// position no longer holds back the buffer's trim.
async fn stop_pump(
    ctrl: &controller::Controller,
    id: &str,
    handle: tokio::task::JoinHandle<std::io::Result<()>>,
) {
    let state = ctrl.destination_state(id);
    state
        .shutdown_requested
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let abort = handle.abort_handle();
    let _ = tokio::time::timeout(Duration::from_millis(1500), handle).await;
    abort.abort();
    state
        .egress_alive
        .store(false, std::sync::atomic::Ordering::Relaxed);
    state
        .consumer_seq
        .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
}

async fn manage_test_sink(
    child: &mut Option<tokio::process::Child>,
    last_spawn: &mut Option<std::time::Instant>,
    want: bool,
    ctrl: &Arc<controller::Controller>,
) {
    // Reap first: a child that died (port conflict, crash) must not
    // count as running, or we would never respawn it.
    if let Some(c) = child.as_mut() {
        if let Ok(Some(status)) = c.try_wait() {
            ctrl.log(format!("[test-sink] exited ({status})"));
            *child = None;
        }
    }
    if !want {
        if let Some(mut c) = child.take() {
            let _ = c.kill().await;
            ctrl.log("[test-sink] stopped - no sink destination enabled");
        }
        return;
    }
    if child.is_some() {
        return;
    }
    if let Some(t) = last_spawn {
        if t.elapsed() < Duration::from_secs(10) {
            return;
        }
    }
    *last_spawn = Some(std::time::Instant::now());
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            ctrl.log(format!("[test-sink] can't locate own exe: {e}"));
            return;
        }
    };
    let mut cmd = tokio::process::Command::new(exe);
    cmd.args([
        "sink",
        "--port",
        &config::SINK_RTMP_PORT.to_string(),
        "--web-port",
        &config::SINK_WEB_PORT.to_string(),
        "--parent-pid",
        &std::process::id().to_string(),
    ])
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped())
    // The runtime dropping the supervisor task (app quit) takes the
    // child with it, and --parent-pid makes the sink leave on its own when
    // the app is killed or crashes: no orphaned sink holding the ports.
    .kill_on_drop(true);
    // The parent runs without a console (windows_subsystem = windows);
    // without this flag the child would flash one open.
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    match cmd.spawn() {
        Ok(mut c) => {
            if let Some(out) = c.stdout.take() {
                tokio::spawn(forward_sink_lines(out, ctrl.clone()));
            }
            if let Some(err) = c.stderr.take() {
                tokio::spawn(forward_sink_lines(err, ctrl.clone()));
            }
            ctrl.log(format!(
                "[test-sink] started - rtmp :{}, live player http://127.0.0.1:{}/",
                config::SINK_RTMP_PORT,
                config::SINK_WEB_PORT
            ));
            *child = Some(c);
        }
        Err(e) => ctrl.log(format!("[test-sink] failed to spawn: {e}")),
    }
}

/// Pipe one of the sink child's output streams into the dashboard log.
/// Only `[sink...]`-prefixed lines pass - the startup banner box art and
/// blank lines stay out of the 512-entry log ring.
async fn forward_sink_lines(
    stream: impl tokio::io::AsyncRead + Unpin,
    ctrl: Arc<controller::Controller>,
) {
    use tokio::io::AsyncBufReadExt;
    let mut lines = tokio::io::BufReader::new(stream).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if line.starts_with("[sink") {
            ctrl.log(line);
        }
    }
}

async fn supervise_web(
    mut rx: watch::Receiver<Settings>,
    ctrl: Arc<controller::Controller>,
    tx: Arc<watch::Sender<Settings>>,
    cfg_path: PathBuf,
    auth: Arc<auth::AuthState>,
) {
    let mut current_addr = rx.borrow().web_addr();
    let spawn_one = |addr: String| {
        tokio::spawn(web::run(
            addr,
            ctrl.clone(),
            tx.clone(),
            cfg_path.clone(),
            auth.clone(),
        ))
    };
    let mut handle = spawn_one(current_addr.clone());
    loop {
        tokio::select! {
            r = &mut handle => {
                log_line!("[web] task ended: {:?}", r);
                tokio::time::sleep(Duration::from_secs(1)).await;
                handle = spawn_one(current_addr.clone());
            }
            ch = rx.changed() => {
                if ch.is_err() { return; }
                let new_addr = rx.borrow().web_addr();
                if new_addr != current_addr {
                    log_line!("[web] hot-restart {} → {}", current_addr, new_addr);
                    handle.abort();
                    let _ = (&mut handle).await;
                    current_addr = new_addr;
                    handle = spawn_one(current_addr.clone());
                }
            }
        }
    }
}

/// Resolve a port conflict. Returns `Some(new_port)` to bind a fallback,
/// or `None` to exit cleanly.
///
/// Windows asks with native dialogs, since the release build has no console
/// to print to (see `portcheck::ask_user`). Picking the InstantClone that is
/// already running opens its dashboard before this copy leaves.
#[cfg(windows)]
fn resolve_port_conflict(
    role: portcheck::PortRole,
    port: u16,
    host: &str,
    starting_copy: bool,
) -> Option<u16> {
    use portcheck::ConflictChoice;
    log_line!("[preflight] {} :{port} is already in use", role.label());
    let owner = portcheck::find_process_on_port(port);
    let proposed = portcheck::find_free_port(host, port.saturating_add(1), 9);
    match portcheck::ask_user(role, port, owner, proposed, starting_copy) {
        ConflictChoice::SwitchPort(p) => Some(p),
        ConflictChoice::UseRunning(web_port) => {
            // Its settings didn't say: on its dashboard port, that's this one.
            let dashboard = web_port.or((role == portcheck::PortRole::Dashboard).then_some(port));
            if let Some(dashboard) = dashboard {
                open_browser(&format!("http://127.0.0.1:{dashboard}/"));
            } else {
                portcheck::show_error(
                    "InstantClone",
                    "InstantClone keeps its settings somewhere else, so this can't tell \
                     where its dashboard is.\n\nOpen it from the InstantClone icon in the tray.",
                );
            }
            None
        }
        ConflictChoice::Quit => None,
    }
}

/// Headless resolution (VPS / Linux desktop): there is no modal to show, so
/// fall forward to the next free port in the +1..+9 window and print the move
/// loudly, mirroring what the Windows modal proposes. The new port is
/// persisted by the caller so OBS / the dashboard can be repointed once. If
/// the whole window is busy, print an actionable error and exit.
#[cfg(not(windows))]
fn resolve_port_conflict(
    role: portcheck::PortRole,
    port: u16,
    host: &str,
    _starting_copy: bool,
) -> Option<u16> {
    let label = role.label();
    match portcheck::find_free_port(host, port.saturating_add(1), 9) {
        Some(new_port) => {
            log_line!(
                "[preflight] {label} :{port} is already in use. Moved to :{new_port} - \
                 point OBS (and the dashboard URL) at the new port."
            );
            Some(new_port)
        }
        None => {
            let msg = format!(
                "{label} :{port} is already in use and no free port was found in \
                 :{port}..:{}. Free the port or set a different one in \
                 instantclone.config.json, then relaunch.",
                port.saturating_add(9)
            );
            notify_fatal("InstantClone port conflict", &msg);
            None
        }
    }
}

/// Surface a pre-runtime problem the user must see (fatal errors, and the
/// settings-reset notice) on every platform. The Windows release
/// build has no console, and a Linux desktop launched from a `.desktop` entry
/// has none either, so a bare stderr line would vanish. Always print, then add
/// the platform's native surface on top.
fn notify_fatal(title: &str, body: &str) {
    log_line!("{body}");
    #[cfg(windows)]
    portcheck::show_error(title, body);
    #[cfg(target_os = "linux")]
    {
        // Desktop toast via libnotify. Best effort: on a headless box notify-send
        // is absent and the spawn just fails, which is fine because stderr is
        // already visible in the terminal / journal there.
        let _ = std::process::Command::new("notify-send")
            .args(["-u", "critical", title, body])
            .spawn();
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = title;
}

/// Settle the port this copy will listen on: reserved for it, and free on
/// this PC. On a conflict the user picks another port (`resolve_port_conflict`,
/// which writes it into `port`) and that one is settled the same way; None
/// when they chose to quit.
///
/// When relaunched by a restart / self-update, the outgoing instance may
/// still be releasing its port (the OS can report it busy, even owned by the
/// now-dead PID, for a brief window after exit). Both checks wait through
/// that window instead of popping the "switch port?" modal, which would
/// otherwise block the relaunch.
fn settle_port(
    role: portcheck::PortRole,
    port: &mut u16,
    host: &str,
    relaunched: bool,
) -> Option<instance_lock::SessionClaim> {
    let wait = if relaunched {
        Duration::from_secs(2)
    } else {
        Duration::ZERO
    };
    loop {
        let reservation = instance_lock::reserve_port(*port, wait);
        // Refused: another InstantClone starting right now claimed it,
        // maybe before it has bound it, so no process shows on the port.
        let starting_copy = reservation.is_none();
        if let Some(reservation) = reservation {
            if port_free_with_grace(&format!("{host}:{port}"), relaunched) {
                return Some(reservation);
            }
        }
        *port = resolve_port_conflict(role, *port, host, starting_copy)?;
    }
}

/// Is `addr` bindable? When `grace` is set (we were relaunched by a restart /
/// self-update), wait out the outgoing instance's socket-release window before
/// deciding it's taken - so a normal handoff never trips the conflict path.
/// Returns the moment the port frees, so the common case is instant; a
/// genuine conflict still falls through after the window.
fn port_free_with_grace(addr: &str, grace: bool) -> bool {
    if grace {
        portcheck::wait_until_bindable(addr, Duration::from_secs(20))
    } else {
        portcheck::is_port_free(addr)
    }
}

/// Make the folder holding the exe our working directory, so every relative
/// path in Settings (config, buffer, trace log, overlays) lands next to the
/// binary no matter who launched us or from where.
///
/// "Start with Windows" is the case that forces this: entries under the Run
/// key inherit `C:\Windows\System32` as their working directory, which no
/// unelevated process may write. Without the anchor, autostart reads no
/// config (so every setting silently reverts to defaults) and then dies on
/// `Access is denied (os error 5)` while creating the delay buffer. A
/// `.desktop` autostart entry on Linux has the same shape of bug, landing in
/// `$HOME` instead - writable, so it fails quietly rather than loudly.
///
/// Skipped when `CONFIG_PATH` is set: that's an explicit "I've chosen the
/// layout" signal (a second instance, a service install), and moving the
/// ground under that would be the surprise. It is also the escape hatch for
/// `cargo run`, which otherwise keeps its files beside the built exe under
/// `target/`.
fn anchor_working_dir_to_exe() {
    let exe = std::env::current_exe().ok();
    let config_path_set = std::env::var_os("CONFIG_PATH").is_some();
    let here = std::env::current_dir().ok();
    let Some(dir) = anchor_dir(
        exe.as_deref(),
        config_path_set,
        here.as_deref().map(has_config),
        exe_dir_writable(exe.as_deref()),
    ) else {
        return;
    };
    if let Err(e) = std::env::set_current_dir(&dir) {
        // Nothing is broken yet - we're simply still where we started, which
        // is the pre-fix behaviour. The buffer dialog reports the absolute
        // path if this turns into a real failure.
        log_line!("could not switch to {}: {e}", dir.display());
    }
}

/// Open the delay buffer at `preferred` (beside the settings), with the
/// path it ended up at. A relative buffer path that can't be created there,
/// such as a read-only settings folder named by CONFIG_PATH, falls back to
/// the working directory, where it lived before it moved beside the
/// settings. The first error is the one reported. A file another copy
/// holds is not a folder problem: that copy is named, rather than a second
/// buffer quietly opened somewhere else.
fn open_buffer(
    preferred: &std::path::Path,
    settings: &Settings,
) -> std::io::Result<(Arc<buffer::DiskRing>, PathBuf)> {
    let bytes = settings.buffer_bytes();
    let legacy = &settings.buffer_path;
    match buffer::DiskRing::create(preferred, bytes) {
        Ok(ring) => Ok((Arc::new(ring), preferred.to_path_buf())),
        Err(e) if e.kind() == std::io::ErrorKind::ResourceBusy => Err(e),
        Err(e) if legacy.is_relative() && preferred != legacy.as_path() => {
            buffer::DiskRing::create(legacy, bytes)
                .map(|ring| (Arc::new(ring), legacy.clone()))
                .map_err(|_| e)
        }
        Err(e) => Err(e),
    }
}

/// The "common causes" list for a buffer that would not open, written for the
/// platform the user is actually on.
///
/// One shared list used to name Program Files and antivirus everywhere, so a
/// Linux user staring at `Permission denied` was told to go and check a folder
/// that Windows protects. This is the one moment the copy has to be useful.
fn buffer_failure_causes() -> &'static str {
    #[cfg(windows)]
    {
        concat!(
            "- Another instance of InstantClone is still running\n",
            "                     - Antivirus or backup software is scanning the file\n",
            "                     - The drive is full or read-only\n",
            "                     - InstantClone sits in a folder Windows protects (Program Files)\n",
            "                     - The path is on a removable drive that's disconnected",
        )
    }
    #[cfg(not(windows))]
    {
        concat!(
            "- Another instance of InstantClone is still running\n",
            "                     - The folder is not writable by this user. A binary kept in\n",
            "                       /usr/local/bin keeps its files in the directory you launch\n",
            "                       it from, so check that you can write there.\n",
            "                     - The disk is full, mounted read-only, or over quota\n",
            "                     - The path is on a removable or network mount that is not attached",
        )
    }
}

/// Whether we could actually keep our files next to the exe, or None when
/// the question does not apply.
///
/// Only asked on unix, and the reason is install convention. A Windows
/// InstantClone is a portable exe that lives in its own folder, so its
/// directory is writable and anchoring there is what makes the files
/// findable. The idiomatic Linux install is the opposite: the binary goes in
/// `/usr/local/bin` and is root-owned, so anchoring points every default
/// path at a directory the user cannot write. That is not a degraded
/// experience, it is a cold start that fails outright - the ring buffer
/// cannot be created, and the app exits before it ever listens.
///
/// `access(W_OK)` rather than a permissions bit: the mode says `/usr/local/bin`
/// is writable by its owner, and its owner is root.
#[cfg(unix)]
fn exe_dir_writable(exe: Option<&std::path::Path>) -> Option<bool> {
    use std::os::unix::ffi::OsStrExt;
    let dir = exe?.parent()?;
    let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: `c` is a valid NUL-terminated path for the duration of the call.
    Some(unsafe { libc::access(c.as_ptr(), libc::W_OK) } == 0)
}

/// Windows keeps the unconditional behaviour: there the exe folder is the
/// install, and the case anchoring exists for (a startup entry handed
/// `C:\Windows\System32`) has no writable alternative to fall back to.
#[cfg(not(unix))]
fn exe_dir_writable(_exe: Option<&std::path::Path>) -> Option<bool> {
    None
}

/// The settings file name, as `cfg_path` below defaults to it.
const CONFIG_FILE_NAME: &str = "instantclone.config.json";

/// Does this directory already hold a settings file we would load?
fn has_config(dir: &std::path::Path) -> bool {
    dir.join(CONFIG_FILE_NAME).is_file()
}

/// Where to move to before anything reads a relative path, or None to stay put.
///
/// `config_here` says whether the directory we started in already holds a
/// settings file. That is the whole difference between the two reasons we get
/// called with an odd working directory:
///
/// - Windows hands a startup entry `C:\Windows\System32`, which has no
///   settings file and is not writable. Moving is the fix for the "Access is
///   denied" crash, and there is nothing there to lose.
/// - Someone launched from their own data folder (a shortcut with a "Start
///   in", or a terminal). That folder holds their destinations and stream
///   keys. Moving would silently hand them a factory-fresh install while
///   their real config sat untouched a few directories away.
///
/// So: an existing settings file wins, and we stay where it is.
/// The directory `anchor_working_dir_to_exe` should move to, or None to stay
/// put. Split out from the env + chdir so the rule is testable without
/// mutating the process's working directory under other tests.
fn anchor_dir(
    exe: Option<&std::path::Path>,
    config_path_set: bool,
    config_here: Option<bool>,
    exe_dir_writable: Option<bool>,
) -> Option<PathBuf> {
    if config_path_set || config_here == Some(true) {
        return None;
    }
    // Known-unwritable exe folder: staying where we are is the only option
    // that can work. See `exe_dir_writable` - this is the `/usr/local/bin`
    // install, where anchoring turns a normal first run into a cold start
    // that cannot create its buffer. `None` means the question was not asked
    // (Windows), which keeps that path exactly as it was.
    if exe_dir_writable == Some(false) {
        return None;
    }
    // A bare "instantclone.exe" yields an empty parent, and an exe at a
    // filesystem root yields none: in both cases there is nowhere to move to.
    exe?.parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(PathBuf::from)
}

/// A second copy of a running setup was launched: bring the user to the
/// copy that is already running, and change nothing. Its dashboard port is
/// read straight from the settings file it keeps current; nothing here
/// writes that file. Autostart (`--no-browser`) stays silent, since a login
/// item firing while the user already started InstantClone by hand is not a
/// request to see anything.
fn show_running_instance(cfg_path: &std::path::Path, suppress_browser: bool) {
    let web_port =
        Settings::load(cfg_path).map_or_else(|_| Settings::defaults().web_port, |s| s.web_port);
    let url = format!("http://127.0.0.1:{web_port}/");
    log_line!("InstantClone is already running with these settings: see {url}");
    if suppress_browser {
        return;
    }
    // The running copy may be stuck at a prompt or hung: a tab that can't
    // connect, and nothing else, would leave the user guessing.
    let dashboard = std::net::SocketAddr::from(([127, 0, 0, 1], web_port));
    if std::net::TcpStream::connect_timeout(&dashboard, Duration::from_secs(2)).is_err() {
        notify_fatal(
            "InstantClone is already running",
            "InstantClone is already running with these settings, but its dashboard \
             isn't answering. It may be waiting on a question in another window. If it \
             stays stuck, end it (on Windows, from Task Manager) and start it again.",
        );
        return;
    }
    open_browser(&url);
}

/// What tells this setup apart in the tray: the name of the folder its
/// settings live in.
#[cfg(windows)]
fn setup_label(cfg_path: &std::path::Path) -> String {
    std::path::absolute(cfg_path)
        .ok()
        .and_then(|p| {
            p.parent()?
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "InstantClone".to_string())
}

/// Resolves when the OS asks us to stop, naming the signal. Ctrl-C
/// everywhere; on unix also SIGTERM, which is how `systemctl stop`,
/// `docker stop` and a shutdown end a service. Without it the process just
/// died there: no goodbye to the platforms, the trace and the integration
/// counters unflushed, the buffer file left on disk.
async fn stop_signal() -> &'static str {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            return tokio::select! {
                _ = tokio::signal::ctrl_c() => "ctrl-c",
                _ = term.recv() => "SIGTERM",
            };
        }
    }
    let _ = tokio::signal::ctrl_c().await;
    "ctrl-c"
}

/// Open `url` in the default browser.
///
/// Windows asks the shell directly rather than going through a hidden
/// `cmd /c start`: antivirus engines score an unsigned app that spawns
/// hidden shells as malware (issue #101). Runs on its own thread because
/// the shell call can take a moment and needs COM set up on its thread.
#[cfg(windows)]
fn open_browser(url: &str) {
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let url = url.to_string();
    std::thread::spawn(move || {
        let verb: Vec<u16> = "open\0".encode_utf16().collect();
        let target: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        // ShellExecute returns a value above 32 on success (its documented
        // contract, kept from 16-bit Windows).
        let result = unsafe {
            CoInitializeEx(
                std::ptr::null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            );
            let result = ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            ) as isize;
            CoUninitialize();
            result
        };
        if result <= 32 {
            log_line!("[browser] could not open {url} (ShellExecute code {result})");
        }
    });
}

/// Open `url` in the default browser.
#[cfg(unix)]
fn open_browser(url: &str) {
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(not(target_os = "macos"))]
    let opener = "xdg-open";
    if let Err(e) = std::process::Command::new(opener).arg(url).spawn() {
        log_line!("[browser] could not open {url} ({opener}: {e})");
    }
}

/// Create the overlays directory (if missing) and drop the folder README
/// plus the hand-write example, if absent. Idempotent - safe on every
/// startup; user edits are never overwritten. The built-in *overlays*
/// themselves are no longer dropped here: the dashboard bakes the Studio
/// presets to real files on first load (see `seedPresets`).
fn ensure_overlays_dir(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    let drop = |name: &str, body: &str| {
        let path = dir.join(name);
        if !path.exists() {
            let _ = std::fs::write(&path, body);
        }
    };
    drop("README.md", OVERLAY_README);
    drop("custom-template.html", OVERLAY_CUSTOM_TEMPLATE);
}

// Embedded straight from the canonical files in ../overlays/ so a binary
// install drops the *same* content that lives in the repo. include_str!
// keeps them in lockstep - no risk of drifting silently.
const OVERLAY_README: &str = include_str!("../overlays/README.md");
const OVERLAY_CUSTOM_TEMPLATE: &str = include_str!("../overlays/custom-template.html");

#[cfg(test)]
mod tests {
    use super::anchor_dir;
    use std::path::{Path, PathBuf};

    #[test]
    fn vertical_wait_logs_once_per_session_after_the_grace() {
        let mut log = super::VerticalWaitLog::default();
        let start = std::time::Instant::now();
        let later = start + super::VERTICAL_WAIT_GRACE;
        assert!(
            !log.missing("tiktok", 1, start),
            "first look only starts the clock"
        );
        assert!(!log.missing("tiktok", 1, start + std::time::Duration::from_millis(10)));
        assert!(
            log.missing("tiktok", 1, later),
            "logs once the grace has passed"
        );
        assert!(
            !log.missing("tiktok", 1, later),
            "and only once per session"
        );
        assert!(
            !log.missing("tiktok", 2, later),
            "a new OBS session starts over"
        );
        log.retain(|id| id != "tiktok");
        assert!(log.seen.is_empty(), "deleted destinations are forgotten");
    }

    /// "Add a destination" is only the answer when there is none: with
    /// destinations ready, the usual idle is OBS simply not streaming.
    #[test]
    fn the_idle_line_says_what_is_actually_missing() {
        assert!(super::idle_reason(false, false).contains("no destination is switched on"));
        assert!(super::idle_reason(false, true).contains("no destination is switched on"));
        assert_eq!(
            super::idle_reason(true, false),
            "waiting for OBS to start streaming"
        );
        assert!(super::idle_reason(true, true).starts_with("OBS is live"));
    }

    #[test]
    fn anchor_dir_leaves_an_explicit_config_path_alone() {
        let exe = PathBuf::from("C:/Users/me/Desktop/InstantClone/instantclone.exe");
        assert_eq!(
            anchor_dir(Some(&exe), true, Some(false), None),
            None,
            "CONFIG_PATH means the user chose the layout - don't move"
        );
    }

    /// The upgrade case. A 0.1.13 user who launched from their own data
    /// folder has their destinations and stream keys there. Moving to the exe
    /// folder would hand them a factory-fresh install with everything
    /// apparently gone, while the real file sat untouched where they left it.
    #[test]
    fn anchor_dir_leaves_an_existing_install_where_it_already_lives() {
        let exe = PathBuf::from("C:/Program Files/InstantClone/instantclone.exe");
        assert_eq!(
            anchor_dir(Some(&exe), false, Some(true), None),
            None,
            "a settings file in the launch folder is an install, not an accident"
        );
        // The autostart case is unchanged: System32 holds no settings file,
        // so there is nothing to preserve and moving is still the fix.
        assert_eq!(
            anchor_dir(Some(&exe), false, Some(false), None),
            Some(PathBuf::from("C:/Program Files/InstantClone"))
        );
        // Unknown (the current directory could not be read) behaves like the
        // autostart case rather than blocking the fix.
        assert_eq!(
            anchor_dir(Some(&exe), false, None, None),
            Some(PathBuf::from("C:/Program Files/InstantClone"))
        );
    }

    /// The idiomatic Linux install: the binary goes in /usr/local/bin, which
    /// is root-owned. Anchoring there points every relative default at a
    /// directory the user cannot write, and the first thing that needs one is
    /// the ring buffer - so the app does not start in a degraded way, it does
    /// not start at all. Staying where the user launched from is the only
    /// answer that works.
    #[test]
    fn anchor_dir_stays_put_when_the_exe_folder_is_not_writable() {
        let exe = PathBuf::from("/usr/local/bin/instantclone");
        assert_eq!(
            anchor_dir(Some(&exe), false, Some(false), Some(false)),
            None,
            "a root-owned bin directory is not somewhere to keep a 300 MB buffer"
        );
        // Writable, so the portable-folder layout still anchors and the files
        // stay findable next to the binary.
        assert_eq!(
            anchor_dir(Some(&exe), false, Some(false), Some(true)),
            Some(PathBuf::from("/usr/local/bin"))
        );
        // Not asked (Windows): unchanged from before this rule existed.
        assert_eq!(
            anchor_dir(Some(&exe), false, Some(false), None),
            Some(PathBuf::from("/usr/local/bin"))
        );
        // An existing config still wins over everything - that rule is about
        // not moving someone's install, and it does not depend on this one.
        assert_eq!(anchor_dir(Some(&exe), false, Some(true), Some(true)), None);
    }

    #[test]
    fn anchor_dir_stays_put_when_the_exe_is_unknown_or_parentless() {
        assert_eq!(anchor_dir(None, false, Some(false), None), None);
        assert_eq!(
            anchor_dir(
                Some(Path::new("instantclone.exe")),
                false,
                Some(false),
                None
            ),
            None
        );
    }

    /// A running pump restarts when anything it only reads at start
    /// changes: the URL, the stream format, or the audio track.
    #[test]
    fn a_pump_restarts_for_its_url_format_or_audio_track() {
        let base = super::pump_signature("rtmp://a/app/key", "horizontal", "auto");
        assert_eq!(
            base,
            super::pump_signature("rtmp://a/app/key", "horizontal", "auto")
        );
        for changed in [
            super::pump_signature("rtmp://b/app/key", "horizontal", "auto"),
            super::pump_signature("rtmp://a/app/key", "vertical", "auto"),
            super::pump_signature("rtmp://a/app/key", "horizontal", "2"),
        ] {
            assert_ne!(base, changed);
        }
    }
}
