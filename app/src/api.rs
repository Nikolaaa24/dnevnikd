//! Typed wrappers around the Tauri commands in src-tauri/src/lib.rs.

use serde::{de::DeserializeOwned, Serialize};
use shared::*;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], js_name = invoke, catch)]
    async fn tauri_invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "event"], js_name = listen, catch)]
    async fn tauri_listen(event: &str, handler: &Closure<dyn FnMut(JsValue)>) -> Result<JsValue, JsValue>;
}

#[derive(Serialize)]
struct NoArgs {}

#[derive(Serialize)]
struct KeyArgs<'a> {
    key: &'a str,
}

/// Last saved result for a cache key (see src-tauri/src/lib.rs for the keys).
pub async fn cache_get<T: DeserializeOwned>(key: &str) -> Option<Cached<T>> {
    call::<Option<Cached<T>>>("cache_get", KeyArgs { key }).await.ok().flatten()
}

pub async fn log_backlog() -> Vec<LogLine> {
    call("log_backlog", NoArgs {}).await.unwrap_or_default()
}

#[derive(Serialize)]
struct LogArgs<'a> {
    level: &'a str,
    msg: &'a str,
}

pub async fn log_ui(level: &str, msg: &str) {
    let _ = call::<()>("log_ui", LogArgs { level, msg }).await;
}

/// Calls `f` with each payload of a backend event; returns the unlisten function.
pub async fn listen<T: DeserializeOwned + 'static>(event: &str, mut f: impl FnMut(T) + 'static) -> Option<js_sys::Function> {
    let cb = Closure::<dyn FnMut(JsValue)>::new(move |ev: JsValue| {
        let payload = js_sys::Reflect::get(&ev, &JsValue::from_str("payload")).unwrap_or(JsValue::NULL);
        if let Ok(v) = serde_wasm_bindgen::from_value::<T>(payload) {
            f(v);
        }
    });
    let unlisten = tauri_listen(event, &cb).await.ok()?;
    cb.forget();
    unlisten.dyn_into::<js_sys::Function>().ok()
}

/// Every new journal line.
pub async fn listen_log(f: impl FnMut(LogLine) + 'static) -> Option<js_sys::Function> {
    listen("log", f).await
}

pub async fn update_check() -> Result<Option<UpdateInfo>, String> {
    call("update_check", NoArgs {}).await
}

pub async fn update_install() -> Result<(), String> {
    call("update_install", NoArgs {}).await
}

/// Android: hand the verified APK to the system installer. "OK" | "PERM" | "ERR:…";
/// None when not on Android.
pub fn android_install_update() -> Option<String> {
    let w = web_sys::window()?;
    let bridge = js_sys::Reflect::get(&w, &"DnevnikdAndroid".into()).ok().filter(|b| b.is_object())?;
    let f: js_sys::Function = js_sys::Reflect::get(&bridge, &"installUpdate".into()).ok()?.dyn_into().ok()?;
    f.call0(&bridge).ok()?.as_string()
}

async fn call<T: DeserializeOwned>(cmd: &str, args: impl Serialize) -> Result<T, String> {
    let args = serde_wasm_bindgen::to_value(&args).map_err(|e| e.to_string())?;
    match tauri_invoke(cmd, args).await {
        Ok(v) => serde_wasm_bindgen::from_value(v).map_err(|e| e.to_string()),
        Err(e) => Err(e.as_string().unwrap_or_else(|| format!("{e:?}"))),
    }
}

pub async fn session_status() -> Result<SessionStatus, String> {
    call("session_status", NoArgs {}).await
}

pub async fn login_start() -> Result<(), String> {
    call("login_start", NoArgs {}).await
}

pub async fn logout() -> Result<(), String> {
    call("logout", NoArgs {}).await
}

pub async fn account() -> Result<Account, String> {
    call("account", NoArgs {}).await
}

pub async fn dashboard() -> Result<Dashboard, String> {
    call("dashboard", NoArgs {}).await
}

pub async fn grades() -> Result<Vec<Subject>, String> {
    call("grades", NoArgs {}).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CourseArgs {
    course_id: i64,
    elective_course_id: Option<i64>,
}

pub async fn subject_detail(course_id: i64, elective_course_id: Option<i64>) -> Result<SubjectDetail, String> {
    call("subject_detail", CourseArgs { course_id, elective_course_id }).await
}

pub async fn absences() -> Result<Absences, String> {
    call("absences", NoArgs {}).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WeekArgs {
    week_offset: i64,
}

pub async fn schedule(week_offset: i64) -> Result<Week, String> {
    call("schedule", WeekArgs { week_offset }).await
}

pub async fn subject_stats() -> Result<Vec<SubjectStat>, String> {
    call("subject_stats", NoArgs {}).await
}

pub async fn get_settings() -> Result<SettingsInfo, String> {
    call("get_settings", NoArgs {}).await
}

#[derive(Serialize)]
struct SettingsArgs<'a> {
    settings: &'a Settings,
}

pub async fn set_settings(settings: &Settings) -> Result<(), String> {
    call("set_settings", SettingsArgs { settings }).await
}

pub async fn check_now() -> Result<Vec<NewGrade>, String> {
    call("check_now", NoArgs {}).await
}

pub async fn test_alert() -> Result<(), String> {
    call("test_alert", NoArgs {}).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PngArgs<'a> {
    data_url: &'a str,
    name: &'a str,
}

pub async fn save_png(data_url: &str, name: &str) -> Result<String, String> {
    call("save_png", PngArgs { data_url, name }).await
}
