//! Byte sinks the host hands to plugins, backed by a Rust closure: the one place that turns a
//! plugin's sink calls back into safe code.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

use hybrid_abi as abi;

/// Runs `body` with a [`abi::ByteSink`] whose writes go to `receive`. The sink points into this
/// call's frame: it is valid only while `body` runs.
pub(crate) fn with_byte_sink<F: FnMut(&[u8]), R>(
    mut receive: F,
    body: impl FnOnce(*const abi::ByteSink) -> R,
) -> R {
    let sink = abi::ByteSink {
        size: abi::size_of::<abi::ByteSink>(),
        state: std::ptr::from_mut(&mut receive).cast(),
        write: receive_bytes::<F>,
    };
    body(&raw const sink)
}

/// The write function of [`with_byte_sink`]'s sink: hands the bytes to the closure behind
/// `state`. A panic of the closure ends here instead of unwinding into the plugin.
unsafe extern "C" fn receive_bytes<F: FnMut(&[u8])>(state: *mut c_void, data: abi::Bytes) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `state` is the closure of the running `with_byte_sink`, which nothing else
        // uses while the plugin writes; the plugin's bytes are valid for the call.
        let (receive, bytes) = unsafe { (state.cast::<F>().as_mut(), data.as_slice()) };
        if let Some(receive) = receive {
            receive(bytes);
        }
    }));
}
