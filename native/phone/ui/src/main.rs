//! The phone screens of the owner (English) and the staff (Hindi). They only show and ask: every rule is on the billing computer.
mod change;
mod goods;
mod manager;
mod menu;
mod owner;
mod speak;
mod staff;

use bolpos_types::*;
use leptos::{ev::SubmitEvent, prelude::*};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "core"])]
    async fn invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;
}

#[derive(Serialize)]
struct Nothing {}
#[derive(Serialize)]
struct ForShop<'a, T> {
    cmd: &'a str,
    args: T,
}
/// What an action answers. The rest of it is of no use here.
#[derive(Deserialize)]
struct Done {
    note: String,
}

async fn own<T: DeserializeOwned>(cmd: &str, args: impl Serialize) -> Result<T, String> {
    let args = args.serialize(&serde_wasm_bindgen::Serializer::json_compatible()).map_err(|e| e.to_string())?;
    let out = invoke(cmd, args).await.map_err(|e| e.as_string().unwrap_or_else(|| "The app did not answer".into()))?;
    serde_wasm_bindgen::from_value(out).map_err(|e| e.to_string())
}

/// Asks the billing computer.
async fn shop<T: DeserializeOwned>(cmd: &str, args: impl Serialize) -> Result<T, String> {
    own("shop", ForShop { cmd, args }).await
}

async fn pause(ms: i32) {
    let wait = js_sys::Promise::new(&mut |done, _| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(wait).await;
}

/// (what to say, whether it went wrong)
type Note = RwSignal<(String, bool)>;

/// Asks again and again while the phone shows this app.
fn follow<T: DeserializeOwned + PartialEq + Send + Sync + 'static>(ask: impl Fn() -> (&'static str, serde_wasm_bindgen_args::Args) + 'static, into: RwSignal<Option<T>>, lost: RwSignal<String>) {
    spawn_local(async move {
        loop {
            if into.is_disposed() {
                break;
            }
            if !document().hidden() {
                refresh(&ask, into, lost).await;
            }
            pause(4000).await;
        }
    });
}

async fn refresh<T: DeserializeOwned + PartialEq + Send + Sync + 'static>(ask: &impl Fn() -> (&'static str, serde_wasm_bindgen_args::Args), into: RwSignal<Option<T>>, lost: RwSignal<String>) {
    let (cmd, args) = ask();
    let now = args.clone();
    match shop::<T>(cmd, args).await {
        // The day may have been changed while this was on its way.
        Ok(new) if ask().1 == now => {
            lost.try_set(String::new());
            if into.try_with_untracked(|old| old.as_ref() != Some(&new)) == Some(true) {
                into.try_set(Some(new));
            }
        }
        Ok(_) => {}
        Err(e) => {
            lost.try_set(e);
        }
    }
}

/// The few kinds of arguments that are asked for repeatedly.
mod serde_wasm_bindgen_args {
    use serde::Serialize;
    #[derive(Clone, PartialEq, Serialize)]
    #[serde(untagged)]
    pub enum Args {
        Back { back: u64 },
        None {},
    }
}
use serde_wasm_bindgen_args::Args;

/// The four pictures of the tabs and the rest are drawn as in the approved designs.
fn icon(path: &'static str) -> impl IntoView {
    view! { <svg aria-hidden="true" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d=path></path></svg> }
}

fn tabs(page: RwSignal<usize>, all: Vec<(&'static str, &'static str, Signal<usize>)>) -> impl IntoView {
    view! {
        <nav aria-label="Main">{all.into_iter().enumerate().map(|(i, (name, path, count))| view! {
            <button aria-current=move || (page.get() == i).then_some("page") on:click=move |_| page.set(i)>
                {icon(path)}{name}<Show when=move || { count.get() > 0 }><i>{count}</i></Show></button>
        }).collect_view()}</nav>
    }
}

const PERSON: &str = "M12 4a4 4 0 1 0 0 8a4 4 0 1 0 0-8M4 21a8 8 0 0 1 16 0";
const BOX: &str = "M4 8l8-4 8 4v9l-8 4-8-4zM4 8l8 4 8-4M12 12v9";

const DAY: f64 = 86_400_000.0;

/// The day that is shown. A tap on it opens the calendar.
fn day_picker(name: impl Fn() -> String + Send + Sync + 'static, today: Signal<String>, back: RwSignal<u64>, then: impl Fn(u64) + 'static) -> impl IntoView {
    let iso = move || {
        let d = js_sys::Date::new(&(js_sys::Date::parse(&today.get()) - back.get() as f64 * DAY).into());
        if d.get_time().is_nan() { String::new() } else { d.to_iso_string().as_string().unwrap_or_default().chars().take(10).collect() }
    };
    view! {
        <label class="pick"><span>{name}</span>
            <input type="date" aria-label="Choose a day" max=today prop:value=iso
                on:click:target=|e| if let Ok(f) = js_sys::Reflect::get(&e.target(), &"showPicker".into()) { if let Ok(f) = f.dyn_into::<js_sys::Function>() { let _ = f.call0(&e.target()); } }
                on:change:target=move |e| {
                    let to = (js_sys::Date::parse(&today.get_untracked()) - js_sys::Date::parse(&e.target().value())) / DAY;
                    if to >= 0.0 { then(to.round() as u64) }
                } />
        </label>
    }
}

/// Says why nothing new comes, over the last thing that was shown.
fn lost_bar(lost: RwSignal<String>) -> impl IntoView {
    view! { <Show when=move || lost.with(|l| !l.is_empty())><p class="lost" role="alert">{lost}</p></Show> }
}

#[component]
fn Connect(role: RwSignal<Option<Role>>) -> impl IntoView {
    let (code, address, busy, wrong) = (RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(false), RwSignal::new(String::new()));
    #[derive(Serialize)]
    struct To {
        code: String,
        address: String,
    }
    let go = move |e: SubmitEvent| {
        e.prevent_default();
        busy.set(true);
        wrong.set(String::new());
        spawn_local(async move {
            match own::<()>("connect", To { code: code.get_untracked(), address: address.get_untracked() }).await {
                Ok(()) => role.set(own("role", Nothing {}).await.unwrap_or_default()),
                Err(e) => wrong.set(e),
            }
            busy.set(false);
        });
    };
    view! {
        <header><p>"BolPOS"</p><h1 class="small">"Connect this phone"<br/>"फ़ोन जोड़ें"</h1></header>
        <main>
            <form class="card stack" on:submit=go>
                <p>"Use the restaurant's Wi-Fi. On the billing computer open Settings, Other computers and phones, and add this phone. Type the code it shows."</p>
                <p>"बिलिंग कंप्यूटर पर दिखने वाला कोड यहाँ लिखें।"</p>
                <label for="code">"Code, कोड"<input id="code" autocomplete="off" autocapitalize="characters" placeholder="ABCD-1234-…" bind:value=code /></label>
                <label for="address">"Address, only if it is not found"<input id="address" autocomplete="off" inputmode="decimal" bind:value=address /></label>
                <p class="bad" role="alert">{wrong}</p>
                <button class="main" disabled=busy>{move || if busy.get() { "Connecting…" } else { "Connect" }}</button>
            </form>
        </main>
    }
}

/// Forgets the connection, after a second tap.
#[component]
fn Leave(role: RwSignal<Option<Role>>, #[prop(into)] ask: String, #[prop(into)] sure: String) -> impl IntoView {
    let on = RwSignal::new(false);
    view! {
        <button class="link" on:click=move |_| if on.get() {
            spawn_local(async move { if own::<()>("disconnect", Nothing {}).await.is_ok() { role.set(None) } })
        } else { on.set(true) }>{move || if on.get() { sure.clone() } else { ask.clone() }}</button>
    }
}

#[component]
fn Phone() -> impl IntoView {
    let (role, ready) = (RwSignal::new(None::<Role>), RwSignal::new(false));
    spawn_local(async move {
        role.set(own("role", Nothing {}).await.unwrap_or_default());
        ready.set(true);
        loop {
            if role.get_untracked().is_some() {
                if let Ok(Some(now)) = own::<Option<Role>>("role_now", Nothing {}).await {
                    if role.get_untracked().is_some_and(|old| old != now) {
                        role.set(Some(now));
                    }
                }
            }
            pause(30_000).await;
        }
    });
    move || {
        ready.get().then(|| match role.get() {
            Some(Role::Owner) => view! { <owner::Owner role /> }.into_any(),
            Some(Role::Manager) => view! { <manager::Manager role /> }.into_any(),
            Some(_) => view! { <staff::Staff role /> }.into_any(),
            None => view! { <Connect role /> }.into_any(),
        })
    }
}

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(|| view! { <div class="phone"><Phone /></div> });
}
