//! Other computers of the restaurant: adding them here, or making this one work through another billing computer.
use super::*;
use std::sync::OnceLock;

#[derive(Serialize)]
struct NewDevice {
    name: String,
    role: Role,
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

/// The kitchen screen on a computer of its own.
#[component]
pub fn KitchenAlone() -> impl IntoView {
    let app = App::new();
    view! { <kitchen::KitchenPage app /><SheetView app /> }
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
            match call::<DeviceBook>("add_device", NewDevice { name: wanted.clone(), role: kind.get_untracked() }).await {
                Ok(b) => {
                    shown.set(b.devices.iter().find(|d| d.name == wanted).map(|d| d.id.clone()).unwrap_or_default());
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
            <h2>"Other computers"</h2>
            <p>"They work through this computer over your own Wi-Fi or cable, so this one must be on. Install the same BolPOS on them first."</p>
            <div class="screens">{move || {
                let b = book.get();
                let address = b.address.unwrap_or_else(|| "not on a network".into());
                b.devices.into_iter().map(|d| {
                    let (id, gone, code) = (d.id.clone(), d.id.clone(), d.code.clone());
                    let (is_shown, is_sure) = ({ let id = d.id.clone(); move || shown.with(|s| *s == id) }, { let id = d.id.clone(); move || sure.with(|s| *s == id) });
                    let (a, b, c) = (is_shown.clone(), is_sure.clone(), is_shown.clone());
                    let address = address.clone();
                    view! {
                        <div><p><b>{d.name}</b><br/>{format!("{}. {}", d.role.label(), if d.here { "Connected" } else { "Not connected now" })}</p>
                            <button type="button" class="calm" on:click=move |_| { let id = id.clone(); shown.update(|s| *s = if *s == id { String::new() } else { id }) }>{move || if a() { "Hide code" } else { "Code" }}</button>
                            <button type="button" class="calm" on:click=move |_| if is_sure() { remove(gone.clone()) } else { sure.set(gone.clone()) }>{move || if b() { "Yes, remove" } else { "Remove" }}</button></div>
                        <Show when=c>
                            <section class="code"><p>"On that computer open BolPOS, Settings, Other computers, Connect, and type:"</p><strong>{code.clone()}</strong>
                                <p>{format!("If it is not found, also type this address: {address}")}</p><p>"Windows asks here once whether BolPOS may use the network. Choose Allow, with private networks ticked."</p></section>
                        </Show>
                    }
                }).collect_view()
            }}</div>
            {move || book.with(|b| b.problem.clone()).map(|p| view! { <p class="note bad">{p}</p> })}
            <h3>"Add one"</h3>
            {field("Name, such as Kitchen", "d_name", name)}
            <label for="d_role">"What it is for"<select id="d_role" on:change:target=move |e| kind.set(Role::ALL.into_iter().find(|r| r.label() == e.target().value()).unwrap_or(Role::Till))>
                {Role::ALL.map(|r| view! { <option value=r.label()>{r.label()}</option> }).collect_view()}
            </select></label>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button>"Add"</button></div>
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
