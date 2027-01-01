//! The phone app of the owner and the staff. It keeps nothing but its connection: everything comes from the billing
//! computer, over the restaurant's Wi-Fi, or for the owner through the relay from anywhere.
use bolpos_link::{saved, Link, Outside};
use bolpos_types::*;
use serde_json::{from_value, json, Value};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, State as Shared};

type Reply<T> = Result<T, String>;
const VERSION: &str = env!("CARGO_PKG_VERSION");

struct Phone {
    dir: PathBuf,
    till: Mutex<Option<(Arc<Link>, Role)>>,
    /// When the way in from outside was last asked for.
    asked: Mutex<Option<Instant>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Phone {
    fn load(&self) -> Reply<()> {
        let found = saved::load(&self.dir, VERSION)?;
        *lock(&self.till) = match found {
            Some((link, role)) => {
                if let Some((address, room)) = std::fs::read(self.dir.join("outside.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
                    link.set_outside(Some(Outside { address, room }));
                }
                Some((Arc::new(link), from_value(role).map_err(|e| e.to_string())?))
            }
            None => None,
        };
        *lock(&self.asked) = None;
        Ok(())
    }

    /// The owner sets the relay on the billing computer, and the phone learns it here, on the restaurant's Wi-Fi.
    fn learn_outside(&self, link: &Link) {
        let mut asked = lock(&self.asked);
        if link.is_away() || asked.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            return;
        }
        *asked = Some(Instant::now());
        drop(asked);
        let Ok(found) = link.call("outside", json!({})) else { return };
        let _ = std::fs::write(self.dir.join("outside.json"), found.to_string());
        link.set_outside(from_value::<Option<(String, String)>>(found).ok().flatten().map(|(address, room)| Outside { address, room }));
    }
}

type At<'a> = Shared<'a, Phone>;

#[tauri::command(async)]
fn shop(phone: At, cmd: String, args: Value) -> Reply<Value> {
    let (link, role) = lock(&phone.till).clone().ok_or("This phone is not connected yet")?;
    let out = link.call(&cmd, args)?;
    if role == Role::Owner {
        phone.learn_outside(&link);
    }
    Ok(out)
}

/// What this phone is for. None before it is connected.
#[tauri::command(async)]
fn role(phone: At) -> Option<Role> {
    lock(&phone.till).as_ref().map(|t| t.1)
}

/// Asks the billing computer again, because the owner can change what a person is.
#[tauri::command(async)]
fn role_now(phone: At) -> Reply<Option<Role>> {
    let Some((link, old)) = lock(&phone.till).clone() else { return Ok(None) };
    let found = link.call("role", json!({}))?;
    let new: Role = from_value(found.clone()).map_err(|e| e.to_string())?;
    if new != old && new.is_phone() {
        saved::set_role(&phone.dir, &found)?;
        phone.load()?;
    }
    Ok(Some(new))
}

#[tauri::command(async)]
fn connect(phone: At, code: String, address: String) -> Reply<()> {
    let fits = |role: &Value| match from_value::<Role>(role.clone()) {
        Ok(r) if r.is_phone() => Ok(()),
        _ => Err("This code is for a computer. Add a phone on the billing computer".into()),
    };
    saved::connect(&phone.dir, &code, &address, VERSION, fits)?;
    phone.load()
}

#[tauri::command(async)]
fn disconnect(phone: At) -> Reply<()> {
    let _ = std::fs::remove_file(phone.dir.join("outside.json"));
    saved::disconnect(&phone.dir)?;
    phone.load()
}

/// Where the phone is now. It is asked only when a button needs it.
#[cfg(mobile)]
#[tauri::command(async)]
fn spot(app: AppHandle) -> Reply<Spot> {
    use tauri::plugin::PermissionState;
    use tauri_plugin_geolocation::{GeolocationExt, PermissionType, PositionOptions};
    let geo = app.geolocation();
    let off = |_| "The phone's location could not be read. Switch location on, and try again".to_owned();
    if geo.check_permissions().map_err(off)?.location != PermissionState::Granted {
        let now = geo.request_permissions(Some(vec![PermissionType::Location])).map_err(off)?;
        if now.location != PermissionState::Granted {
            return Err("BolPOS may not see the location. Allow it in the phone's settings for this app".into());
        }
    }
    let p = geo.get_current_position(Some(PositionOptions { enable_high_accuracy: true, timeout: 15_000, maximum_age: 0 })).map_err(off)?;
    Ok(Spot { lat: p.coords.latitude, lon: p.coords.longitude, sure: p.coords.accuracy })
}

/// A computer does not know its place. For tests it can be told: BOLPOS_TEST_SPOT="28.6,77.2,10".
#[cfg(desktop)]
#[tauri::command(async)]
fn spot(_app: AppHandle) -> Reply<Spot> {
    let at: Vec<f64> = std::env::var("BOLPOS_TEST_SPOT").unwrap_or_default().split(',').filter_map(|n| n.parse().ok()).collect();
    match at[..] {
        [lat, lon, sure] => Ok(Spot { lat, lon, sure }),
        _ => Err("This device does not know where it is".into()),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn start() {
    let app = tauri::Builder::default();
    #[cfg(mobile)]
    let app = app.plugin(tauri_plugin_geolocation::init());
    app.setup(|app| {
        let dir = app.path().app_data_dir()?;
        std::fs::create_dir_all(&dir)?;
        let phone = Phone { dir, till: Mutex::new(None), asked: Mutex::new(None) };
        phone.load()?;
        app.manage(phone);
        Ok(())
    })
    .invoke_handler(tauri::generate_handler![shop, role, role_now, connect, disconnect, spot])
    .run(tauri::generate_context!())
    .expect("BolPOS could not start");
}
