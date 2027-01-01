//! The app shell: opens the window and passes each action from the screen to bolpos-core, here or on the billing computer.
mod till;

use bolpos_link::saved;
use bolpos_types::*;
use bolpos_voice::Listener;
use serde_json::{json, Value};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{Manager, State as Shared};
use till::{lock, Reply, Till};

type At<'a> = Shared<'a, Till>;

/// Everything about the shop's data: orders, menu, stock, reports. bolpos-core has the list of commands.
// (async) keeps disk writes off the thread that draws the window.
#[tauri::command(async)]
fn shop(till: At, counter: AtCounter, cmd: String, args: Value) -> Reply<Value> {
    let paid = (cmd == "pay").then(|| (args["key"].clone(), args["expected"].as_i64().unwrap_or_default()));
    let out = till.call(&cmd, args)?;
    if let Some((key, amount)) = paid {
        let mut c = lock(&counter);
        c.upi = None;
        if key == c.key.as_str() {
            c.paid = Some((amount, Instant::now()));
        }
    }
    Ok(out)
}

/// Whether the internet can be reached. Only a connection is made, nothing is sent.
#[tauri::command(async)]
fn online() -> bool {
    let test = std::env::var("BOLPOS_TEST_NET").ok().and_then(|a| a.parse().ok());
    let ask = test.map_or_else(|| vec![([1, 1, 1, 1], 443).into(), ([8, 8, 8, 8], 443).into()], |a| vec![a]);
    ask.iter().any(|a| std::net::TcpStream::connect_timeout(a, Duration::from_secs(3)).is_ok())
}

/// Opens WhatsApp with the order typed in. The person presses send there.
#[tauri::command(async)]
fn send_order(till: At, id: i64) -> Reply<()> {
    let (phone, text): (String, String) = till.ask("order_text", json!({ "id": id }))?;
    let link = whatsapp(&phone, &text).ok_or("Add this vendor's phone number first")?;
    open::that_detached(link).map_err(|e| format!("WhatsApp could not be opened: {e}"))
}

/// What a sentence asks for. When it was said aloud, the voice tells who it was.
#[tauri::command(async)]
fn speak(till: At, ear: Ear, text: String, current: String, aloud: bool) -> Reply<Spoken> {
    // The recording stays on this computer. Taking it also forgets it.
    let voice = if aloud && till.ask("knows_voices", json!({}))? { ear.last_voice() } else { None };
    till.ask("speak", json!({ "text": text, "current": current, "voice": voice }))
}

/// What this computer is, asked once at the start.
#[tauri::command(async)]
fn link(till: At) -> LinkInfo {
    LinkInfo { role: if let Till::There(_, role) = &*till { Some(*role) } else { None } }
}
#[tauri::command(async)]
fn devices(till: At) -> Reply<DeviceBook> {
    till.owners()?.devices()
}
#[tauri::command(async)]
fn add_device(till: At, name: String, role: Role, staff: i64, pin: String) -> Reply<DeviceBook> {
    till.owners()?.add_device(&name, role, staff, &pin)
}
#[tauri::command(async)]
fn guest_book(till: At, start: bool) -> Reply<GuestBook> {
    till.owners()?.guest_book(start)
}
#[tauri::command(async)]
fn guest_stop(till: At) -> Reply<GuestBook> {
    till.owners()?.guest_stop()
}
#[tauri::command(async)]
fn save_relay(till: At, address: String, code: String) -> Reply<DeviceBook> {
    till.owners()?.save_relay(&address, &code)
}
#[tauri::command(async)]
fn remove_device(till: At, id: String) -> Reply<DeviceBook> {
    till.owners()?.remove_device(&id)
}
/// Works through another billing computer from now on. This computer's own data stays where it is.
#[tauri::command(async)]
fn connect(app: tauri::AppHandle, till: At, code: String, address: String) -> Reply<()> {
    if !till.owners()?.devices()?.devices.is_empty() {
        return Err("Other devices work through this computer. Remove them first".into());
    }
    let fits = |role: &Value| match serde_json::from_value::<Role>(role.clone()) {
        Ok(r) if r.is_phone() => Err("This code is for the phone app".into()),
        Ok(_) => Ok(()),
        Err(e) => Err(e.to_string()),
    };
    saved::connect(&app.path().app_data_dir().map_err(|e| e.to_string())?, &code, &address, till::VERSION, fits)?;
    app.restart()
}
#[tauri::command(async)]
fn disconnect(app: tauri::AppHandle) -> Reply<()> {
    saved::disconnect(&app.path().app_data_dir().map_err(|e| e.to_string())?)?;
    app.restart()
}
#[tauri::command(async)]
fn save_ai_key(till: At, key: String) -> Reply<()> {
    till.owners()?.with(|s| s.save_ai_key(&key))
}

/// What the billing page has open, for the customer display.
#[derive(Default)]
struct Counter {
    key: String,
    /// The QR for this amount is on the screen.
    upi: Option<Paise>,
    paid: Option<(Paise, Instant)>,
}
type AtCounter<'a> = Shared<'a, Mutex<Counter>>;

#[tauri::command(async)]
fn show_customer(counter: AtCounter, key: String, upi: Option<Paise>) {
    let mut c = lock(&counter);
    c.key = key;
    c.upi = upi;
}
#[tauri::command(async)]
fn customer_view(till: At, counter: AtCounter) -> Reply<CustomerView> {
    let (key, upi, paid) = {
        let c = lock(&counter);
        (c.key.clone(), c.upi, c.paid.filter(|p| p.1.elapsed() < Duration::from_secs(6)).map(|p| p.0))
    };
    let order = till.ask::<State>("state", json!({}))?.orders.into_iter().find(|o| o.key == key && !o.lines.is_empty());
    let qr = match (upi, &order) {
        (Some(amount), Some(_)) => till.ask("upi_qr", json!({ "key": key, "amount": amount }))?,
        _ => None,
    };
    Ok(CustomerView { order, qr, paid })
}

/// The windows for other people: (name in the program, title). Each can stand on its own monitor.
const SCREENS: [(&str, &str); 4] = [("partner", "BolPOS Partner"), ("kiosk", "BolPOS Kiosk"), ("tokens", "BolPOS Tokens"), ("customer", "BolPOS Customer")];

#[tauri::command(async)]
fn open_screens(app: tauri::AppHandle) -> Vec<String> {
    SCREENS.iter().filter(|s| app.get_webview_window(s.0).is_some()).map(|s| s.0.to_owned()).collect()
}
/// Full screen on a monitor that no other BolPOS window uses, or in a window when there is none.
#[tauri::command(async)]
fn open_screen(app: tauri::AppHandle, name: String) -> Reply<()> {
    let Some((name, title)) = SCREENS.into_iter().find(|s| s.0 == name) else { return Err("There is no such screen".into()) };
    if let Some(w) = app.get_webview_window(name) {
        return w.set_focus().map_err(|e| e.to_string());
    }
    let used: Vec<_> = app.webview_windows().values().filter_map(|w| w.current_monitor().ok().flatten()).map(|m| *m.position()).collect();
    let free = app.available_monitors().unwrap_or_default().into_iter().find(|m| !used.is_empty() && !used.contains(m.position()));
    let mut w = tauri::WebviewWindowBuilder::new(&app, name, tauri::WebviewUrl::default())
        .title(title)
        .initialization_script(format!("window.BOLPOS_SCREEN = '{name}'"))
        .inner_size(1024.0, 600.0)
        .min_inner_size(800.0, 480.0);
    let full = free.is_some();
    if let Some(m) = free {
        let at = m.position().to_logical::<f64>(m.scale_factor());
        w = w.position(at.x, at.y);
    }
    // Full screen only once the page is in the window: it then follows the move to a monitor with another scale,
    // and the mouse points at what is under it.
    w.build().and_then(|w| {
        if full {
            w.set_fullscreen(true)?;
        }
        w.set_focus()
    }).map_err(|e| format!("{title} could not be opened: {e}"))
}
#[tauri::command(async)]
fn close_screen(app: tauri::AppHandle, name: String) -> Reply<()> {
    match SCREENS.iter().find(|s| s.0 == name).and_then(|s| app.get_webview_window(s.0)) {
        Some(w) => w.destroy().map_err(|e| e.to_string()),
        None => Ok(()),
    }
}
/// F11 or Escape on a second screen, to move it to another monitor.
#[tauri::command(async)]
fn full_screen(window: tauri::WebviewWindow) -> Reply<()> {
    let on = window.is_fullscreen().map_err(|e| e.to_string())?;
    window.set_fullscreen(!on).map_err(|e| e.to_string())
}

type Ear<'a> = Shared<'a, Arc<Listener>>;

#[tauri::command(async)]
fn voice(ear: Ear) -> Voice {
    ear.now()
}
#[tauri::command(async)]
fn voice_download(ear: Ear) -> Reply<()> {
    ear.download()
}
/// Whether the voice pack can tell people apart.
#[tauri::command(async)]
fn knows_people(ear: Ear) -> bool {
    ear.knows_people()
}
#[tauri::command(async)]
fn people_download(ear: Ear) -> Reply<()> {
    ear.download_people()
}
/// Records one sentence and returns the print of the voice, for `learn_voice`.
#[tauri::command(async)]
fn lesson(ear: Ear) -> Reply<Vec<f32>> {
    ear.lesson()
}
/// Records one order and returns the words. The screen then sends them to `hear`.
#[tauri::command(async)]
fn listen(ear: Ear) -> Reply<String> {
    ear.listen()
}
/// Waits until somebody says something. None when it was interrupted.
/// This can take hours, so it has a thread of its own and does not hold up the other commands.
#[tauri::command]
async fn overhear(app: tauri::AppHandle) -> Reply<Option<String>> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Arc<Listener>>().overhear()).await.map_err(|e| e.to_string())?
}
#[tauri::command(async)]
fn listen_stop(ear: Ear) {
    ear.stop();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn start() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let ear = Arc::new(Listener::new(dir.join("voice")));
            let till = Till::open(&dir, ear.clone())?;
            if let (Till::There(_, role), Some(w)) = (&till, app.get_webview_window("main")) {
                w.set_title(&format!("BolPOS {}", role.label()))?;
                // F11 or Escape brings the window back.
                w.set_fullscreen(matches!(role, Role::Partner | Role::Kiosk | Role::Tokens))?;
            }
            app.manage(till);
            app.manage(ear.clone());
            app.manage(Mutex::new(Counter::default()));
            if ear.now() == Voice::Ready {
                std::thread::spawn(move || ear.warm_up().map(|_| ()));
            }
            Ok(())
        })
        // The other screens are of no use without billing.
        .on_window_event(|w, e| {
            if w.label() == "main" && matches!(e, tauri::WindowEvent::Destroyed) {
                w.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![shop, online, send_order, speak, link, devices, add_device, remove_device, guest_book, guest_stop, save_relay, connect, disconnect, save_ai_key, knows_people, people_download, lesson, show_customer, customer_view, open_screens, open_screen, close_screen, full_screen, overhear, voice, voice_download, listen, listen_stop])
        .run(tauri::generate_context!())
        .expect("BolPOS could not start");
}
