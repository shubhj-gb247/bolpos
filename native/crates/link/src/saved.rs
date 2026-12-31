//! The connection to a billing computer, kept in a file next to the app's own data.
use crate::{read_code, Link, PORT};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn file(dir: &Path) -> PathBuf {
    dir.join("link.json")
}

/// The saved connection and what this device is for. None when it is not connected.
pub fn load(dir: &Path, version: &'static str) -> Result<Option<(Link, Value)>, String> {
    let saved: Value = match std::fs::read(file(dir)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("The saved connection could not be read: {e}"))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("The saved connection could not be read: {e}")),
    };
    let (name, secret) = saved["code"].as_str().and_then(read_code).ok_or("The saved connection to the billing computer could not be read")?;
    let link = Link::new(&name, &secret, saved["address"].as_str().unwrap_or_default(), PORT, version)?;
    Ok(Some((link, saved["role"].clone())))
}

/// Tries the code, and keeps it when the billing computer answers and `fits` accepts what the code is for.
pub fn connect(dir: &Path, code: &str, address: &str, version: &'static str, fits: impl FnOnce(&Value) -> Result<(), String>) -> Result<(), String> {
    let (name, secret) = read_code(code).ok_or("The code has 20 letters and numbers. Please check it")?;
    let link = Link::new(&name, &secret, address, PORT, version)?;
    let role = link.call("role", json!({}))?;
    fits(&role)?;
    let saved = json!({ "code": format!("{name}{secret}"), "address": address.trim(), "role": role });
    std::fs::write(file(dir), saved.to_string()).map_err(|e| format!("The connection could not be saved: {e}"))?;
    // From now on the code of an owner's phone is not shown any more.
    link.call("used", json!({})).map(|_| ())
}

/// The billing computer changed what this device is for.
pub fn set_role(dir: &Path, role: &Value) -> Result<(), String> {
    let bad = |e: String| format!("The connection could not be saved: {e}");
    let mut saved: Value = serde_json::from_slice(&std::fs::read(file(dir)).map_err(|e| bad(e.to_string()))?).map_err(|e| bad(e.to_string()))?;
    saved["role"] = role.clone();
    std::fs::write(file(dir), saved.to_string()).map_err(|e| bad(e.to_string()))
}

pub fn disconnect(dir: &Path) -> Result<(), String> {
    std::fs::remove_file(file(dir)).map_err(|e| format!("The connection could not be removed: {e}"))
}
