mod alerts;
#[cfg(target_os = "android")]
mod android;
mod auth;
mod cache;
mod edukom;
mod log;
mod secrets;
mod update;
mod widget;

use std::sync::Arc;

use auth::AppState;
use shared::*;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

type R<T> = Result<T, String>;
type St<'a> = State<'a, Arc<AppState>>;

/// Saves a good result for offline use.
fn keep<T: serde::Serialize>(state: &AppState, key: &str, res: R<T>) -> R<T> {
    if let Ok(v) = &res {
        cache::put(&state.data_dir, key, v);
    }
    res
}

#[tauri::command]
async fn session_status(state: St<'_>) -> R<SessionStatus> {
    Ok(state.status().await)
}

#[tauri::command]
async fn login_start(app: AppHandle) -> R<()> {
    auth::start_login(&app)
}

#[tauri::command]
async fn logout(state: St<'_>) -> R<()> {
    state.logout().await;
    Ok(())
}

/// `{ts, data}` of the last good result for `key`, for instant (and offline) display.
#[tauri::command]
fn cache_get(state: St<'_>, key: String) -> Option<serde_json::Value> {
    cache::get(&state.data_dir, &key)
}

#[tauri::command]
fn log_backlog() -> Vec<LogLine> {
    log::backlog()
}

/// Lets the UI write its own lines into the same journal.
#[tauri::command]
fn log_ui(level: String, msg: String) {
    log::line(&level, "ui", msg);
}

#[tauri::command]
async fn account(state: St<'_>) -> R<Account> {
    let r = edukom::account(&state).await;
    keep(&state, "account", r)
}

#[tauri::command]
async fn dashboard(state: St<'_>) -> R<Dashboard> {
    let r = edukom::dashboard(&state).await;
    if let Ok(d) = &r {
        state.widget.dashboard(&state.data_dir, d);
    }
    keep(&state, "dashboard", r)
}

#[tauri::command]
async fn grades(state: St<'_>) -> R<Vec<Subject>> {
    let r = edukom::grades(&state).await;
    if let Ok(g) = &r {
        state.widget.grades(&state.data_dir, g);
        // you're looking at them: don't notify about these later
        alerts::diff(&state.data_dir, g);
    }
    keep(&state, "grades", r)
}

#[tauri::command]
async fn subject_detail(state: St<'_>, course_id: i64, elective_course_id: Option<i64>) -> R<SubjectDetail> {
    let r = edukom::subject_detail(&state, course_id, elective_course_id).await;
    keep(&state, &format!("subject-{course_id}"), r)
}

#[tauri::command]
async fn subject_stats(state: St<'_>) -> R<Vec<SubjectStat>> {
    let r = edukom::subject_stats(&state).await;
    keep(&state, "subject-stats", r)
}

#[tauri::command]
async fn absences(state: St<'_>) -> R<Absences> {
    let r = edukom::absences(&state).await;
    keep(&state, "absences", r)
}

#[tauri::command]
async fn schedule(state: St<'_>, week_offset: i64) -> R<Week> {
    let r = edukom::schedule(&state, week_offset).await;
    if let (Ok(w), 0 | 1) = (&r, week_offset) {
        state.widget.week(&state.data_dir, w);
    }
    if r.is_ok() && week_offset == 0 {
        // the widgets also need next week (for "next class" after Friday's last lesson)
        let st = Arc::clone(&state);
        tauri::async_runtime::spawn(async move {
            widget::refresh_schedule(&st, &[1]).await;
        });
    }
    keep(&state, &format!("schedule-{week_offset}"), r)
}

// ── settings & alerts ──

#[tauri::command]
fn get_settings(state: St<'_>) -> SettingsInfo {
    SettingsInfo {
        settings: alerts::load_settings(&state.data_dir),
        platform: std::env::consts::OS.into(),
        last_check: alerts::last_check(&state.data_dir),
        version: update::current(),
    }
}

#[tauri::command]
fn set_settings(state: St<'_>, settings: Settings) {
    alerts::save_settings(&state.data_dir, &settings);
}

/// Check right now; on desktop new grades also pop a notification.
#[tauri::command]
async fn check_now(app: AppHandle, state: St<'_>) -> R<Vec<NewGrade>> {
    #[cfg(desktop)]
    return alerts::check_and_notify(&app, &state).await;
    #[cfg(not(desktop))]
    {
        let _ = app;
        alerts::check(&state).await
    }
}

#[tauri::command]
fn test_alert(app: AppHandle) {
    #[cfg(desktop)]
    alerts::notify(&app, "Nova ocjena: 5", "Ovako izgleda obavještenje · dnevnikd");
    #[cfg(not(desktop))]
    let _ = app;
}

/// Saves the report card PNG (a data: URL from the canvas) to Downloads/dnevnikd. Returns the path.
#[tauri::command]
fn save_png(app: AppHandle, data_url: String, name: String) -> R<String> {
    use base64::Engine;
    let b64 = data_url.split_once(',').map(|(_, b)| b).ok_or("Neispravna slika")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())?;
    let safe: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    // Android saves through MediaStore in the activity (AndroidBridge.kt); this is the fallback
    let dir = app.path().download_dir().map_err(|e| e.to_string())?.join("dnevnikd");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{safe}.png"));
    std::fs::write(&path, &bytes).map_err(|e| format!("Ne mogu sačuvati: {e}"))?;
    jlog!(ok, "export", "report card saved ({:.0} KB)", bytes.len() as f64 / 1024.0);
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg("/select,").arg(&path).spawn();
    Ok(path.display().to_string())
}

// ── updates ──

#[tauri::command]
async fn update_check(app: AppHandle, pending: State<'_, update::Pending>) -> R<Option<UpdateInfo>> {
    update::check(&app, &pending).await
}

/// Desktop: downloads, verifies and runs the installer (the app restarts).
/// Android: downloads + verifies the APK; the UI then calls the activity to install it.
#[tauri::command]
async fn update_install(app: AppHandle, pending: State<'_, update::Pending>) -> R<()> {
    update::install(&app, &pending).await
}

// ── desktop tray ──

#[cfg(desktop)]
fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[cfg(desktop)]
fn build_tray(app: &tauri::App, state: Arc<AppState>) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let open = MenuItem::with_id(app, "open", "Otvori dnevnikd", true, None::<&str>)?;
    let check = MenuItem::with_id(app, "check", "Provjeri nove ocjene", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Izlaz", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &check, &sep, &quit])?;
    let mut tray = TrayIconBuilder::with_id("main").tooltip("dnevnikd").menu(&menu).show_menu_on_left_click(false);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(move |app, ev| match ev.id.as_ref() {
        "open" => show_main(app),
        "check" => {
            let (app, state) = (app.clone(), state.clone());
            tauri::async_runtime::spawn(async move {
                match alerts::check_and_notify(&app, &state).await {
                    Ok(f) if f.is_empty() => alerts::notify(&app, "dnevnikd", "Nema novih ocjena."),
                    Ok(_) => {}
                    Err(e) => alerts::notify(&app, "dnevnikd", &format!("Provjera nije uspjela: {e}")),
                }
            });
        }
        "quit" => app.exit(0),
        _ => {}
    })
    .on_tray_icon_event(|tray, ev| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
            show_main(tray.app_handle());
        }
    })
    .build(app)?;
    jlog!(info, "core", "tray icon ready");
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .on_window_event(|window, event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            let state = window.state::<Arc<AppState>>();
            if alerts::load_settings(&state.data_dir).close_to_tray {
                api.prevent_close();
                let _ = window.hide();
                jlog!(info, "core", "window hidden to tray; grade checks keep running");
            }
        }
    });
    builder
        .setup(|app| {
            log::attach(app.handle().clone());
            jlog!(info, "core", "dnevnikd {} starting ({} {})", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
            secrets::init();
            let data_dir = app.path().app_data_dir()?;
            let _ = std::fs::create_dir_all(&data_dir);
            jlog!(info, "core", "data dir resolved ({} files)", std::fs::read_dir(&data_dir).map(|d| d.count()).unwrap_or(0));
            let state = AppState::shared(data_dir);
            app.manage(state.clone());
            app.manage(update::Pending::default());

            #[cfg(desktop)]
            {
                build_tray(app, state.clone())?;
                alerts::spawn_loop(app.handle().clone(), state.clone());
                let s = alerts::load_settings(&state.data_dir);
                jlog!(info, "alerts", "grade checks {}", if s.alerts { format!("every {} min", s.interval_min) } else { "off".into() });
            }

            // One window for both desktop and Android (mobile has no second windows).
            // The Microsoft login loads in it; we catch the redirect back to Edukom here.
            let handle = app.handle().clone();
            let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .on_navigation(move |url| auth::on_navigation(&handle, url));
            #[cfg(desktop)]
            let builder = builder
                .title("dnevnikd")
                .inner_size(1120.0, 740.0)
                .min_inner_size(360.0, 560.0);
            builder.build()?;
            jlog!(info, "core", "webview created, loading UI");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            session_status,
            login_start,
            logout,
            cache_get,
            log_backlog,
            log_ui,
            account,
            dashboard,
            grades,
            subject_detail,
            subject_stats,
            absences,
            schedule,
            get_settings,
            set_settings,
            check_now,
            test_alert,
            save_png,
            update_check,
            update_install
        ])
        .run(tauri::generate_context!())
        .expect("error while running dnevnikd");
}
