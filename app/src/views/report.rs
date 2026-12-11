//! Report card export: draws a PNG on a canvas in the dzn style (dark, ember brackets, mono
//! numbers) from cached/live data, then hands it to the backend to save.

use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::*;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{CanvasRenderingContext2d as Ctx, HtmlCanvasElement};

use crate::api;

const W: f64 = 1080.0;
const PAD: f64 = 64.0;
const ROW: f64 = 54.0;

const BG: &str = "#0e0f11";
const ROW_BG: &str = "#16171a";
const LINE: &str = "#2f3238";
const TEXT: &str = "#e8e8e6";
const MUTED: &str = "#868a91";
const FAINT: &str = "#5a5e65";
const EMBER: &str = "#ff6b1a";
const EMBER2: &str = "#ff8a3a";

const HEAD: &str = "\"Barlow Semi Condensed\", Barlow, sans-serif";
const BODY: &str = "Barlow, sans-serif";
const MONO: &str = "\"JetBrains Mono\", monospace";

fn grade_color(v: u8) -> &'static str {
    match v {
        // same scale as the app and widgets: 5 green -> 1 red
        5 => "#3ecf8e",
        4 => "#8fd16a",
        3 => "#f2b33d",
        2 => "#ff8a3a",
        1 => "#e5484d",
        _ => FAINT,
    }
}

async fn data<T: serde::de::DeserializeOwned, F: std::future::Future<Output = Result<T, String>>>(key: &str, live: F) -> Option<T> {
    match api::cache_get::<T>(key).await {
        Some(c) => Some(c.data),
        None => live.await.ok(),
    }
}

async fn fonts_ready() {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
    let Ok(fonts) = js_sys::Reflect::get(&doc, &"fonts".into()) else { return };
    let Ok(load) = js_sys::Reflect::get(&fonts, &"load".into()).and_then(|f| f.dyn_into::<js_sys::Function>()) else { return };
    for f in [format!("600 40px {HEAD}"), format!("500 40px {HEAD}"), format!("400 20px {BODY}"), format!("500 20px {BODY}"), format!("400 20px {MONO}")] {
        if let Ok(p) = load.call1(&fonts, &JsValue::from_str(&f)) {
            if let Ok(p) = p.dyn_into::<js_sys::Promise>() {
                let _ = wasm_bindgen_futures::JsFuture::from(p).await;
            }
        }
    }
}

struct Pen<'a>(&'a Ctx);

impl Pen<'_> {
    fn rect(&self, color: &str, x: f64, y: f64, w: f64, h: f64) {
        self.0.set_fill_style_str(color);
        self.0.fill_rect(x, y, w, h);
    }
    fn text(&self, s: &str, font: &str, color: &str, x: f64, y: f64, align: &str) -> f64 {
        self.0.set_font(font);
        self.0.set_fill_style_str(color);
        self.0.set_text_align(align);
        let _ = self.0.fill_text(s, x, y);
        self.0.measure_text(s).map(|m| m.width()).unwrap_or(0.0)
    }
    fn spaced(&self, on: bool) {
        let _ = js_sys::Reflect::set(self.0, &"letterSpacing".into(), &JsValue::from_str(if on { "2.5px" } else { "0px" }));
    }
    fn bracket(&self, color: &str, x: f64, y: f64, dx: f64, dy: f64, len: f64, t: f64) {
        // corner at (x,y), arms going dx/dy (±1)
        self.rect(color, if dx > 0.0 { x } else { x - len }, if dy > 0.0 { y } else { y - t }, len, t);
        self.rect(color, if dx > 0.0 { x } else { x - t }, if dy > 0.0 { y } else { y - len }, t, len);
    }
}

fn fmt(v: Option<f32>) -> String {
    v.map(|a| format!("{a:.2}")).unwrap_or_else(|| "—".into())
}

/// Draws the card; returns a PNG data URL.
async fn render() -> Result<String, String> {
    let account = data("account", api::account()).await;
    let subjects: Vec<Subject> = data("grades", api::grades()).await.ok_or("Nema ocjena za izvoz (nisu učitane).")?;
    let absences = data("absences", api::absences()).await;
    fonts_ready().await;

    let rows = subjects.len() as f64;
    let table_top = 470.0;
    let h = table_top + 46.0 + rows * ROW + 150.0;
    let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let canvas: HtmlCanvasElement = doc.create_element("canvas").map_err(|_| "canvas")?.dyn_into().map_err(|_| "canvas")?;
    let scale = 2.0;
    canvas.set_width((W * scale) as u32);
    canvas.set_height((h * scale) as u32);
    let ctx: Ctx = canvas.get_context("2d").ok().flatten().ok_or("2d")?.dyn_into().map_err(|_| "2d")?;
    let _ = ctx.scale(scale, scale);
    ctx.set_text_baseline("alphabetic");
    let p = Pen(&ctx);

    // background + glow + frame
    p.rect(BG, 0.0, 0.0, W, h);
    if let Ok(g) = ctx.create_radial_gradient(140.0, 0.0, 0.0, 140.0, 0.0, 620.0) {
        let _ = g.add_color_stop(0.0, "rgba(255,107,26,0.10)");
        let _ = g.add_color_stop(1.0, "rgba(255,107,26,0)");
        ctx.set_fill_style_canvas_gradient(&g);
        ctx.fill_rect(0.0, 0.0, W, h);
    }
    ctx.set_stroke_style_str(LINE);
    ctx.set_line_width(1.0);
    ctx.stroke_rect(24.5, 24.5, W - 49.0, h - 49.0);
    p.bracket(EMBER, 24.0, 24.0, 1.0, 1.0, 34.0, 3.0);
    p.bracket(EMBER, W - 24.0, h - 24.0, -1.0, -1.0, 34.0, 3.0);

    // header: <d_> dnevnikd ............ IZVJEŠTAJ O USPJEHU
    ctx.set_stroke_style_str("#3d4148");
    ctx.stroke_rect(PAD + 0.5, 64.5, 92.0, 48.0);
    p.bracket(EMBER, PAD, 64.0, 1.0, 1.0, 9.0, 2.0);
    p.bracket(EMBER, PAD + 93.0, 113.0, -1.0, -1.0, 9.0, 2.0);
    let mut x = PAD + 14.0;
    for (s, c) in [("<d", TEXT), ("_", EMBER), (">", TEXT)] {
        x += p.text(s, &format!("500 25px {MONO}"), c, x, 97.0, "left");
    }
    p.text("dnevnikd", &format!("600 30px {HEAD}"), TEXT, PAD + 110.0, 99.0, "left");
    p.spaced(true);
    p.text("IZVJEŠTAJ O USPJEHU", &format!("600 15px {HEAD}"), EMBER2, W - PAD, 84.0, "right");
    p.spaced(false);
    let today = js_sys::Date::new_0();
    let date = format!("{}.{}.{}.", today.get_date(), today.get_month() + 1, today.get_full_year());
    p.text(&format!("stanje na dan {date}"), &format!("400 15px {MONO}"), FAINT, W - PAD, 106.0, "right");

    // student
    let (name, sub) = match &account {
        Some(a) => (a.full_name.clone(), format!("{} · {} · {}", a.school, a.class_level, a.school_year)),
        None => (String::new(), String::new()),
    };
    p.text(&name, &format!("600 46px {HEAD}"), TEXT, PAD, 196.0, "left");
    p.text(&sub, &format!("400 19px {BODY}"), MUTED, PAD, 230.0, "left");

    // summary band
    let finals: Vec<u8> = subjects.iter().filter_map(|s| s.average(0)).map(final_grade).collect();
    let overall = mean(&finals);
    p.rect(ROW_BG, PAD, 268.0, W - 2.0 * PAD, 150.0);
    p.rect(EMBER, PAD, 268.0, 3.0, 150.0);
    p.spaced(true);
    p.text("OPŠTI USPJEH", &format!("600 14px {HEAD}"), FAINT, PAD + 30.0, 304.0, "left");
    p.spaced(false);
    let col = overall.map(|o| grade_color(final_grade(o))).unwrap_or(FAINT);
    let w = p.text(&fmt(overall), &format!("400 66px {MONO}"), col, PAD + 28.0, 382.0, "left");
    p.text(overall.map(success_label).unwrap_or(""), &format!("600 30px {HEAD}"), TEXT, PAD + 48.0 + w, 378.0, "left");

    let total: usize = subjects.iter().map(|s| s.grades.len()).sum();
    let stats: Vec<(&str, String)> = vec![
        ("PREDMETA", finals.len().to_string()),
        ("OCJENA", total.to_string()),
        ("OPRAVDANI", absences.as_ref().map(|a| a.totals.justified.to_string()).unwrap_or("—".into())),
        ("NEOPRAVDANI", absences.as_ref().map(|a| a.totals.unjustified.to_string()).unwrap_or("—".into())),
    ];
    let mut sx = W - PAD - 30.0;
    for (label, v) in stats.iter().rev() {
        p.text(v, &format!("400 34px {MONO}"), TEXT, sx, 376.0, "right");
        p.spaced(true);
        p.text(label, &format!("600 12px {HEAD}"), FAINT, sx, 304.0, "right");
        p.spaced(false);
        sx -= 130.0;
    }

    // table
    let cols = [W - PAD - 330.0, W - PAD - 230.0, W - PAD - 120.0, W - PAD - 10.0];
    p.spaced(true);
    p.text("PREDMET", &format!("600 13px {HEAD}"), FAINT, PAD + 16.0, table_top + 26.0, "left");
    for (c, l) in cols.iter().zip(["I POL.", "II POL.", "PROSJEK", "ZAKLJ."]) {
        p.text(l, &format!("600 13px {HEAD}"), FAINT, *c, table_top + 26.0, "right");
    }
    p.spaced(false);
    p.rect(LINE, PAD, table_top + 40.0, W - 2.0 * PAD, 1.0);
    let mut y = table_top + 46.0;
    for (i, s) in subjects.iter().enumerate() {
        if i % 2 == 0 {
            p.rect(ROW_BG, PAD, y, W - 2.0 * PAD, ROW);
        }
        let base = y + ROW / 2.0 + 8.0;
        p.text(&s.name, &format!("500 21px {BODY}"), TEXT, PAD + 16.0, base, "left");
        for (c, sem) in [(cols[0], 1u8), (cols[1], 2u8)] {
            let f = s.average(sem).map(final_grade);
            p.text(&f.map(|v| v.to_string()).unwrap_or("—".into()), &format!("400 22px {MONO}"), f.map(grade_color).unwrap_or(FAINT), c - 18.0, base, "right");
        }
        let avg = s.average(0);
        p.text(&fmt(avg), &format!("400 20px {MONO}"), MUTED, cols[2], base, "right");
        if let Some(f) = avg.map(final_grade) {
            let bx = cols[3] - 38.0;
            ctx.set_stroke_style_str(grade_color(f));
            ctx.stroke_rect(bx + 0.5, y + 10.5, 38.0, ROW - 21.0);
            p.text(&f.to_string(), &format!("400 22px {MONO}"), grade_color(f), bx + 19.0, base, "center");
        } else {
            p.text("—", &format!("400 22px {MONO}"), FAINT, cols[3] - 19.0, base, "center");
        }
        y += ROW;
    }
    p.rect(LINE, PAD, y, W - 2.0 * PAD, 1.0);

    // footer: EDUKOM ─────────── <d_> dnevnikd · neslužbeni izvod
    let fy = h - 66.0;
    p.spaced(true);
    let lw = p.text("EDUKOM", &format!("600 13px {HEAD}"), FAINT, PAD, fy, "left");
    let rw = p.text("NESLUŽBENI IZVOD · DNEVNIKD", &format!("600 13px {HEAD}"), FAINT, W - PAD, fy, "right");
    p.spaced(false);
    p.rect(LINE, PAD + lw + 18.0, fy - 5.0, W - 2.0 * PAD - lw - rw - 36.0, 1.0);

    canvas.to_data_url_with_type("image/png").map_err(|_| "PNG greška".into())
}

/// Android: MediaStore via the activity's JS bridge (Pictures/dnevnikd, visible in Gallery).
/// Elsewhere: the backend writes to Downloads.
async fn save(url: &str, name: &str) -> Result<String, String> {
    let bridge = web_sys::window().and_then(|w| js_sys::Reflect::get(&w, &"DnevnikdAndroid".into()).ok()).filter(|b| b.is_object());
    let Some(bridge) = bridge else {
        return api::save_png(url, name).await;
    };
    let f: js_sys::Function = js_sys::Reflect::get(&bridge, &"savePng".into())
        .ok()
        .and_then(|f| f.dyn_into().ok())
        .ok_or("Android bridge bez savePng")?;
    let out = f
        .call2(&bridge, &JsValue::from_str(url), &JsValue::from_str(name))
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_else(|| "ERR:bridge".into());
    api::log_ui(if out.starts_with("OK:") { "ok" } else { "err" }, &format!("report card -> MediaStore: {out}")).await;
    match out.split_once(':') {
        Some(("OK", path)) => Ok(path.to_string()),
        Some((_, e)) => Err(e.to_string()),
        None => Err(out),
    }
}

/// "PNG izvještaj" button + preview overlay.
#[component]
pub fn ExportButton() -> impl IntoView {
    let (busy, set_busy) = signal(false);
    let preview = RwSignal::new(None::<(String, Result<String, String>)>);

    let go = move |_| {
        set_busy.set(true);
        spawn_local(async move {
            match render().await {
                Ok(url) => {
                    let d = js_sys::Date::new_0();
                    let name = format!("dnevnikd-izvjestaj-{}-{:02}-{:02}", d.get_full_year(), d.get_month() + 1, d.get_date());
                    let saved = save(&url, &name).await;
                    let _ = preview.try_set(Some((url, saved)));
                }
                Err(e) => {
                    let _ = preview.try_set(Some((String::new(), Err(e))));
                }
            }
            set_busy.try_set(false);
        });
    };

    view! {
        <button type="button" class="dzn-btn dzn-btn-ghost dzn-btn-sm" disabled=busy on:click=go>
            {move || if busy.get() { "Crtam…" } else { "PNG izvještaj" }}
        </button>
        {move || preview.get().map(|(url, saved)| view! {
            <div class="modal" on:click=move |_| preview.set(None)>
                <div class="modal-box dzn-card" on:click=|e| e.stop_propagation()>
                    {(!url.is_empty()).then(|| view! { <img class="report-img" src=url.clone() alt="Izvještaj" /> })}
                    {match saved {
                        Ok(path) => view! { <p class="dzn-mono report-path">"Sačuvano: "{path}</p> }.into_any(),
                        Err(e) => view! { <p class="dzn-error">{e}</p> }.into_any(),
                    }}
                    <div class="dzn-actions">
                        <button type="button" class="dzn-btn dzn-btn-primary dzn-btn-sm" on:click=move |_| preview.set(None)>"Zatvori"</button>
                    </div>
                </div>
            </div>
        })}
    }
}
