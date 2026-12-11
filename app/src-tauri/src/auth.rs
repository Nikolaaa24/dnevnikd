//! Login the same way ucenik.edukom.org does it:
//! Microsoft auth code + PKCE (Edukom's own app registration) -> Graph token + id token
//! -> POST /api/MicrosoftAuthentication/Login -> Edukom JWT (15 min) + Edukom refresh token.
//! Renewal like the website: POST /api/Authentication/refreshtoken. If that fails, fall back to
//! refreshing the Microsoft token (SPA refresh tokens live ~24 h) and logging in to Edukom again.
//! Tokens are persisted only in the OS secret store (see secrets.rs).

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Mutex as StdMutex,
    time::{SystemTime, UNIX_EPOCH},
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{jlog, secrets, widget::Widget};
use shared::{SessionStatus, NOT_LOGGED_IN, OFFLINE};
use tauri::{AppHandle, Manager, Url};
use tokio::sync::Mutex;

pub const TENANT: &str = "c044e9b9-5738-429d-9aa8-988e602dc6cc";
pub const CLIENT_ID: &str = "e2c09592-752d-4cf4-b3da-26bd6d3e2207";
pub const ORIGIN: &str = "https://ucenik.edukom.org";
const REDIRECT: &str = "https://ucenik.edukom.org/";
const REDIRECT_HOST: &str = "ucenik.edukom.org";
// Same scopes the website asks for (Microsoft only issues what the app registration allows).
const SCOPE: &str = "Files.Read Files.Read.All openid profile Team.ReadBasic.All TeamSettings.ReadWrite.All \
User.Read User.Read.All email Team.Create Calendars.Read Calendars.ReadWrite Files.ReadWrite.All offline_access";

#[derive(Default)]
pub struct Session {
    pub ms_access: String,
    pub ms_refresh: String,
    pub ms_id_token: String,
    pub ms_exp: i64,
    pub edukom_access: String,
    pub edukom_refresh: String,
    pub edukom_exp: i64,
}

/// Format of the plain-text file older builds wrote; read once for migration, then deleted.
#[derive(Deserialize)]
struct LegacySaved {
    ms_refresh: String,
}

struct Pending {
    verifier: String,
    state: String,
}

pub struct AppState {
    pub http: reqwest::Client,
    pub data_dir: PathBuf,
    pub widget: Widget,
    session: Mutex<Option<Session>>,
    pending: StdMutex<Option<Pending>>,
    app_url: StdMutex<Option<Url>>,
    last_error: StdMutex<Option<String>>,
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

const NET_PREFIX: &str = "Mrežna greška";

pub fn net(e: reqwest::Error) -> String {
    format!("{NET_PREFIX}: {e}")
}

/// Couldn't reach the server (as opposed to the server refusing us).
pub fn is_net(e: &str) -> bool {
    e.starts_with(NET_PREFIX) || e == OFFLINE
}

/// Payload of a JWT, without verifying it (we only read our own token's claims).
pub fn jwt_claims(token: &str) -> Option<serde_json::Value> {
    let payload = token.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    serde_json::from_slice(&bytes).ok()
}

static SHARED: std::sync::OnceLock<std::sync::Arc<AppState>> = std::sync::OnceLock::new();

impl AppState {
    /// One state per process: the UI and the Android background worker must not refresh
    /// tokens independently (Edukom rotates refresh tokens, two copies would log us out).
    pub fn shared(data_dir: PathBuf) -> std::sync::Arc<AppState> {
        SHARED.get_or_init(|| std::sync::Arc::new(AppState::new(data_dir))).clone()
    }

    #[allow(dead_code)] // used by the Android worker
    pub fn existing() -> Option<std::sync::Arc<AppState>> {
        SHARED.get().cloned()
    }

    fn new(data_dir: PathBuf) -> Self {
        // Migrate the plain-text session file of earlier builds into the secret store, then delete it.
        let legacy = data_dir.join("session.json");
        if let Some(old) = std::fs::read(&legacy).ok().and_then(|b| serde_json::from_slice::<LegacySaved>(&b).ok()) {
            secrets::set(secrets::MS_REFRESH, &old.ms_refresh);
            jlog!(info, "auth", "migrated legacy session.json into the secret store");
        }
        let _ = std::fs::remove_file(&legacy);

        let session = Session {
            ms_refresh: secrets::get(secrets::MS_REFRESH).unwrap_or_default(),
            edukom_access: secrets::get(secrets::EDUKOM_ACCESS).unwrap_or_default(),
            edukom_refresh: secrets::get(secrets::EDUKOM_REFRESH).unwrap_or_default(),
            ..Default::default()
        };
        let found = [!session.ms_refresh.is_empty(), !session.edukom_access.is_empty(), !session.edukom_refresh.is_empty()]
            .iter()
            .filter(|b| **b)
            .count();
        jlog!(info, "secrets", "restored {found}/3 secrets (ms_refresh, edukom_access, edukom_refresh)");
        let session = (!session.ms_refresh.is_empty() || !session.edukom_refresh.is_empty()).then_some(session);
        if session.is_none() {
            jlog!(info, "auth", "no saved session, login required");
        }
        let http = reqwest::Client::builder()
            .cookie_store(true)
            .user_agent("dnevnikd/0.1")
            .connect_timeout(std::time::Duration::from_secs(8))
            .timeout(std::time::Duration::from_secs(25))
            .build()
            .expect("http client");
        jlog!(info, "http", "client ready (rustls, cookies on, connect timeout 8 s)");
        Self {
            http,
            widget: Widget::load(&data_dir),
            data_dir,
            session: Mutex::new(session),
            pending: StdMutex::new(None),
            app_url: StdMutex::new(None),
            last_error: StdMutex::new(None),
        }
    }

    pub fn set_app_url(&self, url: Url) {
        *self.app_url.lock().unwrap() = Some(url);
    }

    /// Called with the session lock held, so the store never sees concurrent writes.
    fn save(&self, s: &Session) {
        secrets::set(secrets::MS_REFRESH, &s.ms_refresh);
        secrets::set(secrets::EDUKOM_ACCESS, &s.edukom_access);
        secrets::set(secrets::EDUKOM_REFRESH, &s.edukom_refresh);
    }

    fn forget(&self) {
        secrets::clear();
    }

    pub async fn status(&self) -> SessionStatus {
        let error = self.last_error.lock().unwrap().take();
        match self.tokens().await {
            Ok(_) => SessionStatus { logged_in: true, offline: false, error },
            Err(e) if is_net(&e) => {
                jlog!(warn, "auth", "server unreachable, starting in offline mode (cached data)");
                SessionStatus { logged_in: true, offline: true, error }
            }
            Err(_) => SessionStatus { logged_in: false, offline: false, error },
        }
    }

    /// Valid (edukom bearer, microsoft token), renewing when needed.
    pub async fn tokens(&self) -> Result<(String, String), String> {
        let mut guard = self.session.lock().await;
        let s = guard.as_mut().ok_or(NOT_LOGGED_IN)?;
        let t = now();
        if s.edukom_exp == 0 && !s.edukom_access.is_empty() {
            s.edukom_exp = jwt_exp(&s.edukom_access).unwrap_or(0);
            let left = s.edukom_exp - t;
            if left > 0 {
                jlog!(info, "auth", "edukom jwt valid for {left} s");
            } else {
                jlog!(info, "auth", "edukom jwt expired {} s ago", -left);
            }
        }

        // Keep the Microsoft token fresh while its refresh token lives (~24 h); the website sends it
        // with every call. Once it's dead we carry on with Edukom's own refresh token.
        if s.ms_exp - 60 <= t && !s.ms_refresh.is_empty() {
            jlog!(info, "auth", "POST login.microsoftonline.com/…/oauth2/v2.0/token (grant=refresh_token)");
            let refresh = s.ms_refresh.clone();
            match ms_token(&self.http, &[("grant_type", "refresh_token"), ("refresh_token", &refresh)]).await {
                Ok(tok) => {
                    s.apply_ms(tok);
                    jlog!(ok, "auth", "microsoft token renewed, valid {} s", s.ms_exp - t);
                    self.save(s);
                }
                Err(e) if is_net(&e) => {
                    jlog!(warn, "auth", "microsoft unreachable: {e}");
                    return Err(OFFLINE.into());
                }
                Err(e) => {
                    jlog!(warn, "auth", "microsoft refresh refused ({e}); continuing with edukom refresh token");
                    s.ms_refresh.clear();
                    self.save(s);
                }
            }
        }

        if s.edukom_exp - 60 <= t {
            let mut renewed = false;
            if !s.edukom_refresh.is_empty() && !s.edukom_access.is_empty() {
                jlog!(info, "auth", "POST /api/Authentication/refreshtoken");
                match edukom_refresh(&self.http, s).await {
                    Ok(()) => {
                        jlog!(ok, "auth", "edukom jwt renewed, valid {} s", s.edukom_exp - t);
                        renewed = true;
                    }
                    Err(e) if is_net(&e) => {
                        jlog!(warn, "auth", "edukom unreachable: {e}");
                        return Err(OFFLINE.into());
                    }
                    Err(e) => jlog!(warn, "auth", "edukom refresh refused: {e}"),
                }
            }
            if !renewed && s.ms_exp - 60 > t && !s.ms_id_token.is_empty() {
                jlog!(info, "auth", "POST /api/MicrosoftAuthentication/Login (fallback)");
                if let Err(e) = edukom_login(&self.http, s).await {
                    return Err(if is_net(&e) { OFFLINE.into() } else { e });
                }
                jlog!(ok, "auth", "edukom login ok");
                renewed = true;
            }
            if !renewed {
                jlog!(err, "auth", "session cannot be renewed, login required");
                *guard = None;
                self.forget();
                *self.last_error.lock().unwrap() = Some("Sesija je istekla, prijavi se ponovo.".into());
                return Err(NOT_LOGGED_IN.into());
            }
            self.save(s);
        }
        Ok((s.edukom_access.clone(), s.ms_access.clone()))
    }

    /// Edukom answered 401: force a fresh Edukom login on the next call.
    pub async fn expire_edukom(&self) {
        if let Some(s) = self.session.lock().await.as_mut() {
            s.edukom_exp = 1; // in the past; 0 would mean "unknown, read it from the JWT"
        }
    }

    pub async fn edukom_claims(&self) -> Result<serde_json::Value, String> {
        let (bearer, _) = self.tokens().await?;
        jwt_claims(&bearer).ok_or_else(|| "Neispravan Edukom token".into())
    }

    pub async fn logout(&self) {
        let s = self.session.lock().await.take();
        self.forget();
        crate::cache::clear(&self.data_dir);
        self.widget.clear(&self.data_dir);
        crate::alerts::forget(&self.data_dir);
        jlog!(info, "auth", "logged out; secrets, cache and widget snapshot removed");
        if let Some(s) = s {
            if !s.edukom_access.is_empty() {
                let _ = self
                    .http
                    .post(format!("{ORIGIN}/api/Authentication/Revoke"))
                    .bearer_auth(&s.edukom_access)
                    .header("MicrosoftToken", &s.ms_access)
                    .json(&serde_json::json!({ "refreshToken": s.edukom_refresh, "accessToken": s.edukom_access }))
                    .send()
                    .await;
            }
        }
    }

    fn go_home(&self, app: &AppHandle) {
        let url = self.app_url.lock().unwrap().clone();
        jlog!(info, "auth", "returning to app ({})", url.as_ref().map(|u| u.origin().ascii_serialization()).unwrap_or_default());
        if let (Some(url), Some(win)) = (url, app.get_webview_window("main")) {
            if let Err(e) = win.navigate(url) {
                jlog!(err, "auth", "navigate back failed: {e}");
            }
        }
    }
}

impl Session {
    fn apply_ms(&mut self, tok: MsToken) {
        self.ms_access = tok.access_token;
        if let Some(r) = tok.refresh_token {
            self.ms_refresh = r;
        }
        if let Some(id) = tok.id_token {
            self.ms_id_token = id;
        }
        self.ms_exp = now() + tok.expires_in;
    }

    fn apply_edukom(&mut self, t: EdukomTokens) {
        self.edukom_exp = jwt_exp(&t.access_token).unwrap_or_else(|| now() + 600);
        self.edukom_access = t.access_token;
        if let Some(r) = t.refresh_token.filter(|r| !r.is_empty()) {
            self.edukom_refresh = r;
        }
    }
}

#[derive(Deserialize)]
struct MsToken {
    access_token: String,
    refresh_token: Option<String>,
    id_token: Option<String>,
    expires_in: i64,
}

#[derive(Deserialize)]
struct MsError {
    error: String,
    error_description: Option<String>,
}

async fn ms_token(http: &reqwest::Client, extra: &[(&str, &str)]) -> Result<MsToken, String> {
    let mut form = vec![("client_id", CLIENT_ID), ("scope", SCOPE)];
    form.extend_from_slice(extra);
    // Edukom's redirect URI is registered as SPA: Microsoft requires a matching Origin header.
    let r = http
        .post(format!("https://login.microsoftonline.com/{TENANT}/oauth2/v2.0/token"))
        .header("Origin", ORIGIN)
        .form(&form)
        .send()
        .await
        .map_err(net)?;
    let status = r.status();
    let text = r.text().await.map_err(net)?;
    if !status.is_success() {
        let msg = serde_json::from_str::<MsError>(&text)
            .map(|e| {
                let d = e.error_description.unwrap_or_default();
                format!("{}: {}", e.error, d.lines().next().unwrap_or(""))
            })
            .unwrap_or_else(|_| status.to_string());
        return Err(format!("Microsoft: {msg}"));
    }
    serde_json::from_str(&text).map_err(|e| format!("Microsoft odgovor: {e}"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EdukomTokens {
    access_token: String,
    refresh_token: Option<String>,
}

async fn edukom_login(http: &reqwest::Client, s: &mut Session) -> Result<(), String> {
    let r = http
        .post(format!("{ORIGIN}/api/MicrosoftAuthentication/Login"))
        .header("Origin", ORIGIN)
        .json(&serde_json::json!({ "IdToken": s.ms_id_token, "accessToken": s.ms_access }))
        .send()
        .await
        .map_err(net)?;
    if !r.status().is_success() {
        return Err(format!("Edukom prijava nije uspjela ({})", r.status()));
    }
    let t: EdukomTokens = r.json().await.map_err(|e| format!("Edukom odgovor: {e}"))?;
    s.apply_edukom(t);
    Ok(())
}

/// What the website does on a 401: trade the expired JWT + refresh token for new ones.
async fn edukom_refresh(http: &reqwest::Client, s: &mut Session) -> Result<(), String> {
    let r = http
        .post(format!("{ORIGIN}/api/Authentication/refreshtoken"))
        .header("Origin", ORIGIN)
        .bearer_auth(&s.edukom_access)
        .header("MicrosoftToken", &s.ms_access)
        .json(&serde_json::json!({
            "refreshToken": s.edukom_refresh,
            "accessToken": s.edukom_access,
            "selectedRole": null,
            "globalFilters": null,
        }))
        .send()
        .await
        .map_err(net)?;
    if !r.status().is_success() {
        return Err(format!("status {}", r.status()));
    }
    let t: EdukomTokens = r.json().await.map_err(|e| format!("Edukom odgovor: {e}"))?;
    s.apply_edukom(t);
    Ok(())
}

fn jwt_exp(token: &str) -> Option<i64> {
    jwt_claims(token)?.get("exp")?.as_i64()
}

/// Sends the main window to Microsoft's login page.
pub fn start_login(app: &AppHandle) -> Result<(), String> {
    let verifier = b64(&rand::random::<[u8; 32]>());
    let challenge = b64(&Sha256::digest(verifier.as_bytes()));
    let state = b64(&rand::random::<[u8; 16]>());
    let url = Url::parse_with_params(
        &format!("https://login.microsoftonline.com/{TENANT}/oauth2/v2.0/authorize"),
        &[
            ("client_id", CLIENT_ID),
            ("response_type", "code"),
            ("redirect_uri", REDIRECT),
            ("response_mode", "query"),
            ("scope", SCOPE),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("prompt", "select_account"),
        ],
    )
    .map_err(|e| e.to_string())?;
    let st = app.state::<std::sync::Arc<AppState>>();
    *st.pending.lock().unwrap() = Some(Pending { verifier, state });
    *st.last_error.lock().unwrap() = None;
    let win = app.get_webview_window("main").ok_or("Nema glavnog prozora")?;
    // Remember where the app lives (dev server or bundled assets) so we can come back after login.
    // Taken here, not at window creation: right after creation the URL can still be about:blank.
    let here = win.url().map_err(|e| e.to_string())?;
    jlog!(info, "auth", "opening Microsoft sign-in (auth code + PKCE S256)");
    st.set_app_url(here);
    win.navigate(url).map_err(|e| e.to_string())
}

/// Called for every navigation of the main window. Blocks the redirect to Edukom,
/// finishes the login in Rust, then returns the window to the app.
pub fn on_navigation(app: &AppHandle, url: &Url) -> bool {
    if url.host_str() != Some(REDIRECT_HOST) {
        return true;
    }
    jlog!(info, "auth", "caught redirect to {REDIRECT_HOST}, exchanging code");
    let app = app.clone();
    let url = url.clone();
    tauri::async_runtime::spawn(async move {
        let st = app.state::<std::sync::Arc<AppState>>();
        match finish_login(&st, &url).await {
            Ok(()) => jlog!(ok, "auth", "login complete, session stored"),
            Err(e) => {
                jlog!(err, "auth", "login failed: {e}");
                *st.last_error.lock().unwrap() = Some(e);
            }
        }
        st.go_home(&app);
    });
    false
}

fn params(url: &Url) -> HashMap<String, String> {
    let mut p: HashMap<String, String> = url.query_pairs().into_owned().collect();
    if let Some(frag) = url.fragment() {
        p.extend(url::form_urlencoded::parse(frag.as_bytes()).into_owned());
    }
    p
}

async fn finish_login(st: &AppState, url: &Url) -> Result<(), String> {
    let p = params(url);
    if let Some(err) = p.get("error") {
        let d = p.get("error_description").map(String::as_str).unwrap_or("");
        return Err(format!("Microsoft: {err} {}", d.lines().next().unwrap_or("")));
    }
    let code = p.get("code").ok_or("Microsoft nije vratio kod za prijavu")?;
    let pending = st.pending.lock().unwrap().take().ok_or("Prijava nije započeta iz aplikacije")?;
    if p.get("state") != Some(&pending.state) {
        return Err("Neispravan odgovor prijave (state)".into());
    }
    let tok = ms_token(
        &st.http,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", &pending.verifier),
            ("redirect_uri", REDIRECT),
        ],
    )
    .await?;
    let mut s = Session::default();
    s.apply_ms(tok);
    edukom_login(&st.http, &mut s).await?;
    st.save(&s);
    *st.session.lock().await = Some(s);
    Ok(())
}
