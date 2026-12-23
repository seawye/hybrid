//! Way H of plugin world access (`docs/architecture/plugin-world-access.md`): a thread that
//! needs a world it does not own gets it handed over by the world's owner at the owner's next
//! safe point, and every blocking wait of an owner keeps serving, so no wait cycle can hang.
//!
//! - **Slot.** Each world has one [`Slot`]: an atomic flag plus a small queue of requests. A
//!   thread without the world calls [`Slot::call`]: it posts a request and waits.
//! - **Safe points.** Whoever owns the world at the moment calls [`Slot::serve`] at its safe
//!   points (one relaxed load when nobody waits) and between ticks (a wake-up through the
//!   waker of [`Slot::wake_with`]). With a request waiting, it lends `&mut` world to the
//!   caller, whose thread then runs its call against it, nested events included, while the
//!   owner parks. Only one thread touches the world at a time.
//! - **Lease.** The lend lasts while the caller keeps calling: each further call of that
//!   thread uses it at once. It ends when the caller has been idle for [`IDLE_LEASE`], when
//!   other callers wait and the caller is between calls, or when the caller ends its leases
//!   ([`end_leases`], at the end of its callback). Then the owner serves the next caller.
//! - **Waits that serve.** Every blocking wait of an owner goes through [`owner_wait`] (lint
//!   `owner_waits` of `cargo xtask lints`). While it waits it lends the worlds this thread holds
//!   in a [`Slot::hold`] scope: what it can share at that moment. So every waiting owner keeps
//!   answering, and A waiting for B while B waits for A, a chain A → B → C → A, a plugin lock
//!   held by a thread that waits for a world, all resolve. A synchronous chunk load lends a
//!   view of its world to generator threads and to nobody else ([`as_generator`],
//!   [`Slot::hold_for_generators`]); what it cannot lend those that run its chunk jobs
//!   ([`as_job`]) it declines ([`Refused::Generator`]) instead of waiting for them forever. A
//!   request
//!   for more than a waiting owner can lend (the whole world while it holds the view of a
//!   step) from a thread that owner waits for, directly or through others' waits (a ring of
//!   worlds), is declined the same way ([`Refused::Cycle`]). A world lent to a thread that is
//!   between its calls is no such wait: its lender takes it back.
//! - **Lock holders help.** An owner that waits for a lock whose holder waits for it and that
//!   cannot serve the holder hands its own call to the holder ([`owner_wait_or_help`],
//!   [`offer_help`]): the holder runs it nested at its next wait, under the lock it holds, and
//!   the owner serves the holder at its next safe point. Waits through such a lock wait decline
//!   nothing ([`Refused::LockHolder`] only for a wait without help).
//! - **Open worlds.** A thread that holds worlds at a safe point and runs plugin code with them
//!   (a command, a scheduled task, a plugin's enable or disable) opens them for that code
//!   ([`Slot::open`], [`away`]): plugin code can block on threads that wait for these worlds
//!   (a Java plugin waiting for its own threads to end) and serves nothing there. While it runs
//!   outside host calls, a thread that waits for an open world takes it for its call itself;
//!   each host call takes them back first ([`back`]), waiting for a call that uses one.
//! - **Diagnostics.** A wait over [`LOG_AFTER`] is logged at debug level with its kind and
//!   world; one over [`REPORT_AFTER`] with the whole chain of waits: at debug level (a slow
//!   tick, which "Can't keep up!" shows, as on Paper), as a warning if the chain is a cycle or
//!   once the wait passes [`HANG_AFTER`]. Except a wait for a lent world: its thread holds
//!   nothing then, and a lender that is stuck shows in its own waits and the watchdog.
//!
//! The soundness argument of lending `&mut` across threads is in module `lend`, the only one
//! with `unsafe`; `cargo test` checks the protocol with threads, `--cfg loom` with the model
//! checker and Miri for undefined behaviour.

mod bell;
mod lend;
mod sync;

#[cfg(test)]
#[cfg(not(loom))]
mod tests;

#[cfg(all(test, loom))]
mod loom_tests;

pub use bell::{
    Helped, LockWait, PollingWait, ThreadToken, Waker, offer_help, owner_wait, owner_wait_for,
    owner_wait_or_help, thread_token, waker,
};
pub use lend::{
    Back, Owned, Slot, as_generator, as_job, as_part, away, back, end_leases, generating, withdraw,
};

use sync::Duration;

/// What a [`Slot`] lends: the world's type, by the lifetime of what it borrows. A family type
/// rather than the world type itself, so a world that borrows its parts for a step (a view of
/// a hook site) can be lent as well as an owned one.
pub trait Lend: 'static {
    /// The world, borrowing for `'a`.
    type World<'a>: ?Sized + 'a;
}

/// Why a [`Slot::call`] got no world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The world is gone: its slot was closed (unloaded) before it was lent.
    Closed,
    /// The owner waits for this thread's plugin lock and has no free view of the world that
    /// can make the call (none at all, or only a step's view for a call that needs the whole
    /// world): waiting would close a cycle.
    LockHolder,
    /// The owner waits for a synchronous chunk load this generator thread makes and cannot
    /// lend the world at the moment.
    Generator,
    /// The owner waits for this thread through a chain of other threads' waits (worlds that
    /// wait for each other in a ring) and has no free view of the world that can make the
    /// call: waiting would close a cycle.
    Cycle,
    /// This thread uses the world already (a call inside a call on it) or owns it and is not
    /// at a point where it may lend it.
    Reentrant,
}

/// The kinds of blocking waits of an owner ([`owner_wait`]), for the wait chains and how often
/// a wait whose end does not wake it looks again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// For a world another thread owns (H).
    Handover,
    /// For a lent world to come back.
    Lent,
    /// For a serialized plugin's lock.
    PluginLock,
    /// For the parts of a fork-join phase.
    Join,
    /// For the chunk jobs of a synchronous chunk load.
    ChunkLoad,
    /// For a chunk a thread that holds no world requested from a world's chunk pipeline, which
    /// loads it while the world ticks on.
    ChunkRequest,
    /// For the other world threads at a phase barrier.
    Barrier,
    /// For a message.
    Receive,
}

impl Wait {
    /// How long the wait sleeps at most before it checks its condition again. Waits whose end
    /// rings the waiting thread's doorbell only look again for the report of a long wait.
    fn poll(self) -> Duration {
        match self {
            Wait::Handover | Wait::Lent | Wait::PluginLock => REPORT_AFTER,
            Wait::Join => Duration::from_micros(200),
            Wait::ChunkLoad | Wait::Receive => Duration::from_millis(1),
            Wait::Barrier => Duration::from_millis(10),
            Wait::ChunkRequest => Duration::from_millis(100),
        }
    }

    /// Whether a wait of this kind over [`REPORT_AFTER`] is reported with its chain. Not a wait
    /// for a lent world: the borrower runs plugin code as long as it needs (a plugin's
    /// `onEnable` at the start), the waiting thread holds nothing meanwhile, and a stuck
    /// borrower shows in its own waits and the watchdog. Nor one for a requested chunk: it
    /// generates as long as it takes while its world ticks on, and the thread holds nothing.
    fn reported(self) -> bool {
        !matches!(self, Wait::Lent | Wait::ChunkRequest)
    }

    /// What the thread waits for, in the wait chains.
    fn what(self) -> &'static str {
        match self {
            Wait::Handover => "the world",
            Wait::Lent => "its lent world to come back",
            Wait::PluginLock => "a plugin's lock",
            Wait::Join => "the parts of a parallel phase",
            Wait::ChunkLoad => "a synchronous chunk load",
            Wait::ChunkRequest => "a chunk it requested",
            Wait::Barrier => "the other worlds at a phase barrier",
            Wait::Receive => "a message",
        }
    }
}

/// How long a lent world may sit idle under a lease before its owner takes it back.
pub const IDLE_LEASE: Duration = Duration::from_micros(10);

/// Waits longer than this are logged at debug level.
pub const LOG_AFTER: Duration = Duration::from_millis(1);

/// Waits longer than this are reported with the whole chain of waits: as a warning if it is a
/// cycle, else at debug level.
pub const REPORT_AFTER: Duration = Duration::from_secs(1);

/// Waits longer than this are a hang: reported as a warning with the whole chain of waits.
/// Paper's early watchdog warning comes after as long.
pub const HANG_AFTER: Duration = Duration::from_secs(10);
