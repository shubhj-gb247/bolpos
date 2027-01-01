//! Khata: putting a bill on credit, who owes what, and money paid back.
use super::{bills::{choice, MODES}, *};

#[derive(Serialize)]
struct ReceiveArgs {
    id: i64,
    amount: Paise,
    mode: PayMode,
}

/// Opens the khata sheet for the bill on screen, with the people already on the khata.
pub fn ask(app: App) {
    let Some(order) = app.order().filter(|o| !o.lines.is_empty()) else { return };
    spawn_local(async move {
        match call::<Vec<Customer>>("khata", Nothing {}).await {
            Ok(people) => app.sheet.set(Some(Sheet::Khata(order, people))),
            Err(e) => app.note.set((e, true)),
        }
    });
}

pub fn khata_sheet(app: App, order: Order, people: Vec<Customer>) -> impl IntoView {
    app.note.set(Default::default());
    let total = order.totals.total;
    let key = StoredValue::new(order.key);
    let (name, phone) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let near = move || {
        let want = name.get().trim().to_lowercase();
        people.iter().filter(|c| c.name.to_lowercase().contains(&want) && c.name.to_lowercase() != want).take(6).cloned().collect::<Vec<_>>()
    };
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let who = Some(Who { name: name.get(), phone: phone.get() });
        app.act("pay", Pay { key: key.get_value(), parts: vec![(PayMode::Khata, total)], expected: total, who }, |_| ());
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{format!("{} on khata", order.label)}</h2>
            <p class="big">{rs(total)}</p>
            {field("Customer's name", "k_name", name)}
            <div class="names">{move || near().into_iter().map(|c| {
                let (n, p) = (c.name.clone(), c.phone.clone());
                view! { <button type="button" on:click=move |_| { name.set(n.clone()); phone.set(p.clone()); }>{format!("{}, owes {}", c.name, rs(c.owes))}</button> }
            }).collect_view()}</div>
            {field("Phone (optional)", "k_phone", phone)}
            {sheet_error(app)}
            <div class="act">
                <button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button>
                <button disabled=move || app.busy.get()>"Put on khata"</button>
            </div>
        </form>
    }
}

pub fn receive_sheet(app: App, c: Customer) -> impl IntoView {
    app.note.set(Default::default());
    let id = c.id;
    let (amount, mode) = (RwSignal::new(plain(c.owes, 2)), RwSignal::new(PayMode::Cash));
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        match fixed(&amount.get(), 2) {
            Some(amount) => app.act("khata_receive", ReceiveArgs { id, amount, mode: mode.get() }, |_| ()),
            None => app.note.set(("Type the amount as a number, such as 100".into(), true)),
        }
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{format!("Payment from {}", c.name)}</h2>
            <p>{format!("Owes {}", rs(c.owes))}</p>
            {field("Amount ₹", "k_amount", amount)}
            {choice(mode, MODES)}
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Received"</button></div>
        </form>
    }
}

pub fn entries_sheet(app: App, c: Customer) -> impl IntoView {
    view! {
        <div class="stack">
            <h2>{c.name}</h2>
            <p>{format!("Owes {}", rs(c.owes))}</p>
            <div class="log">{c.entries.into_iter().map(|(at, what, amount, who)| view! { <p class="sum"><span>{format!("{at}, {what}")}{by(&who)}</span><b>{rs(amount)}</b></p> }).collect_view()}</div>
            <div class="act"><button autofocus on:click=move |_| app.sheet.set(None)>"Done"</button></div>
        </div>
    }
}

#[component]
pub fn KhataPage(app: App) -> impl IntoView {
    let people = RwSignal::new(Vec::<Customer>::new());
    let find = RwSignal::new(String::new());
    load(app, "khata", people);
    let rows = move || {
        let want = find.get().trim().to_lowercase();
        let mut v: Vec<_> = people.get().into_iter().filter(|c| c.name.to_lowercase().contains(&want) || c.phone.contains(&want)).collect();
        v.sort_by_key(|c| -c.owes); // who owes most comes first
        v
    };
    view! {
        <main class="page">
            <header>
                <h1>{move || people.with(|p| match p.iter().filter(|c| c.owes > 0).count() {
                    0 => "Nobody owes you anything".to_owned(),
                    n => format!("{} to collect from {n} {}", rs(p.iter().map(|c| c.owes.max(0)).sum()), if n == 1 { "person" } else { "people" }),
                })}</h1>
                <input class="find" aria-label="Find a customer" placeholder="Name or phone" bind:value=find />
                {said::speak(app)}
            </header>
            {status(app)}
            <div class="list">
                <Show when=move || rows().is_empty()><p class="none">"Nobody here. To add someone, open a bill and press Khata."</p></Show>
                <For each=rows key=|c| (c.id, c.owes, c.phone.clone(), c.entries.len()) let:c>
                    {
                        let (a, b) = (c.clone(), c.clone());
                        view! {
                            <div class="entry">
                                <div><b>{c.name}</b><small>{c.phone}</small></div>
                                <span class="money">{rs(c.owes)}</span>
                                <button on:click=move |_| app.sheet.set(Some(Sheet::Entries(a.clone())))>"History"</button>
                                <button disabled={c.owes <= 0} on:click=move |_| app.sheet.set(Some(Sheet::Receive(b.clone())))>"Receive"</button>
                            </div>
                        }
                    }
                </For>
            </div>
        </main>
    }
}
