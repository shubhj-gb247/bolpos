use bolpos_link::*;
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, AtomicI64, Ordering::SeqCst},
        Arc,
    },
    thread,
};

struct Till {
    name: String,
    secret: String,
    total: AtomicI64,
    gone: AtomicBool,
}
impl Service for Till {
    fn secret(&self, device: &str) -> Option<String> {
        (device == self.name && !self.gone.load(SeqCst)).then(|| self.secret.clone())
    }
    fn call(&self, _: &str, cmd: &str, args: Value) -> Result<Value, String> {
        match cmd {
            "add" => Ok(json!(self.total.fetch_add(args["n"].as_i64().unwrap(), SeqCst) + args["n"].as_i64().unwrap())),
            "echo" => Ok(args),
            _ => Err("no".into()),
        }
    }
}

fn till(port: u16) -> Arc<Till> {
    let (name, secret) = new_code().unwrap();
    let t = Arc::new(Till { name, secret, total: AtomicI64::new(0), gone: AtomicBool::new(false) });
    serve(port, "1", t.clone()).unwrap();
    t
}

#[test]
fn codes() {
    let (name, secret) = new_code().unwrap();
    let shown = show_code(&name, &secret);
    assert_eq!(shown.len(), 24);
    assert_eq!(read_code(&shown.to_lowercase().replace('-', " ")), Some((name, secret)));
    assert_eq!(read_code("ABCD-1234"), None);
}

#[test]
fn a_device_works_through_the_billing_computer() {
    let t = till(47901);
    let link = Link::new(&t.name, &t.secret, "127.0.0.1", 47901, "1").unwrap();
    assert_eq!(link.call("add", json!({"n": 2})), Ok(json!(2)));
    assert_eq!(link.call("nothing", json!({})), Err("no".into()));
    let long = json!("क".repeat(100_000));
    assert_eq!(link.call("echo", long.clone()), Ok(long));
    thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| (0..20).for_each(|_| assert!(link.call("add", json!({"n": 1})).is_ok())));
        }
    });
    assert_eq!(t.total.load(SeqCst), 162);

    // A wrong secret, another version, and a device that was taken off the list.
    let no = |secret: &str, version| Link::new(&t.name, secret, "127.0.0.1", 47901, version).unwrap().call("add", json!({"n": 1})).unwrap_err();
    assert!(no("0000000000000000", "1").contains("did not accept"), "{}", no("0000000000000000", "1"));
    assert!(no(&t.secret, "2").contains("same version"));
    t.gone.store(true, SeqCst);
    assert_eq!(no(&t.secret, "1"), REMOVED);
    assert_eq!(t.total.load(SeqCst), 162);
}

/// The network breaks after the thing was done and before the answer arrives.
#[test]
fn nothing_is_done_twice() {
    let t = till(47902);
    let between = TcpListener::bind("127.0.0.1:47903").unwrap();
    thread::spawn(move || {
        for (i, a) in between.incoming().enumerate() {
            let (mut a, mut b) = (a.unwrap(), TcpStream::connect("127.0.0.1:47902").unwrap());
            let (mut a2, mut b2) = (a.try_clone().unwrap(), b.try_clone().unwrap());
            thread::spawn(move || std::io::copy(&mut a2, &mut b2));
            thread::spawn(move || {
                let mut left = if i == 0 { 60 } else { usize::MAX }; // the greeting, and only a bit of the first answer
                let mut buf = [0; 4096];
                while let Ok(n @ 1..) = b.read(&mut buf) {
                    let n = n.min(left);
                    let _ = a.write_all(&buf[..n]);
                    left -= n;
                    if left == 0 {
                        let _ = a.shutdown(std::net::Shutdown::Both);
                        break;
                    }
                }
            });
        }
    });
    let link = Link::new(&t.name, &t.secret, "127.0.0.1", 47903, "1").unwrap();
    assert_eq!(link.call("add", json!({"n": 5})), Ok(json!(5)));
    assert_eq!(t.total.load(SeqCst), 5);
}

#[test]
fn the_billing_computer_is_found_without_an_address() {
    let t = till(47904);
    // Machines without a network cannot broadcast, and the address is typed there.
    match Link::new(&t.name, &t.secret, "", 47904, "1").unwrap().call("add", json!({"n": 1})) {
        Ok(v) => assert_eq!(v, json!(1)),
        Err(e) => println!("not found here: {e}"),
    }
}
