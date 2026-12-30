//! The manager's phone: who is at work, orders from Partner that wait for the money, and stock.
use super::{owner::{doing, far, late, stock}, *};

#[derive(Serialize)]
struct Paid {
    id: i64,
    expected: Paise,
}

#[component]
pub fn Manager(role: RwSignal<Option<Role>>) -> impl IntoView {
    let (home, lost, note, busy, page) = (RwSignal::new(None::<ManagerHome>), RwSignal::new(String::new()), Note::default(), RwSignal::new(false), RwSignal::new(0));
    let ask = || ("manager_home", Args::None {});
    follow(ask, home, lost);
    Effect::new(move |_| {
        page.track();
        note.set(Default::default());
    });
    let h = Memo::new(move |_| home.get().unwrap_or_default());
    let paid = move |id: i64, expected: Paise| {
        busy.set(true);
        spawn_local(async move {
            match shop::<Done>("manager_paid", Paid { id, expected }).await {
                Ok(d) => note.set((d.note, false)),
                Err(e) => note.set((e, true)),
            }
            refresh(&ask, home, lost).await;
            busy.set(false);
        });
    };
    let known = move || home.with(|h| h.is_some());
    let missing = move || h.get().team.iter().filter(|p| late(p)).count();
    let working = move || h.get().team.iter().filter(|p| p.now_in).count();
    let orders = Signal::derive(move || h.get().orders.len());
    view! {
        <Show when=move || page.get() == 0>
            <header><div class="between"><span>{move || h.get().shop}</span><span>{move || h.get().time}</span></div>
                <h1 class="small">{move || if known() { format!("{} working{}", working(), match missing() { 0 => String::new(), n => format!(", {n} missing") }) } else { "…".into() }}</h1></header>
            <main>
                {move || h.get().team.into_iter().map(|p| view! {
                    <section class="card">
                        <div class="between"><h2>{p.name.clone()}</h2><b class:bad=late(&p)>{doing(&p)}</b></div>
                        <p class="mute">{p.today.map_or("No duty today".into(), |(a, b)| format!("Duty {} to {}", at(a), at(b % 1440)))}</p>
                        {p.visits.iter().map(|v| view! { <p>{format!("Came {}, {}", v.came, far(v.came_far))}</p> }).collect_view()}
                        {(p.late > 10 && !p.visits.is_empty()).then(|| view! { <p class="bad">{format!("{} min late", p.late)}</p> })}
                    </section>
                }).collect_view()}
                <Show when=move || known() && h.get().team.is_empty()><section class="card"><p>"Staff are added on the billing computer, on the Staff page."</p></section></Show>
                <section class="card"><Leave role ask="Disconnect this phone" sure="Yes, disconnect. A new code is needed after that" /></section>
            </main>
        </Show>
        <Show when=move || page.get() == 1>
            <header><p>"Orders from Partner"</p><h1 class="small">{move || match orders.get() { _ if !known() => "…".into(), 0 => "Nothing is waiting".into(), 1 => "1 waits for payment".into(), n => format!("{n} wait for payment") }}</h1></header>
            <main>
                <For each=move || h.get().orders key=|o| (o.id, o.total, o.name.clone()) let:o>{
                    let (id, total, upi) = (o.id, o.total, o.how == PayMode::Upi.label());
                    view! {
                        <section class="card stack">
                            <div class="between"><h2>{o.label.clone()}</h2><b>{rupees(total)}</b></div>
                            <p>{o.items.clone()}</p>
                            <p class="mute">{format!("{}, {}{}", o.how, o.time, if o.name.is_empty() { String::new() } else { format!(", {} {}", o.name, o.phone) })}</p>
                            {upi.then(|| view! { <p>"Check that the money has arrived before you press."</p> })}
                            <button class="main" disabled=busy on:click=move |_| paid(id, total)>{if upi { "UPI received" } else { "Paid in Cash" }}</button>
                        </section>
                    }
                }</For>
                <section class="card"><p>"The kitchen gets an order, and the customer the token, when you confirm the payment."</p></section>
            </main>
        </Show>
        {move || page.get().eq(&2).then(|| stock(Signal::derive(move || h.get().stock)))}
        <Show when=move || note.with(|n| !n.0.is_empty())><p class="note" class:bad=move || note.with(|n| n.1) role="status">{move || note.get().0}</p></Show>
        {lost_bar(lost)}
        {tabs(page, vec![("Team", PERSON, Signal::stored(0)), ("Orders", "M6 3h12v18l-3-2-3 2-3-2-3 2zM9 8h6M9 12h6", orders), ("Stock", BOX, Signal::stored(0))])}
    }
}
