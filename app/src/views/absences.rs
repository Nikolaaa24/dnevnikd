use leptos::prelude::*;
use shared::*;

use super::{conduct_steps, fetch_cached, open_subject, show};
use crate::api;
use crate::app::Page;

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
                    <li class=format!("abs-bar tap {level}") on:click=open_subject(&s.name)>
                        <div class="abs-top">
                            <span class="abs-name">{s.name.clone()}</span>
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

/// One sentence on where vladanje stands and what's next.
fn conduct_message(o: &ConductOutlook, un: i64, pending: i64) -> (String, &'static str) {
    let lbl = |l: usize| CONDUCT_LABELS[l.min(4)];
    let next = o.next.map(|(_, l)| lbl(l));
    if o.if_pending > o.level && o.severity() < 2 {
        return (
            format!(
                "Ako izostanci na čekanju ({}) ostanu neopravdani, vladanje pada na „{}”. Roditelj ima 8 dana (izuzetno 15) da ih opravda.",
                casova(pending),
                lbl(o.if_pending)
            ),
            "warn",
        );
    }
    match (o.level, o.left, next) {
        (0, Some(left), Some(n)) if left <= CONDUCT_NEAR => (
            if left == 1 {
                format!("Pažnja: još jedan neopravdan čas i vladanje pada na „{n}”.")
            } else {
                format!("Pažnja: još {} i vladanje pada na „{n}”.", neopravdanih(left))
            },
            "warn",
        ),
        (0, Some(left), Some(n)) => (format!("Do ocjene „{n}” ima još {}.", neopravdanih(left)), "ok"),
        (4, _, _) => (format!("{}: preko praga za gubitak statusa redovnog učenika.", neopravdanih(un)), "bad"),
        (l, Some(left), Some(n)) => (
            format!("Po broju neopravdanih vladanje je „{}”. Još {} do „{n}”.", lbl(l), casova(left)),
            "bad",
        ),
        _ => (String::new(), "ok"),
    }
}

/// Vladanje ladder: segments per grade, a fill for unexcused classes, hatched pending ones.
pub fn conduct_meter(t: &AbsenceTotals, steps: [i64; 4], full: bool) -> impl IntoView {
    let (un, pending) = (t.unjustified.max(0), t.unresolved.max(0));
    let o = conduct_outlook(un, pending, &steps);
    let end = (steps[3] + 6).max(un + pending + 2) as f32;
    let pos = |n: i64| (n as f32 / end * 100.0).clamp(0.0, 100.0);
    let bounds = [0, steps[0], steps[1], steps[2], steps[3], end as i64];
    let (msg, tone) = conduct_message(&o, un, pending);
    let official = t.behaviour.trim().to_string();
    let edukom = (!official.is_empty()).then(|| format!("u dnevniku: {official}"));

    view! {
        <div class=format!("conduct sev-{} c{}", o.severity(), o.level)>
            <div class="conduct-head">
                <div>
                    <div class="conduct-level">{CONDUCT_LABELS[o.level]}</div>
                    <div class="dzn-sub">"po neopravdanim časovima"{edukom.map(|e| view! { <span class="dzn-sep">"/"</span>{e} })}</div>
                </div>
                <div class="conduct-count dzn-mono">
                    <b>{un}</b>
                    {(pending > 0).then(|| view! { <span class="conduct-pend" title="na čekanju">{format!("+{pending}")}</span> })}
                </div>
            </div>
            <div class="conduct-track">
                {(0..5).map(|i| {
                    let (a, b) = (bounds[i], bounds[i + 1]);
                    view! { <div class=format!("cseg c{i}") class:cur=o.level == i style=format!("left:{:.2}%;width:{:.2}%", pos(a), pos(b) - pos(a))></div> }
                }).collect_view()}
                <div class="cfill" style=format!("width:{:.2}%", pos(un))></div>
                {(pending > 0).then(|| view! { <div class="cpend" style=format!("left:{:.2}%;width:{:.2}%", pos(un), pos(un + pending) - pos(un))></div> })}
                {(un > 0).then(|| view! { <div class="cmark" style=format!("left:{:.2}%", pos(un))></div> })}
            </div>
            <div class="conduct-ticks dzn-mono">
                {steps.iter().map(|&s| view! { <span style=format!("left:{:.2}%", pos(s))>{s}</span> }).collect_view()}
            </div>
            {full.then(|| view! {
                <div class="conduct-legend">
                    {(0..5).map(|i| {
                        let range = match i {
                            0 => format!("0–{}", steps[0] - 1),
                            4 => format!("{}+", steps[3]),
                            _ => format!("{}–{}", steps[i - 1], steps[i] - 1),
                        };
                        view! { <div class=format!("cl c{i}") class:cur=o.level == i><i></i><span>{CONDUCT_LABELS[i]}</span><span class="dzn-mono">{range}</span></div> }
                    }).collect_view()}
                </div>
            })}
            {(!msg.is_empty()).then(|| view! { <p class=format!("conduct-msg {tone}")>{msg}</p> })}
            {(full && un >= CONDUCT_SCHOOL_ACTION - 5).then(|| view! {
                <p class="conduct-note">
                    {if un >= CONDUCT_SCHOOL_ACTION {
                        format!("Od {CONDUCT_SCHOOL_ACTION} neopravdanih časova škola mora, uz roditelje, pojačati vaspitni rad (Zakon, čl. 83).")
                    } else {
                        format!("Na {CONDUCT_SCHOOL_ACTION} neopravdanih časova škola poziva roditelje i pojačava vaspitni rad (Zakon, čl. 83).")
                    }}
                </p>
            })}
        </div>
    }
}

/// Banner at the top of Pregled when vladanje is close to dropping (or already lower).
pub fn conduct_alert(t: &AbsenceTotals, steps: [i64; 4]) -> Option<impl IntoView> {
    let (un, pending) = (t.unjustified.max(0), t.unresolved.max(0));
    let o = conduct_outlook(un, pending, &steps);
    if o.severity() == 0 {
        return None;
    }
    let (msg, _) = conduct_message(&o, un, pending);
    let go = use_context::<WriteSignal<Page>>();
    Some(view! {
        <div class=format!("conduct-alert sev-{}", o.severity())>
            <div class="conduct-alert-msg">
                <span class="dzn-chip warn">{if o.severity() == 2 { "Vladanje" } else { "Upozorenje" }}</span>
                <span>{msg}</span>
            </div>
            <button type="button" class="dzn-btn dzn-btn-ghost dzn-btn-sm" on:click=move |_| { if let Some(g) = go { g.set(Page::Izostanci) } }>"Detalji"</button>
        </div>
    })
}

#[component]
pub fn Absences() -> impl IntoView {
    let data = fetch_cached("absences", api::absences());
    let stats = fetch_cached("subject-stats", api::subject_stats());
    let steps = conduct_steps();

    view! {
        <div class="page-head"><div class="dzn-title-lg">"Izostanci"</div></div>
        {show(data, move |a: Absences| {
            let t = a.totals.clone();
            view! {
                <div class="dzn-card">
                    <div class="dzn-card-head">
                        <div class="dzn-title">"Vladanje"</div>
                        <div class="dzn-sub">"Neopravdani časovi u ovoj školskoj godini · pragovi po pravilniku RS, tvoja škola ih može drugačije postaviti (Postavke)"</div>
                    </div>
                    {move || conduct_meter(&t, steps.get(), true)}
                </div>
            }
        })}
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
                                <li class="dzn-item tap" on:click=open_subject(&x.course)>
                                    <div class="dzn-item-index">{format!("{}.", x.hour)}</div>
                                    <div class="dzn-item-main">
                                        <div class="dzn-item-name">{x.course.clone()}</div>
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
