//! Partner, the customer's side: say "Hey Partner" and an order, pay, get a token.
//! It opens in its own window, and later runs on its own device.
use super::*;
use std::collections::HashSet;

#[derive(Clone, PartialEq)]
enum Step {
    Home,
    /// Choosing dishes by touch.
    Menu,
    Order,
    /// Name and number, before the UPI QR.
    Details(PartnerOrder),
    Pay(PartnerOrder, Option<Qr>),
    Token(PartnerOrder),
}

#[derive(Serialize)]
struct HearArgs {
    text: String,
    called: bool,
    asked: Asked,
}
#[derive(Serialize)]
struct Items {
    items: Vec<(i64, i64)>,
}
#[derive(Serialize)]
struct OrderArgs {
    items: Vec<(i64, i64)>,
    cash: bool,
    after: Option<i64>,
}
#[derive(Serialize)]
struct WhoArgs {
    id: i64,
    name: String,
    phone: String,
}

#[derive(Serialize)]
struct SettleArgs {
    id: i64,
    keep: bool,
    staff: Option<i64>,
}
fn now() -> f64 {
    js_sys::Date::now()
}

#[derive(Clone, Copy)]
struct Partner {
    app: App,
    /// The kiosk: no microphone and no voice, only the menu.
    touch: bool,
    /// Orders from this screen whose token was not shown yet.
    mine: RwSignal<HashSet<i64>>,
    step: RwSignal<Step>,
    cart: RwSignal<Vec<(i64, i64)>>,
    price: RwSignal<Order>,
    heard: RwSignal<String>,
    problem: RwSignal<String>,
    orders: RwSignal<Vec<PartnerOrder>>,
    english: RwSignal<bool>,
    /// Until when an order is taken without "Hey Partner".
    called: RwSignal<f64>,
    speaking: RwSignal<bool>,
    touched: RwSignal<f64>,
    /// The order that the next one is added to.
    after: RwSignal<Option<i64>>,
}

/// How long an order is taken after "Hey Partner" or the button. It has to cover the speaking too.
const CALLED: f64 = 15000.0;

impl Partner {
    fn t(self, hindi: &'static str, english: &'static str) -> &'static str {
        if self.english.get() { english } else { hindi }
    }

    fn go(self, step: Step) {
        self.problem.set(String::new());
        self.touched.set(now());
        self.step.set(step);
    }

    fn home(self) {
        self.cart.set(vec![]);
        self.after.set(None);
        self.heard.set(String::new());
        self.called.set(0.0);
        self.go(Step::Home);
    }

    /// Says it aloud if this computer has a voice for the language, and does not listen to itself meanwhile.
    fn say(self, hindi: String, english: String) {
        if self.touch {
            return;
        }
        let en = self.english.get_untracked();
        // Some webviews on Linux cannot speak at all.
        let Some(synth) = window().speech_synthesis().ok().filter(|s| s.is_object()) else { return };
        let lang = if en { "en" } else { "hi" };
        let voices = synth.get_voices();
        let Some(voice) = voices.iter().filter_map(|v| v.dyn_into::<web_sys::SpeechSynthesisVoice>().ok()).find(|v| v.lang().to_lowercase().starts_with(lang)) else { return };
        let Ok(words) = web_sys::SpeechSynthesisUtterance::new_with_text(&if en { english } else { hindi }) else { return };
        words.set_voice(Some(&voice));
        words.set_lang(&voice.lang());
        self.speaking.set(true);
        spawn_local(async move {
            let _ = call::<()>("listen_stop", Nothing {}).await;
            synth.cancel();
            synth.speak(&words);
            pause(300).await;
            for _ in 0..80 {
                if !synth.speaking() {
                    break;
                }
                pause(150).await;
            }
            if self.called.get_untracked() > 0.0 {
                self.called.set(now() + CALLED);
            }
            self.speaking.set(false);
        });
    }

    fn ask(self) {
        self.touched.set(now());
        self.called.set(now() + CALLED);
        self.problem.set(String::new());
    }

    async fn hear(self, text: String) {
        let asked = self.step.with_untracked(|s| match s {
            Step::Order => Asked::CashOrUpi,
            _ => Asked::Nothing,
        });
        let called = now() < self.called.get_untracked();
        let Ok(what) = call::<Heard>("partner_hear", HearArgs { text: text.clone(), called, asked }).await else { return };
        if what == Heard::NotMe {
            return;
        }
        self.touched.set(now());
        self.heard.set(text.replace("एे", "ए"));
        self.called.set(0.0);
        self.problem.set(String::new());
        match what {
            Heard::NotMe => {}
            Heard::Hello => {
                self.ask();
                self.say("जी, बोलिए".into(), "Yes, tell me".into());
            }
            Heard::Cash => self.place(true),
            Heard::Upi => self.place(false),
            Heard::Cancel => self.home(),
            Heard::Unclear => {
                self.ask();
                self.problem.set(self.t("माफ़ कीजिए, समझ नहीं आया। फिर से बोलिए।", "Sorry, I did not get that. Please say it again.").into());
                self.say("माफ़ कीजिए, फिर से बोलिए".into(), "Sorry, please say it again".into());
            }
            Heard::Order { items, out, .. } => {
                // More from the customer whose order is on the screen, as an order of its own.
                match self.step.get_untracked() {
                    Step::Pay(o, _) | Step::Token(o) => {
                        self.cart.set(vec![]);
                        self.after.set(Some(o.id));
                    }
                    Step::Home => self.cart.set(vec![]),
                    _ => {}
                }
                self.cart.update(|c| {
                    for (id, n) in items {
                        match c.iter_mut().find(|x| x.0 == id) {
                            Some(x) => x.1 = (x.1 + n).min(99),
                            None => c.push((id, n.min(99))),
                        }
                    }
                });
                if !self.cart.with_untracked(|c| c.is_empty()) {
                    self.go(Step::Order);
                }
                if !out.is_empty() {
                    let names = out.join(", ");
                    self.problem.set(if self.english.get_untracked() { format!("Not available now: {names}") } else { format!("अभी नहीं है: {names}") });
                    self.say(format!("{names} अभी नहीं है"), format!("{names} is not available now"));
                } else {
                    self.say("ठीक है। कैश देंगे या यू पी आई?".into(), "All right. Cash or UPI?".into());
                }
            }
        }
    }

    /// The order is right: save it and print the slip.
    fn place(self, cash: bool) {
        let items = self.cart.get_untracked();
        if items.is_empty() || self.app.busy.get_untracked() {
            return;
        }
        self.app.busy.set(true);
        spawn_local(async move {
            match call::<Outcome>("partner_order", OrderArgs { items, cash, after: self.after.get_untracked() }).await {
                Ok(out) => {
                    self.app.state.set(out.state);
                    if self.app.state.with_untracked(|s| !s.settings.printer.is_empty()) {
                        printing::print(self.app, out.slips);
                    }
                    self.refresh().await;
                    let id = out.open.and_then(|i| i.parse::<i64>().ok());
                    if let Some(o) = self.orders.get_untracked().into_iter().find(|o| Some(o.id) == id) {
                        self.mine.update(|m| { m.insert(o.id); });
                        self.cart.set(vec![]);
                        if cash {
                            let amount = rupees(o.total);
                            self.say(format!("काउंटर पर {amount} दीजिए"), format!("Please pay {amount} at the counter"));
                            self.go(Step::Pay(o, None));
                        } else {
                            self.go(Step::Details(o));
                        }
                    }
                }
                Err(e) => self.problem.set(e),
            }
            self.app.busy.set(false);
        });
    }

    fn cancel(self, id: i64) {
        spawn_local(async move {
            let _ = call::<Outcome>("partner_cancel", Id { id }).await;
        });
        self.home();
    }

    async fn refresh(self) {
        if let Ok(all) = call::<Vec<PartnerOrder>>("partner_orders", Nothing {}).await {
            if self.orders.with_untracked(|old| *old != all) {
                self.orders.set(all);
            }
        }
    }
}

#[component]
pub fn PartnerScreen(touch: bool) -> impl IntoView {
    let app = App::new();
    let p = Partner {
        app,
        touch,
        mine: RwSignal::new(HashSet::new()),
        step: RwSignal::new(Step::Home),
        cart: RwSignal::new(vec![]),
        price: RwSignal::new(Order::default()),
        heard: RwSignal::new(String::new()),
        problem: RwSignal::new(String::new()),
        orders: RwSignal::new(vec![]),
        english: RwSignal::new(false),
        called: RwSignal::new(0.0),
        speaking: RwSignal::new(false),
        touched: RwSignal::new(now()),
        after: RwSignal::new(None),
    };
    Effect::new(move |_| {
        let items = p.cart.get();
        spawn_local(async move {
            if let Ok(o) = call::<Order>("partner_price", Items { items: items.clone() }).await {
                if p.cart.with_untracked(|c| *c == items) {
                    p.price.set(o);
                }
            }
        });
    });
    // Always listening, on this computer only. Without "Hey Partner" the words are dropped.
    spawn_local(async move {
        if touch {
            return;
        }
        loop {
            if app.voice.get_untracked() == Voice::Missing || p.speaking.get_untracked() || matches!(p.step.get_untracked(), Step::Details(_)) {
                pause(300).await;
                continue;
            }
            match call::<Option<String>>("overhear", Nothing {}).await {
                Ok(said) => {
                    if app.note.with_untracked(|n| n.1) {
                        app.note.set(Default::default()); // the microphone is back
                    }
                    match said {
                        Some(text) => p.hear(text).await,
                        None => pause(50).await,
                    }
                }
                Err(e) => {
                    app.note.set((e, true));
                    pause(1500).await;
                }
            }
        }
    });
    // Payments marked at the counter, and going back to the start when the customer has left.
    spawn_local(async move {
        p.refresh().await;
        loop {
            pause(1500).await;
            if let Ok(s) = call::<State>("state", Nothing {}).await {
                if app.state.with_untracked(|old| *old != s) {
                    app.state.set(s);
                }
            }
            p.refresh().await;
            let all = p.orders.get_untracked();
            let step = p.step.get_untracked();
            for o in all.iter().filter(|o| o.paid) {
                // Someone may be ordering just then: their screen is left alone, and the token comes after it.
                let free = matches!(&step, Step::Home | Step::Token(_)) || matches!(&step, Step::Pay(x, _) if x.id == o.id);
                if free && p.mine.try_update(|m| m.remove(&o.id)).unwrap_or(false) {
                    p.say(format!("पेमेंट मिल गया। आपका टोकन {} है", o.key), format!("Payment received. Your token is {}", o.key));
                    p.go(Step::Token(o.clone()));
                }
            }
            if matches!(&step, Step::Pay(x, _) | Step::Details(x) if !all.iter().any(|o| o.id == x.id)) {
                p.home(); // cancelled at the counter
            }
            // Nobody spoke: the button says so again, and can be pressed again.
            if !p.speaking.get_untracked() && (1.0..now()).contains(&p.called.get_untracked()) {
                p.called.set(0.0);
            }
            let quiet = (now() - p.touched.get_untracked()) / 1000.0;
            match p.step.get_untracked() {
                Step::Order | Step::Menu if quiet > 75.0 => p.home(),
                Step::Details(o) if quiet > 120.0 => p.cancel(o.id),
                Step::Pay(_, None) if quiet > 40.0 => p.home(),
                Step::Pay(_, Some(_)) if quiet > 240.0 => p.home(),
                Step::Token(_) if quiet > 25.0 => p.home(),
                _ => {}
            }
        }
    });

    let kind = Memo::new(move |_| p.step.with(|s| (*s == Step::Menu, matches!(s, Step::Details(_)))));
    // Dark from "Hey Partner" or the button until the order is heard, or the time is over.
    let dark = Memo::new(move |_| !touch && p.called.get() > 0.0 && !kind.get().1);
    // Blur is slow on small Linux computers such as a Raspberry Pi, and the glass reads well without it.
    let plain = window().navigator().platform().is_ok_and(|n| n.starts_with("Linux"));
    view! {
        <div class="glass" class:dark=dark class:plain=plain on:pointerdown=move |_| p.touched.set(now())>
            <Paper night=false /><Paper night=true />
            <header><b>{move || app.state.with(|s| s.settings.name.clone())}</b>
                <button on:click=move |_| p.english.update(|e| *e = !*e)>{move || if p.english.get() { "हिन्दी" } else { "English" }}</button></header>
            <main>
                {move || if dark.get() { listening_view(p).into_any() } else {
                    match p.step.get() {
                        Step::Home => home_view(p).into_any(),
                        Step::Menu => menu_view(p).into_any(),
                        Step::Order => order_view(p).into_any(),
                        Step::Details(o) => details_view(p, o).into_any(),
                        Step::Pay(o, qr) => pay_view(p, o, qr).into_any(),
                        Step::Token(o) => token_view(p, o).into_any(),
                    }
                }}
                <Show when=move || p.problem.with(|e| !e.is_empty())><p class="bad" role="alert">{move || p.problem.get()}</p></Show>
            </main>
            // The menu and the keyboard need the room.
            <Show when=move || dark.get() || kind.get() == (false, false)><Tokens p /></Show>
        </div>
    }
}

/// The wallpaper, by day and by night.
#[component]
pub fn Paper(night: bool) -> impl IntoView {
    let c = if night { ["#2a1436", "#45183f", "#6d2145", "#a2353f", "#d9622f", "#d9622f"] } else { ["#ffe9b8", "#ffd877", "#ffc12e", "#ffa62b", "#ff8552", "#ff8552"] };
    let id = move |n: usize| format!("{}{n}", if night { "n" } else { "d" });
    let waves = ["M0 0H1280V800H0Z", "M0 250C260 90 480 400 760 260S1130 60 1280 170V800H0Z", "M0 420C240 300 420 560 700 440S1080 230 1280 350V800H0Z", "M0 590C300 470 520 720 820 580S1160 440 1280 500V800H0Z", "M0 730C260 640 560 820 860 710S1180 630 1280 660V800H0Z"];
    view! {
        <svg class="paper" class:night=night aria-hidden="true" viewBox="0 0 1280 800" preserveAspectRatio="none">
            <defs>{(0..5).map(|n| view! { <linearGradient id=id(n) x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color=c[n] /><stop offset="1" stop-color=c[n + 1] /></linearGradient> }).collect_view()}</defs>
            {waves.into_iter().enumerate().map(|(n, d)| view! { <path d=d fill=format!("url(#{})", id(n)) /> }).collect_view()}
        </svg>
    }
}

pub const MIC: &str = "M12 2.500a3 3 0 0 1 3 3V11a3 3 0 0 1-6 0V5.500a3 3 0 0 1 3-3ZM5.500 11.500a6.500 6.500 0 0 0 13 0M12 18v3.500";
pub const TICK: &str = "M5 12.500l4.500 4.500L19 7.500";
pub const POT: &str = "M4 10h16v6a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4zM2 10h20M9 6.500c0-1.500 1-1.500 1-3M14 6.500c0-1.500 1-1.500 1-3";
const NOTE: &str = "M5 6h14a2.500 2.500 0 0 1 2.500 2.500v7A2.500 2.500 0 0 1 19 18H5a2.500 2.500 0 0 1-2.500-2.500v-7A2.500 2.500 0 0 1 5 6ZM14.600 12a2.600 2.600 0 1 1-5.200 0a2.600 2.600 0 1 1 5.200 0";
const CODE: &str = "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h2.500v2.500M20 14v6h-6";

pub fn icon(d: &'static str) -> impl IntoView {
    view! { <svg class="icon" aria-hidden="true" viewBox="0 0 24 24"><path d=d /></svg> }
}

/// The bars that move while the microphone is open.
fn bars(heights: &'static [u8]) -> impl IntoView {
    view! { <div class="bars" aria-hidden="true">{heights.iter().map(|h| view! { <i style:height=format!("{h}%")></i> }).collect_view()}</div> }
}

/// Which orders can be collected, and which are still being made.
#[component]
fn Tokens(p: Partner) -> impl IntoView {
    const MOST: usize = 4;
    let of = move |ready: bool| Memo::new(move |_| p.orders.with(|all| all.iter().filter(|o| o.paid && o.ready == ready).map(|o| (o.id, o.key.clone())).collect::<Vec<_>>()));
    let (ready, making) = (of(true), of(false));
    let mine = Memo::new(move |_| p.step.with(|s| if let Step::Token(o) = s { o.id } else { 0 }));
    let chips = move |list: Memo<Vec<(i64, String)>>| {
        let (all, mine) = (list.get(), mine.get());
        let more = all.len().saturating_sub(MOST);
        // The newest ones, and always the customer's own.
        let shown = all.iter().enumerate().filter(|(n, o)| *n >= more || o.0 == mine).map(|(_, o)| view! { <b class:own=o.0 == mine>{o.1.clone()}</b> }).collect_view();
        view! { {shown}{(more > 0).then(|| view! { <span>{format!("+{more}")}</span> })} }
    };
    view! {
        <footer class:many=move || 4 < ready.with(Vec::len) + making.with(Vec::len) class:empty=move || ready.with(|r| r.is_empty()) && making.with(|m| m.is_empty())>
            <Show when=move || ready.with(|r| !r.is_empty())><div class="done">{icon(TICK)}<span>{move || p.t("तैयार टोकन, ले लीजिए", "Tokens ready to collect")}</span>{move || chips(ready)}</div></Show>
            <Show when=move || making.with(|m| !m.is_empty())><div>{icon(POT)}<span>{move || p.t("अभी बन रहे टोकन", "Tokens still cooking")}</span>{move || chips(making)}</div></Show>
        </footer>
    }
}

/// The whole screen while Partner listens.
fn listening_view(p: Partner) -> impl IntoView {
    view! {
        <div class="ear">
            <div class="ring">{bars(&[39, 75, 100, 62, 86, 45])}</div>
            <h1>{move || if p.speaking.get() { p.t("जी!", "Yes!") } else { p.t("सुन रहा हूँ", "I’m listening") }}</h1>
            <p>{p.t("अब बोलिए, जैसे “दो मसाला चाय”", "Speak now, such as “two masala chai”")}</p>
            // Made anew whenever the time starts again.
            <div class="time" aria-hidden="true">{move || { p.called.track(); (!p.speaking.get()).then(|| view! { <i style:animation-duration=format!("{CALLED}ms")></i> }) }}</div>
            <button class="over" on:click=move |_| p.called.set(0.0)>{p.t("रहने दीजिए", "Not now")}</button>
        </div>
    }
}

/// Dishes to touch, with what is chosen so far at the bottom.
fn menu_view(p: Partner) -> impl IntoView {
    let app = p.app;
    let cat = RwSignal::new(String::new());
    let cats = Memo::new(move |_| {
        let mut out = vec![String::new()];
        app.state.with(|s| s.menu.iter().filter(|m| !m.off).for_each(|m| if !out.contains(&m.cat) { out.push(m.cat.clone()) }));
        out
    });
    let plates = move || p.cart.with(|c| c.iter().map(|x| x.1).sum::<i64>());
    view! {
        <div class="choose">
            <div class="cats">
                <For each=move || cats.get() key=|c| c.clone() let:c>
                    {
                        let (name, pick) = (c.clone(), c.clone());
                        view! { <button class:on=move || cat.with(|x| *x == c) on:click=move |_| cat.set(pick.clone())>{move || if name.is_empty() { p.t("सब", "All").to_owned() } else { name.clone() }}</button> }
                    }
                </For>
            </div>
            <div class="menu">
                <For each=move || app.state.with(|s| s.menu.iter().filter(|m| !m.off && cat.with(|c| c.is_empty() || *c == m.cat)).cloned().collect::<Vec<_>>()) key=|m| (m.id, m.price, m.name.clone(), m.out) let:m>
                    {
                        let id = m.id;
                        let qty = Memo::new(move |_| p.cart.with(|c| c.iter().find(|x| x.0 == id).map_or(0, |x| x.1)));
                        let has = move || qty.get() > 0;
                        view! {
                            <button class:has=has class:out=m.out disabled=m.out on:click=move |_| p.cart.update(|c| match c.iter_mut().find(|x| x.0 == id) {
                                Some(x) => x.1 = (x.1 + 1).min(99),
                                None => c.push((id, 1)),
                            })>
                                <b>{m.name}</b>
                                <span>{move || if m.out { p.t("अभी नहीं है", "Not available").to_owned() } else { rupees(m.price) }}<Show when=has><i>{qty}</i></Show></span>
                            </button>
                        }
                    }
                </For>
            </div>
            <div class="chosen">
                <button class="plain" on:click=move |_| p.home()>{move || p.t("रद्द कीजिए", "Cancel")}</button>
                <b>{move || rupees(p.price.get().totals.total)}</b>
                <button disabled=move || plates() == 0 on:click=move |_| p.go(Step::Order)>{move || format!("{} ({})", p.t("आगे", "Next"), plates())}</button>
            </div>
        </div>
    }
}

fn home_view(p: Partner) -> impl IntoView {
    let app = p.app;
    let start = move |_| {
        p.cart.set(vec![]);
        p.go(Step::Menu);
    };
    if p.touch {
        return view! {
            <div class="card">
                <h1>{p.t("यहाँ ऑर्डर दीजिए", "Order here")}</h1>
                <p>{p.t("मेन्यू से चुनिए, पेमेंट कीजिए और टोकन लीजिए।", "Choose from the menu, pay and take your token.")}</p>
                <button class="start" on:click=start>{p.t("शुरू कीजिए", "Start")}</button>
            </div>
        }.into_any();
    }
    // Only what is shown, so that the button is not made anew while the mouse is pressed on it.
    let voice = Memo::new(move |_| match app.voice.get() {
        v @ (Voice::Missing | Voice::Downloading(..)) => v,
        _ => Voice::Ready,
    });
    view! {
        <div class="card">
            <div class="mic">{icon(MIC)}</div>
            <h1>{p.t("बोलिए “Hey Partner”", "Say “Hey Partner”")}</h1>
            <p>{p.t("फिर अपना ऑर्डर बताइए, जैसे", "Then tell me your order, such as")}<br/>{p.t("“एक कोल्ड ड्रिंक चाहिए”", "“one cold drink please”")}</p>
            {move || match voice.get() {
                Voice::Missing => view! { <p class="small">"Staff: Partner needs the voice pack once, 230 MB from the internet. After that it works offline."</p> }.into_any(),
                Voice::Downloading(n, all) => view! { <p class="small">{format!("Downloading the voice pack: {n} of {all} MB")}</p><progress value=n.to_string() max=all.max(1).to_string()></progress> }.into_any(),
                _ => ().into_any(),
            }}
            <div class="row">
                {move || match voice.get() {
                    Voice::Missing => view! { <button on:click=move |_| app.get_voice()>"Download the voice pack"</button> }.into_any(),
                    Voice::Downloading(..) => ().into_any(),
                    _ => view! { <button on:click=move |_| p.ask()>{p.t("छूकर बोलिए", "Tap to speak")}</button> }.into_any(),
                }}
                <button class="soft" on:click=start>{p.t("मेन्यू से चुनिए", "Choose from the menu")}</button>
            </div>
            <Show when=move || app.note.with(|n| n.1)><p class="small">{move || app.note.get().0}</p></Show>
        </div>
    }.into_any()
}

fn order_view(p: Partner) -> impl IntoView {
    let by = move |item: i64, by: i64| {
        p.cart.update(|c| {
            c.iter_mut().filter(|x| x.0 == item).for_each(|x| x.1 = (x.1 + by).min(99));
            c.retain(|x| x.1 > 0);
        });
        if p.cart.with_untracked(|c| c.is_empty()) {
            p.home();
        }
    };
    let upi = Memo::new(move |_| p.app.state.with(|s| !s.settings.upi.is_empty()));
    let open = Memo::new(move |_| !p.touch && !p.speaking.get() && !matches!(p.app.voice.get(), Voice::Missing | Voice::Downloading(..)) && !p.app.note.with(|n| n.1));
    view! {
        <div class="card order">
            <div>
                <Show when=move || p.heard.with(|h| !h.is_empty())><p class="heard">{move || format!("{} “{}”", p.t("आपने कहा", "You said"), p.heard.get())}</p></Show>
                <h1>{p.t("क्या यह सही है?", "Is this right?")}</h1>
            </div>
            // A dish keeps its row when its number changes, so quick clicks on + and − all count.
            <div class="cart"><For each=move || p.price.get().lines key=|l| l.item let:l>{
                let id = l.item;
                let line = Memo::new(move |_| p.price.with(|o| o.lines.iter().find(|x| x.item == id).map_or((0, 0), |x| (x.qty, x.amount))));
                view! {
                    <div><span>{l.name.clone()}</span>
                        <button aria-label=format!("Less {}", l.name) on:click=move |_| by(id, -1)>"−"</button><b>{move || line.get().0}</b><button aria-label=format!("More {}", l.name) on:click=move |_| by(id, 1)>"+"</button>
                        <span class="amount">{move || rupees(line.get().1)}</span></div>
                }
            }</For></div>
            <p class="sum"><span>{p.t("कुल (GST के साथ)", "Total with GST")}</span><b>{move || rupees(p.price.get().totals.total)}</b></p>
            <Show when=move || open.get()><div class="hears">{bars(&[47, 88, 65, 100, 53])}<span>{move || if upi.get() { p.t("सुन रहा हूँ। “कैश” या “यू पी आई” बोलिए, या नीचे दबाइए।", "Listening. Say “Cash” or “UPI”, or tap below.") } else { p.t("सुन रहा हूँ। “कैश” बोलिए, या नीचे दबाइए।", "Listening. Say “Cash”, or tap below.") }}</span></div></Show>
            <div class="row">
                <button class="wide" disabled=move || p.app.busy.get() on:click=move |_| p.place(true)>{icon(NOTE)}{p.t("कैश", "Cash")}</button>
                <Show when=move || upi.get()><button class="wide" disabled=move || p.app.busy.get() on:click=move |_| p.place(false)>{icon(CODE)}"UPI"</button></Show>
                <button class="soft" on:click=move |_| if p.touch { p.go(Step::Menu) } else { p.ask() }>{p.t("और जोड़िए", "Add more")}</button>
                <button class="soft" on:click=move |_| p.home()>{p.t("रद्द कीजिए", "Cancel")}</button>
            </div>
        </div>
    }
}

fn details_view(p: Partner, o: PartnerOrder) -> impl IntoView {
    let (name, phone, on_phone) = (RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(false));
    let id = o.id;
    let press = move |key: &str| {
        let v = if on_phone.get_untracked() { phone } else { name };
        v.update(|t| match key {
            "⌫" => { t.pop(); }
            k if t.chars().count() < 40 => {
                let start = t.is_empty() || t.ends_with(' ');
                t.push_str(&if start { k.to_uppercase() } else { k.to_lowercase() });
            }
            _ => {}
        });
    };
    let next = StoredValue::new(o);
    let send = move || {
        spawn_local(async move {
            match call::<Option<Qr>>("partner_customer", WhoArgs { id, name: name.get_untracked(), phone: phone.get_untracked() }).await {
                Ok(Some(qr)) => {
                    p.say("क्यू आर स्कैन करके पेमेंट कीजिए".into(), "Please scan the QR to pay".into());
                    p.go(Step::Pay(next.get_value(), Some(qr)));
                }
                Ok(None) => p.problem.set("UPI is not set up here. Please pay at the counter".into()),
                Err(e) => {
                    let word = match e.as_str() {
                        "Please enter your name" => p.t("अपना नाम लिखिए", "Please enter your name").to_owned(),
                        "Please enter a 10 digit mobile number" => p.t("10 अंकों का मोबाइल नंबर लिखिए", "Please enter a 10 digit mobile number").to_owned(),
                        _ => e,
                    };
                    p.problem.set(word);
                }
            }
        });
    };
    view! {
        <div class="card who">
        <h1>{p.t("आपका नाम और नंबर", "Your name and number")}</h1>
        <div class="row">
            <input aria-label="Name" class:on=move || !on_phone.get() placeholder=p.t("नाम", "Name") autocomplete="off" bind:value=name on:focus=move |_| on_phone.set(false) />
            <input aria-label="Mobile number" class:on=on_phone placeholder=p.t("मोबाइल नंबर", "Mobile number") inputmode="numeric" autocomplete="off" maxlength="14" bind:value=phone on:focus=move |_| on_phone.set(true) />
        </div>
        <div class="keys">{move || {
            let rows: &[&str] = if on_phone.get() { &["1 2 3 4 5", "6 7 8 9 0 ⌫"] } else { &["Q W E R T Y U I O P", "A S D F G H J K L", "Z X C V B N M ⌫"] };
            rows.iter().map(|r| view! { <div>{r.split(' ').map(|k| view! { <button class="soft" on:click=move |_| press(k)>{k}</button> }).collect_view()}</div> }).collect_view()
        }}
            <Show when=move || !on_phone.get()><div><button class="soft space" on:click=move |_| press(" ")>{p.t("खाली जगह", "Space")}</button></div></Show>
        </div>
        <div class="row">
            <button class="soft" on:click=move |_| p.cancel(id)>{p.t("रद्द कीजिए", "Cancel")}</button>
            <button class="wide" on:click=move |_| if !on_phone.get_untracked() && phone.with_untracked(|t| t.is_empty()) { on_phone.set(true) } else { send() }>{p.t("आगे", "Next")}</button>
        </div>
        </div>
    }
}

fn pay_view(p: Partner, o: PartnerOrder, qr: Option<Qr>) -> impl IntoView {
    let id = o.id;
    let cash = qr.is_none();
    view! {
        <div class="card pay" class:scan=!cash>
            {match qr {
                Some(q) => view! { <svg class="qr" role="img" aria-label="UPI payment QR" viewBox=format!("-2 -2 {0} {0}", q.size + 4)><path d=q.path fill="#000" /></svg> }.into_any(),
                None => view! { <div class="mic">{icon(NOTE)}</div> }.into_any(),
            }}
            <div class="side">
                <p>{p.t("ऑर्डर", "Order")}" "{o.key.clone()}</p>
                <h1 class="money">{rupees(o.total)}</h1>
                <h2>{if cash { p.t("काउंटर पर कैश दीजिए", "Please pay cash at the counter") } else { p.t("QR स्कैन करके पेमेंट कीजिए", "Scan the QR to pay") }}</h2>
                <p>{p.t("पेमेंट मिलते ही टोकन यहाँ आएगा।", "Your token comes here after payment.")}</p>
                <div class="row">
                    <button class="soft" on:click=move |_| p.cancel(id)>{p.t("रद्द कीजिए", "Cancel")}</button>
                    <button class="soft" on:click=move |_| p.home()>{p.t("नया ऑर्डर", "New order")}</button>
                </div>
            </div>
        </div>
    }
}

fn token_view(p: Partner, o: PartnerOrder) -> impl IntoView {
    let (id, key) = (o.id, o.key.clone());
    let ready = Memo::new(move |_| p.orders.with(|all| all.iter().any(|x| x.id == id && x.ready)));
    view! {
        <div class="card">
            <p class="paid-up">{icon(TICK)}{p.t("पेमेंट मिल गया", "Payment received")}</p>
            <h2>{p.t("आपका टोकन", "Your token")}</h2>
            <h1 class="token">{o.key}</h1>
            <p>{move || match (ready.get(), p.english.get()) {
                (true, false) => "आपका खाना तैयार है। सर्विंग काउंटर से ले लीजिए।".to_owned(),
                (true, true) => "Your food is ready. Collect it at the serving counter.".to_owned(),
                (false, false) => format!("आपका खाना बन रहा है। {key} “तैयार” में आए तो सर्विंग काउंटर से ले लीजिए।"),
                (false, true) => format!("Your food is cooking. Collect it at the serving counter when {key} moves to “ready”."),
            }}</p>
            <div class="row"><button class="soft" on:click=move |_| { p.home(); p.after.set(Some(id)); if p.touch { p.go(Step::Menu) } else { p.ask() } }>{p.t("कुछ और चाहिए", "Order something more")}</button></div>
        </div>
    }
}

/// At the counter: expenses told to Partner before 0.11.0 that nobody has settled yet.
pub fn told(app: App) -> impl IntoView {
    let all = RwSignal::new(Vec::<Told>::new());
    let people = RwSignal::new(Vec::<Staff>::new());
    spawn_local(async move {
        loop {
            let now = call::<Vec<Told>>("told", Nothing {}).await;
            if all.is_disposed() {
                break; // signed out
            }
            if let Ok(now) = now {
                if all.with_untracked(|old| *old != now) {
                    people.try_set(call::<StaffBook>("staff", Nothing {}).await.unwrap_or_default().staff);
                    all.try_set(now);
                }
            }
            pause(2000).await;
        }
    });
    view! {
        <Show when=move || all.with(|a| !a.is_empty())>
            <div class="list from-partner">
                <For each=move || all.get().into_iter().take(4) key=|t| format!("{t:?}") let:t>
                    {
                        let id = t.id;
                        let known = people.with_untracked(|p| p.iter().find(|s| s.name == t.who).map(|s| s.id));
                        let who = RwSignal::new(known.unwrap_or(0).to_string());
                        let settle = move |keep: bool| {
                            let staff = who.get_untracked().parse().ok().filter(|s| *s > 0);
                            app.act("settle_told", SettleArgs { id, keep, staff }, move |ok| if ok { all.update(|a| a.retain(|t| t.id != id)) });
                        };
                        view! {
                            <div class="entry">
                                <div><b>{format!("Expense told to Partner: {}", t.what)}</b><small>{format!("{}, “{}”", t.time, t.text)}</small></div>
                                <span class="money">{rs(t.amount)}</span>
                                <Show when=move || people.with(|p| !p.is_empty())>
                                    <select aria-label="Who spent it" bind:value=who>
                                        <option value="0">"Who spent it?"</option>
                                        {move || people.get().into_iter().map(|s| view! { <option value=s.id.to_string()>{s.name}</option> }).collect_view()}
                                    </select>
                                </Show>
                                <button on:click=move |_| settle(false)>"Not right"</button>
                                <button class="paid" disabled=move || app.busy.get() on:click=move |_| settle(true)>"Save"</button>
                            </div>
                        }
                    }
                </For>
            </div>
        </Show>
    }
}

/// At the counter: orders from Partner that are not paid yet.
pub fn waiting(app: App) -> impl IntoView {
    let all = RwSignal::new(Vec::<PartnerOrder>::new());
    spawn_local(async move {
        loop {
            let now = call::<Vec<PartnerOrder>>("partner_orders", Nothing {}).await;
            if all.is_disposed() {
                break; // signed out
            }
            if let Ok(now) = now {
                if all.with_untracked(|old| *old != now) {
                    all.set(now);
                    if let Ok(s) = call::<State>("state", Nothing {}).await {
                        app.settle(s);
                    }
                }
            }
            pause(2000).await;
        }
    });
    let sure = RwSignal::new(0i64);
    view! {
        <Show when=move || all.with(|a| a.iter().any(|o| !o.paid))>
            <div class="list from-partner">
                <For each=move || all.get().into_iter().filter(|o| !o.paid) key=|o| format!("{o:?}") let:o>
                    {
                        let (id, key, total) = (o.id, o.key.clone(), o.total);
                        let upi = o.how == PayMode::Upi.label();
                        let mode = if upi { PayMode::Upi } else { PayMode::Cash };
                        let who = if o.name.is_empty() { String::new() } else { format!(", {} {}", o.name, o.phone) };
                        view! {
                            <div class="entry">
                                <div><b>{format!("Partner {}: {}", o.key, o.items)}</b><small>{format!("{}, {}{who}", o.how, o.time)}</small></div>
                                <span class="money">{rs(o.total)}</span>
                                <button on:click=move |_| if sure.get() == id { app.act("partner_cancel", Id { id }, |_| ()) } else { sure.set(id) }>{move || if sure.get() == id { "Yes, cancel" } else { "Cancel" }}</button>
                                <button class="paid" disabled=move || app.busy.get() on:click=move |_| app.act("pay", Pay { key: key.clone(), parts: vec![(mode, total)], expected: total, who: None }, |_| ())>{if upi { "UPI received" } else { "Paid in Cash" }}</button>
                            </div>
                        }
                    }
                </For>
            </div>
        </Show>
    }
}
