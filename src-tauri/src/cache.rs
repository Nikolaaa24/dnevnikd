//! Offline cache: the last good result of each screen, as JSON files in the app data dir
//! (`offline/<key>.json`; not `cache/`, which Android shares with the WebView). Personal data but no credentials; deleted on logout.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::{auth::now, jlog};

fn file(dir: &Path, key: &str) -> PathBuf {
    let safe: String = key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    dir.join("offline").join(format!("{safe}.json"))
}

pub fn put<T: Serialize>(dir: &Path, key: &str, data: &T) {
    let path = file(dir, key);
    let body = serde_json::json!({ "ts": now(), "data": data });
    let Ok(bytes) = serde_json::to_vec(&body) else { return };
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    match std::fs::write(&path, &bytes) {
        Ok(()) => jlog!(info, "cache", "wrote {key}.json ({:.1} KB)", bytes.len() as f64 / 1024.0),
        Err(e) => jlog!(warn, "cache", "could not write {key}.json: {e}"),
    }
}

/// `{ ts, data }` as stored, or None.
pub fn get(dir: &Path, key: &str) -> Option<Value> {
    let bytes = std::fs::read(file(dir, key)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn clear(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir.join("offline"));
    jlog!(info, "cache", "cleared");
}
