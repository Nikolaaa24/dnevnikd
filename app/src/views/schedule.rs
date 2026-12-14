use leptos::prelude::*;
use shared::*;

use super::{clock, load_into, open_subject, show};
use crate::api;

#[component]
pub fn Schedule() -> impl IntoView {
    let (offset, set_offset) = signal(0i64);
    let (data, set_data) = signal(None::<Result<Week, String>>);
    let now = clock();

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
        {show(data, move |w: Week| {
            // past / now / next from the clock only (Edukom's class status is not reliable)
            let (today, hm) = now.get();
            let slots: Vec<(&str, &str, &str)> =
                w.days.iter().flat_map(|d| d.lessons.iter().map(|l| (d.date.as_str(), l.start.as_str(), l.end.as_str()))).collect();
            let mut ph = phases(&slots, &today, &hm).into_iter();
            let days: Vec<(Day, Vec<Phase>)> = w
                .days
                .iter()
                .map(|d| (d.clone(), ph.by_ref().take(d.lessons.len()).collect()))
                .collect();
            view! {
                <div class="week">
                    {days.into_iter().map(|(d, ph)| {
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
                                            {d.lessons.into_iter().zip(ph).map(|(l, p)| view! {
                                                <li class=format!("dzn-item lesson tap {}", p.class()) on:click=open_subject(&l.course) class:absent=l.teacher_absent>
                                                    <div class="dzn-item-index">{l.order}"."</div>
                                                    <div class="dzn-item-main">
                                                        <div class="dzn-item-name">{l.course.clone()}</div>
                                                        <div class="dzn-item-sub">
                                                            {l.start}"–"{l.end}<span class="dzn-sep">"/"</span>{l.teacher}
                                                        </div>
                                                        {(!l.note.is_empty()).then(|| view! { <div class="dzn-item-sub note">{l.note}</div> })}
                                                    </div>
                                                    {phase_tag(p)}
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

/// "SADA" / "SLJEDEĆI" chip for the current and the upcoming lesson.
pub fn phase_tag(p: Phase) -> Option<AnyView> {
    match p {
        Phase::Now => Some(view! { <span class="lesson-tag now">"SADA"</span> }.into_any()),
        Phase::Next => Some(view! { <span class="lesson-tag">"SLJEDEĆI"</span> }.into_any()),
        _ => None,
    }
}
