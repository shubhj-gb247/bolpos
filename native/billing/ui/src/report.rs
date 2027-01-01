//! The day report, and cash expenses such as milk and gas.
use super::{bills::{choice, day_picker, Back, MODES}, kitchen::pairs, *};

#[derive(Serialize)]
struct ExpenseArgs {
    what: String,
    amount: Paise,
    mode: PayMode,
}

pub fn expense_sheet(app: App) -> impl IntoView {
    app.note.set(Default::default());
    let (what, amount, mode) = (RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(PayMode::Cash));
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        match fixed(&amount.get(), 2) {
            Some(amount) => app.act("add_expense", ExpenseArgs { what: what.get(), amount, mode: mode.get() }, |_| ()),
            None => app.note.set(("Type the amount as a number, such as 100".into(), true)),
        }
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>"New expense"</h2>
            {field("What for", "e_what", what)}
            {field("Amount ₹", "e_amount", amount)}
            {choice(mode, MODES)}
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Save"</button></div>
        </form>
    }
}

/// Amounts beside each other: one quiet bar each.
fn bars(rows: Vec<(String, i64, String)>) -> impl IntoView {
    let most = rows.iter().map(|r| r.1).max().unwrap_or(1).max(1);
    let none = rows.is_empty().then(|| pairs(vec![]));
    let rows = rows.into_iter().map(|(n, much, shown)| view! { <p class="sold"><span>{n}</span><i><i style:width=format!("{}%", much * 100 / most)></i></i><b>{shown}</b></p> }).collect_view();
    view! { {none}{rows} }
}

/// What the owner has to do today: goods to approve, and what runs out.
fn needs(app: App) -> impl IntoView {
    let stock = RwSignal::new(Vec::<Ingredient>::new());
    load(app, "stock", stock);
    let low = move || stock.with(|s| s.iter().filter(|i| stock::is_low(i)).map(|i| format!("{}, {} {} left", i.name, plain(i.stock, 3), i.unit)).collect::<Vec<_>>());
    view! {
        {said::waiting(app)}
        <Show when=move || !low().is_empty()>
            <section class="card">
                <div class="entry"><div><b class="ask">{move || match low().len() { 1 => "1 thing is running out".to_owned(), n => format!("{n} things are running out") }}</b><small>{move || low().join(". ")}</small></div>
                    <button class="btn main" on:click=move |_| app.go(Page::Buy)>"Buy more"</button></div>
            </section>
        </Show>
    }
}

#[component]
pub fn ReportPage(app: App) -> impl IntoView {
    let back = RwSignal::new(0u64);
    let report = RwSignal::new(Report::default());
    Effect::new(move |_| {
        app.state.track();
        let want = back.get();
        spawn_local(async move {
            match call::<Report>("report", Back { back: want }).await {
                Ok(r) if back.try_get_untracked() == Some(want) => { report.try_set(r); }
                Ok(_) => {}
                Err(e) => app.note.set((e, true)),
            }
        });
    });
    view! {
        <main class="page">
            <header>
                <h1>{move || report.with(|r| format!("{} {}", rs(r.sales), if back.get() == 0 { "so far today" } else { "sold" }))}</h1>
                <button class="quiet" aria-label="Day before" on:click=move |_| back.update(|b| *b += 1)>"‹"</button>
                {day_picker(move || report.with(|r| r.day.clone()), move || report.with(|r| r.today.clone()), back)}
                <button class="quiet" aria-label="Day after" disabled=move || back.get() == 0 on:click=move |_| back.update(|b| *b = b.saturating_sub(1))>"›"</button>
                <Show when=move || back.get() == 0><button class="quiet" on:click=move |_| app.sheet.set(Some(Sheet::Expense))>"+ Expense"</button></Show>
                <button class="quiet" on:click=move |_| app.act("print_report", Back { back: back.get() }, |_| ())>"Print"</button>
                {said::speak(app)}
            </header>
            {status(app)}
            {move || {
                let r = report.get();
                let today = back.get() == 0;
                let money = |rows: Vec<(String, Paise)>| bars(rows.into_iter().map(|(n, p)| (n, p, rs(p))).collect());
                let mut less = vec![];
                (r.expenses > 0).then(|| less.push(format!("{} expenses", rs(r.expenses))));
                (r.refunds > 0).then(|| less.push(format!("{} refunds", rs(r.refunds))));
                let mut story = format!("From {} {}, with {} GST", r.bills, if r.bills == 1 { "bill" } else { "bills" }, rs(r.gst));
                (r.discounts > 0).then(|| story += &format!(" and after {} discount", rs(r.discounts)));
                story += &if less.is_empty() { ".".to_owned() } else { format!(". After {}, {} is left.", less.join(" and "), rs(r.left)) };
                view! {
                    <p class="said">{story}</p>
                    {today.then(|| needs(app))}
                    <div class="two">
                        <section class="card soft"><h2>"What sold"</h2>{bars(r.dishes.into_iter().map(|(n, q)| (n, q, q.to_string())).collect())}</section>
                        <div class="stack">
                        <section class="card soft">
                            <h2>"How it was paid"</h2>
                            {money(r.modes.into_iter().filter(|m| m.1 > 0).collect())}
                            {(r.khata_back > 0).then(|| pairs(vec![("Khata paid back".into(), rs(r.khata_back))]))}
                        </section>
                        <section class="card soft">
                            <h2>"Expenses"</h2>
                            {r.spent.is_empty().then(|| pairs(vec![]))}
                            {r.spent.into_iter().map(|e| view! {
                                <p class="sum"><span>{format!("{}, {}{}", e.what, e.mode, if e.who.is_empty() { String::new() } else { format!(", {}", e.who) })}</span><span>{rs(e.amount)}
                                    {(today && !e.fixed).then(|| view! { <button class="link gap" aria-label=format!("Remove {}", e.what) on:click=move |_| app.act("remove_expense", Id { id: e.id }, |_| ())>"Remove"</button> })}</span></p>
                            }).collect_view()}
                        </section>
                        <section class="card soft"><h2>"Wasted"</h2>{pairs(r.wasted)}</section>
                        <section class="card soft"><h2>"Count differences"</h2>{pairs(r.differences)}</section>
                        </div>
                    </div>
                }
            }}
        </main>
    }
}
