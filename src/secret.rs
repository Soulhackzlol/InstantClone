//! Secrets at rest: stream keys, webhooks, access keys and Twitch tokens.
//!
//! On Windows they are written sealed with DPAPI, bound to the user's
//! Windows account, so a settings file copied to another PC or account is
//! useless there. A sealed value is `dpapi:` plus base64url. A plain value
//! (a file from an older version, a key typed in by hand) still reads, and
//! is sealed on the next save. Off Windows values stay plain; the files'
//! permissions are what protect them there.

use crate::integrations::recipe::{base64url_decode, base64url_encode};
use std::cell::Cell;

const PREFIX: &str = "dpapi:";

thread_local! {
    /// How many sealed values this thread could not open. Startup reads the
    /// settings on one thread and compares it around the read to warn the
    /// user; per thread, so nothing read elsewhere at the same time counts.
    static UNREADABLE: Cell<usize> = const { Cell::new(0) };
}

/// `plain`, sealed for this Windows account. Empty stays empty. If sealing
/// fails (or off Windows) the value is kept plain rather than lost.
pub fn seal(plain: &str) -> String {
    if plain.is_empty() {
        return String::new();
    }
    match platform::protect(plain.as_bytes()) {
        Some(blob) => format!("{PREFIX}{}", base64url_encode(&blob)),
        None => {
            if cfg!(windows) {
                log_line!("[secret] sealing failed; this value is saved unencrypted");
            }
            plain.to_string()
        }
    }
}

/// The value behind `stored`: plain text as it is, a sealed value opened.
/// None when it is sealed but can't be opened here (another PC or Windows
/// account, or a damaged line).
pub fn open(stored: &str) -> Option<String> {
    let Some(sealed) = stored.strip_prefix(PREFIX) else {
        return Some(stored.to_string());
    };
    let plain = base64url_decode(sealed)
        .and_then(|blob| platform::unprotect(&blob))
        .and_then(|bytes| String::from_utf8(bytes).ok());
    if plain.is_none() {
        UNREADABLE.with(|n| n.set(n.get() + 1));
    }
    plain
}

/// See `UNREADABLE`.
pub fn unreadable_count() -> usize {
    UNREADABLE.with(Cell::get)
}

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    /// Not a secret (it is in the source): it only keeps a generic DPAPI
    /// dump that doesn't pass it from opening these values.
    const ENTROPY: &[u8] = b"InstantClone secret v1";

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        }
    }

    /// Copies out what DPAPI returned and frees its buffer.
    fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        // SAFETY: on success DPAPI hands back `cbData` bytes at `pbData`,
        // allocated with LocalAlloc; they are copied, then freed once.
        let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
        unsafe { LocalFree(out.pbData.cast()) };
        bytes
    }

    pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
        let (input, entropy) = (blob(data), blob(ENTROPY));
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: every pointer is valid for the call; DPAPI only reads the
        // input blobs and writes `out`.
        let ok = unsafe {
            CryptProtectData(
                &input,
                std::ptr::null(),
                &entropy,
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        (ok != 0).then(|| take(out))
    }

    pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
        let (input, entropy) = (blob(data), blob(ENTROPY));
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: as in `protect`; no description is asked for.
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                &entropy,
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        (ok != 0).then(|| take(out))
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn protect(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
    pub fn unprotect(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_values_read_as_they_are() {
        assert_eq!(open("live_123_abc").as_deref(), Some("live_123_abc"));
        assert_eq!(open("").as_deref(), Some(""));
    }

    #[test]
    fn empty_stays_empty() {
        assert_eq!(seal(""), "");
    }

    #[test]
    fn a_damaged_sealed_value_is_unreadable_and_counted() {
        let before = unreadable_count();
        assert_eq!(open("dpapi:AAAA"), None);
        assert_eq!(open("dpapi:not base64!"), None);
        assert_eq!(unreadable_count(), before + 2);
    }

    #[cfg(windows)]
    #[test]
    fn sealed_values_round_trip_and_hide_the_text() {
        let key = "live_123456789_AbCdEfGhIjKlMnOp";
        let sealed = seal(key);
        assert!(sealed.starts_with(PREFIX));
        assert!(!sealed.contains(key));
        assert!(
            !sealed.contains('=') && !sealed.contains('\n'),
            "fits one key=value line"
        );
        assert_eq!(open(&sealed).as_deref(), Some(key));
    }

    #[cfg(not(windows))]
    #[test]
    fn off_windows_values_stay_plain() {
        assert_eq!(seal("abc"), "abc");
    }
}
