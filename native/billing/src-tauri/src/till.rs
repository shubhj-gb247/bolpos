//! Where the shop's data is: in this computer, or in the billing computer that this one is connected to.
use bolpos_core::{guest_sorry, may, qr, Page, Shop};
use bolpos_link::{guests, my_address, new_code, read_code, room, saved, serve, show_code, Answer, Door, Link, Remote, Service, PORT, RELAY_PORT, REMOVED};
use bolpos_types::*;
use bolpos_voice::Listener;
use base64::Engine;
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{from_value, json, Value};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant, SystemTime},
};

pub type Reply<T> = Result<T, String>;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic mid-action rolled its transaction back, so the shop is still safe to use.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// This computer among the counters where people sign in. The others go by their device's id.
const HERE: &str = "";

pub enum Till {
    Here(Arc<Host>),
    There(Link, Role),
}

impl Till {
    pub fn open(dir: &Path, ear: Arc<Listener>) -> Reply<Till> {
        if let Some((link, role)) = saved::load(dir, VERSION)? {
            return Ok(Till::There(link, from_value(role).map_err(|e| e.to_string())?));
        }
        let shop = Shop::open(&dir.join("bolpos.db")).map_err(|e| e.to_string())?;
        let started = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis();
        let host = Arc::new(Host { shop: Mutex::new(shop), ear, started, seen: Default::default(), signed: Default::default(), serving: Mutex::new(None), remote: Mutex::new(None), slips: Default::default() });
        host.serve();
        Ok(Till::Here(host))
    }

    pub fn call(&self, cmd: &str, args: Value) -> Reply<Value> {
        match self {
            Till::Here(host) => host.counter(HERE, cmd, args),
            Till::There(link, _) => link.call(cmd, args),
        }
    }

    pub fn ask<T: DeserializeOwned>(&self, cmd: &str, args: Value) -> Reply<T> {
        from_value(self.call(cmd, args)?).map_err(|e| e.to_string())
    }

    /// The billing computer itself, for what only an owner may do there.
    pub fn owners(&self) -> Reply<&Arc<Host>> {
        let host = self.host()?;
        host.work_as(HERE)?;
        host.with(|s| s.allowed("owner", &Value::Null)).map(|_| host)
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
    /// Understands what the owner says into the phone.
    ear: Arc<Listener>,
    started: u128,
    /// When each device last asked for something.
    seen: Mutex<HashMap<String, Instant>>,
    /// Who is signed in at each counter. Nobody is after a restart.
    signed: Mutex<HashMap<String, i64>>,
    /// Whether devices can connect. None until there is one.
    serving: Mutex<Option<Reply<Arc<Door>>>>,
    /// The connection to the relay, for the owner's phone outside.
    remote: Mutex<Option<Remote>>,
    /// Slips from a payment on the manager's phone. The billing screen draws and prints them.
    slips: Mutex<Vec<Value>>,
}

impl Host {
    pub fn with<T>(&self, f: impl FnOnce(&mut Shop) -> Result<T, bolpos_core::Error>) -> Reply<T> {
        f(&mut lock(&self.shop)).map_err(|e| e.to_string())
    }

    fn work_as(&self, seat: &str) -> Reply<i64> {
        let who = lock(&self.signed).get(seat).copied().unwrap_or(0);
        self.with(|s| { s.work_as(who); Ok(who) })
    }

    /// A counter, where people sign in. Everything they do goes under their name, and only on their pages.
    fn counter(&self, seat: &str, cmd: &str, args: Value) -> Reply<Value> {
        let sit = |who: i64| { lock(&self.signed).insert(seat.to_owned(), who); };
        match cmd {
            "sign_in" => {
                let (who, pin) = (args["id"].as_i64().unwrap_or(0), args["pin"].as_str().unwrap_or_default());
                self.with(|s| s.sign_in(who, pin))?;
                sit(who);
            }
            "sign_out" => sit(0),
            "me" => {}
            _ => {
                let who = lock(&self.signed).get(seat).copied().unwrap_or(0);
                // Customers order in windows on this computer too.
                let who = if cmd.starts_with("partner_") { 0 } else { who };
                self.with(|s| { s.work_as(who); s.allowed(cmd, &args) })?;
                let mut out = self.run(who, cmd, args)?;
                self.with(|s| { s.work_as(who); s.trim(cmd, &mut out) })?;
                // The owner has just typed their PIN to turn signing in on.
                if cmd == "save_login" && who == 0 {
                    sit(OWNER);
                }
                return Ok(out);
            }
        }
        let who = lock(&self.signed).get(seat).copied().unwrap_or(0);
        Ok(json!(self.with(|s| s.me(who))?))
    }

    fn run(&self, who: i64, cmd: &str, args: Value) -> Reply<Value> {
        #[derive(Deserialize)]
        struct Print {
            printer: String,
            dots: usize,
            slips: Vec<Vec<u8>>,
        }
        match cmd {
            // Different after every change, and after this computer was started again.
            "version" => Ok(json!(format!("{}-{}", self.started, lock(&self.shop).changes()))),
            "waiting_slips" => Ok(json!(std::mem::take(&mut *lock(&self.slips)))),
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
            _ => {
                let mut shop = lock(&self.shop);
                shop.work_as(who);
                shop.call(cmd, args)
            }
        }
    }

    /// What was said, and what it asks for. The sound goes no further than this computer, and is not kept.
    fn owner_speak(&self, args: &Value) -> Reply<Value> {
        let text = match args["sound"].as_str().unwrap_or_default() {
            "" => args["text"].as_str().unwrap_or_default().trim().to_owned(),
            sound => {
                let sound = base64::engine::general_purpose::STANDARD.decode(sound).map_err(|e| e.to_string())?;
                let sound: Vec<f32> = sound.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0).collect();
                self.ear.read(&sound)?
            }
        };
        if text.is_empty() {
            return Err("Say or type something first".into());
        }
        // A refusal still shows what was heard.
        let asked = self.with(|s| { s.work_as(OWNER); s.speak(&text, "", None) });
        Ok(json!((text, asked)))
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

    /// Lets devices and customers connect once there is one, so a shop without them opens nothing on the network.
    fn serve(self: &Arc<Self>) {
        let mut serving = lock(&self.serving);
        if matches!(*serving, Some(Ok(_))) || !self.with(|s| Ok(!s.devices()?.is_empty() || s.guest_on()?)).unwrap_or(false) {
            return;
        }
        let door = Door::new(VERSION, Arc::new(Visitors(self.clone())));
        *serving = Some(serve(PORT, door.clone()).map(|_| door));
        drop(serving);
        self.go_outside();
    }

    /// Connects to the relay when one is set, or leaves it.
    fn go_outside(&self) {
        let door = lock(&self.serving).clone().and_then(Result::ok);
        let set = self.with(|s| s.relay()).ok().flatten();
        *lock(&self.remote) = door.zip(set).map(|(door, (address, code, own))| Remote::start(address, code, own, door));
    }

    pub fn save_relay(self: &Arc<Self>, address: &str, code: &str) -> Reply<DeviceBook> {
        if !address.trim().is_empty() && read_code(code).is_none() {
            return Err("The relay's code has 20 letters and numbers. Please check it".into());
        }
        let (a, b) = new_code()?;
        self.with(|s| s.save_relay(address, code, &format!("{a}{b}")))?;
        self.go_outside();
        self.devices()
    }

    pub fn devices(self: &Arc<Self>) -> Reply<DeviceBook> {
        self.serve();
        let seen = lock(&self.seen).clone();
        let devices = self.with(|s| s.devices())?;
        let relay = self.with(|s| s.relay())?.map(|r| (r.0, lock(&self.remote).as_ref().map_or(Ok(false), Remote::state)));
        let devices = devices
            .into_iter()
            .map(|d| Device {
                // Otherwise anybody at the counter could make their own phone the owner's.
                code: if d.role == Role::Owner && d.used { String::new() } else { show_code(&d.id, &d.secret) },
                here: seen.get(&d.id).is_some_and(|t| t.elapsed() < Duration::from_secs(10)),
                id: d.id,
                name: d.name,
                role: d.role,
            })
            .collect();
        Ok(DeviceBook { devices, address: my_address(), problem: lock(&self.serving).clone().and_then(Result::err), relay })
    }

    /// The tables' links. `start` turns them on, and also adds tables that are new since then.
    pub fn guest_book(self: &Arc<Self>, start: bool) -> Reply<GuestBook> {
        let (on, shop) = self.with(|s| Ok((start || s.guest_on()?, s.state()?.settings.name)))?;
        if !on {
            return Ok(GuestBook { shop, ..Default::default() });
        }
        let tables = self.with(|s| s.guest_tables())?;
        self.serve();
        let relay = self.with(|s| s.relay())?;
        let anywhere = relay.is_some();
        let start = match relay {
            Some((a, _, own)) => Some(format!("http://{}/q/{}/", if a.contains(':') { a } else { format!("{a}:{RELAY_PORT}") }, guests(&own))),
            None => my_address().map(|a| format!("http://{a}:{PORT}/q/here/")),
        };
        let remote = lock(&self.remote).as_ref().and_then(|r| r.state().err());
        let mut problem = lock(&self.serving).clone().and_then(Result::err).or(remote);
        let mut all = Vec::new();
        match start {
            Some(start) => {
                for (key, code) in tables {
                    let link = format!("{start}{code}");
                    all.push((key, link.clone(), qr(&link).map_err(|e| e.to_string())?));
                }
            }
            None => problem = Some("This computer is not on a network".into()),
        }
        Ok(GuestBook { on, anywhere, shop, tables: all, problem })
    }

    pub fn guest_stop(self: &Arc<Self>) -> Reply<GuestBook> {
        self.with(|s| s.guest_stop())?;
        self.guest_book(false)
    }

    pub fn add_device(self: &Arc<Self>, name: &str, role: Role, staff: i64, pin: &str) -> Reply<DeviceBook> {
        let (id, secret) = new_code()?;
        self.with(|s| s.add_device(&id, name, role, &secret, staff, pin))?;
        self.devices()
    }

    pub fn remove_device(self: &Arc<Self>, id: &str) -> Reply<DeviceBook> {
        self.with(|s| s.remove_device(id))?;
        self.devices()
    }
}

/// What the devices may do here.
struct Visitors(Arc<Host>);

impl Service for Visitors {
    /// `/q/<the shop, for the relay>/<table's code>` with or without `/<order's code>`.
    fn page(&self, path: &str, sent: Option<&str>) -> Answer {
        let path = path.split('?').next().unwrap_or_default();
        let Some((shop, rest)) = path.strip_prefix("/q/").and_then(|p| p.split_once('/')).filter(|p| p.0.bytes().all(|b| b.is_ascii_alphanumeric())) else {
            return Answer::Html(404, guest_sorry("This link is not complete. Please scan the QR code again."));
        };
        match lock(&self.0.shop).guest(&format!("/q/{shop}/"), rest, sent) {
            Page::Html(status, text) => Answer::Html(status, text),
            Page::Go(to) => Answer::Go(to),
        }
    }

    fn secret(&self, device: &str) -> Option<String> {
        self.0.with(|s| s.device(device)).ok().flatten().map(|d| d.secret)
    }

    fn call(&self, device: &str, cmd: &str, mut args: Value) -> Reply<Value> {
        // Looked up every time, so a removed device stops at once.
        let known = self.0.with(|s| s.device(device))?.ok_or(REMOVED)?;
        lock(&self.0.seen).insert(device.to_owned(), Instant::now());
        // A second counter has people who sign in there.
        let Some(who) = known.doer() else {
            if cmd != "role" && cmd != "used" {
                if !may(known.role, cmd) {
                    return Err(format!("This device may not do that ({cmd})"));
                }
                return self.0.counter(device, cmd, args);
            }
            return if cmd == "role" { Ok(json!(known.role)) } else { self.0.with(|s| s.device_used(device)).map(|_| Value::Null) };
        };
        match cmd {
            "role" => Ok(json!(known.role)),
            "used" => self.0.with(|s| s.device_used(device)).map(|_| Value::Null),
            // Only the owner's phone learns the way in from outside. Staff check in from the restaurant's own Wi-Fi.
            "outside" if known.role == Role::Owner => Ok(json!(self.0.with(|s| s.relay())?.map(|(address, _, own)| (address, room(&own))))),
            _ if !may(known.role, cmd) => Err(format!("This device may not do that ({cmd})")),
            _ if known.role == Role::Staff && cmd != "version" => {
                // Whose page it is comes from here, whatever the phone says. The bills are none of its business.
                if !args.is_object() {
                    args = json!({});
                }
                args["staff"] = json!(known.staff);
                let mut out = self.0.run(who, cmd, args)?;
                if let Some(o) = out.as_object_mut() {
                    o.remove("state");
                }
                Ok(out)
            }
            _ if known.role == Role::Manager && cmd != "version" => {
                let mut out = self.0.run(who, cmd, args)?;
                if cmd == "manager_paid" {
                    // The phone sees neither the bills nor the slips.
                    out.as_object_mut().map(|o| o.remove("state"));
                    if let Some(Value::Array(s)) = out.get_mut("slips").map(Value::take) {
                        lock(&self.0.slips).extend(s);
                    }
                }
                Ok(out)
            }
            "owner_speak" => self.0.owner_speak(&args),
            "owner_noted" => {
                args["noted"]["staff"] = json!(known.staff);
                self.0.run(who, cmd, args)
            }
            "owner_refund" => {
                let mut out = self.0.run(who, cmd, args)?;
                if let Some(Value::Array(s)) = out.get_mut("slips").map(Value::take) {
                    lock(&self.0.slips).extend(s);
                }
                Ok(out)
            }
            _ => self.0.run(who, cmd, args),
        }
    }
}
