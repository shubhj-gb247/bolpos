//! Other computers of the restaurant: adding them here, or making this one work through another billing computer.
use super::*;
use std::sync::OnceLock;

#[derive(Serialize)]
struct NewDevice {
    name: String,
    role: Role,
    /// Whose phone it is, for a staff phone.
    staff: i64,
    /// The owner's, for an owner's phone.
    pin: String,
}
#[derive(Serialize)]
struct Gone {
    id: String,
}
#[derive(Serialize)]
struct To {
    code: String,
    address: String,
}
#[derive(Serialize)]
struct AiKey {
    key: String,
}

static ROLE: OnceLock<Option<Role>> = OnceLock::new();

/// What this computer is for. None is a billing computer with its own data.
/// The person decides whether it is a staff, a manager's or an owner's phone.
const PHONE: &str = "Somebody's phone";

pub fn role() -> Option<Role> {
    ROLE.get().copied().flatten()
}

pub async fn learn_role() {
    let link = call::<LinkInfo>("link", Nothing {}).await.unwrap_or_default();
    let _ = ROLE.set(link.role);
}

/// Says when the billing computer cannot be reached, over whatever this screen shows.
#[component]
pub fn Lost() -> impl IntoView {
    let (why, sure) = (RwSignal::new(String::new()), RwSignal::new(false));
    let customers = matches!(role(), Some(Role::Partner | Role::Kiosk));
    if role().is_some() {
        spawn_local(async move {
            loop {
                let now = call::<String>("version", Nothing {}).await.err().unwrap_or_default();
                if now.is_empty() {
                    sure.set(false);
                }
                if why.with_untracked(|w| *w != now) {
                    why.set(now);
                }
                pause(2000).await;
            }
        });
    }
    view! {
        <Show when=move || why.with(|w| !w.is_empty())>
            <div class="lost" role="alert">
                <p>{customers.then(|| view! { <b>"कृपया काउंटर पर ऑर्डर दीजिए। Please order at the counter."</b><br/> })}{why}</p>
                <button on:click=move |_| if sure.get() { spawn_local(async move { if let Err(e) = call::<()>("disconnect", Nothing {}).await { why.set(e) } }) } else { sure.set(true) }>
                    {move || if sure.get() { "Yes, disconnect" } else { "Disconnect" }}</button>
            </div>
        </Show>
    }
}

/// Prints what was paid on the manager's phone. Only the billing computer's own billing screen does this.
pub fn print_for_phones(app: App) {
    if role().is_some() {
        return;
    }
    spawn_local(async move {
        loop {
            pause(1500).await;
            let slips = call::<Vec<Slip>>("waiting_slips", Nothing {}).await.unwrap_or_default();
            if !slips.is_empty() && app.state.with_untracked(|s| s.settings.auto_print && !s.settings.printer.is_empty()) {
                printing::print(app, slips);
            }
        }
    });
}

/// The kitchen screen on a computer of its own.
#[component]
pub fn KitchenAlone() -> impl IntoView {
    let app = App::new();
    view! { <div class="desk" data-look=move || app.dark.get().then_some("dark")><div class="till"><till::Waves /><till::Top app /><div class="screen"><kitchen::KitchenPage app /></div></div><SheetView app /></div> }
}

pub fn ask(app: App) {
    spawn_local(async move {
        match call::<DeviceBook>("devices", Nothing {}).await {
            Ok(b) => app.sheet.set(Some(Sheet::Devices(b))),
            Err(e) => app.note.set((e, true)),
        }
    });
}

pub fn sheet(app: App, book: DeviceBook) -> impl IntoView {
    app.note.set(Default::default());
    let book = RwSignal::new(book);
    let (name, kind, shown, sure) = (RwSignal::new(String::new()), RwSignal::new(Role::Till), RwSignal::new(String::new()), RwSignal::new(String::new()));
    let (whose, pin, people) = (RwSignal::new(0i64), RwSignal::new(String::new()), RwSignal::new(Vec::<Staff>::new()));
    spawn_local(async move {
        if let Ok(b) = call::<StaffBook>("staff", Nothing {}).await {
            people.try_set(b.staff);
        }
    });
    let (at, key) = (RwSignal::new(book.with_untracked(|b| b.relay.as_ref().map(|r| r.0.clone()).unwrap_or_default())), RwSignal::new(String::new()));
    let relay = move |address: String| spawn_local(async move {
        match call::<DeviceBook>("save_relay", To { code: key.get_untracked(), address }).await {
            Ok(b) => {
                book.set(b);
                key.set(String::new());
                app.note.set(Default::default());
            }
            Err(e) => app.note.set((e, true)),
        }
    });
    // Shows when a device has connected.
    spawn_local(async move {
        loop {
            pause(2000).await;
            if book.try_get_untracked().is_none() {
                break;
            }
            if let Ok(b) = call::<DeviceBook>("devices", Nothing {}).await {
                if book.try_with_untracked(|old| *old != b) == Some(true) {
                    book.try_set(b);
                }
            }
        }
    });
    let add = move |e: SubmitEvent| {
        e.prevent_default();
        spawn_local(async move {
            let wanted = name.get_untracked().trim().to_owned();
            let before: Vec<String> = book.with_untracked(|b| b.devices.iter().map(|d| d.id.clone()).collect());
            match call::<DeviceBook>("add_device", NewDevice { name: wanted, role: kind.get_untracked(), staff: whose.get_untracked(), pin: pin.get_untracked() }).await {
                Ok(b) => {
                    shown.set(b.devices.iter().find(|d| !before.contains(&d.id)).map(|d| d.id.clone()).unwrap_or_default());
                    pin.set(String::new());
                    book.set(b);
                    name.set(String::new());
                    app.note.set(Default::default());
                }
                Err(e) => app.note.set((e, true)),
            }
        });
    };
    let remove = move |id: String| spawn_local(async move {
        match call::<DeviceBook>("remove_device", Gone { id }).await {
            Ok(b) => book.set(b),
            Err(e) => app.note.set((e, true)),
        }
    });
    view! {
        <form class="stack" on:submit=add>
            <h2>"Other computers and phones"</h2>
            <p>"They work through this computer over your own Wi-Fi or cable, so this one must be on. Install the same version of BolPOS on them first: the phone app on phones."</p>
            <div class="screens">{move || {
                let b = book.get();
                let address = b.address.unwrap_or_else(|| "not on a network".into());
                b.devices.into_iter().map(|d| {
                    let (id, gone, code) = (d.id.clone(), d.id.clone(), d.code.clone());
                    let (phone, has_code) = (d.role.is_phone(), !d.code.is_empty());
                    let (is_shown, is_sure) = ({ let id = d.id.clone(); move || shown.with(|s| *s == id) }, { let id = d.id.clone(); move || sure.with(|s| *s == id) });
                    let (a, b, c) = (is_shown.clone(), is_sure.clone(), is_shown.clone());
                    let address = address.clone();
                    view! {
                        <div><p><b>{d.name}</b><br/>{format!("{}. {}", d.role.label(), if d.here { "Connected" } else { "Not connected now" })}</p>
                            <button type="button" class="calm" hidden=!has_code on:click=move |_| { let id = id.clone(); shown.update(|s| *s = if *s == id { String::new() } else { id }) }>{move || if a() { "Hide code" } else { "Code" }}</button>
                            <button type="button" class="calm" on:click=move |_| if is_sure() { remove(gone.clone()) } else { sure.set(gone.clone()) }>{move || if b() { "Yes, remove" } else { "Remove" }}</button></div>
                        <Show when=c>
                            <section class="code"><p>{if phone { "Open BolPOS on the phone, on this Wi-Fi, and type:" } else { "On that computer open BolPOS, Settings, Other computers, Connect, and type:" }}</p><strong>{code.clone()}</strong>
                                <p>{format!("If it is not found, also type this address: {address}")}</p><p>"Windows asks here once whether BolPOS may use the network. Choose Allow, with private networks ticked."</p></section>
                        </Show>
                    }
                }).collect_view()
            }}</div>
            {move || book.with(|b| b.problem.clone()).map(|p| view! { <p class="note bad">{p}</p> })}
            <h3>"Add one"</h3>
            <label for="d_role">"What it is for"<select id="d_role" on:change:target=move |e| kind.set(Role::ALL.into_iter().find(|r| r.label() == e.target().value()).unwrap_or(if e.target().value() == PHONE { Role::Owner } else { Role::Till }))>
                {Role::ALL.into_iter().filter(|r| !r.is_phone()).map(|r| view! { <option value=r.label()>{r.label()}</option> }).collect_view()}
                <option value=PHONE>{PHONE}</option>
            </select></label>
            {move || match kind.get() {
                k if k.is_phone() => view! {
                    <label for="d_staff">"Whose phone"<select id="d_staff" on:change:target=move |e| whose.set(e.target().value().parse().unwrap_or_default())>
                        <option value="0">"The owner's"</option>
                        {move || people.get().into_iter().map(|p| view! { <option value=p.id.to_string()>{format!("{}, {}", p.name, p.job.label().to_lowercase())}</option> }).collect_view()}
                    </select></label>
                    <p class="note">"It shows what this person's role needs. The role is set on the Staff page, with Sign-in."</p>
                    <Show when=move || whose.get() == 0>{field("Name, such as My phone", "d_name", name)}</Show>
                    // A staff phone needs none, and an owner who is signed in has typed it already.
                    <Show when=move || !app.me.with(|m| m.on) && people.with(|p| p.iter().find(|p| p.id == whose.get()).is_none_or(|p| p.job != Job::Staff))>
                        <label for="d_pin">"The owner's PIN"<input id="d_pin" type="password" inputmode="numeric" autocomplete="off" bind:value=pin /></label>
                    </Show>
                }.into_any(),
                _ => field("Name, such as Kitchen", "d_name", name).into_any(),
            }}
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button>"Add"</button></div>
            <details>
                <summary>"Owner's phone from anywhere"</summary>
                <p>"Outside the restaurant's Wi-Fi the owner's phone needs the BolPOS relay, a small program on your own online server. It passes on sealed messages that it cannot read. Other phones work only on this Wi-Fi."</p>
                {move || book.with(|b| b.relay.clone()).map(|(address, state)| {
                    let bad = state.is_err();
                    let text = state.map_or_else(|e| e, |up| if up { format!("Connected to {address}. Open the owner's app once on this Wi-Fi, and it works from anywhere.") } else { "Connecting…".into() });
                    view! { <p class="note" class:bad=bad>{text}</p> }
                })}
                {field("Address of the relay", "r_at", at)}
                {field("The relay's code", "r_code", key)}
                <div class="act">
                    <button type="button" class="plain" on:click=move |_| { at.set(String::new()); relay(String::new()) }>"Turn off"</button>
                    <button type="button" on:click=move |_| relay(at.get_untracked())>"Save"</button>
                </div>
            </details>
            <button type="button" class="link" on:click=move |_| app.sheet.set(Some(Sheet::Connect))>"Connect this computer to another billing computer"</button>
        </form>
    }
}

pub fn connect_sheet(app: App) -> impl IntoView {
    app.note.set(Default::default());
    let (code, address, busy) = (RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(false));
    let go = move |e: SubmitEvent| {
        e.prevent_default();
        app.note.set(Default::default());
        busy.set(true);
        spawn_local(async move {
            // When it works BolPOS starts again, and nothing comes back.
            if let Err(e) = call::<()>("connect", To { code: code.get_untracked(), address: address.get_untracked() }).await {
                app.note.set((e, true));
                busy.set(false);
            }
        });
    };
    view! {
        <form class="stack" on:submit=go>
            <h2>"Connect to a billing computer"</h2>
            <p>"On the billing computer open Settings, Other computers, and add this one. It shows a code."</p>
            <p>"From then on this computer shows the menu and bills from there. What was saved on this computer stays on it, and is back after Disconnect."</p>
            {field("Code", "c_code", code)}
            {field("Address, only if it is not found", "c_address", address)}
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=busy>{move || if busy.get() { "Connecting…" } else { "Connect" }}</button></div>
        </form>
    }
}

/// On a connected computer.
pub fn this_sheet(app: App) -> impl IntoView {
    app.note.set(Default::default());
    let off = move |_| spawn_local(async move {
        if let Err(e) = call::<()>("disconnect", Nothing {}).await {
            app.note.set((e, true));
        }
    });
    view! {
        <div class="stack">
            <h2>{role().map(Role::label)}</h2>
            <p>"This computer works through the billing computer. After Disconnect it uses its own data again. To connect once more, type the code again."</p>
            {sheet_error(app)}
            <div class="act"><button class="plain" on:click=move |_| app.sheet.set(None)>"Back"</button><button on:click=off>"Disconnect"</button></div>
        </div>
    }
}

pub fn ask_ai(app: App) {
    spawn_local(async move {
        match call::<bool>("has_ai_key", Nothing {}).await {
            Ok(has) => app.sheet.set(Some(Sheet::Ai(has))),
            Err(e) => app.note.set((e, true)),
        }
    });
}

pub fn ai_sheet(app: App, has: bool) -> impl IntoView {
    app.note.set(Default::default());
    let key = RwSignal::new(String::new());
    let save = move |key: String| spawn_local(async move {
        let note = if key.is_empty() { "The key was removed" } else { "The key is saved. Use Bill photo on the Buy page" };
        match call::<()>("save_ai_key", AiKey { key }).await {
            Ok(()) => {
                app.sheet.set(None);
                app.note.set((note.into(), false));
            }
            Err(e) => app.note.set((e, true)),
        }
    });
    view! {
        <form class="stack" on:submit=move |e: SubmitEvent| { e.prevent_default(); if key.with(|k| k.trim().is_empty()) { app.note.set(("Type the key first".into(), true)) } else { save(key.get()) } }>
            <h2>"Online AI"</h2>
            <p>"It reads photos of supplier bills. It needs internet and your own Claude API key, from platform.claude.com. Each photo costs a little from the credit there."</p>
            <p>"Only the photo and the names of your ingredients and vendors are sent, to Anthropic, which can keep them for up to 30 days. The key stays on this computer."</p>
            {has.then(|| view! { <p><b>"A key is saved."</b></p> })}
            <label for="a_key">{if has { "New key" } else { "Claude API key" }}<input id="a_key" type="password" autocomplete="off" placeholder="sk-ant-…" bind:value=key /></label>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button>
                {has.then(|| view! { <button class="plain" type="button" on:click=move |_| save(String::new())>"Remove key"</button> })}
                <button>"Save"</button></div>
        </form>
    }
}
