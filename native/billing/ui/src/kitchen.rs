//! The kitchen screen: tickets with a Ready button, and today's prep list.
use super::*;

#[derive(Serialize)]
struct ReadyArgs {
    no: i64,
    ready: bool,
}

#[component]
pub fn KitchenPage(app: App) -> impl IntoView {
    let k = RwSignal::new(Kitchen::default());
    load(app, "kitchen", k);
    // Waiting times grow even when nobody touches the screen.
    let open = RwSignal::new(true);
    spawn_local(async move {
        loop {
            pause(20_000).await;
            if open.try_get_untracked().is_none() {
                break;
            }
            if let Ok(v) = call::<Kitchen>("kitchen", Nothing {}).await {
                k.try_set(v);
            }
        }
    });
    let mark = move |no: i64, ready: bool| app.act("kot_ready", ReadyArgs { no, ready }, |_| ());
    view! {
        <main class="page">
            {nav(app)}
            <header><h1>{move || match k.with(|k| k.waiting.len()) { 0 => "Kitchen, nothing waiting".into(), n => format!("Kitchen, {n} waiting") }}</h1></header>
            {status(app)}
            <div class="tickets">
                <For each=move || k.get().waiting key=|t| (t.no, t.minutes) let:t>
                    <section class="ticket" class:late={t.minutes >= 15}>
                        <h2>{t.label}</h2>
                        <p>{format!("KOT {}, {}, {} min", t.no, t.time, t.minutes)}</p>
                        <ul>{t.lines.into_iter().map(|(n, q)| if q > 0 { view! { <li>{format!("{q} × {n}")}</li> }.into_any() } else { view! { <li class="bad">{format!("CANCEL {} × {n}", -q)}</li> }.into_any() }).collect_view()}</ul>
                        <button on:click=move |_| mark(t.no, true)>"Ready"</button>
                    </section>
                </For>
            </div>
            <Show when=move || k.with(|k| !k.done.is_empty())>
                <h3>"Just made"</h3>
                <div class="names white">{move || k.get().done.into_iter().map(|t| view! { <button on:click=move |_| mark(t.no, false)>{format!("{}, KOT {}: bring back", t.label, t.no)}</button> }).collect_view()}</div>
            </Show>
            <h3>"Prepare for today"</h3>
            {move || {
                let k = k.get();
                if k.expect.is_empty() {
                    view! { <p class="note">"This list fills in after a day or two of bills."</p> }.into_any()
                } else {
                    view! {
                        <p class="note">{format!("Average of {}.", k.basis)}</p>
                        <div class="two">
                            <section class="box"><h3>"Plates to expect"</h3>{pairs(k.expect.into_iter().map(|(n, q)| (n, q.to_string())).collect())}</section>
                            <section class="box"><h3>"To buy"</h3>{if k.buy.is_empty() { view! { <p>"There is enough of everything."</p> }.into_any() } else { pairs(k.buy).into_any() }}</section>
                        </div>
                    }.into_any()
                }
            }}
        </main>
    }
}

/// Two columns of plain lines.
pub fn pairs(rows: Vec<(String, String)>) -> impl IntoView {
    let none = rows.is_empty().then(|| view! { <p class="sum">"None"</p> });
    let rows = rows.into_iter().map(|(a, b)| view! { <p class="sum"><span>{a}</span><span>{b}</span></p> }).collect_view();
    view! { {none}{rows} }
}
