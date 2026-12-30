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
            {nav(app)}
            <header>
                <h1>"Report"</h1>
                <button class="quiet" aria-label="Day before" on:click=move |_| back.update(|b| *b += 1)>"‹"</button>
                <b class="day">{move || report.with(|r| r.day.clone())}</b>
                <button class="quiet" aria-label="Day after" disabled=move || back.get() == 0 on:click=move |_| back.update(|b| *b = b.saturating_sub(1))>"›"</button>
                <Show when=move || back.get() == 0><button class="quiet" on:click=move |_| app.sheet.set(Some(Sheet::Expense))>"+ Expense"</button></Show>
                <button class="quiet" on:click=move |_| app.act("print_report", Back { back: back.get() }, |_| ())>"Print"</button>
            </header>
            {status(app)}
            {move || {
                let r = report.get();
                let today = back.get() == 0;
                let money = |rows: Vec<(String, Paise)>| pairs(rows.into_iter().map(|(n, p)| (n, rupees(p))).collect());
                view! {
                    <div class="two">
                        <section class="box">
                            {money(vec![("Sales".into(), r.sales), ("Refunds".into(), -r.refunds), ("Expenses".into(), -r.expenses)])}
                            <p class="total"><span>"Left"</span><b>{rupees(r.left)}</b></p>
                            <p class="note">{format!("{} bills. Sales include {} GST, after {} discount.", r.bills, rupees(r.gst), rupees(r.discounts))}</p>
                        </section>
                        <section class="box">
                            <h3>"How it was paid"</h3>
                            {money(r.modes)}
                            {(r.khata_back > 0).then(|| pairs(vec![("Khata paid back".into(), rupees(r.khata_back))]))}
                        </section>
                        <section class="box"><h3>"Dishes sold"</h3>{pairs(r.dishes.into_iter().map(|(n, q)| (n, q.to_string())).collect())}</section>
                        <section class="box">
                            <h3>"Expenses"</h3>
                            {r.spent.is_empty().then(|| pairs(vec![]))}
                            {r.spent.into_iter().map(|e| view! {
                                <p class="sum"><span>{format!("{}, {}{}", e.what, e.mode, if e.who.is_empty() { String::new() } else { format!(", {}", e.who) })}</span><span>{rupees(e.amount)}
                                    {(today && !e.fixed).then(|| view! { <button class="link gap" aria-label=format!("Remove {}", e.what) on:click=move |_| app.act("remove_expense", Id { id: e.id }, |_| ())>"Remove"</button> })}</span></p>
                            }).collect_view()}
                            <h3 class="next">"Wasted"</h3>
                            {pairs(r.wasted)}
                            <h3 class="next">"Count differences"</h3>
                            {pairs(r.differences)}
                        </section>
                    </div>
                }
            }}
        </main>
    }
}
