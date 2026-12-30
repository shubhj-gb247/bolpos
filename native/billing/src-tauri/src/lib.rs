//! The app shell: opens the window and passes each action from the screen to bolpos-core.
use bolpos_core::Shop;
use bolpos_types::*;
use bolpos_voice::Listener;
use std::sync::{Arc, Mutex};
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
fn pay(db: Db, key: String, mode: PayMode, expected: Paise) -> Reply<Outcome> {
    with(db, |s| s.pay(&key, mode, expected))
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
fn upi_qr(db: Db, key: String) -> Reply<Option<Qr>> {
    with(db, |s| s.upi_qr(&key))
}
#[tauri::command(async)]
fn hear(db: Db, text: String, current: String) -> Reply<Outcome> {
    with(db, |s| s.hear(&text, &current))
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
/// Records one order and returns the words. The screen then sends them to `hear`.
#[tauri::command(async)]
fn listen(ear: Ear) -> Reply<String> {
    ear.listen()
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
            if ear.now() == Voice::Ready {
                std::thread::spawn(move || ear.warm_up().map(|_| ()));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![state, change, new_takeaway, send_kot, pay, run, save_settings, upi_qr, hear, voice, voice_download, listen, listen_stop])
        .run(tauri::generate_context!())
        .expect("BolPOS could not start");
}
