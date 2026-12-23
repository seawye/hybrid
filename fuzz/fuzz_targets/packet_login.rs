//! Serverbound login packets (SEC-02, SEC-05, SEC-06): every implemented decoder of the state,
//! selected by the packet id at the start of the input.

#![no_main]

use hybrid_protocol::sets::ServerboundLogin;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(packet) = ServerboundLogin::decode(data) {
        let _ = (packet.cost(), packet.name());
    }
});
