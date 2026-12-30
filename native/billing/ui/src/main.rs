//! The Marigold billing screen. It only shows state and sends actions: every rule is in bolpos-core.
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

async fn call<T: DeserializeOwned>(cmd: &str, args: impl Serialize) -> Result<T, String> {
    let args = args.serialize(&serde_wasm_bindgen::Serializer::json_compatible()).map_err(|e| e.to_string())?;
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
    mode: PayMode,
    expected: Paise,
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
    Slips(Vec<Slip>),
    Settings(Settings),
    /// Asks before the one-time download of the voice pack.
    GetVoice,
}

#[derive(Clone, Copy)]
struct App {
    state: RwSignal<State>,
    open: RwSignal<String>,
    note: RwSignal<(String, bool)>,
    sheet: RwSignal<Option<Sheet>>,
    busy: RwSignal<bool>,
    voice: RwSignal<Voice>,
}

impl App {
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
    fn mic(self, text: RwSignal<String>) {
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
                        // If the order is refused, what was heard stays in the box to be corrected.
                        Ok(said) => {
                            text.set(said.clone());
                            self.act("hear", Run { text: said, current: self.open.get_untracked() }, move |ok| if ok { text.set(String::new()) });
                        }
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
        spawn_local(async move {
            let ok = match call::<Outcome>(cmd, args).await {
                Ok(out) => {
                    self.state.set(out.state);
                    if let Some(k) = out.open {
                        self.open.set(k);
                    }
                    self.note.set((out.note, false));
                    if !out.slips.is_empty() {
                        self.sheet.set(Some(Sheet::Slips(out.slips)));
                    } else if matches!(self.sheet.get_untracked(), Some(Sheet::Settings(_))) {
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

    fn change(self, item: i64, by: i64) {
        self.act("change", Change { key: self.open.get_untracked(), item, by }, |_| ());
    }

    fn ask_pay(self, mode: PayMode) {
        match self.order() {
            Some(o) if !o.lines.is_empty() => self.sheet.set(Some(Sheet::Pay(mode, o))),
            _ => self.note.set(("Nothing to pay yet".into(), true)),
        }
    }
}

fn main() {
    console_error_panic_hook::set_once();
    // The webview's own right-click menu (Back, Reload) has no place on a till.
    std::mem::forget(window_event_listener(leptos::ev::contextmenu, |e| e.prevent_default()));
    leptos::mount::mount_to_body(Billing);
}

#[component]
fn Billing() -> impl IntoView {
    let app = App {
        state: RwSignal::new(State::default()),
        open: RwSignal::new("T1".into()),
        note: RwSignal::new(Default::default()),
        sheet: RwSignal::new(None),
        busy: RwSignal::new(false),
        voice: RwSignal::new(Voice::Missing),
    };
    app.watch_voice();
    spawn_local(async move {
        match call::<State>("state", Nothing {}).await {
            Ok(s) => app.state.set(s),
            Err(e) => app.note.set((e, true)),
        }
    });

    let cat = RwSignal::new(String::new()); // empty = all
    let cats = Memo::new(move |_| {
        let mut out = vec![String::new()];
        app.state.with(|s| s.menu.iter().for_each(|m| if !out.contains(&m.cat) { out.push(m.cat.clone()) }));
        out
    });
    let text = RwSignal::new(String::new());
    let run = move |e: SubmitEvent| {
        e.prevent_default();
        if !text.with(|t| t.trim().is_empty()) {
            // A refused order stays in the box to be corrected.
            app.act("run", Run { text: text.get(), current: app.open.get() }, move |ok| if ok { text.set(String::new()) });
        }
    };

    view! {
        <div class="app">
            <main>
                <header>
                    <h1>{move || app.state.with(|s| s.settings.name.clone())}</h1>
                    <form class="say" on:submit=run>
                        <input id="say" aria-label="Type an order" autocomplete="off" placeholder="Speak or type: table 4 two masala chai" bind:value=text />
                        <button>"Add"</button>
                        <button type="button" class="mic" class:live=move || app.voice.get() == Voice::Listening disabled=move || app.voice.get() == Voice::Thinking
                            aria-label=move || if app.voice.get() == Voice::Listening { "Stop listening" } else { "Speak an order" } on:click=move |_| app.mic(text)>
                            {move || match app.voice.get() {
                                Voice::Listening => view! { <span>"Listening…"</span> }.into_any(),
                                Voice::Thinking => view! { <span>"One moment…"</span> }.into_any(),
                                Voice::Downloading(n, all) if all > 0 => view! { <span>{n * 100 / all}"%"</span> }.into_any(),
                                _ => view! { <svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><rect x="9" y="3" width="6" height="11" rx="3" fill="currentColor"/><path d="M5 11a7 7 0 0 0 14 0M12 18v3"/></svg> }.into_any(),
                            }}
                        </button>
                    </form>
                    <button class="quiet" on:click=move |_| app.sheet.set(Some(Sheet::Settings(app.state.get().settings)))>"Settings"</button>
                </header>
                <div class="tables">
                    <For each=move || app.state.get().orders key=|o| (o.key.clone(), o.totals.total, o.unsent, o.lines.is_empty()) let:o>
                        {
                            let (key, pick) = (o.key.clone(), o.key.clone());
                            let used = !o.lines.is_empty() || o.unsent || key.starts_with('P');
                            let money = if used { rupees(o.totals.total) } else { "Free".into() };
                            view! {
                                <button class:busy=used class:on=move || app.open.with(|k| *k == key) on:click=move |_| { app.open.set(pick.clone()); app.note.set(Default::default()); }>
                                    <b>{o.label}</b>{money}
                                </button>
                            }
                        }
                    </For>
                    <button class="busy" on:click=move |_| app.act("new_takeaway", Nothing {}, |_| ())><b>"+ Takeaway"</b>"New number"</button>
                </div>
                <div class="cats">
                    <For each=move || cats.get() key=|c| c.clone() let:c>
                        {
                            let (name, pick) = (c.clone(), c.clone());
                            view! { <button class:on=move || cat.with(|x| *x == c) on:click=move |_| cat.set(pick.clone())>{if name.is_empty() { "All".into() } else { name }}</button> }
                        }
                    </For>
                </div>
                <div class="menu">
                    <For each=move || app.state.with(|s| s.menu.iter().filter(|m| cat.with(|c| c.is_empty() || *c == m.cat)).cloned().collect::<Vec<_>>()) key=|m| (m.id, m.price) let:m>
                        {
                            let qty = Memo::new(move |_| app.order().and_then(|o| o.lines.iter().find(|l| l.item == m.id).map(|l| l.qty)).unwrap_or(0));
                            let has = move || qty.get() > 0;
                            view! {
                                <button class:has=has on:click=move |_| app.change(m.id, 1)>
                                    <b>{m.name}</b>
                                    <span>{rupees(m.price)}<Show when=has><i>{qty}</i></Show></span>
                                </button>
                            }
                        }
                    </For>
                </div>
            </main>
            <Bill app />
        </div>
        <SheetView app />
    }
}

#[component]
fn Bill(app: App) -> impl IntoView {
    let order = Memo::new(move |_| app.order());
    let lines = move || order.get().map(|o| o.lines).unwrap_or_default();
    let totals = move || order.get().map(|o| o.totals).unwrap_or_default();
    let unsent = move || order.with(|o| o.as_ref().is_some_and(|o| o.unsent));
    let pay = move |mode: PayMode| view! { <button disabled=move || lines().is_empty() on:click=move |_| app.ask_pay(mode)>{mode.label()}</button> };
    view! {
        <aside>
            <div>
                <h2>{move || order.get().map(|o| o.label)}</h2>
                <p role="status" class="note" class:bad=move || app.note.with(|n| n.1)>{move || app.note.get().0}</p>
            </div>
            <div class="lines">
                <Show when=move || lines().is_empty()>
                    <p>{move || if unsent() { "Everything was cancelled. Send KOT to tell the kitchen." } else { "No items yet. Tap the menu, speak or type an order." }}</p>
                </Show>
                <For each=lines key=|l| (l.item, l.qty) let:l>
                    <div class="line">
                        <span>{l.name.clone()}</span>
                        <button aria-label=format!("One less {}", l.name) on:click=move |_| app.change(l.item, -1)>"−"</button>
                        <b>{l.qty}</b>
                        <button aria-label=format!("One more {}", l.name) on:click=move |_| app.change(l.item, 1)>"+"</button>
                        <span>{rupees(l.amount)}</span>
                    </div>
                </For>
            </div>
            <div>
                <p class="sum"><span>"Subtotal"</span><span>{move || rupees(totals().sub)}</span></p>
                <p class="sum"><span>"GST"</span><span>{move || rupees(totals().cgst + totals().sgst)}</span></p>
                <p class="sum"><span>"Round off"</span><span>{move || rupees(totals().round)}</span></p>
            </div>
            <p class="total"><span>"Total"</span><b>{move || rupees(totals().total)}</b></p>
            <div class="act"><button class="plain" disabled=move || !unsent() on:click=move |_| app.act("send_kot", Key { key: app.open.get() }, |_| ())>{move || if unsent() || lines().is_empty() { "Send KOT" } else { "KOT sent" }}</button></div>
            <div class="act">{pay(PayMode::Cash)}{pay(PayMode::Upi)}{pay(PayMode::Card)}</div>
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
            <dialog node_ref=node on:close=move |_| close()>
                {move || app.sheet.get().map(|s| match s {
                    Sheet::Pay(mode, order) => pay_sheet(app, mode, order).into_any(),
                    Sheet::Slips(slips) => slips_sheet(app, slips).into_any(),
                    Sheet::GetVoice => voice_sheet(app).into_any(),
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

fn pay_sheet(app: App, mode: PayMode, order: Order) -> impl IntoView {
    app.note.set(Default::default());
    let (key, total) = (order.key.clone(), order.totals.total);
    let qr = RwSignal::new(None::<Option<Qr>>);
    if mode == PayMode::Upi {
        let key = key.clone();
        spawn_local(async move {
            match call::<Option<Qr>>("upi_qr", Key { key }).await {
                Ok(q) => { qr.try_set(Some(q)); }
                Err(e) => app.note.set((e, true)),
            }
        });
    }
    view! {
        <div class="stack">
            <h2>{format!("{} by {}", order.label, mode.label())}</h2>
            <p class="big">{rupees(total)}</p>
            {move || qr.get().map(|q| match q {
                Some(q) => view! { <svg class="qr" role="img" aria-label="UPI payment QR" viewBox=format!("-2 -2 {0} {0}", q.size + 4)><path d=q.path fill="#000" /></svg> }.into_any(),
                None => view! { <p>"Add your UPI ID in Settings to show a QR here."</p> }.into_any(),
            })}
            <p>{match mode {
                PayMode::Cash => "Take the cash, then confirm.",
                PayMode::Upi => "Check that the money has reached your UPI app, then confirm.",
                PayMode::Card => "Check that the card machine says approved, then confirm.",
            }}</p>
            {sheet_error(app)}
            <div class="act">
                <button class="plain" on:click=move |_| app.sheet.set(None)>"Back"</button>
                <button autofocus disabled=move || app.busy.get() on:click=move |_| app.act("pay", Pay { key: key.clone(), mode, expected: total }, |_| ())>"Received"</button>
            </div>
        </div>
    }
}

fn slips_sheet(app: App, slips: Vec<Slip>) -> impl IntoView {
    let pairs = |rows: Vec<(String, String)>| rows.into_iter().map(|(a, b)| view! { <div class="row"><span>{a}</span><span>{b}</span></div> }).collect_view();
    view! {
        <div class="stack">
            <p class="noprint note">{move || app.note.get().0}</p>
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
                <button class="plain" on:click=move |_| { let _ = window().print(); }>"Print"</button>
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
            <p>"Voice needs one download of 200 MB. After that it works without internet, and what is said stays on this computer."</p>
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

fn settings_sheet(app: App, s: Settings) -> impl IntoView {
    app.note.set(Default::default());
    let (name, address, gstin, upi) = (RwSignal::new(s.name), RwSignal::new(s.address), RwSignal::new(s.gstin), RwSignal::new(s.upi));
    let tables = RwSignal::new(s.tables.to_string());
    let inclusive = RwSignal::new(s.prices_include_gst);
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let settings = Settings {
            name: name.get(), address: address.get(), gstin: gstin.get(), upi: upi.get(),
            tables: tables.get().trim().parse().unwrap_or(0), prices_include_gst: inclusive.get(),
        };
        app.act("save_settings", Save { settings }, |_| ());
    };
    let field = |label: &'static str, id: &'static str, v: RwSignal<String>| view! { <label for=id>{label}<input id=id autocomplete="off" bind:value=v /></label> };
    view! {
        <form class="stack" on:submit=save>
            <h2>"Settings"</h2>
            {field("Restaurant name", "s_name", name)}
            {field("Address on the bill", "s_address", address)}
            {field("GSTIN", "s_gstin", gstin)}
            {field("UPI ID", "s_upi", upi)}
            {field("Number of tables", "s_tables", tables)}
            <label class="check" for="s_incl"><input id="s_incl" type="checkbox" bind:checked=inclusive />"Menu prices already include GST"</label>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button>"Save"</button></div>
        </form>
    }
}
