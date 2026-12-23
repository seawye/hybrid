//! The lending protocol under the loom model checker: every interleaving of the atomics,
//! locks and wake-ups of a lend, a lease and two owners lending to each other.
//!
//! `RUSTFLAGS="--cfg loom" cargo test -p hybrid-handover --release loom`

use loom::sync::atomic::{AtomicBool, Ordering};
use loom::sync::{Arc, Mutex};

use crate::{Lend, Slot, Wait, Waker, end_leases, owner_wait, waker};

struct Num;

impl Lend for Num {
    type World<'a> = u32;
}

fn model(f: impl Fn() + Sync + Send + 'static) {
    let mut builder = loom::model::Builder::new();
    builder.preemption_bound = Some(2);
    builder.check(f);
}

#[test]
fn loom_a_lend_hands_the_world_over_and_back() {
    model(|| {
        let slot = Arc::new(Slot::<Num>::new("a"));
        let done = Arc::new(AtomicBool::new(false));
        let owner = waker();
        let caller = {
            let (slot, done) = (Arc::clone(&slot), Arc::clone(&done));
            loom::thread::spawn(move || {
                slot.call(false, |w, _| *w += 1).expect("lent");
                slot.call(false, |w, _| *w += 1).expect("leased");
                end_leases();
                done.store(true, Ordering::Release);
                owner.wake();
            })
        };
        let mut world = 0;
        slot.hold(&mut world, true, || {
            owner_wait(Wait::Receive, || done.load(Ordering::Acquire).then_some(()));
        });
        caller.join().expect("caller");
        assert_eq!(world, 2);
    });
}

/// Owner `me` of two: holds its world, calls the other's, and keeps serving until both are
/// done; wakes the other when it is done itself.
fn owner(
    me: usize,
    slots: &[Arc<Slot<Num>>; 2],
    done: &[AtomicBool; 2],
    wakers: &Mutex<[Option<Waker>; 2]>,
) -> u32 {
    wakers.lock().expect("wakers")[me] = Some(waker());
    let mut world = 0;
    slots[me].hold(&mut world, true, || {
        slots[1 - me].call(false, |w, _| *w += 1).expect("lent");
        end_leases();
        done[me].store(true, Ordering::Release);
        if let Some(other) = wakers.lock().expect("wakers")[1 - me].clone() {
            other.wake();
        }
        owner_wait(Wait::Receive, || {
            done[1 - me].load(Ordering::Acquire).then_some(())
        });
    });
    world
}

#[test]
fn loom_two_owners_lend_to_each_other() {
    model(|| {
        let slots = Arc::new([
            Arc::new(Slot::<Num>::new("a")),
            Arc::new(Slot::<Num>::new("b")),
        ]);
        let done = Arc::new([AtomicBool::new(false), AtomicBool::new(false)]);
        let wakers = Arc::new(Mutex::new([None, None]));
        let other = {
            let (slots, done, wakers) =
                (Arc::clone(&slots), Arc::clone(&done), Arc::clone(&wakers));
            loom::thread::spawn(move || owner(1, &slots, &done, &wakers))
        };
        assert_eq!(owner(0, &slots, &done, &wakers), 1);
        assert_eq!(other.join().expect("other"), 1);
    });
}

/// The plugin lock of [`loom_a_lock_waiter_hands_its_call_to_the_holder`].
#[derive(Default)]
struct Lock {
    held: AtomicBool,
    holder: loom::sync::atomic::AtomicU64,
    waiters: Mutex<Vec<Waker>>,
}

impl Lock {
    fn try_lock(&self) -> Option<()> {
        self.waiters.lock().expect("waiters").push(waker());
        self.held
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
            .then_some(())
    }

    fn unlock(&self) {
        self.holder.store(0, Ordering::Release);
        self.held.store(false, Ordering::Release);
        for waiter in self.waiters.lock().expect("waiters").drain(..) {
            waiter.wake();
        }
    }
}

/// Owner B waits for the lock of A, which waits for B's whole world while B owns it without a
/// frame: B's call runs on A (once), then B lends its world to A.
#[test]
fn loom_a_lock_waiter_hands_its_call_to_the_holder() {
    use crate::{LockWait, offer_help, owner_wait_or_help, thread_token};
    model(|| {
        let slot = Arc::new(Slot::<Num>::new("b"));
        let lock = Arc::new(Lock::default());
        let events = Arc::new(loom::sync::atomic::AtomicU32::new(0));
        let done = Arc::new(AtomicBool::new(false));
        lock.held.store(true, Ordering::Relaxed);
        lock.holder.store(thread_token().get(), Ordering::Relaxed);
        let holder = waker();
        let wakers = Arc::new(Mutex::new(None));
        let owner = {
            let (slot, lock, events, done, wakers) = (
                Arc::clone(&slot),
                Arc::clone(&lock),
                Arc::clone(&events),
                Arc::clone(&done),
                Arc::clone(&wakers),
            );
            loom::thread::spawn(move || {
                *wakers.lock().expect("wakers") = Some(waker());
                let owned = slot.own();
                let mut ran_here = false;
                loop {
                    if let LockWait::Ready(()) =
                        owner_wait_or_help(Wait::PluginLock, &holder, || lock.try_lock())
                    {
                        ran_here = true;
                        break;
                    }
                    let mut run = || {
                        if lock.holder.load(Ordering::Acquire) != thread_token().get() {
                            return false;
                        }
                        events.fetch_add(1, Ordering::Relaxed);
                        true
                    };
                    let helped = offer_help(&holder, || lock.try_lock(), &mut run);
                    if helped.ran {
                        break;
                    }
                    if helped.ready.is_some() {
                        ran_here = true;
                        break;
                    }
                }
                if ran_here {
                    events.fetch_add(1, Ordering::Relaxed);
                    lock.unlock();
                }
                drop(owned);
                let mut world = 0;
                slot.hold(&mut world, true, || {
                    owner_wait(Wait::Receive, || done.load(Ordering::Acquire).then_some(()));
                });
                world
            })
        };
        slot.call(true, |w, _| *w += 10).expect("lent");
        end_leases();
        lock.unlock();
        done.store(true, Ordering::Release);
        if let Some(owner) = wakers.lock().expect("wakers").clone() {
            owner.wake();
        }
        assert_eq!(owner.join().expect("owner"), 10);
        assert_eq!(events.load(Ordering::Relaxed), 1);
    });
}

/// A holder opens its world and runs plugin code that makes one host call; a caller takes the
/// open world, or waits for the holder's next safe point when it finds the gate shut.
#[test]
fn loom_a_caller_takes_an_open_world_between_host_calls() {
    use crate::{away, back};
    model(|| {
        let slot = Arc::new(Slot::<Num>::new("a"));
        let done = Arc::new(AtomicBool::new(false));
        let holder = waker();
        let caller = {
            let (slot, done) = (Arc::clone(&slot), Arc::clone(&done));
            loom::thread::spawn(move || {
                slot.call(false, |w, _| *w += 1).expect("taken or lent");
                end_leases();
                done.store(true, Ordering::Release);
                holder.wake();
            })
        };
        let mut world = 0;
        slot.open(&mut world, true, || {
            away(|| {
                let _host_call = back();
            });
        });
        world += 10;
        slot.hold(&mut world, true, || {
            owner_wait(Wait::Receive, || done.load(Ordering::Acquire).then_some(()));
        });
        caller.join().expect("caller");
        assert_eq!(world, 11);
    });
}
