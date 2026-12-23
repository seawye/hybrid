//! The raw layer: one function per function of every interface of the ABI, generated from its
//! definition ([`hybrid_abi`]). Each takes Rust types, fills in the calling plugin and
//! turns failures into [`Error`]s with the host's message; the documentation of each is the
//! definition's.
//!
//! The rest of the SDK is built on these functions. Use them directly for what the views do
//! not cover: `hybrid_plugin::raw::scoreboard::team_add("red")`.

use std::cell::Cell;
use std::ffi::c_void;
use std::mem::MaybeUninit;
use std::panic::{self, AssertUnwindSafe};
use std::sync::OnceLock;

use hybrid_abi::{self as abi, ByteSink, Bytes, ListSink, PluginId, Status, StrBuf, status};

use crate::error::{Error, ErrorCode, Result, check};

pub(crate) mod generate;

mod areas;
pub use areas::*;

macro_rules! tables {
    ($( $field:ident: $module:ident::$table:ident $([$optional:ident])?; )*) => {
        /// The interface tables, fetched once in `load`.
        #[derive(Clone, Copy, Debug)]
        pub(crate) struct Tables {
            $( pub(crate) $field: tables!(@ty $module::$table $($optional)?), )*
        }

        impl Tables {
            /// Fetches every interface from the host; names the first required one it lacks, with
            /// the version this SDK needs.
            pub(crate) fn fetch(root: &'static abi::HostRoot, plugin: PluginId) -> Result<Tables, String> {
                Ok(Tables {
                    $( $field: tables!(@fetch root plugin $module::$table $($optional)?), )*
                })
            }
        }
    };
    (@ty $module:ident::$table:ident) => { &'static abi::$module::$table };
    (@ty $module:ident::$table:ident optional) => { Option<&'static abi::$module::$table> };
    (@fetch $root:ident $plugin:ident $module:ident::$table:ident) => {
        interface::<abi::$module::$table>($root, $plugin, abi::$module::$table::NAME, abi::$module::$table::MAJOR, abi::$module::$table::MINOR)
            .ok_or_else(|| format!("{} {}.{}", abi::$module::$table::NAME, abi::$module::$table::MAJOR, abi::$module::$table::MINOR))?
    };
    (@fetch $root:ident $plugin:ident $module:ident::$table:ident optional) => {
        interface::<abi::$module::$table>($root, $plugin, abi::$module::$table::NAME, abi::$module::$table::MAJOR, abi::$module::$table::MINOR)
    };
}

tables! {
    lifecycle: lifecycle::Lifecycle;
    data: data::Data;
    events: events::Events;
    commands: commands::Commands;
    players: players::Players;
    scoreboard: scoreboard::Scoreboard;
    bossbars: bossbars::BossBars;
    server: server::Server;
    entities: entities::Entities;
    ai: ai::Ai;
    worlds: worlds::Worlds;
    blocks: blocks::Blocks;
    chunks: chunks::Chunks;
    items: items::Items;
    inventories: inventories::Inventories;
    recipes: recipes::Recipes [optional];
    advancements: advancements::Advancements [optional];
    scheduler: scheduler::Scheduler;
    network: network::Network;
    slots: slots::Slots;
    hosting: hosting::Hosting [optional];
    bedrock: bedrock::Bedrock [optional];
    loot: loot::Loot [optional];
    raids: raids::Raids [optional];
    maps: maps::Maps [optional];
    worldgen: worldgen::Worldgen [optional];
    client: client::Client [optional];
    structures: structures::Structures [optional];
    trim: trim::Trim [optional];
    services: services::Services [optional];
    audio: audio::Audio [optional];
    menu_targets: menu_targets::MenuTargets [optional];
    fakeplayers: fakeplayers::FakePlayers [optional];
    translations: translations::Translations [optional];
}

/// One interface table from the host, or `None` when it has none of that version.
fn interface<T>(
    root: &'static abi::HostRoot,
    plugin: PluginId,
    name: &str,
    major: u16,
    minor: u16,
) -> Option<&'static T> {
    let mut found = 0u16;
    // SAFETY: the root table is the host's; the name is valid for the call.
    let table =
        unsafe { (root.interface)(plugin, abi::Str::new(name), major, minor, &raw mut found) };
    // SAFETY: a non-null table of this name and version is a `T` (or a newer, larger one)
    // that lives as long as the process.
    unsafe { table.cast::<T>().as_ref() }
}

/// A table that may be missing.
pub(crate) trait Table<T> {
    /// The table, or `UNSUPPORTED`.
    fn get(self) -> Result<&'static T>;
}

impl<T> Table<T> for &'static T {
    fn get(self) -> Result<&'static T> {
        Ok(self)
    }
}

impl<T> Table<T> for Option<&'static T> {
    fn get(self) -> Result<&'static T> {
        self.ok_or_else(|| {
            Error::new(
                ErrorCode::Unsupported,
                "this server does not offer that interface",
            )
        })
    }
}

/// A pointer the host keeps and hands to others (a service table, a provider's state): made
/// only by `unsafe` code that promises it stays valid as long as the host may use it.
#[derive(Clone, Copy, Debug)]
pub struct RawPtr(*const c_void);

impl RawPtr {
    /// Wraps a pointer.
    ///
    /// # Safety
    ///
    /// `ptr` must stay valid (and point to what the function documents) for as long as the
    /// host may use it.
    pub unsafe fn new(ptr: *const c_void) -> RawPtr {
        RawPtr(ptr)
    }

    /// The pointer.
    pub fn get(self) -> *const c_void {
        self.0
    }
}

/// The host as this plugin sees it, after `load`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Host {
    pub(crate) root: &'static abi::HostRoot,
    pub(crate) id: PluginId,
    pub(crate) tables: Tables,
}

static HOST: OnceLock<Host> = OnceLock::new();

/// Sets the host once, at the start of `load`.
pub(crate) fn connect(root: &'static abi::HostRoot, id: PluginId) -> Result<(), String> {
    let tables = Tables::fetch(root, id)
        .map_err(|needed| format!("this server lacks the plugin interface {needed} or newer"))?;
    let _ = HOST.set(Host { root, id, tables });
    Ok(())
}

/// The host; `WRONG_PHASE` before `load`.
pub(crate) fn host() -> Result<&'static Host> {
    HOST.get()
        .ok_or_else(|| Error::new(ErrorCode::WrongPhase, "the plugin is not loaded yet"))
}

/// This plugin's id as the host knows it.
pub fn plugin_id() -> Result<PluginId> {
    Ok(host()?.id)
}

/// The message of this thread's last failed host call.
pub(crate) fn last_error() -> Option<String> {
    let host = HOST.get()?;
    // SAFETY: the root table is the host's; the buffer is valid for the call.
    read_string(|buf| unsafe { (host.root.last_error)(buf) })
        .ok()
        .filter(|m| !m.is_empty())
}

/// Logs a message under the plugin's name (`level` from [`abi::log_level`]); before `load` to
/// standard error.
pub fn log(level: u32, message: &str) {
    match HOST.get() {
        // SAFETY: the root table is the host's; the string is valid for the call.
        Some(host) => unsafe { (host.root.log)(host.id, level, abi::Str::new(message)) },
        None => eprintln!("{message}"),
    }
}

/// Reads a string through a function that fills a [`StrBuf`], growing the buffer until it
/// fits.
pub(crate) fn read_string(mut call: impl FnMut(*mut StrBuf) -> Status) -> Result<String> {
    let mut buf = vec![0u8; 128];
    loop {
        let mut out = StrBuf {
            ptr: buf.as_mut_ptr(),
            cap: buf.len(),
            len: 0,
        };
        let code = call(&raw mut out);
        if code == status::BUFFER_TOO_SMALL || (code == status::OK && out.len > buf.len()) {
            buf.resize(out.len.max(buf.len() + 1), 0);
            continue;
        }
        check(code)?;
        buf.truncate(out.len);
        return String::from_utf8(buf).map_err(|_| {
            Error::new(
                ErrorCode::InvalidArgument,
                "the host sent a string that is not UTF-8",
            )
        });
    }
}

/// Reads bytes through a function that writes them into a [`ByteSink`].
pub(crate) fn read_bytes(call: impl FnOnce(*const ByteSink) -> Status) -> Result<Vec<u8>> {
    unsafe extern "C" fn write(state: *mut c_void, bytes: Bytes) {
        // SAFETY: `state` is the vector below; the bytes are valid for the call.
        unsafe {
            let out = &mut *state.cast::<Vec<u8>>();
            out.extend_from_slice(bytes.as_slice());
        }
    }
    let mut out = Vec::new();
    let sink = ByteSink {
        size: hybrid_abi::size_of::<ByteSink>(),
        state: (&raw mut out).cast(),
        write,
    };
    check(call(&raw const sink))?;
    Ok(out)
}

/// Reads a `Bool` result.
pub(crate) fn read_bool(call: impl FnOnce(*mut abi::Bool) -> Status) -> Result<bool> {
    let mut value: abi::Bool = 0;
    check(call(&raw mut value))?;
    Ok(value != 0)
}

/// Reads a result the host writes through a pointer.
pub(crate) fn read_value<T>(call: impl FnOnce(*mut T) -> Status) -> Result<T> {
    let mut value = MaybeUninit::<T>::uninit();
    check(call(value.as_mut_ptr()))?;
    // SAFETY: the host wrote the value when it answered OK.
    Ok(unsafe { value.assume_init() })
}

thread_local! {
    /// A panic of a list callback, carried over the host call.
    static PANIC: Cell<Option<Box<dyn std::any::Any + Send>>> = const { Cell::new(None) };
}

/// Calls with a [`ListSink`] that hands every element to `out`. A panic of `out` does not
/// cross the host: it resumes after the call.
pub(crate) fn each<T>(
    out: &mut dyn FnMut(&T),
    call: impl FnOnce(*const ListSink<T>) -> Status,
) -> Result<()> {
    unsafe extern "C" fn push<T>(state: *mut c_void, item: *const T) {
        // SAFETY: `state` is the callback below; the element is valid for the call.
        let (out, item) = unsafe { (&mut *state.cast::<&mut dyn FnMut(&T)>(), item.as_ref()) };
        if let Some(item) = item
            && let Err(payload) = panic::catch_unwind(AssertUnwindSafe(|| out(item)))
        {
            PANIC.set(Some(payload));
        }
    }
    let mut out = out;
    let sink = ListSink {
        size: hybrid_abi::size_of::<ListSink<T>>(),
        state: (&raw mut out).cast(),
        push: push::<T>,
    };
    let code = call(&raw const sink);
    if let Some(payload) = PANIC.take() {
        panic::resume_unwind(payload);
    }
    check(code)
}

/// Collects a list of strings.
pub fn strings(call: impl FnOnce(&mut dyn FnMut(&abi::Str)) -> Result<()>) -> Result<Vec<String>> {
    let mut out = Vec::new();
    // SAFETY: the host's strings are valid during each push.
    call(&mut |s| out.push(unsafe { crate::text::str(*s) }.to_owned()))?;
    Ok(out)
}

/// Collects a list of plain values.
pub fn values<T: Copy>(call: impl FnOnce(&mut dyn FnMut(&T)) -> Result<()>) -> Result<Vec<T>> {
    let mut out = Vec::new();
    call(&mut |v| out.push(*v))?;
    Ok(out)
}
