//! Types passed between the Tauri backend and the Leptos UI, plus small text helpers.
//! The backend converts Edukom's raw JSON (Cyrillic, camelCase) into these (Latin).

use serde::{Deserialize, Serialize};

/// Error string the backend returns when there is no usable session; the UI shows the login screen.
pub const NOT_LOGGED_IN: &str = "not_logged_in";
/// Error string for "no network / Edukom unreachable"; the UI keeps showing cached data.
pub const OFFLINE: &str = "offline";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionStatus {
    pub logged_in: bool,
    /// Logged in, but the server could not be reached (cached data only).
    pub offline: bool,
    /// Error from the last login attempt, if any.
    pub error: Option<String>,
}

/// A cached response: unix seconds when it was fetched, and the data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cached<T> {
    pub ts: i64,
    pub data: T,
}

/// User settings, `settings.json` in the app data dir (also read by the Android worker).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Notify about new grades.
    pub alerts: bool,
    /// Minutes between checks.
    pub interval_min: u32,
    /// Desktop: closing the window hides it to the tray (checks keep running).
    pub close_to_tray: bool,
    /// Unexcused classes at which vladanje drops a step (see `CONDUCT_STEPS`); schools may differ.
    pub conduct_steps: [i64; 4],
}

impl Default for Settings {
    fn default() -> Self {
        Self { alerts: true, interval_min: 10, close_to_tray: true, conduct_steps: CONDUCT_STEPS }
    }
}

// ── vladanje vs. unexcused classes (Republika Srpska, srednja škola) ──
//
// Grade names: Zakon o srednjem obrazovanju i vaspitanju RS (41/18 … 59/26), čl. 75 st. 9.
// The law itself has no class counts; the ministry's Pravilnik o ocjenjivanju (Sl. glasnik RS 28/01,
// amended 2002, čl. 30) ties them: 6–12 unexcused classes vrlo dobro, 13–18 zadovoljava,
// 19–26 loše, more than 26 the student loses regular-student status. Counted per school year
// (measures are given "za školsku godinu", čl. 82 st. 6). Schools apply their own rules on top,
// so the steps are editable in Postavke.

/// Default first class count of each lower step.
pub const CONDUCT_STEPS: [i64; 4] = [6, 13, 19, 27];
pub const CONDUCT_LABELS: [&str; 5] = ["Primjerno", "Vrlo dobro", "Zadovoljava", "Loše", "Gubi status redovnog učenika"];
/// From this many unexcused classes the school must start pojačan vaspitni rad with the parents
/// (Zakon, čl. 83 st. 9).
pub const CONDUCT_SCHOOL_ACTION: i64 = 15;
/// Warn this many classes (or fewer) before the next step.
pub const CONDUCT_NEAR: i64 = 2;

/// Where a student stands on the vladanje ladder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConductOutlook {
    /// Index into `CONDUCT_LABELS` for the current unexcused count.
    pub level: usize,
    /// Next step: (unexcused count where it starts, its level).
    pub next: Option<(i64, usize)>,
    /// Classes left until `next` (1 = the next unexcused class drops it).
    pub left: Option<i64>,
    /// Level if every pending (not yet resolved) absence ends up unexcused.
    pub if_pending: usize,
}

impl ConductOutlook {
    /// 0 fine, 1 close to the next step (or pending absences would cross it), 2 already lowered.
    pub fn severity(&self) -> u8 {
        if self.level > 0 {
            2
        } else if self.left.is_some_and(|l| l <= CONDUCT_NEAR) || self.if_pending > self.level {
            1
        } else {
            0
        }
    }
}

pub fn conduct_level(unexcused: i64, steps: &[i64; 4]) -> usize {
    steps.iter().filter(|&&s| unexcused >= s).count()
}

pub fn conduct_outlook(unexcused: i64, pending: i64, steps: &[i64; 4]) -> ConductOutlook {
    let level = conduct_level(unexcused, steps);
    let next = steps.get(level).map(|&at| (at, level + 1));
    ConductOutlook { level, next, left: next.map(|(at, _)| at - unexcused), if_pending: conduct_level(unexcused + pending.max(0), steps) }
}

/// "1 neopravdan čas", "3 neopravdana časa", "12 neopravdanih časova".
pub fn neopravdanih(n: i64) -> String {
    let adj = match (n % 10, n % 100) {
        (1, r) if r != 11 => "neopravdan",
        (2..=4, r) if !(12..=14).contains(&r) => "neopravdana",
        _ => "neopravdanih",
    };
    let c = casova(n);
    let (num, word) = c.split_once(' ').unwrap_or((&c, ""));
    format!("{num} {adj} {word}")
}

/// "1 čas", "3 časa", "12 časova".
pub fn casova(n: i64) -> String {
    let w = match (n % 10, n % 100) {
        (1, r) if r != 11 => "čas",
        (2..=4, r) if !(12..=14).contains(&r) => "časa",
        _ => "časova",
    };
    format!("{n} {w}")
}

/// Settings screen state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsInfo {
    pub settings: Settings,
    /// "windows" | "android" | …
    pub platform: String,
    /// Unix seconds of the last grade check.
    pub last_check: Option<i64>,
    /// App version, "0.1.0".
    pub version: String,
}

/// A newer version offered by the update server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    pub current: String,
    pub notes: Option<String>,
    /// Download size in bytes, if known.
    pub size: Option<u64>,
}

/// Download progress of an update.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateProgress {
    pub done: u64,
    pub total: Option<u64>,
}

/// A grade that appeared since the last check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewGrade {
    pub course: String,
    /// "5", or the label for descriptive grades.
    pub value: String,
    pub date: String,
}

/// Classes held vs missed in one subject.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubjectStat {
    pub course_id: i64,
    pub name: String,
    pub classes: i64,
    pub absences: i64,
}

/// One line of the app's own log (shown on the boot screen).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogLine {
    /// Unix milliseconds.
    pub ts: f64,
    /// "auth", "http", "cache", "secrets", "ui", …
    pub unit: String,
    /// "info" | "ok" | "warn" | "err"
    pub level: String,
    pub msg: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub full_name: String,
    pub email: String,
    pub school: String,
    pub profession: String,
    pub class_level: String,
    pub school_year: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Grade {
    /// 1–5 when the label contains one, e.g. "vrlodobar (4)".
    pub value: Option<u8>,
    pub label: String,
    /// 1 = first semester, 2 = second.
    pub semester: u8,
    pub date: Option<String>,
    pub kind: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Subject {
    pub course_id: i64,
    /// Set for elective / split-group courses (foreign languages, religious education).
    pub elective_course_id: Option<i64>,
    pub name: String,
    pub required: bool,
    pub grades: Vec<Grade>,
}

impl Subject {
    /// Average for one semester (1/2), or the whole year with 0.
    pub fn average(&self, semester: u8) -> Option<f32> {
        average(self.grades.iter().filter(|g| semester == 0 || g.semester == semester))
    }
}

pub fn average<'a>(grades: impl Iterator<Item = &'a Grade>) -> Option<f32> {
    let vals: Vec<f32> = grades.filter_map(|g| g.value).map(f32::from).collect();
    (!vals.is_empty()).then(|| vals.iter().sum::<f32>() / vals.len() as f32)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubjectDetail {
    pub grades: Vec<Grade>,
    pub number_of_classes: i64,
    pub absences: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbsenceTotals {
    pub behaviour: String,
    pub justified: i64,
    pub unjustified: i64,
    /// Edukom's `nonJustified`: the excuse is neither approved nor denied yet (pending).
    pub unresolved: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Absence {
    pub course: String,
    pub teacher: String,
    pub kind: String,
    pub kind_id: i64,
    pub date: String,
    pub start: String,
    pub end: String,
    pub hour: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Absences {
    pub totals: AbsenceTotals,
    pub list: Vec<Absence>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lesson {
    pub order: i64,
    pub start: String,
    pub end: String,
    pub course: String,
    pub teacher: String,
    pub note: String,
    pub teacher_absent: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Day {
    /// 1 = Monday … 7 = Sunday.
    pub day: u8,
    /// YYYY-MM-DD
    pub date: String,
    pub lessons: Vec<Lesson>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Week {
    /// YYYY-MM-DD of the Monday.
    pub monday: String,
    pub days: Vec<Day>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecentGrade {
    pub course: String,
    pub label: String,
    pub value: Option<u8>,
    pub kind: String,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TodayClass {
    pub order: i64,
    pub start: String,
    pub end: String,
    pub course: String,
    pub teacher: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dashboard {
    pub recent_grades: Vec<RecentGrade>,
    pub today: Vec<TodayClass>,
    pub unseen_notifications: i64,
    pub absences: AbsenceTotals,
}

// ── grade maths (school rules: an average of x.50 or more rounds up) ──

pub fn mean(values: &[u8]) -> Option<f32> {
    (!values.is_empty()).then(|| values.iter().map(|&v| v as f32).sum::<f32>() / values.len() as f32)
}

/// Zaključna ocjena from an average.
pub fn final_grade(avg: f32) -> u8 {
    let a = (avg * 100.0).round() / 100.0;
    ((a + 0.5).floor() as i32).clamp(1, 5) as u8
}

/// How many more `grade`s until the final grade reaches `target` (None: impossible, or more than 30).
pub fn needed_count(values: &[u8], grade: u8, target: u8) -> Option<usize> {
    let mut v = values.to_vec();
    for n in 0..=30 {
        if mean(&v).map(final_grade).is_some_and(|f| f >= target) {
            return Some(n);
        }
        v.push(grade);
    }
    None
}

/// Lowest next grade that keeps the final grade at `keep` or better.
pub fn lowest_safe(values: &[u8], keep: u8) -> Option<u8> {
    (1..=5u8).find(|&g| {
        let mut v = values.to_vec();
        v.push(g);
        mean(&v).map(final_grade).is_some_and(|f| f >= keep)
    })
}

/// One subject's part of a year plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanStep {
    /// Index into the slice given to `plan_for_target`.
    pub index: usize,
    pub from: u8,
    pub to: u8,
    /// Extra 5s to add in this subject.
    pub fives: usize,
}

/// Fewest extra 5s (in total) so the mean of final grades reaches `target`
/// (e.g. 4.5 for Odličan). Subjects without grades are ignored.
/// Greedy on the cheapest next one-step raise; None if unreachable.
pub fn plan_for_target(subjects: &[Vec<u8>], target: f32) -> Option<Vec<PlanStep>> {
    let graded: Vec<usize> = (0..subjects.len()).filter(|&i| !subjects[i].is_empty()).collect();
    if graded.is_empty() {
        return None;
    }
    let mut extra = vec![0usize; subjects.len()];
    let fin = |i: usize, extra: &[usize]| {
        let mut v = subjects[i].clone();
        v.extend(std::iter::repeat(5).take(extra[i]));
        final_grade(mean(&v).unwrap_or(1.0))
    };
    let start: Vec<u8> = (0..subjects.len()).map(|i| if subjects[i].is_empty() { 0 } else { fin(i, &extra) }).collect();
    let reached = |extra: &[usize]| {
        let finals: Vec<u8> = graded.iter().map(|&i| fin(i, extra)).collect();
        let m = mean(&finals).unwrap_or(0.0);
        (m * 100.0).round() / 100.0 >= target - 1e-4
    };
    for _ in 0..200 {
        if reached(&extra) {
            let steps = graded
                .iter()
                .filter(|&&i| extra[i] > 0)
                .map(|&i| PlanStep { index: i, from: start[i], to: fin(i, &extra), fives: extra[i] })
                .collect();
            return Some(steps);
        }
        // cheapest subject to raise by one final grade
        let best = graded
            .iter()
            .filter_map(|&i| {
                let now = fin(i, &extra);
                if now >= 5 {
                    return None;
                }
                let mut v = subjects[i].clone();
                v.extend(std::iter::repeat(5).take(extra[i]));
                needed_count(&v, 5, now + 1).map(|n| (n, i))
            })
            .min()?;
        extra[best.1] += best.0;
    }
    None
}

/// "Weakest link": the subject where the fewest extra 5s raise a final grade by one
/// (every +1 final moves opšti uspjeh equally, so cheapest wins; ties -> lower final).
pub fn best_boost(subjects: &[Vec<u8>]) -> Option<PlanStep> {
    subjects
        .iter()
        .enumerate()
        .filter(|(_, v)| !v.is_empty())
        .filter_map(|(i, v)| {
            let from = final_grade(mean(v)?);
            if from >= 5 {
                return None;
            }
            let n = needed_count(v, 5, from + 1)?;
            Some(PlanStep { index: i, from, to: from + 1, fives: n })
        })
        .min_by_key(|s| (s.fives, s.from))
}

/// Opšti uspjeh for an average of final grades.
pub fn success_label(avg: f32) -> &'static str {
    let a = (avg * 100.0).round() / 100.0;
    match a {
        a if a >= 4.5 => "Odličan",
        a if a >= 3.5 => "Vrlodobar",
        a if a >= 2.5 => "Dobar",
        a if a >= 2.0 => "Dovoljan",
        _ => "Nedovoljan",
    }
}

/// "vrlodobar (4)" -> 4, "5" -> 5.
pub fn parse_grade(label: &str) -> Option<u8> {
    let digit = |s: &str| s.trim().chars().next()?.to_digit(10).map(|d| d as u8);
    let v = match label.rsplit_once('(') {
        Some((_, r)) => digit(r),
        None => digit(label),
    }?;
    (1..=5).contains(&v).then_some(v)
}

/// "2026-09-22T00:00:00" or "2026-11-25 00:00:00.000" -> "22.09.2026."
pub fn fmt_date(iso: &str) -> String {
    match (iso.get(0..4), iso.get(5..7), iso.get(8..10)) {
        (Some(y), Some(m), Some(d)) => format!("{d}.{m}.{y}."),
        _ => iso.to_string(),
    }
}

/// Short form without the year: "22.09."
pub fn fmt_day(iso: &str) -> String {
    match (iso.get(5..7), iso.get(8..10)) {
        (Some(m), Some(d)) => format!("{d}.{m}."),
        _ => iso.to_string(),
    }
}

/// Where a lesson stands right now. Worked out from dates and times only: Edukom's
/// classStatusId only says whether the class has been entered yet, not whether it was cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Past,
    Now,
    /// The earliest lesson still to come (several when classes run in parallel).
    Next,
    Later,
}

impl Phase {
    pub fn class(self) -> &'static str {
        match self {
            Phase::Past => "past",
            Phase::Now => "now",
            Phase::Next => "next",
            Phase::Later => "",
        }
    }
}

/// Phase of each `(date YYYY-MM-DD, start HH:MM, end HH:MM)` at `today` / `now` (HH:MM).
pub fn phases(lessons: &[(&str, &str, &str)], today: &str, now: &str) -> Vec<Phase> {
    let timed = |t: &str| t.len() == 5;
    let mut out: Vec<Phase> = lessons
        .iter()
        .map(|&(d, s, e)| {
            if d < today || (d == today && timed(e) && e <= now) {
                Phase::Past
            } else if d == today && timed(s) && s <= now {
                Phase::Now
            } else {
                Phase::Later
            }
        })
        .collect();
    let first = lessons.iter().zip(&out).filter(|(_, p)| **p == Phase::Later).map(|(l, _)| (l.0, l.1)).min();
    if let Some(f) = first {
        for (l, p) in lessons.iter().zip(out.iter_mut()) {
            if *p == Phase::Later && (l.0, l.1) == f {
                *p = Phase::Next;
            }
        }
    }
    out
}

/// "2026-12-10T07:10:00" or "07:10:00" -> "07:10"
pub fn fmt_time(s: &str) -> String {
    let t = s.split_once('T').map(|(_, t)| t).unwrap_or(s);
    t.get(0..5).unwrap_or(t).to_string()
}

pub const DAY_NAMES: [&str; 7] = ["Ponedjeljak", "Utorak", "Srijeda", "Četvrtak", "Petak", "Subota", "Nedjelja"];

/// Serbian Cyrillic -> Latin.
pub fn to_latin(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let r = match c {
            'а' => "a", 'б' => "b", 'в' => "v", 'г' => "g", 'д' => "d", 'ђ' => "đ", 'е' => "e",
            'ж' => "ž", 'з' => "z", 'и' => "i", 'ј' => "j", 'к' => "k", 'л' => "l", 'љ' => "lj",
            'м' => "m", 'н' => "n", 'њ' => "nj", 'о' => "o", 'п' => "p", 'р' => "r", 'с' => "s",
            'т' => "t", 'ћ' => "ć", 'у' => "u", 'ф' => "f", 'х' => "h", 'ц' => "c", 'ч' => "č",
            'џ' => "dž", 'ш' => "š",
            'А' => "A", 'Б' => "B", 'В' => "V", 'Г' => "G", 'Д' => "D", 'Ђ' => "Đ", 'Е' => "E",
            'Ж' => "Ž", 'З' => "Z", 'И' => "I", 'Ј' => "J", 'К' => "K", 'Л' => "L", 'Љ' => "Lj",
            'М' => "M", 'Н' => "N", 'Њ' => "Nj", 'О' => "O", 'П' => "P", 'Р' => "R", 'С' => "S",
            'Т' => "T", 'Ћ' => "Ć", 'У' => "U", 'Ф' => "F", 'Х' => "H", 'Ц' => "C", 'Ч' => "Č",
            'Џ' => "Dž", 'Ш' => "Š",
            _ => {
                out.push(c);
                continue;
            }
        };
        out.push_str(r);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grades() {
        assert_eq!(parse_grade("врлодобар (4)"), Some(4));
        assert_eq!(parse_grade("5"), Some(5));
        assert_eq!(parse_grade("oslobođen"), None);
    }

    #[test]
    fn latin() {
        assert_eq!(to_latin("Математика"), "Matematika");
        assert_eq!(to_latin("Вучићевић Љубица Џ"), "Vučićević Ljubica Dž");
    }

    #[test]
    fn rounding() {
        assert_eq!(final_grade(4.5), 5);
        assert_eq!(final_grade(4.49), 4);
        assert_eq!(final_grade(14.0 / 3.0), 5); // 4.67
        assert_eq!(final_grade(3.0 + 1.0 / 2.0), 4);
        assert_eq!(success_label(4.5), "Odličan");
        assert_eq!(success_label(4.49), "Vrlodobar");
    }

    #[test]
    fn needs() {
        // 4,4 = 4.00: one 5 gives 4.33 (4), two give 4.50 (5)
        assert_eq!(needed_count(&[4, 4], 5, 5), Some(2));
        assert_eq!(needed_count(&[5], 5, 5), Some(0));
        assert_eq!(needed_count(&[2, 2], 4, 5), None);
        // 5,4 = 4.50 (5): a 5 keeps it, a 4 drops to 4.33
        assert_eq!(lowest_safe(&[5, 4], 5), Some(5));
        assert_eq!(lowest_safe(&[4, 4], 4), Some(3));
    }

    #[test]
    fn plan() {
        // finals 5,4,3 = 4.00. Odličan (4.5) needs +2 finals: the 4 (4,4 -> two 5s) and the 3 (3 -> 3,5 = 4)...
        let s = vec![vec![5, 5], vec![4, 4], vec![3], vec![]];
        let p = plan_for_target(&s, 4.5).unwrap();
        let total: usize = p.iter().map(|x| x.fives).sum();
        let mut finals = vec![5u8, 4, 3];
        for st in &p {
            finals[st.index] = st.to;
        }
        assert!(mean(&finals).unwrap() >= 4.5, "{p:?}");
        assert!(total <= 4, "{p:?}");
        // already there
        assert_eq!(plan_for_target(&[vec![5]], 4.5), Some(vec![]));
        // nothing graded
        assert_eq!(plan_for_target(&[vec![]], 4.5), None);
    }

    #[test]
    fn boost() {
        // [4,4] -> 5 needs two 5s (4.5); eight 3s -> 4 need three
        let s = vec![vec![5, 5], vec![4, 4], vec![3; 8], vec![]]; // 3s need three 5s
        let b = best_boost(&s).unwrap();
        assert_eq!((b.index, b.from, b.to, b.fives), (1, 4, 5, 2));
        assert_eq!(best_boost(&[vec![5], vec![]]), None);
    }

    #[test]
    fn conduct() {
        let s = CONDUCT_STEPS;
        let o = conduct_outlook(0, 0, &s);
        assert_eq!((o.level, o.next, o.left, o.severity()), (0, Some((6, 1)), Some(6), 0));
        let o = conduct_outlook(4, 0, &s);
        assert_eq!((o.left, o.severity()), (Some(2), 1));
        // pending absences that would cross the step warn too
        assert_eq!(conduct_outlook(2, 5, &s).severity(), 1);
        assert_eq!(conduct_outlook(2, 5, &s).if_pending, 1);
        let o = conduct_outlook(13, 0, &s);
        assert_eq!((o.level, o.next, o.left, o.severity()), (2, Some((19, 3)), Some(6), 2));
        let o = conduct_outlook(30, 0, &s);
        assert_eq!((o.level, o.next, o.left), (4, None, None));
        assert_eq!(casova(1), "1 čas");
        assert_eq!(casova(3), "3 časa");
        assert_eq!(casova(12), "12 časova");
        assert_eq!(casova(21), "21 čas");
        assert_eq!(casova(5), "5 časova");
        assert_eq!(neopravdanih(1), "1 neopravdan čas");
        assert_eq!(neopravdanih(2), "2 neopravdana časa");
        assert_eq!(neopravdanih(14), "14 neopravdanih časova");
    }

    #[test]
    fn dates() {
        assert_eq!(fmt_date("2026-09-22T00:00:00"), "22.09.2026.");
        assert_eq!(fmt_time("2026-12-10T07:10:00"), "07:10");
        assert_eq!(fmt_time("07:10:00"), "07:10");
    }
}

#[cfg(test)]
mod phase_tests {
    use super::*;
    use Phase::*;

    #[test]
    fn phases_by_clock() {
        let l = [
            ("2026-12-14", "08:00", "08:45"),
            ("2026-12-14", "08:50", "09:35"),
            ("2026-12-14", "09:50", "10:35"),
            ("2026-12-14", "09:50", "10:35"), // parallel group
            ("2026-12-15", "08:00", "08:45"),
        ];
        assert_eq!(phases(&l, "2026-12-14", "09:00"), [Past, Now, Next, Next, Later]);
        assert_eq!(phases(&l, "2026-12-14", "09:40"), [Past, Past, Next, Next, Later]); // break
        assert_eq!(phases(&l, "2026-12-14", "11:00"), [Past, Past, Past, Past, Next]); // tomorrow is next
        assert_eq!(phases(&l, "2026-12-16", "07:00"), [Past; 5]);
    }
}
