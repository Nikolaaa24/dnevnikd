use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::*;

use super::fmt_ts;
use crate::api;
use crate::app::{do_logout, Auth};

const INTERVALS: [u32; 5] = [5, 10, 15, 30, 60];

#[component]
pub fn SettingsPage() -> impl IntoView {
    let set_auth = expect_context::<WriteSignal<Auth>>();
    let info = RwSignal::new(None::<SettingsInfo>);
    let (msg, set_msg) = signal(None::<String>);
    let (busy, set_busy) = signal(false);
    // separate memo so the update card isn't rebuilt (losing its state) when settings change
    let version = Memo::new(move |_| info.with(|i| i.as_ref().map(|i| i.version.clone())));

    spawn_local(async move {
        if let Ok(i) = api::get_settings().await {
            info.try_set(Some(i));
        }
    });

    // change + persist
    let update = move |f: Box<dyn FnOnce(&mut Settings)>| {
        info.update(|i| {
            if let Some(i) = i {
                f(&mut i.settings);
            }
        });
        if let Some(s) = info.get_untracked().map(|i| i.settings) {
            spawn_local(async move {
                let _ = api::set_settings(&s).await;
            });
        }
    };

    let check = move |_| {
        set_busy.set(true);
        set_msg.set(None);
        spawn_local(async move {
            let text = match api::check_now().await {
                Ok(v) if v.is_empty() => "Nema novih ocjena.".to_string(),
                Ok(v) => v.iter().map(|g| format!("{} · {} ({})", g.value, g.course, g.date)).collect::<Vec<_>>().join("\n"),
                Err(e) if e == OFFLINE => "Nema mreže.".into(),
                Err(e) => e,
            };
            set_msg.try_set(Some(text));
            set_busy.try_set(false);
            if let Ok(i) = api::get_settings().await {
                info.try_set(Some(i));
            }
        });
    };

    view! {
        <div class="page-head"><div class="dzn-title-lg">"Postavke"</div></div>
        {move || info.get().map(|i| {
            let s = i.settings.clone();
            let desktop = i.platform != "android" && i.platform != "ios";
            let android = i.platform == "android";
            view! {
                <div class="dzn-card settings">
                    <div class="dzn-card-head">
                        <div class="dzn-title">"Obavještenja o novim ocjenama"</div>
                        <div class="dzn-sub">
                            {if android { "Provjera u pozadini i kad je aplikacija zatvorena (Android može malo kasniti radi štednje baterije)." }
                             else { "Provjera dok je aplikacija otvorena ili u tray-u." }}
                        </div>
                    </div>
                    <div class="set-row">
                        <span>"Obavještenja"</span>
                        <div class="dzn-seg">
                            <button type="button" class:on=s.alerts on:click=move |_| update(Box::new(|s| s.alerts = true))>"Uključeno"</button>
                            <button type="button" class:on=!s.alerts on:click=move |_| update(Box::new(|s| s.alerts = false))>"Isključeno"</button>
                        </div>
                    </div>
                    <div class="set-row" class:off=!s.alerts>
                        <span>"Provjera svakih (min)"</span>
                        <div class="dzn-seg">
                            {INTERVALS.iter().map(|&m| view! {
                                <button type="button" class:on=s.interval_min == m on:click=move |_| update(Box::new(move |s| s.interval_min = m))>
                                    {m.to_string()}
                                </button>
                            }).collect_view()}
                        </div>
                    </div>
                    {desktop.then(|| view! {
                        <div class="set-row">
                            <span>"Zatvaranje prozora"</span>
                            <div class="dzn-seg">
                                <button type="button" class:on=s.close_to_tray on:click=move |_| update(Box::new(|s| s.close_to_tray = true))>"Sakrij u tray"</button>
                                <button type="button" class:on=!s.close_to_tray on:click=move |_| update(Box::new(|s| s.close_to_tray = false))>"Izađi"</button>
                            </div>
                        </div>
                    })}
                    <div class="set-row">
                        <span class="dzn-faint dzn-mono">
                            {i.last_check.map(|t| format!("zadnja provjera {}", fmt_ts(t))).unwrap_or_else(|| "još nije provjeravano".into())}
                        </span>
                        <div class="dzn-actions">
                            {desktop.then(|| view! {
                                <button type="button" class="dzn-btn dzn-btn-ghost dzn-btn-sm" on:click=move |_| { spawn_local(async { let _ = api::test_alert().await; }); }>
                                    "Test obavještenja"
                                </button>
                            })}
                            <button type="button" class="dzn-btn dzn-btn-primary dzn-btn-sm" disabled=busy on:click=check>
                                {move || if busy.get() { "Provjeravam…" } else { "Provjeri sad" }}
                            </button>
                        </div>
                    </div>
                    {move || msg.get().map(|m| view! { <pre class="set-msg dzn-mono">{m}</pre> })}
                </div>
            }
        })}
        {move || info.get().map(|i| {
            let steps = i.settings.conduct_steps;
            // keep the steps strictly increasing
            let set_step = move |k: usize, v: i64| update(Box::new(move |s| {
                let lo = if k == 0 { 1 } else { s.conduct_steps[k - 1] + 1 };
                let hi = if k == 3 { 99 } else { s.conduct_steps[k + 1] - 1 };
                s.conduct_steps[k] = v.clamp(lo, hi.max(lo));
            }));
            view! {
                <div class="dzn-card settings">
                    <div class="dzn-card-head">
                        <div class="dzn-title">"Vladanje i neopravdani časovi"</div>
                        <div class="dzn-sub">"Od kojeg broja neopravdanih časova u godini vladanje pada. Zadano po pravilniku RS (6 / 13 / 19 / 27); ako tvoja škola ima drugačija pravila, promijeni ih ovdje."</div>
                    </div>
                    {(0..4usize).map(|k| view! {
                        <div class="set-row">
                            <span>{CONDUCT_LABELS[k + 1]}" od"</span>
                            <div class="dzn-stepper">
                                <button type="button" class="dzn-stepper-btn" on:click=move |_| set_step(k, steps[k] - 1)>"−"</button>
                                <span class="dzn-stepper-label dzn-mono step-val">{steps[k]}</span>
                                <button type="button" class="dzn-stepper-btn" on:click=move |_| set_step(k, steps[k] + 1)>"+"</button>
                            </div>
                        </div>
                    }).collect_view()}
                    {(steps != CONDUCT_STEPS).then(|| view! {
                        <div class="dzn-actions">
                            <button type="button" class="dzn-btn dzn-btn-ghost dzn-btn-sm" on:click=move |_| update(Box::new(|s| s.conduct_steps = CONDUCT_STEPS))>"Vrati zadano"</button>
                        </div>
                    })}
                </div>
            }
        })}
        {move || version.get().map(|v| view! { <crate::views::update::UpdateCard version=v /> })}
        <div class="dzn-card">
            <div class="dzn-card-head"><div class="dzn-title">"Nalog"</div></div>
            <div class="set-row">
                <span class="dzn-muted">"Odjava briše prijavu, keš i podatke za widgete sa ovog uređaja."</span>
                <button type="button" class="dzn-btn dzn-btn-ghost danger dzn-btn-sm" on:click=move |_| do_logout(set_auth)>"Odjava"</button>
            </div>
        </div>
    }
}
