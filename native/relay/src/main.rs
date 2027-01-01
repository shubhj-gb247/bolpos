//! Runs on a small server on the internet, so that the owner's phone reaches the billing computer from anywhere.
//! It keeps no data except its own code, in the file `bolpos-relay.code` where it is started.
use bolpos_link::{new_code, read_code, run_relay, show_code, RELAY_PORT};
use std::{env, fs, io::ErrorKind, process::exit};

const FILE: &str = "bolpos-relay.code";

fn code() -> Result<String, String> {
    match fs::read_to_string(FILE) {
        Ok(c) if read_code(&c).is_some() => Ok(c.trim().to_owned()),
        Ok(_) => Err(format!("{FILE} does not hold a code. Delete it to get a new one")),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let (name, secret) = new_code()?;
            let code = show_code(&name, &secret);
            fs::write(FILE, &code).map_err(|e| format!("{FILE} could not be written: {e}"))?;
            #[cfg(unix)]
            let _ = fs::set_permissions(FILE, std::os::unix::fs::PermissionsExt::from_mode(0o600));
            Ok(code)
        }
        Err(e) => Err(format!("{FILE} could not be read: {e}")),
    }
}

fn main() {
    let port = env::args().nth(1).or_else(|| env::var("PORT").ok()).and_then(|p| p.parse().ok()).unwrap_or(RELAY_PORT);
    let done = code().and_then(|code| {
        println!("BolPOS relay {} on port {port}\nType this code in BolPOS, Settings, Other computers and phones:\n\n    {code}\n", env!("CARGO_PKG_VERSION"));
        run_relay(port, &code)
    });
    if let Err(e) = done {
        eprintln!("{e}");
        exit(1);
    }
}
