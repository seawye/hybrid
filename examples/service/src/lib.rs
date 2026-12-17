//! A service: this plugin offers `greeter` (version 1), a C table other plugins call; it also
//! uses it itself through the lookup every consumer uses.

use hybrid_plugin::abi::Str;
use hybrid_plugin::prelude::*;

/// The table of `greeter` version 1, as consumers declare it.
#[repr(C)]
#[derive(Debug)]
pub struct Greeter {
    /// Writes the greeting for a name into `out` (`len` bytes); its length.
    pub greet: unsafe extern "C" fn(name: Str, out: *mut u8, len: usize) -> usize,
}

unsafe extern "C" fn greet(name: Str, out: *mut u8, len: usize) -> usize {
    // SAFETY: the caller passes a valid string.
    let name = unsafe { name.to_str() }.unwrap_or("");
    let text = format!("Greetings, {name}!");
    let n = text.len().min(len);
    if !out.is_null() {
        // SAFETY: the caller passes `len` writable bytes.
        unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), out, n) };
    }
    n
}

static GREETER: Greeter = Greeter { greet };

struct Service;

impl Plugin for Service {
    fn load(load: &mut Load<Self>) -> Result<Self> {
        hybrid_plugin::provide_service("greeter", 1, &GREETER)?;
        load.on::<event::PlayerJoin>().handle(|_, _ctx, e| {
            // SAFETY: `greeter` version 1 is a `Greeter`.
            let Some((table, 1)) =
                (unsafe { hybrid_plugin::find_service::<Greeter>("greeter") })?
            else {
                return Ok(());
            };
            let mut buf = [0u8; 128];
            // SAFETY: the table's function takes a string and a buffer valid for the call.
            let n = unsafe { (table.greet)(Str::new(e.name()), buf.as_mut_ptr(), buf.len()) };
            Player::new(e.player()).send(String::from_utf8_lossy(&buf[..n]).into_owned())
        })?;
        Ok(Service)
    }
}

hybrid_plugin::export_plugin!(Service);
