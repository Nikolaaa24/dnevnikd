use leptos::prelude::*;
use shared::*;

use super::{fetch_cached, show};
use crate::api;

fn kind_class(kind: &str) -> &'static str {
    let k = kind.to_lowercase();
    if k.contains("neopravd") {
        "dzn-chip warn"
    } else if k.contains("opravd") {
        "dzn-chip ok"
    } else {
        "dzn-chip"
    }
}

/// Bars per subject, worst first.
fn per_subject(mut stats: Vec<SubjectStat>) -> impl IntoView {
    let pct = |s: &SubjectStat| if s.classes > 0 { s.absences as f32 / s.classes as f32 } else { 0.0 };
    stats.retain(|s| s.classes > 0);
    stats.sort_by(|a, b| pct(b).total_cmp(&pct(a)));
    if stats.iter().all(|s| s.absences == 0) {
        return view! { <div class="dzn-empty">"Bez izostanaka po predmetima"</div> }.into_any();
    }
    view! {
        <ul class="abs-bars">
            {stats.into_iter().map(|s| {
                let p = pct(&s);
                let level = if p >= 1.0 / 3.0 { "bad" } else if p >= 0.2 { "warn" } else { "ok" };
                view! {
                    <li class=format!("abs-bar {level}")>
                        <div class="abs-top">
                            <span class="abs-name">{s.name}</span>
                            <span class="dzn-mono">{format!("{} / {} · {:.0} %", s.absences, s.classes, p * 100.0)}</span>
                        </div>
                        <div class="abs-track">
                            <div class="abs-fill" style=format!("width:{:.1}%", (p * 100.0).min(100.0))></div>
                            <div class="abs-mark m20"></div>
                            <div class="abs-mark m33"></div>
                        </div>
                    </li>
                }
            }).collect_view()}
        </ul>
    }.into_any()
}

#[component]
pub fn Absences() -> impl IntoView {
    let data = fetch_cached("absences", api::absences());
    let stats = fetch_cached("subject-stats", api::subject_stats());

    view! {
        <div class="page-head"><div class="dzn-title-lg">"Izostanci"</div></div>
        <div class="dzn-card">
            <div class="dzn-card-head">
                <div class="dzn-title">"Po predmetima"</div>
                <div class="dzn-sub">"Udio propuštenih od održanih časova · narandžasto od 20 %, crveno od 1/3 (orijentaciono, tačno pravilo provjeri u školi)"</div>
            </div>
            {show(stats, per_subject)}
        </div>
        {show(data, |a: Absences| {
            let t = a.totals;
            view! {
                <div class="dzn-card">
                    <dl class="dzn-stats stats-4">
                        <div><dt>"Opravdani"</dt><dd class="dzn-mono ok">{t.justified}</dd></div>
                        <div><dt>"Neopravdani"</dt><dd class="dzn-mono bad">{t.unjustified}</dd></div>
                        <div><dt>"Neriješeni"</dt><dd class="dzn-mono">{t.unresolved}</dd></div>
                        <div><dt>"Vladanje"</dt><dd>{if t.behaviour.is_empty() { "—".to_string() } else { t.behaviour }}</dd></div>
                    </dl>
                </div>
                <div class="dzn-section-head">
                    <span>"Ova školska godina"</span>
                    <span class="dzn-mono"><b>{a.list.len()}</b>" časova"</span>
                </div>
                {if a.list.is_empty() {
                    view! { <div class="dzn-empty">"Nema izostanaka"</div> }.into_any()
                } else {
                    view! {
                        <ul class="dzn-list">
                            {a.list.into_iter().map(|x| view! {
                                <li class="dzn-item">
                                    <div class="dzn-item-index">{format!("{}.", x.hour)}</div>
                                    <div class="dzn-item-main">
                                        <div class="dzn-item-name">{x.course}</div>
                                        <div class="dzn-item-sub">
                                            {fmt_date(&x.date)}<span class="dzn-sep">"/"</span>
                                            {x.start}"–"{x.end}<span class="dzn-sep">"/"</span>{x.teacher}
                                        </div>
                                    </div>
                                    <span class=kind_class(&x.kind)>{x.kind.clone()}</span>
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }}
            }
        })}
    }
}
