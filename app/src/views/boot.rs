//! Boot screen: a journalctl-style log of what the app is actually doing while it checks the
//! session and preloads every screen into the offline cache. Tap to skip once the session is known.

use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{LogLine, SessionStatus};
use wasm_bindgen::JsValue;

use super::{Logo, Net};
use crate::api;
use crate::app::Auth;

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

fn now_ms() -> f64 {
    js_sys::Date::now()
}

async fn sleep(ms: i32) {
    let p = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(p).await;
}

fn stamp(ts: f64) -> String {
    let d = js_sys::Date::new(&JsValue::from_f64(ts));
    format!(
        "{} {:02} {:02}:{:02}:{:02}.{:03}",
        MONTHS[d.get_month() as usize % 12],
        d.get_date(),
        d.get_hours(),
        d.get_minutes(),
        d.get_seconds(),
        d.get_milliseconds()
    )
}

fn tag(level: &str) -> (&'static str, &'static str) {
    match level {
        "ok" => ("  OK  ", "t-ok"),
        "warn" => (" WARN ", "t-warn"),
        "err" => ("FAILED", "t-err"),
        _ => ("  ..  ", "t-info"),
    }
}

#[component]
pub fn Boot(set_login_err: WriteSignal<Option<String>>) -> impl IntoView {
    let set_auth = expect_context::<WriteSignal<Auth>>();
    let net = expect_context::<Net>();
    let lines = RwSignal::new(Vec::<LogLine>::new());
    let (leaving, set_leaving) = signal(false);
    // result known -> tap skips the rest
    let decided = RwSignal::new(None::<Auth>);
    let started = now_ms();

    let ui = move |level: &str, msg: String| {
        lines.try_update(|v| v.push(LogLine { ts: now_ms(), unit: "ui".into(), level: level.into(), msg }));
    };

    let finish = move |to: Auth| {
        if leaving.get_untracked() {
            return;
        }
        set_leaving.set(true);
        spawn_local(async move {
            sleep(280).await;
            set_auth.set(to);
        });
    };

    spawn_local(async move {
        ui("info", "wasm runtime up, leptos 0.8 (csr) mounted".into());
        if let Some(w) = web_sys::window() {
            let (vw, vh) = (w.inner_width().ok().and_then(|v| v.as_f64()), w.inner_height().ok().and_then(|v| v.as_f64()));
            ui("info", format!("viewport {}x{} css px, dpr {:.2}", vw.unwrap_or(0.0), vh.unwrap_or(0.0), w.device_pixel_ratio()));
        }

        // what the backend did before we were listening, then live lines
        let mut backlog = api::log_backlog().await;
        let n = backlog.len();
        lines.try_update(|v| {
            backlog.append(v);
            *v = backlog;
        });
        ui("info", format!("journal: {n} earlier lines replayed, following live"));
        let unlisten = api::listen_log(move |l| {
            lines.try_update(|v| v.push(l));
        })
        .await;

        ui("info", "session check".into());
        let status = api::session_status().await.unwrap_or(SessionStatus {
            logged_in: false,
            offline: false,
            error: Some("Ne mogu provjeriti sesiju".into()),
        });
        set_login_err.set(status.error.clone());

        let to = if !status.logged_in {
            ui("warn", "no valid session -> login screen".into());
            Auth::Out
        } else if status.offline {
            ui("warn", "offline: screens will use the cache".into());
            net.stale_since.set(Some(0));
            Auth::In
        } else {
            ui("ok", "session valid".into());
            Auth::In
        };
        decided.set(Some(to));

        if to == Auth::In && !status.offline {
            ui("info", "prefetch: account, dashboard, grades, absences, schedule".into());
            let t0 = now_ms();
            let results = [
                api::account().await.is_ok(),
                api::dashboard().await.is_ok(),
                api::grades().await.is_ok(),
                api::absences().await.is_ok(),
                api::schedule(0).await.is_ok(),
            ];
            let good = results.iter().filter(|b| **b).count();
            let level = if good == results.len() { "ok" } else { "warn" };
            ui(level, format!("prefetch {good}/{} in {:.0} ms, cache warm", results.len(), now_ms() - t0));
        }
        ui("ok", format!("boot complete in {:.0} ms", now_ms() - started));
        api::log_ui("info", &format!("boot finished in {:.0} ms", now_ms() - started)).await;
        if let Some(f) = unlisten {
            let _ = f.call0(&JsValue::NULL);
        }
        sleep(650).await;
        finish(to);
    });

    // tap anywhere to skip once we know where to go
    let skip = move |_| {
        if let Some(to) = decided.get_untracked() {
            finish(to);
        }
    };

    view! {
        <div class="boot-screen" class:leaving=leaving on:click=skip>
            <div class="boot-head">
                <Logo />
                <div class="boot-title">
                    <div class="dzn-title">"dnevnikd"</div>
                    <div class="dzn-sub">"boot journal"</div>
                </div>
            </div>
            <div class="journal">
                <div class="j-begin">{format!("-- Journal begins at {} --", stamp(started))}</div>
                <For each=move || lines.get().into_iter().enumerate() key=|(i, _)| *i let:item>
                    {
                        let (i, l) = item;
                        let (t, cls) = tag(&l.level);
                        let _ = i;
                        view! {
                            <div class="j-line">
                                <span class="j-ts">{stamp(l.ts)}</span>
                                <span class=format!("j-tag {cls}")>"["{t}"]"</span>
                                <span class="j-unit">{format!("{}:", l.unit)}</span>
                                <span class="j-msg">{l.msg}</span>
                            </div>
                        }
                    }
                </For>
                <div class="j-line"><span class="dzn-blink">"█"</span></div>
            </div>
            <div class="boot-foot dzn-foot">
                <span>{move || if decided.get().is_some() { "TAP TO SKIP" } else { "STARTING" }}</span>
                <span class="dzn-foot-line"></span>
                <span>"v0.1"</span>
            </div>
        </div>
    }
}
