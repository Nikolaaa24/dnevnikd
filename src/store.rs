//! Small non-secret UI data (grade predictions) in the webview's localStorage.
//! Stays on the device; nothing here is sent to Edukom.

use serde::{de::DeserializeOwned, Serialize};

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

pub fn load<T: DeserializeOwned + Default>(key: &str) -> T {
    storage()
        .and_then(|s| s.get_item(key).ok().flatten())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save<T: Serialize>(key: &str, value: &T) {
    if let (Some(s), Ok(t)) = (storage(), serde_json::to_string(value)) {
        let _ = s.set_item(key, &t);
    }
}
