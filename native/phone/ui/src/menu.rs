//! The owner's menu page: prices, what is on sale, and new dishes.
use super::{owner::App, *};

#[derive(Serialize)]
struct Price {
    id: i64,
    price: Paise,
}
#[derive(Serialize)]
struct Off {
    id: i64,
    off: bool,
}
#[derive(Serialize)]
struct New {
    dish: Dish,
}

pub fn menu(app: App) -> impl IntoView {
    let all = RwSignal::new(None::<Vec<MenuItem>>);
    let ask = || ("owner_menu", Args::None {});
    follow(ask, all, app.lost);
    // The answer to every action is followed by a fresh list.
    Effect::new(move |_| {
        if !app.busy.get() {
            spawn_local(refresh_now(all, app.lost));
        }
    });
    let (find, open, price) = (RwSignal::new(String::new()), RwSignal::new(0i64), RwSignal::new(String::new()));
    let shown = Memo::new(move |_| {
        let f = find.get().trim().to_lowercase();
        let mut l: Vec<MenuItem> = all.get().unwrap_or_default().into_iter().filter(|m| m.name.to_lowercase().contains(&f) || m.cat.to_lowercase().contains(&f)).collect();
        l.sort_by(|a, b| (&a.cat, &a.name).cmp(&(&b.cat, &b.name)));
        l
    });
    let cats = Memo::new(move |_| {
        let mut c: Vec<String> = shown.get().into_iter().map(|m| m.cat).collect();
        c.dedup();
        c
    });
    let dish = RwSignal::new(None::<(Dish, Vec<Ingredient>)>);
    let off = move || all.with(|a| a.as_ref().map_or(0, |a| a.iter().filter(|m| m.off).count()));
    let row = move |id: i64| {
        let m = Memo::new(move |_| shown.with(|s| s.iter().find(|m| m.id == id).cloned()));
        let m = move || m.get().unwrap_or(MenuItem { id, name: String::new(), cat: String::new(), price: 0, off: false, out: false });
        let edit = move |_| {
            price.set(plain(m().price, 2));
            open.update(|o| *o = if *o == id { 0 } else { id });
        };
        let save = move |e: SubmitEvent| {
            e.prevent_default();
            match fixed(&price.get(), 2).filter(|p| *p > 0) {
                Some(price) => {
                    app.act("set_price", Price { id, price });
                    open.set(0);
                }
                None => app.note.set(("Type the new price in rupees".into(), true)),
            }
        };
        view! {
            <div class="dish" class:open=move || open.get() == id>
                <button class="name" aria-expanded=move || (open.get() == id).to_string() on:click=edit><b>{move || m().name}</b><br/>{move || rupees(m().price)}{move || (m().out && !m().off).then(|| view! { <span class="bad">" · out of stock"</span> })}</button>
                <button class="on" class:bad=move || m().off disabled=app.busy aria-label=move || format!("{}: {}", m().name, if m().off { "switch on" } else { "switch off" }) on:click=move |_| app.act("owner_off", Off { id, off: !m().off })>{move || if m().off { "Off" } else { "On sale" }}</button>
                <Show when=move || open.get() == id>
                    <form class="price" on:submit=save><label>"New price ₹"<input inputmode="decimal" autocomplete="off" bind:value=price /></label><button class="main" disabled=app.busy>"Save"</button></form>
                    <button class="link wide" on:click=move |_| change::open_dish(app, id, dish)>"Change the recipe, GST or name"</button>
                </Show>
            </div>
        }
    };
    view! {
        <header><p>{move || match off() { _ if all.with(|a| a.is_none()) => "…".into(), 0 => "Everything is on sale".into(), 1 => "1 dish is switched off".into(), n => format!("{n} dishes are switched off") }}</p><h1 class="small">"Menu"</h1></header>
        <Show when=move || dish.with(|d| d.is_some())><main>{move || dish.get().map(|(d, i)| change::dish_form(app, d, i, dish))}</main></Show>
        <main class:away=move || dish.with(|d| d.is_some())>
            <section class="card stack"><label for="find">"Find a dish"<input id="find" type="search" autocomplete="off" bind:value=find /></label></section>
            <For each=move || cats.get() key=|c| c.clone() let:cat>{
                let c = cat.clone();
                view! { <section class="card"><h2>{cat}</h2><For each=move || { let c = c.clone(); shown.get().into_iter().filter(move |m| m.cat == c).collect::<Vec<_>>() } key=|m| m.id let:m>{row(m.id)}</For></section> }
            }</For>
            <Show when=move || all.with(|a| a.is_some()) && shown.with(Vec::is_empty)><section class="card"><p>"No dish has that name."</p></section></Show>
            {add(app, all)}
        </main>
    }
}

async fn refresh_now(all: RwSignal<Option<Vec<MenuItem>>>, lost: RwSignal<String>) {
    refresh(&|| ("owner_menu", Args::None {}), all, lost).await;
}

fn add(app: App, all: RwSignal<Option<Vec<MenuItem>>>) -> impl IntoView {
    let (name, cat, price) = (RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(String::new()));
    let cats = Memo::new(move |_| {
        let mut c: Vec<String> = all.get().unwrap_or_default().into_iter().map(|m| m.cat).collect();
        c.sort();
        c.dedup();
        c
    });
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let Some(rate) = fixed(&price.get(), 2).filter(|p| *p > 0) else { return app.note.set(("Type the price in rupees".into(), true)) };
        if name.with(|n| n.trim().is_empty()) || cat.with(|c| c.trim().is_empty()) {
            return app.note.set(("Type the name and choose a group".into(), true));
        }
        let dish = Dish { name: name.get(), cat: cat.get(), price: rate, gst: 5, ..Default::default() };
        app.busy.set(true);
        spawn_local(async move {
            match shop::<Done>("save_dish", New { dish }).await {
                Ok(d) => {
                    app.note.set((d.note, false));
                    name.try_set(String::new());
                    price.try_set(String::new());
                }
                Err(e) => app.note.set((e, true)),
            }
            app.busy.set(false);
        });
    };
    view! {
        <form class="card stack" on:submit=save><h2>"Add a dish"</h2>
            <label for="d_name">"Name"<input id="d_name" autocomplete="off" bind:value=name /></label>
            <label for="d_cat">"Group"<input id="d_cat" list="d_cats" autocomplete="off" bind:value=cat /></label>
            <datalist id="d_cats">{move || cats.get().into_iter().map(|c| view! { <option value=c></option> }).collect_view()}</datalist>
            <label for="d_price">"Price ₹"<input id="d_price" inputmode="decimal" autocomplete="off" bind:value=price /></label>
            <p class="mute">"GST is set to 5%. Tap the dish afterwards to change that and to add its recipe."</p>
            <button class="main" disabled=app.busy>"Add to the menu"</button>
        </form>
    }
}
