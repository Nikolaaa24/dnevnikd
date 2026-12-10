//! Self-update UI: card in Postavke + quiet check on start (every 12 h at most).

use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{UpdateInfo, UpdateProgress};

use crate::{api, store};

const LAST_KEY: &str = "update.checked";
const EVERY_MS: f64 = 12.0 * 3600.0 * 1000.0;

/// App-wide: the newer version, if one was found.
#[derive(Clone, Copy)]
pub struct Upd {
    pub info: RwSignal<Option<UpdateInfo>>,
}

/// Background check when the app opens; silent on errors.
pub fn auto_check(upd: Upd) {
    let last: f64 = store::load(LAST_KEY);
    if js_sys::Date::now() - last < EVERY_MS {
        return;
    }
    spawn_local(async move {
        if let Ok(found) = api::update_check().await {
            store::save(LAST_KEY, &js_sys::Date::now());
            upd.info.try_set(found);
        }
    });
}

fn mb(b: u64) -> String {
    format!("{:.1} MB", b as f64 / 1_048_576.0)
}

#[derive(Clone, PartialEq)]
enum Phase {
    Idle,
    Checking,
    Downloading,
    /// Android: APK verified, waiting for the system installer
    Ready,
}

#[component]
pub fn UpdateCard(version: String) -> impl IntoView {
    let upd = expect_context::<Upd>();
    let phase = RwSignal::new(Phase::Idle);
    let msg = RwSignal::new(None::<String>);
    let prog = RwSignal::new(None::<UpdateProgress>);

    let check = move |_| {
        phase.set(Phase::Checking);
        msg.set(None);
        spawn_local(async move {
            match api::update_check().await {
                Ok(found) => {
                    store::save(LAST_KEY, &js_sys::Date::now());
                    if found.is_none() {
                        msg.try_set(Some("Imaš najnoviju verziju.".into()));
                    }
                    upd.info.try_set(found);
                }
                Err(e) => {
                    msg.try_set(Some(e));
                }
            }
            phase.try_set(Phase::Idle);
        });
    };

    let hand_to_android = move || match api::android_install_update().as_deref() {
        Some("OK") => msg.set(Some("Potvrdi instalaciju u Android prozoru.".into())),
        Some("PERM") => msg.set(Some("Dozvoli dnevnikd-u „instaliranje nepoznatih aplikacija“, vrati se i pritisni Instaliraj.".into())),
        Some(e) => msg.set(Some(e.trim_start_matches("ERR:").to_string())),
        None => msg.set(Some("Instalacija nije dostupna na ovom uređaju.".into())),
    };

    let install = move |_| {
        phase.set(Phase::Downloading);
        msg.set(None);
        prog.set(None);
        spawn_local(async move {
            let unlisten = api::listen::<UpdateProgress>("update-progress", move |p| {
                prog.try_set(Some(p));
            })
            .await;
            let res = api::update_install().await;
            if let Some(f) = unlisten {
                let _ = f.call0(&wasm_bindgen::JsValue::NULL);
            }
            match res {
                // desktop restarts before we get here; Android continues in the system installer
                Ok(()) => {
                    phase.try_set(Phase::Ready);
                    hand_to_android();
                }
                Err(e) => {
                    phase.try_set(Phase::Idle);
                    msg.try_set(Some(e));
                }
            }
        });
    };

    view! {
        <div class="dzn-card settings">
            <div class="dzn-card-head">
                <div class="dzn-title">"Ažuriranja"</div>
                <div class="dzn-sub">"Nove verzije stižu sa GitHub izdanja, potpisane ključem aplikacije."</div>
            </div>
            <div class="set-row">
                <span>"Verzija " <span class="dzn-mono">{version}</span></span>
                <button type="button" class="dzn-btn dzn-btn-ghost dzn-btn-sm" disabled=move || phase.get() != Phase::Idle on:click=check>
                    {move || if phase.get() == Phase::Checking { "Provjeravam…" } else { "Provjeri" }}
                </button>
            </div>
            {move || upd.info.get().map(|i| view! {
                <div class="set-row update-new">
                    <span>
                        "Nova verzija " <b class="dzn-mono">{i.version.clone()}</b>
                        {i.size.map(|s| view! { <span class="dzn-faint dzn-mono">{format!(" · {}", mb(s))}</span> })}
                    </span>
                    {move || match phase.get() {
                        Phase::Ready => view! {
                            <button type="button" class="dzn-btn dzn-btn-primary dzn-btn-sm" on:click=move |_| hand_to_android()>"Instaliraj"</button>
                        }.into_any(),
                        p => view! {
                            <button type="button" class="dzn-btn dzn-btn-primary dzn-btn-sm" disabled=p != Phase::Idle on:click=install>
                                {if p == Phase::Downloading { "Preuzimam…" } else { "Preuzmi i instaliraj" }}
                            </button>
                        }.into_any(),
                    }}
                </div>
                {i.notes.clone().filter(|n| !n.trim().is_empty()).map(|n| view! { <pre class="set-msg">{n}</pre> })}
            })}
            {move || prog.get().filter(|_| phase.get() == Phase::Downloading).map(|p| {
                let pct = p.total.map(|t| p.done as f64 / t.max(1) as f64 * 100.0);
                view! {
                    <div class="upd-progress">
                        <div class="abs-track"><div class="abs-fill" style=format!("width:{:.1}%", pct.unwrap_or(0.0))></div></div>
                        <span class="dzn-mono dzn-faint">
                            {match p.total { Some(t) => format!("{} / {}", mb(p.done), mb(t)), None => mb(p.done) }}
                        </span>
                    </div>
                }
            })}
            {move || msg.get().map(|m| view! { <pre class="set-msg dzn-mono">{m}</pre> })}
        </div>
    }
}
