use leptos::prelude::*;
use leptos::task::spawn_local;

use super::Logo;
use crate::api;

#[component]
pub fn Login(error: ReadSignal<Option<String>>) -> impl IntoView {
    let (busy, set_busy) = signal(false);
    let (local_err, set_local_err) = signal(None::<String>);

    let start = move |_| {
        set_busy.set(true);
        spawn_local(async move {
            // On success the window navigates to Microsoft and comes back when done.
            if let Err(e) = api::login_start().await {
                set_local_err.set(Some(e));
                set_busy.set(false);
            }
        });
    };
    let err = move || local_err.get().or_else(|| error.get()).unwrap_or_default();

    view! {
        <div class="login">
            <div class="login-box">
                <header class="dzn-brand">
                    <div class="dzn-brand-row">
                        <Logo />
                        <div class="dzn-brand-title">"dnevnikd"</div>
                    </div>
                    <div class="dzn-brand-tag">"Lični klijent za Edukom e-dnevnik"<span class="dzn-blink">"_"</span></div>
                </header>
                <div class="dzn-card">
                    <div class="dzn-card-head">
                        <div class="dzn-title">"Prijava"</div>
                        <div class="dzn-sub">"Školski Microsoft nalog"<span class="dzn-mono">"@edukom.org"</span></div>
                    </div>
                    <p class="dzn-muted">
                        "Lozinku unosiš samo na Microsoftovoj stranici. dnevnikd je ne vidi i ne čuva."
                    </p>
                    <p class="dzn-error">{err}</p>
                    <div class="dzn-actions">
                        <button type="button" class="dzn-btn dzn-btn-primary" disabled=busy on:click=start>
                            <span>{move || if busy.get() { "Otvaram…" } else { "Prijavi se" }}</span>
                            <span class="dzn-btn-arrow">"→"</span>
                        </button>
                    </div>
                </div>
                <footer class="dzn-foot"><span>"UCENIK.EDUKOM.ORG"</span><span class="dzn-foot-line"></span><span>"v0.1"</span></footer>
            </div>
        </div>
    }
}
