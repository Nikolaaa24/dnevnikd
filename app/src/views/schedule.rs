use leptos::prelude::*;
use shared::*;

use super::{load_into, open_subject, show};
use crate::api;

fn today_iso() -> String {
    let d = js_sys::Date::new_0();
    format!("{:04}-{:02}-{:02}", d.get_full_year(), d.get_month() + 1, d.get_date())
}

#[component]
pub fn Schedule() -> impl IntoView {
    let (offset, set_offset) = signal(0i64);
    let (data, set_data) = signal(None::<Result<Week, String>>);

    Effect::new(move |_| {
        let o = offset.get();
        set_data.set(None);
        load_into(format!("schedule-{o}"), api::schedule(o), set_data);
    });

    let label = move || match offset.get() {
        0 => "Ova sedmica".to_string(),
        1 => "Sljedeća".to_string(),
        -1 => "Prošla".to_string(),
        o => format!("{o:+} sedm."),
    };

    view! {
        <div class="page-head">
            <div>
                <div class="dzn-title-lg">"Raspored"</div>
                <div class="dzn-sub">{move || match data.get() {
                    Some(Ok(w)) => format!("Od {}", fmt_date(&w.monday)),
                    _ => String::new(),
                }}</div>
            </div>
            <div class="dzn-stepper">
                <span class="dzn-stepper-label">{label}</span>
                <button type="button" class="dzn-stepper-btn" on:click=move |_| set_offset.update(|o| *o -= 1)>"‹"</button>
                <button type="button" class="dzn-stepper-btn now" on:click=move |_| set_offset.set(0)>"•"</button>
                <button type="button" class="dzn-stepper-btn" on:click=move |_| set_offset.update(|o| *o += 1)>"›"</button>
            </div>
        </div>
        {show(data, |w: Week| {
            let today = today_iso();
            view! {
                <div class="week">
                    {w.days.into_iter().map(|d| {
                        let is_today = d.date == today;
                        view! {
                            <div class="dzn-card day" class:day-today=is_today>
                                <div class="dzn-section-head">
                                    <span>{DAY_NAMES[(d.day as usize).saturating_sub(1).min(6)]}</span>
                                    <span class="dzn-mono">{fmt_day(&d.date)}</span>
                                </div>
                                {if d.lessons.is_empty() {
                                    view! { <div class="dzn-empty">"Nema nastave"</div> }.into_any()
                                } else {
                                    view! {
                                        <ul class="dzn-list">
                                            {d.lessons.into_iter().map(|l| view! {
                                                <li class="dzn-item lesson tap" on:click=open_subject(&l.course) class:off=l.status_id.gt(&1) class:absent=l.teacher_absent>
                                                    <div class="dzn-item-index">{l.order}"."</div>
                                                    <div class="dzn-item-main">
                                                        <div class="dzn-item-name">{l.course.clone()}</div>
                                                        <div class="dzn-item-sub">
                                                            {l.start}"–"{l.end}<span class="dzn-sep">"/"</span>{l.teacher}
                                                        </div>
                                                        {(!l.note.is_empty()).then(|| view! { <div class="dzn-item-sub note">{l.note}</div> })}
                                                    </div>
                                                </li>
                                            }).collect_view()}
                                        </ul>
                                    }.into_any()
                                }}
                            </div>
                        }
                    }).collect_view()}
                </div>
            }
        })}
    }
}
