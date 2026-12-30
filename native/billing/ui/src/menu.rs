//! The menu page: dishes, recipes and pasting a whole menu.
use super::*;

#[derive(Serialize)]
struct SaveDish {
    dish: Dish,
}
#[derive(Serialize)]
struct NewIngredient {
    name: String,
    unit: String,
}
#[derive(Serialize)]
struct Paste {
    text: String,
    replace: bool,
}

/// Recipes are typed in grams, ml or pieces: (what to show, decimals that fit in a thousandth of the unit).
fn small(unit: &str) -> (&'static str, usize) {
    match unit {
        "kg" => ("g", 0),
        "L" => ("ml", 0),
        _ => ("pc", 3),
    }
}

/// One row for each ingredient of a recipe: a key for the screen, the ingredient, the amount as typed.
pub type Parts = RwSignal<Vec<(usize, RwSignal<i64>, RwSignal<String>)>>;
type Ings = RwSignal<Vec<Ingredient>>;

fn unit(ings: Ings, ing: i64) -> (&'static str, usize) {
    ings.with(|all| all.iter().find(|i| i.id == ing).map_or(("", 0), |i| small(&i.unit)))
}

pub fn parts(recipe: &[(i64, i64)], ings: Ings) -> Parts {
    RwSignal::new(recipe.iter().enumerate().map(|(k, (ing, qty))| (k, RwSignal::new(*ing), RwSignal::new(plain(*qty, unit(ings, *ing).1)))).collect())
}

pub fn add_part(rows: Parts, ing: i64) {
    rows.update(|r| r.push((r.last().map_or(0, |l| l.0 + 1), RwSignal::new(ing), RwSignal::new(String::new()))));
}

pub fn read_parts(rows: Parts, ings: Ings, what: &str) -> Result<Vec<(i64, i64)>, String> {
    let read = |(_, ing, qty): (usize, RwSignal<i64>, RwSignal<String>)| {
        let (u, places) = unit(ings, ing.get());
        let n = fixed(&qty.get(), places).ok_or_else(|| format!("Type how much of each ingredient {what} uses, as a {} in {u}", if places == 0 { "whole number" } else { "number" }))?;
        Ok((ing.get(), n))
    };
    rows.get().into_iter().map(read).collect()
}

pub fn part_rows(rows: Parts, ings: Ings) -> impl IntoView {
    view! {
        <For each=move || rows.get() key=|r| r.0 let:r>
            {
                let (k, ing, qty) = r;
                view! {
                    <div class="ing">
                        <select aria-label="Ingredient" on:change:target=move |e| ing.set(e.target().value().parse().unwrap_or(0))>
                            {move || ings.get().into_iter().map(|i| view! { <option value=i.id.to_string() selected=i.id == ing.get_untracked()>{i.name}</option> }).collect_view()}
                        </select>
                        <input aria-label="Amount" inputmode="decimal" autocomplete="off" bind:value=qty />
                        <span>{move || unit(ings, ing.get()).0}</span>
                        <button type="button" aria-label="Remove this ingredient" on:click=move |_| rows.update(|r| r.retain(|x| x.0 != k))>"×"</button>
                    </div>
                }
            }
        </For>
    }
}

#[component]
pub fn MenuPage(app: App) -> impl IntoView {
    let book = RwSignal::new(MenuBook::default());
    let find = RwSignal::new(String::new());
    load(app, "menu_book", book);
    let recipe = move |d: &Dish| {
        let made = book.with(|b| {
            let part = |(id, qty): &(i64, i64)| b.ingredients.iter().find(|i| i.id == *id).map(|i| { let (u, places) = small(&i.unit); format!("{} {} {u}", i.name, plain(*qty, places)) });
            d.recipe.iter().filter_map(part).collect::<Vec<_>>().join(", ")
        });
        if made.is_empty() { "No recipe, so stock does not go down".into() } else { made }
    };
    let rows = move || {
        let want = find.get().to_lowercase();
        book.with(|b| b.dishes.iter().filter(|d| format!("{} {} {}", d.name, d.cat, d.aliases).to_lowercase().contains(want.trim())).cloned().collect::<Vec<_>>())
    };
    let edit = move |d: Dish| app.sheet.set(Some(Sheet::Dish(d, book.get_untracked())));
    view! {
        <main class="page">
            {nav(app)}
            <header>
                <h1>"Menu"</h1>
                <input class="find" aria-label="Find a dish" placeholder="Find a dish" bind:value=find />
                <button class="quiet" on:click=move |_| edit(Dish { gst: 5, ..Default::default() })>"+ New dish"</button>
                <button class="quiet" on:click=move |_| app.sheet.set(Some(Sheet::PasteMenu))>"Paste a menu"</button>
            </header>
            {status(app)}
            <div class="list">
                <Show when=move || rows().is_empty()><p class="none">"No dishes here."</p></Show>
                <For each=rows key=|d| format!("{d:?}") let:d>
                    {
                        let (again, flip) = (d.clone(), Dish { off: !d.off, ..d.clone() });
                        view! {
                            <div class="entry" class:off=d.off>
                                <div><b>{d.name.clone()}</b><small>{recipe(&d)}</small></div>
                                <span>{d.cat.clone()}</span>
                                <span class="money">{rupees(d.price)}<small>{format!("GST {}%", d.gst)}</small></span>
                                <button aria-label=format!("{} {}", if d.off { "Put on sale" } else { "Take off sale" }, d.name) on:click=move |_| app.act("save_dish", SaveDish { dish: flip.clone() }, |_| ())>{if d.off { "Off" } else { "On sale" }}</button>
                                <button aria-label=format!("Edit {}", d.name) on:click=move |_| edit(again.clone())>"Edit"</button>
                            </div>
                        }
                    }
                </For>
            </div>
        </main>
    }
}

pub fn dish_sheet(app: App, d: Dish, book: MenuBook) -> impl IntoView {
    app.note.set(Default::default());
    let (id, off) = (d.id, d.off);
    let mut cats: Vec<String> = Vec::new();
    book.dishes.iter().for_each(|d| if !cats.contains(&d.cat) { cats.push(d.cat.clone()) });
    let ings = RwSignal::new(book.ingredients);

    let code = RwSignal::new(d.barcode.clone());
    let (name, cat, aliases) = (RwSignal::new(d.name.clone()), RwSignal::new(d.cat), RwSignal::new(d.aliases));
    let price = RwSignal::new(if d.price == 0 { String::new() } else { plain(d.price, 2) });
    let gst = RwSignal::new(d.gst.to_string());
    let mut rates = vec![0, 5, 18, 40];
    if !rates.contains(&d.gst) {
        rates.push(d.gst);
    }
    let rows = parts(&d.recipe, ings);
    let add = move |ing: i64| add_part(rows, ing);
    let (making, new_name, new_unit) = (RwSignal::new(false), RwSignal::new(String::new()), RwSignal::new("kg".to_owned()));
    let make = move |_| {
        spawn_local(async move {
            match call::<Ingredient>("add_ingredient", NewIngredient { name: new_name.get_untracked(), unit: new_unit.get_untracked() }).await {
                Ok(i) if ings.try_get_untracked().is_some() => {
                    let id = i.id;
                    ings.update(|all| all.push(i));
                    add(id);
                    new_name.set(String::new());
                    making.set(false);
                    app.note.set(Default::default());
                }
                Ok(_) => {}
                Err(e) => app.note.set((e, true)),
            }
        });
    };
    let sure = RwSignal::new(false);
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let bad = |text: String| app.note.set((text, true));
        let Some(price) = fixed(&price.get(), 2) else { return bad("Type the price as a number, such as 90".into()) };
        let recipe = match read_parts(rows, ings, "one plate") {
            Ok(r) => r,
            Err(e) => return bad(e),
        };
        let dish = Dish { id, name: name.get(), cat: cat.get(), price, gst: gst.get().parse().unwrap_or(5), aliases: aliases.get(), off, barcode: code.get(), recipe };
        app.act("save_dish", SaveDish { dish }, |_| ());
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{if id == 0 { "New dish".into() } else { d.name }}</h2>
            {field("Name", "m_name", name)}
            <div class="three">
                <label for="m_cat">"Category"<input id="m_cat" list="m_cats" autocomplete="off" bind:value=cat /></label>
                <datalist id="m_cats">{cats.into_iter().map(|c| view! { <option value=c></option> }).collect_view()}</datalist>
                <label for="m_price">"Price ₹"<input id="m_price" inputmode="decimal" autocomplete="off" bind:value=price /></label>
                <label for="m_gst">"GST"<select id="m_gst" on:change:target=move |e| gst.set(e.target().value())>
                    {rates.into_iter().map(|g| view! { <option value=g.to_string() selected=g == d.gst>{g}"%"</option> }).collect_view()}
                </select></label>
            </div>
            <label for="m_alias">"Other names staff say, with commas"<input id="m_alias" autocomplete="off" placeholder="dosa, डोसा" bind:value=aliases /></label>
            <label for="m_code">"Barcode, for bottles and packets (scan it here)"<input id="m_code" inputmode="numeric" autocomplete="off" bind:value=code on:keydown=move |e| if e.key() == "Enter" { e.prevent_default() } /></label>
            <h3>"Recipe for one plate"</h3>
            {part_rows(rows, ings)}
            <Show when=move || !making.get() fallback=move || view! {
                <div class="ing">
                    <input aria-label="New ingredient" placeholder="New ingredient" bind:value=new_name />
                    <select aria-label="Counted in" on:change:target=move |e| new_unit.set(e.target().value())><option value="kg">"kg"</option><option value="L">"litre"</option><option value="pc">"piece"</option></select>
                    <button type="button" class="go" on:click=make>"Add"</button>
                </div>
            }>
                <div class="links">
                    <button type="button" class="link" on:click=move |_| if let Some(i) = ings.with(|a| a.first().map(|i| i.id)) { add(i) }>"+ Ingredient"</button>
                    <button type="button" class="link" on:click=move |_| { new_unit.set("kg".into()); making.set(true); }>"+ One that is not in the list"</button>
                </div>
            </Show>
            {sheet_error(app)}
            <div class="act">
                <button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button>
                {(id != 0).then(|| view! { <button class="plain" type="button" on:click=move |_| if sure.get() { app.act("remove_dish", Id { id }, |_| ()) } else { sure.set(true) }>{move || if sure.get() { "Yes, remove" } else { "Remove" }}</button> })}
                <button>"Save"</button>
            </div>
        </form>
    }
}

pub fn paste_sheet(app: App) -> impl IntoView {
    app.note.set(Default::default());
    let (text, replace) = (RwSignal::new(String::new()), RwSignal::new(false));
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        app.act("paste_menu", Paste { text: text.get(), replace: replace.get() }, |_| ());
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>"Paste a menu"</h2>
            <p>"One dish on each line: name, price, category, GST %. You can copy the columns from Excel. Category and GST can be left out. A dish with the same name gets the new price and keeps its recipe."</p>
            <label for="m_paste">"Dishes"<textarea id="m_paste" rows="9" placeholder="Masala Dosa, 90, South Indian, 5\nIdli, 40, South Indian" bind:value=text></textarea></label>
            <label class="check" for="m_replace"><input id="m_replace" type="checkbox" bind:checked=replace />"Remove dishes that are not in this list"</label>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button>"Save"</button></div>
        </form>
    }
}
