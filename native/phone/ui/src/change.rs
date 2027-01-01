//! What the owner can change from the phone: a refund, a dish with its recipe, and the restaurant's details.
use super::{owner::App, *};

#[derive(Serialize)]
struct Refund {
    id: i64,
    amount: Paise,
    mode: PayMode,
    why: String,
    refunded: Paise,
}
#[derive(Serialize)]
struct SaveDish {
    dish: Dish,
}
#[derive(Serialize)]
struct SaveShop {
    settings: Settings,
}

const MODES: [PayMode; 4] = [PayMode::Cash, PayMode::Upi, PayMode::Card, PayMode::Khata];

pub fn refund(app: App, bill: PaidBill, open: RwSignal<i64>) -> impl IntoView {
    let left = bill.total - bill.refunded;
    let (amount, why, sure) = (RwSignal::new(plain(left, 2)), RwSignal::new(String::new()), RwSignal::new(false));
    let khata = bill.khata.is_some();
    let first = MODES.into_iter().find(|m| m.label() == bill.paid_by).unwrap_or(if khata { PayMode::Khata } else { PayMode::Cash });
    let mode = RwSignal::new(first);
    let (id, refunded) = (bill.id, bill.refunded);
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        match fixed(&amount.get(), 2).filter(|n| (1..=left).contains(n)) {
            None => app.note.set((format!("Type an amount up to {}", rupees(left)), true)),
            // Money goes out, so it takes a second tap.
            Some(_) if !sure.get() => sure.set(true),
            Some(amount) => {
                sure.set(false);
                app.act_then("owner_refund", Refund { id, amount, mode: mode.get(), why: why.get(), refunded }, move || open.set(0));
            }
        }
    };
    view! {
        <form class="stack refund" on:submit=save>
            <label>"Refund ₹"<input inputmode="decimal" autocomplete="off" bind:value=amount on:input=move |_| sure.set(false) /></label>
            <label>"Paid back by"<select on:change:target=move |e| { sure.set(false); mode.set(MODES.into_iter().find(|m| m.label() == e.target().value()).unwrap_or(PayMode::Cash)) }>
                {MODES.into_iter().filter(|m| khata || *m != PayMode::Khata).map(|m| view! { <option value=m.label() selected=m == first>{m.label()}</option> }).collect_view()}
            </select></label>
            <label>"Reason"<input autocomplete="off" bind:value=why /></label>
            <p class="mute">"This writes the refund down. The money itself is given back at the counter or in your UPI app."</p>
            <button class="main" disabled=app.busy>{move || if sure.get() { format!("Yes, refund ₹{}", amount.get()) } else { "Refund".into() }}</button>
        </form>
    }
}

type Editing = RwSignal<Option<(Dish, Vec<Ingredient>)>>;

/// Asks for the dish as it is now, so that an old copy never overwrites it.
pub fn open_dish(app: App, id: i64, into: Editing) {
    app.note.set(Default::default());
    app.busy.set(true);
    spawn_local(async move {
        match shop::<MenuBook>("menu_book", Nothing {}).await {
            Ok(b) => match b.dishes.into_iter().find(|d| d.id == id) {
                Some(d) => _ = into.try_set(Some((d, b.ingredients))),
                None => app.note.set(("That dish is not on the menu any more".into(), true)),
            },
            Err(e) => app.note.set((e, true)),
        }
        app.busy.set(false);
    });
}

pub fn dish_form(app: App, dish: Dish, ings: Vec<Ingredient>, editing: Editing) -> impl IntoView {
    let ings = StoredValue::new(ings);
    // What an amount is typed in: 1 kg is 1000 g, and stock counts thousandths.
    let unit = move |id: i64| ings.with_value(|a| a.iter().find(|i| i.id == id).map_or(("", 0), |i| small(&i.unit)));
    let (name, cat, price, gst) = (RwSignal::new(dish.name.clone()), RwSignal::new(dish.cat.clone()), RwSignal::new(plain(dish.price, 2)), RwSignal::new(dish.gst));
    let mut rates = vec![0, 5, 18, 40];
    if !rates.contains(&dish.gst) {
        rates.push(dish.gst);
    }
    let rows = RwSignal::new(dish.recipe.iter().enumerate().map(|(k, (ing, qty))| (k, RwSignal::new(*ing), RwSignal::new(plain(*qty, unit(*ing).1)))).collect::<Vec<_>>());
    let add = move |_| {
        if let Some(ing) = ings.with_value(|a| a.first().map(|i| i.id)) {
            rows.update(|r| r.push((r.last().map_or(0, |l| l.0 + 1), RwSignal::new(ing), RwSignal::new(String::new()))));
        }
    };
    let title = dish.name.clone();
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let Some(price) = fixed(&price.get(), 2) else { return app.note.set(("Type the price in rupees".into(), true)) };
        let recipe = rows.get().into_iter().map(|(_, ing, qty)| fixed(&qty.get(), unit(ing.get()).1).map(|n| (ing.get(), n))).collect::<Option<Vec<_>>>();
        let Some(recipe) = recipe else { return app.note.set(("Type how much of each ingredient one plate uses".into(), true)) };
        let dish = Dish { name: name.get(), cat: cat.get(), price, gst: gst.get(), recipe, ..dish.clone() };
        app.act_then("save_dish", SaveDish { dish }, move || _ = editing.try_set(None));
    };
    view! {
        <form class="card stack" on:submit=save><h2>{title}</h2>
            <label>"Name"<input autocomplete="off" bind:value=name /></label>
            <label>"Group"<input autocomplete="off" bind:value=cat /></label>
            <div class="act">
                <label>"Price ₹"<input inputmode="decimal" autocomplete="off" bind:value=price /></label>
                <label>"GST"<select on:change:target=move |e| gst.set(e.target().value().parse().unwrap_or(5))>{rates.into_iter().map(|g| view! { <option value=g.to_string() selected=g == gst.get_untracked()>{g}"%"</option> }).collect_view()}</select></label>
            </div>
            <h2>"Recipe for one plate"</h2>
            <For each=move || rows.get() key=|r| r.0 let:r>{
                let (k, ing, qty) = r;
                view! { <div class="ing">
                    <select aria-label="Ingredient" on:change:target=move |e| ing.set(e.target().value().parse().unwrap_or(0))>
                        {ings.get_value().into_iter().map(|i| view! { <option value=i.id.to_string() selected=i.id == ing.get_untracked()>{i.name}</option> }).collect_view()}
                    </select>
                    <input aria-label="Amount" inputmode="decimal" autocomplete="off" bind:value=qty />
                    <span>{move || unit(ing.get()).0}</span>
                    <button type="button" aria-label="Remove this ingredient" on:click=move |_| rows.update(|r| r.retain(|x| x.0 != k))>"×"</button>
                </div> }
            }</For>
            <Show when=move || rows.with(Vec::is_empty)><p class="mute">"No recipe yet, so selling this does not lower the stock."</p></Show>
            <button type="button" class="link" on:click=add>"+ Ingredient"</button>
            <div class="act"><button type="button" class="calm" on:click=move |_| editing.set(None)>"Back"</button><button class="main" disabled=app.busy>"Save"</button></div>
        </form>
    }
}

pub fn shop_form(app: App) -> impl IntoView {
    let now = RwSignal::new(None::<Settings>);
    let open = move |_| {
        spawn_local(async move {
            match shop::<Settings>("owner_shop", Nothing {}).await {
                Ok(s) => _ = now.try_set(Some(s)),
                Err(e) => app.note.set((e, true)),
            }
        });
    };
    view! {
        {move || match now.get() {
            None => view! { <button class="link" on:click=open>"Restaurant name, address, tables and GST"</button> }.into_any(),
            Some(s) => {
                let (name, address, gstin, tables) = (RwSignal::new(s.name.clone()), RwSignal::new(s.address.clone()), RwSignal::new(s.gstin.clone()), RwSignal::new(s.tables.to_string()));
                let (inclusive, keep) = (RwSignal::new(s.prices_include_gst), RwSignal::new(s.sell_without_stock));
                let save = move |e: SubmitEvent| {
                    e.prevent_default();
                    let settings = Settings {
                        name: name.get(), address: address.get(), gstin: gstin.get(), tables: tables.get().trim().parse().unwrap_or(0),
                        prices_include_gst: inclusive.get(), sell_without_stock: keep.get(), ..s.clone()
                    };
                    app.act_then("owner_save_shop", SaveShop { settings }, move || _ = now.try_set(None));
                };
                view! {
                    <form class="stack" on:submit=save><h2>"The restaurant"</h2>
                        <label>"Name"<input autocomplete="off" bind:value=name /></label>
                        <label>"Address on the bill"<input autocomplete="off" bind:value=address /></label>
                        <label>"GSTIN"<input autocomplete="off" bind:value=gstin /></label>
                        <label>"Number of tables"<input inputmode="numeric" autocomplete="off" bind:value=tables /></label>
                        <label class="tick"><input type="checkbox" bind:checked=inclusive />"Menu prices already include GST"</label>
                        <label class="tick"><input type="checkbox" bind:checked=keep />"Keep selling when stock runs out"</label>
                        <p class="mute">"The UPI ID and the printer can only be changed at the billing computer."</p>
                        <div class="act"><button type="button" class="calm" on:click=move |_| now.set(None)>"Back"</button><button class="main" disabled=app.busy>"Save"</button></div>
                    </form>
                }.into_any()
            }
        }}
    }
}
