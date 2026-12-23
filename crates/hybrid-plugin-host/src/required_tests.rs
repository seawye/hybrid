//! Required plugin tests: which plugins count as running, and what a handler that panics does.

#![allow(clippy::expect_used, reason = "a test: a failed step fails it")]

use std::ffi::c_void;
use std::sync::Arc;

use hybrid_abi::events::{SubscribeSpec, event, login_reason};
use hybrid_abi::hosting::{ChildPlugin, child_state};
use hybrid_abi::{self as abi, EventHeader, Str, priority, size_of, status};
use hybrid_platform::time::{self, Duration};

use super::{Admission, RELOAD_WAIT};
use crate::api::route::tests::plugin_named;
use crate::{Plugin, PluginEntry, PluginHost, Settings};

fn host(required: &[&str]) -> PluginHost {
    PluginHost::new(
        std::path::PathBuf::new(),
        Settings {
            required: required.iter().map(|n| (*n).to_owned()).collect(),
            ..Settings::default()
        },
    )
}

fn hosted(name: &str, enabled: bool) -> PluginEntry {
    PluginEntry {
        group: Some("Bukkit".into()),
        name: name.into(),
        enabled,
        ..PluginEntry::default()
    }
}

fn reasons(host: &PluginHost) -> String {
    let missing = host.missing_required();
    let lines: Vec<String> = missing
        .iter()
        .map(|m| format!("{}: {}", m.name, m.reason))
        .collect();
    lines.join("\n")
}

#[test]
fn without_the_setting_nothing_is_required() {
    let host = host(&["", "  "]);
    plugin_named(&host, "claims", None).stop("it crashed");
    assert!(!host.has_required());
    assert_eq!(host.review_required(), Admission::Everyone);
}

#[test]
fn a_native_plugin_must_run() {
    let host = host(&["Claims", "claims"]);
    assert_eq!(host.review_required(), Admission::Operators);
    assert!(reasons(&host).contains("check the spelling"));
    assert_eq!(host.missing_required().len(), 1, "one name in any case");

    let claims = plugin_named(&host, "claims", None);
    assert_eq!(host.review_required(), Admission::Everyone);
    assert_eq!(reasons(&host), "");
    claims.call("a command", || status::PANICKED);
    assert_eq!(host.review_required(), Admission::Operators);
    assert_eq!(reasons(&host), "Claims: it panicked in a command");
}

#[test]
fn a_java_plugin_needs_its_layer() {
    let host = host(&["WorldGuard"]);
    let layer = plugin_named(&host, "openbukkit", None);
    let report = |enabled| {
        let entries = vec![hosted("worldguard", enabled), hosted("Other", true)];
        host.inner.set_hosted(layer.local, entries);
        host.review_required()
    };
    assert_eq!(report(true), Admission::Everyone);
    assert_eq!(report(false), Admission::Operators);
    assert_eq!(report(true), Admission::Everyone);
    // The layer fails: before it forgot its plugins, and after that.
    layer.stop("it panicked in a task");
    assert_eq!(host.review_required(), Admission::Operators);
    host.inner.forget(layer.local);
    assert_eq!(host.review_required(), Admission::Operators);
    assert!(reasons(&host).contains("openbukkit is not running either: it panicked in a task"));
}

/// A WebAssembly plugin as its layer adds it.
fn add_guest(host: &PluginHost, layer: &Arc<Plugin>) -> u32 {
    let spec = ChildPlugin {
        size: size_of::<ChildPlugin>(),
        id: Str::new("guard"),
        name: Str::new("Guard"),
        version: Str::new("1"),
        description: Str::EMPTY,
        authors: Str::EMPTY,
        website: Str::EMPTY,
        group: Str::new("WASM"),
        flags: 0,
        sha256: Str::EMPTY,
    };
    let id = host.inner.add_child(layer, &spec).expect("the guest");
    let state = child_state::ENABLED;
    assert!(host.inner.set_child_state(layer, id, state).is_ok());
    id
}

#[test]
fn a_crashed_wasm_plugin_counts_until_it_runs_again() {
    let dir = hybrid_platform::env::temp_dir().join(format!(
        "hybrid-required-{}",
        hybrid_platform::process::id()
    ));
    let host = host(&["guard"]);
    let mut layer = plugin_named(&host, "wasm", None);
    {
        let mut plugins = host.inner.plugins.write().expect("the plugins");
        plugins.clear();
        let own = Arc::get_mut(&mut layer).expect("the only one");
        own.data_dir.clone_from(&dir);
        plugins.push(Arc::clone(&layer));
    }
    let set = |id, state| assert!(host.inner.set_child_state(&layer, id, state).is_ok());

    let guest = add_guest(&host, &layer);
    assert_eq!(host.review_required(), Admission::Everyone);
    // Crashed with handlers that still cancel: called, but not running.
    set(guest, child_state::CRASHED);
    let plugin = host.inner.plugin(guest & 0xffff).expect("the guest");
    assert_eq!(plugin.call("x", || status::OK), status::OK);
    assert_eq!(host.review_required(), Admission::Operators);
    assert!(host.list().iter().any(|e| e.name == "Guard" && !e.enabled));
    // Removed while it waits for its restart, and after the last one.
    set(guest, child_state::DISABLED);
    assert!(host.inner.remove_child(&layer, guest).is_ok());
    assert_eq!(host.review_required(), Admission::Operators);
    assert_eq!(reasons(&host), "guard: it crashed");

    let guest = add_guest(&host, &layer);
    assert_eq!(host.review_required(), Admission::Everyone);
    set(guest, child_state::DISABLED);
    assert_eq!(host.review_required(), Admission::Operators);
    assert_eq!(reasons(&host), "guard: it is disabled");
    let _ = hybrid_platform::fs::remove_dir_all(&dir);
}

#[test]
fn a_plugin_of_the_same_name_does_not_stand_in() {
    let host = host(&["guard"]);
    let layer = plugin_named(&host, "openbukkit", None);
    plugin_named(&host, "guard", None);
    assert_eq!(host.review_required(), Admission::Everyone);
    let entries = vec![hosted("Guard", false)];
    host.inner.set_hosted(layer.local, entries);
    assert_eq!(host.review_required(), Admission::Operators);
}

#[test]
fn players_wait_for_a_reload() {
    let host = host(&["WorldGuard", "guard"]);
    let layer = plugin_named(&host, "openbukkit", None);
    let guard = plugin_named(&host, "guard", None);
    let report = || {
        let entries = vec![hosted("WorldGuard", true)];
        host.inner.set_hosted(layer.local, entries);
    };
    let reload = |since: Duration| {
        let started = time::now().checked_sub(since).expect("a time");
        host.inner
            .restart
            .begin_for_test(Arc::clone(&layer), started);
        layer.stop("it is being reloaded");
        host.inner.set_hosted(layer.local, Vec::new());
    };
    report();
    assert_eq!(host.review_required(), Admission::Everyone);
    reload(Duration::ZERO);
    assert_eq!(host.review_required(), Admission::Wait);
    assert_eq!(reasons(&host), "", "nothing failed");
    // Another plugin that fails meanwhile is no reload.
    guard.stop("it panicked in a task");
    assert_eq!(host.review_required(), Admission::Operators);
    guard.set_stopped(None);
    guard
        .enabled
        .store(true, std::sync::atomic::Ordering::Release);
    assert_eq!(host.review_required(), Admission::Wait);
    // A reload that takes too long.
    reload(RELOAD_WAIT);
    assert_eq!(host.review_required(), Admission::Operators);
    host.inner.restart.end_for_test();
    layer.set_stopped(None);
    layer
        .enabled
        .store(true, std::sync::atomic::Ordering::Release);
    report();
    assert_eq!(host.review_required(), Admission::Everyone);
}

extern "C" fn panics(_: *mut c_void, _: abi::Ctx, _: *mut EventHeader) -> abi::Status {
    status::PANICKED
}

extern "C" fn fails(_: *mut c_void, _: abi::Ctx, _: *mut EventHeader) -> abi::Status {
    status::ERROR
}

/// Whether a login that a handler of `plugin` hears is refused.
fn login_refused(host: &PluginHost) -> bool {
    host.player_login(1, "Alex", ("", "", ""), login_reason::ALLOWED, "")
        .expect("a handler listens")
        .refused
}

#[test]
fn a_handler_that_panics_cancels_the_event_and_the_plugin_stays() {
    let listen = |run: abi::events::EventFn, priority: i32| {
        let host = host(&[]);
        let plugin = plugin_named(&host, "claims", None);
        let spec = SubscribeSpec {
            size: size_of::<SubscribeSpec>(),
            kind: event::PLAYER_LOGIN,
            priority,
            flags: 0,
            run,
            drop: None,
            user: std::ptr::null_mut(),
        };
        assert!(host.inner.events.add(&plugin, &spec).is_ok());
        (host, plugin)
    };
    let (host, plugin) = listen(panics, priority::NORMAL);
    assert!(login_refused(&host));
    assert!(plugin.runs(), "it stays enabled");
    assert!(login_refused(&host), "and is asked again");
    // An error it reports changes nothing, and a monitor only watches.
    let (host, plugin) = listen(fails, priority::NORMAL);
    assert!(!login_refused(&host) && plugin.runs());
    let (host, plugin) = listen(panics, priority::MONITOR);
    assert!(!login_refused(&host) && plugin.runs());
    // Where cancelling would do harm, or means something only the plugin knows.
    let cancels = |kind| plugin.fails_closed(status::PANICKED, kind);
    assert!(cancels(event::BLOCK_BREAK) && cancels(event::INVENTORY_CLICK));
    for kind in [
        event::PLAYER_KICK,
        event::SERVER_COMMAND,
        event::BLOCK_DROP,
        event::FIRST_CUSTOM + 1,
    ] {
        assert!(!cancels(kind), "{kind:#x}");
    }
}
