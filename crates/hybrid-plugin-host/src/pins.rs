//! `plugins.pins`: the packages allowed to load and the SHA-256 of their libraries.

use std::collections::HashMap;

/// The pins of `plugins.pins` (`id=sha256,...`).
pub(crate) fn parse(pins: &str) -> HashMap<&str, &str> {
    pins.split(',')
        .filter_map(|p| p.split_once('='))
        .map(|(id, sha)| (id.trim(), sha.trim()))
        .collect()
}

/// Why `plugins.pins` refuses package `id` with the library hash `sha256`: once pins are set,
/// only listed packages with their pinned hash load.
pub(crate) fn refusal(pins: &HashMap<&str, &str>, id: &str, sha256: &str) -> Option<String> {
    if pins.is_empty() {
        return None;
    }
    match pins.get(id) {
        Some(pin) if pin.eq_ignore_ascii_case(sha256) => None,
        Some(pin) => Some(format!(
            "its SHA-256 {sha256} does not match the pin {pin} (plugins.pins)"
        )),
        None => Some(format!(
            "it is not listed in plugins.pins (SHA-256 {sha256}); only pinned plugins load"
        )),
    }
}
