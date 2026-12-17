//! ABI boundary for a single running server. The registry owns the thread, its control
//! handle and all virtual connections. No host buffers are kept across calls. Only
//! callbacks and their opaque user values live until release. Never unload the library.

mod callbacks;
mod connections;
mod input;
mod server;

use core::ffi::c_void;
use hybrid_abi::embed::{
    self, Conn, ConnOptions, EmbedConnections, EmbedRoot, EmbedServer, Instance, StartOptions,
    UserData, WakeFn, status,
};
use hybrid_abi::{In, InOut, Status, Str, StrBuf};
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};

type Failure = (Status, String);
type Result<T = ()> = std::result::Result<T, Failure>;
fn invalid() -> Failure {
    (status::INVALID_ARGUMENT, "invalid argument".into())
}
fn missing() -> Failure {
    (status::NOT_FOUND, "unknown or expired handle".into())
}
fn phase() -> Failure {
    (
        status::WRONG_PHASE,
        "operation not available in this state".into(),
    )
}
thread_local! { static ERROR:RefCell<String>=const {RefCell::new(String::new())}; }

fn boundary(f: impl FnOnce() -> Result) -> Status {
    let error = match catch_unwind(AssertUnwindSafe(|| {
        if callbacks::inside() {
            return Err(phase());
        }
        f()
    })) {
        Ok(Ok(())) => return status::OK,
        Ok(Err(err)) => err,
        Err(payload) => {
            std::mem::forget(payload);
            (status::PANICKED, "library call panicked".into())
        }
    };
    let _ = ERROR.try_with(|e| e.replace(error.1));
    error.0
}

// Generate every fallible table entry from the same declaration as the C header.
// The private implementations only see pointers for the duration of a guarded call.
macro_rules! table {
    ($module:ident interface $table:ident {
        $( $(#[$doc:meta])* fn $name:ident($($arg:ident:$ty:ty),*) [host]; )*
    })=>{
        $(unsafe extern "C" fn $name($($arg:$ty),*)->Status {
            boundary(|| $module::$name($($arg),*))
        })*
        impl Table for $table {
            #[allow(clippy::cast_possible_truncation,reason="ABI table sizes fit u32 by construction")]
            const VALUE: Self = Self {
                size: size_of::<Self>() as u32,
                major: Self::MAJOR,
                minor: Self::MINOR,
                $($name,)*
            };
        }
    };
}
trait Table {
    const VALUE: Self;
}
hybrid_abi::hybrid_embed_server!(table { server });
hybrid_abi::hybrid_embed_connections!(table { connections });

unsafe extern "C" fn interface(name: Str, major: u16, minor: u16) -> *const c_void {
    let mut table = std::ptr::null();
    boundary(|| {
        let name = input::text(&name, 128)?;
        let compatible = |available: u16| minor <= available;
        table = match name {
            EmbedServer::NAME if major == EmbedServer::MAJOR && compatible(EmbedServer::MINOR) => {
                std::ptr::from_ref(&EmbedServer::VALUE).cast()
            }
            EmbedConnections::NAME
                if major == EmbedConnections::MAJOR && compatible(EmbedConnections::MINOR) =>
            {
                std::ptr::from_ref(&EmbedConnections::VALUE).cast()
            }
            _ => {
                return Err((
                    status::UNSUPPORTED,
                    "unsupported interface or version".into(),
                ));
            }
        };
        Ok(())
    });
    table
}
unsafe extern "C" fn last_error(out: *mut StrBuf) -> Status {
    catch_unwind(|| {
        if out.is_null() || !out.is_aligned() {
            return status::INVALID_ARGUMENT;
        }
        // SAFETY: the caller supplies an initialized, exclusively writable buffer descriptor.
        let buf = unsafe { &mut *out };
        ERROR.with(|e| {
            let text = e.borrow();
            buf.len = text.len();
            if buf.len > buf.cap {
                return status::BUFFER_TOO_SMALL;
            }
            if buf.len > 0 {
                if buf.ptr.is_null() {
                    return status::INVALID_ARGUMENT;
                }
                // SAFETY: cap writable bytes, distinct from library storage.
                unsafe {
                    std::ptr::copy_nonoverlapping(text.as_ptr(), buf.ptr, buf.len);
                }
            }
            status::OK
        })
    })
    .unwrap_or(status::PANICKED)
}

/// Returns an immutable library-owned table valid until process exit.
#[unsafe(no_mangle)]
pub extern "C" fn hybrid_embed_abi(major: u16) -> *const EmbedRoot {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the ABI root size fits u32 by construction"
    )]
    const ROOT: EmbedRoot = EmbedRoot {
        size: size_of::<EmbedRoot>() as u32,
        abi_major: embed::embed_abi::MAJOR,
        abi_minor: embed::embed_abi::MINOR,
        version: Str::new(env!("CARGO_PKG_VERSION")),
        minecraft: Str::new(hybrid_protocol::VERSION_ID),
        protocol: hybrid_protocol::PROTOCOL_VERSION.cast_unsigned(),
        interface,
        last_error,
    };
    if major == ROOT.abi_major {
        std::ptr::from_ref(&ROOT)
    } else {
        std::ptr::null()
    }
}
