//! Grades: per-subject list, current vs predicted averages, and a "what do I need" helper.
//! Predictions are hypothetical grades the user adds; they live only in localStorage.

use std::collections::HashMap;

use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use shared::*;

use super::{fetch_cached, fmt_avg, grade_class, load_into, show, AvgRing};
use crate::{api, store};

const STORE_KEY: &str = "predictions.v1";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pred {
    pub value: u8,
    pub semester: u8,
}

pub type Preds = HashMap<i64, Vec<Pred>>;

/// Semester a new prediction belongs to: the selected one, or today's when viewing the whole year.
fn target_semester(sem: u8) -> u8 {
    if sem != 0 {
        return sem;
    }
    let month = js_sys::Date::new_0().get_month() + 1;
    if (2..=8).contains(&month) { 2 } else { 1 }
}

fn in_sem(g_sem: u8, sem: u8) -> bool {
    sem == 0 || g_sem == sem
}

fn real_values(s: &Subject, sem: u8) -> Vec<u8> {
    s.grades.iter().filter(|g| in_sem(g.semester, sem)).filter_map(|g| g.value).collect()
}

fn pred_values(p: Option<&Vec<Pred>>, sem: u8) -> Vec<u8> {
    p.map(|v| v.iter().filter(|x| in_sem(x.semester, sem)).map(|x| x.value).collect()).unwrap_or_default()
}

#[derive(Clone, Copy, Default)]
struct Calc {
    cur: Option<f32>,
    pred: Option<f32>,
    has_pred: bool,
}

impl Calc {
    fn of(s: &Subject, p: Option<&Vec<Pred>>, sem: u8) -> Calc {
        let real = real_values(s, sem);
        let extra = pred_values(p, sem);
        let mut all = real.clone();
        all.extend(&extra);
        Calc { cur: mean(&real), pred: mean(&all), has_pred: !extra.is_empty() }
    }
}

/// Opšti uspjeh = mean of the subjects' final grades.
fn overall(subjects: &[Subject], preds: &Preds, sem: u8) -> (Option<f32>, Option<f32>) {
    let calcs: Vec<Calc> = subjects.iter().map(|s| Calc::of(s, preds.get(&s.course_id), sem)).collect();
    let finals = |pick: fn(&Calc) -> Option<f32>| {
        let v: Vec<u8> = calcs.iter().filter_map(pick).map(final_grade).collect();
        mean(&v)
    };
    (finals(|c| c.cur), finals(|c| c.pred))
}

fn delta_chip(cur: Option<f32>, pred: Option<f32>) -> impl IntoView {
    let (text, class) = match (cur, pred) {
        (Some(c), Some(p)) if p - c > 0.005 => (format!("+{:.2}", p - c), "dzn-chip ok"),
        (Some(c), Some(p)) if c - p > 0.005 => (format!("−{:.2}", c - p), "dzn-chip warn"),
        (None, Some(p)) => (format!("{p:.2}"), "dzn-chip on"),
        _ => ("±0.00".to_string(), "dzn-chip"),
    };
    view! { <span class=class><span class="dzn-mono">{text}</span></span> }
}

fn marks(s: &Subject, p: Option<&Vec<Pred>>, sem: u8) -> AnyView {
    let real: Vec<Grade> = s.grades.iter().filter(|g| in_sem(g.semester, sem)).cloned().collect();
    let extra = pred_values(p, sem);
    if real.is_empty() && extra.is_empty() {
        return view! { <span class="dzn-faint">"bez ocjena"</span> }.into_any();
    }
    view! {
        {real.into_iter().map(|g| {
            let tip = g.label.clone();
            view! { <span class=grade_class(g.value) title=tip>{g.value.map(|v| v.to_string()).unwrap_or(g.label)}</span> }
        }).collect_view()}
        {extra.into_iter().map(|v| view! { <span class=format!("{} pred", grade_class(Some(v))) title="procjena">{v}</span> }).collect_view()}
    }
    .into_any()
}

fn score(c: Calc) -> AnyView {
    let final_now = c.cur.map(final_grade);
    if c.has_pred {
        let up = match (c.cur, c.pred) {
            (Some(a), Some(b)) => b >= a,
            _ => true,
        };
        view! {
            <div class="score">
                <div class="score-main dzn-mono">{fmt_avg(c.pred)}</div>
                <div class="score-sub dzn-mono" class:up=up class:down=!up>{format!("sada {}", fmt_avg(c.cur))}</div>
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="score">
                <div class="score-main dzn-mono">{fmt_avg(c.cur)}</div>
                <div class="score-sub dzn-mono">{final_now.map(|f| format!("→ {f}")).unwrap_or_default()}</div>
            </div>
        }
        .into_any()
    }
}

/// "For a 5 you need 2× 5" / "to keep a 4 the next grade must be at least 3".
fn needs(values: &[u8]) -> AnyView {
    let Some(avg) = mean(values) else {
        return view! { <div class="dzn-empty">"Još nema ocjena za računanje"</div> }.into_any();
    };
    let now = final_grade(avg);
    let mut lines: Vec<(String, String)> = vec![];
    if now < 5 {
        let target = now + 1;
        for g in (target..=5).rev() {
            if let Some(n) = needed_count(values, g, target) {
                lines.push((format!("Za {target}"), format!("još {n}× ocjena {g}")));
            }
        }
        if lines.is_empty() {
            lines.push((format!("Za {target}"), "nije moguće uskoro".into()));
        }
    }
    if let Some(g) = lowest_safe(values, now) {
        lines.push((format!("Da zadržiš {now}"), format!("sljedeća bar {g}")));
    }
    view! {
        <dl class="dzn-stats needs">
            {lines.into_iter().map(|(k, v)| view! { <div><dt>{k}</dt><dd>{v}</dd></div> }).collect_view()}
        </dl>
    }
    .into_any()
}

#[component]
pub fn Grades() -> impl IntoView {
    let data = fetch_cached("grades", api::grades());
    let (sem, set_sem) = signal(0u8);
    let preds = RwSignal::new(store::load::<Preds>(STORE_KEY));
    Effect::new(move |_| preds.with(|p| store::save(STORE_KEY, p)));

    let (sel, set_sel) = signal(None::<Subject>);
    let (detail, set_detail) = signal(None::<Result<SubjectDetail, String>>);
    Effect::new(move |_| {
        if let Some(s) = sel.get() {
            set_detail.set(None);
            let (id, el) = (s.course_id, s.elective_course_id);
            load_into(format!("subject-{id}"), api::subject_detail(id, el), set_detail);
        }
    });

    let seg = move |v: u8, label: &'static str| {
        view! { <button type="button" class:on=move || sem.get() == v on:click=move |_| set_sem.set(v)>{label}</button> }
    };

    view! {
        <div class="page-head">
            <div class="dzn-title-lg">"Ocjene"</div>
            <div class="head-tools">
                <crate::views::report::ExportButton />
                <div class="dzn-seg seg-sem">{seg(0, "Godina")}{seg(1, "I polug.")}{seg(2, "II polug.")}</div>
            </div>
        </div>
        {show(data, move |subjects: Vec<Subject>| {
            let for_summary = subjects.clone();
            let for_plan = subjects.clone();
            view! {
                {move || summary(&for_summary, preds, sem.get())}
                {plan_card(for_plan, preds, sem)}
                <div class="split">
                    <ul class="dzn-list subjects">
                        {subjects.into_iter().map(|s| subject_row(s, preds, sem, sel, set_sel)).collect_view()}
                    </ul>
                    <div class="detail" class:open=move || sel.with(Option::is_some)>
                        {move || match sel.get() {
                            None => view! { <div class="dzn-empty">"Izaberi predmet za detalje i procjenu"</div> }.into_any(),
                            Some(s) => detail_view(s, preds, sem, detail, Callback::new(move |()| set_sel.set(None)), false).into_any(),
                        }}
                    </div>
                </div>
            }
        })}
    }
}

fn summary(subjects: &[Subject], preds: RwSignal<Preds>, sem: u8) -> impl IntoView {
    let (cur, pred, n_pred) = preds.with(|p| {
        let (c, pr) = overall(subjects, p, sem);
        let n: usize = p.values().map(|v| v.iter().filter(|x| in_sem(x.semester, sem)).count()).sum();
        (c, pr, n)
    });
    let ungraded = subjects.iter().filter(|s| real_values(s, sem).is_empty()).count();
    let label = |a: Option<f32>| a.map(success_label).unwrap_or("—");
    view! {
        <div class="dzn-card summary">
            <div class="compare">
                <AvgRing avg=cur label="Trenutno" />
                <div class="compare-mid">
                    <span class="dzn-faint dzn-mono">"→"</span>
                    {delta_chip(cur, pred)}
                </div>
                <AvgRing avg=pred label="Sa procjenama" />
            </div>
            <dl class="dzn-stats">
                <div><dt>"Opšti uspjeh sada"</dt><dd>{label(cur)}</dd></div>
                <div><dt>"Sa procjenama"</dt><dd>{label(pred)}</dd></div>
                <div><dt>"Procijenjenih ocjena"</dt><dd class="dzn-mono">{n_pred}</dd></div>
                <div><dt>"Predmeti bez ocjena"</dt><dd class="dzn-mono">{ungraded}</dd></div>
            </dl>
            {(n_pred > 0).then(|| view! {
                <div class="dzn-actions">
                    <button type="button" class="dzn-btn dzn-btn-ghost danger dzn-btn-sm" on:click=move |_| preds.set(Preds::new())>
                        "Obriši sve procjene"
                    </button>
                </div>
            })}
        </div>
    }
}

/// "What if" for the whole year: pick a target opšti uspjeh, get the fewest extra 5s that reach it.
fn plan_card(subjects: Vec<Subject>, preds: RwSignal<Preds>, sem: ReadSignal<u8>) -> impl IntoView {
    let target = RwSignal::new(4.5f32);
    let open = RwSignal::new(false);
    let subjects = StoredValue::new(subjects);

    // (steps, values used) for the current target, on real grades + existing predictions
    let compute = move || {
        let s = sem.get();
        let values: Vec<Vec<u8>> = preds.with(|p| {
            subjects.with_value(|subs| {
                subs.iter()
                    .map(|x| {
                        let mut v = real_values(x, s);
                        v.extend(pred_values(p.get(&x.course_id), s));
                        v
                    })
                    .collect()
            })
        });
        plan_for_target(&values, target.get())
    };

    let apply = move |_| {
        let Some(steps) = compute() else { return };
        let semester = target_semester(sem.get_untracked());
        let ids: Vec<i64> = subjects.with_value(|s| s.iter().map(|x| x.course_id).collect());
        preds.update(|p| {
            for st in &steps {
                let e = p.entry(ids[st.index]).or_default();
                e.extend(std::iter::repeat(Pred { value: 5, semester }).take(st.fives));
            }
        });
    };

    let seg = move |v: f32, label: &'static str| {
        view! { <button type="button" class:on=move || (target.get() - v).abs() < 0.01 on:click=move |_| target.set(v)>{label}</button> }
    };

    view! {
        <div class="dzn-card plan">
            <button type="button" class="plan-toggle" on:click=move |_| open.update(|o| *o = !*o)>
                <span class="dzn-title">"cilj za godinu"</span>
                <span class="dzn-mono dzn-faint">{move || if open.get() { "−" } else { "+" }}</span>
            </button>
            {move || open.get().then(|| view! {
                <div class="dzn-seg">{seg(2.5, "Dobar")}{seg(3.5, "Vrlodobar")}{seg(4.5, "Odličan")}</div>
                {move || match compute() {
                    None => view! { <p class="dzn-muted">"Cilj nije dostižan samo dodavanjem petica (ili još nema ocjena)."</p> }.into_any(),
                    Some(steps) if steps.is_empty() => view! { <p class="plan-done">"✓ Već si na ovom cilju sa trenutnim ocjenama/procjenama."</p> }.into_any(),
                    Some(steps) => {
                        let total: usize = steps.iter().map(|s| s.fives).sum();
                        let rows = subjects.with_value(|subs| {
                            steps.iter().map(|st| {
                                let name = subs[st.index].name.clone();
                                view! {
                                    <li class="dzn-item plan-row">
                                        <div class="dzn-item-main"><div class="dzn-item-name">{name}</div></div>
                                        <span class="dzn-mono">
                                            <span class=grade_class(Some(st.from))>{st.from}</span>
                                            <span class="dzn-faint">" → "</span>
                                            <span class=grade_class(Some(st.to))>{st.to}</span>
                                        </span>
                                        <span class="dzn-chip on"><span class="dzn-mono">{format!("+{}× 5", st.fives)}</span></span>
                                    </li>
                                }
                            }).collect_view()
                        });
                        view! {
                            <div class="dzn-section-head">
                                <span>"Najkraći put"</span>
                                <span class="dzn-mono"><b>{total}</b>" petica ukupno"</span>
                            </div>
                            <ul class="dzn-list">{rows}</ul>
                            <div class="dzn-actions">
                                <button type="button" class="dzn-btn dzn-btn-primary" on:click=apply>
                                    <span>"Dodaj kao procjene"</span><span class="dzn-btn-arrow">"→"</span>
                                </button>
                            </div>
                        }.into_any()
                    }
                }}
            })}
        </div>
    }
}

fn subject_row(
    s: Subject,
    preds: RwSignal<Preds>,
    sem: ReadSignal<u8>,
    sel: ReadSignal<Option<Subject>>,
    set_sel: WriteSignal<Option<Subject>>,
) -> impl IntoView {
    let id = s.course_id;
    let (for_marks, for_score, for_click) = (s.clone(), s.clone(), s.clone());
    view! {
        <li class="dzn-item subj" class:selected=move || sel.with(|x| x.as_ref().map(|x| x.course_id) == Some(id))
            on:click=move |_| {
                // phones: the subject opens as an overlay over the list; wider screens use the side pane
                match use_context::<super::SubjectSheet>() {
                    Some(sheet) if super::is_phone() => sheet.open(&for_click.name),
                    _ => set_sel.set(Some(for_click.clone())),
                }
            }>
            <div class="dzn-item-main">
                <div class="dzn-item-name">{s.name.clone()}</div>
                <div class="marks">{move || preds.with(|p| marks(&for_marks, p.get(&id), sem.get()))}</div>
            </div>
            {move || preds.with(|p| score(Calc::of(&for_score, p.get(&id), sem.get())))}
            <div class="dzn-item-chev">"›"</div>
        </li>
    }
}

fn detail_view(
    s: Subject,
    preds: RwSignal<Preds>,
    sem: ReadSignal<u8>,
    detail: ReadSignal<Option<Result<SubjectDetail, String>>>,
    close: Callback<()>,
    // overlay: the close button shows on every screen size, not just phones
    overlay: bool,
) -> impl IntoView {
    let id = s.course_id;
    let name = s.name.clone();
    let (s_cmp, s_needs) = (s.clone(), s.clone());

    let add = move |g: u8| {
        preds.update(|p| p.entry(id).or_default().push(Pred { value: g, semester: target_semester(sem.get_untracked()) }))
    };
    let remove = move |idx: usize| {
        preds.update(|p| {
            if let Some(v) = p.get_mut(&id) {
                if idx < v.len() {
                    v.remove(idx);
                }
                if v.is_empty() {
                    p.remove(&id);
                }
            }
        })
    };

    view! {
        <div class="dzn-card">
            <div class="dzn-card-head detail-head">
                <button type="button" class="back" class:mobile-only=!overlay title="Zatvori" on:click=move |_| close.run(())>{if overlay { "×" } else { "‹" }}</button>
                <div>
                    <div class="dzn-title-lg">{name}</div>
                    <div class="dzn-sub">{move || match sem.get() { 1 => "I polugodište", 2 => "II polugodište", _ => "Cijela godina" }}</div>
                </div>
            </div>

            {move || {
                let c = preds.with(|p| Calc::of(&s_cmp, p.get(&id), sem.get()));
                view! {
                    <div class="compare">
                        <AvgRing avg=c.cur label="Sada" />
                        <div class="compare-mid">
                            <span class="dzn-faint dzn-mono">"→"</span>
                            {delta_chip(c.cur, c.pred)}
                        </div>
                        <AvgRing avg=c.pred label="Sa procjenom" />
                    </div>
                    <dl class="dzn-stats">
                        <div><dt>"Zaključna sada"</dt><dd class=grade_class(c.cur.map(final_grade))>{c.cur.map(|a| final_grade(a).to_string()).unwrap_or("—".into())}</dd></div>
                        <div><dt>"Zaključna s procjenom"</dt><dd class=grade_class(c.pred.map(final_grade))>{c.pred.map(|a| final_grade(a).to_string()).unwrap_or("—".into())}</dd></div>
                    </dl>
                }
            }}

            <div class="dzn-section-head"><span>"Dodaj procjenu"</span><span class="dzn-mono">"tap 1–5"</span></div>
            <div class="grade-pad">
                {(1..=5u8).map(|g| view! {
                    <button type="button" class=format!("gbtn grade-{g}") on:click=move |_| add(g)>{g}</button>
                }).collect_view()}
            </div>
            <div class="dzn-chips">
                {move || preds.with(|p| {
                    let cur_sem = sem.get();
                    p.get(&id).map(|v| v.iter().enumerate()
                        .filter(|(_, x)| in_sem(x.semester, cur_sem))
                        .map(|(i, x)| {
                            let txt = format!("{} · {}. pol.", x.value, x.semester);
                            view! { <button type="button" class="dzn-chip pred-chip" on:click=move |_| remove(i)>{txt}<span class="x">"×"</span></button> }
                        })
                        .collect_view()).unwrap_or_default()
                })}
            </div>

            <div class="dzn-section-head"><span>"Šta ti treba"</span><span class="dzn-mono">"sa procjenama"</span></div>
            {move || preds.with(|p| {
                let cur_sem = sem.get();
                let mut v = real_values(&s_needs, cur_sem);
                v.extend(pred_values(p.get(&id), cur_sem));
                needs(&v)
            })}

            <div class="dzn-section-head"><span>"Ocjene"</span></div>
            {show(detail, |d: SubjectDetail| view! {
                <dl class="dzn-stats">
                    <div><dt>"Održano časova"</dt><dd class="dzn-mono">{d.number_of_classes}</dd></div>
                    <div><dt>"Izostanaka"</dt><dd class="dzn-mono">{d.absences}</dd></div>
                </dl>
                <ul class="dzn-list">
                    {d.grades.into_iter().map(|g| view! {
                        <li class="dzn-item">
                            <div class="dzn-item-main">
                                <div class="dzn-item-name">{g.kind.clone().unwrap_or_default()}</div>
                                <div class="dzn-item-sub">
                                    {g.date.as_deref().map(fmt_date).unwrap_or_default()}
                                    <span class="dzn-sep">"/"</span>
                                    {if g.semester == 2 { "II polugodište" } else { "I polugodište" }}
                                </div>
                            </div>
                            <div class=grade_class(g.value)>{g.value.map(|v| v.to_string()).unwrap_or(g.label)}</div>
                        </li>
                    }).collect_view()}
                </ul>
            })}
        </div>
    }
}

/// Lower-case, Latin, single-spaced: schedule and grade lists don't always spell a course the same.
fn norm(s: &str) -> String {
    to_latin(s).to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The subject named `course` (exact first, then one name containing the other).
pub fn find_subject<'a>(subjects: &'a [Subject], course: &str) -> Option<&'a Subject> {
    let c = norm(course);
    subjects.iter().find(|s| norm(&s.name) == c).or_else(|| {
        subjects.iter().find(|s| {
            let n = norm(&s.name);
            !n.is_empty() && !c.is_empty() && (n.contains(&c) || c.contains(&n))
        })
    })
}

/// The subject panel over any screen (opened through `SubjectSheet`): the same detail as on
/// Ocjene, with predictions shared through localStorage.
#[component]
pub fn SubjectOverlay(course: String) -> impl IntoView {
    let sheet = expect_context::<super::SubjectSheet>();
    let close = Callback::new(move |()| sheet.0.set(None));
    let grades = fetch_cached("grades", api::grades());
    let preds = RwSignal::new(store::load::<Preds>(STORE_KEY));
    Effect::new(move |prev: Option<()>| {
        let p = preds.get();
        if prev.is_some() {
            store::save(STORE_KEY, &p);
        }
    });
    let (sem, _) = signal(0u8);
    let (detail, set_detail) = signal(None::<Result<SubjectDetail, String>>);
    let course = StoredValue::new(course);

    let _esc = window_event_listener(leptos::ev::keydown, move |e| {
        if e.key() == "Escape" {
            sheet.0.set(None);
        }
    });

    view! {
        <div class="sheet" on:click=move |_| close.run(())>
            <div class="sheet-box" on:click=|e| e.stop_propagation()>
                {show(grades, move |subjects: Vec<Subject>| {
                    let name = course.get_value();
                    match find_subject(&subjects, &name).cloned() {
                        Some(s) => {
                            load_into(format!("subject-{}", s.course_id), api::subject_detail(s.course_id, s.elective_course_id), set_detail);
                            detail_view(s, preds, sem, detail, close, true).into_any()
                        }
                        None => view! {
                            <div class="dzn-card">
                                <div class="dzn-card-head detail-head">
                                    <button type="button" class="back" title="Zatvori" on:click=move |_| close.run(())>"×"</button>
                                    <div class="dzn-title-lg">{name}</div>
                                </div>
                                <div class="dzn-empty">"Ovaj predmet nema ocjena u dnevniku."</div>
                            </div>
                        }.into_any(),
                    }
                })}
            </div>
        </div>
    }
}
