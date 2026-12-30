//! Sends slips straight to a thermal printer, without the system print window.
//!
//! A slip arrives as a picture, one bit for each dot. So Hindi and ₹ print the same on every printer that
//! understands ESC/POS, which nearly all 58 mm and 80 mm printers do.
use std::{io::Write, net::{TcpStream, ToSocketAddrs}, time::Duration};

/// The printer's own commands for one slip: start, the picture in strips, feed, cut.
/// `bits` has `dots / 8` bytes for each line, and 1 is black.
pub fn slip(dots: usize, bits: &[u8]) -> Result<Vec<u8>, String> {
    let wide = dots / 8;
    if wide == 0 || dots % 8 != 0 || bits.is_empty() || bits.len() % wide != 0 {
        return Err("The slip could not be drawn".into());
    }
    let mut out = b"\x1b@".to_vec();
    // Cheap printers have little memory, so the picture goes in short strips.
    for strip in bits.chunks(wide * 128) {
        let lines = strip.len() / wide;
        out.extend([0x1d, b'v', b'0', 0, wide as u8, (wide >> 8) as u8, lines as u8, (lines >> 8) as u8]);
        out.extend(strip);
    }
    out.extend(b"\x1bd\x03\x1dVB\0");
    Ok(out)
}

/// `printer` is `net <address>` for a network printer, or `name <printer>` for one installed on this computer.
pub fn send(printer: &str, data: &[u8]) -> Result<(), String> {
    match printer.split_once(' ') {
        Some(("net", to)) => network(to.trim(), data),
        Some(("name", name)) => installed(name, data),
        _ => Err("Choose a printer in Settings first".into()),
    }
}

fn network(to: &str, data: &[u8]) -> Result<(), String> {
    let wait = Duration::from_secs(4);
    let fail = |_| format!("The printer at {to} did not answer. Check that it is on and connected");
    let full = if to.contains(':') { to.to_owned() } else { format!("{to}:9100") };
    let at = full.to_socket_addrs().ok().and_then(|mut a| a.next()).ok_or_else(|| format!("“{to}” is not a printer address"))?;
    let mut s = TcpStream::connect_timeout(&at, wait).map_err(fail)?;
    s.set_write_timeout(Some(wait)).map_err(fail)?;
    s.write_all(data).and_then(|_| s.flush()).map_err(fail)
}

#[cfg(windows)]
mod system {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Graphics::Printing::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    pub fn names() -> Vec<String> {
        let (mut need, mut count) = (0u32, 0u32);
        // SAFETY: the first call only asks for the size. The second gets a buffer of that size, aligned for the
        // structs, and Windows reports how many it wrote. The names point into the same buffer, which is still alive.
        unsafe {
            let which = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
            EnumPrintersW(which, null(), 4, null_mut(), 0, &mut need, &mut count);
            let mut buf = vec![0u64; (need as usize).div_ceil(8)];
            if need == 0 || EnumPrintersW(which, null(), 4, buf.as_mut_ptr().cast(), need, &mut need, &mut count) == 0 {
                return vec![];
            }
            std::slice::from_raw_parts(buf.as_ptr().cast::<PRINTER_INFO_4W>(), count as usize)
                .iter()
                .filter(|p| !p.pPrinterName.is_null())
                .map(|p| {
                    let len = (0..).take_while(|i| *p.pPrinterName.add(*i) != 0).count();
                    String::from_utf16_lossy(std::slice::from_raw_parts(p.pPrinterName, len))
                })
                .collect()
        }
    }

    pub fn print(name: &str, data: &[u8]) -> bool {
        let (name, mut title, mut raw) = (wide(name), wide("BolPOS"), wide("RAW"));
        let mut h = Default::default();
        // SAFETY: every pointer is to a local that outlives the calls, strings end in 0, and the handle is closed once.
        unsafe {
            if OpenPrinterW(name.as_ptr(), &mut h, null()) == 0 {
                return false;
            }
            let doc = DOC_INFO_1W { pDocName: title.as_mut_ptr(), pOutputFile: null_mut(), pDatatype: raw.as_mut_ptr() };
            let mut ok = false;
            if StartDocPrinterW(h, 1, &doc) != 0 {
                let mut sent = 0u32;
                ok = StartPagePrinter(h) != 0 && WritePrinter(h, data.as_ptr().cast(), data.len() as u32, &mut sent) != 0 && sent as usize == data.len();
                EndPagePrinter(h);
                ok &= EndDocPrinter(h) != 0;
            }
            ClosePrinter(h);
            ok
        }
    }
}

#[cfg(not(windows))]
mod system {
    use std::{io::Write, process::{Command, Stdio}};

    pub fn names() -> Vec<String> {
        let out = Command::new("lpstat").arg("-e").output();
        out.map(|o| String::from_utf8_lossy(&o.stdout).lines().map(str::to_owned).collect()).unwrap_or_default()
    }

    pub fn print(name: &str, data: &[u8]) -> bool {
        let Ok(mut lp) = Command::new("lp").args(["-o", "raw", "-d", name]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn() else { return false };
        let sent = lp.stdin.take().is_some_and(|mut i| i.write_all(data).is_ok());
        lp.wait().is_ok_and(|s| s.success()) && sent
    }
}

/// Printers installed on this computer, by USB, Bluetooth or a share.
pub fn names() -> Vec<String> {
    system::names()
}

fn installed(name: &str, data: &[u8]) -> Result<(), String> {
    if system::print(name, data) { Ok(()) } else { Err(format!("“{name}” did not take the slip. Check that it is on and connected")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn a_slip_reaches_a_network_printer() {
        let printer = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = format!("net {}", printer.local_addr().unwrap());
        let got = std::thread::spawn(move || {
            let mut b = Vec::new();
            printer.accept().unwrap().0.read_to_end(&mut b).unwrap();
            b
        });
        let data = slip(16, &[0xAB; 2 * 130]).unwrap();
        send(&to, &data).unwrap();
        assert_eq!(got.join().unwrap(), data);
        // 130 lines are one strip of 128 and one of 2
        assert_eq!(data[..10], [0x1b, b'@', 0x1d, b'v', b'0', 0, 2, 0, 128, 0]);
        assert_eq!(data[10 + 256..][..8], [0x1d, b'v', b'0', 0, 2, 0, 2, 0]);
        assert!(slip(16, &[1, 2, 3]).is_err() && slip(12, &[1]).is_err());
    }

    #[test]
    fn says_what_is_wrong() {
        assert!(send("", b"x").unwrap_err().contains("Settings"));
        assert!(send("net nonsense address", b"x").unwrap_err().contains("not a printer address"));
        assert!(send("net 127.0.0.1:1", b"x").unwrap_err().contains("did not answer"));
        assert!(send("name No such printer", b"x").unwrap_err().contains("No such printer"));
    }

    /// Set BOLPOS_TEST_PRINTER to an installed printer whose port is the file in BOLPOS_TEST_PRINTED.
    #[test]
    fn a_slip_reaches_an_installed_printer() {
        let (Ok(name), Ok(file)) = (std::env::var("BOLPOS_TEST_PRINTER"), std::env::var("BOLPOS_TEST_PRINTED")) else { return };
        assert!(names().contains(&name), "{:?}", names());
        let data = slip(576, &[0x5A; 72 * 300]).unwrap();
        send(&format!("name {name}"), &data).unwrap();
        for _ in 0..40 {
            if std::fs::read(&file).is_ok_and(|b| b == data) {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        panic!("the printer got {:?} bytes, not {}", std::fs::read(&file).map(|b| b.len()), data.len());
    }
}
