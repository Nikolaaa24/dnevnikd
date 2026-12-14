//! Entry point for the Android background worker (GradeWorker.kt -> Native.checkGrades).
//! It may run in a process where the UI never started, so it opens the keystore with the
//! context it is given instead of relying on ndk-context (which Tauri initializes only
//! when the activity starts, and which aborts if initialized twice).

use std::path::PathBuf;

use jni::objects::{JObject, JString};
use jni::sys::jstring;
use jni::JNIEnv;

use crate::{alerts, auth::AppState, jlog};

fn run(env: &mut JNIEnv, context: &JObject, dir: PathBuf) -> Result<String, String> {
    let state = match AppState::existing() {
        Some(s) => s,
        None => {
            let ctx = android_native_keyring_store::AndroidContext::new(env, context).map_err(|e| e.to_string())?;
            let store = android_native_keyring_store::Store::new_with_context(
                ctx,
                android_native_keyring_store::by_store::store::StoreConfig::default(),
            )
            .map_err(|e| e.to_string())?;
            keyring_core::set_default_store(store);
            jlog!(info, "secrets", "background worker opened Android Keystore");
            AppState::shared(dir)
        }
    };
    let fresh = tauri::async_runtime::block_on(alerts::check(&state))?;
    // keep the timetable widgets current (new week, changes) without opening the app
    if state.widget.schedule_age() > 3600 {
        tauri::async_runtime::block_on(crate::widget::refresh_schedule(&state, &[0, 1]));
    }
    serde_json::to_string(&fresh).map_err(|e| e.to_string())
}

/// Returns a JSON array of new grades, or `{"error": "..."}`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_dnevnikd_app_Native_checkGrades<'a>(
    mut env: JNIEnv<'a>,
    _this: JObject<'a>,
    context: JObject<'a>,
    data_dir: JString<'a>,
) -> jstring {
    let dir: String = env.get_string(&data_dir).map(Into::into).unwrap_or_default();
    let out = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&mut env, &context, PathBuf::from(dir)))) {
        Ok(Ok(json)) => json,
        Ok(Err(e)) => serde_json::json!({ "error": e }).to_string(),
        Err(_) => r#"{"error":"panic"}"#.to_string(),
    };
    env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}
