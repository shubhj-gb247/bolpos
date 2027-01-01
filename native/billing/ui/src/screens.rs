//! The second screens: the token display and the customer display, and the sheet that opens them.
use super::*;

#[derive(Serialize)]
struct Name {
    name: &'static str,
}
#[derive(Serialize)]
struct Shown {
    key: String,
    upi: Option<Paise>,
}

/// Mounts one of them. F11 or Escape leaves full screen, so the window can be moved to another monitor.
pub fn second<V: IntoView + 'static>(screen: impl FnOnce() -> V + 'static) {
    std::mem::forget(window_event_listener(leptos::ev::keydown, |e| {
        if matches!(e.key().as_str(), "F11" | "Escape") {
            e.prevent_default();
            spawn_local(async { let _ = call::<()>("full_screen", Nothing {}).await; });
        }
    }));
    leptos::mount::mount_to_body(move || view! { {screen()}<devices::Lost /> });
}

pub fn ask(app: App) {
    spawn_local(async move {
        let open = call::<Vec<String>>("open_screens", Nothing {}).await.unwrap_or_default();
        app.sheet.set(Some(Sheet::Screens(open)));
    });
}

pub fn sheet(app: App, open: Vec<String>) -> impl IntoView {
    app.note.set(Default::default());
    let all = [
        ("partner", "Partner", "Customers order by speaking"),
        ("kiosk", "Kiosk", "Customers order by touching the menu"),
        ("tokens", "Token display", "Which takeaways are being made, and which are ready"),
        ("customer", "Customer display", "The bill at the counter, and its UPI QR"),
    ];
    let run = move |cmd: &'static str, name| spawn_local(async move {
        match call::<()>(cmd, Name { name }).await {
            Ok(()) => app.sheet.set(None),
            Err(e) => app.note.set((e, true)),
        }
    });
    view! {
        <div class="stack">
            <h2>"Second screens"</h2>
            <p>"Each one fills a free monitor. Without a free monitor it opens in a window. Press F11 on it to switch between the two."</p>
            <div class="screens">{all.map(|(name, title, what)| {
                let on = open.iter().any(|o| o == name);
                view! {
                    <div><p><b>{title}</b><br/>{what}</p>
                        <button type="button" aria-label=format!("{} {title}", if on { "Close" } else { "Open" }) on:click=move |_| run(if on { "close_screen" } else { "open_screen" }, name)>{if on { "Close" } else { "Open" }}</button></div>
                }
            }).collect_view()}</div>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button></div>
        </div>
    }
}

/// Tells the customer display which bill is open, and whether its QR is on.
pub fn show_customer(key: String, upi: Option<Paise>) {
    spawn_local(async move { let _ = call::<()>("show_customer", Shown { key, upi }).await; });
}

/// Keeps the customer display on the bill that is open on the billing page.
pub fn follow(app: App) {
    Effect::new(move |_| {
        let key = app.open.get();
        // Payment says itself when its QR is on.
        if app.way.get() != Some(PayMode::Upi) && !app.sheet.with(|s| matches!(s, Some(Sheet::Split(_)))) {
            show_customer(key, None);
        }
    });
}

/// Asks again and again, and changes the screen only when the answer changed.
fn watch<T: DeserializeOwned + PartialEq + Clone + Send + Sync + 'static>(cmd: &'static str, into: RwSignal<T>, every: i32) {
    spawn_local(async move {
        loop {
            if let Ok(v) = call::<T>(cmd, Nothing {}).await {
                if into.with_untracked(|old| *old != v) {
                    into.set(v);
                }
            }
            pause(every).await;
        }
    });
}

#[component]
pub fn TokenScreen() -> impl IntoView {
    let t = RwSignal::new(Tokens::default());
    watch("tokens", t, 1500);
    let row = |v: Vec<String>| v.into_iter().map(|k| view! { <b>{k}</b> }).collect_view();
    view! {
        <div class="board">
            <section class="ready"><h1>"तैयार "<small>"Ready"</small></h1><div>{move || row(t.get().ready)}</div></section>
            <section><h1>"बन रहा है "<small>"Preparing"</small></h1><div>{move || row(t.get().preparing)}</div></section>
        </div>
    }
}

#[component]
pub fn CustomerScreen() -> impl IntoView {
    let app = App::new();
    let v = RwSignal::new(CustomerView::default());
    watch("customer_view", v, 500);
    let name = move || app.state.with(|s| s.settings.name.clone());
    view! {
        <div class="customer">{move || {
            let CustomerView { order, qr, paid } = v.get();
            if let Some(paid) = paid {
                return view! { <div class="hello"><h1>"धन्यवाद!"</h1><p>{format!("{} मिल गए। Payment received, thank you.", rupees(paid))}</p></div> }.into_any();
            }
            let Some(o) = order else {
                return view! { <div class="hello"><h1>{name()}</h1><p>"आपका स्वागत है। Welcome."</p></div> }.into_any();
            };
            let t = o.totals;
            let row = |label: &'static str, n: Paise| (n != 0).then(|| view! { <p><span>{label}</span><span>{rupees(n)}</span></p> });
            view! {
                <section class="items">
                    <h2>"आपका बिल "<small>"Your bill"</small></h2>
                    // The newest dish is at the bottom, so the list is kept there.
                    <div class="newest"><div>{o.lines.into_iter().map(|l| view! { <p><span>{format!("{} × {}", l.qty, l.name)}</span><span>{rupees(l.amount)}</span></p> }).collect_view()}</div></div>
                </section>
                <section class="due">
                    {row("Discount", -t.discount)}
                    {row("GST", t.cgst + t.sgst)}
                    <p><span>"कुल Total"</span></p>
                    <h1>{rupees(t.total)}</h1>
                    {qr.map(|q| view! { <svg class="qr" role="img" aria-label="UPI payment QR" viewBox=format!("-2 -2 {0} {0}", q.size + 4)><path d=q.path fill="#000" /></svg><p>"UPI से स्कैन कीजिए। Scan to pay."</p> })}
                </section>
            }.into_any()
        }}</div>
    }
}
