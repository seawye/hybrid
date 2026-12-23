//! Texts as JSON (SEC-03), as commands, books and signs hold them, and what the server does with
//! an accepted one: writing it as JSON and NBT and reading that again.

#![no_main]

use hybrid_protocol::text::Component;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    hybrid_fuzz::install();
    let Ok(value) = serde_json::from_slice(data) else {
        return;
    };
    let Ok(text) = Component::try_from_json(&value) else {
        return;
    };
    let _ = Component::try_from_json(&text.to_json());
    let _ = Component::try_from_nbt(&text.to_nbt());
});
