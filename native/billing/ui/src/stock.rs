//! The stock page: what is left, what came in, was wasted or counted.
use super::{bills::choice, menu::{add_part, part_rows, parts, read_parts}, *};

#[derive(Serialize)]
struct MoveArgs {
    id: i64,
    kind: StockMove,
    qty: i64,
    price: Paise,
    expires: String,
}
#[derive(Serialize)]
struct SaveIngredient {
    ingredient: Ingredient,
}

#[derive(Serialize)]
struct Counted {
    counted: Vec<(i64, i64)>,
}

pub const HOW: &str = "Type the amount as a number with up to 3 decimals, such as 2.5";

/// An empty box is 0.
pub fn amount(v: RwSignal<String>, places: usize) -> Option<i64> {
    v.with(|t| if t.trim().is_empty() { Some(0) } else { fixed(t, places) })
}

fn by(b: &Batch, unit: &str) -> String {
    let when = match b.days {
        ..0 => format!("expired {}", b.expires),
        0 => "expires today".into(),
        1 => "expires tomorrow".into(),
        _ => format!("by {}", b.expires),
    };
    format!("{} {unit} {when}", plain(b.left, 3))
}

pub fn move_sheet(app: App, i: Ingredient) -> impl IntoView {
    app.note.set(Default::default());
    let id = i.id;
    let first = if i.makes > 0 { (StockMove::Made, "Made") } else { (StockMove::Received, "Received") };
    let (kind, qty, price, expires) = (RwSignal::new(first.0), RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(String::new()));
    let comes_in = move || matches!(kind.get(), StockMove::Received | StockMove::Made);
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let (Some(qty), Some(price)) = (fixed(&qty.get(), 3), amount(price, 2)) else { return app.note.set((HOW.into(), true)) };
        app.act("move_stock", MoveArgs { id, kind: kind.get(), qty, price, expires: if comes_in() { expires.get() } else { String::new() } }, |_| ());
    };
    let unit = i.unit.clone();
    view! {
        <form class="stack" on:submit=save>
            <h2>{i.name}</h2>
            <p>{format!("{} {} in stock", plain(i.stock, 3), i.unit)}</p>
            {i.batches.into_iter().map(|b| view! { <p class="sum"><span class:bad={b.days <= 2}>{by(&b, &i.unit)}</span><button type="button" class="link" on:click=move |_| app.act("waste_batch", Id { id: b.id }, |_| ())>"Throw away"</button></p> }).collect_view()}
            {choice(kind, &[first, (StockMove::Wasted, "Wasted"), (StockMove::Counted, "Counted")])}
            <label for="q_qty">{move || format!("{} ({unit})", match kind.get() { StockMove::Received => "How much came in", StockMove::Made => "How much was made", StockMove::Wasted => "How much was wasted", StockMove::Counted => "How much is really there" })}
                <input id="q_qty" autofocus inputmode="decimal" autocomplete="off" bind:value=qty /></label>
            <Show when=move || kind.get() == StockMove::Received>{field("Price for all of it ₹ (optional)", "q_price", price)}</Show>
            <Show when=comes_in><label for="q_exp">"Use before (optional)"<input id="q_exp" type="date" bind:value=expires /></label></Show>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Save"</button></div>
        </form>
    }
}

pub fn ingredient_sheet(app: App, i: Ingredient, all: Vec<Ingredient>, vendors: Vec<Vendor>) -> impl IntoView {
    app.note.set(Default::default());
    let new = i.id == 0;
    let typed = |v: i64, places| RwSignal::new(if v == 0 { String::new() } else { plain(v, places) });
    let (name, low, now, cost, makes) = (RwSignal::new(i.name.clone()), typed(i.low, 3), RwSignal::new(String::new()), typed(i.cost, 2), typed(i.makes, 3));
    let (unit, vendor, made) = (RwSignal::new(i.unit.clone()), RwSignal::new(i.vendor), RwSignal::new(i.makes > 0));
    let ings = RwSignal::new(all.into_iter().filter(|o| o.id != i.id).collect::<Vec<_>>());
    let rows = parts(&i.parts, ings);
    let sure = RwSignal::new(false);
    let id = i.id;
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let bad = |text: String| app.note.set((text, true));
        let (Some(low), Some(stock), Some(cost), Some(mut makes)) = (amount(low, 3), amount(now, 3), amount(cost, 2), amount(makes, 3)) else { return bad(HOW.into()) };
        let mut recipe = Vec::new();
        if !made.get() {
            makes = 0;
        } else if makes == 0 {
            return bad("Type how much one batch gives".into());
        } else {
            match read_parts(rows, ings, "one batch") {
                Ok(r) => recipe = r,
                Err(e) => return bad(e),
            }
        }
        let vendor = if made.get() { 0 } else { vendor.get() };
        app.act("save_ingredient", SaveIngredient { ingredient: Ingredient { id, name: name.get(), unit: unit.get(), stock, low, cost, vendor, makes, parts: recipe, batches: vec![] } }, |_| ());
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{if new { "New ingredient".into() } else { i.name }}</h2>
            {field("Name", "q_name", name)}
            {new.then(|| view! {
                <label for="q_unit">"Counted in"<select id="q_unit" on:change:target=move |e| unit.set(e.target().value())><option value="kg">"kg"</option><option value="L">"litre"</option><option value="pc">"piece"</option></select></label>
                {field("In stock now", "q_now", now)}
            })}
            {field("Warn when it falls to (empty for never)", "q_low", low)}
            <label class="check" for="q_made"><input id="q_made" type="checkbox" bind:checked=made />"Made in our kitchen, such as gravy or dough"</label>
            <Show when=move || made.get() fallback=move || view! {
                <label for="q_cost">{move || format!("Price for one {} ₹ (optional)", match unit.get().as_str() { "pc" => "piece".into(), "L" => "litre".into(), u => u.to_owned() })}<input id="q_cost" inputmode="decimal" autocomplete="off" bind:value=cost /></label>
                <label for="q_vendor">"Bought from"<select id="q_vendor" on:change:target=move |e| vendor.set(e.target().value().parse().unwrap_or(0))>
                    <option value="0">"Not set"</option>
                    {vendors.iter().map(|v| view! { <option value=v.id.to_string() selected={v.id == vendor.get_untracked()}>{v.name.clone()}</option> }).collect_view()}
                </select></label>
            }>
                <label for="q_makes">{move || format!("One batch gives ({})", unit.get())}<input id="q_makes" inputmode="decimal" autocomplete="off" bind:value=makes /></label>
                <h3>"Recipe for one batch"</h3>
                {part_rows(rows, ings)}
                <button type="button" class="link" on:click=move |_| if let Some(i) = ings.with(|a| a.first().map(|i| i.id)) { add_part(rows, i) }>"+ Ingredient"</button>
            </Show>
            {sheet_error(app)}
            <div class="act">
                <button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button>
                {(!new).then(|| view! { <button class="plain" type="button" on:click=move |_| if sure.get() { app.act("remove_ingredient", Id { id }, |_| ()) } else { sure.set(true) }>{move || if sure.get() { "Yes, remove" } else { "Remove" }}</button> })}
                <button disabled=move || app.busy.get()>"Save"</button>
            </div>
        </form>
    }
}

pub fn count_sheet(app: App, all: Vec<Ingredient>) -> impl IntoView {
    app.note.set(Default::default());
    let rows: Vec<_> = all.into_iter().map(|i| (i, RwSignal::new(String::new()))).collect();
    let typed: Vec<_> = rows.iter().map(|(i, v)| (i.id, *v)).collect();
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let counted: Option<Vec<_>> = typed.iter().filter(|(_, v)| v.with(|t| !t.trim().is_empty())).map(|(id, v)| Some((*id, fixed(&v.get(), 3)?))).collect();
        match counted {
            Some(counted) => app.act("count_stock", Counted { counted }, |_| ()),
            None => app.note.set((HOW.into(), true)),
        }
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>"Count the stock"</h2>
            <p>"Type what is really there. Leave a box empty to skip it. The Report page shows what was short or extra."</p>
            <div class="amounts">{rows.into_iter().map(|(i, v)| view! { <label class="amt"><span>{i.name}</span><input inputmode="decimal" autocomplete="off" bind:value=v /><span>{i.unit}</span></label> }).collect_view()}</div>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Save"</button></div>
        </form>
    }
}

#[component]
pub fn StockPage(app: App) -> impl IntoView {
    let all = RwSignal::new(Vec::<Ingredient>::new());
    let find = RwSignal::new(String::new());
    load(app, "stock", all);
    let buying = RwSignal::new(Buying::default());
    load(app, "buying", buying);
    let edit = move |i: Ingredient| app.sheet.set(Some(Sheet::Ingredient(i, all.get_untracked(), buying.with_untracked(|b| b.vendors.clone()))));
    let soon = |i: &Ingredient| i.batches.first().is_some_and(|b| b.days <= 2);
    let is_low = |i: &Ingredient| i.stock < 0 || (i.low > 0 && i.stock <= i.low);
    // What needs attention comes first.
    let rows = move || {
        let want = find.get().trim().to_lowercase();
        let mut v: Vec<_> = all.get().into_iter().filter(|i| i.name.to_lowercase().contains(&want)).collect();
        v.sort_by_key(|i| (!soon(i), !is_low(i)));
        v
    };
    view! {
        <main class="page">
            {nav(app)}
            <header>
                <h1>"Stock"</h1>
                <input class="find" aria-label="Find an ingredient" placeholder="Find an ingredient" bind:value=find />
                <button class="quiet" on:click=move |_| edit(Ingredient { unit: "kg".into(), ..Default::default() })>"+ New ingredient"</button>
                <button class="quiet" on:click=move |_| app.sheet.set(Some(Sheet::Count(all.get_untracked())))>"Count all"</button>
            </header>
            {status(app)}
            <div class="list">
                <Show when=move || rows().is_empty()><p class="none">"Nothing here."</p></Show>
                <For each=rows key=|i| format!("{i:?}") let:i>
                    {
                        let (a, b, low) = (i.clone(), i.clone(), is_low(&i));
                        view! {
                            <div class="entry">
                                <div><b>{i.name}</b><small>{if i.low > 0 { format!("Warns at {} {}", plain(i.low, 3), i.unit) } else { "No warning set".into() }}</small>
                                    {i.batches.first().map(|b| view! { <small class:bad={b.days <= 2}>{format!("Use first: {}", by(b, &i.unit))}</small> })}</div>
                                <span class="money" class:bad=low>{format!("{} {}", plain(i.stock, 3), i.unit)}{low.then(|| view! { <small class="bad">{if i.stock < 0 { "Count again" } else { "Running low" }}</small> })}</span>
                                <button on:click=move |_| app.sheet.set(Some(Sheet::MoveStock(a.clone())))>"Update"</button>
                                <button on:click=move |_| edit(b.clone())>"Edit"</button>
                            </div>
                        }
                    }
                </For>
            </div>
        </main>
    }
}
