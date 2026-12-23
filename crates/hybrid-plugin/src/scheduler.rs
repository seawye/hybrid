//! Tasks on owners: later, periodically, or in the background.
//!
//! ```no_run
//! # use hybrid_plugin::prelude::*;
//! # fn f(target: Uuid, spawn: Location) -> Result<()> {
//! scheduler::run_on(Owner::of_entity(target), 20, move |ctx| {
//!     ctx.entity(target).teleport(&spawn)
//! })?;
//! scheduler::run_async(|| { /* slow I/O */ })?;
//! # Ok(()) }
//! ```

use std::ffi::c_void;
use std::sync::{Mutex, PoisonError};

use hybrid_abi::{self as abi, Status, status};

use crate::ctx::{Ctx, Owner};
use crate::entry::{Handover, drop_box, guard, report};
use crate::error::Result;
use crate::raw;

/// A scheduled task, to cancel it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TaskId(pub u64);

impl TaskId {
    /// Cancels the task; a running call finishes.
    pub fn cancel(self) -> Result<()> {
        raw::scheduler::cancel(self.0)
    }
}

fn schedule<T>(
    owner: Owner,
    delay_ticks: u64,
    period_ticks: u64,
    run: abi::scheduler::TaskFn,
    task: T,
) -> Result<TaskId> {
    let user = Handover::new(task);
    let spec = abi::scheduler::TaskSpec {
        size: hybrid_abi::size_of::<abi::scheduler::TaskSpec>(),
        owner: owner.to_raw(),
        delay_ticks,
        period_ticks,
        run,
        drop: Some(drop_box::<T>),
        user: user.user(),
        retired: None,
        flags: 0,
    };
    user.settle(raw::scheduler::schedule(&spec)).map(TaskId)
}

type Once = Mutex<Option<Box<dyn FnOnce(&Ctx<'_>) -> Result<()> + Send>>>;

unsafe extern "C" fn run_once(user: *mut c_void, ctx: abi::Ctx) -> Status {
    guard(|| {
        // SAFETY: `user` is the task's box, alive until the host drops it.
        let Some(task) = (unsafe { user.cast::<Once>().as_ref() }) else {
            return status::INVALID_ARGUMENT;
        };
        let f = task.lock().unwrap_or_else(PoisonError::into_inner).take();
        let ctx = Ctx::new(ctx);
        report("a task", f.map(|f| f(&ctx)))
    })
}

type Repeat = Box<dyn Fn(&Ctx<'_>) -> Result<()> + Send + Sync>;

unsafe extern "C" fn run_repeat(user: *mut c_void, ctx: abi::Ctx) -> Status {
    guard(|| {
        // SAFETY: `user` is the task's box, alive until the host drops it.
        let Some(task) = (unsafe { user.cast::<Repeat>().as_ref() }) else {
            return status::INVALID_ARGUMENT;
        };
        let ctx = Ctx::new(ctx);
        report("a task", Some(task(&ctx)))
    })
}

/// Runs `f` once on `owner` after `delay_ticks` (0: as soon as the owner runs tasks). On an
/// entity's owner it runs in the world the entity is in by then; `f` is dropped without running
/// when no loaded world has the entity any more.
pub fn run_on(
    owner: Owner,
    delay_ticks: u64,
    f: impl FnOnce(&Ctx<'_>) -> Result<()> + Send + 'static,
) -> Result<TaskId> {
    let task: Once = Mutex::new(Some(Box::new(f)));
    schedule(owner, delay_ticks, 0, run_once, task)
}

/// Requests a chunk of `world` from any thread without waiting ([`crate::World::request_chunk`]).
pub(crate) fn request_chunk(
    world: abi::WorldHandle,
    (x, z): (i32, i32),
    flags: u32,
    f: impl FnOnce(&Ctx<'_>) -> Result<()> + Send + 'static,
) -> Result<()> {
    let task: Once = Mutex::new(Some(Box::new(f)));
    let user = Handover::new(task);
    let spec = abi::chunks::ChunkRequestSpec {
        size: hybrid_abi::size_of::<abi::chunks::ChunkRequestSpec>(),
        run: run_once,
        drop: Some(drop_box::<Once>),
        user: user.user(),
    };
    user.settle(raw::chunks::request(world, x, z, flags, &spec))
        .map(drop)
}

/// Runs `f` on `owner` every `period_ticks` (at least 1), first after `delay_ticks`, until
/// cancelled. An entity's task ends when the entity is removed or unloaded.
pub fn every(
    owner: Owner,
    delay_ticks: u64,
    period_ticks: u64,
    f: impl Fn(&Ctx<'_>) -> Result<()> + Send + Sync + 'static,
) -> Result<TaskId> {
    let task: Repeat = Box::new(f);
    schedule(owner, delay_ticks, period_ticks.max(1), run_repeat, task)
}

/// Runs `f` on a background thread (slow work: files, databases, the network). It may not
/// touch the game; it schedules on owners for that.
pub fn run_async(f: impl FnOnce() + Send + 'static) -> Result<TaskId> {
    run_on(Owner::Background, 0, move |_| {
        f();
        Ok(())
    })
}

/// The owner of an entity ([`Owner::Entity`]): a task on it follows the entity.
pub fn owner_of_entity(entity: abi::Uuid) -> Result<Owner> {
    raw::scheduler::of_entity(entity).map(Owner::from_raw)
}
