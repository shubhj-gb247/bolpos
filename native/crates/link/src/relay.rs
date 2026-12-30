//! The relay: a small program on a server on the internet, so that the owner's phone reaches the billing computer
//! from anywhere. Both of them call the relay, and it copies the bytes from one to the other. What goes through is
//! already sealed with the secret in the phone's code, which the relay never sees, so it can read and change nothing.
//!
//! A connection starts with one frame:
//! - `S`: a billing computer. A sealed talk follows, keyed with the relay's own code.
//! - `P` + a room: a phone that wants the billing computer of that room.
//! - `T` + a ticket: the billing computer comes to fetch the phone that the relay told it about.
//!
//! A browser starts with GET or POST instead: a customer who scanned a table's QR. Those pages are plain, not sealed.
use crate::{
    host::Door,
    key,
    pipe::{read_frame, write_frame, Pipe},
    read_code,
    web::{self, Answer},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::{Error, Read, Result, Write},
    net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs},
    sync::{
        atomic::{AtomicUsize, Ordering::Relaxed},
        mpsc::{channel, RecvTimeoutError, Sender},
        Arc, Mutex, MutexGuard,
    },
    thread,
    time::Duration,
};

pub const RELAY_PORT: u16 = 47822;
const HELLO: Duration = Duration::from_secs(10);
/// The relay asks this often whether the billing computer is still there. Routers forget quiet connections.
const BEAT: Duration = Duration::from_secs(20);
/// Longer than both ends wait for each other.
const QUIET: Duration = Duration::from_secs(120);
const MOST: usize = 1000;

/// Where a phone finds its billing computer from outside.
#[derive(Clone, Debug, PartialEq)]
pub struct Outside {
    /// The relay, with or without a port.
    pub address: String,
    pub room: String,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The name of the room that belongs to a billing computer's own secret. Phones know only the name, so they cannot take its place.
pub fn room(secret: &str) -> String {
    Sha256::digest(format!("BolPOS room 1/{secret}")).iter().map(|b| format!("{b:02x}")).collect()
}

/// What a customer's link starts with, `/q/` and this. It is no use for a phone of the shop.
pub fn guests(secret: &str) -> String {
    Sha256::digest(format!("BolPOS guests 1/{secret}")).iter().take(6).map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn dial(address: &str) -> Result<TcpStream> {
    let address = address.trim();
    let places: Vec<_> = if address.contains(':') { address.to_socket_addrs()?.collect() } else { (address, RELAY_PORT).to_socket_addrs()?.collect() };
    let mut why = Error::other("no address");
    for a in places {
        match TcpStream::connect_timeout(&a, Duration::from_secs(5)) {
            Ok(tcp) => {
                tcp.set_nodelay(true)?;
                tcp.set_read_timeout(Some(HELLO))?;
                tcp.set_write_timeout(Some(HELLO))?;
                return Ok(tcp);
            }
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// A phone asks for its billing computer. What follows on this connection goes there.
pub(crate) fn enter(out: &Outside) -> Result<TcpStream> {
    let mut tcp = dial(&out.address)?;
    write_frame(&mut tcp, format!("P{}", out.room).as_bytes())?;
    Ok(tcp)
}

/// The billing computer's side: stays with the relay until it fails. `up` is called once the relay has accepted it.
pub(crate) fn attend(address: &str, code: &str, secret: &str, door: &Arc<Door>, up: impl Fn(), stop: impl Fn() -> bool) -> std::result::Result<(), String> {
    let (name, own) = read_code(code).ok_or("The relay's code has 20 letters and numbers. Please check it")?;
    let lost = |_| "The relay does not answer. Check the internet here, and that the relay is running".to_owned();
    let mut tcp = dial(address).map_err(lost)?;
    write_frame(&mut tcp, b"S").map_err(lost)?;
    let (mut pipe, _) = Pipe::call(tcp, &name, &key(&name, &own), secret.as_bytes()).map_err(|_| "The relay did not accept its code. Please check every letter".to_owned())?;
    pipe.patience(BEAT * 3).map_err(lost)?;
    up();
    while !stop() {
        let ask: Value = serde_json::from_slice(&pipe.receive().map_err(lost)?).map_err(|e| e.to_string())?;
        pipe.send(b"ok").map_err(lost)?;
        if let Some(ticket) = ask["ticket"].as_str() {
            let (address, ticket, door) = (address.to_owned(), ticket.to_owned(), door.clone());
            door.clone().spawn(move || {
                let mut tcp = dial(&address)?;
                write_frame(&mut tcp, format!("T{ticket}").as_bytes())?;
                door.talk(tcp)
            });
        }
    }
    Ok(())
}

struct Shop {
    /// Tells apart an old connection of the same shop that ends late.
    no: usize,
    calls: Sender<String>,
    guests: String,
}

struct Relay {
    name: String,
    key: [u8; 32],
    shops: Mutex<HashMap<String, Shop>>,
    waiting: Mutex<HashMap<String, TcpStream>>,
    count: AtomicUsize,
    open: AtomicUsize,
}

/// Runs for ever. `code` is what the billing computer must know: 20 letters like a device's code.
pub fn run_relay(port: u16, code: &str) -> std::result::Result<(), String> {
    let (name, secret) = read_code(code).ok_or("The code could not be read")?;
    let listener = TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("Port {port} could not be opened: {e}"))?;
    let relay = Arc::new(Relay { key: key(&name, &secret), name, shops: Default::default(), waiting: Default::default(), count: Default::default(), open: Default::default() });
    for tcp in listener.incoming() {
        let Ok(tcp) = tcp else {
            thread::sleep(Duration::from_millis(100));
            continue;
        };
        if relay.open.load(Relaxed) >= MOST {
            continue;
        }
        relay.open.fetch_add(1, Relaxed);
        let r = relay.clone();
        let started = thread::Builder::new().stack_size(256 << 10).spawn(move || {
            let _ = r.greet(tcp);
            r.open.fetch_sub(1, Relaxed);
        });
        if started.is_err() {
            relay.open.fetch_sub(1, Relaxed);
        }
    }
    Ok(())
}

impl Relay {
    fn greet(&self, mut tcp: TcpStream) -> Result<()> {
        tcp.set_nodelay(true)?;
        tcp.set_read_timeout(Some(HELLO))?;
        tcp.set_write_timeout(Some(HELLO))?;
        if let Some(path) = web::path(&tcp)? {
            let guests = path.strip_prefix("/q/").and_then(|p| p.split('/').next()).unwrap_or_default();
            let room = lock(&self.shops).iter().find(|s| s.1.guests == guests).map(|s| s.0.clone());
            return match room {
                Some(room) => self.phone(tcp, &room, true),
                None => away(tcp),
            };
        }
        let first = String::from_utf8(read_frame(&mut tcp, 80)?).unwrap_or_default();
        match first.split_at_checked(1) {
            Some(("S", _)) => self.shop(tcp),
            Some(("P", room)) => self.phone(tcp, room, false),
            Some(("T", ticket)) => {
                let phone = lock(&self.waiting).remove(ticket);
                phone.map_or(Ok(()), |p| join(p, tcp))
            }
            _ => Ok(()),
        }
    }

    fn shop(&self, mut tcp: TcpStream) -> Result<()> {
        if read_frame(&mut tcp, 16)? != self.name.as_bytes() {
            return Ok(());
        }
        let mut secret = Vec::new();
        let mut pipe = Pipe::answer(tcp, &self.name, &self.key, |theirs| {
            secret = theirs.to_vec();
            Vec::new()
        })?;
        // The first message has only the code in it, so somebody who recorded it could send it again. They cannot answer this.
        ask(&mut pipe, json!({}))?;
        let (calls, coming) = channel();
        let secret = String::from_utf8_lossy(&secret);
        let (room, guests) = (room(&secret), guests(&secret));
        let no = self.count.fetch_add(1, Relaxed);
        lock(&self.shops).insert(room.clone(), Shop { no, calls, guests });
        let done = loop {
            let next = match coming.recv_timeout(BEAT) {
                Ok(ticket) => json!({ "ticket": ticket }),
                Err(RecvTimeoutError::Timeout) => json!({}),
                // The same shop has connected again.
                Err(RecvTimeoutError::Disconnected) => break Ok(()),
            };
            if let Err(e) = ask(&mut pipe, next) {
                break Err(e);
            }
        };
        let mut shops = lock(&self.shops);
        if shops.get(&room).is_some_and(|s| s.no == no) {
            shops.remove(&room);
        }
        done
    }

    fn phone(&self, tcp: TcpStream, room: &str, guest: bool) -> Result<()> {
        let mut b = [0; 16];
        getrandom::fill(&mut b).map_err(|e| Error::other(e.to_string()))?;
        let ticket: String = b.iter().map(|b| format!("{b:02x}")).collect();
        let Some(calls) = lock(&self.shops).get(room).map(|s| s.calls.clone()) else { return Ok(()) };
        lock(&self.waiting).insert(ticket.clone(), tcp);
        let _ = calls.send(ticket.clone());
        thread::sleep(HELLO);
        // Nobody came for it.
        match lock(&self.waiting).remove(&ticket) {
            Some(tcp) if guest => away(tcp),
            _ => Ok(()),
        }
    }
}

/// For a customer whose restaurant is not connected.
fn away(tcp: TcpStream) -> Result<()> {
    let text = "<!DOCTYPE html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>Please order at the counter</title><body style='font:20px/1.4 system-ui;margin:0;padding:32px;background:#ffb703'><h1>Please order at the counter</h1><p>The restaurant's computer does not answer right now.</p>";
    web::serve(tcp, |_, _| Answer::Html(503, text.into()))
}

fn ask(pipe: &mut Pipe, what: Value) -> Result<()> {
    pipe.send(what.to_string().as_bytes())?;
    pipe.receive().map(|_| ())
}

/// Copies both ways until one side ends or both are quiet.
fn join(a: TcpStream, b: TcpStream) -> Result<()> {
    for t in [&a, &b] {
        t.set_read_timeout(Some(QUIET))?;
        t.set_write_timeout(Some(QUIET))?;
    }
    let (a2, b2) = (a.try_clone()?, b.try_clone()?);
    let other = thread::Builder::new().stack_size(256 << 10).spawn(move || copy(a2, b2))?;
    copy(b, a);
    let _ = other.join();
    Ok(())
}

fn copy(mut from: TcpStream, mut to: TcpStream) {
    let mut buf = vec![0; 32 << 10];
    while let Ok(n @ 1..) = from.read(&mut buf) {
        if to.write_all(&buf[..n]).is_err() {
            break;
        }
    }
    let _ = (from.shutdown(Shutdown::Both), to.shutdown(Shutdown::Both));
}
