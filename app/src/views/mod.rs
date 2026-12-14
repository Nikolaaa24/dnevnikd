pub mod absences;
pub mod boot;
pub mod grades;
pub mod login;
pub mod overview;
pub mod report;
pub mod schedule;
pub mod settings;
pub mod update;

use std::future::Future;

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::de::DeserializeOwned;
use shared::{NOT_LOGGED_IN, OFFLINE};

use crate::api;
use crate::app::Auth;

/// Cached data younger than this is shown without a new request.
const FRESH_SECS: i64 = 90;

pub type Loaded<T> = ReadSignal<Option<Result<T, String>>>;

/// App-wide network state: `Some(ts)` while screens show cached data from `ts` (unix s).
#[derive(Clone, Copy)]
pub struct Net {
    pub stale_since: RwSignal<Option<i64>>,
    /// js ms timestamp; until then always ask Edukom (pull to refresh)
    pub force_until: RwSignal<f64>,
    /// bumped on refresh to re-mount the current screen
    pub epoch: RwSignal<u32>,
}

/// Cache first (instant, works offline), then the live call replaces it.
/// Offline with a cache: keep the cached data and flag the app as offline.
pub fn load_into<T, F>(key: String, fut: F, w: WriteSignal<Option<Result<T, String>>>)
where
    T: Clone + Send + Sync + DeserializeOwned + 'static,
    F: Future<Output = Result<T, String>> + 'static,
{
    let set_auth = use_context::<WriteSignal<Auth>>();
    let net = use_context::<Net>();
    spawn_local(async move {
        let cached = api::cache_get::<T>(&key).await;
        let cached_ts = cached.as_ref().map(|c| c.ts);
        if let Some(c) = cached {
            w.try_set(Some(Ok(c.data)));
            // just fetched (e.g. by the boot prefetch): don't ask Edukom again
            let forced = net.map(|n| js_sys::Date::now() < n.force_until.get_untracked()).unwrap_or(false);
            if !forced && (js_sys::Date::now() / 1000.0) as i64 - c.ts < FRESH_SECS {
                return;
            }
        }
        match fut.await {
            Ok(v) => {
                w.try_set(Some(Ok(v)));
                if let Some(n) = net {
                    n.stale_since.try_set(None);
                }
            }
            Err(e) if e == NOT_LOGGED_IN => {
                if let Some(s) = set_auth {
                    s.try_set(Auth::Out);
                }
                w.try_set(Some(Err(e)));
            }
            Err(e) => match (cached_ts, net) {
                (Some(ts), Some(n)) => {
                    // keep showing the cache; remember the oldest data on screen
                    n.stale_since.try_update(|s| *s = Some(s.map_or(ts, |old| old.min(ts))));
                }
                _ => {
                    let msg = if e == OFFLINE { "Nema mreže, a ovo još nije sačuvano.".to_string() } else { e };
                    w.try_set(Some(Err(msg)));
                }
            },
        }
    });
}

/// `load_into` with its own signal.
pub fn fetch_cached<T, F>(key: impl Into<String>, fut: F) -> Loaded<T>
where
    T: Clone + Send + Sync + DeserializeOwned + 'static,
    F: Future<Output = Result<T, String>> + 'static,
{
    let (r, w) = signal(None);
    load_into(key.into(), fut, w);
    r
}

/// Loading / error / content for a `Loaded` signal.
pub fn show<T, V>(data: Loaded<T>, f: impl Fn(T) -> V + Send + Sync + 'static) -> impl IntoView
where
    T: Clone + Send + Sync + 'static,
    V: IntoView + 'static,
{
    move || match data.get() {
        None => view! { <div class="dzn-empty">"Učitavanje"<span class="dzn-blink">"_"</span></div> }.into_any(),
        Some(Err(e)) if e == NOT_LOGGED_IN => view! { <div class="dzn-empty">"Prijava je istekla"</div> }.into_any(),
        Some(Err(e)) => view! { <p class="dzn-error">{e}</p> }.into_any(),
        Some(Ok(v)) => f(v).into_any(),
    }
}

/// A grade value coloured by its number.
pub fn grade_class(v: Option<u8>) -> String {
    format!("gv grade-{}", v.unwrap_or(0))
}

pub fn fmt_avg(a: Option<f32>) -> String {
    a.map(|a| format!("{a:.2}")).unwrap_or_else(|| "—".into())
}

/// Unix seconds -> "21:42, 10.12."
pub fn fmt_ts(ts: i64) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ts as f64 * 1000.0));
    format!("{:02}:{:02}, {}.{}.", d.get_hours(), d.get_minutes(), d.get_date(), d.get_month() + 1)
}

/// The `<d_>` mark.
#[component]
pub fn Logo() -> impl IntoView {
    view! { <span class="logo">"<d"<span class="logo-cursor">"_"</span>">"</span> }
}

/// Ember ring showing an average on the 1–5 scale.
#[component]
pub fn AvgRing(avg: Option<f32>, #[prop(into)] label: String) -> impl IntoView {
    const C: f32 = 207.35; // 2πr, r = 33
    let frac = avg.map(|a| ((a - 1.0) / 4.0).clamp(0.0, 1.0)).unwrap_or(0.0);
    view! {
        <div class="ring-wrap">
            <div class="dzn-ring ring-big">
                <svg viewBox="0 0 74 74">
                    <circle class="track" cx="37" cy="37" r="33"></circle>
                    <circle class="fill" cx="37" cy="37" r="33" stroke-dasharray=C.to_string() stroke-dashoffset=(C * (1.0 - frac)).to_string()></circle>
                </svg>
                <span class="dzn-ring-val">{fmt_avg(avg)}</span>
            </div>
            <div class="dzn-ring-label">{label}</div>
        </div>
    }
}

/// Opens the subject panel (grades, predictions, absences) over any screen: `open("Matematika")`.
#[derive(Clone, Copy)]
pub struct SubjectSheet(pub RwSignal<Option<String>>);

impl SubjectSheet {
    pub fn open(&self, course: &str) {
        self.0.set(Some(course.to_string()));
    }
}

/// Phone-sized viewport (same breakpoint as the CSS).
pub fn is_phone() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(max-width: 760px)").ok().flatten())
        .is_some_and(|m| m.matches())
}

/// Click handler that opens `course` in the subject panel (no-op outside the shell).
pub fn open_subject(course: &str) -> impl Fn(web_sys::MouseEvent) + Clone + 'static {
    let sheet = use_context::<SubjectSheet>();
    let course = course.to_string();
    move |_| {
        if let Some(s) = sheet {
            s.open(&course);
        }
    }
}

/// The user's vladanje steps from settings (defaults until loaded, or in the browser).
pub fn conduct_steps() -> ReadSignal<[i64; 4]> {
    let (r, w) = signal(shared::CONDUCT_STEPS);
    spawn_local(async move {
        if let Ok(i) = api::get_settings().await {
            w.try_set(i.settings.conduct_steps);
        }
    });
    r
}

/// Local `(YYYY-MM-DD, HH:MM)`, refreshed every 30 s while the calling view is mounted,
/// so "now" / "next" lesson markers move on their own.
pub fn clock() -> ReadSignal<(String, String)> {
    use wasm_bindgen::{closure::Closure, JsCast};
    fn read() -> (String, String) {
        let d = js_sys::Date::new_0();
        (
            format!("{:04}-{:02}-{:02}", d.get_full_year(), d.get_month() + 1, d.get_date()),
            format!("{:02}:{:02}", d.get_hours(), d.get_minutes()),
        )
    }
    let (now, set_now) = signal(read());
    let tick = Closure::<dyn FnMut()>::new(move || {
        let t = read();
        if now.try_get_untracked().is_some_and(|n| n != t) {
            set_now.set(t);
        }
    });
    let handle = web_sys::window()
        .and_then(|w| w.set_interval_with_callback_and_timeout_and_arguments_0(tick.as_ref().unchecked_ref(), 30_000).ok());
    tick.forget();
    on_cleanup(move || {
        if let (Some(w), Some(h)) = (web_sys::window(), handle) {
            w.clear_interval_with_handle(h);
        }
    });
    now
}
