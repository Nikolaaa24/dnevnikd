//! The app's own journal: every line goes to stderr (desktop dev), a ring buffer (so the boot
//! screen can show what happened before it was listening) and a "log" event to the UI.
//! Never log token values, cookies or personal data, only what is happening.

use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use shared::LogLine;
use tauri::{AppHandle, Emitter};

static APP: OnceLock<AppHandle> = OnceLock::new();
static BUF: Mutex<Vec<LogLine>> = Mutex::new(Vec::new());
const KEEP: usize = 400;

pub fn attach(app: AppHandle) {
    let _ = APP.set(app);
}

pub fn line(level: &str, unit: &str, msg: String) {
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0);
    eprintln!("[{unit}] {msg}");
    let l = LogLine { ts, unit: unit.into(), level: level.into(), msg };
    if let Ok(mut b) = BUF.lock() {
        b.push(l.clone());
        let len = b.len();
        if len > KEEP {
            b.drain(0..len - KEEP);
        }
    }
    if let Some(app) = APP.get() {
        let _ = app.emit("log", l);
    }
}

pub fn backlog() -> Vec<LogLine> {
    BUF.lock().map(|b| b.clone()).unwrap_or_default()
}

/// `jlog!(info, "http", "GET {} -> {}", path, status)`
#[macro_export]
macro_rules! jlog {
    ($level:ident, $unit:expr, $($arg:tt)*) => {
        $crate::log::line(stringify!($level), $unit, format!($($arg)*))
    };
}
