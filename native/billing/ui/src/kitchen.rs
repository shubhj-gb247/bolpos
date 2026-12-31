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
        <main class="page full">
            <header>
                <p class="lead"><b>{move || match k.with(|k| k.waiting.len()) { 0 => "Nothing to cook.".to_owned(), 1 => "1 order to cook.".to_owned(), n => format!("{n} orders to cook.") }}</b>
                    {move || k.with(|k| k.waiting.first().filter(|t| t.minutes >= till::LATE && k.waiting.len() > 1).map(|t| format!(" {} has waited longest.", till::named(&t.label))))}</p>
                {said::speak(app)}
            </header>
            {status(app)}
            <div class="orders">
                <For each=move || { let mut n = 0; k.get().waiting.into_iter().map(|t| { n += 1; (n == 1, t) }).collect::<Vec<_>>() } key=|t| (t.0, t.1.no, t.1.minutes) let:t>
                    {
                        let (first, t) = t;
                        view! {
                            <section class="card order">
                                <div class="head"><div><b>{till::named(&t.label)}</b><small>{format!("KOT {}, {}", t.no, t.time)}</small></div><span class:risk={t.minutes >= till::LATE}>{match t.minutes { 0 => "Just now".into(), m => till::span(m) }}</span></div>
                                <ul>{t.lines.into_iter().map(|(n, q)| if q > 0 { view! { <li><span>{q}</span>{n}</li> }.into_any() } else { view! { <li class="bad"><span>{-q}</span><s>{n}</s>" Cancelled"</li> }.into_any() }).collect_view()}</ul>
                                <button class="btn" class:main=first on:click=move |_| mark(t.no, true)>"Ready"</button>
                            </section>
                        }
                    }
                </For>
            </div>
            <Show when=move || k.with(|k| !k.done.is_empty())>
                <h2>"Just made"</h2>
                <div class="names">{move || k.get().done.into_iter().map(|t| view! { <button on:click=move |_| mark(t.no, false)>{format!("{}, KOT {}: bring back", t.label, t.no)}</button> }).collect_view()}</div>
            </Show>
            <h2>"Prepare for today"</h2>
            {move || {
                let k = k.get();
                if k.expect.is_empty() {
                    view! { <p class="said">"This list fills in after a day or two of bills."</p> }.into_any()
                } else {
                    view! {
                        <p class="said">{format!("Average of {}.", k.basis)}</p>
                        <div class="two">
                            <section class="box"><h2>"Plates to expect"</h2>{pairs(k.expect.into_iter().map(|(n, q)| (n, q.to_string())).collect())}</section>
                            <section class="box"><h2>"To buy"</h2>{if k.buy.is_empty() { view! { <p>"There is enough of everything."</p> }.into_any() } else { pairs(k.buy).into_any() }}</section>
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
