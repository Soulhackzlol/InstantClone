//! Pictures a phone deck key shows instead of an icon, kept in
//! `phone-icons` beside the config and served to the phone at
//! `/icon/<name>`.
//!
//! The phone shrinks a picture to a small square before sending it, so a
//! file is a few KB. Each is named by its own hash (so the same picture is
//! kept once and can be cached forever), and only PNG, JPEG and WebP are
//! taken, checked by their first bytes. Pictures no key shows any more are
//! removed once the folder is full, not before: Undo, or a phone that hasn't
//! saved yet, may still want one.

use super::deck;
use crate::json::Value;
use std::path::{Path, PathBuf};

pub const DIR: &str = "phone-icons";
/// Largest picture kept: a 128 px square needs far less.
pub const MAX_BYTES: usize = 64 * 1024;
const MAX_FILES: usize = 100;
/// `<16 hex>.<ext>`: what a tile's `img` and the URL may name.
const HASH_LEN: usize = 16;

pub fn folder(cfg_path: &Path) -> PathBuf {
    crate::config::beside_config(cfg_path, Path::new(DIR))
}

/// The extension and content type a picture's first bytes say it is.
fn sniff(data: &[u8]) -> Option<(&'static str, &'static str)> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("png", "image/png"))
    } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(("jpg", "image/jpeg"))
    } else if data.len() > 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else {
        None
    }
}

/// Whether `name` is one this store could have made: never a path.
pub fn valid_name(name: &str) -> bool {
    let Some((hash, ext)) = name.split_once('.') else {
        return false;
    };
    hash.len() == HASH_LEN
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && matches!(ext, "png" | "jpg" | "webp")
}

pub fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next() {
        Some("png") => "image/png",
        Some("jpg") => "image/jpeg",
        _ => "image/webp",
    }
}

/// Keep a picture; says the name a tile refers to it by. `deck` is the
/// saved deck: a full folder makes room by dropping what it doesn't show.
pub fn save(folder: &Path, data: &[u8], deck: &Value) -> Result<String, String> {
    if data.is_empty() || data.len() > MAX_BYTES {
        return Err("That picture is too big. Pick a smaller one.".to_string());
    }
    let (ext, _) = sniff(data).ok_or("That isn't a PNG, JPEG or WebP picture.")?;
    let hash = crate::sha256::hex(&crate::sha256::digest(data));
    let name = format!("{}.{ext}", &hash[..HASH_LEN]);
    let path = folder.join(&name);
    if path.exists() {
        return Ok(name);
    }
    std::fs::create_dir_all(folder).map_err(|e| format!("couldn't keep the picture: {e}"))?;
    let is_full = || std::fs::read_dir(folder).map_or(0, Iterator::count) >= MAX_FILES;
    if is_full() {
        prune(folder, deck);
    }
    if is_full() {
        return Err("Too many key pictures. Remove some keys' pictures first.".to_string());
    }
    std::fs::write(&path, data).map_err(|e| format!("couldn't keep the picture: {e}"))?;
    Ok(name)
}

/// Remove every picture no tile of `deck` shows.
fn prune(folder: &Path, deck: &Value) {
    let used: Vec<&str> = deck::tiles(deck).map(|t| t.str_or("img", "")).collect();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if valid_name(&name) && !used.contains(&name.as_str()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest-of-it";

    #[test]
    fn only_pictures_are_kept_once_each_under_a_safe_name() {
        let dir = crate::test_support::TestDir::new("phone-icons");
        let dir = dir.path();
        let name = save(dir, PNG, &Value::Null).unwrap();
        assert!(valid_name(&name), "{name}");
        assert!(name.ends_with(".png"));
        assert_eq!(
            save(dir, PNG, &Value::Null).unwrap(),
            name,
            "the same picture, one file"
        );
        assert!(save(dir, b"<svg onload=x>", &Value::Null).is_err());
        assert!(save(dir, &vec![0xff; MAX_BYTES + 1], &Value::Null).is_err());
        for bad in [
            "../config.txt",
            "0123456789abcdef.svg",
            "0123456789ABCDEF.png",
            "x.png",
        ] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    #[test]
    fn a_full_folder_drops_only_pictures_no_key_shows() {
        let dir = crate::test_support::TestDir::new("phone-icons-prune");
        let picture = |n: usize| [PNG, n.to_string().as_bytes()].concat();
        let kept = save(dir.path(), &picture(0), &Value::Null).unwrap();
        let spare = save(dir.path(), &picture(1), &Value::Null).unwrap();
        let deck = crate::json::parse(&format!(
            r#"{{"tabs":[{{"id":"t","tiles":[{{"id":"a","type":"key","img":"{kept}"}}]}}]}}"#
        ))
        .unwrap();
        for n in 2..MAX_FILES {
            save(dir.path(), &picture(n), &deck).unwrap();
        }
        assert!(dir.join(&spare).exists(), "room left: Undo may want it");
        let newest = save(dir.path(), &picture(MAX_FILES), &deck).unwrap();
        assert!(!dir.join(&spare).exists());
        assert!(dir.join(&kept).exists() && dir.join(&newest).exists());
    }
}
