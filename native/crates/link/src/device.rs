//! A device: sends everything to the billing computer and waits for the answer.
use crate::{
    host::{ASK, HERE},
    key,
    pipe::Pipe,
    relay::{enter, Outside},
    PORT,
};
use serde_json::{json, Value};
use std::{
    net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket},
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
        Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};

const LOST: &str = "The billing computer does not answer. Check that it is on, that BolPOS is open there, and that both are on the same Wi-Fi";
pub const REMOVED: &str = "This device was removed on the billing computer";

pub struct Link {
    name: String,
    key: [u8; 32],
    version: &'static str,
    port: u16,
    /// Typed by the person. Otherwise the billing computer is looked for.
    address: String,
    found: Mutex<Option<SocketAddr>>,
    /// The way in from outside, and when it last worked.
    outside: Mutex<Option<Outside>>,
    away: Mutex<Option<Instant>>,
    free: Mutex<Vec<Pipe>>,
    /// The last failure, so that many screens asking at once do not all wait for it.
    failed: Mutex<Option<(Instant, String)>>,
    start: u64,
    count: AtomicU64,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Link {
    pub fn new(name: &str, secret: &str, address: &str, port: u16, version: &'static str) -> Result<Link, String> {
        let mut start = [0; 8];
        getrandom::fill(&mut start).map_err(|e| e.to_string())?;
        Ok(Link {
            name: name.into(),
            key: key(name, secret),
            version,
            port,
            address: address.trim().into(),
            found: Mutex::new(None),
            outside: Mutex::new(None),
            away: Mutex::new(None),
            free: Mutex::new(Vec::new()),
            failed: Mutex::new(None),
            start: u64::from_be_bytes(start),
            count: AtomicU64::new(0),
        })
    }

    pub fn set_outside(&self, out: Option<Outside>) {
        *lock(&self.outside) = out;
    }

    /// It works through the relay now.
    pub fn is_away(&self) -> bool {
        lock(&self.away).is_some()
    }

    pub fn call(&self, cmd: &str, args: Value) -> Result<Value, String> {
        let ask = json!({ "no": format!("{:x}-{}", self.start, self.count.fetch_add(1, Relaxed)), "cmd": cmd, "args": args }).to_string();
        for _ in 0..3 {
            let waiting = lock(&self.free).pop();
            let mut pipe = match waiting {
                Some(p) => p,
                None => self.connect()?,
            };
            // A connection that broke meanwhile shows only here. Asking again with the same number is safe.
            if let Ok(answer) = pipe.send(ask.as_bytes()).and_then(|_| pipe.receive()) {
                lock(&self.free).push(pipe);
                let mut answer: Value = serde_json::from_slice(&answer).map_err(|e| e.to_string())?;
                return match answer.get("err").and_then(Value::as_str) {
                    Some(e) => Err(e.into()),
                    None => Ok(answer["ok"].take()),
                };
            }
            lock(&self.free).clear();
        }
        Err(format!("{LOST}. Look there whether the last thing was saved"))
    }

    fn connect(&self) -> Result<Pipe, String> {
        let mut failed = lock(&self.failed);
        if let Some((at, why)) = &*failed {
            if at.elapsed() < Duration::from_secs(2) {
                return Err(why.clone());
            }
        }
        let done = self.reach();
        *failed = done.as_ref().err().map(|e| (Instant::now(), e.clone()));
        done
    }

    fn reach(&self) -> Result<Pipe, String> {
        // Somebody who was outside a moment ago still is, and looking on the local network takes seconds.
        let recent = lock(&self.away).is_some_and(|t| t.elapsed() < Duration::from_secs(120));
        if recent {
            if let Ok(p) = self.from_outside() {
                return Ok(p);
            }
        }
        match self.nearby() {
            Ok(p) => {
                *lock(&self.away) = None;
                Ok(p)
            }
            Err(why) => {
                let p = self.from_outside().map_err(|e| e.unwrap_or(why))?;
                *lock(&self.away) = Some(Instant::now());
                Ok(p)
            }
        }
    }

    /// Err(None) when there is no relay.
    fn from_outside(&self) -> Result<Pipe, Option<String>> {
        let out = lock(&self.outside).clone().ok_or(None)?;
        let tcp = enter(&out).map_err(|_| Some("There is no internet, or the relay does not answer".to_owned()))?;
        // The relay hangs up when the billing computer is not there.
        self.greet(tcp).map_err(|e| Some(if e == REMOVED || e.contains("same version") { e } else { "The billing computer cannot be reached now. Check that it is on and has internet".into() }))
    }

    fn nearby(&self) -> Result<Pipe, String> {
        let known = *lock(&self.found);
        if let Some(tcp) = known.and_then(|a| TcpStream::connect_timeout(&a, Duration::from_secs(2)).ok()) {
            if let Ok(p) = self.greet(tcp) {
                return Ok(p);
            }
        }
        // The router may have given it another address since.
        *lock(&self.found) = None;
        let mut why = LOST.to_owned();
        for a in self.places() {
            if let Ok(tcp) = TcpStream::connect_timeout(&a, Duration::from_secs(2)) {
                match self.greet(tcp) {
                    Ok(p) => {
                        *lock(&self.found) = Some(a);
                        return Ok(p);
                    }
                    Err(e) => why = e,
                }
            }
        }
        Err(why)
    }

    fn places(&self) -> Vec<SocketAddr> {
        if !self.address.is_empty() {
            return (self.address.as_str(), self.port).to_socket_addrs().map(Iterator::collect).unwrap_or_default();
        }
        let look = || -> std::io::Result<Vec<IpAddr>> {
            let udp = UdpSocket::bind(("0.0.0.0", 0))?;
            udp.set_broadcast(true)?;
            udp.set_read_timeout(Some(Duration::from_millis(700)))?;
            let ask = [ASK, self.name.as_bytes()].concat();
            let mut found = Vec::new();
            for _ in 0..3 {
                udp.send_to(&ask, ("255.255.255.255", self.port))?;
                let mut buf = [0; 64];
                while let Ok((n, from)) = udp.recv_from(&mut buf) {
                    if &buf[..n] == HERE && !found.contains(&from.ip()) {
                        found.push(from.ip());
                        break;
                    }
                }
                if !found.is_empty() {
                    break;
                }
            }
            Ok(found)
        };
        look().unwrap_or_default().into_iter().map(|ip| SocketAddr::new(ip, self.port)).collect()
    }

    fn greet(&self, tcp: TcpStream) -> Result<Pipe, String> {
        let wait = Some(Duration::from_secs(5));
        let _ = (tcp.set_nodelay(true), tcp.set_read_timeout(wait), tcp.set_write_timeout(wait));
        let (pipe, theirs) = Pipe::call(tcp, &self.name, &self.key, self.version.as_bytes()).map_err(|e| match e.kind() {
            std::io::ErrorKind::InvalidData => REMOVED.to_owned(),
            std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted => "The billing computer did not accept this code. Please check every letter".into(),
            _ => LOST.to_owned(),
        })?;
        if theirs != self.version.as_bytes() {
            return Err(format!("The billing computer has BolPOS {}, and this one has {}. Install the same version on both", String::from_utf8_lossy(&theirs), self.version));
        }
        pipe.patience(Duration::from_secs(30)).map_err(|e| e.to_string())?;
        Ok(pipe)
    }
}

/// This computer's address on the local network, to type on a device that does not find it.
pub fn my_address() -> Option<String> {
    let udp = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    udp.connect(("192.0.2.1", PORT)).ok()?; // sends nothing, only chooses the network
    udp.local_addr().ok().map(|a| a.ip().to_string())
}
