//! The conformance plugin, a test kit for plugin hosts: calls every function of every
//! interface of the ABI with empty arguments (null records, empty strings, nil UUIDs) through
//! the C ABI, in `load` with the plugin's id and in `enable` with the global owner's context.
//! Every call must answer a status of the ABI and none may crash the host. It takes every
//! interface at any minor and skips the functions a server's table lacks, so it runs on any
//! host. The results go to the file named by `HYBRID_CONFORMANCE_OUT` (else
//! `conformance.txt` in the plugin's data folder), one `<phase> <interface>.<function>
//! <status>` per line (`-1`: absent), and a summary per interface and tier to
//! `conformance-report.txt` beside it.

#![allow(
    clippy::wildcard_imports,
    clippy::too_many_lines,
    reason = "a generated call of every function of every interface"
)]

use std::ffi::c_void;
use std::fmt::Write as _;
use std::sync::{Mutex, OnceLock, PoisonError};

use hybrid_abi::*;

/// An argument of a test call: nothing, empty or null.
trait Dummy {
    fn dummy() -> Self;
}

macro_rules! zero {
    ($($t:ty),*) => { $( impl Dummy for $t { fn dummy() -> Self { Default::default() } } )* };
}

zero!(u8, u16, u32, u64, i32, i64, f32, f64);

impl<T> Dummy for *const T {
    fn dummy() -> Self {
        std::ptr::null()
    }
}

impl<T> Dummy for *mut T {
    fn dummy() -> Self {
        std::ptr::null_mut()
    }
}

impl<T> Dummy for Items<T> {
    fn dummy() -> Self {
        Items::EMPTY
    }
}

impl<T> Dummy for ItemsMut<T> {
    fn dummy() -> Self {
        ItemsMut {
            ptr: std::ptr::NonNull::dangling().as_ptr(),
            len: 0,
        }
    }
}

impl Dummy for Str {
    fn dummy() -> Self {
        Str::new("")
    }
}

impl Dummy for Bytes {
    fn dummy() -> Self {
        Bytes::new(&[])
    }
}

impl Dummy for Text {
    fn dummy() -> Self {
        Text::plain("")
    }
}

impl Dummy for Uuid {
    fn dummy() -> Self {
        Uuid::NIL
    }
}

impl Dummy for WorldHandle {
    fn dummy() -> Self {
        WorldHandle::NONE
    }
}

impl Dummy for BlockPos {
    fn dummy() -> Self {
        BlockPos { x: 0, y: 0, z: 0 }
    }
}

impl Dummy for Vec3 {
    fn dummy() -> Self {
        Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }
}

impl Dummy for BlockBox {
    fn dummy() -> Self {
        BlockBox {
            min: BlockPos::dummy(),
            max: BlockPos::dummy(),
        }
    }
}

impl Dummy for Aabb {
    fn dummy() -> Self {
        // SAFETY: an all-zero box of six floats is valid.
        unsafe { std::mem::zeroed() }
    }
}

extern "C" fn no_permission(_: *mut c_void, _: Uuid, _: Str, _: *mut u32) -> Status {
    status::OK
}

impl Dummy for hybrid_abi::slots::PermissionFn {
    fn dummy() -> Self {
        no_permission
    }
}

impl Dummy for hybrid_abi::slots::PermissionWithLocationFn {
    fn dummy() -> Self {
        extern "C" fn no_permission_at(
            _: *mut c_void,
            _: Uuid,
            _: Str,
            _: *const Location,
            _: *mut u32,
        ) -> Status {
            status::OK
        }
        no_permission_at
    }
}

/// The first argument of a call: the plugin or the context.
macro_rules! first {
    (plugin, $plugin:expr, $ctx:expr) => {
        $plugin
    };
    (ctx, $plugin:expr, $ctx:expr) => {
        $ctx
    };
}

/// Calls every function of an interface; `out` collects `(name, status)`.
macro_rules! call_all {
    (
        $root:expr, $plugin:expr, $ctx:expr, $out:expr;
        interface $table:ident {
            $(
                $(#[doc = $fdoc:literal])*
                fn $f:ident ( $first:ident : $fty:ident $(, $p:ident : $pt:ident $(< $pa:ident >)? )* )
                    $( -> $rty:ident $(< $rarg:ident >)? )?
                    [ $($owner:tt)* ];
            )*
        }
    ) => {{
        let mut minor = 0u16;
        // Any minor: a server behind the definition serves the functions its table has.
        // SAFETY: the host's root table; the name is valid for the call.
        let table = unsafe {
            ($root.interface)($plugin, Str::new($table::NAME), $table::MAJOR, 0, &raw mut minor)
        };
        // SAFETY: a table of this name; its size says which functions it has.
        match unsafe { table.cast::<$table>().as_ref() } {
            None => $out.push((concat!(stringify!($table), " (missing)"), ABSENT)),
            Some(t) => {
                $(
                    let end = core::mem::offset_of!($table, $f) + core::mem::size_of::<usize>();
                    let status = if (t.size as usize) < end {
                        ABSENT
                    } else {
                        // SAFETY: every argument is empty, null or a valid dummy; the table
                        // has the function.
                        unsafe {
                            (t.$f)(
                                first!($first, $plugin, $ctx),
                                $( <$pt $(< $pa >)? as Dummy>::dummy(), )*
                                $( <OutParam<$rty $(< $rarg >)?> as Dummy>::dummy(), )?
                            )
                        }
                    };
                    $out.push((concat!(stringify!($table), ".", stringify!($f)), status));
                )*
            }
        }
    }};
}

mod report;

/// The summary next to the results.
const REPORT: &str = "conformance-report.txt";

mod lifecycle {
    use super::*;
    use hybrid_abi::lifecycle::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_lifecycle!(call_all { root, plugin, ctx, out; });
    }
}

mod data {
    use super::*;
    use hybrid_abi::data::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_data!(call_all { root, plugin, ctx, out; });
    }
}

mod events {
    use super::*;
    use hybrid_abi::events::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_events!(call_all { root, plugin, ctx, out; });
    }
}

mod commands {
    use super::*;
    use hybrid_abi::commands::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_commands!(call_all { root, plugin, ctx, out; });
    }
}

mod players {
    use super::*;
    use hybrid_abi::players::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_players!(call_all { root, plugin, ctx, out; });
    }
}

mod scoreboard {
    use super::*;
    use hybrid_abi::scoreboard::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_scoreboard!(call_all { root, plugin, ctx, out; });
    }
}

mod bossbars {
    use super::*;
    use hybrid_abi::bossbars::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_bossbars!(call_all { root, plugin, ctx, out; });
    }
}

mod recipes {
    use super::*;
    use hybrid_abi::recipes::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_recipes!(call_all { root, plugin, ctx, out; });
    }
}

mod advancements {
    use super::*;
    use hybrid_abi::advancements::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_advancements!(call_all { root, plugin, ctx, out; });
    }
}

mod server {
    use super::*;
    use hybrid_abi::server::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_server!(call_all { root, plugin, ctx, out; });
    }
}

mod entities {
    use super::*;
    use hybrid_abi::entities::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_entities!(call_all { root, plugin, ctx, out; });
    }
}

mod ai {
    use super::*;
    use hybrid_abi::ai::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_ai!(call_all { root, plugin, ctx, out; });
    }
}

mod worlds {
    use super::*;
    use hybrid_abi::worlds::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_worlds!(call_all { root, plugin, ctx, out; });
    }
}

mod blocks {
    use super::*;
    use hybrid_abi::blocks::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_blocks!(call_all { root, plugin, ctx, out; });
    }
}

mod chunks {
    use super::*;
    use hybrid_abi::chunks::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_chunks!(call_all { root, plugin, ctx, out; });
    }
}

mod items {
    use super::*;
    use hybrid_abi::items::Items;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_items!(call_all { root, plugin, ctx, out; });
    }
}

mod inventories {
    use super::*;
    use hybrid_abi::inventories::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_inventories!(call_all { root, plugin, ctx, out; });
    }
}

mod scheduler {
    use super::*;
    use hybrid_abi::scheduler::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_scheduler!(call_all { root, plugin, ctx, out; });
    }
}

mod network {
    use super::*;
    use hybrid_abi::network::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_network!(call_all { root, plugin, ctx, out; });
    }
}

mod slots {
    use super::*;
    use hybrid_abi::slots::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_slots!(call_all { root, plugin, ctx, out; });
    }
}

mod hosting {
    use super::*;
    use hybrid_abi::hosting::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_hosting!(call_all { root, plugin, ctx, out; });
    }
}

mod bedrock {
    use super::*;
    use hybrid_abi::bedrock::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_bedrock!(call_all { root, plugin, ctx, out; });
    }
}

mod loot {
    use super::*;
    use hybrid_abi::loot::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_loot!(call_all { root, plugin, ctx, out; });
    }
}

mod raids {
    use super::*;
    use hybrid_abi::raids::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_raids!(call_all { root, plugin, ctx, out; });
    }
}

mod maps {
    use super::*;
    use hybrid_abi::maps::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_maps!(call_all { root, plugin, ctx, out; });
    }
}

mod trim {
    use super::*;
    use hybrid_abi::trim::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_trim!(call_all { root, plugin, ctx, out; });
    }
}

mod client {
    use super::*;
    use hybrid_abi::client::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_client!(call_all { root, plugin, ctx, out; });
    }
}

mod structures {
    use super::*;
    use hybrid_abi::structures::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_structures!(call_all { root, plugin, ctx, out; });
    }
}

mod worldgen {
    use super::*;
    use hybrid_abi::worldgen::*;

    #[allow(unused_variables, reason = "interfaces without context functions")]
    pub(super) fn call(
        root: &HostRoot,
        plugin: PluginId,
        ctx: Ctx,
        out: &mut Vec<(&'static str, Status)>,
    ) {
        hybrid_abi::hybrid_worldgen!(call_all { root, plugin, ctx, out; });
    }
}

/// The result of a function the server's table lacks (or of an interface it does not offer).
const ABSENT: Status = -1;

static ROOT: OnceLock<(&'static HostRoot, PluginId)> = OnceLock::new();
static RESULTS: Mutex<String> = Mutex::new(String::new());

fn run(phase: &str, ctx: Ctx) {
    let Some(&(root, plugin)) = ROOT.get() else {
        return;
    };
    let mut out: Vec<(&str, Status)> = Vec::new();
    lifecycle::call(root, plugin, ctx, &mut out);
    data::call(root, plugin, ctx, &mut out);
    events::call(root, plugin, ctx, &mut out);
    commands::call(root, plugin, ctx, &mut out);
    players::call(root, plugin, ctx, &mut out);
    scoreboard::call(root, plugin, ctx, &mut out);
    bossbars::call(root, plugin, ctx, &mut out);
    server::call(root, plugin, ctx, &mut out);
    entities::call(root, plugin, ctx, &mut out);
    ai::call(root, plugin, ctx, &mut out);
    worlds::call(root, plugin, ctx, &mut out);
    blocks::call(root, plugin, ctx, &mut out);
    chunks::call(root, plugin, ctx, &mut out);
    items::call(root, plugin, ctx, &mut out);
    inventories::call(root, plugin, ctx, &mut out);
    recipes::call(root, plugin, ctx, &mut out);
    advancements::call(root, plugin, ctx, &mut out);
    scheduler::call(root, plugin, ctx, &mut out);
    network::call(root, plugin, ctx, &mut out);
    slots::call(root, plugin, ctx, &mut out);
    hosting::call(root, plugin, ctx, &mut out);
    bedrock::call(root, plugin, ctx, &mut out);
    loot::call(root, plugin, ctx, &mut out);
    raids::call(root, plugin, ctx, &mut out);
    maps::call(root, plugin, ctx, &mut out);
    worldgen::call(root, plugin, ctx, &mut out);
    client::call(root, plugin, ctx, &mut out);
    structures::call(root, plugin, ctx, &mut out);
    trim::call(root, plugin, ctx, &mut out);
    let mut results = RESULTS.lock().unwrap_or_else(PoisonError::into_inner);
    for (name, status) in &out {
        let _ = writeln!(results, "{phase} {name} {status}");
    }
    if let Some(path) = results_path() {
        let _ = std::fs::write(&path, results.as_bytes());
        if phase == "enable" {
            let _ = std::fs::write(path.with_file_name(REPORT), report::render(&out));
        }
    }
}

/// Where the results go: `HYBRID_CONFORMANCE_OUT`, else `conformance.txt` in the plugin's
/// data folder (a sandboxed plugin sees no environment).
fn results_path() -> Option<std::path::PathBuf> {
    use hybrid_abi::lifecycle::Lifecycle;
    if let Some(path) = std::env::var_os("HYBRID_CONFORMANCE_OUT") {
        return Some(path.into());
    }
    let &(_, plugin) = ROOT.get()?;
    let lifecycle = table::<Lifecycle>(Lifecycle::NAME, Lifecycle::MAJOR, 0)?;
    let mut bytes = vec![0u8; 4096];
    let mut buf = StrBuf {
        ptr: bytes.as_mut_ptr(),
        cap: bytes.len(),
        len: 0,
    };
    // SAFETY: the buffer lives for the call.
    if unsafe { (lifecycle.data_dir)(plugin, &raw mut buf) } != status::OK {
        return None;
    }
    bytes.truncate(buf.len);
    let dir = String::from_utf8(bytes).ok()?;
    Some(std::path::Path::new(&dir).join("conformance.txt"))
}

unsafe extern "C" fn load(root: *const HostRoot, plugin: PluginId) -> Status {
    // SAFETY: the host's root table lives as long as the process.
    let Some(root) = (unsafe { root.as_ref() }) else {
        return status::INVALID_ARGUMENT;
    };
    let _ = ROOT.set((root, plugin));
    run("load", std::ptr::null_mut());
    status::OK
}

extern "C" fn enable(ctx: Ctx) -> Status {
    run("enable", ctx);
    // Events 1.14: a handler added after `load`, from another thread, gets the next events.
    #[cfg(not(target_family = "wasm"))]
    let late = std::thread::spawn(subscribe_late)
        .join()
        .unwrap_or(status::ERROR);
    // A sandboxed plugin has no threads: from the same one.
    #[cfg(target_family = "wasm")]
    let late = subscribe_late();
    record("late events.subscribe", late);
    record(
        "packs events.subscribe",
        subscribe(hybrid_abi::events::event::PLAYER_CONFIGURE, offer_packs),
    );
    record(
        "respawn events.subscribe",
        subscribe(
            hybrid_abi::events::event::PLAYER_RESPAWN_LOCATION,
            move_respawn,
        ),
    );
    refuse_registrations(ctx);
    status::OK
}

/// Calls of the plugin's `drop` by the host; it must never call it for a refused registration.
static HOST_DROPS: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

extern "C" fn count_drop(_: *mut c_void) {
    HOST_DROPS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

extern "C" fn no_task(_: *mut c_void, _: Ctx) -> Status {
    status::OK
}

extern "C" fn no_packet(
    _: *mut c_void,
    _: Ctx,
    _: *mut hybrid_abi::network::PacketEvent,
) -> Status {
    status::OK
}

extern "C" fn no_transaction(
    _: *mut c_void,
    _: Ctx,
    _: *const hybrid_abi::network::TransactionEvent,
) -> Status {
    status::OK
}

extern "C" fn no_event(_: *mut c_void, _: Ctx, _: *mut EventHeader) -> Status {
    status::OK
}

extern "C" fn no_entry(_: *mut c_void, _: Str, _: Str, _: Str, _: *const TextOut) -> Status {
    status::OK
}

extern "C" fn no_goal(_: *mut c_void, _: *const hybrid_abi::ai::GoalMob) -> Bool {
    0
}

extern "C" fn idle_goal(
    _: *mut c_void,
    _: *const hybrid_abi::ai::GoalMob,
    _: *mut hybrid_abi::ai::GoalAction,
) {
}

extern "C" fn no_context_goal(_: *mut c_void, _: Ctx, _: *const hybrid_abi::ai::GoalMob) -> Bool {
    0
}

extern "C" fn idle_context_goal(
    _: *mut c_void,
    _: Ctx,
    _: *const hybrid_abi::ai::GoalMob,
    _: *mut hybrid_abi::ai::GoalAction,
) {
}

/// A table of the root by name, at `min_minor` or later.
fn table<T>(name: &str, major: u16, min_minor: u16) -> Option<&'static T> {
    let &(root, plugin) = ROOT.get()?;
    let mut minor = 0u16;
    // SAFETY: the host's root table; the name is valid for the call; a table of this name has
    // the type `T`.
    unsafe {
        (root.interface)(plugin, Str::new(name), major, min_minor, &raw mut minor)
            .cast::<T>()
            .as_ref()
    }
}

/// One registration through every function that takes user data with a `drop`, each with
/// a spec the host must refuse (too small, an unknown kind, world or mob, the wrong phase):
/// the host leaves the data to the caller, so it never calls `drop`. Records the status of
/// each call and, last, `refused host-drops <count>`.
fn refuse_registrations(ctx: Ctx) {
    let Some(&(_, plugin)) = ROOT.get() else {
        return;
    };
    refuse_listeners(plugin);
    refuse_tasks(plugin);
    refuse_goals(ctx);
    refuse_data(plugin);
    record(
        "refused host-drops",
        HOST_DROPS.load(std::sync::atomic::Ordering::SeqCst),
    );
}

/// Event, packet and transaction handlers.
fn refuse_listeners(plugin: PluginId) {
    use hybrid_abi::events::event;
    use hybrid_abi::network::{Network, PacketSpec, TransactionSpec};
    let mut handle = 0u64;
    let refused = subscribe_with(0, event::FIRST_CUSTOM + 0xFFFF, no_event, Some(count_drop));
    record("refused events.subscribe", refused);
    if let Some(net) = table::<Network>(Network::NAME, Network::MAJOR, 0) {
        let spec = PacketSpec {
            size: 1,
            direction: 0,
            state: 0,
            id: 0,
            priority: 0,
            flags: 0,
            run: no_packet,
            drop: Some(count_drop),
            user: std::ptr::null_mut(),
            filter: hybrid_abi::Bytes::EMPTY,
        };
        // SAFETY: the spec and the out value live for the call.
        let s = unsafe { (net.subscribe)(plugin, &raw const spec, &raw mut handle) };
        record("refused network.subscribe", s);
        let spec = TransactionSpec {
            size: 1,
            run: no_transaction,
            drop: Some(count_drop),
            user: std::ptr::null_mut(),
        };
        // SAFETY: as above.
        let s = unsafe { (net.subscribe_transactions)(plugin, &raw const spec, &raw mut handle) };
        record("refused network.subscribe_transactions", s);
    }
}

/// Tasks and chunk requests.
fn refuse_tasks(plugin: PluginId) {
    use hybrid_abi::chunks::{ChunkRequestSpec, Chunks};
    use hybrid_abi::scheduler::{Scheduler, TaskSpec};
    let mut handle = 0u64;
    if let Some(scheduler) = table::<Scheduler>(Scheduler::NAME, Scheduler::MAJOR, 0) {
        let spec = TaskSpec {
            size: 1,
            owner: Owner {
                kind: owner::GLOBAL,
                world: WorldHandle::dummy(),
                pos: BlockPos::dummy(),
                entity: Uuid::NIL,
            },
            delay_ticks: 0,
            period_ticks: 0,
            run: no_task,
            drop: Some(count_drop),
            user: std::ptr::null_mut(),
            retired: None,
            flags: 0,
        };
        // SAFETY: as above.
        let s = unsafe { (scheduler.schedule)(plugin, &raw const spec, &raw mut handle) };
        record("refused scheduler.schedule", s);
    }
    if let Some(chunks) = table::<Chunks>(Chunks::NAME, Chunks::MAJOR, 0) {
        let spec = ChunkRequestSpec {
            size: hybrid_abi::size_of::<ChunkRequestSpec>(),
            run: no_task,
            drop: Some(count_drop),
            user: std::ptr::null_mut(),
        };
        let world = WorldHandle {
            index: u32::MAX,
            generation: u32::MAX,
        };
        // SAFETY: as above.
        let s =
            unsafe { (chunks.request)(plugin, world, 0, 0, 0, &raw const spec, &raw mut handle) };
        record("refused chunks.request", s);
    }
}

/// Goals of a mob that does not exist.
fn refuse_goals(ctx: Ctx) {
    use hybrid_abi::ai::{Ai, ContextGoalSpec, GoalSpec};
    let Some(ai) = table::<Ai>(Ai::NAME, Ai::MAJOR, 0) else {
        return;
    };
    let mut handle = 0u64;
    let spec = GoalSpec {
        size: hybrid_abi::size_of::<GoalSpec>(),
        priority: 0,
        flags: 0,
        target: 0,
        can_use: no_goal,
        can_continue: None,
        start: None,
        stop: None,
        tick: idle_goal,
        drop: Some(count_drop),
        user: std::ptr::null_mut(),
    };
    // SAFETY: the spec and the out value live for the call.
    let s = unsafe { (ai.add_goal)(ctx, Uuid::NIL, &raw const spec, &raw mut handle) };
    record("refused ai.add_goal", s);
    let spec = ContextGoalSpec {
        size: hybrid_abi::size_of::<ContextGoalSpec>(),
        priority: 0,
        flags: 0,
        target: 0,
        key: 0,
        can_use: no_context_goal,
        can_continue: None,
        start: None,
        stop: None,
        tick: idle_context_goal,
        drop: Some(count_drop),
        user: std::ptr::null_mut(),
    };
    // SAFETY: as above.
    let s = unsafe { (ai.add_context_goal)(ctx, Uuid::NIL, &raw const spec, &raw mut handle) };
    record("refused ai.add_context_goal", s);
}

/// A registry change after `load` and a structure transformer outside a structure event.
fn refuse_data(plugin: PluginId) {
    use hybrid_abi::data::{Data, RegistryModifierSpec};
    use hybrid_abi::worldgen::{StructureTransformer, Worldgen};
    if let Some(data) = table::<Data>(Data::NAME, Data::MAJOR, 0) {
        let spec = RegistryModifierSpec {
            size: hybrid_abi::size_of::<RegistryModifierSpec>(),
            registry: Str::new("minecraft:enchantment"),
            entry: Str::new(""),
            run: no_entry,
            drop: Some(count_drop),
            user: std::ptr::null_mut(),
        };
        // SAFETY: the spec lives for the call.
        let s = unsafe { (data.modify_registry)(plugin, &raw const spec) };
        record("refused data.modify_registry", s);
    }
    if let Some(worldgen) = table::<Worldgen>(Worldgen::NAME, Worldgen::MAJOR, 0) {
        let spec = StructureTransformer {
            size: hybrid_abi::size_of::<StructureTransformer>(),
            user: std::ptr::null_mut(),
            block: None,
            entity: None,
            drop: Some(count_drop),
        };
        // SAFETY: as above.
        let s = unsafe { (worldgen.transform)(plugin, &raw const spec) };
        record("refused worldgen.transform", s);
    }
}

/// Appends a result line and writes the results again.
fn record(name: &str, status: Status) {
    let mut results = RESULTS.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = writeln!(results, "{name} {status}");
    if let Some(path) = results_path() {
        let _ = std::fs::write(path, results.as_bytes());
    }
}

/// Subscribes [`late_chat`] to chat messages.
fn subscribe_late() -> Status {
    subscribe(hybrid_abi::events::event::PLAYER_CHAT, late_chat)
}

/// Subscribes `run` to a kind while the plugin is enabled (events 1.14).
fn subscribe(kind: u32, run: hybrid_abi::events::EventFn) -> Status {
    subscribe_with(14, kind, run, None)
}

/// Subscribes `run` to a kind through the events table of at least `minor`.
fn subscribe_with(
    minor: u16,
    kind: u32,
    run: hybrid_abi::events::EventFn,
    drop: Option<hybrid_abi::DropFn>,
) -> Status {
    use hybrid_abi::events::{Events, SubscribeSpec};
    let Some(&(_, plugin)) = ROOT.get() else {
        return status::ERROR;
    };
    let Some(events) = table::<Events>(Events::NAME, Events::MAJOR, minor) else {
        return status::UNSUPPORTED;
    };
    let spec = SubscribeSpec {
        size: hybrid_abi::size_of::<SubscribeSpec>(),
        kind,
        priority: priority::NORMAL,
        flags: 0,
        run,
        drop,
        user: std::ptr::null_mut(),
    };
    let mut handle = 0u64;
    // SAFETY: the spec and the out value live for the call.
    unsafe { (events.subscribe)(plugin, &raw const spec, &raw mut handle) }
}

extern "C" fn late_chat(_: *mut c_void, _: Ctx, _: *mut EventHeader) -> Status {
    record("late events.handler", status::OK);
    status::OK
}

/// Offers a resource pack (events 1.44) to a client in configuration, and one without a URL,
/// which the host refuses.
#[allow(
    clippy::cast_ptr_alignment,
    reason = "the host passes the whole record, aligned as its type"
)]
extern "C" fn offer_packs(_: *mut c_void, _: Ctx, event: *mut EventHeader) -> Status {
    use hybrid_abi::events::PlayerConfigureEvent;
    // SAFETY: the host passes the record of the kind; it and `packs_out` live for the call.
    let Some((event, out)) = (unsafe {
        let event: *mut PlayerConfigureEvent = event.cast();
        event
            .as_ref()
            .and_then(|e| Some((e, e.packs_out.as_ref()?)))
    }) else {
        return status::INVALID_ARGUMENT;
    };
    let add = |url: &'static str| {
        let hash = Str::new("0123456789ABCDEF0123456789abcdef01234567");
        let prompt = Text {
            text: Str::new("Please"),
            format: text_format::PLAIN,
        };
        // SAFETY: the host's function with its own state; the texts live for the call.
        unsafe { (out.add)(out.state, event.player, Str::new(url), hash, prompt, 1) }
    };
    record("packs add", add("https://example.com/pack.zip"));
    record("packs refused", add(""));
    status::OK
}

/// Sends a respawn (events 1.45) after a death one block up, one a plugin asked for to a world
/// that is gone, and leaves the way out of the End alone.
#[allow(
    clippy::cast_ptr_alignment,
    reason = "the host passes the whole record, aligned as its type"
)]
extern "C" fn move_respawn(_: *mut c_void, _: Ctx, event: *mut EventHeader) -> Status {
    use hybrid_abi::events::{RespawnLocationEvent, respawn_reason};
    // SAFETY: the host passes the record of the kind, which lives for the call.
    let Some(event) = (unsafe { event.cast::<RespawnLocationEvent>().as_mut() }) else {
        return status::INVALID_ARGUMENT;
    };
    match event.reason {
        respawn_reason::DEATH => event.location.pos.y += 1.0,
        respawn_reason::PLUGIN => event.location.world.generation += 1,
        _ => {}
    }
    status::OK
}

extern "C" fn disable(_ctx: Ctx) -> Status {
    status::OK
}

/// Sync wrapper of the static plugin info.
struct Info(PluginInfo);

// SAFETY: the info only points to static data and functions.
unsafe impl Sync for Info {}
// SAFETY: as above.
unsafe impl Send for Info {}

static INFO: OnceLock<Info> = OnceLock::new();

/// The plugin's entry point.
#[unsafe(no_mangle)]
pub extern "C" fn hybrid_plugin_abi() -> *const PluginInfo {
    &raw const INFO
        .get_or_init(|| {
            Info(PluginInfo {
                size: hybrid_abi::size_of::<PluginInfo>(),
                abi_major: ABI_MAJOR,
                abi_minor: ABI_MINOR,
                panic_strategy: panic_strategy::UNWIND,
                data_version: 0,
                sdk_version: Str::new("conformance"),
                target: Str::new(hybrid_abi::TARGET),
                flags: 0,
                load,
                enable,
                disable,
                save_state: None,
                restore_state: None,
            })
        })
        .0
}
