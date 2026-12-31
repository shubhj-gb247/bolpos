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

fn use_by(b: &Batch, unit: &str) -> String {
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
            {i.batches.into_iter().map(|b| view! { <p class="sum"><span class:bad={b.days <= 2}>{use_by(&b, &i.unit)}</span><button type="button" class="link" on:click=move |_| app.act("waste_batch", Id { id: b.id }, |_| ())>"Throw away"</button></p> }).collect_view()}
            {choice(kind, &[first, (StockMove::Wasted, "Wasted"), (StockMove::Used, "Used"), (StockMove::Counted, "Counted")])}
            <label for="q_qty">{move || format!("{} ({unit})", match kind.get() { StockMove::Received => "How much came in", StockMove::Made => "How much was made", StockMove::Wasted => "How much was wasted", StockMove::Used => "How much was used", StockMove::Counted => "How much is really there" })}
                <input id="q_qty" autofocus inputmode="decimal" autocomplete="off" bind:value=qty /></label>
            <Show when=move || kind.get() == StockMove::Received && app.can("Buy")>{field("Price for all of it ₹ (optional)", "q_price", price)}</Show>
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
    let aliases = RwSignal::new(i.aliases.clone());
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
        app.act("save_ingredient", SaveIngredient { ingredient: Ingredient { id, name: name.get(), aliases: aliases.get(), unit: unit.get(), stock, low, cost, vendor, makes, parts: recipe, batches: vec![] } }, |_| ());
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{if new { "New ingredient".into() } else { i.name }}</h2>
            {field("Name", "q_name", name)}
            {field("Other names people say, with commas (optional)", "q_other", aliases)}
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

#[derive(Serialize)]
struct Code {
    code: String,
}
#[derive(Serialize)]
struct Packed {
    code: String,
    expires: String,
}
#[derive(Serialize)]
struct NewPack {
    code: String,
    ing: i64,
    qty: i64,
    expires: String,
}

/// Every scan of a known pack adds one to stock. A new barcode is asked about once.
pub fn scan_sheet(app: App, all: Vec<Ingredient>) -> impl IntoView {
    app.note.set(Default::default());
    let all: Vec<_> = all.into_iter().filter(|i| i.makes == 0).collect();
    let units: Vec<_> = all.iter().map(|i| (i.id, i.unit.clone())).collect();
    let (code, expires, qty) = (RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(String::new()));
    let (new, ing) = (RwSignal::new(String::new()), RwSignal::new(0));
    let last = RwSignal::new(String::new());
    let (done, busy) = (RwSignal::new(Vec::<String>::new()), RwSignal::new(false));
    let (input, how_much) = (NodeRef::<html::Input>::new(), NodeRef::<html::Input>::new());
    let added = move |out: Result<Outcome, String>| match out {
        Ok(out) => {
            app.state.set(out.state);
            app.note.set(Default::default());
            done.update(|d| d.insert(0, out.note));
            new.set(String::new());
            ing.set(0);
            qty.set(String::new());
            if let Some(i) = input.get_untracked() {
                let _ = i.focus();
            }
        }
        Err(e) => app.note.set((e, true)),
    };
    let scan = move |e: SubmitEvent| {
        e.prevent_default();
        let text = code.get().trim().to_owned();
        if text.is_empty() || busy.get() {
            return;
        }
        code.set(String::new());
        last.set(text.clone());
        busy.set(true);
        spawn_local(async move {
            match call::<Option<Pack>>("pack", Code { code: text.clone() }).await {
                Ok(Some(_)) => added(call("scan_pack", Packed { code: text, expires: expires.get_untracked() }).await),
                Ok(None) => {
                    app.note.set(Default::default());
                    new.set(text);
                    pause(50).await;
                    if let Some(i) = how_much.get_untracked() {
                        let _ = i.focus();
                    }
                }
                Err(e) => app.note.set((e, true)),
            }
            busy.set(false);
        });
    };
    let link = move |e: SubmitEvent| {
        e.prevent_default();
        if ing.get() == 0 {
            return app.note.set(("Choose the ingredient".into(), true));
        }
        // A second scan can land in this box.
        let Some(n) = fixed(&qty.get(), 3).filter(|n| *n < 1_000_000_000) else { return app.note.set((HOW.into(), true)) };
        if busy.get() {
            return;
        }
        busy.set(true);
        spawn_local(async move {
            added(call("link_pack", NewPack { code: new.get_untracked(), ing: ing.get_untracked(), qty: n, expires: expires.get_untracked() }).await);
            busy.set(false);
        });
    };
    let unit = StoredValue::new(units);
    let all = StoredValue::new(all);
    view! {
        <div class="stack">
            <h2>"Scan packs into stock"</h2>
            <form on:submit=scan><label for="c_code">"Scan a pack, or type its barcode and press Enter"<input id="c_code" autofocus autocomplete="off" node_ref=input bind:value=code /></label></form>
            <Show when=move || new.with(|n| !n.is_empty())>
                <form class="stack box" on:submit=link>
                    <p><b>{move || format!("What is in one pack of {}?", new.get())}</b></p>
                    <label for="c_ing">"Ingredient"<select id="c_ing" on:change:target=move |e| ing.set(e.target().value().parse().unwrap_or(0))>
                        <option value="0">"Choose"</option>
                        {all.get_value().into_iter().map(|i| view! { <option value=i.id.to_string()>{i.name}</option> }).collect_view()}
                    </select></label>
                    <label for="c_qty">"One pack holds"{move || unit.with_value(|u| u.iter().find(|u| u.0 == ing.get()).map(|u| format!(" ({})", u.1)))}<input id="c_qty" inputmode="decimal" autocomplete="off" node_ref=how_much bind:value=qty /></label>
                    <div class="act"><button class="plain" type="button" on:click=move |_| new.set(String::new())>"Skip"</button><button>"Remember and add"</button></div>
                </form>
            </Show>
            <label for="c_exp">"Use before, for the next packs (optional)"<input id="c_exp" type="date" bind:value=expires /></label>
            {sheet_error(app)}
            <div class="log" role="status">{move || done.get().into_iter().map(|d| view! { <p class="sum">{d}</p> }).collect_view()}</div>
            <Show when=move || done.with(|d| !d.is_empty()) && new.with(|n| n.is_empty())>
                <button type="button" class="link" on:click=move |_| new.set(last.get())>"That was the wrong ingredient or size: set this barcode again"</button>
            </Show>
            <div class="act"><button type="button" on:click=move |_| { app.note.set(Default::default()); app.sheet.set(None) }>"Done"</button></div>
        </div>
    }
}

#[derive(Serialize)]
struct Which {
    id: i64,
}

/// Opens what happened to one ingredient. 0 is all of them, without what the bills used.
fn moves(app: App, id: i64, name: String) {
    spawn_local(async move {
        match call::<Vec<Moved>>("stock_log", Which { id }).await {
            Ok(all) => app.sheet.set(Some(Sheet::Moves(name, all))),
            Err(e) => app.note.set((e, true)),
        }
    });
}

pub fn moves_sheet(app: App, title: String, all: Vec<Moved>) -> impl IntoView {
    let one = all.iter().all(|m| m.name == title);
    let none = all.is_empty();
    view! {
        <div class="stack">
            <h2>{title}</h2>
            {none.then(|| view! { <p>"Nothing has changed yet."</p> })}
            <div class="log">{all.into_iter().map(|m| view! { <p class="sum"><span>{if one { m.why.clone() } else { format!("{}: {}", m.name, m.why.to_lowercase()) }}{by(&m.who)}<small class="below">{m.time}</small></span><b>{format!("{}{} {}", if m.qty > 0 { "+" } else { "" }, plain(m.qty, 3), m.unit)}</b></p> }).collect_view()}</div>
            <div class="act"><button autofocus on:click=move |_| app.sheet.set(None)>"Done"</button></div>
        </div>
    }
}

pub fn is_low(i: &Ingredient) -> bool {
    i.stock < 0 || (i.low > 0 && i.stock <= i.low)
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
    // What needs attention comes first.
    let rows = move || {
        let want = find.get().trim().to_lowercase();
        let mut v: Vec<_> = all.get().into_iter().filter(|i| i.name.to_lowercase().contains(&want)).collect();
        v.sort_by_key(|i| (!soon(i), !is_low(i)));
        v
    };
    view! {
        <main class="page">
            <header>
                <h1>{move || match all.with(|a| a.iter().filter(|i| is_low(i)).count()) { 0 => "Nothing is running low".to_owned(), 1 => "1 thing is running low".to_owned(), n => format!("{n} things are running low") }}</h1>
                <input class="find" aria-label="Find an ingredient" placeholder="Find an ingredient" bind:value=find />
                <Show when=move || app.can("Buy")><button class="quiet" on:click=move |_| edit(Ingredient { unit: "kg".into(), ..Default::default() })>"+ New ingredient"</button></Show>
                <button class="quiet" on:click=move |_| moves(app, 0, "Stock changes".into())>"Changes"</button>
                <button class="quiet" on:click=move |_| app.sheet.set(Some(Sheet::Scan(all.get_untracked())))>"Scan packs"</button>
                <button class="quiet" on:click=move |_| app.sheet.set(Some(Sheet::Count(all.get_untracked())))>"Count all"</button>
                {said::speak(app)}
            </header>
            {status(app)}
            <p class="hint">"Press the microphone and say: “दस किलो प्याज आया”, “दो लीटर दूध खराब हो गया”, “टमाटर खत्म”, “चीनी कितनी है?”"</p>
            {said::waiting(app)}
            <div class="list">
                <Show when=move || rows().is_empty()><p class="none">"Nothing here."</p></Show>
                <For each=rows key=|i| format!("{i:?}") let:i>
                    {
                        let (a, b, low) = (i.clone(), StoredValue::new(i.clone()), is_low(&i));
                        let (id, name) = (i.id, i.name.clone());
                        view! {
                            <div class="entry">
                                <div><b>{i.name}</b><small>{if i.low > 0 { format!("Warns at {} {}", plain(i.low, 3), i.unit) } else { "No warning set".into() }}</small>
                                    {i.batches.first().map(|b| view! { <small class:bad={b.days <= 2}>{format!("Use first: {}", use_by(b, &i.unit))}</small> })}</div>
                                <span class="money" class:bad=low>{format!("{} {}", plain(i.stock, 3), i.unit)}{low.then(|| view! { <small class="bad">{if i.stock < 0 { "Count again" } else { "Running low" }}</small> })}</span>
                                <button on:click=move |_| app.sheet.set(Some(Sheet::MoveStock(a.clone())))>"Update"</button>
                                <button on:click=move |_| moves(app, id, name.clone())>"History"</button>
                                <Show when=move || app.can("Buy")><button on:click=move |_| edit(b.get_value())>"Edit"</button></Show>
                            </div>
                        }
                    }
                </For>
            </div>
        </main>
    }
}
