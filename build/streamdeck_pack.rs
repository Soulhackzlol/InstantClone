//! Packs the Stream Deck plugin (streamdeck/<uuid>.sdPlugin) into the two
//! install files the app carries (see src/streamdeck.rs): a zip of the
//! plugin folder for Elgato Stream Deck, and one for Ajazz / Mirabox Stream
//! Dock whose manifest has the values Stream Dock's own Node 20 plugins use:
//! SDK 1 and Stream Dock 3.10.188.226, the first version bundling Node 20.
//!
//! The zips are stored, not compressed: compressed blobs made the exe look
//! packed to antivirus scanners (issue #101).

use crate::json::{self, Value};
use std::fs;
use std::path::Path;

const PLUGIN: &str = "com.s1moscs.instantclone.sdPlugin";
const ELGATO_FILE: &str = "com.s1moscs.instantclone.streamDeckPlugin";
const STREAM_DOCK_SDK: f64 = 1.0;
const STREAM_DOCK_MIN_VERSION: &str = "3.10.188.226";
/// Every entry's date: 1980-01-01, the zip epoch, so builds are identical.
const DOS_DATE: u16 = (1 << 5) | 1;

/// Write both install files and the plugin's version into `out_dir`.
pub fn pack(repo: &Path, out_dir: &Path) {
    let folder = repo.join("streamdeck").join(PLUGIN);
    // A watched folder is scanned whole, so any file in it rebuilds.
    println!("cargo:rerun-if-changed={}", folder.display());
    let mut entries = vec![(format!("{PLUGIN}/"), Vec::new())];
    collect(&folder, PLUGIN, &mut entries);
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let manifest_name = format!("{PLUGIN}/manifest.json");
    let manifest_at = entries
        .iter()
        .position(|(name, _)| *name == manifest_name)
        .unwrap_or_else(|| panic!("{} has no manifest.json", folder.display()));
    let text = String::from_utf8(entries[manifest_at].1.clone()).expect("manifest.json is UTF-8");
    let mut manifest = json::parse(&text).unwrap_or_else(|e| panic!("manifest.json: {e}"));
    let version = manifest
        .get("Version")
        .and_then(Value::as_str)
        .expect("manifest.json has a Version")
        .to_string();

    write(&out_dir.join("streamdeck-version.txt"), version.as_bytes());
    write(&out_dir.join(ELGATO_FILE), &zip_stored(&entries));

    set_field(&mut manifest, "SDKVersion", Value::Num(STREAM_DOCK_SDK));
    let software = json::obj([("MinimumVersion", json::str(STREAM_DOCK_MIN_VERSION))]);
    set_field(&mut manifest, "Software", software);
    entries[manifest_at].1 = manifest.to_json().into_bytes();
    write(&out_dir.join(PLUGIN), &zip_stored(&entries));
}

/// Every folder and file under `dir`, named by its path in the zip.
fn collect(dir: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
    let listing = fs::read_dir(dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display()));
    for entry in listing {
        let path = entry.expect("a folder entry").path();
        let name = format!("{prefix}/{}", path.file_name().unwrap().to_string_lossy());
        if path.is_dir() {
            out.push((format!("{name}/"), Vec::new()));
            collect(&path, &name, out);
        } else {
            let bytes = fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
            out.push((name, bytes));
        }
    }
}

fn set_field(object: &mut Value, key: &str, value: Value) {
    let Value::Obj(fields) = object else {
        panic!("manifest.json is not a JSON object");
    };
    match fields.iter_mut().find(|(name, _)| name == key) {
        Some((_, old)) => *old = value,
        None => fields.push((key.to_string(), value)),
    }
}

fn write(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
}

/// A zip of `entries` (name, bytes), stored. Names ending in `/` are
/// folders. Layout per the zip spec (APPNOTE.TXT): a local header and the
/// bytes for each entry, then the central directory, then its end record.
fn zip_stored(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, bytes) in entries {
        let offset = out.len() as u32;
        let fields = EntryFields {
            crc: crc32(bytes),
            size: bytes.len() as u32,
            name_len: name.len() as u16,
        };
        put32(&mut out, 0x0403_4b50);
        put16(&mut out, 20); // version needed: 2.0
        fields.write(&mut out);
        put16(&mut out, 0); // extra field length
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(bytes);

        put32(&mut central, 0x0201_4b50);
        put16(&mut central, 20); // made by: 2.0
        put16(&mut central, 20); // version needed
        fields.write(&mut central);
        put16(&mut central, 0); // extra field length
        put16(&mut central, 0); // comment length
        put16(&mut central, 0); // disk number
        put16(&mut central, 0); // internal attributes
        put32(&mut central, if name.ends_with('/') { 0x10 } else { 0 }); // MS-DOS folder bit
        put32(&mut central, offset);
        central.extend_from_slice(name.as_bytes());
    }
    let central_at = out.len() as u32;
    let central_len = central.len() as u32;
    out.extend_from_slice(&central);
    put32(&mut out, 0x0605_4b50);
    put16(&mut out, 0); // this disk
    put16(&mut out, 0); // disk with the central directory
    put16(&mut out, entries.len() as u16);
    put16(&mut out, entries.len() as u16);
    put32(&mut out, central_len);
    put32(&mut out, central_at);
    put16(&mut out, 0); // comment length
    out
}

/// The header fields a local header and a central directory entry share,
/// from the flags on.
struct EntryFields {
    crc: u32,
    size: u32,
    name_len: u16,
}

impl EntryFields {
    fn write(&self, out: &mut Vec<u8>) {
        put16(out, 0); // flags
        put16(out, 0); // method: stored
        put16(out, 0); // time: midnight
        put16(out, DOS_DATE);
        put32(out, self.crc);
        put32(out, self.size); // compressed size: stored, so the same
        put32(out, self.size);
        put16(out, self.name_len);
    }
}

fn put16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// CRC-32 (IEEE, reflected, polynomial 0xEDB88320), the checksum zip uses.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
