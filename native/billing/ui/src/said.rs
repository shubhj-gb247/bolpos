//! The microphone of the main app: what was said is shown, checked, and saved with one click.
use super::{bills::choice, photo::{picture, Shot}, stock::{amount, HOW}, *};

#[derive(Serialize)]
struct Speak {
    text: String,
    current: String,
    /// Said, not typed: then the voice tells who it was.
    aloud: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SaveNoted {
    noted: Noted,
    photo: String,
    no_bill: bool,
}
#[derive(Serialize)]
struct SetPrice {
    id: i64,
    price: Paise,
}
#[derive(Serialize)]
struct Settle {
    id: i64,
    keep: bool,
    pin: String,
}
#[derive(Serialize)]
struct Pin {
    old: String,
    new: String,
}

const KINDS: &[(StockMove, &str)] = &[(StockMove::Received, "came in"), (StockMove::Wasted, "wasted"), (StockMove::Used, "used"), (StockMove::Counted, "is left")];

impl App {
    /// Finds out what a sentence asks for, and does it or shows it.
    pub fn understand(self, said: String, aloud: bool) {
        self.text.set(said.clone());
        self.note.set(Default::default());
        spawn_local(async move {
            let current = self.open.get_untracked();
            let clear = move || self.text.set(String::new());
            match call::<Spoken>("speak", Speak { text: said.clone(), current: current.clone(), aloud }).await {
                // A refused order stays in the box to be corrected.
                Ok(Spoken::Order) => self.act(if aloud { "hear" } else { "run" }, Run { text: said, current }, move |ok| if ok { clear() }),
                Ok(Spoken::Answer(a)) => {
                    clear();
                    self.note.set((a, false));
                }
                Ok(Spoken::Check(n, people)) => {
                    clear();
                    self.sheet.set(Some(Sheet::Noted(n, people)));
                }
                Ok(Spoken::Price { id, name, old, new }) => {
                    clear();
                    self.sheet.set(Some(Sheet::Price(id, name, old, new)));
                }
                Ok(Spoken::NewDish(name, price)) => match call::<MenuBook>("menu_book", Nothing {}).await {
                    Ok(book) => {
                        clear();
                        let like = book.dishes.first().cloned().unwrap_or_default();
                        self.sheet.set(Some(Sheet::Dish(Dish { name, price, gst: like.gst, ..Default::default() }, book)));
                    }
                    Err(e) => self.note.set((e, true)),
                },
                Ok(Spoken::Pay(key, mode)) => {
                    clear();
                    self.go(Page::Billing);
                    self.open.set(key);
                    self.ask(|o| Sheet::Pay(mode, o));
                }
                Ok(Spoken::Page(name)) => {
                    clear();
                    if let Some(p) = PAGES.iter().find(|p| p.1 == name) {
                        self.go(p.0);
                    }
                }
                Err(e) => self.note.set((e, true)),
            }
        });
    }
}

/// The microphone in a page's header. The kitchen's own screen has none.
pub fn speak(app: App) -> impl IntoView {
    (devices::role() != Some(Role::Kitchen)).then(|| mic(app))
}

pub fn mic(app: App) -> impl IntoView {
    view! {
        <button type="button" class="mic" class:live=move || app.voice.get() == Voice::Listening disabled=move || app.voice.get() == Voice::Thinking title="Speak (F2)"
            aria-label=move || if app.voice.get() == Voice::Listening { "Stop listening" } else { "Speak an order" } on:click=move |_| app.mic()>
            {partner::icon(partner::MIC)}
            <span>{move || match app.voice.get() {
                Voice::Listening => "Listening…".to_owned(),
                Voice::Thinking => "One moment…".to_owned(),
                Voice::Downloading(n, all) if all > 0 => format!("{}%", n * 100 / all),
                _ => "Speak".to_owned(),
            }}</span>
        </button>
    }
}

/// Speak or type anything: orders, stock, expenses, prices.
pub fn bar(app: App, hint: &'static str) -> impl IntoView {
    let run = move |e: SubmitEvent| {
        e.prevent_default();
        let text = app.text.get();
        if !text.trim().is_empty() {
            app.understand(text, false);
        }
    };
    // What the last action did stands in the box until something is typed. A refused order stays there to be corrected, with the reason below.
    let told = Memo::new(move |_| app.note.with(|n| !n.0.is_empty()) && app.text.with(|t| t.is_empty()));
    let refused = Memo::new(move |_| app.note.with(|n| n.1) && app.text.with(|t| !t.is_empty()));
    let write = move |_| {
        app.note.set(Default::default());
        if let Some(say) = document().get_element_by_id("say").and_then(|s| s.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = say.focus();
        }
    };
    view! {
        <form class="say" on:submit=run>
            <div>
                <input id="say" aria-label="Type an order" autocomplete="off" placeholder=hint bind:value=app.text />
                <Show when=move || app.text.with(|t| !t.trim().is_empty())><button>"Add"</button></Show>
                <Show when=move || told.get()>
                    <div class="told" role="status" class:bad=move || app.note.with(|n| n.1)>
                        {move || (!app.note.with(|n| n.1)).then(|| partner::icon(partner::TICK))}
                        <p title=move || app.note.get().0 on:click=write>{move || app.note.get().0}</p>
                        <Show when=move || app.fresh.with(Option::is_some)><button type="button" on:click=move |_| app.undo()>"Undo"</button></Show>
                        <button type="button" aria-label="Close" on:click=write>"×"</button>
                    </div>
                </Show>
            </div>
            {mic(app)}
        </form>
        <Show when=move || refused.get()><p role="alert" class="note bad">{move || app.note.get().0}</p></Show>
    }
}

fn who(people: Vec<Staff>, staff: RwSignal<String>) -> impl IntoView {
    (!people.is_empty()).then(|| view! {
        <label for="n_who">"Said by"<select id="n_who" bind:value=staff>
            <option value="0">"Choose"</option>
            {people.into_iter().map(|s| view! { <option value=s.id.to_string()>{s.name}</option> }).collect_view()}
        </select></label>
    })
}

pub fn noted_sheet(app: App, n: Noted, people: Vec<Staff>) -> impl IntoView {
    app.note.set(Default::default());
    let rows: Vec<_> = n.moves.iter().map(|m| (m.clone(), RwSignal::new(m.kind), RwSignal::new(plain(m.qty, 3)), RwSignal::new(true))).collect();
    let money_only = rows.is_empty();
    let staff = RwSignal::new(n.staff.to_string());
    let (what, cash) = (RwSignal::new(n.what.clone()), RwSignal::new(if n.amount > 0 { plain(n.amount, 2) } else { String::new() }));
    let (shot, no_bill, reading) = (RwSignal::new(None::<Shot>), RwSignal::new(false), RwSignal::new(false));
    let kinds: Vec<_> = rows.iter().map(|r| (r.1, r.3)).collect();
    let came = Memo::new(move |_| kinds.iter().any(|(k, on)| on.get() && k.get() == StockMove::Received));
    let (text, forms) = (n.text.clone(), rows.clone());
    let people_too = people.clone();
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let bad = |why: &str| app.note.set((why.into(), true));
        let moves = forms.iter().filter(|r| r.3.get()).map(|(m, kind, qty, _)| Some(StockSaid { kind: kind.get(), qty: fixed(&qty.get(), 3)?, ..m.clone() })).collect::<Option<Vec<_>>>();
        let (Some(moves), Some(amount)) = (moves, amount(cash, 2)) else { return bad(HOW) };
        let noted = Noted { text: text.clone(), what: what.get(), amount, moves, staff: staff.get().parse().unwrap_or(0) };
        if !people_too.is_empty() && noted.staff == 0 {
            return bad("Choose who said it");
        }
        let photo = shot.get();
        if came.get() && photo.is_none() {
            return bad(if no_bill.get() { "Add a photo of the goods" } else { "Add a photo of the bill" });
        }
        let small = if came.get() { photo.as_ref().map(Shot::base64_small).unwrap_or_default() } else { String::new() };
        let no_bill = no_bill.get();
        let plainly = move |noted| app.act("save_noted", SaveNoted { noted, photo: small, no_bill }, |_| ());
        let Some(photo) = photo.filter(|_| came.get() && !no_bill) else { return plainly(noted) };
        // With the online AI the bill is read, and compared with what was said.
        reading.set(true);
        app.note.set(Default::default());
        let sheet = app.sheet.get_untracked();
        let people = people_too.clone();
        spawn_local(async move {
            if call::<bool>("has_ai_key", Nothing {}).await != Ok(true) {
                reading.try_set(false);
                return plainly(noted);
            }
            let read = photo::read(photo, Some((noted, people))).await;
            reading.try_set(false);
            if app.sheet.get_untracked() == sheet {
                match read {
                    Ok(next) => app.sheet.set(Some(next)),
                    Err(e) => app.note.set((e, true)),
                }
            }
        });
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>"Is this right?"</h2>
            <p class="heard">{format!("“{}”", n.text)}</p>
            {rows.into_iter().map(|(m, kind, qty, on)| view! {
                <div class="moved" class:gone=move || !on.get()>
                    <b>{m.name.clone()}</b>
                    <label><input inputmode="decimal" autocomplete="off" aria-label=format!("{} amount", m.name) bind:value=qty disabled=move || !on.get() /><span>{m.unit.clone()}</span></label>
                    <select aria-label=format!("What happened to {}", m.name) disabled=move || !on.get() on:change:target=move |e| if let Some(k) = KINDS.iter().find(|k| k.1 == e.target().value()) { kind.set(k.0) }>
                        {KINDS.iter().map(|k| view! { <option value=k.1 selected={k.0 == m.kind}>{k.1}</option> }).collect_view()}
                    </select>
                    <button type="button" class="link" on:click=move |_| on.update(|o| *o = !*o)>{move || if on.get() { "Leave out" } else { "Put back" }}</button>
                </div>
            }).collect_view()}
            {money_only.then(|| field("What for", "n_what", what))}
            <Show when=move || money_only || came.get()>
                {field(if money_only { "Cash paid ₹" } else { "Cash paid for it ₹ (optional)" }, "n_cash", cash)}
            </Show>
            {who(people, staff)}
            <Show when=move || came.get()>
                {picture(app, shot)}
                <label class="check" for="n_none"><input id="n_none" type="checkbox" bind:checked=no_bill />"There is no bill. This is a photo of the goods, and the owner approves it"</label>
            </Show>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Not right"</button>
                <button id="n_save" autofocus disabled=move || app.busy.get() || reading.get()>{move || if reading.get() { "Reading the bill, up to a minute…" } else if came.get() && no_bill.get() { "Send to the owner" } else { "Yes, save" }}</button></div>
        </form>
    }
}

pub fn price_sheet(app: App, id: i64, name: String, old: Paise, new: Paise) -> impl IntoView {
    app.note.set(Default::default());
    let price = RwSignal::new(plain(new, 2));
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        match fixed(&price.get(), 2) {
            Some(price) => app.act("set_price", SetPrice { id, price }, |_| ()),
            None => app.note.set(("Type the price as a number, such as 45".into(), true)),
        }
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{name}</h2>
            <p>{format!("Now {}", rupees(old))}</p>
            {field("New price ₹", "v_price", price)}
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button autofocus disabled=move || app.busy.get()>"Change the price"</button></div>
        </form>
    }
}

/// On the Stock page: goods without a bill, for the owner.
pub fn waiting(app: App) -> impl IntoView {
    let all = RwSignal::new(Vec::<Told>::new());
    load(app, "goods_waiting", all);
    view! {
        <Show when=move || all.with(|a| !a.is_empty())>
            <div class="list from-partner">
                <For each=move || all.get() key=|t| t.id let:t>
                    {
                        let whole = t.clone();
                        view! {
                            <div class="entry">
                                <div><b>{format!("No bill: {}", t.what)}</b><small>{format!("{}{}{}", t.time, if t.who.is_empty() { "" } else { ", " }, t.who)}</small></div>
                                {(t.amount > 0).then(|| view! { <span class="money">{rupees(t.amount)}</span> })}
                                <button on:click=move |_| app.sheet.set(Some(Sheet::Goods(whole.clone())))>"Owner: look"</button>
                            </div>
                        }
                    }
                </For>
            </div>
        </Show>
    }
}

fn saved_photo(app: App, id: i64) -> impl IntoView {
    let photo = RwSignal::new(None::<String>);
    spawn_local(async move {
        match call::<Option<String>>("said_photo", Id { id }).await {
            Ok(p) => { photo.try_set(p); }
            Err(e) => app.note.set((e, true)),
        }
    });
    move || photo.get().map(|p| view! { <div class="photo kept"><img src=format!("data:image/jpeg;base64,{p}") alt="The photo that was added" /></div> })
}

pub fn goods_sheet(app: App, t: Told) -> impl IntoView {
    app.note.set(Default::default());
    let (id, pin, locked) = (t.id, RwSignal::new(String::new()), RwSignal::new(false));
    spawn_local(async move {
        if call::<bool>("has_owner_pin", Nothing {}).await == Ok(true) {
            locked.try_set(true);
        }
    });
    let settle = move |keep: bool| app.act("settle_goods", Settle { id, keep, pin: pin.get_untracked() }, |_| ());
    view! {
        <form class="stack" on:submit=move |e: SubmitEvent| { e.prevent_default(); settle(true) }>
            <h2>{t.what}</h2>
            <p>{format!("{}: “{}”, {}. No bill.", if t.who.is_empty() { "Somebody".into() } else { t.who }, t.text, t.time)}</p>
            {(t.amount > 0).then(|| view! { <p>{format!("Paid in cash: {}", rupees(t.amount))}</p> })}
            {saved_photo(app, id)}
            <Show when=move || locked.get() fallback=|| view! { <p class="note">"Anybody here can approve this. Set the owner's PIN on the Staff page to change that."</p> }>
                <label for="g_pin">"Owner's PIN"<input id="g_pin" type="password" inputmode="numeric" autocomplete="off" bind:value=pin /></label>
            </Show>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button>
                <button class="plain" type="button" on:click=move |_| settle(false)>"Do not add"</button>
                <button disabled=move || app.busy.get()>"Approve"</button></div>
        </form>
    }
}

pub fn photo_sheet(app: App, t: Told) -> impl IntoView {
    app.note.set(Default::default());
    view! {
        <div class="stack">
            <h2>{t.what}</h2>
            {saved_photo(app, t.id)}
            {sheet_error(app)}
            <div class="act"><button type="button" on:click=move |_| app.sheet.set(None)>"Back"</button></div>
        </div>
    }
}

pub fn ask_pin(app: App) {
    spawn_local(async move {
        match call::<bool>("has_owner_pin", Nothing {}).await {
            Ok(has) => app.sheet.set(Some(Sheet::OwnerPin(has))),
            Err(e) => app.note.set((e, true)),
        }
    });
}

pub fn pin_sheet(app: App, has: bool) -> impl IntoView {
    app.note.set(Default::default());
    let (old, new) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let remove = RwSignal::new(false);
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        if !remove.get() && new.with(|n| n.trim().is_empty()) {
            return app.note.set(("Type 4 to 8 digits".into(), true));
        }
        app.act("save_owner_pin", Pin { old: old.get(), new: if remove.get() { String::new() } else { new.get() } }, |_| ());
    };
    let secret = |label: &'static str, id: &'static str, v: RwSignal<String>| view! { <label for=id>{label}<input id=id type="password" inputmode="numeric" autocomplete="off" bind:value=v /></label> };
    view! {
        <form class="stack" on:submit=save>
            <h2>"Owner's PIN"</h2>
            <p>"It is asked when goods without a bill are approved. Write it down somewhere safe: nobody can read it back here."</p>
            {has.then(|| secret("Old PIN", "o_old", old))}
            <Show when=move || !remove.get()>{secret("New PIN, 4 to 8 digits", "o_new", new)}</Show>
            {has.then(|| choice(remove, &[(false, "Change it"), (true, "Turn it off")]))}
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Save"</button></div>
        </form>
    }
}
