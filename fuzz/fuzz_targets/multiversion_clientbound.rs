//! The server's packets, which carry what other players and plugins made (items, texts, blocks),
//! translated for clients of every supported older version. The first two bytes choose the
//! version and the state.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((adapter, _, packets)) = hybrid_fuzz::adapter(data) else {
        return;
    };
    let (mut serverbound, mut half) = adapter.split();
    for packet in packets {
        // A packet that cannot be translated is dropped; the connection goes on.
        let _ = half.translate(packet);
        while half.pending().is_some() {}
        // What the translation answered in the client's place.
        while serverbound.pending().is_some() {}
    }
    half.flush();
    while half.pending().is_some() {}
});
