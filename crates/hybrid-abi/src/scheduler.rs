//! `hybrid.scheduler`: tasks on owners, after a delay or periodically.

use super::prelude::*;

decl! {
    types {
        /// A scheduled task.
        pub type TaskFn = unsafe extern "C" fn(user: *mut c_void, ctx: Ctx) -> Status;
    }
    consts {}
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
        }
    }
}

interface! {
    /// Tasks on owners.
    pub interface Scheduler = "hybrid.scheduler" (1, 0), export hybrid_scheduler {
        /// Schedules a task; writes its id. From any thread.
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
