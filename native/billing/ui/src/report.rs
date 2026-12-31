//! The day report, and cash expenses such as milk and gas.
use super::{bills::{choice, Back, MODES}, kitchen::pairs, *};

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
                <h1>"Report"</h1>
                <button class="quiet" aria-label="Day before" on:click=move |_| back.update(|b| *b += 1)>"‹"</button>
                <b class="day">{move || report.with(|r| r.day.clone())}</b>
                <button class="quiet" aria-label="Day after" disabled=move || back.get() == 0 on:click=move |_| back.update(|b| *b = b.saturating_sub(1))>"›"</button>
                <Show when=move || back.get() == 0><button class="quiet" on:click=move |_| app.sheet.set(Some(Sheet::Expense))>"+ Expense"</button></Show>
                <button class="quiet" on:click=move |_| app.act("print_report", Back { back: back.get() }, |_| ())>"Print"</button>
                {said::speak(app)}
            </header>
            {status(app)}
            {move || {
                let r = report.get();
                let today = back.get() == 0;
                let most = r.dishes.iter().map(|d| d.1).max().unwrap_or(1).max(1);
                let money = |rows: Vec<(String, Paise)>| pairs(rows.into_iter().map(|(n, p)| (n, rupees(p))).collect());
                view! {
                    <section class="box day-sum">
                        <div><span>{if today { "Left today" } else { "Left" }}</span><b class="big">{rupees(r.left)}</b></div>
                        <div><span>{format!("Sales, with {} GST", rupees(r.gst))}</span><b>{rupees(r.sales)}</b>{(r.discounts > 0).then(|| view! { <span>{format!("after {} discount", rupees(r.discounts))}</span> })}</div>
                        <div><span>"Expenses"</span><b>{rupees(-r.expenses)}</b></div>
                        {(r.refunds > 0).then(|| view! { <div><span>"Refunds"</span><b>{rupees(-r.refunds)}</b></div> })}
                        <div><span>"Bills"</span><b>{r.bills}</b></div>
                    </section>
                    <div class="two">
                        <section class="box"><h3>"Dishes sold"</h3>
                            {r.dishes.is_empty().then(|| pairs(vec![]))}
                            {r.dishes.into_iter().map(|(n, q)| view! { <p class="sold"><span>{n}</span><i><i style:width=format!("{}%", q * 100 / most)></i></i><b>{q}</b></p> }).collect_view()}
                        </section>
                        <div class="stack">
                        <section class="box">
                            <h3>"How it was paid"</h3>
                            <div class="share" aria-hidden="true">{r.modes.iter().filter(|m| m.1 > 0).map(|m| view! { <i style:flex-grow=(m.1 / 100).max(1).to_string()></i> }).collect_view()}</div>
                            <div class="keys-to">{money(r.modes.into_iter().filter(|m| m.1 > 0).collect())}</div>
                            {(r.khata_back > 0).then(|| pairs(vec![("Khata paid back".into(), rupees(r.khata_back))]))}
                        </section>
                        <section class="box">
                            <h3>"Expenses"</h3>
                            {r.spent.is_empty().then(|| pairs(vec![]))}
                            {r.spent.into_iter().map(|e| view! {
                                <p class="sum"><span>{format!("{}, {}{}", e.what, e.mode, if e.who.is_empty() { String::new() } else { format!(", {}", e.who) })}</span><span>{rupees(e.amount)}
                                    {(today && !e.fixed).then(|| view! { <button class="link gap" aria-label=format!("Remove {}", e.what) on:click=move |_| app.act("remove_expense", Id { id: e.id }, |_| ())>"Remove"</button> })}</span></p>
                            }).collect_view()}
                        </section>
                        <section class="box">
                            <h3>"Wasted"</h3>
                            {pairs(r.wasted)}
                            <h3 class="next">"Count differences"</h3>
                            {pairs(r.differences)}
                        </section>
                        </div>
                    </div>
                }
            }}
        </main>
    }
}
