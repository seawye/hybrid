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
            /// entity is gone (removed, dead or unloaded), on the owner it was on, then `drop`.
            pub retired: Option<TaskFn>,
            /// Since 1.1. Bits of [`task_flag`] (a smaller record has none); an unknown bit is
            /// [`status::INVALID_ARGUMENT`].
            pub flags: u32,
        }
    }
}

interface! {
    /// Tasks on owners.
    pub interface Scheduler = "hybrid.scheduler" (1, 1), export hybrid_scheduler {
        /// Schedules a task; writes its id. From any thread. [`status::INVALID_ARGUMENT`] for
        /// an unknown owner kind or flag, or [`task_flag::BETWEEN_TICKS`] on a task it does not
        /// allow.
        fn schedule(plugin: PluginId, spec: In<TaskSpec>) -> u64 [host];
        /// Cancels a task; its `drop` runs.
        fn cancel(plugin: PluginId, task: u64) [host];
        /// The owner of the calling context ([`owner::BACKGROUND`] outside of game owners).
        fn current(ctx: Ctx) -> Owner [host];
        /// The owner of an entity now: a task on it may touch the entity.
        fn of_entity(plugin: PluginId, entity: Uuid) -> Owner [global];
    }
}

unit!(Scheduler);
