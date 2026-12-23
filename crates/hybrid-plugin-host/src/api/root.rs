//! The root table of the plugin ABI ([`abi::HostRoot`]): the tables of the interfaces by name and
//! version, the log and the message of the last failed call.

use std::ffi::c_void;

use hybrid_abi::{self as abi, PluginId, Status, status};

use super::generate::{self, Deliver, LAST_ERROR};

/// The root table handed to `load`.
pub(crate) static ROOT: abi::HostRoot = abi::HostRoot {
    size: hybrid_abi::size_of::<abi::HostRoot>(),
    abi_major: abi::ABI_MAJOR,
    abi_minor: abi::ABI_MINOR,
    interface,
    log,
    last_error,
};

/// Every interface: its name, version and table.
fn tables() -> [(&'static str, u16, u16, *const c_void); 35] {
    macro_rules! entry {
        ($module:ident :: $table:ident) => {
            (
                abi::$module::$table::NAME,
                abi::$module::$table::MAJOR,
                abi::$module::$table::MINOR,
                std::ptr::from_ref(&super::$module::TABLE).cast::<c_void>(),
            )
        };
    }
    [
        entry!(lifecycle::Lifecycle),
        entry!(data::Data),
        entry!(events::Events),
        entry!(commands::Commands),
        entry!(players::Players),
        entry!(scoreboard::Scoreboard),
        entry!(bossbars::BossBars),
        entry!(server::Server),
        entry!(entities::Entities),
        entry!(ai::Ai),
        entry!(worlds::Worlds),
        entry!(blocks::Blocks),
        entry!(chunks::Chunks),
        entry!(items::Items),
        entry!(inventories::Inventories),
        entry!(menu_targets::MenuTargets),
        entry!(menu_storage::MenuStorage),
        entry!(recipes::Recipes),
        entry!(advancements::Advancements),
        entry!(scheduler::Scheduler),
        entry!(network::Network),
        entry!(slots::Slots),
        entry!(hosting::Hosting),
        entry!(bedrock::Bedrock),
        entry!(loot::Loot),
        entry!(raids::Raids),
        entry!(maps::Maps),
        entry!(worldgen::Worldgen),
        entry!(client::Client),
        entry!(structures::Structures),
        entry!(trim::Trim),
        entry!(services::Services),
        entry!(audio::Audio),
        entry!(fakeplayers::FakePlayers),
        entry!(translations::Translations),
    ]
}

unsafe extern "C" fn interface(
    plugin: PluginId,
    name: abi::Str,
    major: u16,
    min_minor: u16,
    minor_out: *mut u16,
) -> *const c_void {
    let mut found = std::ptr::null();
    generate::run("root.interface", || {
        super::host(plugin, false, |_| {
            // SAFETY: the plugin's string is valid for the call.
            let name = unsafe { generate::str_arg(name) }?;
            let (_, _, minor, table) = tables()
                .into_iter()
                .find(|&(n, m, minor, _)| n == name && m == major && minor >= min_minor)
                .ok_or_else(|| {
                    super::Error::not_found(format!(
                        "this server has no interface {name} {major}.{min_minor} or newer"
                    ))
                })?;
            if !minor_out.is_null() {
                minor.deliver(minor_out)?;
            }
            found = table;
            Ok(())
        })
    });
    found
}

unsafe extern "C" fn log(plugin: PluginId, level: u32, message: abi::Str) {
    generate::run("root.log", || {
        super::host(plugin, false, |call| {
            let level = match level {
                abi::log_level::ERROR => log::Level::Error,
                abi::log_level::WARN => log::Level::Warn,
                abi::log_level::DEBUG => log::Level::Debug,
                abi::log_level::TRACE => log::Level::Trace,
                _ => log::Level::Info,
            };
            // SAFETY: the plugin's string is valid for the call.
            let message = unsafe { generate::str_arg(message) }?;
            if call.plugin.info.named_log() {
                log::log!(target: "hybrid::plugin", level, "{message}");
            } else {
                log::log!(target: "hybrid::plugin", level, "[{}] {message}", call.plugin.id());
            }
            Ok(())
        })
    });
}

unsafe extern "C" fn last_error(out: *mut abi::StrBuf) -> Status {
    let (code, message) = LAST_ERROR.with_borrow(|(code, message, _)| (*code, message.clone()));
    if code == status::OK {
        return status::NOT_FOUND;
    }
    match message.deliver(out) {
        Ok(()) => status::OK,
        Err(e) => e.code,
    }
}
