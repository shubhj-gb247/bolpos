//! Where the shop's data is: in this computer, or in the billing computer that this one is connected to.
use bolpos_core::{may, Shop};
use bolpos_link::{my_address, new_code, read_code, serve, show_code, Link, Service, PORT, REMOVED};
use bolpos_types::*;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{from_value, json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant, SystemTime},
};

pub type Reply<T> = Result<T, String>;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic mid-action rolled its transaction back, so the shop is still safe to use.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub enum Till {
    Here(Arc<Host>),
    There(Link, Role),
}

impl Till {
    pub fn open(dir: &Path) -> Reply<Till> {
        if let Some(c) = Connection::load(dir)? {
            let (name, secret) = read_code(&c.code).ok_or("The saved connection to the billing computer could not be read")?;
            return Ok(Till::There(Link::new(&name, &secret, &c.address, PORT, VERSION)?, c.role));
        }
        let shop = Shop::open(&dir.join("bolpos.db")).map_err(|e| e.to_string())?;
        let started = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis();
        let host = Arc::new(Host { shop: Mutex::new(shop), started, seen: Default::default(), serving: Mutex::new(None) });
        host.serve();
        Ok(Till::Here(host))
    }

    pub fn call(&self, cmd: &str, args: Value) -> Reply<Value> {
        match self {
            Till::Here(host) => host.run(cmd, args),
            Till::There(link, _) => link.call(cmd, args),
        }
    }

    pub fn ask<T: DeserializeOwned>(&self, cmd: &str, args: Value) -> Reply<T> {
        from_value(self.call(cmd, args)?).map_err(|e| e.to_string())
    }

    pub fn host(&self) -> Reply<&Arc<Host>> {
        match self {
            Till::Here(host) => Ok(host),
            Till::There(..) => Err("Do this on the billing computer".into()),
        }
    }
}

pub struct Host {
    shop: Mutex<Shop>,
    started: u128,
    /// When each device last asked for something.
    seen: Mutex<HashMap<String, Instant>>,
    /// Whether devices can connect. None until there is one.
    serving: Mutex<Option<Reply<()>>>,
}

impl Host {
    pub fn with<T>(&self, f: impl FnOnce(&mut Shop) -> Result<T, bolpos_core::Error>) -> Reply<T> {
        f(&mut lock(&self.shop)).map_err(|e| e.to_string())
    }

    fn run(&self, cmd: &str, args: Value) -> Reply<Value> {
        #[derive(Deserialize)]
        struct Print {
            printer: String,
            dots: usize,
            slips: Vec<Vec<u8>>,
        }
        match cmd {
            // Different after every change, and after this computer was started again.
            "version" => Ok(json!(format!("{}-{}", self.started, lock(&self.shop).changes()))),
            "printers" => Ok(json!(bolpos_printer::names())),
            // The printer stands at the billing computer. Slips go out together, so two never mix.
            "print" => {
                let p: Print = from_value(args).map_err(|e| e.to_string())?;
                let mut data = Vec::new();
                for s in p.slips {
                    data.extend(bolpos_printer::slip(p.dots, &s)?);
                }
                bolpos_printer::send(&p.printer, &data).map(|_| Value::Null)
            }
            "has_ai_key" => Ok(json!(self.with(|s| s.ai_key())?.is_some())),
            "read_bill" => Ok(json!(self.read_bill(args["photo"].as_str().unwrap_or_default())?)),
            _ => lock(&self.shop).call(cmd, args),
        }
    }

    /// This takes some seconds, and billing goes on meanwhile.
    fn read_bill(&self, photo: &str) -> Reply<SupplierBill> {
        let (key, ingredients, vendors) = self.with(|s| Ok((s.ai_key()?, s.stock()?, s.buying()?.vendors)))?;
        let key = key.ok_or("Add your AI key on the billing computer first: Settings, Online AI")?;
        let test = std::env::var("BOLPOS_TEST_AI").ok();
        let client = bolpos_reader::client(&key, test.as_deref())?;
        // A thread of its own, because this one may already belong to the async runtime.
        std::thread::scope(|s| s.spawn(|| tauri::async_runtime::block_on(bolpos_reader::read_bill(&client, photo, &ingredients, &vendors))).join()).map_err(|_| "The bill could not be read".to_owned())?
    }

    /// Lets devices connect once there is one, so a shop without them opens nothing on the network.
    fn serve(self: &Arc<Self>) {
        let mut serving = lock(&self.serving);
        if matches!(*serving, Some(Ok(()))) || self.with(|s| s.devices()).map_or(true, |d| d.is_empty()) {
            return;
        }
        *serving = Some(serve(PORT, VERSION, Arc::new(Door(self.clone()))));
    }

    pub fn devices(self: &Arc<Self>) -> Reply<DeviceBook> {
        self.serve();
        let seen = lock(&self.seen).clone();
        let devices = self.with(|s| s.devices())?;
        let devices = devices.into_iter().map(|(id, name, role, secret)| Device { code: show_code(&id, &secret), here: seen.get(&id).is_some_and(|t| t.elapsed() < Duration::from_secs(10)), id, name, role }).collect();
        Ok(DeviceBook { devices, address: my_address(), problem: lock(&self.serving).clone().and_then(Result::err) })
    }

    pub fn add_device(self: &Arc<Self>, name: &str, role: Role) -> Reply<DeviceBook> {
        let (id, secret) = new_code()?;
        self.with(|s| s.add_device(&id, name, role, &secret))?;
        self.devices()
    }

    pub fn remove_device(self: &Arc<Self>, id: &str) -> Reply<DeviceBook> {
        self.with(|s| s.remove_device(id))?;
        self.devices()
    }
}

/// Where the devices come in.
struct Door(Arc<Host>);

impl Service for Door {
    fn secret(&self, device: &str) -> Option<String> {
        self.0.with(|s| s.device(device)).ok().flatten().map(|d| d.1)
    }

    fn call(&self, device: &str, cmd: &str, args: Value) -> Reply<Value> {
        // Looked up every time, so a removed device stops at once.
        let (role, _) = self.0.with(|s| s.device(device))?.ok_or(REMOVED)?;
        lock(&self.0.seen).insert(device.to_owned(), Instant::now());
        match cmd {
            "role" => Ok(json!(role)),
            _ if may(role, cmd) => self.0.run(cmd, args),
            _ => Err(format!("This device may not do that ({cmd})")),
        }
    }
}

/// The connection of this computer to a billing computer, kept next to its own data.
#[derive(Serialize, Deserialize)]
struct Connection {
    code: String,
    address: String,
    role: Role,
}

fn file(dir: &Path) -> PathBuf {
    dir.join("link.json")
}

impl Connection {
    fn load(dir: &Path) -> Reply<Option<Connection>> {
        match std::fs::read(file(dir)) {
            Ok(b) => serde_json::from_slice(&b).map(Some).map_err(|e| format!("The saved connection could not be read: {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("The saved connection could not be read: {e}")),
        }
    }
}

/// Tries the code, and keeps it when the billing computer answers.
pub fn connect(dir: &Path, code: &str, address: &str) -> Reply<()> {
    let (name, secret) = read_code(code).ok_or("The code has 20 letters and numbers. Please check it")?;
    let role = from_value(Link::new(&name, &secret, address, PORT, VERSION)?.call("role", json!({}))?).map_err(|e| e.to_string())?;
    let saved = Connection { code: format!("{name}{secret}"), address: address.trim().into(), role };
    std::fs::write(file(dir), serde_json::to_vec(&saved).map_err(|e| e.to_string())?).map_err(|e| format!("The connection could not be saved: {e}"))
}

pub fn disconnect(dir: &Path) -> Reply<()> {
    std::fs::remove_file(file(dir)).map_err(|e| format!("The connection could not be removed: {e}"))
}
