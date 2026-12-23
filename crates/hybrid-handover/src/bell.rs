//! Each thread's doorbell, and the blocking waits of owners ([`owner_wait`]) with their
//! diagnostics.

use std::fmt::Write as _;

use crate::lend::{self, Core, Help, Request};
use crate::sync::{
    Arc, AtomicBool, AtomicU32, Duration, Instant, Mutex, Ordering, Sleep, lock, now,
};
use crate::{HANG_AFTER, LOG_AFTER, REPORT_AFTER, Wait};

/// What wakes a thread from its waits: a request for a world it holds, a lender that hands a
/// world over, a caller that hands one back or goes idle.
#[derive(Debug)]
pub(crate) struct Doorbell {
    rung: AtomicBool,
    /// How many lends of this thread wait for their world to come back (nested): it cannot
    /// take a world offered to it meanwhile (`lend`, liveness).
    pub(crate) lending: AtomicU32,
    /// The order of the doorbells, which decides who withdraws an offer (`lend`, liveness).
    pub(crate) rank: u64,
    /// Whether calls of lock waiters wait in [`Doorbell::helps`]: the one relaxed load of a
    /// wait for them.
    pub(crate) asked: AtomicBool,
    /// The calls lock waiters hand to this thread, which holds their lock (`lend`, help).
    pub(crate) helps: Mutex<Vec<Arc<Help>>>,
    /// How many such calls this thread runs now (nested): a wait for it ends with them.
    pub(crate) helping: AtomicU32,
    sleep: Sleep,
    /// The thread's name, for the wait chains.
    thread: String,
    /// What the thread waits for while it sleeps in a wait (and the token of the lock holder
    /// it waits for), for the wait chains; from the start of a wait whose target or holder is
    /// known.
    waiting: Mutex<Option<Waiting>>,
}

/// What a thread waits for, in [`Doorbell::waiting`].
#[derive(Clone, Debug)]
struct Waiting {
    wait: Wait,
    target: Option<Target>,
    /// The token of the lock holder the thread waits for.
    holder: Option<u64>,
    /// The lock holder this wait hands its call to when the holder waits for this thread
    /// ([`owner_wait_or_help`]), or the thread running the handed call ([`offer_help`]).
    helper: Option<Arc<Doorbell>>,
}

/// Whom a waiting thread waits for, for the wait chains.
#[derive(Clone, Debug)]
pub(crate) enum Target {
    /// A world: next in the chain is the thread holding it.
    World(Arc<Core>),
    /// The thread that runs its call.
    Thread(Arc<Doorbell>),
    /// The caller its world is lent to.
    Lent(Arc<Request>),
}

impl Doorbell {
    fn new() -> Doorbell {
        Doorbell {
            rung: AtomicBool::new(false),
            lending: AtomicU32::new(0),
            rank: {
                // Only distinct and in creation order; not shared state.
                static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
            },
            asked: AtomicBool::new(false),
            helps: Mutex::new(Vec::new()),
            helping: AtomicU32::new(0),
            sleep: Sleep::default(),
            thread: std::thread::current()
                .name()
                .unwrap_or("an unnamed thread")
                .to_owned(),
            waiting: Mutex::new(None),
        }
    }

    /// Wakes the thread from its current or next wait.
    pub(crate) fn ring(&self) {
        self.rung.store(true, Ordering::Release);
        self.sleep.notify();
    }
}

#[cfg(not(loom))]
std::thread_local! {
    static BELL: Arc<Doorbell> = Arc::new(Doorbell::new());
}

#[cfg(loom)]
loom::thread_local! {
    static BELL: Arc<Doorbell> = Arc::new(Doorbell::new());
}

/// The calling thread's doorbell. A thread that is ending gets a new one nobody rings; it
/// does not wait for worlds any more.
pub(crate) fn bell() -> Arc<Doorbell> {
    BELL.try_with(Arc::clone)
        .unwrap_or_else(|_| Arc::new(Doorbell::new()))
}

/// Wakes a thread from its [`owner_wait`]: for the end of a wait that does not wake by itself
/// (a lock that is released rings the threads waiting for it).
#[derive(Clone, Debug)]
pub struct Waker(Arc<Doorbell>);

impl Waker {
    /// Wakes the thread; its wait checks its condition again.
    pub fn wake(&self) {
        self.0.ring();
    }

    /// The thread's [`ThreadToken`].
    pub fn token(&self) -> ThreadToken {
        ThreadToken(self.0.rank)
    }
}

/// The [`Waker`] of the calling thread.
pub fn waker() -> Waker {
    Waker(bell())
}

/// What a wait's check found.
pub(crate) enum Check<R> {
    /// The wait is over.
    Done(R),
    /// Not yet: sleep at most this long, or until the doorbell rings.
    Sleep(Duration),
}

/// Blocks until `ready` gives a value. Every blocking wait of a thread that may own a world
/// goes through here (lint `owner_waits`): while it waits, it lends the worlds this thread
/// holds ([`crate::Slot::hold`]) to the threads that wait for them, so no wait cycle can form.
/// `ready` is checked when the doorbell rings and at least every [`Wait`] poll interval.
pub fn owner_wait<R>(wait: Wait, ready: impl FnMut() -> Option<R>) -> R {
    owner_wait_for(wait, None, ready)
}

/// [`owner_wait`] for a wait that ends only when the thread of `holder` goes on (the holder
/// of a lock): its requests for a world this thread owns but cannot lend now are declined
/// instead of waiting for this thread forever.
pub fn owner_wait_for<R>(
    wait: Wait,
    holder: Option<ThreadToken>,
    mut ready: impl FnMut() -> Option<R>,
) -> R {
    let poll = wait.poll();
    let waiting_for = holder.map(|t| t.0);
    wait_for(wait, None, waiting_for, || {
        ready().map_or(Check::Sleep(poll), Check::Done)
    })
}

/// What a lock wait of [`owner_wait_or_help`] ended with.
#[derive(Debug)]
pub enum LockWait<R> {
    /// `ready` gave a value.
    Ready(R),
    /// The lock's holder waits for this thread, directly or through other threads' waits, and
    /// this thread cannot serve what it holds: hand the call to the holder ([`offer_help`]).
    Help,
}

/// [`owner_wait_for`] the thread of `holder`, which holds a lock this thread waits for, by a
/// call that can run on the holder instead: when the holder waits for this thread and this
/// thread cannot serve it, the wait ends with [`LockWait::Help`] instead of declining the
/// holder's requests (`lend`, help).
pub fn owner_wait_or_help<R>(
    wait: Wait,
    holder: &Waker,
    mut ready: impl FnMut() -> Option<R>,
) -> LockWait<R> {
    let poll = wait.poll();
    let watch = Watch::new(wait, None, Some(holder.0.rank), Some(Arc::clone(&holder.0)));
    match wait_loop(watch, 0, Some(&holder.0), || {
        ready().map_or(Check::Sleep(poll), Check::Done)
    }) {
        Some(result) => LockWait::Ready(result),
        None => LockWait::Help,
    }
}

/// What a call handed to a lock's holder ([`offer_help`]) ended with.
#[derive(Debug)]
pub struct Helped<R> {
    /// Whether the holder ran the call (it holds the lock): this thread must not run it.
    pub ran: bool,
    /// What `ready` gave while the call was not taken yet (the lock came free).
    pub ready: Option<R>,
}

/// Hands `run` to the thread of `holder`, which runs it at its next wait, nested in the call
/// that holds the lock (as a nested event of that call), while this thread waits without
/// serving: the worlds it holds are the holder's to lend meanwhile. `run` answers whether it
/// ran (`false` when that thread no longer holds the lock); `ready` is asked as long as the
/// holder has not taken the call, which is withdrawn once `ready` gives a value.
pub fn offer_help<R>(
    holder: &Waker,
    ready: impl FnMut() -> Option<R>,
    run: &mut dyn FnMut() -> bool,
) -> Helped<R> {
    lend::offer(&holder.0, ready, run)
}

/// A thread's identity for [`owner_wait_for`]: never 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadToken(u64);

impl ThreadToken {
    /// The token as a number (never 0), to keep in an atomic.
    pub fn get(self) -> u64 {
        self.0
    }

    /// The token of a number from [`ThreadToken::get`]; `None` for 0.
    pub fn from_raw(raw: u64) -> Option<ThreadToken> {
        (raw != 0).then_some(ThreadToken(raw))
    }
}

/// The calling thread's [`ThreadToken`] (one thread-local read).
pub fn thread_token() -> ThreadToken {
    BELL.try_with(|bell| ThreadToken(bell.rank))
        .unwrap_or_else(|_| ThreadToken(bell().rank))
}

/// [`owner_wait`] with a check that says how long to sleep, and whom the thread waits for.
pub(crate) fn wait_for<R>(
    wait: Wait,
    target: Option<Target>,
    waiting_for: Option<u64>,
    check: impl FnMut() -> Check<R>,
) -> R {
    wait_watched(Watch::new(wait, target, waiting_for, None), check)
}

/// [`wait_for`] with the wait already in the wait chains (a request posted after it).
pub(crate) fn wait_watched<R>(watch: Watch, check: impl FnMut() -> Check<R>) -> R {
    match wait_loop(watch, 0, None, check) {
        Some(result) => result,
        None => unreachable!("only a wait with a helper ends for help"),
    }
}

/// The loop of the waits: checks, runs the calls lock waiters handed to this thread, serves
/// what this thread holds and sleeps. `None` when the lock holder `helper` this thread waits
/// for waits for this thread and should run its call ([`LockWait::Help`]). `jobs`: the chunk
/// jobs a [`Wait::ChunkLoad`] waits for (`lend::as_job`), 0 for any.
fn wait_loop<R>(
    mut watch: Watch,
    jobs: u64,
    helper: Option<&Arc<Doorbell>>,
    mut check: impl FnMut() -> Check<R>,
) -> Option<R> {
    let bell = Arc::clone(&watch.bell);
    let wait = watch.wait;
    let waiting_for = watch.holder;
    loop {
        // A ring after `listen` ends the sleep below; whatever rang before it (a request, a
        // changed condition) the check and the serving after it see.
        let listener = bell.sleep.listen();
        bell.rung.store(false, Ordering::Relaxed);
        // The own condition first: a world offered to this thread is taken before it lends
        // its own (`lend`, offers).
        let timeout = match check() {
            Check::Done(result) => return Some(result),
            Check::Sleep(timeout) => timeout,
        };
        if lend::run_helps(&bell) {
            continue;
        }
        if lend::serve_holds(wait, waiting_for, jobs, helper.is_some()) {
            continue;
        }
        if let Some(helper) = helper
            && lend::needs_help(helper)
        {
            return None;
        }
        watch.sleeping();
        Sleep::wait(listener, timeout.min(REPORT_AFTER));
    }
}

/// [`wait_for`] without serving what this thread holds (they are lent with a call handed to
/// a lock's holder, `lend`, help); it still runs the calls handed to this thread.
pub(crate) fn wait_quiet<R>(watch: Watch, mut check: impl FnMut() -> Check<R>) -> R {
    let mut watch = watch;
    let bell = Arc::clone(&watch.bell);
    loop {
        let listener = bell.sleep.listen();
        bell.rung.store(false, Ordering::Relaxed);
        let timeout = match check() {
            Check::Done(result) => return result,
            Check::Sleep(timeout) => timeout,
        };
        if lend::run_helps(&bell) {
            continue;
        }
        watch.sleeping();
        Sleep::wait(listener, timeout.min(REPORT_AFTER));
    }
}

/// A blocking wait of an owner that sleeps on a wake-up of its own with a short timeout (a
/// channel's receive, the event of a fork-join), where [`owner_wait`] would wake later than
/// that wake-up. Call [`PollingWait::serve`] before each sleep: it serves and declines as
/// [`owner_wait`] does, within one sleep of a request, and the wait shows in the wait chains
/// and the logs alike.
#[derive(Debug)]
pub struct PollingWait(Watch, u64);

impl PollingWait {
    /// A wait of this kind starts.
    pub fn new(wait: Wait) -> PollingWait {
        PollingWait(Watch::new(wait, None, None, None), 0)
    }

    /// A [`Wait::ChunkLoad`] for the chunk jobs run with `jobs` ([`as_job`](crate::as_job)):
    /// it declines only the generator threads that run one of them, the others wait.
    pub fn for_jobs(wait: Wait, jobs: u64) -> PollingWait {
        PollingWait(Watch::new(wait, None, None, None), jobs)
    }

    /// Before a sleep of the wait.
    pub fn serve(&mut self) {
        let bell = Arc::clone(&self.0.bell);
        lend::run_helps(&bell);
        lend::serve_holds(self.0.wait, None, self.1, false);
        self.0.sleeping();
    }
}

/// The diagnostics of one blocking wait: what the thread waits for while it sleeps (for the
/// wait chains), the chain after [`REPORT_AFTER`] (a warning if it is a cycle, else at debug
/// level) and a warning with it after [`HANG_AFTER`], and a debug log of a wait over
/// [`LOG_AFTER`] when it ends.
#[derive(Debug)]
pub(crate) struct Watch {
    bell: Arc<Doorbell>,
    wait: Wait,
    target: Option<Target>,
    holder: Option<u64>,
    helper: Option<Arc<Doorbell>>,
    since: Option<Instant>,
    /// How far the wait has been reported: 0 not yet, 1 at debug level, 2 as a warning.
    reported: u8,
    /// What the thread waited for before this wait (an outer wait this one is nested in, as a
    /// lend in a wait for a world): it shows in the wait chains again when this one ends.
    outer: Option<Waiting>,
}

impl Watch {
    /// A wait for `target` or the lock holder `holder` shows in the wait chains from its
    /// start: a request it declines because it would close a cycle ([`waited_for`]) must see
    /// it before this thread first sleeps.
    pub(crate) fn new(
        wait: Wait,
        target: Option<Target>,
        holder: Option<u64>,
        helper: Option<Arc<Doorbell>>,
    ) -> Watch {
        let bell = bell();
        let outer = lock(&bell.waiting).clone();
        if target.is_some() || holder.is_some() {
            *lock(&bell.waiting) = Some(Waiting {
                wait,
                target: target.clone(),
                holder,
                helper: helper.clone(),
            });
        }
        Watch {
            bell,
            wait,
            target,
            holder,
            helper,
            since: None,
            reported: 0,
            outer,
        }
    }

    /// The thread is about to sleep.
    fn sleeping(&mut self) {
        let at = now();
        let since = *self.since.get_or_insert_with(|| {
            *lock(&self.bell.waiting) = Some(Waiting {
                wait: self.wait,
                target: self.target.clone(),
                holder: self.holder,
                helper: self.helper.clone(),
            });
            at
        });
        if self.reported < 2 && self.wait.reported() {
            self.report(at.duration_since(since));
        }
    }

    /// Reports a long wait. Most waits over [`REPORT_AFTER`] are a slow tick (an overloaded
    /// machine, a long chunk generation, a plugin's long task) that the tick time and "Can't
    /// keep up!" show already, as on Paper: they go to the debug log. A cycle of waits or a wait
    /// over [`HANG_AFTER`] is a hang: a warning with the chain.
    fn report(&mut self, waited: Duration) {
        if waited >= HANG_AFTER {
            self.reported = 2;
            let (chain, _) = chain(&self.bell);
            log::warn!(
                "A thread waits longer than {} s: {chain}",
                HANG_AFTER.as_secs()
            );
        } else if self.reported == 0 && waited >= REPORT_AFTER {
            let (chain, cycle) = chain(&self.bell);
            if cycle {
                self.reported = 2;
                log::warn!("A thread waits longer than 1 s: {chain}");
            } else {
                self.reported = 1;
                log::debug!("A thread waits longer than 1 s: {chain}");
            }
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let Some(since) = self.since else {
            if self.target.is_some() || self.holder.is_some() {
                *lock(&self.bell.waiting) = self.outer.take();
            }
            return;
        };
        *lock(&self.bell.waiting) = self.outer.take();
        let waited = now().duration_since(since);
        if waited >= LOG_AFTER {
            log::debug!(
                "'{}' waited {} µs for {}{}",
                self.bell.thread,
                waited.as_micros(),
                self.wait.what(),
                self.target.as_ref().map_or(String::new(), Target::named)
            );
        }
    }
}

impl Target {
    /// The world's name, or the thread's, as it follows the kind of wait.
    fn named(&self) -> String {
        match self {
            Target::World(core) => format!(" {}", core.name),
            Target::Thread(bell) => format!(" from '{}'", bell.thread),
            Target::Lent(request) => format!(" from '{}'", request.caller.thread),
        }
    }
}

/// The chain of waits from `start`: whom it waits for, whom that one waits for, … until a
/// thread that runs, a wait for no known thread, or a cycle (then with `true`).
fn chain(start: &Arc<Doorbell>) -> (String, bool) {
    let mut out = String::new();
    let mut seen: Vec<*const Doorbell> = Vec::new();
    let mut at = Arc::clone(start);
    loop {
        if seen.contains(&std::ptr::from_ref(&*at)) {
            out.push_str(" (a cycle)");
            return (out, true);
        }
        seen.push(std::ptr::from_ref(&*at));
        let waiting = lock(&at.waiting).clone();
        let Some(Waiting { wait, target, .. }) = waiting else {
            let _ = write!(out, "'{}' runs", at.thread);
            break;
        };
        let _ = write!(out, "'{}' waits for {}", at.thread, wait.what());
        let Some(target) = target else {
            break;
        };
        out.push_str(&target.named());
        at = match target {
            Target::Thread(bell) => bell,
            Target::Lent(request) => Arc::clone(&request.caller),
            Target::World(core) => {
                let Some(holder) = core.holder() else {
                    out.push_str(" (its owner has not reached a safe point yet)");
                    break;
                };
                holder
            }
        };
        out.push_str(" → ");
    }
    (out, false)
}

/// The threads the thread of `start` waits for, directly or through their own waits, as far
/// as the wait chain reaches (the holder of a lock one of them waits for ends it): a request
/// of one of these threads for a world `start` cannot lend now waits for `start`'s own wait,
/// so it would close a cycle. Unless the chain passes a lock wait that hands its call to the
/// lock's holder, or a thread that runs such a call, before it reaches that thread: the help
/// ends that cycle (`lend`, help). A world lent to a caller that is between its calls ends the
/// chain: the lender takes it back without that caller.
pub(crate) fn waited_for(start: &Arc<Doorbell>) -> Chain {
    let mut chain = Chain::default();
    let mut at = Arc::clone(start);
    let mut helped = start.helping.load(Ordering::Relaxed) > 0;
    loop {
        let Some(Waiting {
            target,
            holder,
            helper,
            ..
        }) = lock(&at.waiting).clone()
        else {
            break;
        };
        if helper.is_some() && !Arc::ptr_eq(&at, start) {
            chain.helped.push(Arc::clone(&at));
        }
        helped |= helper.is_some();
        if let Some(holder) = holder
            && !chain.contains(holder)
        {
            chain.ranks.push((holder, helped));
        }
        let next = match target {
            Some(Target::Thread(bell)) => bell,
            Some(Target::Lent(request)) if request.between_calls() => break,
            Some(Target::Lent(request)) => Arc::clone(&request.caller),
            Some(Target::World(core)) => match core.holder() {
                Some(holder) => holder,
                None => break,
            },
            None => break,
        };
        if next.rank == start.rank || chain.contains(next.rank) {
            break;
        }
        helped |= next.helping.load(Ordering::Relaxed) > 0;
        chain.ranks.push((next.rank, helped));
        at = next;
    }
    chain
}

/// The wait chain of a thread ([`waited_for`]).
#[derive(Default)]
pub(crate) struct Chain {
    /// The threads it waits for: their tokens, and whether a help ends the cycle through them.
    ranks: Vec<(u64, bool)>,
    /// The lock waits on the chain that hand their call to their lock's holder: they look
    /// again whether the holder waits for them when a request waits for them through it.
    pub(crate) helped: Vec<Arc<Doorbell>>,
}

impl Chain {
    fn contains(&self, rank: u64) -> bool {
        self.ranks.iter().any(|&(r, _)| r == rank)
    }

    /// Whether the thread `rank` is on the chain: `Some(true)` when a help ends the cycle
    /// through it.
    pub(crate) fn find(&self, rank: u64) -> Option<bool> {
        self.ranks
            .iter()
            .find(|&&(r, _)| r == rank)
            .map(|&(_, helped)| helped)
    }
}

/// Whether the thread of `from` waits for the thread `rank`, directly or through the waits of
/// others (a world's holder or, without one, its owner).
pub(crate) fn reaches(from: &Arc<Doorbell>, rank: u64) -> bool {
    let mut seen: Vec<u64> = Vec::new();
    let mut at = Arc::clone(from);
    loop {
        if at.rank == rank {
            return true;
        }
        if seen.contains(&at.rank) {
            return false;
        }
        seen.push(at.rank);
        let target = lock(&at.waiting).as_ref().and_then(|w| w.target.clone());
        at = match target {
            Some(Target::Thread(bell)) => bell,
            Some(Target::Lent(request)) => Arc::clone(&request.caller),
            Some(Target::World(core)) => match core.holder_or_owner() {
                Some(next) => next,
                None => return false,
            },
            None => return false,
        };
    }
}
