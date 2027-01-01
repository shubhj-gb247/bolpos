//! The link between the billing computer and the other devices of the restaurant, on the local network.
//!
//! A device is added on the billing computer, which shows a code of 20 letters and figures: 4 name the device,
//! 16 are its secret. Everything goes through the Noise protocol (NNpsk0, X25519, ChaCha20-Poly1305) keyed with that
//! secret, so nobody else on the Wi-Fi can read, change or repeat it. Nothing goes over the internet.
mod device;
mod host;
mod pipe;
mod relay;
pub mod saved;
mod web;

pub use device::{my_address, Link, REMOVED};
pub use host::{serve, Door, Remote, Service};
pub use relay::{guests, room, run_relay, Outside, RELAY_PORT};

pub use web::Answer;

use sha2::{Digest, Sha256};

pub const PORT: u16 = 47821;
/// No I, L, O or U, which are misread.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const NAME: usize = 4;
const CODE: usize = 20;

/// A new code: (the device's name in it, its secret).
pub fn new_code() -> Result<(String, String), String> {
    let mut b = [0u8; CODE];
    getrandom::fill(&mut b).map_err(|e| format!("This computer could not make a code: {e}"))?;
    let all: String = b.iter().map(|b| LETTERS[(b % 32) as usize] as char).collect();
    Ok((all[..NAME].into(), all[NAME..].into()))
}

/// The code as it is shown, in groups of four.
pub fn show_code(name: &str, secret: &str) -> String {
    format!("{name}{secret}").as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-")
}

/// Reads a typed code. Small letters, spaces and dashes do not matter.
pub fn read_code(typed: &str) -> Option<(String, String)> {
    let code: String = typed
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| match c {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect();
    (code.len() == CODE && code.bytes().all(|b| LETTERS.contains(&b))).then(|| (code[..NAME].into(), code[NAME..].into()))
}

fn key(name: &str, secret: &str) -> [u8; 32] {
    Sha256::digest(format!("BolPOS link 1/{name}/{secret}")).into()
}
