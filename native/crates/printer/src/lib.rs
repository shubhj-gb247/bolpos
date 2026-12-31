//! Sends slips straight to a thermal printer, without the system print window.
//!
//! A slip arrives as a picture, one bit for each dot. So Hindi and ₹ print the same on every printer that
//! understands ESC/POS, which nearly all 58 mm and 80 mm printers do.
use std::{io::{Read, Write}, net::{TcpStream, ToSocketAddrs}, time::Duration};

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
    // Many printers tell how they are when asked. One that does not answer is taken to be fine.
    let _ = s.set_read_timeout(Some(Duration::from_millis(400)));
    for (ask, wrong) in ASK {
        let mut answer = [0u8];
        if s.write_all(&[0x10, 0x04, ask]).is_err() || s.read_exact(&mut answer).is_err() {
            break;
        }
        if let Some(why) = trouble(answer[0], wrong) {
            return Err(format!("The printer {why}"));
        }
    }
    s.write_all(data).and_then(|_| s.flush()).map_err(fail)
}

type Wrong = &'static [(u8, &'static str)];

/// ESC/POS status questions, and which bits of the answer mean trouble. The first question also shows whether the printer answers at all.
const ASK: [(u8, Wrong); 3] = [(2, &[(0x04, "is open. Close its cover"), (0x20, "has no paper")]), (4, &[(0x60, "has no paper")]), (1, &[(0x08, "is not ready")])];

fn trouble(answer: u8, wrong: Wrong) -> Option<&'static str> {
    // Every real answer has these bits set this way. Anything else is not an answer to the question.
    (answer & 0x93 == 0x12).then(|| wrong.iter().find(|(bit, _)| answer & bit != 0)).flatten().map(|w| w.1)
}

#[cfg(windows)]
mod system {
    use std::{ptr::{null, null_mut}, time::Duration};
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

    /// Windows takes a slip even when the printer is off or out of paper, so this watches it for a few seconds.
    /// A slip that is stuck is taken back, so that printing it again does not give two.
    unsafe fn printed(h: PRINTER_HANDLE, job: u32) -> bool {
        const STUCK: u32 = JOB_STATUS_ERROR | JOB_STATUS_OFFLINE | JOB_STATUS_PAPEROUT | JOB_STATUS_BLOCKED_DEVQ | JOB_STATUS_USER_INTERVENTION;
        for turn in 0..16 {
            let mut need = 0u32;
            // SAFETY: the same two steps as in `names`, with buffers that are large enough and aligned.
            unsafe {
                GetJobW(h, job, 1, null_mut(), 0, &mut need);
                let mut buf = vec![0u64; (need as usize).div_ceil(8)];
                if need == 0 || GetJobW(h, job, 1, buf.as_mut_ptr().cast(), need, &mut need) == 0 {
                    return true; // printed and gone
                }
                let status = (*buf.as_ptr().cast::<JOB_INFO_1W>()).Status;
                if status & (JOB_STATUS_PRINTED | JOB_STATUS_COMPLETE) != 0 {
                    return true;
                }
                // The last look: still waiting, on a printer that Windows knows is off.
                if status & STUCK != 0 || (turn == 15 && status & JOB_STATUS_PRINTING == 0 && offline(h)) {
                    SetJobW(h, job, 0, null_mut(), JOB_CONTROL_DELETE);
                    return false;
                }
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        true
    }

    unsafe fn offline(h: PRINTER_HANDLE) -> bool {
        let mut need = 0u32;
        // SAFETY: as above.
        unsafe {
            GetPrinterW(h, 2, null_mut(), 0, &mut need);
            let mut buf = vec![0u64; (need as usize).div_ceil(8)];
            if need == 0 || GetPrinterW(h, 2, buf.as_mut_ptr().cast(), need, &mut need) == 0 {
                return false;
            }
            let p = &*buf.as_ptr().cast::<PRINTER_INFO_2W>();
            p.Attributes & PRINTER_ATTRIBUTE_WORK_OFFLINE != 0 || p.Status & (PRINTER_STATUS_OFFLINE | PRINTER_STATUS_PAPER_OUT | PRINTER_STATUS_ERROR | PRINTER_STATUS_DOOR_OPEN) != 0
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
            let job = StartDocPrinterW(h, 1, &doc);
            if job != 0 {
                let mut sent = 0u32;
                ok = StartPagePrinter(h) != 0 && WritePrinter(h, data.as_ptr().cast(), data.len() as u32, &mut sent) != 0 && sent as usize == data.len();
                EndPagePrinter(h);
                ok &= EndDocPrinter(h) != 0 && printed(h, job);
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
    if system::print(name, data) { Ok(()) } else { Err(format!("“{name}” did not take the slip. Check that it is on, has paper and is connected")) }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let got = got.join().unwrap();
        assert_eq!(got[..3], [0x10, 0x04, 2]); // asked first, and printed although nothing answered
        assert_eq!(got[3..], data);
        // 130 lines are one strip of 128 and one of 2
        assert_eq!(data[..10], [0x1b, b'@', 0x1d, b'v', b'0', 0, 2, 0, 128, 0]);
        assert_eq!(data[10 + 256..][..8], [0x1d, b'v', b'0', 0, 2, 0, 2, 0]);
        assert!(slip(16, &[1, 2, 3]).is_err() && slip(12, &[1]).is_err());
    }

    #[test]
    fn a_printer_without_paper_gets_no_slip() {
        let printer = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = format!("net {}", printer.local_addr().unwrap());
        let got = std::thread::spawn(move || {
            let (mut s, mut b) = (printer.accept().unwrap().0, [0u8; 3]);
            s.read_exact(&mut b).unwrap();
            s.write_all(&[0x32]).unwrap();
            let mut rest = Vec::new();
            s.read_to_end(&mut rest).unwrap();
            rest
        });
        assert!(send(&to, b"slip").unwrap_err().contains("no paper"));
        assert!(got.join().unwrap().is_empty());
        assert_eq!((trouble(0x12, ASK[0].1), trouble(0x16, ASK[0].1).is_some(), trouble(0xff, ASK[0].1)), (None, true, None));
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
