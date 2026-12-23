//! `hybrid.scheduler`: tasks on owners, after a delay or periodically.

use super::prelude::*;

decl! {
    types {
        /// A scheduled task.
        pub type TaskFn = unsafe extern "C" fn(user: *mut c_void, ctx: Ctx) -> Status;
    }
    consts {
        /// Flags of [`TaskSpec::flags`]. Since 1.1.
        pub mod task_flag: u32 {
            /// Runs the task as soon as the server is between ticks (Vanilla's
            /// `server.execute`), not with the owner's next tick: in the wait before the next
            /// tick is due, or, when the server has no time to wait, before the next tick's
            /// global tasks. A task scheduled while such tasks run runs in the same wait when
            /// time is left. Only for a task that runs once at once (`delay_ticks` and
            /// `period_ticks` 0) on [`owner::GLOBAL`] or [`owner::EXCLUSIVE`].
            BETWEEN_TICKS = 1,
        }
    }
    structs {
        /// A task to schedule.
        pub struct TaskSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// Where it runs.
            pub owner: Owner,
            /// Ticks before the first run (0 = the owner's next turn).
            pub delay_ticks: u64,
            /// Ticks between runs; 0 runs it once. Background tasks repeat on a background
            /// thread.
            pub period_ticks: u64,
            /// The task.
            pub run: TaskFn,
            /// Frees `user` when the task is finished or cancelled.
            pub drop: Option<DropFn>,
            /// Passed to `run` and `drop`.
            pub user: *mut c_void,
            /// [`owner::ENTITY`] tasks: runs once instead of `run` when the task is due and its
            /// entity is gone (removed, dead or unloaded: no loaded world has it), on the owner
            /// it was on, then `drop`. On the global owner when that is unknown or unloaded.
            pub retired: Option<TaskFn>,
            /// Since 1.1. Bits of [`task_flag`] (a smaller record has none); an unknown bit is
            /// [`status::INVALID_ARGUMENT`].
            pub flags: u32,
        }
    }
}

interface! {
    /// Tasks on owners.
    pub interface Scheduler = "hybrid.scheduler" (1, 2), export hybrid_scheduler {
        /// Schedules a task; writes its id. From any thread. An [`owner::ENTITY`] task runs in
        /// the world its entity is in when it is due, for every kind of entity; the owner's
        /// `world` may be [`WorldHandle::NONE`]. [`status::INVALID_ARGUMENT`] for
        /// an unknown owner kind or flag, or [`task_flag::BETWEEN_TICKS`] on a task it does not
        /// allow.
        fn schedule(plugin: PluginId, spec: In<TaskSpec>) -> u64 [host];
        /// Cancels a task; its `drop` runs.
        fn cancel(plugin: PluginId, task: u64) [host];
        /// The owner of the calling context ([`owner::BACKGROUND`] outside of game owners).
        fn current(ctx: Ctx) -> Owner [host];
        /// The owner of an entity: a task on it may touch the entity and follows it between
        /// worlds. It names the world of an online player, [`WorldHandle::NONE`] for others.
        fn of_entity(plugin: PluginId, entity: Uuid) -> Owner [global];
        /// Since 1.2. The context of the calling thread for plugin code that runs outside
        /// every callback (its own threads and executors, network threads, async events).
        /// Owner-bound calls through it reach the subject's world through its owner, which
        /// hands the world over at its next safe point while the thread waits. The context
        /// stays valid on this thread until the thread ends; a second call answers the same
        /// one. Inside a callback, use the callback's context.
        fn thread_ctx(plugin: PluginId) -> Ctx [host];
    }
}

unit!(Scheduler);
