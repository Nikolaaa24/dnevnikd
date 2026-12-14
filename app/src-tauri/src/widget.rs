//! Snapshot for the Android home-screen widgets: `<app data dir>/widget.json`.
//! Kotlin widgets (gen/android/.../Widgets.kt) only read this file; the app rewrites it after
//! each successful sync. Plain display strings so the widgets need no logic of their own.

use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use shared::*;

use crate::jlog;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WLesson {
    pub order: i64,
    pub start: String,
    pub end: String,
    pub course: String,
    pub teacher: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WDay {
    /// YYYY-MM-DD
    pub date: String,
    pub lessons: Vec<WLesson>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WGrade {
    pub course: String,
    pub value: String,
    pub date: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetData {
    /// Unix seconds of the last write.
    pub updated: i64,
    pub success_label: String,
    /// Mean of final grades, "4.62".
    pub success: String,
    pub graded_subjects: usize,
    pub grades: Vec<WGrade>,
    pub justified: i64,
    pub unjustified: i64,
    pub pending: i64,
    /// Vladanje outlook line for the absences widget, e.g. "još 2 časa do: Vrlo dobro".
    pub conduct: String,
    /// 0 fine, 1 close, 2 already lower (see `ConductOutlook::severity`).
    pub conduct_sev: u8,
    pub days: Vec<WDay>,
    /// Unix seconds of the last schedule write.
    pub schedule_updated: i64,
}

pub struct Widget {
    data: Mutex<WidgetData>,
}

impl Widget {
    pub fn load(dir: &Path) -> Self {
        let data = std::fs::read(dir.join("widget.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self { data: Mutex::new(data) }
    }

    fn update(&self, dir: &Path, what: &str, f: impl FnOnce(&mut WidgetData)) {
        let Ok(mut d) = self.data.lock() else { return };
        f(&mut d);
        d.updated = crate::auth::now();
        match serde_json::to_vec(&*d).map(|b| std::fs::write(dir.join("widget.json"), b)) {
            Ok(Ok(())) => jlog!(info, "widget", "snapshot updated ({what})"),
            _ => jlog!(warn, "widget", "could not write snapshot"),
        }
    }

    pub fn clear(&self, dir: &Path) {
        if let Ok(mut d) = self.data.lock() {
            *d = WidgetData::default();
        }
        let _ = std::fs::remove_file(dir.join("widget.json"));
    }

    pub fn grades(&self, dir: &Path, subjects: &[Subject]) {
        let finals: Vec<u8> = subjects.iter().filter_map(|s| s.average(0)).map(final_grade).collect();
        let m = mean(&finals);
        self.update(dir, "grades", |d| {
            d.success = m.map(|m| format!("{m:.2}")).unwrap_or_else(|| "—".into());
            d.success_label = m.map(success_label).unwrap_or("—").into();
            d.graded_subjects = finals.len();
        });
    }

    pub fn dashboard(&self, dir: &Path, dash: &Dashboard) {
        self.update(dir, "dashboard", |d| {
            d.grades = dash
                .recent_grades
                .iter()
                .take(6)
                .map(|g| WGrade {
                    course: g.course.clone(),
                    value: g.value.map(|v| v.to_string()).unwrap_or_else(|| g.label.clone()),
                    date: fmt_day(&g.date),
                })
                .collect();
            d.justified = dash.absences.justified;
            d.unjustified = dash.absences.unjustified;
            d.pending = dash.absences.unresolved;
            let steps = crate::alerts::load_settings(dir).conduct_steps;
            let o = conduct_outlook(d.unjustified, d.pending, &steps);
            d.conduct_sev = o.severity();
            d.conduct = match (o.level, o.left, o.next) {
                (l, _, _) if l > 0 => format!("vladanje: {}", CONDUCT_LABELS[l]),
                (_, Some(left), Some((_, n))) if o.if_pending > o.level => format!("još {} do: {} (neriješeni!)", casova(left), CONDUCT_LABELS[n]),
                (_, Some(left), Some((_, n))) => format!("još {} do: {}", casova(left), CONDUCT_LABELS[n]),
                _ => String::new(),
            };
        });
    }

    /// Merge one week into the snapshot (this week and next are kept, so "next class" can look
    /// past the weekend). Days older than a week are dropped.
    pub fn week(&self, dir: &Path, week: &Week) {
        let cutoff = (chrono::Local::now().date_naive() - chrono::Duration::days(7)).format("%Y-%m-%d").to_string();
        self.update(dir, "schedule", |d| {
            d.days.retain(|old| old.date >= cutoff && !week.days.iter().any(|n| n.date == old.date));
            d.days.extend(week.days.iter().map(|day| WDay {
                date: day.date.clone(),
                lessons: day
                    .lessons
                    .iter()
                    .map(|l| WLesson {
                        order: l.order,
                        start: l.start.clone(),
                        end: l.end.clone(),
                        course: l.course.clone(),
                        teacher: l.teacher.clone(),
                    })
                    .collect(),
            }));
            d.days.sort_by(|a, b| a.date.cmp(&b.date));
            d.schedule_updated = crate::auth::now();
        });
    }

    /// Seconds since the schedule part was last written.
    #[allow(dead_code)] // used by the Android worker
    pub fn schedule_age(&self) -> i64 {
        self.data.lock().map(|d| crate::auth::now() - d.schedule_updated).unwrap_or(i64::MAX)
    }
}

/// Fetch the given weeks (0 = this one) into the widget snapshot and the offline cache.
/// Errors only get logged: the widgets keep their last good data.
pub async fn refresh_schedule(state: &crate::auth::AppState, offsets: &[i64]) {
    for &o in offsets {
        match crate::edukom::schedule(state, o).await {
            Ok(w) => {
                crate::cache::put(&state.data_dir, &format!("schedule-{o}"), &w);
                state.widget.week(&state.data_dir, &w);
            }
            Err(e) => jlog!(warn, "widget", "schedule {o:+} not refreshed: {e}"),
        }
    }
}
