//! Open worlds (module docs of `lend`, point 6): worlds a thread holds at a safe point and
//! opens while it runs plugin code, which a thread that waits for one takes for its call.

use std::marker::PhantomData;

use super::{
    Check, Core, IN_CALL, Lend, Local, Request, Slot, Wait, bell, held, lease_word, local, lock,
    run,
};
use crate::bell::Doorbell;
use crate::sync::{Arc, AtomicPtr, AtomicU8, Ordering, fence};

/// [`Gate::state`]: the thread that opened worlds runs its own code (a host call, or before
/// or after [`away`]); nobody else may use them.
pub(super) const SHUT: u8 = 0;
/// It runs plugin code outside host calls ([`away`]): a thread that waits for one of its open
/// worlds may take it.
pub(super) const AWAY: u8 = 1;
/// A thread uses one of its open worlds for one call.
pub(super) const TAKEN: u8 = 2;

/// Whether the worlds a thread opened may be taken now (module docs, point 6). One per
/// thread, shared by the worlds it opens.
#[derive(Debug)]
pub(crate) struct Gate {
    state: AtomicU8,
    /// The thread that opened the worlds: a taker rings it when it gives a world back.
    holder: Arc<Doorbell>,
}

/// A world a thread opened ([`Slot::open`]), in the slot's state while the scope lasts.
#[derive(Debug)]
pub(super) struct OpenWorld {
    /// The address of the scope's `&mut L::World` local, as [`Frame::world`].
    world: AtomicPtr<()>,
    /// Whether it is the whole world, not a view of a step.
    whole: bool,
    gate: Arc<Gate>,
}

impl<L: Lend> Slot<L> {
    /// Runs `f` with `world` open (module docs, point 6): while this thread runs plugin code
    /// inside `f` ([`away`]) outside host calls ([`back`]), a thread that waits for the world
    /// takes it for its call itself, so plugin code that blocks on such a thread (a Java
    /// plugin waiting for its own threads to end) does not hang. Only for a world this thread
    /// holds at a safe point, where a taker may make any call (a command, a scheduled task, a
    /// plugin's enable or disable). Inside a hold or a host call it only runs `f`. `whole` as
    /// for [`Slot::serve`].
    pub fn open<R>(&self, world: &mut L::World<'_>, whole: bool, f: impl FnOnce() -> R) -> R {
        let gate = local(|l| {
            let nested = l.away.get() || l.back.get() > 0 || !l.holds.borrow().is_empty();
            (!nested).then(|| {
                let mut gate = l.gate.borrow_mut();
                Arc::clone(gate.get_or_insert_with(|| {
                    Arc::new(Gate {
                        state: AtomicU8::new(SHUT),
                        holder: bell::bell(),
                    })
                }))
            })
        })
        .flatten();
        let Some(gate) = gate else {
            return f();
        };
        let mut world = world;
        let address: *mut () = (&raw mut world).cast();
        lock(&self.core.state).open.push(OpenWorld {
            world: AtomicPtr::new(address),
            whole,
            gate,
        });
        local(|l| l.opened.borrow_mut().push(Arc::clone(&self.core)));
        let _opening = Opening {
            core: &self.core,
            address,
        };
        f()
    }

    /// Takes a world another thread opened and runs plugin code with now ([`away`]) for one
    /// call of this thread (module docs, point 6). `queued`: this thread's request, taken out
    /// of the queue with it; `None` when the request is out of the queue already (an owner
    /// lends the world to it).
    pub(super) fn take_open(&self, whole: bool, queued: Option<&Arc<Request>>) -> Option<Took> {
        // Pairs with the fence of `reopen`: either the holder sees this thread's request and
        // rings it, or this thread sees the open gate.
        fence(Ordering::SeqCst);
        let mut state = lock(&self.core.state);
        if state.closed || state.open.is_empty() {
            return None;
        }
        let queued_at = match queued {
            Some(request) => Some(state.queue.iter().position(|r| Arc::ptr_eq(r, request))?),
            None => None,
        };
        let me = bell::bell();
        let open = state.open.iter().rev().find(|o| {
            (o.whole || !whole)
                && !Arc::ptr_eq(&o.gate.holder, &me)
                && o.gate
                    .state
                    .compare_exchange(AWAY, TAKEN, Ordering::Acquire, Ordering::Relaxed)
                    .is_ok()
        })?;
        let (world, lent_whole, gate) = (
            open.world.load(Ordering::Relaxed),
            open.whole,
            Arc::clone(&open.gate),
        );
        if let Some(at) = queued_at {
            state.queue.remove(at);
            if state.queue.is_empty() {
                self.core.pending.store(false, Ordering::Relaxed);
            }
        }
        drop(state);
        Some(self.took(world, lent_whole, gate, whole, false))
    }
}

impl<L: Lend> Slot<L> {
    /// The world this thread opened, for one of its own calls while its gate is shut (in a
    /// host call, [`back`]): no other thread uses it then (module docs, point 6). `None` when
    /// this thread has not opened it, it is not whole where `whole` asks so, or the thread
    /// runs plugin code with it open.
    pub(super) fn own_open(&self, whole: bool) -> Option<Took> {
        let shut = local(|l| l.back.get() > 0 || !l.away.get()) == Some(true);
        if !shut {
            return None;
        }
        let me = bell::bell();
        let state = lock(&self.core.state);
        let open = state
            .open
            .iter()
            .rev()
            .find(|o| Arc::ptr_eq(&o.gate.holder, &me))?;
        if whole && !open.whole {
            return None;
        }
        let (world, lent_whole, gate) = (
            open.world.load(Ordering::Relaxed),
            open.whole,
            Arc::clone(&open.gate),
        );
        drop(state);
        Some(self.took(world, lent_whole, gate, whole, true))
    }

    /// Whether this thread opened the world and may use it now ([`Slot::own_open`]), not
    /// holding it in a frame or using it already: a hold inside its host call holds it
    /// through such a call.
    pub fn opened_here(&self) -> bool {
        if held(&self.core).is_some()
            || local(|l| l.took.borrow().iter().any(|c| Arc::ptr_eq(c, &self.core))) != Some(false)
        {
            return false;
        }
        let me = bell::bell();
        lock(&self.core.state)
            .open
            .iter()
            .any(|o| Arc::ptr_eq(&o.gate.holder, &me))
    }

    /// A call of this thread on an open world at `world`, its lease in the call from the start;
    /// `own`: a world this thread opened itself ([`Slot::own_open`]).
    fn took(
        &self,
        world: *mut (),
        lent_whole: bool,
        gate: Arc<Gate>,
        whole: bool,
        own: bool,
    ) -> Took {
        local(|l| l.took.borrow_mut().push(Arc::clone(&self.core)));
        // The call runs as on a lent world (`run`), its lease in the call from the start.
        let request = self.request(whole);
        request.world.store(world, Ordering::Relaxed);
        request.lent_whole.store(lent_whole, Ordering::Relaxed);
        request
            .lease
            .store(lease_word(0, IN_CALL), Ordering::Relaxed);
        if !own {
            *lock(&request.lender) = Some(Arc::clone(&gate.holder));
        }
        Took {
            core: Arc::clone(&self.core),
            request,
            gate,
            own,
        }
    }
}

/// An open world this thread took for one call ([`Slot::take_open`]).
pub(super) struct Took {
    core: Arc<Core>,
    /// The call's lease, `IN_CALL`, with the world's address.
    request: Arc<Request>,
    gate: Arc<Gate>,
    /// A world this thread opened itself: its gate stays shut ([`Slot::own_open`]).
    own: bool,
}

impl Took {
    /// Runs `f` on the taken world, then gives it back, also on unwind.
    pub(super) fn run<L: Lend, R>(
        self,
        f: impl for<'x> FnOnce(&'x mut L::World<'x>, bool) -> R,
    ) -> R {
        let _back = GiveBack(&self);
        run::<L, R>(&self.request, f)
    }
}

/// Gives a taken open world back to its holder when the call ends (module docs, point 6).
struct GiveBack<'a>(&'a Took);

impl Drop for GiveBack<'_> {
    fn drop(&mut self) {
        let took = self.0;
        local(|l| {
            let mut list = l.took.borrow_mut();
            if let Some(at) = list.iter().rposition(|c| Arc::ptr_eq(c, &took.core)) {
                list.remove(at);
            }
        });
        if took.own {
            return;
        }
        took.gate.state.store(AWAY, Ordering::Release);
        took.gate.holder.ring();
        // Another thread that waits for the world takes it now.
        if took.core.pending.load(Ordering::Relaxed) {
            ring_queued(&took.core);
        }
    }
}

/// Takes a world this thread opened ([`Slot::open`]) off its slot when the scope ends.
struct Opening<'a> {
    core: &'a Arc<Core>,
    address: *mut (),
}

impl Drop for Opening<'_> {
    fn drop(&mut self) {
        let mut state = lock(&self.core.state);
        let at = state
            .open
            .iter()
            .rposition(|o| o.world.load(Ordering::Relaxed) == self.address);
        let open = at.map(|at| state.open.remove(at));
        drop(state);
        // `away` shut the gate when it ended; off the slot, no thread takes the world again.
        if let Some(open) = open {
            shut(&open.gate);
        }
        local(|l| {
            let mut opened = l.opened.borrow_mut();
            if let Some(at) = opened.iter().rposition(|c| Arc::ptr_eq(c, self.core)) {
                opened.remove(at);
            }
        });
    }
}

/// Runs `f`, plugin code, with the worlds this thread opened ([`Slot::open`]) open to the
/// threads that wait for them: they take them for their calls while `f` runs outside host
/// calls, and each host call takes them back first ([`back`]). Only `f()` when this thread
/// has none open, or inside a host call or another `away`.
pub fn away<R>(f: impl FnOnce() -> R) -> R {
    let gate = local(|l| {
        if l.away.get() || l.back.get() > 0 || l.opened.borrow().is_empty() {
            return None;
        }
        let gate = l.gate.borrow().clone()?;
        l.away.set(true);
        Some(gate)
    })
    .flatten();
    let Some(gate) = gate else {
        return f();
    };
    let away = Away(gate);
    local(|l| reopen(&away.0, l));
    f()
}

/// Shuts the gate when plugin code with open worlds ends, also on unwind.
struct Away(Arc<Gate>);

impl Drop for Away {
    fn drop(&mut self) {
        shut(&self.0);
        local(|l| l.away.set(false));
    }
}

/// Takes the worlds this thread opened back for a host call ([`away`]): until the guard drops
/// they are this thread's alone, waiting for a thread that uses one now; then they are open
/// again. A thread with none open only counts its host calls.
pub fn back() -> Back {
    // Every host call passes here: the gate is used in place, and only a wait keeps a handle.
    let (shuts, taken) = local(|l| {
        let depth = l.back.get();
        l.back.set(depth + 1);
        if depth > 0 || !l.away.get() {
            return (false, None);
        }
        let gate = l.gate.borrow();
        let taken = gate.as_ref().filter(|gate| !try_shut(gate));
        (gate.is_some(), taken.map(Arc::clone))
    })
    .unwrap_or_default();
    if let Some(gate) = taken {
        shut(&gate);
    }
    Back {
        shuts,
        thread: PhantomData,
    }
}

/// A host call of this thread ([`back`]); it stays on the thread.
#[derive(Debug)]
#[must_use = "the worlds are back only while the guard lives"]
pub struct Back {
    /// Whether this host call shut the thread's gate and opens it again.
    shuts: bool,
    thread: PhantomData<*const ()>,
}

impl Drop for Back {
    fn drop(&mut self) {
        local(|l| {
            l.back.set(l.back.get().saturating_sub(1));
            if self.shuts
                && let Some(gate) = l.gate.borrow().as_ref()
            {
                reopen(gate, l);
            }
        });
    }
}

/// Takes every world this thread opened off its slot for the rest of its scope, in a host
/// call ([`back`]) that is about to move or drop worlds it holds (it loads or unloads one):
/// no thread takes them from then on (module docs, point 6).
pub fn withdraw() {
    local(|l| {
        debug_assert!(
            !l.away.get() || l.back.get() > 0,
            "withdraw outside a host call"
        );
        let me = bell::bell();
        for core in l.opened.borrow().iter() {
            lock(&core.state)
                .open
                .retain(|o| !Arc::ptr_eq(&o.gate.holder, &me));
        }
    });
}

/// Opens the gate of this thread's open worlds and rings the threads that wait for them; `l`
/// is this thread's state.
fn reopen(gate: &Gate, l: &Local) {
    gate.state.store(AWAY, Ordering::Release);
    // Pairs with the fence of `take_open`: either this thread sees a request posted meanwhile
    // and rings its caller, or that caller sees the open gate.
    fence(Ordering::SeqCst);
    for core in l.opened.borrow().iter() {
        if core.pending.load(Ordering::Relaxed) {
            ring_queued(core);
        }
    }
}

/// Shuts the gate of this thread's open worlds unless a thread uses one now.
fn try_shut(gate: &Gate) -> bool {
    matches!(
        gate.state
            .compare_exchange(AWAY, SHUT, Ordering::Acquire, Ordering::Relaxed),
        Ok(_) | Err(SHUT)
    )
}

/// Shuts the gate of this thread's open worlds, after the thread that uses one gave it back.
fn shut(gate: &Gate) {
    if try_shut(gate) {
        return;
    }
    bell::wait_for(Wait::Lent, None, None, || {
        if try_shut(gate) {
            Check::Done(())
        } else {
            Check::Sleep(crate::REPORT_AFTER)
        }
    });
}

/// Rings the callers that wait for the world of `core`.
fn ring_queued(core: &Core) {
    for request in &lock(&core.state).queue {
        request.caller.ring();
    }
}
