//! Token storage in the OS secret store:
//! - Windows: Credential Manager (DPAPI-protected, per user)
//! - Android: SharedPreferences encrypted with a key that lives in the Android Keystore
//! Other platforms: nothing is persisted (log in each start).
//!
//! Each token is its own entry: Windows limits one credential to 2560 bytes and the
//! Microsoft refresh token alone is ~1.5 KB. Values are stored as raw UTF-8 bytes.

use crate::jlog;

const SERVICE: &str = "dnevnikd";

pub const MS_REFRESH: &str = "ms_refresh";
pub const EDUKOM_ACCESS: &str = "edukom_access";
pub const EDUKOM_REFRESH: &str = "edukom_refresh";
const ALL: [&str; 3] = [MS_REFRESH, EDUKOM_ACCESS, EDUKOM_REFRESH];

/// Selects the platform store. Call once at startup (on Android after Tauri set up the JNI context).
pub fn init() {
    #[cfg(windows)]
    match windows_native_keyring_store::Store::new() {
        Ok(s) => {
            keyring_core::set_default_store(s);
            jlog!(ok, "secrets", "backend: Windows Credential Manager (DPAPI, per-user)");
        }
        Err(e) => jlog!(err, "secrets", "Windows credential store unavailable: {e}"),
    }
    #[cfg(target_os = "android")]
    match android_native_keyring_store::Store::new() {
        Ok(s) => {
            keyring_core::set_default_store(s);
            jlog!(ok, "secrets", "backend: Android Keystore (AES key in TEE, SharedPreferences)");
        }
        Err(e) => jlog!(err, "secrets", "Android keystore unavailable: {e}"),
    }
    #[cfg(not(any(windows, target_os = "android")))]
    jlog!(warn, "secrets", "no secure store on this platform; session not persisted");
}

fn entry(name: &str) -> Option<keyring_core::Entry> {
    keyring_core::Entry::new(SERVICE, name).ok()
}

pub fn get(name: &str) -> Option<String> {
    let bytes = entry(name)?.get_secret().ok()?;
    String::from_utf8(bytes).ok().filter(|s| !s.is_empty())
}

pub fn set(name: &str, value: &str) {
    let Some(e) = entry(name) else { return };
    let res = if value.is_empty() { e.delete_credential().or(Ok(())) } else { e.set_secret(value.as_bytes()) };
    if let Err(err) = res {
        jlog!(err, "secrets", "could not store {name}: {err}");
    }
}

pub fn clear() {
    for name in ALL {
        if let Some(e) = entry(name) {
            let _ = e.delete_credential();
        }
    }
}
