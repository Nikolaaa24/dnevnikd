//! Calls to https://ucenik.edukom.org/api (see docs/api.md) and conversion to `shared` types.

use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone, Utc};
use reqwest::Method;
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use shared::*;

use crate::auth::{AppState, ORIGIN};
use crate::jlog;

fn lat(s: &Option<String>) -> String {
    to_latin(s.as_deref().unwrap_or("").trim())
}

fn num(v: Option<i64>) -> i64 {
    v.unwrap_or_default()
}

/// Claims may be numbers or numeric strings.
fn claim_i64(c: &Value, key: &str) -> i64 {
    match c.get(key) {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

/// Local midnight of `d` as the UTC ISO string the website sends.
fn local_midnight_utc(d: NaiveDate) -> String {
    let dt = d.and_hms_opt(0, 0, 0).unwrap();
    let local = Local.from_local_datetime(&dt).earliest().unwrap_or_else(|| Utc.from_utc_datetime(&dt).with_timezone(&Local));
    local.with_timezone(&Utc).format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

async fn request<T: DeserializeOwned>(st: &AppState, method: Method, path: &str, body: Option<Value>) -> Result<T, String> {
    for attempt in 0..2 {
        let (bearer, ms) = st.tokens().await?;
        let mut rb = st
            .http
            .request(method.clone(), format!("{ORIGIN}/api/{path}"))
            .bearer_auth(&bearer)
            .header("MicrosoftToken", &ms)
            .header("Accept", "application/json");
        if let Some(b) = &body {
            rb = rb.json(b);
        }
        // log the path without query values (they can contain ids/dates)
        let short = path.split('?').next().unwrap_or(path);
        let started = std::time::Instant::now();
        let r = match rb.send().await {
            Ok(r) => r,
            Err(e) => {
                let e = e.without_url();
                let mut why = e.to_string();
                let mut src = std::error::Error::source(&e);
                while let Some(s) = src {
                    why.push_str(&format!(": {s}"));
                    src = s.source();
                }
                jlog!(err, "http", "{method} /api/{short} failed: {why}");
                return Err(OFFLINE.into());
            }
        };
        let status = r.status();
        if status == reqwest::StatusCode::UNAUTHORIZED && attempt == 0 {
            jlog!(warn, "http", "{method} /api/{short} -> 401, renewing session and retrying");
            st.expire_edukom().await;
            continue;
        }
        let bytes = r.bytes().await.map_err(|_| OFFLINE.to_string())?;
        let ms = started.elapsed().as_millis();
        let kb = bytes.len() as f64 / 1024.0;
        if !status.is_success() {
            jlog!(err, "http", "{method} /api/{short} -> {} ({ms} ms)", status.as_u16());
            return Err(format!("Edukom greška {} ({short})", status.as_u16()));
        }
        jlog!(ok, "http", "{method} /api/{short} -> {} ({ms} ms, {kb:.1} KB)", status.as_u16());
        return serde_json::from_slice::<T>(&bytes).map_err(|e| {
            jlog!(err, "http", "unexpected JSON from /api/{short}: {e}");
            format!("Neočekivan odgovor ({short}): {e}")
        });
    }
    Err(NOT_LOGGED_IN.into())
}

async fn get<T: DeserializeOwned>(st: &AppState, path: &str) -> Result<T, String> {
    request(st, Method::GET, path, None).await
}

async fn post<T: DeserializeOwned>(st: &AppState, path: &str, body: Value) -> Result<T, String> {
    request(st, Method::POST, path, Some(body)).await
}

// ── raw Edukom shapes (everything optional: the API sends nulls) ──

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawGrade {
    display_grade: Option<String>,
    semester_type_id: Option<i64>,
    date: Option<String>,
    assessment_type: Option<String>,
}

impl RawGrade {
    fn convert(&self) -> Grade {
        let label = lat(&self.display_grade);
        Grade {
            value: parse_grade(&label),
            label,
            semester: num(self.semester_type_id) as u8,
            date: self.date.clone(),
            kind: self.assessment_type.as_ref().map(|s| to_latin(s)),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawCourse {
    course_name: Option<String>,
    course_id: Option<i64>,
    elective_course_id: Option<i64>,
    is_required: Option<bool>,
    grades: Option<Vec<RawGrade>>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawAllGrades {
    grades: Option<Vec<RawCourse>>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawDetail {
    grades: Option<Vec<RawGrade>>,
    number_of_classes: Option<i64>,
    absences: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawAbsTotals {
    behaviour: Option<String>,
    justified: Option<i64>,
    unjustified: Option<i64>,
    non_justified: Option<i64>,
}

impl RawAbsTotals {
    fn convert(&self) -> AbsenceTotals {
        AbsenceTotals {
            behaviour: lat(&self.behaviour),
            justified: num(self.justified),
            unjustified: num(self.unjustified),
            unresolved: num(self.non_justified),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawAbsence {
    justification_type: Option<String>,
    justification_type_id: Option<i64>,
    start_time: Option<String>,
    end_time: Option<String>,
    schedule_class_hour: Option<i64>,
    teacher_name: Option<String>,
    course_name: Option<String>,
    start_date: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawClass {
    course_name: Option<String>,
    teacher_full_name: Option<String>,
    class_note: Option<String>,
    class_status_id: Option<i64>,
    is_teacher_absent: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawDay {
    day_in_week: Option<i64>,
    classes_in_same_time: Option<Vec<RawClass>>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawPeriod {
    order_number: Option<i64>,
    class_start_time: Option<String>,
    class_end_time: Option<String>,
    classes_per_day: Option<Vec<RawDay>>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawDashGrade {
    course: Option<String>,
    grade_value_name: Option<String>,
    assesment_type_name: Option<String>,
    grade_date: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawToday {
    name: Option<String>,
    order_number: Option<i64>,
    start_time: Option<String>,
    end_time: Option<String>,
    teacher: Option<String>,
    class_status_id: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawAccount {
    first_name: Option<String>,
    last_name: Option<String>,
    email: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawSchool {
    id: Option<i64>,
    name: Option<String>,
    profession: Option<String>,
    class_level_translate_code: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawYear {
    id: Option<i64>,
    name: Option<String>,
    schools: Option<Vec<RawSchool>>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawHeader {
    school_years: Option<Vec<RawYear>>,
}

// ── commands ──

pub async fn account(st: &AppState) -> Result<Account, String> {
    let a: RawAccount = get(st, "User/GetMyAccountDetails").await?;
    let headers: Vec<RawHeader> = get(st, "userSetting/headerItems").await.unwrap_or_default();
    let c = st.edukom_claims().await?;
    let (year_id, school_id) = (claim_i64(&c, "selectedSchoolYearId"), claim_i64(&c, "selectedSchoolId"));
    let year = headers
        .iter()
        .flat_map(|h| h.school_years.iter().flatten())
        .find(|y| y.id == Some(year_id));
    let school = year
        .and_then(|y| y.schools.as_ref())
        .and_then(|s| s.iter().find(|s| s.id == Some(school_id)));
    Ok(Account {
        full_name: format!("{} {}", lat(&a.first_name), lat(&a.last_name)).trim().to_string(),
        email: a.email.unwrap_or_default(),
        school: school.map(|s| lat(&s.name)).unwrap_or_default(),
        profession: school.map(|s| lat(&s.profession)).unwrap_or_default(),
        class_level: school.map(|s| lat(&s.class_level_translate_code)).unwrap_or_default(),
        school_year: year.map(|y| lat(&y.name)).unwrap_or_default(),
    })
}

pub async fn grades(st: &AppState) -> Result<Vec<Subject>, String> {
    let raw: RawAllGrades = get(st, "StudentCourseGrade/GetAllStudentGrades").await?;
    Ok(raw
        .grades
        .unwrap_or_default()
        .iter()
        .map(|c| Subject {
            course_id: num(c.course_id),
            elective_course_id: c.elective_course_id,
            name: lat(&c.course_name),
            required: c.is_required.unwrap_or(true),
            grades: c.grades.iter().flatten().map(RawGrade::convert).collect(),
        })
        .collect())
}

pub async fn subject_detail(st: &AppState, course_id: i64, elective_course_id: Option<i64>) -> Result<SubjectDetail, String> {
    // Elective / split-group courses (foreign languages, vjeronauka) need electiveCourseId too,
    // otherwise Edukom answers 500.
    let path = match elective_course_id {
        Some(e) => format!("Student/GetStudentCourseGradeDetails?courseId={course_id}&electiveCourseId={e}"),
        None => format!("Student/GetStudentCourseGradeDetails?courseId={course_id}"),
    };
    let raw: RawDetail = get(st, &path).await?;
    Ok(SubjectDetail {
        grades: raw.grades.iter().flatten().map(RawGrade::convert).collect(),
        number_of_classes: num(raw.number_of_classes),
        absences: num(raw.absences),
    })
}

pub async fn absences(st: &AppState) -> Result<Absences, String> {
    let c = st.edukom_claims().await?;
    let book = claim_i64(&c, "selectedStudentRegisterBookId");
    let year_id = claim_i64(&c, "selectedSchoolYearId");
    let today = Local::now().date_naive();
    let start_year = if today.month() >= 8 { today.year() } else { today.year() - 1 };
    let from = NaiveDate::from_ymd_opt(start_year, 9, 1).unwrap();

    let totals: RawAbsTotals = get(st, &format!("StudentAbsence/GetAllStudentAbsences?studentRegisterBookId={book}")).await?;
    let raw: Vec<RawAbsence> = post(
        st,
        "StudentAbsence/GetStudentAbsenceForGroupCourse",
        json!({
            "studentRegisterBookId": book,
            "schoolYearId": year_id,
            "dateFrom": local_midnight_utc(from),
            "dateTo": local_midnight_utc(today + Duration::days(1)),
        }),
    )
    .await?;
    let mut list: Vec<Absence> = raw
        .iter()
        .map(|a| Absence {
            course: lat(&a.course_name),
            teacher: lat(&a.teacher_name),
            kind: lat(&a.justification_type),
            kind_id: num(a.justification_type_id),
            date: a.start_date.clone().unwrap_or_default(),
            start: fmt_time(a.start_time.as_deref().unwrap_or("")),
            end: fmt_time(a.end_time.as_deref().unwrap_or("")),
            hour: num(a.schedule_class_hour),
        })
        .collect();
    list.sort_by(|a, b| b.date.cmp(&a.date).then(a.hour.cmp(&b.hour)));
    Ok(Absences { totals: totals.convert(), list })
}

pub async fn schedule(st: &AppState, week_offset: i64) -> Result<Week, String> {
    let today = Local::now().date_naive();
    let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64) + Duration::weeks(week_offset);
    // groupId/teacherId empty: the server picks the student's own group from the token.
    let periods: Vec<RawPeriod> = get(
        st,
        &format!("GroupCourseSchedule/GroupOrTeacherSchedule?startDate={}&groupId=&teacherId=", local_midnight_utc(monday)),
    )
    .await?;

    let mut days: Vec<Day> = (1..=7u8)
        .map(|d| Day {
            day: d,
            date: (monday + Duration::days(d as i64 - 1)).format("%Y-%m-%d").to_string(),
            lessons: vec![],
        })
        .collect();
    for p in &periods {
        for d in p.classes_per_day.iter().flatten() {
            let idx = num(d.day_in_week).clamp(1, 7) as usize - 1;
            for c in d.classes_in_same_time.iter().flatten() {
                days[idx].lessons.push(Lesson {
                    order: num(p.order_number),
                    start: fmt_time(p.class_start_time.as_deref().unwrap_or("")),
                    end: fmt_time(p.class_end_time.as_deref().unwrap_or("")),
                    course: lat(&c.course_name),
                    teacher: lat(&c.teacher_full_name),
                    note: lat(&c.class_note),
                    status_id: num(c.class_status_id),
                    teacher_absent: c.is_teacher_absent.unwrap_or(false),
                });
            }
        }
    }
    for d in &mut days {
        d.lessons.sort_by_key(|l| l.order);
    }
    // keep Mon–Fri always, weekend only if it has classes
    days.retain(|d| d.day <= 5 || !d.lessons.is_empty());
    Ok(Week { monday: monday.format("%Y-%m-%d").to_string(), days })
}

pub async fn dashboard(st: &AppState) -> Result<Dashboard, String> {
    let c = st.edukom_claims().await?;
    let book = claim_i64(&c, "selectedStudentRegisterBookId");
    // the website sends JavaScript's Date.toDateString(), e.g. "Thu Dec 10 2026"
    let date = Local::now().format("%a %b %d %Y").to_string();

    let recent: Vec<RawDashGrade> = get(st, "StudentCourseGrade/GetMyGradesForDasahboard?skip=0&take=6").await?;
    let today: Vec<RawToday> =
        get(st, &format!("GroupCourseSchedule/GetScheduleDependentOnRole?date={}&groupId=0", date.replace(' ', "%20")))
            .await
            .unwrap_or_default();
    let unseen: i64 = get(st, "Notification/GetNumberOfUnseenNotifications").await.unwrap_or(0);
    let totals: RawAbsTotals = get(st, &format!("StudentAbsence/GetAllStudentAbsences?studentRegisterBookId={book}"))
        .await
        .unwrap_or_default();

    Ok(Dashboard {
        recent_grades: recent
            .iter()
            .map(|g| {
                let label = lat(&g.grade_value_name);
                RecentGrade {
                    course: lat(&g.course),
                    value: parse_grade(&label),
                    label,
                    kind: lat(&g.assesment_type_name),
                    date: g.grade_date.clone().unwrap_or_default(),
                }
            })
            .collect(),
        today: today
            .iter()
            .map(|t| TodayClass {
                order: num(t.order_number),
                start: fmt_time(t.start_time.as_deref().unwrap_or("")),
                end: fmt_time(t.end_time.as_deref().unwrap_or("")),
                course: lat(&t.name),
                teacher: lat(&t.teacher),
                status_id: num(t.class_status_id),
            })
            .collect(),
        unseen_notifications: unseen,
        absences: totals.convert(),
    })
}

/// Classes held and missed per subject (one detail call per subject, sequential to be gentle).
pub async fn subject_stats(st: &AppState) -> Result<Vec<SubjectStat>, String> {
    let subjects = grades(st).await?;
    let mut out = Vec::with_capacity(subjects.len());
    for s in subjects {
        let d = subject_detail(st, s.course_id, s.elective_course_id).await?;
        out.push(SubjectStat { course_id: s.course_id, name: s.name, classes: d.number_of_classes, absences: d.absences });
    }
    Ok(out)
}
