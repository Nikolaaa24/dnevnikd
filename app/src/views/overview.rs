use leptos::prelude::*;
use shared::*;

use super::absences::{conduct_alert, conduct_meter};
use super::schedule::phase_tag;
use super::{clock, conduct_steps, fetch_cached, grade_class, open_subject, show, AvgRing, Loaded};
use crate::api;
use crate::app::{do_logout, Auth};

#[component]
pub fn Overview(account: Loaded<Account>) -> impl IntoView {
    let dash = fetch_cached("dashboard", api::dashboard());
    let grades = fetch_cached("grades", api::grades());
    let set_auth = expect_context::<WriteSignal<Auth>>();
    let steps = conduct_steps();
    let now = clock();

    view! {
        <div class="page-head">
            <div>
                <div class="dzn-title-lg">"Pregled"</div>
                <div class="dzn-sub">{move || account.get().and_then(|r| r.ok()).map(|a| format!("{} · {}", a.school, a.school_year)).unwrap_or_default()}</div>
            </div>
        </div>
        {move || dash.get().and_then(|r| r.ok()).and_then(|d| conduct_alert(&d.absences, steps.get()))}
        <div class="grid">
            <div class="dzn-card">
                <div class="dzn-card-head"><div class="dzn-title">"Uspjeh"</div></div>
                {show(grades, |subjects: Vec<Subject>| {
                    let finals: Vec<u8> = subjects.iter().filter_map(|s| s.average(0)).map(final_grade).collect();
                    let overall = mean(&finals);
                    let graded = finals.len();
                    let total: usize = subjects.iter().map(|s| s.grades.len()).sum();
                    view! {
                        <div class="ring-row">
                            <AvgRing avg=overall label=overall.map(success_label).unwrap_or("Opšti uspjeh") />
                            <dl class="dzn-stats">
                                <div><dt>"Predmeti"</dt><dd class="dzn-mono">{subjects.len()}</dd></div>
                                <div><dt>"Sa ocjenama"</dt><dd class="dzn-mono">{graded}</dd></div>
                                <div><dt>"Ocjena ukupno"</dt><dd class="dzn-mono">{total}</dd></div>
                            </dl>
                        </div>
                    }
                })}
            </div>

            <div class="dzn-card boost">
                <div class="dzn-card-head">
                    <div class="dzn-title">"Najlakši napredak"</div>
                    <div class="dzn-sub">"Gdje najmanje petica diže uspjeh"</div>
                </div>
                {show(grades, |subjects: Vec<Subject>| {
                    let values: Vec<Vec<u8>> = subjects.iter().map(|s| s.grades.iter().filter_map(|g| g.value).collect()).collect();
                    let finals: Vec<u8> = values.iter().filter_map(|v| mean(v)).map(final_grade).collect();
                    let Some(b) = best_boost(&values) else {
                        return view! { <div class="dzn-empty">"Sve je već 5. Svaka čast."</div> }.into_any();
                    };
                    let now = mean(&finals).unwrap_or(0.0);
                    let after = (finals.iter().map(|&f| f as f32).sum::<f32>() + 1.0) / finals.len().max(1) as f32;
                    let name = subjects[b.index].name.clone();
                    view! {
                        <div class="boost-main tap" on:click=open_subject(&name)>
                            <div class="boost-name">{name.clone()}</div>
                            <div class="dzn-mono boost-step">
                                <span class=grade_class(Some(b.from))>{b.from}</span>
                                <span class="dzn-faint">" → "</span>
                                <span class=grade_class(Some(b.to))>{b.to}</span>
                            </div>
                        </div>
                        <p class="boost-text">
                            {if b.fives == 1 { "Samo jedna petica".to_string() } else { format!("{} petice", b.fives) }}
                            " i opšti uspjeh ide "
                            <span class="dzn-mono">{format!("{now:.2}")}</span>" → "<b class="dzn-mono">{format!("{after:.2}")}</b>
                            {(success_label(after) != success_label(now)).then(|| view! { <span class="dzn-chip on">{success_label(after)}</span> })}
                        </p>
                    }.into_any()
                })}
            </div>

            <div class="dzn-card">
                <div class="dzn-card-head"><div class="dzn-title">"Danas"</div></div>
                {show(dash, move |d: Dashboard| {
                    if d.today.is_empty() {
                        return view! { <div class="dzn-empty">"Nema časova danas"</div> }.into_any();
                    }
                    let (today, hm) = now.get();
                    let slots: Vec<(&str, &str, &str)> = d.today.iter().map(|c| (today.as_str(), c.start.as_str(), c.end.as_str())).collect();
                    let ph = phases(&slots, &today, &hm);
                    view! {
                        <ul class="dzn-list">
                            {d.today.into_iter().zip(ph).map(|(c, p)| view! {
                                <li class=format!("dzn-item tap {}", p.class()) on:click=open_subject(&c.course)>
                                    <div class="dzn-item-index">{format!("{:02}", c.order)}</div>
                                    <div class="dzn-item-main">
                                        <div class="dzn-item-name">{c.course.clone()}</div>
                                        <div class="dzn-item-sub">{c.start}"–"{c.end}<span class="dzn-sep">"/"</span>{c.teacher}</div>
                                    </div>
                                    {phase_tag(p)}
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                })}
            </div>

            <div class="dzn-card">
                <div class="dzn-card-head"><div class="dzn-title">"Nove ocjene"</div></div>
                {show(dash, |d: Dashboard| {
                    if d.recent_grades.is_empty() {
                        return view! { <div class="dzn-empty">"Nema novih ocjena"</div> }.into_any();
                    }
                    view! {
                        <ul class="dzn-list">
                            {d.recent_grades.into_iter().map(|g| { let tip = g.label.clone(); view! {
                                <li class="dzn-item tap" on:click=open_subject(&g.course)>
                                    <div class="dzn-item-main">
                                        <div class="dzn-item-name">{g.course.clone()}</div>
                                        <div class="dzn-item-sub">{fmt_date(&g.date)}<span class="dzn-sep">"/"</span>{g.kind}</div>
                                    </div>
                                    <div class=grade_class(g.value) title=tip>{g.value.map(|v| v.to_string()).unwrap_or(g.label)}</div>
                                </li>
                            } }).collect_view()}
                        </ul>
                    }.into_any()
                })}
            </div>

            <div class="dzn-card">
                <div class="dzn-card-head"><div class="dzn-title">"Izostanci i vladanje"</div></div>
                {show(dash, move |d: Dashboard| {
                    let a = d.absences;
                    let meter = { let a = a.clone(); move || conduct_meter(&a, steps.get(), false) };
                    view! {
                        <dl class="dzn-stats">
                            <div><dt>"Opravdani"</dt><dd class="dzn-mono ok">{a.justified}</dd></div>
                            <div><dt>"Neopravdani"</dt><dd class="dzn-mono bad">{a.unjustified}</dd></div>
                            <div><dt>"Neriješeni"</dt><dd class="dzn-mono">{a.unresolved}</dd></div>
                            <div><dt>"Vladanje"</dt><dd>{if a.behaviour.is_empty() { "—".to_string() } else { a.behaviour }}</dd></div>
                        </dl>
                        {meter}
                        <div class="dzn-chips">
                            <span class="dzn-chip" class:on=d.unseen_notifications.gt(&0)>"Obavještenja"<span class="dzn-mono">{d.unseen_notifications}</span></span>
                        </div>
                    }
                })}
            </div>

            <div class="dzn-card">
                <div class="dzn-card-head"><div class="dzn-title">"Nalog"</div></div>
                {show(account, |a: Account| {
                    let (prof_tip, email_tip) = (a.profession.clone(), a.email.clone());
                    view! {
                        <dl class="dzn-stats">
                            <div><dt>"Ime"</dt><dd>{a.full_name}</dd></div>
                            <div><dt>"Razred"</dt><dd>{a.class_level}</dd></div>
                            <div><dt>"Smjer"</dt><dd title=prof_tip>{a.profession}</dd></div>
                            <div><dt>"Email"</dt><dd class="dzn-mono" title=email_tip>{a.email}</dd></div>
                        </dl>
                    }
                })}
                <div class="dzn-actions">
                    <button type="button" class="dzn-btn dzn-btn-ghost danger" on:click=move |_| do_logout(set_auth)>"Odjava"</button>
                </div>
            </div>
        </div>
    }
}
