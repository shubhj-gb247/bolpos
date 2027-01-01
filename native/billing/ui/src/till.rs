//! The billing screen, drawn after docs/look.md: tables, dishes, the bill and payment on one screen where nothing moves.
use super::*;
use std::collections::BTreeSet;

/// A table that waits longer than this gets the amber outline.
pub const LATE: i64 = 20;

const PLUS: &str = "M12 5v14M5 12h14";
const MINUS: &str = "M5 12h14";
const CLOSE: &str = "M6 6l12 12M18 6L6 18";
const TICK: &str = "M5.500 12.500l4.500 4.500 8.500-9.500";
pub const MIC: &str = "M12 3.500a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0v-5a3 3 0 0 0-3-3zM5.500 11.500a6.500 6.500 0 0 0 13 0M12 18v3";
const DARK: &str = "M19.500 14.200A8.200 8.200 0 0 1 9.800 4.500a8.200 8.200 0 1 0 9.700 9.700z";
const LIGHT: &str = "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2.500v2M12 19.500v2M2.500 12h2M19.500 12h2M5.300 5.300l1.400 1.400M17.300 17.300l1.400 1.400M18.700 5.300l-1.400 1.400M6.700 17.300l-1.400 1.400";
const DOWN: &str = "M7 10l5 5 5-5";
const PERSON: &str = "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4.500 20a7.500 7.500 0 0 1 15 0";
const ABOUT: &str = "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 11v5M12 8h.01";
const RECEIPT: &str = "M6 3.500h12v17l-2-1.500-2 1.500-2-1.500-2 1.500-2-1.500-2 1.500zM9 8.500h6M9 12.500h6";
const CUP: &str = "M5 8h11v6.500a4 4 0 0 1-4 4H9a4 4 0 0 1-4-4zM16 9.500h1.500a2.500 2.500 0 0 1 0 5H16M8 3v2M11 3v2M14 3v2";
const GLASS: &str = "M6.500 7h11l-1.300 13H7.800zM7 11.500h10M13 7l1.500-4H17";
const CAKE: &str = "M4 19.500V13a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v6.500zM4 15.500c1.300 1.200 2.700 1.200 4 0 1.300 1.200 2.700 1.200 4 0 1.300 1.200 2.700 1.200 4 0 1.300 1.200 2.700 1.200 4 0M12 11V7.500M12 4.500h.01";
const PLATE: &str = "M4 17h16M5.500 17a6.500 6.500 0 0 1 13 0M12 10.500V8.500M3 20h18";
const POT: &str = "M5 10h14v6a3.500 3.500 0 0 1-3.500 3.500h-7A3.500 3.500 0 0 1 5 16zM2.500 12H5M19 12h2.500M9.500 7c-.8-1 .8-2 0-3.200M14.500 7c-.8-1 .8-2 0-3.200";
const SAMOSA: &str = "M12 4.500c.9 0 1.500.5 2 1.300l6 10.700c.7 1.400-.1 2.800-1.700 2.800H5.700c-1.600 0-2.400-1.400-1.700-2.800l6-10.700c.5-.8 1.100-1.300 2-1.300zM7.500 15.500c3-1.600 6-1.600 9 0";

pub fn glyph(d: &'static str) -> impl IntoView {
    view! { <svg class="glyph" aria-hidden="true" viewBox="0 0 24 24"><path d=d /></svg> }
}

pub fn title(o: &Order) -> String {
    named(&o.label)
}

/// `T4` is written out as "Table 4".
pub fn named(label: &str) -> String {
    match label.strip_prefix('T').filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) {
        Some(n) => format!("Table {n}"),
        None => label.to_owned(),
    }
}

/// Each kind of dish has one icon and one colour. A category nobody thought of gets a plate and the next colour.
fn dish_icon(name: &str, cat: &str, nth: usize) -> (&'static str, &'static str) {
    let (name, cat) = (name.to_lowercase(), cat.to_lowercase());
    let has = |s: &str, any: &[&str]| any.iter().any(|w| s.contains(w));
    let drink = has(&cat, &["drink", "beverage", "chai", "tea", "coffee", "juice", "shake", "lassi"]);
    if name.contains("samosa") {
        (SAMOSA, "c2")
    } else if drink && has(&name, &["cold", "ice", "juice", "shake", "lassi", "soda", "water", "lime"]) {
        (GLASS, "c4")
    } else if drink {
        (CUP, "c4")
    } else if has(&cat, &["dessert", "sweet", "cake", "ice cream", "mithai"]) {
        (CAKE, "c5")
    } else if has(&cat, &["main", "curry", "rice", "biryani", "thali", "sabzi"]) {
        (POT, "c1")
    } else if has(&cat, &["snack", "starter", "chaat", "sandwich"]) {
        (PLATE, "c2")
    } else {
        (PLATE, ["c3", "c0", "c6", "c1", "c5"][nth % 5])
    }
}

/// What an order changed, as people say it: "2 Samosa, 1 Veg Biryani for Table 4".
pub fn in_words(new: &State, old: &State, key: &str, lines: &[(i64, i64)]) -> String {
    let order = |s: &State| s.orders.iter().find(|o| o.key == key).cloned().unwrap_or_default();
    let (now, was) = (order(new), order(old));
    let name = |id: i64| now.lines.iter().chain(&was.lines).find(|l| l.item == id).map_or(String::new(), |l| l.name.clone());
    let some = |more: bool| lines.iter().filter(|l| (l.1 > 0) == more).map(|l| format!("{} {}", l.1.abs(), name(l.0))).collect::<Vec<_>>().join(", ");
    let (plus, minus) = (some(true), some(false));
    let table = title(if now.label.is_empty() { &was } else { &now });
    match (plus.is_empty(), minus.is_empty()) {
        (false, true) => format!("{plus} for {table}"),
        (true, _) => format!("{minus} taken off {table}"),
        _ => format!("{plus} added and {minus} taken off {table}"),
    }
}

/// Dark when it was chosen here before, or else when the computer is.
pub fn starts_dark() -> bool {
    match window().local_storage().ok().flatten().and_then(|k| k.get_item("look").ok().flatten()) {
        Some(look) => look == "dark",
        None => window().match_media("(prefers-color-scheme: dark)").ok().flatten().is_some_and(|m| m.matches()),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Now {
    Free,
    Ordering,
    Waiting,
    Eating,
    Paying,
}

fn stage(o: &Order) -> Now {
    if o.lines.is_empty() && !o.unsent {
        Now::Free
    } else if o.unsent {
        Now::Ordering
    } else if o.billed {
        Now::Paying
    } else if o.lines.iter().any(|l| l.places().1 > 0) {
        Now::Waiting
    } else {
        Now::Eating
    }
}

/// How long they have waited for the kitchen, or else how long they have been here.
fn minutes(o: &Order, now: i64) -> i64 {
    let from = if stage(o) == Now::Waiting && o.waiting > 0 { o.waiting } else { o.opened };
    if from == 0 { 0 } else { (now - from).max(0) / 60_000 }
}

pub fn span(minutes: i64) -> String {
    if minutes < 100 { format!("{minutes} min") } else { format!("{} h", minutes / 60) }
}

/// The time on the billing computer, moving on by itself.
fn clock(app: App) -> Memo<i64> {
    let ahead = Memo::new(move |_| app.state.with(|s| if s.now == 0 { 0 } else { s.now - js_sys::Date::now() as i64 }));
    let tick = RwSignal::new(0u32);
    spawn_local(async move {
        while tick.try_update(|t| *t = t.wrapping_add(1)).is_some() {
            pause(5000).await;
        }
    });
    Memo::new(move |_| {
        tick.track();
        js_sys::Date::now() as i64 + ahead.get()
    })
}

/// The background: Shubham's waves, still.
#[component]
pub fn Waves() -> impl IntoView {
    view! {
        <svg class="waves" viewBox="0 0 1754 986" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
            <path class="w1" d="M0 307C39 298 150 253 233 252C316 251 411 284 499 303C587 322 673 361 760 366C847 371 932 356 1020 331C1108 306 1165 234 1287 213C1409 192 1676 208 1754 207V986H0z"/>
            <path class="w2" d="M0 519C39 513 150 479 233 483C316 487 411 526 499 543C587 560 673 589 760 585C847 581 932 549 1020 520C1108 491 1165 426 1287 411C1409 396 1676 426 1754 429V986H0z"/>
            <path class="w3" d="M0 728C39 721 150 688 233 687C316 686 411 707 499 720C587 733 673 760 760 765C847 770 932 769 1020 750C1108 731 1165 674 1287 651C1409 628 1676 616 1754 609V986H0z"/>
            <path class="w4" d="M0 901C39 896 150 872 233 870C316 868 411 883 499 891C587 899 673 914 760 918C847 922 932 924 1020 912C1108 900 1165 862 1287 843C1409 824 1676 806 1754 799V986H0z"/>
        </svg>
    }
}

/// What this person needs all day. The rest is one tap away under More.
const TABS: [Page; 4] = [Page::Billing, Page::Past, Page::Khata, Page::Shift];

#[component]
pub fn Top(app: App) -> impl IntoView {
    let more = RwSignal::new(false);
    // The kitchen's own screen shows orders and nothing else.
    let alone = devices::role() == Some(Role::Kitchen);
    let name = |p: Page| PAGES.iter().find(|x| x.0 == p).map_or("", |x| x.1);
    let offline = RwSignal::new(false);
    spawn_local(async move {
        let mut missed = 0;
        loop {
            missed = if call::<bool>("online", Nothing {}).await.unwrap_or(true) { 0 } else { missed + 1 };
            // One missed answer is no reason to say anything.
            if offline.try_set(missed > 1).is_some() {
                break;
            }
            pause(if missed == 1 { 3000 } else { 20_000 }).await;
        }
    });
    view! {
        <div class="top">
            <div>
                <b class="place">{move || app.state.with(|s| s.settings.name.clone())}</b>
                <Show when=move || alone><button class="btn small" on:click=move |_| app.sheet.set(Some(Sheet::ThisDevice))>"This computer"</button></Show>
                <Show when=move || !alone><div class="tabs" role="navigation" aria-label="Pages">
                    {move || TABS.into_iter().filter(|p| app.can(name(*p))).map(|p| view! { <button class="tab" aria-pressed=move || (app.page.get() == p).to_string() on:click=move |_| { more.set(false); app.go(p) }>{name(p)}</button> }).collect_view()}
                    <span class="more">
                        <button class="tab" aria-label="More" aria-pressed=move || (!TABS.contains(&app.page.get())).to_string() aria-expanded=move || more.get().to_string() on:click=move |_| more.update(|m| *m = !*m)>{move || if TABS.contains(&app.page.get()) { "More" } else { name(app.page.get()) }}{glyph(DOWN)}</button>
                        <Show when=move || more.get()>
                            <div class="shade" on:click=move |_| more.set(false)></div>
                            <div class="drop">
                                {PAGES.into_iter().filter(|p| !TABS.contains(&p.0) && app.can(p.1)).map(|(p, name)| view! { <button on:click=move |_| { more.set(false); app.go(p) }>{name}</button> }).collect_view()}
                                {move || if app.can("Settings") {
                                    view! { <button on:click=move |_| { more.set(false); app.sheet.set(Some(Sheet::Settings(app.state.get_untracked().settings))) }>"Settings"</button> }.into_any()
                                } else {
                                    view! { <button on:click=move |_| { more.set(false); screens::ask(app) }>"Second screens"</button> }.into_any()
                                }}
                                <Show when=move || app.me.with(|m| m.on && m.id > 0)><button on:click=move |_| { more.set(false); app.sheet.set(Some(Sheet::MyPin)) }>"Change my PIN"</button></Show>
                            </div>
                        </Show>
                    </span>
                </div></Show>
            </div>
            <div>
                <Show when=move || offline.get()><p class="offline" role="status" title="Bills are kept on this computer">{glyph(ABOUT)}<span>"No internet. Billing still works"</span></p></Show>
                <Show when=move || app.me.with(|m| m.on)><button class="btn person" title="Sign out, for the next person" on:click=move |_| app.sign_out()>{glyph(PERSON)}<span>{move || app.me.with(|m| m.name.clone())}</span></button></Show>
                <button class="btn square" aria-label=move || if app.dark.get() { "Switch to light" } else { "Switch to dark" } on:click=move |_| app.set_dark(!app.dark.get_untracked())>{move || glyph(if app.dark.get() { LIGHT } else { DARK })}</button>
            </div>
        </div>
    }
}

/// A slip that did not print covers the tabs until someone answers.
#[component]
pub fn Trouble(app: App) -> impl IntoView {
    let first = Memo::new(move |_| app.trouble.with(|t| t.first().cloned()));
    let done = move || app.trouble.update(|t| _ = (!t.is_empty()).then(|| t.remove(0)));
    move || first.get().map(|t| {
        let kot = t.kitchen.is_some();
        view! {
            <div class="trouble" role="alert">
                {glyph(RECEIPT)}
                <span>{t.text.clone()}<small>{t.why.clone()}</small></span>
                <button class="btn" on:click=move |_| { done(); printing::print(app, t.slips.clone()) }>"Print again"</button>
                <button class="btn" on:click=move |_| done()>{if kot { "I told the kitchen" } else { "Leave it" }}</button>
            </div>
        }
    })
}

/// Speak or type anything: orders, stock, expenses, prices. Then it shows what was heard, what was understood, and Undo.
#[component]
fn Say(app: App) -> impl IntoView {
    let run = move |e: SubmitEvent| {
        e.prevent_default();
        let text = app.text.get();
        if !text.trim().is_empty() {
            app.understand(text, false);
        }
    };
    let listening = move || app.voice.get() == Voice::Listening;
    let told = Memo::new(move |_| !app.typing.get() && (app.note.with(|n| !n.0.is_empty()) || matches!(app.voice.get(), Voice::Listening | Voice::Thinking)));
    let write = move |_| app.write();
    let undo = move || view! { <Show when=move || !listening() && app.steps.with(|s| !s.is_empty())><button type="button" class="btn" disabled=move || app.busy.get() on:click=move |_| app.undo()>"Undo"</button></Show> };
    view! {
        <form class="say" class:on=listening on:submit=run>
            <input id="say" class:under=move || told.get() tabindex=move || if told.get() { "-1" } else { "0" } aria-label="Type an order" autocomplete="off" placeholder="Speak or type: table 4 do masala chai, send KOT" bind:value=app.text
                on:input=move |_| app.typing.set(true) on:blur=move |_| if app.text.with_untracked(String::is_empty) { app.typing.set(false) } />
            <Show when=listening><span class="sound" aria-hidden="true"><i></i><i></i><i></i><i></i></span></Show>
            <Show when=move || told.get()>
                <span class="did" role="status" class:bad=move || !listening() && app.note.with(|n| n.1)>
                    <small>{move || match app.voice.get() {
                        Voice::Listening => "Listening".into(),
                        Voice::Thinking => "One moment".into(),
                        _ => app.heard.with(|h| if h.is_empty() { "Last thing you did".to_owned() } else { h.clone() }),
                    }}</small>
                    <b title=move || app.note.get().0>{move || match app.voice.get() {
                        Voice::Listening => "Say the table and the dishes".into(),
                        Voice::Thinking => "Working out what you said".into(),
                        _ => spaced(&app.note.get().0),
                    }}</b>
                </span>
            </Show>
            {undo}
            <Show when=move || told.get() && !listening()><button type="button" class="btn type" on:click=write>"Type"</button></Show>
            <Show when=move || !told.get() && app.text.with(|t| !t.trim().is_empty())><button class="btn">"Add"</button></Show>
            <button type="button" class="btn strong speak" title="Speak (F2)" disabled=move || app.voice.get() == Voice::Thinking
                aria-label=move || if listening() { "Stop listening" } else { "Speak an order" } on:click=move |_| app.mic()>
                {move || glyph(if listening() { TICK } else { MIC })}
                <span>{move || match app.voice.get() {
                    Voice::Listening => "Done".to_owned(),
                    Voice::Downloading(n, all) if all > 0 => format!("{}%", n * 100 / all),
                    _ => "Speak".to_owned(),
                }}</span>
            </button>
        </form>
    }
}

#[component]
pub fn BillingPage(app: App) -> impl IntoView {
    let now = clock(app);
    let cat = RwSignal::new(String::new()); // empty = all
    let cats = Memo::new(move |_| {
        let mut out = vec![String::new()];
        app.state.with(|s| s.menu.iter().filter(|m| !m.off).for_each(|m| if !out.contains(&m.cat) { out.push(m.cat.clone()) }));
        out
    });
    // The category on screen can disappear when the menu is changed.
    let shown = Memo::new(move |_| cat.with(|c| if cats.with(|all| all.contains(c)) { c.clone() } else { String::new() }));
    let keys = Memo::new(move |_| app.state.with(|s| s.orders.iter().map(|o| o.key.clone()).collect::<Vec<_>>()));
    view! {
        <div class="counter" class:away=move || app.page.get() != Page::Billing>
            <div class="left">
                <Say app />
                {guests::waiting(app)}
                {partner::waiting(app)}
                {partner::told(app)}
                <div class="tables" role="group" aria-label="Tables">
                    <For each=move || keys.get() key=|k| k.clone() let:key>
                        {
                            let pick = key.clone();
                            let short = key.strip_prefix('P').map_or(key.clone(), |n| format!("#{n}"));
                            let mine = key.clone();
                            let o = Memo::new(move |_| app.state.with(|s| s.orders.iter().find(|o| o.key == key).cloned()).unwrap_or_default());
                            let is = Memo::new(move |_| o.with(stage));
                            let time = Memo::new(move |_| o.with(|o| minutes(o, now.get())));
                            let late = move || is.get() == Now::Waiting && time.get() >= LATE;
                            view! {
                                <button class="table" class:free=move || is.get() == Now::Free class:late=late aria-pressed=move || app.open.with(|k| *k == mine).to_string() on:click=move |_| app.pick(pick.clone())>
                                    <span><b>{short}</b><Show when=move || is.get() != Now::Free><small class="time">{move || match time.get() { 0 => "now".into(), m => span(m) }}</small></Show></span>
                                    <small class="is">{move || match is.get() { Now::Free => "Free", Now::Ordering => "Ordering", Now::Waiting => "Waiting", Now::Eating => "Eating", Now::Paying => "Paying" }}</small>
                                    <small>{move || (is.get() != Now::Free).then(|| rs(o.with(|o| o.totals.total)))}</small>
                                </button>
                            }
                        }
                    </For>
                    <button class="table free" aria-label="New takeaway" on:click=move |_| app.act("new_takeaway", Nothing {}, |_| ())><span><b class="new">"New"</b>{glyph(PLUS)}</span><small>"Takeaway"</small><small></small></button>
                </div>
                <div class="tabs" role="group" aria-label="Kind of dish">
                    <For each=move || cats.get() key=|c| c.clone() let:c>
                        {
                            let (name, pick) = (c.clone(), c.clone());
                            view! { <button class="tab" aria-pressed=move || shown.with(|x| *x == c).to_string() on:click=move |_| cat.set(pick.clone())>{if name.is_empty() { "All".into() } else { name }}</button> }
                        }
                    </For>
                </div>
                <div class="dishes">
                    <For each=move || app.state.with(|s| s.menu.iter().filter(|m| !m.off && shown.with(|c| c.is_empty() || *c == m.cat)).cloned().collect::<Vec<_>>()) key=|m| (m.id, m.price, m.name.clone(), m.out) let:m>
                        {
                            let qty = Memo::new(move |_| app.order().and_then(|o| o.lines.iter().find(|l| l.item == m.id).map(|l| l.qty)).unwrap_or(0));
                            let (icon, colour) = dish_icon(&m.name, &m.cat, cats.with_untracked(|c| c.iter().position(|x| *x == m.cat).unwrap_or(0)));
                            view! {
                                <button class="dish" class:on=move || { qty.get() > 0 } class:gone=m.out on:click=move |_| app.change(m.id, 1)>
                                    <b>{m.name}</b>
                                    <span>{if m.out { view! { <span class="risk">"Out of stock"</span> }.into_any() } else { view! { <span class="sum">{rs(m.price)}</span> }.into_any() }}
                                        {move || if qty.get() > 0 { view! { <span class="badge">{qty}</span> }.into_any() } else { view! { <span class=colour>{glyph(icon)}</span> }.into_any() }}</span>
                                </button>
                            }
                        }
                    </For>
                </div>
            </div>
            <Bill app now />
        </div>
    }
}

/// The amounts someone is likely to hand over: exact, or the next 50, 100 or 500.
fn notes(total: Paise) -> Vec<Paise> {
    let up = |to: Paise| (total + to - 1) / to * to;
    BTreeSet::from([total, up(5000), up(10_000), up(50_000)]).into_iter().collect()
}

#[component]
fn Bill(app: App, now: Memo<i64>) -> impl IntoView {
    let order = Memo::new(move |_| app.order());
    let lines = move || order.get().map(|o| o.lines).unwrap_or_default();
    let totals = Memo::new(move |_| order.get().map(|o| o.totals).unwrap_or_default());
    let unsent = Memo::new(move |_| order.with(|o| o.as_ref().is_some_and(|o| o.unsent)));
    let any = Memo::new(move |_| order.with(|o| o.as_ref().is_some_and(|o| !o.lines.is_empty())));
    let way = Memo::new(move |_| app.way.get().filter(|_| any.get()));
    let name = move || order.get().map(|o| title(&o));
    let gave = RwSignal::new(0);
    let qr = RwSignal::new(None::<Option<Qr>>);
    // The amount given, and the QR on both screens, follow the total.
    Effect::new(move |was: Option<bool>| {
        let total = totals.get().total;
        gave.set(total);
        let scan = way.get() == Some(PayMode::Upi) && total > 0;
        let key = app.open.get();
        if scan {
            qr.set(None);
            load_qr(app, qr, key, total);
        } else if was == Some(true) {
            screens::show_customer(key, None);
        }
        scan
    });
    // The kitchen's ticket for this table is one that did not print.
    let not_printed = Memo::new(move |_| order.with(|o| o.as_ref().is_some_and(|o| app.trouble.with(|t| t.iter().any(|t| t.kitchen.as_ref() == Some(&o.label))))));
    // Which plates are asked about: item, name, how many, and whether they are on the table already.
    let ask = RwSignal::new(None::<(i64, String, i64, bool)>);
    let place = move |l: &Line, at: usize| { let p = l.places(); [p.0, p.1, p.2][at] };
    // A dish keeps its row when its number changes, so quick taps on + and − all count.
    let part = move |at: usize| {
        let mine = move || lines().into_iter().filter(|l| place(l, at) > 0).collect::<Vec<_>>();
        view! {
            <For each=mine key=|l| l.item let:l>
                {
                    let item = l.item;
                    let each = if l.qty > 0 { l.amount / l.qty } else { 0 };
                    let n = Memo::new(move |_| order.with(|o| o.as_ref().and_then(|o| o.lines.iter().find(|l| l.item == item)).map_or(0, |l| place(l, at))));
                    // Taking off a plate takes one from the kitchen first, so those on the table wait until it has none.
                    let can = move || at == 1 || order.with(|o| o.as_ref().and_then(|o| o.lines.iter().find(|l| l.item == item)).is_some_and(|l| l.places().1 == 0));
                    let name = StoredValue::new(l.name.clone());
                    view! {
                        <div class="row">
                            <span class="name"><b>{l.name.clone()}</b></span>
                            {if at == 0 {
                                view! { <span class="qty">
                                    <button class="btn square" aria-label=format!("One less {}", l.name) on:click=move |_| app.change(item, -1)>{glyph(MINUS)}</button>
                                    <b>{n}</b>
                                    <button class="btn square" aria-label=format!("One more {}", l.name) on:click=move |_| app.change(item, 1)>{glyph(PLUS)}</button>
                                </span> }.into_any()
                            } else {
                                view! { <span class="once">{n}" ×"</span>
                                    <Show when=can><button class="btn square out" aria-label=format!("Cancel {}", name.get_value()) on:click=move |_| ask.set(Some((item, name.get_value(), n.get_untracked(), at == 2)))>{glyph(CLOSE)}</button></Show> }.into_any()
                            }}
                            <span class="sum">{move || rs(each * n.get())}</span>
                        </div>
                    }
                }
            </For>
        }
    };
    let cancelled = move || order.get().map(|o| o.cancelled).unwrap_or_default();
    let has = move |at: usize| lines().iter().any(|l| place(l, at) > 0);
    let less = move |label: &'static str, act: fn(App)| view! { <button class="btn small" disabled=move || !any.get() on:click=move |_| act(app)>{label}</button> };
    view! {
        <section class="card bill" aria-label="Bill">
            <div class="bill-head"><h1>{name}</h1>
                <Show when=move || way.get().is_some() fallback=move || view! { <Show when=move || any.get()><span class="stay">{move || order.with(|o| o.as_ref().map(|o| match minutes(o, now.get()) { 0 => "now".into(), m => span(m) }))}</span></Show> }>
                    <button class="btn small" on:click=move |_| app.way.set(None)>"Back to the bill"</button>
                </Show>
            </div>
            <Show when=move || way.get().is_none()>
                <div class="lines">
                    <Show when=move || !any.get() && !unsent.get()><p class="empty">"Nothing ordered yet. Say it, type it or tap it."</p></Show>
                    <Show when=move || unsent.get()><h2><span class="dot"></span>"Not sent yet"</h2></Show>
                    {part(0)}
                    <For each=cancelled key=|c| c.clone() let:c>
                        <div class="row"><span class="name"><b class="struck">{c.1.clone()}</b><small>"Cancelled. Send KOT tells the kitchen"</small></span><span class="once">{format!("{} ×", c.2)}</span>
                            <button class="btn small" on:click=move |_| app.change(c.0, c.2)>"Keep it"</button></div>
                    </For>
                    <Show when=move || has(1)><h2 class="plainly">{move || if not_printed.get() { "Did not print" } else { "In the kitchen" }}</h2></Show>
                    {part(1)}
                    <Show when=move || has(2)><h2 class="plainly">"On the table"</h2></Show>
                    {part(2)}
                </div>
            </Show>
            <Show when=move || way.get() == Some(PayMode::Cash)>
                <div class="lines gave"><b>"They gave"</b>
                    <div class="picks">{move || notes(totals.get().total).into_iter().map(|n| view! { <button aria-pressed=move || (gave.get() == n).to_string() on:click=move |_| gave.set(n)>{rs(n)}</button> }).collect_view()}</div>
                    <p class="back-give"><span>"Give back"</span><b class="sum">{move || rs((gave.get() - totals.get().total).max(0))}</b></p>
                    {sheet_error(app)}
                </div>
            </Show>
            <Show when=move || way.get() == Some(PayMode::Upi)>
                <div class="lines gave"><b>"The customer scans this"</b><div class="code">{show_qr(qr)}</div><p>"Check that the money has reached your UPI app."</p>{sheet_error(app)}</div>
            </Show>
            <Show when=move || way.get() == Some(PayMode::Card)>
                <div class="lines gave"><b>"The customer taps or inserts the card"</b><p>"Check that the card machine says approved."</p>{sheet_error(app)}</div>
            </Show>
            <div class="total" class:long=move || { totals.get().total >= 1_000_000 }><span><b>"Total"</b><small>{move || format!("with GST {}", rs(totals.get().cgst + totals.get().sgst))}</small>
                {move || (totals.get().discount > 0).then(|| view! { <small>{format!("{} off", rs(totals.get().discount))}</small> })}</span><b class="sum">{move || rs(totals.get().total)}</b></div>
            {move || match (way.get(), unsent.get(), any.get()) {
                (Some(mode), ..) => view! { <button class="btn main slot" disabled=move || app.busy.get() on:click=move |_| app.take(mode)>"Paid, print the bill"</button> }.into_any(),
                (_, true, _) => view! { <button class="btn main slot" disabled=move || app.busy.get() on:click=move |_| app.act("send_kot", Key { key: app.open.get_untracked() }, |_| ())>"Send KOT"</button> }.into_any(),
                (.., false) => view! { <span class="slot"></span> }.into_any(),
                _ if not_printed.get() => view! { <span class="slot risk">"The kitchen doesn’t have this yet"</span> }.into_any(),
                _ => view! { <span class="slot">{glyph(TICK)}{move || if has(1) { "The kitchen has everything" } else { "Everything is on the table" }}</span> }.into_any(),
            }}
            <div class="pays">{[PayMode::Cash, PayMode::Upi, PayMode::Card].map(|m| view! {
                <button class="btn" class:strong=move || any.get() && way.get().map_or(!unsent.get(), |w| w == m) disabled=move || !any.get() on:click=move |_| { app.note.update(|n| if n.1 { *n = Default::default() }); app.way.set(Some(m)) }>{m.label()}</button>
            }).collect_view()}</div>
            <div class="less">
                {less("Print bill", |app| app.act("print_bill", Key { key: app.open.get_untracked() }, |_| ()))}
                {less("Discount", |app| app.ask(Sheet::Discount))}
                {less("Split", |app| app.ask(Sheet::Split))}
                {less("Khata", khata::ask)}
            </div>
            {move || ask.get().map(|(item, name, n, served)| {
                let take = move |n: i64| { ask.set(None); app.change(item, -n) };
                view! {
                    <div class="veil" on:click=move |_| ask.set(None)>
                        <div class="window" role="dialog" aria-modal="true" aria-label=format!("Cancel {name}") on:click=|e| e.stop_propagation()>
                            <h2>{if served { format!("Take the {name} off the bill?") } else { format!("Cancel the {name}?") }}</h2>
                            <p>{if served { "It is on the table already. The customer will not pay for it." } else { "The kitchen already has it. They are told to stop when you send the KOT." }}</p>
                            <div class="acts">
                                <button class="btn" on:click=move |_| ask.set(None)>"Keep it"</button>
                                {(n > 1).then(|| view! { <button class="btn" on:click=move |_| take(1)>"Only one"</button> })}
                                <button class="btn main" on:click=move |_| take(n)>{if n > 1 { format!("All {n}") } else if served { "Take it off".into() } else { "Cancel the dish".into() }}</button>
                            </div>
                        </div>
                    </div>
                }
            })}
        </section>
    }
}
