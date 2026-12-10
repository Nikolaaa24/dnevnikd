//! Self-update without an app store, from GitHub releases.
//!
//! Every release carries a `latest.json` (made by release.ps1, Tauri's static updater format):
//! `{version, notes, pub_date, platforms: {"windows-x86_64": {url, signature}, "android-aarch64": …}}`.
//! Its URL is `plugins.updater.endpoints[0]` in tauri.conf.json (…/releases/latest/download/latest.json).
//! Every file is signed with the dnevnikd updater key (`cargo tauri signer`); the public key is
//! `plugins.updater.pubkey` in tauri.conf.json.
//!
//! - Windows: tauri-plugin-updater downloads the signed NSIS installer and runs it.
//! - Android: we download the APK, verify the same minisign signature, and the activity
//!   (AndroidBridge.installUpdate) hands it to the system installer, which asks the user.

use std::sync::Mutex;

use shared::{UpdateInfo, UpdateProgress};
use tauri::{AppHandle, Emitter};

use crate::jlog;

pub fn current() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// `plugins.updater.<key>` from tauri.conf.json.
#[cfg(not(desktop))]
fn updater_conf(app: &AppHandle, key: &str) -> Option<serde_json::Value> {
    app.config().plugins.0.get("updater")?.get(key).cloned()
}

/// The update found by the last check, kept for install.
#[derive(Default)]
pub struct Pending {
    #[cfg(desktop)]
    desktop: Mutex<Option<tauri_plugin_updater::Update>>,
    #[cfg(not(desktop))]
    mobile: Mutex<Option<MobileUpdate>>,
}

fn progress(app: &AppHandle, done: u64, total: Option<u64>) {
    let _ = app.emit("update-progress", UpdateProgress { done, total });
}

// ── desktop ──

#[cfg(desktop)]
pub async fn check(app: &AppHandle, pending: &Pending) -> Result<Option<UpdateInfo>, String> {
    use tauri_plugin_updater::UpdaterExt;
    let updater = app.updater().map_err(|e| e.to_string())?;
    jlog!(info, "update", "checking GitHub releases (current {})", current());
    let found = updater.check().await.map_err(|e| {
        jlog!(warn, "update", "check failed: {e}");
        e.to_string()
    })?;
    let info = found.as_ref().map(|u| UpdateInfo { version: u.version.clone(), current: current(), notes: u.body.clone(), size: None });
    match &info {
        Some(i) => jlog!(ok, "update", "version {} available", i.version),
        None => jlog!(ok, "update", "up to date"),
    }
    *pending.desktop.lock().unwrap() = found;
    Ok(info)
}

#[cfg(desktop)]
pub async fn install(app: &AppHandle, pending: &Pending) -> Result<(), String> {
    let update = pending.desktop.lock().unwrap().take().ok_or("Prvo provjeri ažuriranja.")?;
    jlog!(info, "update", "downloading {}", update.version);
    let mut done = 0u64;
    let a = app.clone();
    update
        .download_and_install(
            move |chunk, total| {
                done += chunk as u64;
                progress(&a, done, total);
            },
            || jlog!(ok, "update", "signature ok, starting installer"),
        )
        .await
        .map_err(|e| {
            jlog!(err, "update", "install failed: {e}");
            e.to_string()
        })?;
    // NSIS passive mode closes the app itself; restart in case it didn't
    app.restart();
}

// ── Android ──

#[cfg(not(desktop))]
#[derive(Clone)]
struct MobileUpdate {
    version: String,
    url: String,
    signature: String,
}

#[cfg(not(desktop))]
#[derive(serde::Deserialize)]
struct Latest {
    version: String,
    notes: Option<String>,
    platforms: std::collections::HashMap<String, LatestFile>,
}

#[cfg(not(desktop))]
#[derive(serde::Deserialize)]
struct LatestFile {
    url: String,
    signature: String,
}

/// "0.10.2" > "0.9.9"; pre-release suffixes ignored.
#[cfg(not(desktop))]
fn newer(candidate: &str, current: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> {
        v.trim().trim_start_matches('v').split(['-', '+']).next().unwrap_or("").split('.').map(|p| p.parse().unwrap_or(0)).collect()
    };
    let (mut a, mut b) = (parse(candidate), parse(current));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

#[cfg(not(desktop))]
fn http() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("dnevnikd/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(10))
        .build()
        .expect("http client")
}

#[cfg(not(desktop))]
pub async fn check(app: &AppHandle, pending: &Pending) -> Result<Option<UpdateInfo>, String> {
    let url = updater_conf(app, "endpoints")
        .and_then(|e| e.get(0)?.as_str().map(String::from))
        .ok_or("Ažuriranja nisu podešena.")?;
    jlog!(info, "update", "checking GitHub releases (current {})", current());
    let r = http().get(&url).send().await.map_err(|e| format!("Mrežna greška: {e}"))?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        jlog!(ok, "update", "no release published yet");
        return Ok(None);
    }
    if !r.status().is_success() {
        return Err(format!("GitHub: {}", r.status()));
    }
    let latest: Latest = r.json().await.map_err(|e| format!("latest.json: {e}"))?;
    let file = latest.platforms.into_iter().find(|(k, _)| k.starts_with("android")).map(|(_, f)| f);
    let (true, Some(file)) = (newer(&latest.version, &current()), file) else {
        jlog!(ok, "update", "up to date");
        *pending.mobile.lock().unwrap() = None;
        return Ok(None);
    };
    jlog!(ok, "update", "version {} available", latest.version);
    let info = UpdateInfo { version: latest.version.clone(), current: current(), notes: latest.notes, size: None };
    *pending.mobile.lock().unwrap() = Some(MobileUpdate { version: latest.version, url: file.url, signature: file.signature });
    Ok(Some(info))
}

/// minisign check with the updater public key (same scheme as tauri-plugin-updater).
#[cfg(not(desktop))]
fn verify(app: &AppHandle, data: &[u8], signature_b64: &str) -> Result<(), String> {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD;
    let pubkey = updater_conf(app, "pubkey").and_then(|p| p.as_str().map(String::from)).ok_or("nema javnog ključa")?;
    let pk_text = String::from_utf8(b64.decode(&pubkey).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let sig_text = String::from_utf8(b64.decode(signature_b64.trim()).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let pk = minisign_verify::PublicKey::decode(&pk_text).map_err(|e| e.to_string())?;
    let sig = minisign_verify::Signature::decode(&sig_text).map_err(|e| e.to_string())?;
    pk.verify(data, &sig, true).map_err(|_| "Potpis ažuriranja nije ispravan.".to_string())
}

/// Downloads and verifies the APK into `<cache>/update/dnevnikd-update.apk`; the UI then asks
/// the activity to install it.
#[cfg(not(desktop))]
pub async fn install(app: &AppHandle, pending: &Pending) -> Result<(), String> {
    use tauri::Manager;
    let u = pending.mobile.lock().unwrap().clone().ok_or("Prvo provjeri ažuriranja.")?;
    jlog!(info, "update", "downloading {}", u.version);
    let mut r = http().get(&u.url).send().await.map_err(|e| format!("Mrežna greška: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("Preuzimanje: {}", r.status()));
    }
    let total = r.content_length();
    let mut data = Vec::with_capacity(total.unwrap_or(0) as usize);
    while let Some(chunk) = r.chunk().await.map_err(|e| format!("Mrežna greška: {e}"))? {
        data.extend_from_slice(&chunk);
        progress(app, data.len() as u64, total);
    }
    verify(app, &data, &u.signature).inspect_err(|e| jlog!(err, "update", "{e}"))?;
    jlog!(ok, "update", "signature ok ({:.1} MB)", data.len() as f64 / 1_048_576.0);
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("update");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("dnevnikd-update.apk"), &data).map_err(|e| e.to_string())?;
    Ok(())
}
