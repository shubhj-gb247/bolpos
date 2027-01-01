//! Discount, split payment, and the page of paid bills with reprint and refund.
use super::*;

#[derive(Serialize)]
pub struct SetDiscount {
    pub key: String,
    pub discount: Discount,
}
#[derive(Serialize)]
pub struct Back {
    pub back: u64,
}
#[derive(Serialize)]
struct RefundArgs {
    id: i64,
    amount: Paise,
    mode: PayMode,
    why: String,
}

/// Buttons to pick one of a few values.
pub fn choice<T: Copy + PartialEq + Send + Sync + 'static>(picked: RwSignal<T>, all: &[(T, &'static str)]) -> impl IntoView {
    let buttons = all.iter().map(|(v, name)| {
        let (v, name) = (*v, *name);
        view! { <button type="button" aria-pressed=move || if picked.get() == v { "true" } else { "false" } class:on=move || picked.get() == v on:click=move |_| picked.set(v)>{name}</button> }
    });
    view! { <div class="cats pick">{buttons.collect_view()}</div> }
}

pub const MODES: &[(PayMode, &str)] = &[(PayMode::Cash, "Cash"), (PayMode::Upi, "UPI"), (PayMode::Card, "Card")];

pub fn discount_sheet(app: App, order: Order) -> impl IntoView {
    app.note.set(Default::default());
    let (percent, start) = match order.discount {
        Discount::None => (true, String::new()),
        Discount::Percent(p) => (true, plain(p, 2)),
        Discount::Amount(a) => (false, plain(a, 2)),
    };
    let (percent, much) = (RwSignal::new(percent), RwSignal::new(start));
    let set = StoredValue::new(order.key);
    let send = move |discount| app.act("set_discount", SetDiscount { key: set.get_value(), discount }, |_| ());
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        match fixed(&much.get(), 2) {
            Some(n) => send(if percent.get() { Discount::Percent(n) } else { Discount::Amount(n) }),
            None => app.note.set(("Type the discount as a number, such as 10".into(), true)),
        }
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{format!("Discount on {}", order.label)}</h2>
            {choice(percent, &[(true, "Percent"), (false, "Rupees")])}
            <label for="d_much">{move || if percent.get() { "Discount %" } else { "Discount ₹" }}<input id="d_much" autofocus inputmode="decimal" autocomplete="off" bind:value=much /></label>
            {sheet_error(app)}
            {(order.discount != Discount::None).then(|| view! { <button type="button" class="link" on:click=move |_| send(Discount::None)>"Remove the discount"</button> })}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button>"Save"</button></div>
        </form>
    }
}

pub fn split_sheet(app: App, order: Order) -> impl IntoView {
    app.note.set(Default::default());
    let total = order.totals.total;
    let key = StoredValue::new(order.key);
    let (cash, upi, card) = (RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(String::new()));
    let typed = |v: RwSignal<String>| v.with(|t| if t.trim().is_empty() { Some(0) } else { fixed(t, 2) });
    // None while something that is not an amount is typed.
    let left = Memo::new(move |_| Some(total - typed(cash)? - typed(upi)? - typed(card)?));
    let qr = RwSignal::new(None::<Option<Qr>>);
    // A QR on screen must never show an old amount.
    Effect::new(move |_| {
        upi.track();
        qr.set(None);
    });
    let row = move |id: &'static str, name: &'static str, v: RwSignal<String>| {
        view! {
            <div class="part">
                <label for=id>{name}" ₹"<input id=id inputmode="decimal" autocomplete="off" bind:value=v /></label>
                <button type="button" disabled=move || left.get().is_none_or(|l| l <= 0) on:click=move |_| {
                    if let (Some(l), Some(n)) = (left.get(), typed(v)) { v.set(plain(l + n, 2)) }
                }>"Rest"</button>
            </div>
        }
    };
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        if let (Some(0), Some(a), Some(b), Some(c)) = (left.get(), typed(cash), typed(upi), typed(card)) {
            let parts = vec![(PayMode::Cash, a), (PayMode::Upi, b), (PayMode::Card, c)];
            app.act("pay", Pay { key: key.get_value(), parts, expected: total, who: None }, |_| ());
        }
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{format!("{}, split payment", order.label)}</h2>
            <p class="big">{rs(total)}</p>
            {row("p_cash", "Cash", cash)}
            {row("p_upi", "UPI", upi)}
            {row("p_card", "Card", card)}
            {show_qr(qr)}
            <Show when=move || typed(upi).is_some_and(|a| a > 0 && a <= total) && qr.get().is_none()>
                <button type="button" class="link" on:click=move |_| load_qr(app, qr, key.get_value(), typed(upi).unwrap_or(0))>"Show the QR for the UPI part"</button>
            </Show>
            <p role="status" class="note" class:bad=move || left.get().is_none_or(|l| l < 0)>{move || match left.get() {
                None => "Type amounts as numbers, such as 100".into(),
                Some(0) => "Check that all the money has come, then confirm.".into(),
                Some(l) if l < 0 => format!("{} too much", rs(-l)),
                Some(l) => format!("{} left", rs(l)),
            }}</p>
            {sheet_error(app)}
            <div class="act">
                <button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button>
                <button disabled=move || app.busy.get() || left.get() != Some(0)>"Received"</button>
            </div>
        </form>
    }
}

pub fn refund_sheet(app: App, bill: PaidBill) -> impl IntoView {
    app.note.set(Default::default());
    let left = bill.total - bill.refunded;
    let (amount, why) = (RwSignal::new(plain(left, 2)), RwSignal::new(String::new()));
    let mode = RwSignal::new(MODES.iter().find(|m| m.1 == bill.paid_by).map_or(if bill.khata.is_some() { PayMode::Khata } else { PayMode::Cash }, |m| m.0));
    let modes: Vec<_> = MODES.iter().copied().chain(bill.khata.is_some().then_some((PayMode::Khata, "Khata"))).collect();
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        match fixed(&amount.get(), 2) {
            Some(n) => app.act("refund", RefundArgs { id: bill.id, amount: n, mode: mode.get(), why: why.get() }, |_| ()),
            None => app.note.set(("Type the amount as a number, such as 100".into(), true)),
        }
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{format!("Refund bill {}", bill.no)}</h2>
            <p>{format!("Up to {} can be given back. Stock does not change.", rs(left))}</p>
            {field("Amount ₹", "r_amount", amount)}
            {choice(mode, &modes)}
            {field("Reason", "r_why", why)}
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Refund"</button></div>
        </form>
    }
}

const DAY: f64 = 86_400_000.0;

/// The day that is shown. A click on it opens the calendar.
pub fn day_picker(name: impl Fn() -> String + Send + Sync + 'static, today: impl Fn() -> String + Copy + Send + Sync + 'static, back: RwSignal<u64>) -> impl IntoView {
    let iso = move || {
        let d = js_sys::Date::new(&(js_sys::Date::parse(&today()) - back.get() as f64 * DAY).into());
        if d.get_time().is_nan() { String::new() } else { d.to_iso_string().as_string().unwrap_or_default().chars().take(10).collect() }
    };
    view! {
        <label class="day pick"><span>{name}</span>
            <input type="date" aria-label="Choose a day" max=today prop:value=iso
                on:click:target=|e| if let Ok(f) = js_sys::Reflect::get(&e.target(), &"showPicker".into()) { if let Ok(f) = f.dyn_into::<js_sys::Function>() { let _ = f.call0(&e.target()); } }
                on:change:target=move |e| {
                    let to = (js_sys::Date::parse(&untrack(today)) - js_sys::Date::parse(&e.target().value())) / DAY;
                    if to >= 0.0 { back.set(to.round() as u64) }
                } />
        </label>
    }
}

#[component]
pub fn PastPage(app: App) -> impl IntoView {
    let back = RwSignal::new(0u64);
    let day = RwSignal::new(PastBills::default());
    Effect::new(move |_| {
        app.state.track(); // a refund changes the list
        let want = back.get();
        spawn_local(async move {
            match call::<PastBills>("past_bills", Back { back: want }).await {
                Ok(d) if back.try_get_untracked() == Some(want) => { day.try_set(d); }
                Ok(_) => {}
                Err(e) => app.note.set((e, true)),
            }
        });
    });
    let sum = move || day.with(|d| (d.bills.len(), d.bills.iter().map(|b| b.total - b.refunded).sum::<Paise>()));
    let find = RwSignal::new(String::new());
    let rows = move || {
        let want = find.get().trim().to_lowercase();
        day.with(|d| d.bills.iter().filter(|b| format!("bill {} {} {}", b.no, b.label, b.items).to_lowercase().contains(&want)).cloned().collect::<Vec<_>>())
    };
    view! {
        <main class="page">
            <header>
                <h1>{move || match sum() { (0, _) => "No bills on this day".to_owned(), (1, s) => format!("{} from 1 bill", rs(s)), (n, s) => format!("{} from {n} bills", rs(s)) }}</h1>
                <input class="find" aria-label="Find a bill" placeholder="Bill, table or dish" bind:value=find />
                <button class="quiet" aria-label="Day before" on:click=move |_| back.update(|b| *b += 1)>"‹"</button>
                {day_picker(move || day.with(|d| d.day.clone()), move || day.with(|d| d.today.clone()), back)}
                <button class="quiet" aria-label="Day after" disabled=move || back.get() == 0 on:click=move |_| back.update(|b| *b = b.saturating_sub(1))>"›"</button>
                {said::speak(app)}
            </header>
            {status(app)}
            <div class="list">
                <Show when=move || rows().is_empty()><p class="none">"Nothing here."</p></Show>
                <For each=rows key=|b| (b.id, b.refunded) let:b>
                    {
                        let (id, again) = (b.id, b.clone());
                        view! {
                            <div class="entry">
                                <div><b>{format!("Bill {}, {}", b.no, b.label)}</b><small>{b.items}</small></div>
                                <span>{b.time}{(!b.who.is_empty()).then(|| view! { <small class="below">{b.who.clone()}</small> })}</span>
                                <span class="by">{match b.khata { Some(who) => format!("{} ({who})", b.paid_by), None => b.paid_by }}</span>
                                <span class="money">{rs(b.total)}{(b.refunded > 0).then(|| view! { <small class="bad">{format!("{} refunded{}", rs(b.refunded), by(&b.refunded_by))}</small> })}</span>
                                <button on:click=move |_| app.act("reprint", Id { id }, |_| ())>"Reprint"</button>
                                <button disabled={b.refunded >= b.total} on:click=move |_| app.sheet.set(Some(Sheet::Refund(again.clone())))>"Refund"</button>
                            </div>
                        }
                    }
                </For>
            </div>
        </main>
    }
}
