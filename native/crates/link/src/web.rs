//! Web pages for customers' phones, on the same port as the devices. A device starts with the length of a short
//! frame, a browser with "GET " or "POST", so the first bytes tell them apart.
use std::{
    io::{Error, Read, Result, Write},
    net::{Shutdown, TcpStream},
    thread,
    time::{Duration, Instant},
};

const HEAD: usize = 8 << 10;
const BODY: usize = 16 << 10;
/// All of a request must be here by then, however slowly it comes.
const PATIENCE: Duration = Duration::from_secs(10);

pub enum Answer {
    Html(u16, String),
    /// The browser asks for this address next.
    Go(String),
}

fn is_web(start: &[u8]) -> bool {
    start.starts_with(b"GET ") || start.starts_with(b"POST")
}

/// The path when a browser is calling. Nothing is taken off the connection.
pub(crate) fn path(tcp: &TcpStream) -> Result<Option<String>> {
    let until = Instant::now() + PATIENCE;
    let mut buf = [0; 512];
    loop {
        let n = tcp.peek(&mut buf)?;
        if n == 0 || (n >= 4 && !is_web(&buf)) {
            return Ok(None);
        }
        if let Some(end) = buf[..n].iter().position(|b| *b == b'\n').filter(|_| n >= 4) {
            let line = String::from_utf8_lossy(&buf[..end]).into_owned();
            return Ok(Some(line.split(' ').nth(1).unwrap_or_default().to_owned()));
        }
        if n == buf.len() || Instant::now() > until {
            return Err(Error::other("no request"));
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Reads one request, answers it and closes. `answer` gets the path and, for a sent form, its text.
pub(crate) fn serve(mut tcp: TcpStream, answer: impl FnOnce(&str, Option<&str>) -> Answer) -> Result<()> {
    tcp.set_read_timeout(Some(Duration::from_secs(5)))?;
    tcp.set_write_timeout(Some(PATIENCE))?;
    let until = Instant::now() + PATIENCE;
    let mut all = Vec::new();
    let mut buf = [0; 4096];
    let mut more = |all: &mut Vec<u8>| -> Result<()> {
        let n = tcp.read(&mut buf)?;
        if n == 0 || Instant::now() > until {
            return Err(Error::other("no request"));
        }
        all.extend(&buf[..n]);
        Ok(())
    };
    let head = loop {
        if let Some(i) = all.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if all.len() > HEAD {
            return Err(Error::other("too long"));
        }
        more(&mut all)?;
    };
    let text = String::from_utf8_lossy(&all[..head]).into_owned();
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (method, path) = (first.next().unwrap_or_default(), first.next().unwrap_or_default());
    let length = lines.filter_map(|l| l.split_once(':')).find(|h| h.0.eq_ignore_ascii_case("content-length")).and_then(|h| h.1.trim().parse::<usize>().ok()).unwrap_or(0);
    if length > BODY {
        return Err(Error::other("too long"));
    }
    while all.len() < head + 4 + length {
        more(&mut all)?;
    }
    let body = String::from_utf8_lossy(&all[head + 4..head + 4 + length]).into_owned();
    reply(tcp, answer(path, (method == "POST").then_some(body.as_str())))
}

pub(crate) fn reply(mut tcp: TcpStream, answer: Answer) -> Result<()> {
    let (status, extra, body) = match answer {
        Answer::Html(200, b) => ("200 OK", String::new(), b),
        Answer::Html(404, b) => ("404 Not Found", String::new(), b),
        Answer::Html(_, b) => ("503 Service Unavailable", String::new(), b),
        // Only what this program made itself goes in here, but a line break would start a new header.
        Answer::Go(to) => ("303 See Other", format!("Location: {}\r\n", to.replace(['\r', '\n'], "")), String::new()),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\n{extra}Content-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n",
        body.len()
    );
    tcp.write_all(head.as_bytes())?;
    tcp.write_all(body.as_bytes())?;
    // Closing with something unread would throw the answer away.
    tcp.shutdown(Shutdown::Write)?;
    std::io::copy(&mut tcp.take(65_536), &mut std::io::sink()).map(|_| ())
}
