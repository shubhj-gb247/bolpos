//! The stock page: what is left, what came in, was wasted or counted.
use super::{bills::choice, *};

#[derive(Serialize)]
struct MoveArgs {
    id: i64,
    kind: StockMove,
    qty: i64,
}
#[derive(Serialize)]
struct SaveIngredient {
    ingredient: Ingredient,
}

const HOW: &str = "Type the amount as a number with up to 3 decimals, such as 2.5";

pub fn move_sheet(app: App, i: Ingredient) -> impl IntoView {
    app.note.set(Default::default());
    let id = i.id;
    let (kind, qty) = (RwSignal::new(StockMove::Received), RwSignal::new(String::new()));
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        match fixed(&qty.get(), 3) {
            Some(qty) => app.act("move_stock", MoveArgs { id, kind: kind.get(), qty }, |_| ()),
            None => app.note.set((HOW.into(), true)),
        }
    };
    let unit = i.unit.clone();
    view! {
        <form class="stack" on:submit=save>
            <h2>{i.name}</h2>
            <p>{format!("{} {} in stock", plain(i.stock, 3), i.unit)}</p>
            {choice(kind, &[(StockMove::Received, "Received"), (StockMove::Wasted, "Wasted"), (StockMove::Counted, "Counted")])}
            <label for="q_qty">{move || format!("{} ({unit})", match kind.get() { StockMove::Received => "How much came in", StockMove::Wasted => "How much was wasted", StockMove::Counted => "How much is really there" })}
                <input id="q_qty" autofocus inputmode="decimal" autocomplete="off" bind:value=qty /></label>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Save"</button></div>
        </form>
    }
}

pub fn ingredient_sheet(app: App, i: Ingredient) -> impl IntoView {
    app.note.set(Default::default());
    let new = i.id == 0;
    let (name, low, now) = (RwSignal::new(i.name.clone()), RwSignal::new(if i.low == 0 { String::new() } else { plain(i.low, 3) }), RwSignal::new(String::new()));
    let unit = RwSignal::new(i.unit.clone());
    let sure = RwSignal::new(false);
    let id = i.id;
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let amount = |v: RwSignal<String>| v.with(|t| if t.trim().is_empty() { Some(0) } else { fixed(t, 3) });
        match (amount(low), amount(now)) {
            (Some(low), Some(stock)) => app.act("save_ingredient", SaveIngredient { ingredient: Ingredient { id, name: name.get(), unit: unit.get(), stock, low } }, |_| ()),
            _ => app.note.set((HOW.into(), true)),
        }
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
            {sheet_error(app)}
            <div class="act">
                <button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button>
                {(!new).then(|| view! { <button class="plain" type="button" on:click=move |_| if sure.get() { app.act("remove_ingredient", Id { id }, |_| ()) } else { sure.set(true) }>{move || if sure.get() { "Yes, remove" } else { "Remove" }}</button> })}
                <button disabled=move || app.busy.get()>"Save"</button>
            </div>
        </form>
    }
}

#[component]
pub fn StockPage(app: App) -> impl IntoView {
    let all = RwSignal::new(Vec::<Ingredient>::new());
    let find = RwSignal::new(String::new());
    load(app, "stock", all);
    let is_low = |i: &Ingredient| i.stock < 0 || (i.low > 0 && i.stock <= i.low);
    // What needs attention comes first.
    let rows = move || {
        let want = find.get().trim().to_lowercase();
        let mut v: Vec<_> = all.get().into_iter().filter(|i| i.name.to_lowercase().contains(&want)).collect();
        v.sort_by_key(|i| !is_low(i));
        v
    };
    let new = Ingredient { id: 0, name: String::new(), unit: "kg".into(), stock: 0, low: 0 };
    view! {
        <main class="page">
            {nav(app)}
            <header>
                <h1>"Stock"</h1>
                <input class="find" aria-label="Find an ingredient" placeholder="Find an ingredient" bind:value=find />
                <button class="quiet" on:click=move |_| app.sheet.set(Some(Sheet::Ingredient(new.clone())))>"+ New ingredient"</button>
            </header>
            {status(app)}
            <div class="list">
                <Show when=move || rows().is_empty()><p class="none">"Nothing here."</p></Show>
                <For each=rows key=|i| format!("{i:?}") let:i>
                    {
                        let (a, b, low) = (i.clone(), i.clone(), is_low(&i));
                        view! {
                            <div class="entry">
                                <div><b>{i.name}</b><small>{if i.low > 0 { format!("Warns at {} {}", plain(i.low, 3), i.unit) } else { "No warning set".into() }}</small></div>
                                <span class="money" class:bad=low>{format!("{} {}", plain(i.stock, 3), i.unit)}{low.then(|| view! { <small class="bad">{if i.stock < 0 { "Count again" } else { "Running low" }}</small> })}</span>
                                <button on:click=move |_| app.sheet.set(Some(Sheet::MoveStock(a.clone())))>"Update"</button>
                                <button on:click=move |_| app.sheet.set(Some(Sheet::Ingredient(b.clone())))>"Edit"</button>
                            </div>
                        }
                    }
                </For>
            </div>
        </main>
    }
}
