//! The buying page: vendors, orders to them, deliveries and what is owed.
use super::{bills::{choice, MODES}, stock::{amount, HOW}, *};

#[derive(Serialize)]
struct VendorArgs {
    id: i64,
    name: String,
    phone: String,
}
#[derive(Serialize)]
struct OrderArgs {
    vendor: i64,
    lines: Vec<(i64, i64)>,
}
#[derive(Serialize)]
struct DeliveryArgs {
    id: i64,
    came: Vec<Came>,
    paid: Paise,
    mode: PayMode,
}
#[derive(Serialize)]
struct PayArgs {
    id: i64,
    amount: Paise,
    mode: PayMode,
}

const MONEY: &str = "Type the amount as a number, such as 100";

pub fn vendor_sheet(app: App, v: Vendor) -> impl IntoView {
    app.note.set(Default::default());
    let id = v.id;
    let (name, phone, sure) = (RwSignal::new(v.name.clone()), RwSignal::new(v.phone), RwSignal::new(false));
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        app.act("save_vendor", VendorArgs { id, name: name.get(), phone: phone.get() }, |_| ());
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{if id == 0 { "New vendor".into() } else { v.name }}</h2>
            {field("Name", "v_name", name)}
            {field("WhatsApp number", "v_phone", phone)}
            <p class="note">"Choose what this vendor sells with Edit on the Stock page."</p>
            {sheet_error(app)}
            <div class="act">
                <button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button>
                {(id != 0).then(|| view! { <button class="plain" type="button" on:click=move |_| if sure.get() { app.act("remove_vendor", Id { id }, |_| ()) } else { sure.set(true) }>{move || if sure.get() { "Yes, remove" } else { "Remove" }}</button> })}
                <button disabled=move || app.busy.get()>"Save"</button>
            </div>
        </form>
    }
}

pub fn order_sheet(app: App, v: Vendor) -> impl IntoView {
    app.note.set(Default::default());
    let vendor = v.id;
    let low = v.low;
    let rows: Vec<_> = v.sells.into_iter().map(|l| { let want = low.iter().find(|x| x.ing == l.ing).map_or(String::new(), |x| plain(x.qty, 3)); (l, RwSignal::new(want)) }).collect();
    let typed: Vec<_> = rows.iter().map(|(l, q)| (l.ing, *q)).collect();
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        match typed.iter().map(|(ing, q)| Some((*ing, amount(*q, 3)?))).collect::<Option<Vec<_>>>() {
            Some(lines) => app.act("order_stock", OrderArgs { vendor, lines }, |_| ()),
            None => app.note.set((HOW.into(), true)),
        }
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{format!("Order from {}", v.name)}</h2>
            <p>"What is running low is filled in. Change it as you like."</p>
            <div class="amounts">{rows.into_iter().map(|(l, q)| view! { <label class="amt"><span>{l.name}</span><input inputmode="decimal" autocomplete="off" bind:value=q /><span>{l.unit}</span></label> }).collect_view()}</div>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Save the order"</button></div>
        </form>
    }
}

pub fn delivery_sheet(app: App, p: Purchase) -> impl IntoView {
    app.note.set(Default::default());
    let id = p.id;
    let empty = || RwSignal::new(String::new());
    let rows: Vec<_> = p.lines.into_iter().map(|l| { let q = RwSignal::new(plain(l.qty, 3)); (l, q, empty(), empty()) }).collect();
    let typed: Vec<_> = rows.iter().map(|(l, q, price, exp)| (l.ing, *q, *price, *exp)).collect();
    let prices: Vec<_> = typed.iter().map(|t| t.2).collect();
    let total = move || prices.iter().map(|p| amount(*p, 2).unwrap_or(0)).sum::<Paise>();
    let (paid, mode) = (empty(), RwSignal::new(PayMode::Cash));
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let came = typed.iter().map(|(ing, q, price, exp)| Some(Came { ing: *ing, qty: amount(*q, 3)?, price: amount(*price, 2)?, expires: exp.get() })).collect::<Option<Vec<_>>>();
        match (came, amount(paid, 2)) {
            (Some(came), Some(paid)) => app.act("receive_order", DeliveryArgs { id, came, paid, mode: mode.get() }, |_| ()),
            _ => app.note.set((HOW.into(), true)),
        }
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{format!("Order {id} from {}", p.name)}</h2>
            <p>"Check what really came, and type the price of each line from the bill."</p>
            <div class="amounts">{rows.into_iter().map(|(l, q, price, exp)| view! {
                <div class="came">
                    <b>{l.name.clone()}</b>
                    <label>{l.unit}<input inputmode="decimal" autocomplete="off" aria-label=format!("{} that came", l.name) bind:value=q /></label>
                    <label>"Price ₹"<input inputmode="decimal" autocomplete="off" aria-label=format!("Price of {}", l.name) bind:value=price /></label>
                    <label>"Use before"<input type="date" aria-label=format!("{} use before", l.name) bind:value=exp /></label>
                </div>
            }).collect_view()}</div>
            <p class="total"><span>"Bill"</span><b>{move || rs(total())}</b></p>
            {field("Paid now ₹ (the rest is owed)", "d_paid", paid)}
            {choice(mode, MODES)}
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Put in stock"</button></div>
        </form>
    }
}

pub fn dues_sheet(app: App, v: Vendor) -> impl IntoView {
    app.note.set(Default::default());
    let id = v.id;
    let (pay, mode) = (RwSignal::new(plain(v.owed, 2)), RwSignal::new(PayMode::Cash));
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        match fixed(&pay.get(), 2) {
            Some(amount) => app.act("pay_vendor", PayArgs { id, amount, mode: mode.get() }, |_| ()),
            None => app.note.set((MONEY.into(), true)),
        }
    };
    let owes = v.owed > 0;
    view! {
        <form class="stack" on:submit=save>
            <h2>{v.name}</h2>
            <p>{format!("We owe {}", rs(v.owed))}</p>
            {owes.then(|| view! { {field("Pay ₹", "d_amount", pay)} {choice(mode, MODES)} })}
            {sheet_error(app)}
            <div class="log">{v.entries.into_iter().map(|(at, what, amount)| view! { <p class="sum"><span>{format!("{at}, {what}")}</span><b>{rs(amount)}</b></p> }).collect_view()}</div>
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button>{owes.then(|| view! { <button disabled=move || app.busy.get()>"Paid"</button> })}</div>
        </form>
    }
}

#[component]
pub fn BuyPage(app: App) -> impl IntoView {
    let b = RwSignal::new(Buying::default());
    load(app, "buying", b);
    let sure = RwSignal::new(0i64);
    let list = |lines: &[BuyLine]| lines.iter().map(|l| format!("{} {} {}", l.name, plain(l.qty, 3), l.unit)).collect::<Vec<_>>().join(", ");
    let send = move |id: i64| {
        spawn_local(async move {
            if let Err(e) = call::<()>("send_order", Id { id }).await {
                app.note.set((e, true));
            }
        });
    };
    view! {
        <main class="page">
            <header>
                <h1>{move || b.with(|b| {
                    let low = b.vendors.iter().map(|v| v.low.len()).sum::<usize>() + b.no_vendor.len();
                    match (low, b.open.len()) {
                        (0, 0) => "Nothing to buy now".to_owned(),
                        (0, n) => format!("{n} {} on the way", if n == 1 { "order" } else { "orders" }),
                        (n, _) => format!("{n} {} to buy", if n == 1 { "thing" } else { "things" }),
                    }
                })}</h1>
                <button class="quiet" on:click=move |_| photo::ask(app)>"Bill photo"</button>
                <button class="quiet" on:click=move |_| app.sheet.set(Some(Sheet::Vendor(Vendor::default())))>"+ New vendor"</button>
                {said::speak(app)}
            </header>
            {status(app)}
            <Show when=move || b.with(|b| !b.no_vendor.is_empty())>
                <p class="said">{move || format!("Running low with no vendor set: {}. Set one with Edit on the Stock page.", b.with(|b| b.no_vendor.join(", ")))}</p>
            </Show>
            <Show when=move || b.with(|b| !b.open.is_empty())>
                <h2>"On the way"</h2>
                <div class="list">{move || b.get().open.into_iter().map(|p| {
                    let (id, again) = (p.id, p.clone());
                    view! {
                        <div class="entry">
                            <div><b>{format!("{}, order {id}", p.name)}</b><small>{format!("{}. {}", list(&p.lines), p.time)}</small></div>
                            <button on:click=move |_| if sure.get() == id { app.act("cancel_order", Id { id }, |_| ()) } else { sure.set(id) }>{move || if sure.get() == id { "Yes, cancel" } else { "Cancel" }}</button>
                            <button on:click=move |_| send(id)>"WhatsApp"</button>
                            <button on:click=move |_| app.sheet.set(Some(Sheet::Delivery(again.clone())))>"It came"</button>
                        </div>
                    }
                }).collect_view()}</div>
            </Show>
            <h2>"Vendors"</h2>
            <div class="list">
                <Show when=move || b.with(|b| b.vendors.is_empty())><p class="none">"No vendors yet."</p></Show>
                {move || b.get().vendors.into_iter().map(|v| {
                    let (a, c, d) = (v.clone(), v.clone(), v.clone());
                    let sells = if !v.low.is_empty() { format!("Running low: {}", list(&v.low)) } else if v.sells.is_empty() { "Nothing set yet. Use Edit on the Stock page".into() } else { v.sells.iter().map(|l| l.name.clone()).collect::<Vec<_>>().join(", ") };
                    view! {
                        <div class="entry">
                            <div><b>{v.name}</b><small class:bad={!v.low.is_empty()}>{sells}</small></div>
                            <span class="money">{(v.owed != 0).then(|| view! { {rs(v.owed)}<small>"we owe"</small> })}</span>
                            <button on:click=move |_| app.sheet.set(Some(Sheet::Vendor(a.clone())))>"Edit"</button>
                            <button on:click=move |_| app.sheet.set(Some(Sheet::Dues(c.clone())))>"Payments"</button>
                            <button disabled={v.sells.is_empty()} on:click=move |_| app.sheet.set(Some(Sheet::Order(d.clone())))>"Order"</button>
                        </div>
                    }
                }).collect_view()}
            </div>
        </main>
    }
}
