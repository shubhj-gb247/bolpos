//! The app shell: opens the window and passes each action from the screen to bolpos-core.
use bolpos_core::Shop;
use bolpos_types::*;
use bolpos_voice::Listener;
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tauri::{Manager, State as Shared};

type Db<'a> = Shared<'a, Mutex<Shop>>;
type Reply<T> = Result<T, String>;

fn with<T>(db: Db, f: impl FnOnce(&mut Shop) -> Result<T, bolpos_core::Error>) -> Reply<T> {
    // A panic mid-action rolled its transaction back, so the shop is still safe to use.
    f(&mut db.lock().unwrap_or_else(|e| e.into_inner())).map_err(|e| e.to_string())
}

// (async) keeps disk writes off the thread that draws the window.
#[tauri::command(async)]
fn state(db: Db) -> Reply<State> {
    with(db, |s| s.state())
}
#[tauri::command(async)]
fn change(db: Db, key: String, item: i64, by: i64) -> Reply<Outcome> {
    with(db, |s| s.change(&key, item, by))
}
#[tauri::command(async)]
fn new_takeaway(db: Db) -> Reply<Outcome> {
    with(db, |s| s.new_takeaway())
}
#[tauri::command(async)]
fn send_kot(db: Db, key: String) -> Reply<Outcome> {
    with(db, |s| s.send_kot(&key))
}
#[tauri::command(async)]
fn pay(db: Db, counter: AtCounter, key: String, parts: Vec<(PayMode, Paise)>, expected: Paise, who: Option<Who>) -> Reply<Outcome> {
    let out = with(db, |s| s.pay(&key, &parts, expected, who.as_ref()))?;
    let mut c = lock(&counter);
    c.upi = None;
    if c.key == key {
        c.paid = Some((expected, Instant::now()));
    }
    Ok(out)
}
#[tauri::command(async)]
fn run(db: Db, text: String, current: String) -> Reply<Outcome> {
    with(db, |s| s.run(&text, &current))
}
#[tauri::command(async)]
fn save_settings(db: Db, settings: Settings) -> Reply<Outcome> {
    with(db, |s| s.save_settings(settings))
}
#[tauri::command(async)]
fn upi_qr(db: Db, key: String, amount: Paise) -> Reply<Option<Qr>> {
    with(db, |s| s.upi_qr(&key, amount))
}
#[tauri::command(async)]
fn hear(db: Db, text: String, current: String) -> Reply<Outcome> {
    with(db, |s| s.hear(&text, &current))
}

#[tauri::command(async)]
fn menu_book(db: Db) -> Reply<MenuBook> {
    with(db, |s| s.menu_book())
}
#[tauri::command(async)]
fn save_dish(db: Db, dish: Dish) -> Reply<Outcome> {
    with(db, |s| s.save_dish(dish))
}
#[tauri::command(async)]
fn remove_dish(db: Db, id: i64) -> Reply<Outcome> {
    with(db, |s| s.remove_dish(id))
}
#[tauri::command(async)]
fn add_ingredient(db: Db, name: String, unit: String) -> Reply<Ingredient> {
    with(db, |s| s.add_ingredient(&name, &unit))
}
#[tauri::command(async)]
fn paste_menu(db: Db, text: String, replace: bool) -> Reply<Outcome> {
    with(db, |s| s.paste_menu(&text, replace))
}
#[tauri::command(async)]
fn set_discount(db: Db, key: String, discount: Discount) -> Reply<Outcome> {
    with(db, |s| s.set_discount(&key, discount))
}
#[tauri::command(async)]
fn past_bills(db: Db, back: u64) -> Reply<PastBills> {
    with(db, |s| s.past_bills(back))
}
#[tauri::command(async)]
fn reprint(db: Db, id: i64) -> Reply<Outcome> {
    with(db, |s| s.reprint(id))
}
#[tauri::command(async)]
fn refund(db: Db, id: i64, amount: Paise, mode: PayMode, why: String) -> Reply<Outcome> {
    with(db, |s| s.refund(id, amount, mode, &why))
}

#[tauri::command(async)]
fn khata(db: Db) -> Reply<Vec<Customer>> {
    with(db, |s| s.khata())
}
#[tauri::command(async)]
fn khata_receive(db: Db, id: i64, amount: Paise, mode: PayMode) -> Reply<Outcome> {
    with(db, |s| s.khata_receive(id, amount, mode))
}
#[tauri::command(async)]
fn shifts(db: Db) -> Reply<ShiftBook> {
    with(db, |s| s.shifts())
}
#[tauri::command(async)]
fn open_shift(db: Db, opening: Paise) -> Reply<Outcome> {
    with(db, |s| s.open_shift(opening))
}
#[tauri::command(async)]
fn close_shift(db: Db, counted: Paise, why: String) -> Reply<Outcome> {
    with(db, |s| s.close_shift(counted, &why))
}
#[tauri::command(async)]
fn stock(db: Db) -> Reply<Vec<Ingredient>> {
    with(db, |s| s.stock())
}
#[tauri::command(async)]
fn move_stock(db: Db, id: i64, kind: StockMove, qty: i64, price: Paise, expires: String) -> Reply<Outcome> {
    with(db, |s| s.move_dated(id, kind, qty, price, &expires))
}
#[tauri::command(async)]
fn save_ingredient(db: Db, ingredient: Ingredient) -> Reply<Outcome> {
    with(db, |s| s.save_ingredient(ingredient))
}
#[tauri::command(async)]
fn remove_ingredient(db: Db, id: i64) -> Reply<Outcome> {
    with(db, |s| s.remove_ingredient(id))
}
#[tauri::command(async)]
fn import_web(db: Db, text: String) -> Reply<Outcome> {
    with(db, |s| s.import_web(&text))
}

#[tauri::command(async)]
fn kitchen(db: Db) -> Reply<Kitchen> {
    with(db, |s| s.kitchen())
}
#[tauri::command(async)]
fn kot_ready(db: Db, no: i64, ready: bool) -> Reply<Outcome> {
    with(db, |s| s.kot_ready(no, ready))
}
#[tauri::command(async)]
fn report(db: Db, back: u64) -> Reply<Report> {
    with(db, |s| s.report(back))
}
#[tauri::command(async)]
fn print_report(db: Db, back: u64) -> Reply<Outcome> {
    with(db, |s| s.print_report(back))
}
#[tauri::command(async)]
fn add_expense(db: Db, what: String, amount: Paise, mode: PayMode) -> Reply<Outcome> {
    with(db, |s| s.add_expense(&what, amount, mode))
}
#[tauri::command(async)]
fn remove_expense(db: Db, id: i64) -> Reply<Outcome> {
    with(db, |s| s.remove_expense(id))
}

#[tauri::command(async)]
fn buying(db: Db) -> Reply<Buying> {
    with(db, |s| s.buying())
}
#[tauri::command(async)]
fn count_stock(db: Db, counted: Vec<(i64, i64)>) -> Reply<Outcome> {
    with(db, |s| s.count_stock(&counted))
}
#[tauri::command(async)]
fn waste_batch(db: Db, id: i64) -> Reply<Outcome> {
    with(db, |s| s.waste_batch(id))
}
#[tauri::command(async)]
fn save_vendor(db: Db, id: i64, name: String, phone: String) -> Reply<Outcome> {
    with(db, |s| s.save_vendor(id, &name, &phone))
}
#[tauri::command(async)]
fn remove_vendor(db: Db, id: i64) -> Reply<Outcome> {
    with(db, |s| s.remove_vendor(id))
}
#[tauri::command(async)]
fn order_stock(db: Db, vendor: i64, lines: Vec<(i64, i64)>) -> Reply<Outcome> {
    with(db, |s| s.order_stock(vendor, &lines))
}
#[tauri::command(async)]
fn cancel_order(db: Db, id: i64) -> Reply<Outcome> {
    with(db, |s| s.cancel_order(id))
}
#[tauri::command(async)]
fn receive_order(db: Db, id: i64, came: Vec<Came>, paid: Paise, mode: PayMode) -> Reply<Outcome> {
    with(db, |s| s.receive_order(id, &came, paid, mode))
}
#[tauri::command(async)]
fn pay_vendor(db: Db, id: i64, amount: Paise, mode: PayMode) -> Reply<Outcome> {
    with(db, |s| s.pay_vendor(id, amount, mode))
}
/// Opens WhatsApp with the order typed in. The person presses send there.
#[tauri::command(async)]
fn send_order(db: Db, id: i64) -> Reply<()> {
    let (phone, text) = with(db, |s| s.order_text(id))?;
    let link = whatsapp(&phone, &text).ok_or("Add this vendor's phone number first")?;
    open::that_detached(link).map_err(|e| format!("WhatsApp could not be opened: {e}"))
}

#[tauri::command(async)]
fn printers() -> Vec<String> {
    bolpos_printer::names()
}
/// Slips drawn by the screen, one bit for each dot. They go out together, so two slips never mix.
#[tauri::command(async)]
fn print(printer: String, dots: usize, slips: Vec<Vec<u8>>) -> Reply<()> {
    let mut data = Vec::new();
    for s in slips {
        data.extend(bolpos_printer::slip(dots, &s)?);
    }
    bolpos_printer::send(&printer, &data)
}

#[tauri::command(async)]
fn partner_hear(db: Db, ear: Ear, text: String, called: bool, asked: Asked) -> Reply<Heard> {
    // Whose voice it was takes a moment, so billing is not held up by it.
    let known = (called || bolpos_core::after_partner(&text).is_some()) && with(db.clone(), |s| s.knows_voices())?;
    let voice = if known { ear.last_voice() } else { None };
    with(db, |s| s.partner_hear(&text, called, asked, voice.as_deref()))
}
#[tauri::command(async)]
fn staff(db: Db) -> Reply<StaffBook> {
    with(db, |s| s.staff())
}
#[tauri::command(async)]
fn save_staff(db: Db, id: i64, name: String) -> Reply<Outcome> {
    with(db, |s| s.save_staff(id, &name))
}
#[tauri::command(async)]
fn remove_staff(db: Db, id: i64) -> Reply<Outcome> {
    with(db, |s| s.remove_staff(id))
}
#[tauri::command(async)]
fn learn_voice(db: Db, id: i64, prints: Vec<Vec<f32>>) -> Reply<Outcome> {
    with(db, |s| s.learn_voice(id, &prints))
}
#[tauri::command(async)]
fn told(db: Db) -> Reply<Vec<Told>> {
    with(db, |s| s.told())
}
#[tauri::command(async)]
fn ask_counter(db: Db, id: i64, wrong_name: bool) -> Reply<Outcome> {
    with(db, |s| s.ask_counter(id, wrong_name))
}
#[tauri::command(async)]
fn settle_told(db: Db, id: i64, keep: bool, staff: Option<i64>) -> Reply<Outcome> {
    with(db, |s| s.settle_told(id, keep, staff))
}
#[tauri::command(async)]
fn partner_price(db: Db, items: Vec<(i64, i64)>) -> Reply<Order> {
    with(db, |s| s.partner_price(&items))
}
#[tauri::command(async)]
fn partner_order(db: Db, items: Vec<(i64, i64)>, cash: bool, after: Option<i64>) -> Reply<Outcome> {
    with(db, |s| s.partner_order(&items, cash, after))
}
#[tauri::command(async)]
fn partner_customer(db: Db, id: i64, name: String, phone: String) -> Reply<Option<Qr>> {
    with(db, |s| s.partner_customer(id, &name, &phone))
}
#[tauri::command(async)]
fn partner_orders(db: Db) -> Reply<Vec<PartnerOrder>> {
    with(db, |s| s.partner_orders())
}
#[tauri::command(async)]
fn partner_cancel(db: Db, id: i64) -> Reply<Outcome> {
    with(db, |s| s.partner_cancel(id))
}
#[tauri::command(async)]
fn tokens(db: Db) -> Reply<Tokens> {
    with(db, |s| s.tokens())
}
#[tauri::command(async)]
fn pack(db: Db, code: String) -> Reply<Option<Pack>> {
    with(db, |s| s.pack(&code))
}
#[tauri::command(async)]
fn link_pack(db: Db, code: String, ing: i64, qty: i64, expires: String) -> Reply<Outcome> {
    with(db, |s| s.link_pack(&code, ing, qty, &expires))
}
#[tauri::command(async)]
fn scan_pack(db: Db, code: String, expires: String) -> Reply<Outcome> {
    with(db, |s| s.scan_pack(&code, &expires))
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

fn lock(c: &Mutex<Counter>) -> MutexGuard<'_, Counter> {
    c.lock().unwrap_or_else(|e| e.into_inner())
}
#[tauri::command(async)]
fn show_customer(counter: AtCounter, key: String, upi: Option<Paise>) {
    let mut c = lock(&counter);
    c.key = key;
    c.upi = upi;
}
#[tauri::command(async)]
fn customer_view(db: Db, counter: AtCounter) -> Reply<CustomerView> {
    let (key, upi, paid) = {
        let c = lock(&counter);
        (c.key.clone(), c.upi, c.paid.filter(|p| p.1.elapsed() < Duration::from_secs(6)).map(|p| p.0))
    };
    with(db, |s| {
        let order = s.state()?.orders.into_iter().find(|o| o.key == key && !o.lines.is_empty());
        let qr = match (upi, &order) {
            (Some(amount), Some(_)) => s.upi_qr(&key, amount)?,
            _ => None,
        };
        Ok(CustomerView { order, qr, paid })
    })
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
    if let Some(m) = free {
        let at = m.position().to_logical::<f64>(m.scale_factor());
        w = w.position(at.x, at.y).fullscreen(true);
    }
    w.build().map(|_| ()).map_err(|e| format!("{title} could not be opened: {e}"))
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
            app.manage(Mutex::new(Shop::open(&dir.join("bolpos.db"))?));
            let ear = Arc::new(Listener::new(dir.join("voice")));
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
        .invoke_handler(tauri::generate_handler![state, change, new_takeaway, send_kot, pay, run, save_settings, upi_qr, menu_book, save_dish, remove_dish, add_ingredient, paste_menu, set_discount, past_bills, reprint, refund, khata, khata_receive, shifts, open_shift, close_shift, stock, move_stock, save_ingredient, remove_ingredient, import_web, kitchen, kot_ready, report, print_report, add_expense, remove_expense, buying, count_stock, waste_batch, save_vendor, remove_vendor, order_stock, cancel_order, receive_order, pay_vendor, send_order, printers, print, partner_hear, staff, save_staff, remove_staff, learn_voice, told, ask_counter, settle_told, knows_people, people_download, lesson, partner_price, partner_order, partner_customer, partner_orders, partner_cancel, tokens, pack, link_pack, scan_pack, show_customer, customer_view, open_screens, open_screen, close_screen, full_screen, overhear, hear, voice, voice_download, listen, listen_stop])
        .run(tauri::generate_context!())
        .expect("BolPOS could not start");
}
