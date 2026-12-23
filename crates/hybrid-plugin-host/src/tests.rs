//! Plugin host tests: hosted plugin records, plugin listing and permissions.

use super::*;

fn record(name: &'static str, authors: &'static str) -> abi::hosting::HostedPlugin {
    abi::hosting::HostedPlugin {
        size: abi::size_of::<abi::hosting::HostedPlugin>(),
        enabled: 1,
        group: abi::Str::new("Bukkit"),
        name: abi::Str::new(name),
        version: abi::Str::new("1.2"),
        description: abi::Str::new("Does things"),
        authors: abi::Str::new(authors),
        website: abi::Str::EMPTY,
    }
}

fn copy(records: &[abi::hosting::HostedPlugin]) -> Option<Vec<PluginEntry>> {
    // SAFETY: the records and their strings live for the call.
    unsafe { api::hosting::copy_hosted(records) }
}

fn names(host: &PluginHost) -> Vec<String> {
    host.list().into_iter().map(|e| e.name).collect()
}

#[test]
fn hosted_plugins_are_copied_and_checked() {
    let entries = copy(&[record("Essentials", "kenzie, snowleo")]).unwrap_or_default();
    assert_eq!(
        entries,
        vec![PluginEntry {
            group: Some("Bukkit".into()),
            name: "Essentials".into(),
            version: "1.2".into(),
            description: "Does things".into(),
            authors: vec!["kenzie".into(), "snowleo".into()],
            website: String::new(),
            enabled: true,
            reason: String::new(),
        }]
    );
    assert_eq!(copy(&[]), Some(Vec::new()));
    assert_eq!(copy(&[record("", "")]), None);
    let long = "x".repeat(257);
    let mut too_long = record("A", "");
    too_long.name = abi::Str::new(&long);
    assert_eq!(copy(&[too_long]), None);
    let bad = [0xff_u8, 0xfe];
    let mut not_utf8 = record("A", "");
    not_utf8.version = abi::Str {
        ptr: bad.as_ptr(),
        len: bad.len(),
    };
    assert_eq!(copy(&[not_utf8]), None);
    let mut small = record("A", "");
    small.size = 8;
    assert_eq!(copy(&[small]), None);
}

#[test]
fn hosted_plugins_are_replaced_cleared_and_forgotten() {
    let host = PluginHost::empty();
    let inner = &host.inner;
    inner.set_hosted(
        0,
        copy(&[record("A", ""), record("B", "")]).unwrap_or_default(),
    );
    inner.set_hosted(1, copy(&[record("C", "")]).unwrap_or_default());
    assert_eq!(names(&host), ["A", "B", "C"]);
    // Without an enabled host plugin they count as disabled.
    assert!(host.list().iter().all(|e| !e.enabled));
    inner.set_hosted(0, copy(&[record("D", "")]).unwrap_or_default());
    assert_eq!(names(&host), ["C", "D"]);
    inner.set_hosted(0, Vec::new());
    assert_eq!(names(&host), ["C"]);
    inner.forget(1);
    assert_eq!(host.list(), [] as [PluginEntry; 0]);
}

#[test]
fn nested_calls_need_the_flag_and_stop_at_the_depth_limit() {
    let a = crash::Tag::new("a", "0");
    let b = crash::Tag::new("b", "0");
    let outer = crash::enter(a, false).ok();
    assert!(outer.is_some());
    // Directly inside `a`: only a nesting handler may run.
    assert_eq!(
        crash::enter(a, false).err(),
        Some(crash::Refused::Reentered)
    );
    let mut held = vec![crash::enter(b, false).ok()];
    // Inside `a` through `b`: still a re-entry of `a`.
    assert_eq!(
        crash::enter(a, false).err(),
        Some(crash::Refused::Reentered)
    );
    held.push(crash::enter(a, true).ok());
    assert_eq!(crash::current_plugin().as_deref(), Some("a"));
    assert!(held.iter().all(Option::is_some));
    while held.len() + 2 < usize::try_from(abi::limits::MAX_CALL_DEPTH).unwrap_or(0) {
        held.push(crash::enter(a, true).ok());
    }
    held.push(crash::enter(b, true).ok());
    assert!(held.iter().all(Option::is_some));
    assert_eq!(crash::enter(b, true).err(), Some(crash::Refused::TooDeep));
    held.clear();
    assert_eq!(crash::current_plugin().as_deref(), Some("a"));
    drop(outer);
    assert_eq!(crash::current_plugin(), None);
    assert!(crash::enter(a, false).is_ok());
}

#[test]
fn the_serial_lock_reenters_only_on_its_thread() {
    let lock = Arc::new(SerialLock::default());
    let outer = lock.lock(&mut ());
    // A nested call of the holding thread does not deadlock.
    assert!(lock.lock(&mut ()).is_some());
    let other = Arc::clone(&lock);
    let (tx, rx) = std::sync::mpsc::channel();
    #[allow(clippy::disallowed_methods, reason = "a test thread")]
    let thread = std::thread::spawn(move || {
        let held = other.lock(&mut ());
        let _ = tx.send(held.is_some());
    });
    assert!(
        rx.recv_timeout(std::time::Duration::from_millis(100))
            .is_err()
    );
    drop(outer);
    // Contention without a cycle waits; it is never refused.
    assert_eq!(
        rx.recv_timeout(std::time::Duration::from_secs(10)).ok(),
        Some(true)
    );
    assert!(thread.join().is_ok());
}

/// #413: serialized plugin A on the overworld thread calls into B while B on the nether
/// thread calls into A. One of the two calls is refused instead of both threads hanging.
#[test]
fn two_serialized_plugins_calling_each_other_on_two_threads_do_not_deadlock() {
    use std::sync::Barrier;
    use std::sync::mpsc::RecvTimeoutError;

    let (a, b) = (
        Arc::new(SerialLock::default()),
        Arc::new(SerialLock::default()),
    );
    let both_in = Arc::new(Barrier::new(2));
    let (tx, rx) = std::sync::mpsc::channel();
    #[allow(clippy::disallowed_methods, reason = "test threads")]
    let world = |name: &str, own: &Arc<SerialLock>, other: &Arc<SerialLock>| {
        let (own, other) = (Arc::clone(own), Arc::clone(other));
        let (both_in, tx) = (Arc::clone(&both_in), tx.clone());
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let outer = own.lock(&mut ());
                both_in.wait();
                let inner = other.lock(&mut ()).is_some();
                let _ = tx.send((outer.is_some(), inner));
            })
            .ok()
    };
    let threads = [world("overworld", &a, &b), world("nether", &b, &a)];
    let mut results = Vec::new();
    for _ in 0..2 {
        match rx.recv_timeout(std::time::Duration::from_secs(10)) {
            Ok(result) => results.push(result),
            Err(RecvTimeoutError::Timeout) => panic!("the two plugins deadlocked"),
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    assert!(
        threads
            .into_iter()
            .all(|t| t.is_some_and(|t| t.join().is_ok()))
    );
    // Both outer calls ran; at least one inner call was refused (both only if both threads
    // closed the cycle at once, which the shared registry rules out), the other ran.
    assert_eq!(results.len(), 2);
    assert!(results.iter().all(|&(outer, _)| outer));
    assert_eq!(results.iter().filter(|&&(_, inner)| inner).count(), 1);
}

#[test]
fn bukkit_command_permissions_default_to_everyone() {
    let host = PluginHost::empty();
    assert!(host.has_permission(1, "bukkit.command.plugins", false));
    assert!(host.has_permission(1, "bukkit.command.version", false));
    assert!(!host.has_permission(1, "bukkit.command.reload", false));
    assert!(host.has_permission(1, "bukkit.command.reload", true));
}

/// What the tick loop pays for `TICK_START`/`TICK_END` without a listener: the `wants_ticks`
/// test before each pair. Run: `cargo test --profile release-fast -p hybrid-plugin-host
/// --lib tick_events_without_listeners -- --ignored --nocapture`.
#[test]
#[ignore = "microbenchmark"]
fn tick_events_without_listeners() {
    let host = PluginHost::empty();
    let rounds: u64 = 10_000_000;
    let start = std::time::Instant::now();
    let mut fired = 0u64;
    for tick in 0..rounds {
        if std::hint::black_box(&host).wants_ticks() {
            host.tick_event(false, tick, 0, 0);
            host.tick_event(true, tick, 1, 1);
            fired += 1;
        }
    }
    let per = start.elapsed().as_nanos() / u128::from(rounds);
    println!("tick start/end without listeners: {per} ns per tick");
    assert_eq!(fired, 0);
}

/// A world of the handover tests: a list of what was done to it.
struct Log;

impl hybrid_handover::Lend for Log {
    type World<'a> = Vec<&'static str>;
}

/// What a callback holds while it waits for a plugin's lock: its world.
struct Holding<'a>(&'a hybrid_handover::Slot<Log>, &'a mut Vec<&'static str>);

impl crate::context::Held for Holding<'_> {
    fn hold(&mut self, wait: &mut dyn FnMut()) {
        self.0.hold(&mut *self.1, true, wait);
    }
}

#[allow(clippy::disallowed_methods, reason = "test threads")]
fn world_thread<R: Send + 'static>(
    name: &str,
    f: impl FnOnce() -> R + Send + 'static,
) -> std::thread::JoinHandle<R> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(f)
        .expect("spawn")
}

/// Way H with a serialized plugin's lock: world A's thread holds the lock and asks for world B
/// while B's thread waits for that lock. B's wait lends B, so A goes on and frees the lock.
#[test]
fn a_lock_wait_lends_its_world_to_the_lock_holder() {
    use hybrid_handover::{Slot, end_leases};
    let lock = Arc::new(SerialLock::default());
    let (a, b) = (
        Arc::new(Slot::<Log>::new("a")),
        Arc::new(Slot::<Log>::new("b")),
    );
    let (locked, wait_locked) = std::sync::mpsc::channel();
    let holder = {
        let (lock, a, b) = (Arc::clone(&lock), Arc::clone(&a), Arc::clone(&b));
        world_thread("world a", move || {
            let mut world = Vec::new();
            let guard = lock.lock(&mut Holding(&a, &mut world));
            let _ = locked.send(());
            // The gate holds the caller's own world while it waits for another one.
            let result = a.hold(&mut world, false, || b.call(false, |w, _| w.push("from a")));
            end_leases();
            drop(guard);
            result
        })
    };
    wait_locked.recv().expect("locked");
    let mut world = Vec::new();
    let guard = lock.lock(&mut Holding(&b, &mut world));
    assert!(guard.is_some());
    drop(guard);
    assert_eq!(holder.join().expect("world a"), Ok(()));
    assert_eq!(world, ["from a"]);
}

/// The same through a ring of three worlds: A holds the lock and asks for B, B asks for C, and
/// C waits for the lock. C's lock wait lends C to B, B's wait (or its next safe point) lends B
/// to A, A frees the lock.
#[test]
fn a_ring_of_three_worlds_through_a_plugin_lock_does_not_hang() {
    use hybrid_handover::{Slot, end_leases};
    let lock = Arc::new(SerialLock::default());
    let slots = ["a", "b", "c"].map(|name| Arc::new(Slot::<Log>::new(name)));
    let (locked, wait_locked) = std::sync::mpsc::channel();
    let a = {
        let (lock, slots) = (Arc::clone(&lock), slots.clone());
        world_thread("world a", move || {
            let mut world = Vec::new();
            let guard = lock.lock(&mut Holding(&slots[0], &mut world));
            let _ = locked.send(());
            let result = slots[0].hold(&mut world, false, || {
                slots[1].call(false, |w, _| w.push("a"))
            });
            end_leases();
            drop(guard);
            result
        })
    };
    wait_locked.recv().expect("locked");
    while !slots[1].pending() {
        std::thread::yield_now();
    }
    let b = {
        let slots = slots.clone();
        world_thread("world b", move || {
            let mut world = Vec::new();
            let result = slots[1].hold(&mut world, false, || {
                slots[2].call(false, |w, _| w.push("b"))
            });
            end_leases();
            // The world ticks on: its next safe points serve what still waits for it.
            while world.is_empty() {
                slots[1].serve(&mut world, true);
                std::thread::yield_now();
            }
            (result, world)
        })
    };
    let mut world = Vec::new();
    let guard = lock.lock(&mut Holding(&slots[2], &mut world));
    assert!(guard.is_some());
    drop(guard);
    // Got the lock without waiting (A was done): the next safe points serve B.
    while world.is_empty() {
        slots[2].serve(&mut world, true);
        std::thread::yield_now();
    }
    assert_eq!(a.join().expect("world a"), Ok(()));
    assert_eq!(b.join().expect("world b"), (Ok(()), vec!["a"]));
    assert_eq!(world, ["b"]);
}
