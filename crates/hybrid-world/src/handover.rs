//! Safe, zero-`unsafe` Cross-World Handover prototype (**Hybrid World Access v2**).
//!
//! This module is intentionally **not** wired into the live server tick loop by default.
//! It provides a formally sound, panic-safe, deadlock-detecting ownership handover model
//! and transactional write-behind queue with explicit commit receipts, serving as the
//! verified prototype before any future `unsafe` fast-path (`loom` + `Miri`) integration.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`: zero UB, zero raw-pointer lifetime hazards.
//! - Mutual exclusion: at most one thread holds `&mut W` for any world at any time.
//! - Deadlock prevention: global wait-graph cycle check rejects circular waits immediately
//!   (`HandoverError::Cycle`) and reentrant acquisitions (`HandoverError::Reentrant`).
//! - Panic recovery: `catch_unwind` releases ownership and wait-graph edges cleanly and
//!   returns `HandoverError::Panicked` without poisoning the world lock.
//! - Cancellation & lifecycle: `CancellationToken`, `disable_plugin`, `close_world`, and
//!   `shutdown` cleanly abort pending work without leaking state.
//! - Write-behind honesty: a queued write's [`WriteReceipt`] stays `Pending` until
//!   `flush_writes` actually executes it and sets `Committed` (or `Aborted`/`Cancelled`).

#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Stable identifier of a world in the prototype registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorldKey(pub u32);

/// Stable identifier of a plugin owning queued write-behind operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PluginKey(pub u32);

/// Cooperative cancellation handle checked before world access and before commit.
#[derive(Debug, Clone, Default)]
pub struct CancellationToken(Arc<AtomicBool>);

impl CancellationToken {
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Errors returned by [`HandoverRegistry`] operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoverError {
    /// World does not exist or has been unloaded / server is shutting down.
    Closed,
    /// Calling thread already holds this world.
    Reentrant,
    /// Acquiring this world would form a wait cycle (e.g. A -> B -> A).
    Cycle,
    /// Request was cancelled before acquisition or commit.
    Cancelled,
    /// Plugin callback panicked; ownership and wait edges were recovered cleanly.
    Panicked,
    /// Owning plugin was disabled before a queued write executed.
    PluginDisabled,
}

/// Observable status of a queued write-behind operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ReceiptState {
    Pending = 0,
    Committed = 1,
    Aborted = 2,
    Cancelled = 3,
}

/// Explicit handle returned when queueing a write-behind mutation.
/// Never reports `Committed` until `flush_writes` actually finishes running the write.
#[derive(Debug, Clone)]
pub struct WriteReceipt(Arc<AtomicU8>);

impl WriteReceipt {
    fn pending() -> Self {
        Self(Arc::new(AtomicU8::new(ReceiptState::Pending as u8)))
    }

    fn set(&self, state: ReceiptState) {
        self.0.store(state as u8, Ordering::Release);
    }

    pub fn state(&self) -> ReceiptState {
        match self.0.load(Ordering::Acquire) {
            1 => ReceiptState::Committed,
            2 => ReceiptState::Aborted,
            3 => ReceiptState::Cancelled,
            _ => ReceiptState::Pending,
        }
    }

    pub fn is_committed(&self) -> bool {
        self.state() == ReceiptState::Committed
    }
}

type QueuedOp<W> = Box<dyn FnOnce(&mut W) + Send>;

struct PendingWrite<W> {
    plugin: PluginKey,
    token: CancellationToken,
    receipt: WriteReceipt,
    op: QueuedOp<W>,
}

struct Coordinator {
    /// Current owning thread id per world (using unique synthetic u64 thread ids).
    owners: HashMap<WorldKey, u64>,
    /// Current world a thread is waiting to acquire.
    waiting: HashMap<u64, WorldKey>,
    /// Worlds closed by unload or shutdown.
    closed: HashSet<WorldKey>,
    /// Global shutdown flag.
    shutting_down: bool,
    /// Disabled plugin ids whose pending writes must not commit.
    disabled_plugins: HashSet<PluginKey>,
}

impl Coordinator {
    fn new() -> Self {
        Self {
            owners: HashMap::new(),
            waiting: HashMap::new(),
            closed: HashSet::new(),
            shutting_down: false,
            disabled_plugins: HashSet::new(),
        }
    }

    /// Returns `true` if `thread` waiting for `target` creates a cycle in the ownership graph.
    fn would_cycle(&self, thread: u64, target: WorldKey) -> bool {
        let mut cur_world = target;
        let mut visited = HashSet::new();
        while let Some(&owner) = self.owners.get(&cur_world) {
            if owner == thread {
                return true;
            }
            if !visited.insert(owner) {
                return true;
            }
            match self.waiting.get(&owner) {
                Some(&next_world) => cur_world = next_world,
                None => return false,
            }
        }
        false
    }
}

struct WorldSlot<W> {
    data: Mutex<Option<W>>,
    pending_writes: Mutex<VecDeque<PendingWrite<W>>>,
}

static NEXT_THREAD_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static THREAD_ID: u64 = NEXT_THREAD_ID.fetch_add(1, Ordering::Relaxed);
}

fn current_thread_id() -> u64 {
    THREAD_ID.with(|id| *id)
}

fn lock_unpoison<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Safe cross-world ownership handover & write-behind prototype registry.
pub struct HandoverRegistry<W: Send + 'static> {
    coord: Mutex<Coordinator>,
    worlds: Mutex<HashMap<WorldKey, Arc<WorldSlot<W>>>>,
}

// Releases prototype ownership and wait edges on success, error, and unwind.
struct Release<'a, W: Send + 'static> {
    reg: &'a HandoverRegistry<W>,
    key: WorldKey,
    tid: u64,
}

impl<W: Send + 'static> Drop for Release<'_, W> {
    fn drop(&mut self) {
        let mut coord = lock_unpoison(&self.reg.coord);
        if coord.owners.get(&self.key).copied() == Some(self.tid) {
            coord.owners.remove(&self.key);
        }
        coord.waiting.remove(&self.tid);
    }
}

impl<W: Send + 'static> std::fmt::Debug for HandoverRegistry<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HandoverRegistry").finish_non_exhaustive()
    }
}

impl<W: Send + 'static> Default for HandoverRegistry<W> {
    fn default() -> Self {
        Self::new()
    }
}

impl<W: Send + 'static> HandoverRegistry<W> {
    pub fn new() -> Self {
        Self {
            coord: Mutex::new(Coordinator::new()),
            worlds: Mutex::new(HashMap::new()),
        }
    }

    pub fn register_world(&self, key: WorldKey, world: W) {
        let slot = Arc::new(WorldSlot {
            data: Mutex::new(Some(world)),
            pending_writes: Mutex::new(VecDeque::new()),
        });
        lock_unpoison(&self.worlds).insert(key, slot);
        lock_unpoison(&self.coord).closed.remove(&key);
    }

    /// Executes `f` with exclusive `&mut W` access to `key`, checking cancellation,
    /// reentrancy, wait-graph cycles, world lifecycle, and recovering cleanly from panics.
    pub fn with_world<R>(
        &self,
        key: WorldKey,
        token: &CancellationToken,
        f: impl FnOnce(&mut W) -> R,
    ) -> Result<R, HandoverError> {
        if token.is_cancelled() {
            return Err(HandoverError::Cancelled);
        }
        let slot = lock_unpoison(&self.worlds)
            .get(&key)
            .cloned()
            .ok_or(HandoverError::Closed)?;
        let tid = current_thread_id();
        // Do not hold the coordinator lock while owner_wait serves live world slots.
        // Receive polls at most every millisecond, including cancellation and shutdown.
        hybrid_handover::owner_wait(hybrid_handover::Wait::Receive, || {
            let mut coord = lock_unpoison(&self.coord);
            if coord.shutting_down || coord.closed.contains(&key) {
                coord.waiting.remove(&tid);
                return Some(Err(HandoverError::Closed));
            }
            if token.is_cancelled() {
                coord.waiting.remove(&tid);
                return Some(Err(HandoverError::Cancelled));
            }
            match coord.owners.get(&key).copied() {
                None => {
                    coord.waiting.remove(&tid);
                    coord.owners.insert(key, tid);
                    Some(Ok(()))
                }
                Some(owner) if owner == tid => Some(Err(HandoverError::Reentrant)),
                Some(_) => {
                    if coord.would_cycle(tid, key) {
                        coord.waiting.remove(&tid);
                        Some(Err(HandoverError::Cycle))
                    } else {
                        coord.waiting.insert(tid, key);
                        None
                    }
                }
            }
        })?;
        let _release = Release {
            reg: self,
            key,
            tid,
        };
        let mut guard = lock_unpoison(&slot.data);
        let Some(world) = guard.as_mut() else {
            return Err(HandoverError::Closed);
        };
        match catch_unwind(AssertUnwindSafe(|| f(world))) {
            Ok(v) => Ok(v),
            Err(_) => Err(HandoverError::Panicked),
        }
    }

    /// Reads from `key` safely through the same handover ownership guard.
    pub fn read_world<R>(
        &self,
        key: WorldKey,
        token: &CancellationToken,
        f: impl FnOnce(&W) -> R,
    ) -> Result<R, HandoverError> {
        self.with_world(key, token, |w| f(w))
    }

    /// Queues a write-behind operation. The returned [`WriteReceipt`] stays `Pending`
    /// until [`Self::flush_writes`] executes and commits it.
    pub fn queue_write(
        &self,
        key: WorldKey,
        plugin: PluginKey,
        token: CancellationToken,
        op: impl FnOnce(&mut W) + Send + 'static,
    ) -> Result<WriteReceipt, HandoverError> {
        let receipt = WriteReceipt::pending();
        if token.is_cancelled() {
            receipt.set(ReceiptState::Cancelled);
            return Err(HandoverError::Cancelled);
        }
        {
            let coord = lock_unpoison(&self.coord);
            if coord.shutting_down || coord.closed.contains(&key) {
                receipt.set(ReceiptState::Aborted);
                return Err(HandoverError::Closed);
            }
            if coord.disabled_plugins.contains(&plugin) {
                receipt.set(ReceiptState::Aborted);
                return Err(HandoverError::PluginDisabled);
            }
        }
        let slot = lock_unpoison(&self.worlds)
            .get(&key)
            .cloned()
            .ok_or_else(|| {
                receipt.set(ReceiptState::Aborted);
                HandoverError::Closed
            })?;
        lock_unpoison(&slot.pending_writes).push_back(PendingWrite {
            plugin,
            token,
            receipt: receipt.clone(),
            op: Box::new(op),
        });
        Ok(receipt)
    }

    /// Flushes queued write-behind operations for `key`, updating each [`WriteReceipt`]
    /// only after the operation has actually run (or been cancelled/aborted).
    /// Returns `(committed, aborted_or_cancelled)`.
    pub fn flush_writes(&self, key: WorldKey) -> Result<(usize, usize), HandoverError> {
        let slot = lock_unpoison(&self.worlds)
            .get(&key)
            .cloned()
            .ok_or(HandoverError::Closed)?;
        let batch: Vec<PendingWrite<W>> = lock_unpoison(&slot.pending_writes).drain(..).collect();
        if batch.is_empty() {
            return Ok((0, 0));
        }
        let token = CancellationToken::new();
        self.with_world(key, &token, |world| {
            let mut committed = 0usize;
            let mut skipped = 0usize;
            for item in batch {
                let disabled = lock_unpoison(&self.coord)
                    .disabled_plugins
                    .contains(&item.plugin);
                if item.token.is_cancelled() {
                    item.receipt.set(ReceiptState::Cancelled);
                    skipped += 1;
                    continue;
                }
                if disabled {
                    item.receipt.set(ReceiptState::Aborted);
                    skipped += 1;
                    continue;
                }
                if let Ok(()) = catch_unwind(AssertUnwindSafe(|| (item.op)(world))) {
                    item.receipt.set(ReceiptState::Committed);
                    committed += 1;
                } else {
                    item.receipt.set(ReceiptState::Aborted);
                    skipped += 1;
                }
            }
            (committed, skipped)
        })
    }

    /// Marks `plugin` disabled and aborts all of its pending write-behind ops across worlds.
    pub fn disable_plugin(&self, plugin: PluginKey) {
        lock_unpoison(&self.coord).disabled_plugins.insert(plugin);
        let slots: Vec<Arc<WorldSlot<W>>> = lock_unpoison(&self.worlds).values().cloned().collect();
        for slot in slots {
            let mut q = lock_unpoison(&slot.pending_writes);
            q.retain(|item| {
                if item.plugin == plugin {
                    item.receipt.set(ReceiptState::Aborted);
                    false
                } else {
                    true
                }
            });
        }
    }

    /// Closes a single world (unload), aborting pending writes and waking blocked callers.
    pub fn close_world(&self, key: WorldKey) {
        {
            let mut coord = lock_unpoison(&self.coord);
            coord.closed.insert(key);
        }
        if let Some(slot) = lock_unpoison(&self.worlds).remove(&key) {
            for item in lock_unpoison(&slot.pending_writes).drain(..) {
                item.receipt.set(ReceiptState::Aborted);
            }
            *lock_unpoison(&slot.data) = None;
        }
    }

    /// Shuts down all worlds cleanly and wakes all blocked callers.
    pub fn shutdown(&self) {
        let keys: Vec<WorldKey> = {
            let mut coord = lock_unpoison(&self.coord);
            coord.shutting_down = true;
            lock_unpoison(&self.worlds).keys().copied().collect()
        };
        for key in keys {
            self.close_world(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;

    use super::*;

    #[derive(Default)]
    struct TestWorld {
        value: i64,
        log: Vec<&'static str>,
    }

    #[test]
    fn cross_world_read_and_write() {
        let reg = HandoverRegistry::new();
        let (a, b) = (WorldKey(0), WorldKey(1));
        reg.register_world(
            a,
            TestWorld {
                value: 10,
                log: vec![],
            },
        );
        reg.register_world(
            b,
            TestWorld {
                value: 20,
                log: vec![],
            },
        );
        let tok = CancellationToken::new();
        let sum = reg
            .with_world(a, &tok, |wa| {
                wa.value += 5;
                reg.read_world(b, &tok, |wb| wa.value + wb.value)
            })
            .unwrap()
            .unwrap();
        assert_eq!(sum, 35);
    }

    #[test]
    fn reentrant_access_returns_error() {
        let reg = HandoverRegistry::new();
        let a = WorldKey(0);
        reg.register_world(a, TestWorld::default());
        let tok = CancellationToken::new();
        let inner = reg
            .with_world(a, &tok, |_| reg.with_world(a, &tok, |_| 1))
            .unwrap();
        assert_eq!(inner, Err(HandoverError::Reentrant));
    }

    #[test]
    fn circular_dependency_detected_without_deadlock() {
        let reg = Arc::new(HandoverRegistry::new());
        let (a, b) = (WorldKey(0), WorldKey(1));
        reg.register_world(a, TestWorld::default());
        reg.register_world(b, TestWorld::default());
        let bar = Arc::new(Barrier::new(2));
        let tok = CancellationToken::new();
        let r1 = Arc::clone(&reg);
        let b1 = Arc::clone(&bar);
        let t1 = tok.clone();
        let j1 = hybrid_platform::thread::named("prototype-handover-test".into())
            .spawn(move || {
                r1.with_world(a, &t1, |_| {
                    b1.wait();
                    r1.with_world(b, &t1, |_| ())
                })
            })
            .expect("spawn");
        let r2 = Arc::clone(&reg);
        let b2 = Arc::clone(&bar);
        let t2 = tok.clone();
        let j2 = hybrid_platform::thread::named("prototype-handover-test".into())
            .spawn(move || {
                r2.with_world(b, &t2, |_| {
                    b2.wait();
                    r2.with_world(a, &t2, |_| ())
                })
            })
            .expect("spawn");
        let res1 = j1.join().unwrap().unwrap();
        let res2 = j2.join().unwrap().unwrap();
        assert!(
            res1 == Err(HandoverError::Cycle) || res2 == Err(HandoverError::Cycle),
            "at least one thread must break the cycle: {res1:?}, {res2:?}"
        );
    }

    #[test]
    fn cancellation_and_panic_recover_cleanly() {
        let reg = HandoverRegistry::new();
        let a = WorldKey(0);
        reg.register_world(
            a,
            TestWorld {
                value: 7,
                log: vec![],
            },
        );
        let cancelled = CancellationToken::new();
        cancelled.cancel();
        assert_eq!(
            reg.with_world(a, &cancelled, |w| w.value),
            Err(HandoverError::Cancelled)
        );
        let ok = CancellationToken::new();
        assert_eq!(
            reg.with_world(a, &ok, |_| panic!("boom")),
            Err(HandoverError::Panicked)
        );
        assert_eq!(reg.read_world(a, &ok, |w| w.value), Ok(7));
    }

    #[test]
    fn cancellation_interrupts_wait_before_owner_releases_world() {
        use hybrid_handover::{Wait, owner_wait};
        use std::time::{Duration, Instant};

        let reg = Arc::new(HandoverRegistry::new());
        let key = WorldKey(0);
        reg.register_world(key, TestWorld::default());
        let token = CancellationToken::new();
        let cancelled = token.clone();
        let other = Arc::clone(&reg);
        let (send, receive) = std::sync::mpsc::channel();
        let waiter = reg
            .with_world(key, &CancellationToken::new(), |_| {
                let waiter = hybrid_platform::thread::named("prototype-cancel-test".into())
                    .spawn(move || {
                        let result = other.with_world(key, &cancelled, |_| ());
                        send.send(result).expect("receiver");
                    })
                    .expect("spawn");
                let deadline = Instant::now() + Duration::from_secs(5);
                owner_wait(Wait::Receive, || {
                    assert!(
                        Instant::now() < deadline,
                        "waiter never entered ownership wait"
                    );
                    (!lock_unpoison(&reg.coord).waiting.is_empty()).then_some(())
                });
                token.cancel();
                let result = owner_wait(Wait::Receive, || {
                    assert!(Instant::now() < deadline, "cancelled waiter did not return");
                    receive.try_recv().ok()
                });
                assert_eq!(result, Err(HandoverError::Cancelled));
                waiter
            })
            .expect("owner");
        waiter.join().expect("waiter");
        assert!(lock_unpoison(&reg.coord).waiting.is_empty());
    }

    #[test]
    fn write_behind_receipt_only_commits_after_flush() {
        let reg = HandoverRegistry::new();
        let a = WorldKey(0);
        let p = PluginKey(1);
        reg.register_world(a, TestWorld::default());
        let receipt = reg
            .queue_write(a, p, CancellationToken::new(), |w| {
                w.value += 42;
                w.log.push("write1");
            })
            .unwrap();
        assert_eq!(receipt.state(), ReceiptState::Pending);
        let (committed, skipped) = reg.flush_writes(a).unwrap();
        assert_eq!((committed, skipped), (1, 0));
        assert!(receipt.is_committed());
        assert_eq!(
            reg.read_world(a, &CancellationToken::new(), |w| w.value),
            Ok(42)
        );
    }

    #[test]
    fn plugin_disable_and_world_unload_abort_pending_writes() {
        let reg = HandoverRegistry::new();
        let a = WorldKey(0);
        let (p1, p2) = (PluginKey(1), PluginKey(2));
        reg.register_world(a, TestWorld::default());
        let r1 = reg
            .queue_write(a, p1, CancellationToken::new(), |w| w.value += 1)
            .unwrap();
        let r2 = reg
            .queue_write(a, p2, CancellationToken::new(), |w| w.value += 10)
            .unwrap();
        reg.disable_plugin(p1);
        assert_eq!(r1.state(), ReceiptState::Aborted);
        assert_eq!(reg.flush_writes(a), Ok((1, 0)));
        assert!(r2.is_committed());
        let r3 = reg
            .queue_write(a, p2, CancellationToken::new(), |w| w.value += 100)
            .unwrap();
        reg.close_world(a);
        assert_eq!(r3.state(), ReceiptState::Aborted);
        assert_eq!(
            reg.read_world(a, &CancellationToken::new(), |w| w.value),
            Err(HandoverError::Closed)
        );
    }

    #[test]
    fn deadlock_stress_multi_thread() {
        let reg = Arc::new(HandoverRegistry::new());
        for i in 0..4 {
            reg.register_world(WorldKey(i), TestWorld::default());
        }
        let mut handles = Vec::new();
        for tid in 0..4_u32 {
            let r = Arc::clone(&reg);
            handles.push(
                hybrid_platform::thread::named("prototype-handover-test".into())
                    .spawn(move || {
                        let tok = CancellationToken::new();
                        for step in 0..150_u32 {
                            let w1 = WorldKey((tid + step) % 4);
                            let w2 = WorldKey((tid + step + 1) % 4);
                            let _ = r.with_world(w1, &tok, |a| {
                                a.value += 1;
                                let _ = r.with_world(w2, &tok, |b| b.value += 1);
                            });
                        }
                    })
                    .expect("spawn"),
            );
        }
        for h in handles {
            h.join().unwrap();
        }
        reg.shutdown();
    }
}
