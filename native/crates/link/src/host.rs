//! The billing computer: answers the devices that were added to it.
use crate::{
    key,
    pipe::{read_frame, write_frame, Pipe},
};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    io::Read,
    net::{Shutdown, TcpListener, TcpStream, UdpSocket},
    sync::{
        atomic::{AtomicUsize, Ordering::Relaxed},
        Arc, Mutex, OnceLock,
    },
    thread,
    time::Duration,
};

pub(crate) const ASK: &[u8] = b"BolPOS?";
pub(crate) const HERE: &[u8] = b"BolPOS!";
/// Sent in the open when the device is not on the list. It only changes the message shown there.
pub(crate) const UNKNOWN: &[u8] = b"?";
const MOST: usize = 64;

pub trait Service: Send + Sync + 'static {
    /// The secret of a device, if it is on the list.
    fn secret(&self, device: &str) -> Option<String>;
    /// Does one thing for a device. This must check again whether the device is on the list, and what it may do.
    fn call(&self, device: &str, cmd: &str, args: Value) -> Result<Value, String>;
}

/// The last answers. When the network broke before the answer arrived, the device asks again with the same number
/// and gets the same answer, instead of the thing being done twice.
type Answers = Mutex<VecDeque<(String, Arc<OnceLock<Vec<u8>>>)>>;

pub fn serve(port: u16, version: &'static str, service: Arc<dyn Service>) -> Result<(), String> {
    let busy = |e: std::io::Error| format!("Other devices cannot connect, because the network could not be opened: {e}");
    let tcp = TcpListener::bind(("0.0.0.0", port)).map_err(busy)?;
    // Without this one the devices need the address typed in, so it may fail.
    if let Ok(udp) = UdpSocket::bind(("0.0.0.0", port)) {
        let service = service.clone();
        thread::spawn(move || be_found(udp, service));
    }
    let answers: Arc<Answers> = Default::default();
    let open = Arc::new(AtomicUsize::new(0));
    thread::spawn(move || {
        for tcp in tcp.incoming() {
            let Ok(tcp) = tcp else {
                thread::sleep(Duration::from_millis(100));
                continue;
            };
            if open.load(Relaxed) >= MOST {
                continue;
            }
            open.fetch_add(1, Relaxed);
            let (service, answers, open) = (service.clone(), answers.clone(), open.clone());
            thread::spawn(move || {
                let _ = talk(tcp, version, &*service, &answers);
                open.fetch_sub(1, Relaxed);
            });
        }
    });
    Ok(())
}

fn be_found(udp: UdpSocket, service: Arc<dyn Service>) {
    let mut buf = [0; 64];
    loop {
        match udp.recv_from(&mut buf) {
            Ok((n, from)) => {
                let name = buf[..n].strip_prefix(ASK).and_then(|n| std::str::from_utf8(n).ok());
                if name.is_some_and(|n| service.secret(n).is_some()) {
                    let _ = udp.send_to(HERE, from);
                }
            }
            Err(_) => thread::sleep(Duration::from_millis(100)), // Windows reports here that an earlier reply did not arrive
        }
    }
}

fn talk(mut tcp: TcpStream, version: &str, service: &dyn Service, answers: &Answers) -> std::io::Result<()> {
    tcp.set_nodelay(true)?;
    tcp.set_read_timeout(Some(Duration::from_secs(5)))?;
    tcp.set_write_timeout(Some(Duration::from_secs(5)))?;
    let device = String::from_utf8_lossy(&read_frame(&mut tcp, 16)?).into_owned();
    let Some(secret) = service.secret(&device) else {
        write_frame(&mut tcp, UNKNOWN)?;
        // Windows throws the answer away when a connection is closed with something still unread, so that is read first.
        tcp.shutdown(Shutdown::Write)?;
        std::io::copy(&mut tcp.take(65_536), &mut std::io::sink())?;
        return Ok(());
    };
    let mut fits = false;
    let mut pipe = Pipe::answer(tcp, &device, &key(&device, &secret), |theirs| {
        fits = theirs == version.as_bytes();
        version.as_bytes().to_vec()
    })?;
    if !fits {
        return Ok(());
    }
    pipe.patience(Duration::from_secs(90))?;
    loop {
        let ask: Value = serde_json::from_slice(&pipe.receive()?)?;
        let number = format!("{device} {}", ask["no"].as_str().unwrap_or_default());
        let answer = {
            let mut all = answers.lock().unwrap_or_else(|e| e.into_inner());
            match all.iter().find(|a| a.0 == number) {
                Some(a) => a.1.clone(),
                None => {
                    let new = Arc::new(OnceLock::new());
                    all.push_back((number, new.clone()));
                    if all.len() > 256 {
                        all.pop_front();
                    }
                    new
                }
            }
        };
        // Asked again while it is still being done: this waits for the first one.
        let bytes = answer.get_or_init(|| {
            let done = service.call(&device, ask["cmd"].as_str().unwrap_or_default(), ask["args"].clone());
            match done {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            }
            .to_string()
            .into_bytes()
        });
        pipe.send(bytes)?;
    }
}
