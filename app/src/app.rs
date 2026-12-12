use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api;
use crate::views::{
    absences::Absences, boot::Boot, fmt_ts, grades::Grades, login::Login, overview::Overview, schedule::Schedule,
    settings::SettingsPage, Logo, Net,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Auth {
    Checking,
    Out,
    In,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Pregled,
    Ocjene,
    Izostanci,
    Raspored,
    Postavke,
}

#[component]
pub fn App() -> impl IntoView {
    let (auth, set_auth) = signal(Auth::Checking);
    let (login_err, set_login_err) = signal(None::<String>);
    provide_context(set_auth);
    provide_context(Net { stale_since: RwSignal::new(None), force_until: RwSignal::new(0.0), epoch: RwSignal::new(0) });

    move || match auth.get() {
        Auth::Checking => view! { <Boot set_login_err=set_login_err /> }.into_any(),
        Auth::Out => view! { <Login error=login_err /> }.into_any(),
        Auth::In => view! { <Shell /> }.into_any(),
    }
}

pub fn do_logout(set_auth: WriteSignal<Auth>) {
    spawn_local(async move {
        let _ = api::logout().await;
        set_auth.set(Auth::Out);
    });
}

/// Re-mount the current screen and skip the "fresh cache" shortcut for a few seconds.
pub fn refresh(net: Net) {
    net.force_until.set(js_sys::Date::now() + 10_000.0);
    net.epoch.update(|e| *e += 1);
}

const BACK_HOOK: &str = "__dnevnikdBack";

/// Android's back button asks `window.__dnevnikdBack()` first (see MainActivity.kt): it closes
/// the topmost thing open and returns true, or returns false at the root so the activity can
/// do its "press again to exit".
fn install_back_handler(page: ReadSignal<Page>, set_page: WriteSignal<Page>, sheet: crate::views::SubjectSheet) {
    use wasm_bindgen::{closure::Closure, JsCast, JsValue};
    let Some(win) = web_sys::window() else { return };
    let hook = Closure::<dyn Fn() -> bool>::new(move || {
        // a modal (report preview, …) closes by clicking its backdrop
        let modal = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.query_selector(".modal").ok().flatten())
            .and_then(|m| m.dyn_into::<web_sys::HtmlElement>().ok());
        if let Some(m) = modal {
            m.click();
            return true;
        }
        if sheet.0.get_untracked().is_some() {
            sheet.0.set(None);
            return true;
        }
        if page.get_untracked() != Page::Pregled {
            set_page.set(Page::Pregled);
            return true;
        }
        false
    });
    let _ = js_sys::Reflect::set(&win, &JsValue::from_str(BACK_HOOK), hook.as_ref());
    hook.forget();
    on_cleanup(move || {
        if let Some(w) = web_sys::window() {
            let _ = js_sys::Reflect::delete_property(&w, &JsValue::from_str(BACK_HOOK));
        }
    });
}

const PULL_MAX: f64 = 90.0;
const PULL_GO: f64 = 64.0;

#[component]
fn Shell() -> impl IntoView {
    let (page, set_page) = signal(Page::Pregled);
    provide_context(set_page);
    let sheet = crate::views::SubjectSheet(RwSignal::new(None));
    provide_context(sheet);
    let set_auth = expect_context::<WriteSignal<Auth>>();
    let net = expect_context::<Net>();
    let upd = crate::views::update::Upd { info: RwSignal::new(None) };
    provide_context(upd);
    crate::views::update::auto_check(upd);
    let account = crate::views::fetch_cached("account", api::account());
    let name = move || account.get().and_then(|r| r.ok()).map(|a| a.full_name).unwrap_or_default();
    install_back_handler(page, set_page, sheet);

    // pull down at the top of the page to refresh (touch screens)
    let main_ref = NodeRef::<leptos::html::Main>::new();
    let pull = RwSignal::new(0.0f64);
    let start_y = StoredValue::new(None::<f64>);
    let touch_y = |ev: &web_sys::TouchEvent| ev.touches().get(0).map(|t| t.client_y() as f64);
    let on_start = move |ev: web_sys::TouchEvent| {
        let top = main_ref.get_untracked().map(|m| m.scroll_top()).unwrap_or(1);
        start_y.set_value(if top <= 0 { touch_y(&ev) } else { None });
    };
    let on_move = move |ev: web_sys::TouchEvent| {
        if let (Some(y0), Some(y)) = (start_y.get_value(), touch_y(&ev)) {
            pull.set(((y - y0) * 0.5).clamp(0.0, PULL_MAX));
        }
    };
    let on_end = move |_: web_sys::TouchEvent| {
        if pull.get_untracked() >= PULL_GO {
            refresh(net);
        }
        start_y.set_value(None);
        pull.set(0.0);
    };

    let item = move |p: Page, label: &'static str| {
        view! {
            <button type="button" class="dzn-nav-item" class:on=move || page.get() == p on:click=move |_| { sheet.0.set(None); set_page.set(p) }>
                {label}
            </button>
        }
    };

    view! {
        <div class="shell">
            <aside class="side">
                <header class="dzn-brand">
                    <div class="dzn-brand-row">
                        <Logo />
                        <div class="dzn-brand-title">"dnevnikd"</div>
                    </div>
                    <div class="dzn-brand-tag">{name}</div>
                </header>
                <nav class="dzn-nav">
                    {item(Page::Pregled, "Pregled")}
                    {item(Page::Ocjene, "Ocjene")}
                    {item(Page::Izostanci, "Izostanci")}
                    {item(Page::Raspored, "Raspored")}
                    {item(Page::Postavke, "Postavke")}
                </nav>
                <button type="button" class="dzn-btn dzn-btn-ghost refresh-btn" on:click=move |_| refresh(net)>"↻ Osvježi"</button>
                <button type="button" class="dzn-btn dzn-btn-ghost danger logout" on:click=move |_| do_logout(set_auth)>
                    "Odjava"
                </button>
                <footer class="dzn-foot side-foot"><span>"EDUKOM"</span><span class="dzn-foot-line"></span><span>"v0.1"</span></footer>
            </aside>
            <main class="content" node_ref=main_ref on:touchstart=on_start on:touchmove=on_move on:touchend=on_end>
                <div class="pull" class:go=move || pull.get().ge(&PULL_GO) style=move || format!("height:{:.0}px", pull.get())>
                    <span class="dzn-mono">{move || if pull.get() >= PULL_GO { "↻ pusti za osvježavanje" } else { "↓ povuci" }}</span>
                </div>
                {move || upd.info.get().map(|i| view! {
                    <div class="update-bar">
                        <span class="dzn-chip on">"Novo"</span>
                        <span>"Dostupna je verzija "<b class="dzn-mono">{i.version}</b></span>
                        <button type="button" class="dzn-btn dzn-btn-primary dzn-btn-sm" on:click=move |_| set_page.set(Page::Postavke)>"Ažuriraj"</button>
                    </div>
                })}
                {move || net.stale_since.get().map(|ts| view! {
                    <div class="offline-bar">
                        <span class="dzn-chip warn">"Offline"</span>
                        <span class="dzn-mono">{if ts > 0 { format!("sačuvani podaci od {}", fmt_ts(ts)) } else { "sačuvani podaci".to_string() }}</span>
                        <button type="button" class="dzn-btn dzn-btn-ghost dzn-btn-sm" on:click=move |_| refresh(net)>"Pokušaj ponovo"</button>
                    </div>
                })}
                {move || sheet.0.get().map(|c| view! { <crate::views::grades::SubjectOverlay course=c /> })}
                {move || { net.epoch.track(); match page.get() {
                    Page::Pregled => view! { <Overview account=account /> }.into_any(),
                    Page::Ocjene => view! { <Grades /> }.into_any(),
                    Page::Izostanci => view! { <Absences /> }.into_any(),
                    Page::Raspored => view! { <Schedule /> }.into_any(),
                    Page::Postavke => view! { <SettingsPage /> }.into_any(),
                }}}
            </main>
        </div>
    }
}
