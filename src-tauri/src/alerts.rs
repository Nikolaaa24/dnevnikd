//! New-grade alerts. `seen.json` keeps a fingerprint of every grade we've already shown (in the
//! app or in a notification); a check fetches grades and returns the ones not in it.
//! The first check after login only records, so you aren't flooded with old grades.

use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use shared::*;

use crate::auth::{now, AppState};
use crate::jlog;

static LOCK: Mutex<()> = Mutex::new(());

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Seen {
    last_check: i64,
    grades: Vec<String>,
}

pub fn load_settings(dir: &Path) -> Settings {
    std::fs::read(dir.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_settings(dir: &Path, s: &Settings) {
    if let Ok(b) = serde_json::to_vec_pretty(s) {
        let _ = std::fs::write(dir.join("settings.json"), b);
    }
    jlog!(info, "alerts", "settings: alerts {}, every {} min, close to tray {}", s.alerts, s.interval_min, s.close_to_tray);
}

pub fn last_check(dir: &Path) -> Option<i64> {
    std::fs::read(dir.join("seen.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Seen>(&b).ok())
        .map(|s| s.last_check)
        .filter(|t| *t > 0)
}

/// The grades list has no ids (and often no dates), so identical grades in one subject are
/// told apart by their running number: a second "5" in the same term is "...#2".
fn fingerprint(s: &Subject, g: &Grade, counts: &mut std::collections::HashMap<String, u32>) -> String {
    let base = format!("{}|{}|{}|{}|{:?}", s.course_id, g.semester, g.date.as_deref().unwrap_or(""), g.label, g.value);
    let n = counts.entry(base.clone()).or_insert(0);
    *n += 1;
    format!("{base}#{n}")
}

/// Grades not seen before (and remember all current ones).
pub fn diff(dir: &Path, subjects: &[Subject]) -> Vec<NewGrade> {
    let _g = LOCK.lock();
    let path = dir.join("seen.json");
    // seen lists from before numbering (no '#') can't be compared: start over silently
    let old: Option<Seen> = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Seen>(&b).ok())
        .filter(|o| o.grades.iter().all(|g| g.contains('#')));
    let mut fresh = Vec::new();
    let mut all = Vec::new();
    let mut counts = std::collections::HashMap::new();
    for s in subjects {
        for g in &s.grades {
            let fp = fingerprint(s, g, &mut counts);
            if let Some(o) = &old {
                if !o.grades.contains(&fp) {
                    fresh.push(NewGrade {
                        course: s.name.clone(),
                        value: g.value.map(|v| v.to_string()).unwrap_or_else(|| g.label.clone()),
                        date: g.date.as_deref().map(fmt_day).unwrap_or_default(),
                    });
                }
            }
            all.push(fp);
        }
    }
    if old.is_none() {
        jlog!(info, "alerts", "first check: {} grades recorded as seen", all.len());
    }
    let seen = Seen { last_check: now(), grades: all };
    if let Ok(b) = serde_json::to_vec(&seen) {
        let _ = std::fs::write(&path, b);
    }
    fresh
}

pub fn forget(dir: &Path) {
    let _ = std::fs::remove_file(dir.join("seen.json"));
}

/// Fetch grades and return the new ones (also refreshes cache and widget data).
pub async fn check(state: &AppState) -> Result<Vec<NewGrade>, String> {
    jlog!(info, "alerts", "checking for new grades");
    let subjects = crate::edukom::grades(state).await?;
    crate::cache::put(&state.data_dir, "grades", &subjects);
    state.widget.grades(&state.data_dir, &subjects);
    let fresh = diff(&state.data_dir, &subjects);
    if fresh.is_empty() {
        jlog!(ok, "alerts", "no new grades");
    } else {
        jlog!(ok, "alerts", "{} new grade(s)", fresh.len());
    }
    Ok(fresh)
}

/// Notification text for new grades (Android builds its own in GradeWorker.kt).
#[cfg(desktop)]
pub fn message(fresh: &[NewGrade]) -> (String, String) {
    if let [g] = fresh {
        let body = if g.date.is_empty() { g.course.clone() } else { format!("{} · {}", g.course, g.date) };
        (format!("Nova ocjena: {}", g.value), body)
    } else {
        let body = fresh.iter().map(|g| format!("{} {}", g.value, g.course)).collect::<Vec<_>>().join(", ");
        (format!("{} nove ocjene", fresh.len()), body)
    }
}

// ── desktop: background loop + notifications ──

#[cfg(desktop)]
pub fn notify(app: &tauri::AppHandle, title: &str, body: &str) {
    use tauri_plugin_notification::NotificationExt;
    match app.notification().builder().title(title).body(body).show() {
        Ok(()) => jlog!(info, "alerts", "notification shown"),
        Err(e) => jlog!(warn, "alerts", "notification failed: {e}"),
    }
}

#[cfg(desktop)]
pub async fn check_and_notify(app: &tauri::AppHandle, state: &AppState) -> Result<Vec<NewGrade>, String> {
    let fresh = check(state).await?;
    if !fresh.is_empty() {
        let (t, b) = message(&fresh);
        notify(app, &t, &b);
    }
    Ok(fresh)
}

/// Runs while the app is alive (window open or hidden in the tray).
#[cfg(desktop)]
pub fn spawn_loop(app: tauri::AppHandle, state: std::sync::Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        let mut last = now();
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            let s = load_settings(&state.data_dir);
            if !s.alerts || now() - last < s.interval_min.max(1) as i64 * 60 {
                continue;
            }
            last = now();
            if let Err(e) = check_and_notify(&app, &state).await {
                if e != NOT_LOGGED_IN {
                    jlog!(warn, "alerts", "check failed: {e}");
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subj(values: &[u8]) -> Subject {
        Subject {
            course_id: 7,
            elective_course_id: None,
            name: "Matematika".into(),
            required: true,
            grades: values
                .iter()
                .map(|&v| Grade { value: Some(v), label: format!("{v}"), semester: 1, date: None, kind: None })
                .collect(),
        }
    }

    #[test]
    fn detects_repeated_grade() {
        let dir = std::env::temp_dir().join(format!("dnevnikd-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        forget(&dir);
        assert!(diff(&dir, &[subj(&[5, 4])]).is_empty(), "first run only records");
        assert!(diff(&dir, &[subj(&[5, 4])]).is_empty());
        // a second, identical 5 must still count as new
        let fresh = diff(&dir, &[subj(&[5, 4, 5])]);
        assert_eq!(fresh.len(), 1);
        assert_eq!(fresh[0].value, "5");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
