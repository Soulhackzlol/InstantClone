//! The Stream Deck plugin, carried inside the app: its install files for
//! Elgato Stream Deck and for Ajazz / Mirabox Stream Dock (packed from
//! `streamdeck/` by build.rs), and opening one on this PC so the deck's own
//! app installs it. The dashboard's Controls tab offers both. Also the
//! address file that lets the plugin find this copy by itself.

use crate::config::Settings;
use crate::controller::Controller;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::watch;

/// The plugin's UUID: its folder name, and the name of both install files.
const PLUGIN_ID: &str = "com.s1moscs.instantclone";
const ELGATO_FILE: &[u8] = include_bytes!(concat!(
    env!("OUT_DIR"),
    "/com.s1moscs.instantclone.streamDeckPlugin"
));
const STREAM_DOCK_FILE: &[u8] = include_bytes!(concat!(
    env!("OUT_DIR"),
    "/com.s1moscs.instantclone.sdPlugin"
));
/// The bundled plugin's version, from its manifest.
pub const VERSION: &str = include_str!(concat!(env!("OUT_DIR"), "/streamdeck-version.txt"));

/// The deck apps the plugin installs into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeckApp {
    Elgato,
    StreamDock,
}

impl DeckApp {
    /// The app a request names: `elgato` or `streamdock`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "elgato" => Some(Self::Elgato),
            "streamdock" => Some(Self::StreamDock),
            _ => None,
        }
    }

    /// The install file's name. Both are named after the plugin's UUID:
    /// Stream Dock only installs a file named that way.
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Elgato => "com.s1moscs.instantclone.streamDeckPlugin",
            Self::StreamDock => "com.s1moscs.instantclone.sdPlugin",
        }
    }

    /// The install file: a zip holding the plugin folder.
    pub fn file(self) -> &'static [u8] {
        match self {
            Self::Elgato => ELGATO_FILE,
            Self::StreamDock => STREAM_DOCK_FILE,
        }
    }

    /// Where the app keeps its plugins, under %APPDATA%. Stream Dock is
    /// Mirabox's app (Ajazz decks run it too), from their company HotSpot.
    fn plugins_dir(self) -> &'static [&'static str] {
        match self {
            Self::Elgato => &["Elgato", "StreamDeck", "Plugins"],
            Self::StreamDock => &["HotSpot", "StreamDock", "plugins"],
        }
    }
}

/// The plugin version a deck app has installed, read from the manifest in
/// its plugins folder; None when it isn't installed.
pub fn installed_version(app: DeckApp) -> Option<String> {
    let appdata = std::env::var_os("APPDATA")?;
    let mut manifest = PathBuf::from(appdata);
    manifest.extend(app.plugins_dir());
    manifest.push(format!("{PLUGIN_ID}.sdPlugin"));
    manifest.push("manifest.json");
    let text = std::fs::read_to_string(manifest).ok()?;
    let parsed = crate::json::parse(&text).ok()?;
    parsed.get("Version")?.as_str().map(str::to_string)
}

/// Open the install file on this PC, where the deck's app asks to install
/// the plugin. The file is written to the temp folder first: the shell
/// opens files, not bytes. Blocking; the shell call can take a moment.
pub fn open_installer(app: DeckApp) -> Result<(), String> {
    let dir = std::env::temp_dir().join("InstantClone");
    let path = dir.join(app.file_name());
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&path, app.file()))
        .map_err(|e| format!("could not write the plugin file ({e})"))?;
    shell_open(&path, app)
}

/// ShellExecute's answer when no app is registered for the file type.
#[cfg(windows)]
const SE_ERR_NOASSOC: isize = 31;

#[cfg(windows)]
fn shell_open(path: &Path, app: DeckApp) -> Result<(), String> {
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    let target: Vec<u16> = path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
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
    match result {
        code if code > 32 => Ok(()),
        SE_ERR_NOASSOC if app == DeckApp::Elgato => Err(
            "the Elgato Stream Deck app isn't installed on this PC. Install it, then try again"
                .to_string(),
        ),
        SE_ERR_NOASSOC => Err(
            "the Stream Dock app isn't installed on this PC. Install it, then try again"
                .to_string(),
        ),
        code => Err(format!(
            "Windows could not open the plugin file (code {code})"
        )),
    }
}

#[cfg(not(windows))]
fn shell_open(_path: &Path, _app: DeckApp) -> Result<(), String> {
    Err("installing from here works on Windows. Download the file instead".to_string())
}

/// Where the plugin looks for this PC's InstantClone
/// (`%APPDATA%\InstantClone\stream-deck.json`; plugin/instantclone.js
/// reads the same path). None off Windows, where no deck app runs.
fn address_file_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join("InstantClone")
            .join("stream-deck.json"),
    )
}

/// Whether this copy keeps the address file, so a deck on this PC finds
/// it with nothing pasted. A copy started with CONFIG_PATH (the e2e
/// script, scripted setups) doesn't: it must never point a streamer's
/// deck at a throwaway copy.
pub fn keeps_address_file() -> bool {
    std::env::var_os("CONFIG_PATH").is_none() && address_file_path().is_some()
}

/// The address file's text: where the dashboard answers on this PC, and
/// the dock token the keys need while a password is set (empty without).
fn address_json(web_port: u16, dock_token: &str) -> String {
    let url = format!("http://127.0.0.1:{web_port}");
    crate::json::obj([
        ("url", crate::json::str(url)),
        ("token", crate::json::str(dock_token)),
    ])
    .to_json()
}

/// Replace the file whole (write beside it, then rename), so the plugin
/// never reads half of one.
fn write_address_file(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let partial = path.with_extension("json.partial");
    std::fs::write(&partial, text)?;
    std::fs::rename(&partial, path)
}

/// Keep the address file in step with the dashboard port and the dock
/// token: written now, then whenever either changes. The plugin reads it
/// on every connect and before every press, so a new port or password
/// reaches the keys with nothing to paste. Left in place on exit: the
/// keys then say the app is closed, which is true.
pub fn keep_address_file(mut rx: watch::Receiver<Settings>, ctrl: Arc<Controller>) {
    if !keeps_address_file() {
        return;
    }
    let Some(path) = address_file_path() else {
        return;
    };
    tokio::spawn(async move {
        let mut written = String::new();
        loop {
            let text = {
                let s = rx.borrow_and_update();
                address_json(s.web_port, &s.dock_token)
            };
            // Settings change on every arm and cut; only a new address
            // is worth a write. A failed write is logged once per address.
            if text != written {
                if let Err(e) = write_address_file(&path, &text) {
                    ctrl.log(format!(
                        "[deck] could not save {} for the Stream Deck plugin ({e}). \
                         Paste the plugin link from the Controls tab instead",
                        path.display()
                    ));
                }
                written = text;
            }
            if rx.changed().await.is_err() {
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both install files are zips (they start with a local file header)
    /// and the requests name exactly the two apps.
    #[test]
    fn both_install_files_are_zips_named_by_request() {
        for name in ["elgato", "streamdock"] {
            let app = DeckApp::from_name(name).expect("a known app");
            assert!(app.file().starts_with(b"PK\x03\x04"), "{name} is a zip");
            assert!(app.file_name().starts_with(PLUGIN_ID));
        }
        assert_eq!(DeckApp::from_name("other"), None);
        assert!(!VERSION.is_empty());
    }

    /// The plugin reads `url` and `token`; a token is a string either way.
    #[test]
    fn the_address_file_names_the_port_and_token() {
        let parsed = crate::json::parse(&address_json(7811, "ab\"cd")).expect("valid JSON");
        assert_eq!(parsed.str_or("url", ""), "http://127.0.0.1:7811");
        assert_eq!(parsed.str_or("token", "-"), "ab\"cd");
        let open = crate::json::parse(&address_json(7799, "")).expect("valid JSON");
        assert_eq!(open.str_or("token", "-"), "");
    }

    /// A new address replaces the old file and leaves no partial behind.
    #[test]
    fn writing_the_address_file_replaces_it_whole() {
        let dir = std::env::temp_dir().join(format!("ic-deck-address-{}", std::process::id()));
        let path = dir.join("stream-deck.json");
        write_address_file(&path, &address_json(7799, "")).expect("first write");
        write_address_file(&path, &address_json(7811, "t")).expect("second write");
        let text = std::fs::read_to_string(&path).expect("file kept");
        assert!(text.contains("7811") && !text.contains("7799"));
        assert!(!path.with_extension("json.partial").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
