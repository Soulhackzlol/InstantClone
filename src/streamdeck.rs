//! The Stream Deck plugin, carried inside the app: its install files for
//! Elgato Stream Deck and for Ajazz / Mirabox Stream Dock (packed from
//! `streamdeck/` by build.rs), and opening one on this PC so the deck's own
//! app installs it. The dashboard's Controls tab offers both.

use std::path::{Path, PathBuf};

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
}

/// The plugin version the Elgato app has installed, read from the
/// manifest in its plugins folder; None when it isn't installed.
pub fn installed_elgato_version() -> Option<String> {
    let appdata = std::env::var_os("APPDATA")?;
    let manifest = PathBuf::from(appdata)
        .join("Elgato")
        .join("StreamDeck")
        .join("Plugins")
        .join(format!("{PLUGIN_ID}.sdPlugin"))
        .join("manifest.json");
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
}
