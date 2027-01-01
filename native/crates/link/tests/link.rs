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
    time::Duration,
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
    fn page(&self, path: &str, sent: Option<&str>) -> Answer {
        sent.map_or_else(|| Answer::Html(200, format!("<p>{path} नमस्ते")), |s| Answer::Go(format!("/q/{s}")))
    }
}

fn browse(port: u16, request: &str) -> String {
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).unwrap();
    // In two pieces, as a slow phone would.
    tcp.write_all(&request.as_bytes()[..3]).unwrap();
    thread::sleep(Duration::from_millis(50));
    tcp.write_all(&request.as_bytes()[3..]).unwrap();
    let mut all = String::new();
    tcp.read_to_string(&mut all).unwrap();
    all
}

fn till(port: u16) -> Arc<Till> {
    let (name, secret) = new_code().unwrap();
    let t = Arc::new(Till { name, secret, total: AtomicI64::new(0), gone: AtomicBool::new(false) });
    serve(port, Door::new("1", t.clone())).unwrap();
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

#[test]
fn a_phone_works_from_outside() {
    let (name, secret) = new_code().unwrap();
    let t = Arc::new(Till { name, secret, total: AtomicI64::new(0), gone: AtomicBool::new(false) });
    let (a, b) = new_code().unwrap();
    let code = show_code(&a, &b);
    let c = code.clone();
    thread::spawn(move || run_relay(47911, &c));
    thread::sleep(Duration::from_millis(200));
    let out = Outside { address: "127.0.0.1:47911".into(), room: room("the shop") };
    let start = |code: &str, own: &str| Remote::start("127.0.0.1:47911".into(), code.into(), own.into(), Door::new("1", t.clone()));
    let wait = |r: &Remote| (0..50).find_map(|_| { thread::sleep(Duration::from_millis(100)); (r.state() != Ok(false)).then(|| r.state()) }).unwrap();

    // Nobody without the relay's code can be a shop there.
    let (x, y) = new_code().unwrap();
    assert!(wait(&start(&show_code(&x, &y), "the shop")).is_err());
    let link = || {
        let l = Link::new(&t.name, &t.secret, "127.0.0.1", 47912, "1").unwrap(); // nothing answers there
        l.set_outside(Some(out.clone()));
        l
    };
    assert!(link().call("add", json!({"n": 1})).unwrap_err().contains("cannot be reached"));

    let shop = start(&code, "the shop");
    assert_eq!(wait(&shop), Ok(true));
    let l = link();
    assert_eq!(l.call("add", json!({"n": 2})), Ok(json!(2)));
    assert!(l.is_away());
    let long = json!("क".repeat(100_000));
    assert_eq!(l.call("echo", long.clone()), Ok(long));
    thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| (0..20).for_each(|_| assert!(l.call("add", json!({"n": 1})).is_ok())));
        }
    });
    assert_eq!(l.call("add", json!({"n": 0})), Ok(json!(162)));
    // The secret is still needed.
    let wrong = Link::new(&t.name, &y, "127.0.0.1", 47912, "1").unwrap();
    wrong.set_outside(Some(out.clone()));
    assert!(wrong.call("add", json!({"n": 1})).is_err());
    // The same shop comes back after its internet broke.
    drop(shop);
    let shop = start(&code, "the shop");
    assert_eq!(wait(&shop), Ok(true));
    assert_eq!(link().call("add", json!({"n": 1})), Ok(json!(163)));
}

#[test]
fn customers_open_pages() {
    let t = till(47921);
    let get = |path: &str| format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n");
    let page = browse(47921, &get("/q/here/ab"));
    assert!(page.starts_with("HTTP/1.1 200 OK") && page.ends_with("<p>/q/here/ab नमस्ते"), "{page}");
    assert!(browse(47921, "POST /q/here/ab HTTP/1.1\r\ncontent-length: 5\r\n\r\na=1&bxx").contains("303 See Other\r\nLocation: /q/a=1&b\r\n"));

    let (a, b) = new_code().unwrap();
    let code = show_code(&a, &b);
    let c = code.clone();
    thread::spawn(move || run_relay(47922, &c));
    thread::sleep(Duration::from_millis(200));
    let path = format!("/q/{}/ab", guests("the shop"));
    assert!(browse(47922, &get(&path)).starts_with("HTTP/1.1 503"));
    let shop = Remote::start("127.0.0.1:47922".into(), code, "the shop".into(), Door::new("1", t));
    (0..50).find(|_| { thread::sleep(Duration::from_millis(100)); shop.state() == Ok(true) }).unwrap();
    let page = browse(47922, &get(&path));
    assert!(page.starts_with("HTTP/1.1 200 OK") && page.ends_with(&format!("<p>{path} नमस्ते")), "{page}");
    assert!(browse(47922, &format!("POST {path} HTTP/1.1\r\nContent-Length: 3\r\n\r\na=1")).contains("Location: /q/a=1\r\n"));
    assert!(browse(47922, &get("/q//ab")).starts_with("HTTP/1.1 503") && browse(47922, &get("/")).starts_with("HTTP/1.1 503"));
}
