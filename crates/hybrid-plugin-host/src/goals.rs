//! Plugin goals ([`abi::GoalSpec`] of `hybrid.ai`): an adapter the server's goal selector
//! calls like its own goals. Calls run on the mob's owner during its AI tick, contained like
//! every plugin call.

use std::sync::Arc;

use hybrid_abi::status;
use hybrid_abi::{Uuid, ai as abi};

use crate::api;

use crate::Plugin;
use crate::user::UserData;

/// The functions of a goal's spec, without its data.
#[derive(Clone, Copy)]
struct GoalFns<C, G, T> {
    can_use: C,
    can_continue: Option<C>,
    start: Option<G>,
    stop: Option<G>,
    tick: T,
}

/// The functions of a goal: without or with a context (and the key it named).
#[derive(Clone, Copy)]
enum Fns {
    Plain(GoalFns<abi::GoalCheckFn, abi::GoalFn, abi::GoalTickFn>),
    Context(
        GoalFns<abi::ContextGoalCheckFn, abi::ContextGoalFn, abi::ContextGoalTickFn>,
        hybrid_abi::Key,
    ),
}

/// A goal a plugin added to one mob. Dropping it frees the plugin's data; a goal the server
/// refuses goes back to the plugin with [`PluginGoal::refuse`].
pub struct PluginGoal {
    /// First, so it is freed while `plugin` is still held.
    user: UserData,
    plugin: Arc<Plugin>,
    fns: Fns,
    priority: i32,
    flags: u32,
    target: bool,
}

impl std::fmt::Debug for PluginGoal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginGoal")
            .field("plugin", &self.plugin.id())
            .field("priority", &self.priority)
            .field("flags", &self.flags)
            .finish_non_exhaustive()
    }
}

/// The goal flags a spec may name.
const FLAGS: u32 =
    abi::goal_flag::MOVE | abi::goal_flag::LOOK | abi::goal_flag::JUMP | abi::goal_flag::TARGET;

impl PluginGoal {
    /// A goal of the plugin whose owner-bound call runs now. Refuses a spec that is too small
    /// or names unknown flags; its `drop` never runs then (the caller keeps its data).
    pub fn of_caller(spec: &abi::GoalSpec) -> api::Result<PluginGoal> {
        let ok = (spec.size as usize) >= size_of::<abi::GoalSpec>();
        let fns = GoalFns {
            can_use: spec.can_use,
            can_continue: spec.can_continue,
            start: spec.start,
            stop: spec.stop,
            tick: spec.tick,
        };
        let head = (spec.priority, spec.flags, spec.target != 0);
        Self::new(Fns::Plain(fns), head, ok, (spec.user, spec.drop))
    }

    /// A goal with a context ([`abi::ContextGoalSpec`]) of the plugin whose owner-bound call
    /// runs now; refused as [`PluginGoal::of_caller`] refuses.
    pub fn of_caller_with_context(spec: &abi::ContextGoalSpec) -> api::Result<PluginGoal> {
        let ok = (spec.size as usize) >= size_of::<abi::ContextGoalSpec>();
        let fns = GoalFns {
            can_use: spec.can_use,
            can_continue: spec.can_continue,
            start: spec.start,
            stop: spec.stop,
            tick: spec.tick,
        };
        let head = (spec.priority, spec.flags, spec.target != 0);
        Self::new(
            Fns::Context(fns, spec.key),
            head,
            ok,
            (spec.user, spec.drop),
        )
    }

    /// A refused goal leaves the data to the caller; an accepted one frees it as a call of its
    /// plugin.
    fn new(
        fns: Fns,
        (priority, flags, target): (i32, u32, bool),
        size_ok: bool,
        (user, drop): (*mut std::ffi::c_void, Option<hybrid_abi::DropFn>),
    ) -> api::Result<PluginGoal> {
        if !size_ok || flags & !FLAGS != 0 {
            return Err(api::Error::invalid(
                "the goal spec is too small or has unknown flags",
            ));
        }
        let Some((_, plugin)) = crate::context::calling_plugin().and_then(crate::Inner::resolve)
        else {
            return Err(api::Error::wrong_phase());
        };
        let user = UserData::new(&plugin, user, drop, "dropping a goal");
        Ok(PluginGoal {
            user,
            plugin,
            fns,
            priority,
            flags,
            target,
        })
    }

    /// Gives a goal the server refused (no such mob, a full goal selector) back to the plugin:
    /// its `drop` never runs, the plugin still owns its data.
    pub fn refuse(self) {
        self.user.refuse();
    }

    /// The goal's priority (lower runs first).
    pub fn priority(&self) -> i32 {
        self.priority
    }

    /// The [`abi::goal_flag`] bits it controls.
    pub fn flags(&self) -> u32 {
        self.flags
    }

    /// Whether it belongs to the target selector.
    pub fn is_target(&self) -> bool {
        self.target
    }

    /// Whether its functions get a context (a world to pass to them).
    pub fn has_context(&self) -> bool {
        matches!(self.fns, Fns::Context(..))
    }

    /// The key a goal with a context named; `None` for none.
    pub fn key(&self) -> Option<hybrid_abi::Key> {
        match self.fns {
            Fns::Context(_, key) if key != 0 => Some(key),
            _ => None,
        }
    }

    /// Calls one of its functions; `world` is the context's world for a goal with a context.
    fn call(&self, world: Option<&mut dyn api::World>, f: impl FnOnce(hybrid_abi::Ctx)) -> bool {
        let mut ctx = crate::context::CallCtx::new(world, &self.plugin);
        let s = self.plugin.call_in(&mut ctx, "a goal", |ctx| {
            f(ctx.as_raw());
            status::OK
        });
        s == status::OK
    }

    fn check(&self, world: Option<&mut dyn api::World>, mob: &abi::GoalMob, go_on: bool) -> bool {
        let mut yes = 0;
        let ok = self.call(world, |ctx| match self.fns {
            Fns::Plain(s) => {
                let f = if go_on {
                    s.can_continue.unwrap_or(s.can_use)
                } else {
                    s.can_use
                };
                // SAFETY: the plugin's goal functions and user data live until `drop`; the
                // record is valid for the call.
                yes = unsafe { f(self.user.ptr(), mob) };
            }
            Fns::Context(s, _) => {
                let f = if go_on {
                    s.can_continue.unwrap_or(s.can_use)
                } else {
                    s.can_use
                };
                // SAFETY: as above; the context is valid for the call.
                yes = unsafe { f(self.user.ptr(), ctx, mob) };
            }
        });
        ok && yes != 0
    }

    /// Whether it should start (`false` while the plugin is disabled).
    pub fn can_use(&self, world: Option<&mut dyn api::World>, mob: &abi::GoalMob) -> bool {
        self.check(world, mob, false)
    }

    /// Whether it should go on.
    pub fn can_continue(&self, world: Option<&mut dyn api::World>, mob: &abi::GoalMob) -> bool {
        self.check(world, mob, true)
    }

    fn notify(&self, world: Option<&mut dyn api::World>, mob: &abi::GoalMob, starts: bool) {
        self.call(world, |ctx| match self.fns {
            Fns::Plain(s) => {
                if let Some(f) = if starts { s.start } else { s.stop } {
                    // SAFETY: as in `check`.
                    unsafe { f(self.user.ptr(), mob) };
                }
            }
            Fns::Context(s, _) => {
                if let Some(f) = if starts { s.start } else { s.stop } {
                    // SAFETY: as in `check`.
                    unsafe { f(self.user.ptr(), ctx, mob) };
                }
            }
        });
    }

    /// It starts.
    pub fn start(&self, world: Option<&mut dyn api::World>, mob: &abi::GoalMob) {
        self.notify(world, mob, true);
    }

    /// It stops.
    pub fn stop(&self, world: Option<&mut dyn api::World>, mob: &abi::GoalMob) {
        self.notify(world, mob, false);
    }

    /// One tick: what the mob does (`actions` 0 when the call failed).
    pub fn tick(&self, world: Option<&mut dyn api::World>, mob: &abi::GoalMob) -> abi::GoalAction {
        let mut action = abi::GoalAction {
            size: hybrid_abi::size_of::<abi::GoalAction>(),
            actions: 0,
            move_to: mob.pos,
            speed: 1.0,
            look_at: mob.pos,
            target: Uuid::NIL,
        };
        let ok = self.call(world, |ctx| match self.fns {
            // SAFETY: as in `check`; the action record is valid for the call.
            Fns::Plain(s) => unsafe { (s.tick)(self.user.ptr(), mob, &raw mut action) },
            // SAFETY: as above.
            Fns::Context(s, _) => unsafe { (s.tick)(self.user.ptr(), ctx, mob, &raw mut action) },
        });
        if !ok {
            action.actions = 0;
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    static DROPS: AtomicUsize = AtomicUsize::new(0);

    extern "C" fn count_drop(_: *mut std::ffi::c_void) {
        DROPS.fetch_add(1, Ordering::SeqCst);
    }

    extern "C" fn never(_: *mut std::ffi::c_void, _: *const abi::GoalMob) -> hybrid_abi::Bool {
        0
    }

    extern "C" fn idle(_: *mut std::ffi::c_void, _: *const abi::GoalMob, _: *mut abi::GoalAction) {}

    /// A refused goal leaves its data to the caller: the host never calls its `drop`.
    #[test]
    fn a_refused_goal_does_not_free_the_callers_data() {
        let mut spec = abi::GoalSpec {
            size: 1,
            priority: 0,
            flags: 0,
            target: 0,
            can_use: never,
            can_continue: None,
            start: None,
            stop: None,
            tick: idle,
            drop: Some(count_drop),
            user: std::ptr::null_mut(),
        };
        // Too small.
        assert!(PluginGoal::of_caller(&spec).is_err());
        // Unknown flags.
        spec.size = hybrid_abi::size_of::<abi::GoalSpec>();
        spec.flags = 1 << 31;
        assert!(PluginGoal::of_caller(&spec).is_err());
        // No plugin call runs.
        spec.flags = 0;
        assert!(PluginGoal::of_caller(&spec).is_err());
        assert_eq!(DROPS.load(Ordering::SeqCst), 0);
    }
}
