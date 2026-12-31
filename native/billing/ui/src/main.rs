//! The Marigold billing screen. It only shows state and sends actions: every rule is in bolpos-core.
mod bills;
mod buy;
mod devices;
mod guests;
mod khata;
mod kitchen;
mod menu;
mod partner;
mod photo;
mod printing;
mod report;
mod said;
mod screens;
mod shift;
mod staff;
mod stock;

use bolpos_types::*;
use leptos::{ev::SubmitEvent, html, prelude::*};
use serde::{de::DeserializeOwned, Serialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "core"])]
    async fn invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;
}

/// What this computer does itself. Everything else goes to the shop's data, which can be on another computer.
const OWN: &[&str] = &[
    "send_order", "link", "devices", "add_device", "remove_device", "save_relay", "guest_book", "guest_stop", "connect", "disconnect", "save_ai_key", "knows_people", "people_download", "lesson",
    "show_customer", "customer_view", "open_screens", "open_screen", "close_screen", "full_screen", "overhear", "speak", "voice", "voice_download", "listen", "listen_stop",
];

#[derive(Serialize)]
struct ForShop<'a, T> {
    cmd: &'a str,
    args: T,
}

async fn call<T: DeserializeOwned>(cmd: &str, args: impl Serialize) -> Result<T, String> {
    let js = serde_wasm_bindgen::Serializer::json_compatible();
    let (cmd, args) = if OWN.contains(&cmd) { (cmd, args.serialize(&js)) } else { ("shop", ForShop { cmd, args }.serialize(&js)) };
    let args = args.map_err(|e| e.to_string())?;
    let out = invoke(cmd, args).await.map_err(|e| e.as_string().unwrap_or_else(|| "The app did not answer".into()))?;
    serde_wasm_bindgen::from_value(out).map_err(|e| e.to_string())
}

async fn pause(ms: i32) {
    let wait = js_sys::Promise::new(&mut |done, _| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(wait).await;
}

#[derive(Serialize)]
struct Nothing {}
#[derive(Serialize)]
struct Key {
    key: String,
}
#[derive(Serialize)]
struct Change {
    key: String,
    item: i64,
    by: i64,
}
#[derive(Serialize)]
struct Pay {
    key: String,
    parts: Vec<(PayMode, Paise)>,
    expected: Paise,
    /// Whose khata, when a part goes on one.
    who: Option<Who>,
}
#[derive(Serialize)]
struct Id {
    id: i64,
}
#[derive(Serialize)]
struct Import {
    text: String,
}
#[derive(Serialize)]
struct QrFor {
    key: String,
    amount: Paise,
}
#[derive(Serialize)]
struct Run {
    text: String,
    current: String,
}
#[derive(Serialize)]
struct Save {
    settings: Settings,
}

#[derive(Clone, PartialEq)]
enum Sheet {
    Pay(PayMode, Order),
    Split(Order),
    Discount(Order),
    /// The dish, and the categories and ingredients to choose from.
    Dish(Dish, MenuBook),
    PasteMenu,
    Refund(PaidBill),
    /// Puts the bill on a khata.
    Khata(Order, Vec<Customer>),
    Receive(Customer),
    Entries(Customer),
    MoveStock(Ingredient),
    /// The ingredient, all of them, and the vendors.
    Ingredient(Ingredient, Vec<Ingredient>, Vec<Vendor>),
    Count(Vec<Ingredient>),
    Vendor(Vendor),
    Dues(Vendor),
    /// Everything this vendor could sell, with what is low filled in.
    Order(Vendor),
    Delivery(Purchase),
    OpenShift,
    CloseShift(OpenShift),
    Import,
    Expense,
    /// The second screens that are open.
    Screens(Vec<String>),
    /// Packs with a barcode, and what they can go into.
    Scan(Vec<Ingredient>),
    /// The settings, and the printers installed on this computer.
    Printer(Settings, Vec<String>),
    Slips(Vec<Slip>),
    Settings(Settings),
    /// A new person has the id 0.
    Staff(Staff),
    Voice(Staff),
    /// Asks before the one-time download of the voice pack.
    GetVoice,
    Devices(DeviceBook),
    Connect,
    /// The tables' QR codes.
    Guests(GuestBook),
    /// This computer works through another one.
    ThisDevice,
    /// Whether a key for the online AI is saved.
    Ai(bool),
    Photo,
    /// What was read, the photo, and what the lines can go into.
    Check(SupplierBill, photo::Shot, Vec<Ingredient>, Vec<Vendor>, Option<(Noted, Vec<Staff>)>),
    /// Stock or money that was said, and who could have said it.
    Noted(Noted, Vec<Staff>),
    /// A dish, its price now and the new one.
    Price(i64, String, Paise, Paise),
    /// Goods without a bill, for the owner.
    Goods(Told),
    KeptPhoto(Told),
    /// Whether there is one already.
    OwnerPin(bool),
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Billing,
    Staff,
    Past,
    Khata,
    Kitchen,
    Stock,
    Buy,
    Menu,
    Shift,
    Report,
}

#[derive(Clone, Copy)]
struct App {
    page: RwSignal<Page>,
    state: RwSignal<State>,
    open: RwSignal<String>,
    note: RwSignal<(String, bool)>,
    sheet: RwSignal<Option<Sheet>>,
    busy: RwSignal<bool>,
    voice: RwSignal<Voice>,
    /// What is typed, or was heard.
    text: RwSignal<String>,
    /// What the last spoken or typed order changed on which bill, until something else is done.
    fresh: RwSignal<Option<Fresh>>,
}

/// A bill, and by how many each dish on it changed.
type Fresh = (String, Vec<(i64, i64)>);

/// What an order changed on the bill `key`: each dish, and by how many.
fn changed(old: &State, new: &State, key: &str) -> Vec<(i64, i64)> {
    let lines = |s: &State| s.orders.iter().find(|o| o.key == key).map(|o| o.lines.clone()).unwrap_or_default();
    let qty = |all: &[Line], item: i64| all.iter().find(|l| l.item == item).map_or(0, |l| l.qty);
    let (old, new) = (lines(old), lines(new));
    let mut items: Vec<i64> = old.iter().chain(&new).map(|l| l.item).collect();
    items.sort();
    items.dedup();
    items.into_iter().map(|i| (i, qty(&new, i) - qty(&old, i))).filter(|c| c.1 != 0).collect()
}

impl App {
    fn new() -> App {
        let app = App {
            page: RwSignal::new(Page::Billing),
            state: RwSignal::new(State::default()),
            open: RwSignal::new("T1".into()),
            note: RwSignal::new(Default::default()),
            sheet: RwSignal::new(None),
            busy: RwSignal::new(false),
            voice: RwSignal::new(Voice::Missing),
            text: RwSignal::new(String::new()),
            fresh: RwSignal::new(None),
        };
        app.watch_voice();
        app.watch_changes();
        app
    }

    /// Loads the shop, and again whenever something was changed on any screen or computer.
    fn watch_changes(self) {
        spawn_local(async move {
            let mut seen = String::new();
            loop {
                if let Ok(v) = call::<String>("version", Nothing {}).await {
                    if v != seen {
                        match call::<State>("state", Nothing {}).await {
                            Ok(s) => {
                                self.state.set(s);
                                seen = v;
                            }
                            Err(e) => self.note.set((e, true)),
                        }
                    }
                }
                pause(1000).await;
            }
        });
    }

    /// Keeps the microphone button up to date while something is going on.
    fn watch_voice(self) {
        spawn_local(async move {
            while let Ok(v) = call::<Voice>("voice", Nothing {}).await {
                self.voice.set(v);
                if matches!(v, Voice::Ready | Voice::Missing) {
                    break;
                }
                pause(200).await;
            }
        });
    }

    /// The microphone button: starts listening, or ends it early.
    fn mic(self) {
        match self.voice.get_untracked() {
            Voice::Missing => self.sheet.set(Some(Sheet::GetVoice)),
            Voice::Listening => spawn_local(async { let _ = call::<()>("listen_stop", Nothing {}).await; }),
            Voice::Downloading(..) | Voice::Thinking => {}
            Voice::Ready => {
                self.voice.set(Voice::Listening);
                self.note.set(Default::default());
                spawn_local(async move {
                    let said = call::<String>("listen", Nothing {}).await;
                    self.voice.set(Voice::Ready);
                    match said {
                        Ok(said) => self.understand(said, true),
                        Err(e) => self.note.set((e, true)),
                    }
                });
            }
        }
    }

    fn get_voice(self) {
        self.note.set(Default::default());
        self.voice.set(Voice::Downloading(0, 0));
        spawn_local(async move {
            let done = call::<()>("voice_download", Nothing {}).await;
            self.voice.set(if done.is_ok() { Voice::Ready } else { Voice::Missing });
            match done {
                Ok(()) => {
                    self.note.set(("Voice is ready. Press the microphone and speak".into(), false));
                    if self.sheet.get_untracked() == Some(Sheet::GetVoice) {
                        self.sheet.set(None);
                    }
                }
                Err(e) => self.note.set((e, true)),
            }
        });
        spawn_local(async move {
            pause(300).await; // let the download begin
            self.watch_voice();
        });
    }

    fn order(self) -> Option<Order> {
        self.state.with(|s| s.orders.iter().find(|o| self.open.with(|k| *k == o.key)).cloned())
    }

    /// Runs one action at a time, so a double tap on Pay cannot send two payments.
    fn act(self, cmd: &'static str, args: impl Serialize + 'static, done: impl FnOnce(bool) + 'static) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.fresh.set(None);
        spawn_local(async move {
            let ok = match call::<Outcome>(cmd, args).await {
                Ok(out) => {
                    // Not after a KOT: by then the kitchen is cooking it.
                    if let (true, true, Some(key)) = (matches!(cmd, "run" | "hear"), out.slips.is_empty(), &out.open) {
                        let what = self.state.with_untracked(|old| changed(old, &out.state, key));
                        self.fresh.set((!what.is_empty()).then(|| (key.clone(), what)));
                    }
                    self.state.set(out.state);
                    if let Some(k) = out.open {
                        self.open.set(k);
                    }
                    self.note.set((out.note, false));
                    if !out.slips.is_empty() {
                        if self.state.with_untracked(|s| s.settings.auto_print && !s.settings.printer.is_empty()) {
                            printing::print(self, out.slips.clone());
                        }
                        self.sheet.set(Some(Sheet::Slips(out.slips)));
                    } else if self.sheet.get_untracked() != Some(Sheet::GetVoice) {
                        self.sheet.set(None);
                    }
                    true
                }
                Err(e) => {
                    self.note.set((e, true));
                    false
                }
            };
            self.busy.set(false);
            done(ok);
        });
    }

    /// Takes back what the last spoken or typed order changed.
    fn undo(self) {
        let Some((key, what)) = self.fresh.get_untracked() else { return };
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.fresh.set(None);
        spawn_local(async move {
            let mut note = ("Taken back".to_owned(), false);
            for (item, by) in what {
                match call::<Outcome>("change", Change { key: key.clone(), item, by: -by }).await {
                    Ok(out) => self.state.set(out.state),
                    Err(e) => note = (e, true),
                }
            }
            self.note.set(note);
            self.busy.set(false);
        });
    }

    fn change(self, item: i64, by: i64) {
        self.act("change", Change { key: self.open.get_untracked(), item, by }, |_| ());
    }

    fn go(self, page: Page) {
        self.note.set(Default::default());
        self.page.set(page);
    }

    /// Opens a sheet about the bill on screen.
    fn ask(self, sheet: impl FnOnce(Order) -> Sheet) {
        match self.order() {
            Some(o) if !o.lines.is_empty() => self.sheet.set(Some(sheet(o))),
            _ => self.note.set(("Nothing to pay yet".into(), true)),
        }
    }
}

fn main() {
    console_error_panic_hook::set_once();
    // The webview's own right-click menu (Back, Reload) has no place on a till.
    std::mem::forget(window_event_listener(leptos::ev::contextmenu, |e| e.prevent_default()));
    // Set by the app when it opens a second screen.
    let window = js_sys::Reflect::get(&window(), &"BOLPOS_SCREEN".into()).ok().and_then(|s| s.as_string());
    spawn_local(async move {
        devices::learn_role().await;
        let screen = window.as_deref().or(match devices::role() {
            Some(Role::Partner) => Some("partner"),
            Some(Role::Kiosk) => Some("kiosk"),
            Some(Role::Tokens) => Some("tokens"),
            Some(Role::Kitchen) => Some("kitchen"),
            Some(Role::Till) | None | Some(Role::Owner | Role::Manager | Role::Staff) => None,
        });
        match screen {
            Some("partner") => screens::second(|| view! { <partner::PartnerScreen touch=false /> }),
            Some("kiosk") => screens::second(|| view! { <partner::PartnerScreen touch=true /> }),
            Some("tokens") => screens::second(screens::TokenScreen),
            Some("customer") => screens::second(screens::CustomerScreen),
            Some("kitchen") => screens::second(devices::KitchenAlone),
            _ => leptos::mount::mount_to_body(|| view! { <Billing /><devices::Lost /> }),
        }
    });
}

#[component]
fn Billing() -> impl IntoView {
    let app = App::new();
    devices::print_for_phones(app);

    let cat = RwSignal::new(String::new()); // empty = all
    let cats = Memo::new(move |_| {
        let mut out = vec![String::new()];
        app.state.with(|s| s.menu.iter().filter(|m| !m.off).for_each(|m| if !out.contains(&m.cat) { out.push(m.cat.clone()) }));
        out
    });
    // The category on screen can disappear when the menu is changed.
    let shown = Memo::new(move |_| cat.with(|c| if cats.with(|all| all.contains(c)) { c.clone() } else { String::new() }));
    screens::follow(app);
    // A barcode scanner types like a keyboard, whatever was touched last.
    let keys = window_event_listener(leptos::ev::keydown, move |e| {
        if e.key() == "F2" && app.sheet.with_untracked(Option::is_none) {
            e.prevent_default();
            return app.mic();
        }
        let typing = document().active_element().is_some_and(|a| matches!(a.tag_name().as_str(), "INPUT" | "SELECT" | "TEXTAREA"));
        if app.page.get_untracked() == Page::Billing && app.sheet.with_untracked(Option::is_none) && !typing && !e.ctrl_key() && !e.alt_key() && e.key().chars().count() == 1 && e.key() != " " {
            if let Some(say) = document().get_element_by_id("say").and_then(|s| s.dyn_into::<web_sys::HtmlElement>().ok()) {
                let _ = say.focus();
            }
        }
    });
    on_cleanup(move || keys.remove());
    view! {
        <div class="desk">
        <partner::Paper night=false />
        {nav(app)}
        <div class="app" class:away=move || app.page.get() != Page::Billing>
            <main>
                {said::bar(app, "Type or speak: table 4 two masala chai")}
                {guests::waiting(app)}
                {partner::waiting(app)}
                {partner::told(app)}
                <div class="tables">
                    <For each=move || app.state.get().orders key=|o| (o.key.clone(), o.totals.total, o.unsent, o.lines.is_empty()) let:o>
                        {
                            let (key, pick) = (o.key.clone(), o.key.clone());
                            let used = !o.lines.is_empty() || o.unsent || key.starts_with('P');
                            let money = if used { rupees(o.totals.total) } else { "Free".into() };
                            view! {
                                <button class:busy=used class:on=move || app.open.with(|k| *k == key) on:click=move |_| { app.open.set(pick.clone()); app.note.set(Default::default()); }>
                                    <b>{o.label.strip_prefix("Takeaway ").unwrap_or(&o.label).to_owned()}</b>{money}
                                </button>
                            }
                        }
                    </For>
                    <button class="add" aria-label="New takeaway" title="New takeaway" on:click=move |_| app.act("new_takeaway", Nothing {}, |_| ())>"+"</button>
                </div>
                <div class="cats">
                    <For each=move || cats.get() key=|c| c.clone() let:c>
                        {
                            let (name, pick) = (c.clone(), c.clone());
                            view! { <button class:on=move || shown.with(|x| *x == c) on:click=move |_| cat.set(pick.clone())>{if name.is_empty() { "All".into() } else { name }}</button> }
                        }
                    </For>
                </div>
                <div class="menu">
                    <For each=move || app.state.with(|s| s.menu.iter().filter(|m| !m.off && shown.with(|c| c.is_empty() || *c == m.cat)).cloned().collect::<Vec<_>>()) key=|m| (m.id, m.price, m.name.clone(), m.out) let:m>
                        {
                            let qty = Memo::new(move |_| app.order().and_then(|o| o.lines.iter().find(|l| l.item == m.id).map(|l| l.qty)).unwrap_or(0));
                            let has = move || qty.get() > 0;
                            view! {
                                <button class:has=has class:out=m.out on:click=move |_| app.change(m.id, 1)>
                                    <b>{m.name}</b>
                                    <span>{if m.out { "Out of stock".into() } else { rupees(m.price) }}<Show when=has><i>{qty}</i></Show></span>
                                </button>
                            }
                        }
                    </For>
                </div>
            </main>
            <Bill app />
        </div>
        <Show when=move || app.page.get() == Page::Menu><menu::MenuPage app /></Show>
        <Show when=move || app.page.get() == Page::Past><bills::PastPage app /></Show>
        <Show when=move || app.page.get() == Page::Khata><khata::KhataPage app /></Show>
        <Show when=move || app.page.get() == Page::Kitchen><kitchen::KitchenPage app /></Show>
        <Show when=move || app.page.get() == Page::Report><report::ReportPage app /></Show>
        <Show when=move || app.page.get() == Page::Buy><buy::BuyPage app /></Show>
        <Show when=move || app.page.get() == Page::Stock><stock::StockPage app /></Show>
        <Show when=move || app.page.get() == Page::Staff><staff::StaffPage app /></Show>
        <Show when=move || app.page.get() == Page::Shift><shift::ShiftPage app /></Show>
        <SheetView app />
        </div>
    }
}

const PAGES: [(Page, &str); 10] = [(Page::Billing, "Billing"), (Page::Past, "Past bills"), (Page::Khata, "Khata"), (Page::Kitchen, "Kitchen"), (Page::Stock, "Stock"), (Page::Buy, "Buy"), (Page::Menu, "Menu"), (Page::Shift, "Shift"), (Page::Report, "Report"), (Page::Staff, "Staff")];

/// The pages under More, because they are needed less often.
const LESS: [Page; 4] = [Page::Buy, Page::Menu, Page::Shift, Page::Staff];

fn page_icon(p: Page) -> &'static str {
    match p {
        Page::Billing => "M5 3h14v18l-3-2-2 2-2-2-2 2-2-2-3 2zM9 8h6M9 12h6",
        Page::Past => "M12 7v5l3 2M4 12a8 8 0 1 0 2.500-5.800L4 8.500M4 4v4.500h4.500",
        Page::Khata => "M6 3h12v18H6zM6 7H4M6 12H4M6 17H4M10 8h4",
        Page::Kitchen => partner::POT,
        Page::Stock => "M4 8l8-4 8 4v8l-8 4-8-4zM4 8l8 4 8-4M12 12v8",
        Page::Report => "M5 20V11M12 20V4M19 20v-6",
        Page::Buy => "M3 4h2.500l2 11h10l2-8H6.500M9 20h.01M16 20h.01",
        Page::Menu => "M5 6h14M5 12h14M5 18h9",
        Page::Shift => "M12 7v5l3 2M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0",
        Page::Staff => "M12.500 8a3.500 3.500 0 1 1-7 0a3.500 3.500 0 1 1 7 0M2.500 20c0-3.500 2.500-6 6.500-6s6.500 2.500 6.500 6M16 4.800a3.500 3.500 0 0 1 0 6.400M18 14.500c2.200.8 3.500 2.800 3.500 5.500",
    }
}

/// The pages, down the left side.
fn nav(app: App) -> impl IntoView {
    let shop = move || app.state.with(|s| s.settings.name.clone());
    if devices::role() == Some(Role::Kitchen) {
        return view! { <nav aria-label="Pages"><b>{shop}</b><button class="low" on:click=move |_| app.sheet.set(Some(Sheet::ThisDevice))>{partner::icon(page_icon(Page::Kitchen))}<span>"This computer"</span></button></nav> }.into_any();
    }
    let more = RwSignal::new(false);
    let link = move |(p, name): (Page, &'static str)| view! {
        <button class:on=move || app.page.get() == p aria-label=name aria-current=move || (app.page.get() == p).then_some("page") on:click=move |_| { more.set(false); app.go(p) }>{partner::icon(page_icon(p))}<span>{name}</span></button>
    };
    view! {
        <nav aria-label="Pages">
            <b>{shop}</b>
            {PAGES.into_iter().filter(|p| !LESS.contains(&p.0)).map(link).collect_view()}
            <div class="low more">
                <Show when=move || more.get()>
                    <div class="shade" on:click=move |_| more.set(false)></div>
                    <div class="pop">{PAGES.into_iter().filter(|p| LESS.contains(&p.0)).map(link).collect_view()}</div>
                </Show>
                <button aria-label="More" aria-expanded=move || more.get().to_string() class:on=move || LESS.contains(&app.page.get()) on:click=move |_| more.update(|m| *m = !*m)>{partner::icon("M5 12h.01M12 12h.01M19 12h.01")}<span>{move || PAGES.iter().find(|p| p.0 == app.page.get() && LESS.contains(&p.0)).map_or("More", |p| p.1)}</span></button>
            </div>
            <button aria-label="Settings" on:click=move |_| app.sheet.set(Some(Sheet::Settings(app.state.get().settings)))>{partner::icon("M4 8h9M17 8h3M4 16h3M11 16h9M15 6v4M9 14v4")}<span>"Settings"</span></button>
        </nav>
    }.into_any()
}

/// The line that says what the last action did.
fn status(app: App) -> impl IntoView {
    view! { <p role="status" class="note" class:bad=move || app.note.with(|n| n.1)>{move || app.note.get().0}</p> }
}

/// Loads a page's data, and loads it again after every saved change.
fn load<T: DeserializeOwned + Clone + Send + Sync + 'static>(app: App, cmd: &'static str, into: RwSignal<T>) {
    Effect::new(move |_| {
        app.state.track();
        spawn_local(async move {
            match call::<T>(cmd, Nothing {}).await {
                Ok(v) => { into.try_set(v); }
                Err(e) => app.note.set((e, true)),
            }
        });
    });
}

#[component]
fn Bill(app: App) -> impl IntoView {
    let order = Memo::new(move |_| app.order());
    let lines = move || order.get().map(|o| o.lines).unwrap_or_default();
    let totals = move || order.get().map(|o| o.totals).unwrap_or_default();
    let unsent = move || order.with(|o| o.as_ref().is_some_and(|o| o.unsent));
    let name = move || order.get().map(|o| match o.key.strip_prefix('T') {
        Some(n) => format!("Table {n}"),
        None => o.label,
    });
    let pay = move |mode: PayMode| view! { <button disabled=move || lines().is_empty() on:click=move |_| app.ask(|o| Sheet::Pay(mode, o))>{mode.label()}</button> };
    // Brings the dishes that were just spoken into view.
    Effect::new(move |_| {
        if app.fresh.with(Option::is_some) {
            spawn_local(async {
                pause(30).await;
                if let Some(e) = document().query_selector(".line.new:last-child, .line.new").ok().flatten() {
                    e.scroll_into_view();
                }
            });
        }
    });
    view! {
        <aside>
            <h2>{name}</h2>
            <div class="lines">
                <Show when=move || lines().is_empty()>
                    <p>{move || if unsent() { "Everything was cancelled. Send KOT to tell the kitchen." } else { "No items yet. Tap the menu, speak or type an order." }}</p>
                </Show>
                // A dish keeps its row when its number changes, so quick clicks on + and − all count.
                <For each=lines key=|l| l.item let:l>
                    {
                        let item = l.item;
                        let now = Memo::new(move |_| order.with(|o| o.as_ref().and_then(|o| o.lines.iter().find(|l| l.item == item)).map_or((0, 0), |l| (l.qty, l.amount))));
                        let new = move || app.fresh.with(|f| f.as_ref().is_some_and(|(key, what)| app.open.with(|k| k == key) && what.iter().any(|c| c.0 == item && c.1 > 0)));
                        view! {
                            <div class="line" class:new=new>
                                <span>{l.name.clone()}</span>
                                <button aria-label=format!("One less {}", l.name) on:click=move |_| app.change(item, -1)>"−"</button>
                                <b>{move || now.get().0}</b>
                                <button aria-label=format!("One more {}", l.name) on:click=move |_| app.change(item, 1)>"+"</button>
                                <span>{move || rupees(now.get().1)}</span>
                            </div>
                        }
                    }
                </For>
            </div>
            <Show when=move || { totals().discount > 0 }>
                <div>
                    <p class="sum"><span>"Subtotal"</span><span>{move || rupees(totals().sub)}</span></p>
                    <p class="sum"><span>{move || match order.get().map(|o| o.discount) {
                        Some(Discount::Percent(p)) => format!("Discount {}%", plain(p, 2)),
                        _ => "Discount".into(),
                    }}</span><span>{move || rupees(-totals().discount)}</span></p>
                    <p class="sum"><span>"Round off"</span><span>{move || rupees(totals().round)}</span></p>
                </div>
            </Show>
            <p class="total"><span>"Total"<small>{move || format!("with GST {}", rupees(totals().cgst + totals().sgst))}</small></span><b>{move || rupees(totals().total)}</b></p>
            <button class="kot" disabled=move || !unsent() on:click=move |_| app.act("send_kot", Key { key: app.open.get() }, |_| ())>{move || if unsent() || lines().is_empty() { "Send KOT" } else { "KOT sent" }}</button>
            <div class="pays">{pay(PayMode::Cash)}{pay(PayMode::Upi)}{pay(PayMode::Card)}</div>
            <div class="ways">
                <button disabled=move || lines().is_empty() on:click=move |_| app.ask(Sheet::Discount)>"Discount"</button>
                <button disabled=move || lines().is_empty() on:click=move |_| app.ask(Sheet::Split)>"Split"</button>
                <button disabled=move || lines().is_empty() on:click=move |_| khata::ask(app)>"Khata"</button>
            </div>
        </aside>
    }
}

#[component]
fn SheetView(app: App) -> impl IntoView {
    let node = NodeRef::<html::Dialog>::new();
    Effect::new(move |_| {
        if let (Some(d), Some(_)) = (node.get(), app.sheet.get()) {
            if !d.open() {
                let _ = d.show_modal();
            }
        }
    });
    let close = move || app.sheet.set(None);
    view! {
        <Show when=move || app.sheet.with(Option::is_some)>
            <dialog node_ref=node class:wide=move || matches!(app.sheet.get(), Some(Sheet::Pay(PayMode::Upi, _) | Sheet::Dish(..) | Sheet::Noted(..) | Sheet::Goods(_) | Sheet::KeptPhoto(_) | Sheet::PasteMenu | Sheet::Devices(_))) class:widest=move || matches!(app.sheet.get(), Some(Sheet::Check(..))) on:close=move |_| close()>
                {move || app.sheet.get().map(|s| match s {
                    Sheet::Pay(mode, order) => pay_sheet(app, mode, order).into_any(),
                    Sheet::Split(order) => bills::split_sheet(app, order).into_any(),
                    Sheet::Discount(order) => bills::discount_sheet(app, order).into_any(),
                    Sheet::Refund(bill) => bills::refund_sheet(app, bill).into_any(),
                    Sheet::Dish(dish, book) => menu::dish_sheet(app, dish, book).into_any(),
                    Sheet::PasteMenu => menu::paste_sheet(app).into_any(),
                    Sheet::Khata(order, people) => khata::khata_sheet(app, order, people).into_any(),
                    Sheet::Receive(c) => khata::receive_sheet(app, c).into_any(),
                    Sheet::Entries(c) => khata::entries_sheet(app, c).into_any(),
                    Sheet::MoveStock(i) => stock::move_sheet(app, i).into_any(),
                    Sheet::Ingredient(i, all, vendors) => stock::ingredient_sheet(app, i, all, vendors).into_any(),
                    Sheet::OpenShift => shift::open_sheet(app).into_any(),
                    Sheet::CloseShift(s) => shift::close_sheet(app, s).into_any(),
                    Sheet::Count(all) => stock::count_sheet(app, all).into_any(),
                    Sheet::Vendor(v) => buy::vendor_sheet(app, v).into_any(),
                    Sheet::Dues(v) => buy::dues_sheet(app, v).into_any(),
                    Sheet::Order(v) => buy::order_sheet(app, v).into_any(),
                    Sheet::Delivery(p) => buy::delivery_sheet(app, p).into_any(),
                    Sheet::Staff(s) => staff::staff_sheet(app, s).into_any(),
                    Sheet::Voice(s) => staff::voice_sheet(app, s).into_any(),
                    Sheet::Screens(open) => screens::sheet(app, open).into_any(),
                    Sheet::Scan(all) => stock::scan_sheet(app, all).into_any(),
                    Sheet::Expense => report::expense_sheet(app).into_any(),
                    Sheet::Printer(s, names) => printing::printer_sheet(app, s, names).into_any(),
                    Sheet::Import => import_sheet(app).into_any(),
                    Sheet::Guests(book) => guests::sheet(app, book).into_any(),
                    Sheet::Slips(slips) => slips_sheet(app, slips).into_any(),
                    Sheet::GetVoice => voice_sheet(app).into_any(),
                    Sheet::Devices(b) => devices::sheet(app, b).into_any(),
                    Sheet::Connect => devices::connect_sheet(app).into_any(),
                    Sheet::ThisDevice => devices::this_sheet(app).into_any(),
                    Sheet::Ai(has) => devices::ai_sheet(app, has).into_any(),
                    Sheet::Photo => photo::photo_sheet(app).into_any(),
                    Sheet::Check(b, shot, stock, vendors, said) => photo::check_sheet(app, b, shot, stock, vendors, said).into_any(),
                    Sheet::Noted(n, people) => said::noted_sheet(app, n, people).into_any(),
                    Sheet::Price(id, name, old, new) => said::price_sheet(app, id, name, old, new).into_any(),
                    Sheet::Goods(t) => said::goods_sheet(app, t).into_any(),
                    Sheet::KeptPhoto(t) => said::photo_sheet(app, t).into_any(),
                    Sheet::OwnerPin(has) => said::pin_sheet(app, has).into_any(),
                    Sheet::Settings(s) => settings_sheet(app, s).into_any(),
                })}
            </dialog>
        </Show>
    }
}

/// The error of an action started from a sheet, shown on the sheet because it covers the page.
fn sheet_error(app: App) -> impl IntoView {
    view! { <Show when=move || app.note.with(|n| n.1)><p role="alert" class="note bad">{move || app.note.get().0}</p></Show> }
}

fn load_qr(app: App, qr: RwSignal<Option<Option<Qr>>>, key: String, amount: Paise) {
    screens::show_customer(key.clone(), Some(amount));
    spawn_local(async move {
        match call::<Option<Qr>>("upi_qr", QrFor { key, amount }).await {
            Ok(q) => { qr.try_set(Some(q)); }
            Err(e) => app.note.set((e, true)),
        }
    });
}

fn show_qr(qr: RwSignal<Option<Option<Qr>>>) -> impl IntoView {
    move || qr.get().map(|q| match q {
        Some(q) => view! { <svg class="qr" role="img" aria-label="UPI payment QR" viewBox=format!("-2 -2 {0} {0}", q.size + 4)><path d=q.path fill="#000" /></svg> }.into_any(),
        None => view! { <p>"Add your UPI ID in Settings to show a QR here."</p> }.into_any(),
    })
}

fn pay_sheet(app: App, mode: PayMode, order: Order) -> impl IntoView {
    app.note.set(Default::default());
    let (key, total) = (order.key.clone(), order.totals.total);
    let qr = RwSignal::new(None::<Option<Qr>>);
    if mode == PayMode::Upi && total > 0 {
        load_qr(app, qr, key.clone(), total);
    }
    view! {
        <div class="paying" class:scan={mode == PayMode::Upi && total > 0}>
            {show_qr(qr)}
            <div class="stack">
            <h2>{format!("{} by {}", order.label, mode.label())}</h2>
            <p class="big">{rupees(total)}</p>
            <p>{match mode {
                PayMode::Cash => "Take the cash, then confirm.",
                PayMode::Upi => "Check that the money has reached your UPI app, then confirm.",
                PayMode::Card => "Check that the card machine says approved, then confirm.",
                PayMode::Khata => "", // has its own sheet
            }}</p>
            {sheet_error(app)}
            <div class="act">
                <button class="plain" on:click=move |_| app.sheet.set(None)>"Back"</button>
                <button autofocus disabled=move || app.busy.get() on:click=move |_| app.act("pay", Pay { key: key.clone(), parts: vec![(mode, total)], expected: total, who: None }, |_| ())>"Received"</button>
            </div>
            </div>
        </div>
    }
}

fn slips_sheet(app: App, slips: Vec<Slip>) -> impl IntoView {
    let again = slips.clone();
    let pairs = |rows: Vec<(String, String)>| rows.into_iter().map(|(a, b)| view! { <div class="row"><span>{a}</span><span>{b}</span></div> }).collect_view();
    view! {
        <div class="stack">
            <p class="noprint note" class:bad=move || app.note.with(|n| n.1)>{move || app.note.get().0}</p>
            {slips.into_iter().map(|s| view! {
                <section class="slip">
                    <h3>{s.title}</h3>
                    {s.head.into_iter().map(|h| view! { <div class="head">{h}</div> }).collect_view()}
                    <div class="rows">{pairs(s.rows)}</div>
                    <div class="sums">{pairs(s.sums)}</div>
                    {(!s.foot.is_empty()).then(|| view! { <div class="foot">{s.foot}</div> })}
                </section>
            }).collect_view()}
            <div class="act noprint">
                <button class="plain" on:click=move |_| printing::print(app, again.clone())>"Print"</button>
                <button autofocus on:click=move |_| app.sheet.set(None)>"Done"</button>
            </div>
        </div>
    }
}

fn voice_sheet(app: App) -> impl IntoView {
    app.note.set(Default::default());
    let progress = move || match app.voice.get() {
        Voice::Downloading(n, all) => Some((n, all.max(1))),
        _ => None,
    };
    view! {
        <div class="stack">
            <h2>"Speak your orders"</h2>
            <p>"Voice needs one download of 230 MB. After that it works without internet, and what is said stays on this computer."</p>
            <Show when=move || progress().is_some()>
                <progress aria-label="Download" max=move || progress().map(|p| p.1) prop:value=move || progress().map_or(0, |p| p.0) as f64></progress>
                <p class="note">{move || progress().map(|(n, all)| format!("{n} of {all} MB. You can keep billing meanwhile."))}</p>
            </Show>
            {sheet_error(app)}
            <div class="act">
                <button class="plain" on:click=move |_| app.sheet.set(None)>{move || if progress().is_some() { "Close" } else { "Not now" }}</button>
                <button autofocus disabled=move || progress().is_some() on:click=move |_| app.get_voice()>"Download"</button>
            </div>
        </div>
    }
}

fn field(label: &'static str, id: &'static str, v: RwSignal<String>) -> impl IntoView {
    view! { <label for=id>{label}<input id=id autocomplete="off" bind:value=v /></label> }
}

fn settings_sheet(app: App, s: Settings) -> impl IntoView {
    app.note.set(Default::default());
    let (old, for_printer) = (s.clone(), s.clone());
    let (name, address, gstin, upi) = (RwSignal::new(s.name), RwSignal::new(s.address), RwSignal::new(s.gstin), RwSignal::new(s.upi));
    let tables = RwSignal::new(s.tables.to_string());
    let inclusive = RwSignal::new(s.prices_include_gst);
    let keep_selling = RwSignal::new(s.sell_without_stock);
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let settings = Settings {
            name: name.get(), address: address.get(), gstin: gstin.get(), upi: upi.get(),
            tables: tables.get().trim().parse().unwrap_or(0), prices_include_gst: inclusive.get(),
            sell_without_stock: keep_selling.get(), ..old.clone()
        };
        app.act("save_settings", Save { settings }, |_| ());
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>"Settings"</h2>
            {field("Restaurant name", "s_name", name)}
            {field("Address on the bill", "s_address", address)}
            {field("GSTIN", "s_gstin", gstin)}
            {field("UPI ID", "s_upi", upi)}
            {field("Number of tables", "s_tables", tables)}
            <label class="check" for="s_incl"><input id="s_incl" type="checkbox" bind:checked=inclusive />"Menu prices already include GST"</label>
            <label class="check" for="s_keep"><input id="s_keep" type="checkbox" bind:checked=keep_selling />"Keep selling when stock runs out"</label>
            <button type="button" class="link" on:click=move |_| {
                let s = for_printer.clone();
                spawn_local(async move {
                    let names = call::<Vec<String>>("printers", Nothing {}).await.unwrap_or_default();
                    app.sheet.set(Some(Sheet::Printer(s, names)));
                });
            }>"Printer"</button>
            <button type="button" class="link" on:click=move |_| screens::ask(app)>"Second screens: Partner, kiosk, tokens, customer"</button>
            {if devices::role().is_none() {
                view! {
                    <button type="button" class="link" on:click=move |_| devices::ask(app)>"Other computers and phones"</button>
                    <button type="button" class="link" on:click=move |_| guests::ask(app)>"Table QR codes: customers order on their phones"</button>
                    <button type="button" class="link" on:click=move |_| devices::ask_ai(app)>"Online AI for bill photos"</button>
                    <button type="button" class="link" on:click=move |_| app.sheet.set(Some(Sheet::Import))>"Bring in data from the web app"</button>
                }.into_any()
            } else {
                view! { <button type="button" class="link" on:click=move |_| app.sheet.set(Some(Sheet::ThisDevice))>"This computer works through the billing computer"</button> }.into_any()
            }}
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button>"Save"</button></div>
        </form>
    }
}

fn import_sheet(app: App) -> impl IntoView {
    app.note.set(Default::default());
    let file = NodeRef::<html::Input>::new();
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let Some(f) = file.get().and_then(|i| i.files()).and_then(|f| f.get(0)) else {
            app.note.set(("Choose the backup file first".into(), true));
            return;
        };
        spawn_local(async move {
            match wasm_bindgen_futures::JsFuture::from(f.text()).await.ok().and_then(|t| t.as_string()) {
                Some(text) => app.act("import_web", Import { text }, |_| ()),
                None => app.note.set(("That file could not be read".into(), true)),
            }
        });
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>"Bring in data from the web app"</h2>
            <p>"In the web app open Settings and press Download backup. Then choose that file here."</p>
            <p>"The menu here is replaced. Recipes, stock, shop details and khata balances come along. Old bills stay in the web app."</p>
            <label for="i_file">"Backup file"<input id="i_file" type="file" accept=".json" node_ref=file /></label>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Bring in"</button></div>
        </form>
    }
}
