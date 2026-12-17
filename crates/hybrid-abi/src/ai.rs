//! `hybrid.ai`: mobs' targets, navigation, attacks and goals, and NPCs: entities a plugin
//! controls.

use super::prelude::*;

decl! {
    types {
        /// Asks a plugin goal whether it should run (non-zero: yes).
        pub type GoalCheckFn = unsafe extern "C" fn(user: *mut c_void, mob: *const GoalMob) -> Bool;
        /// Starts or stops a plugin goal.
        pub type GoalFn = unsafe extern "C" fn(user: *mut c_void, mob: *const GoalMob);
        /// Ticks a plugin goal: it writes what the mob does to `action`.
        pub type GoalTickFn =
            unsafe extern "C" fn(user: *mut c_void, mob: *const GoalMob, action: *mut GoalAction);
        /// Since 1.1. [`GoalCheckFn`] of a goal with a context ([`ContextGoalSpec`]).
        pub type ContextGoalCheckFn =
            unsafe extern "C" fn(user: *mut c_void, ctx: Ctx, mob: *const GoalMob) -> Bool;
        /// Since 1.1. [`GoalFn`] of a goal with a context.
        pub type ContextGoalFn = unsafe extern "C" fn(user: *mut c_void, ctx: Ctx, mob: *const GoalMob);
        /// Since 1.1. [`GoalTickFn`] of a goal with a context.
        pub type ContextGoalTickFn = unsafe extern "C" fn(
            user: *mut c_void,
            ctx: Ctx,
            mob: *const GoalMob,
            action: *mut GoalAction,
        );
    }
    consts {
        /// What a plugin goal controls ([`GoalSpec::flags`]), Vanilla's `Goal.Flag`.
        pub mod goal_flag: u32 {
            /// Movement.
            MOVE = 1,
            /// Looking.
            LOOK = 2,
            /// Jumping.
            JUMP = 4,
            /// The target (target selector goals).
            TARGET = 8,
        }
        /// What a plugin goal's tick does ([`GoalAction::actions`]).
        pub mod goal_action: u32 {
            /// Walk to `move_to` at `speed` (the navigation's path finding).
            MOVE = 1,
            /// Look at `look_at`.
            LOOK = 2,
            /// Jump.
            JUMP = 4,
            /// Target `target` ([`Uuid::NIL`] forgets the target).
            TARGET = 8,
            /// Stop moving.
            STOP = 16,
        }
        /// Which Vanilla goals `clear_goals` removes.
        pub mod goal_clear: u32 {
            /// The goal selector's goals.
            GOALS = 1,
            /// The target selector's goals.
            TARGETS = 2,
        }
        /// Since 1.1. How a mob's navigation finds its paths (`nav_flags`), as Paper's
        /// `Pathfinder` sets them.
        pub mod nav_flag: u32 {
            /// It opens doors (`setCanOpenDoors`).
            OPEN_DOORS = 1,
            /// It walks through open doors (`setCanPassDoors`).
            PASS_DOORS = 2,
            /// It swims up in water (`setCanFloat`).
            FLOAT = 4,
        }
        /// Since 1.1. Marks of a [`PathPoint`].
        pub mod path_point: u32 {
            /// The point the mob walks to next (`Path.getNextNodeIndex`).
            NEXT = 1,
            /// The path reaches its target (`Path.canReach`); set on every point.
            REACHES = 2,
        }
        /// What an NPC starts with ([`NpcSpec::flags`]).
        pub mod npc_flag: u32 {
            /// A player NPC is shown in the tab list.
            LISTED = 1,
            /// The NPC's Vanilla AI runs (goals, target selection); without it only its
            /// navigation and movement do.
            AI = 2,
        }
    }
    structs {
        /// What a plugin goal sees of its mob.
        pub struct GoalMob {
            /// Size of this record in bytes.
            pub size: u32,
            /// The mob.
            pub mob: Uuid,
            /// The world.
            pub world: WorldHandle,
            /// Its position.
            pub pos: Vec3,
            /// Its yaw.
            pub yaw: f32,
            /// Its pitch.
            pub pitch: f32,
            /// Its health.
            pub health: f32,
            /// On the ground.
            pub on_ground: Bool,
            /// Its navigation follows a path.
            pub navigating: Bool,
            /// Its target ([`Uuid::NIL`] for none).
            pub target: Uuid,
            /// The target's position.
            pub target_pos: Vec3,
            /// The world's game time.
            pub game_time: i64,
        }
        /// What a plugin goal's tick makes its mob do.
        pub struct GoalAction {
            /// Size of this record in bytes.
            pub size: u32,
            /// Bits of [`goal_action`].
            pub actions: u32,
            /// Where to walk (`MOVE`).
            pub move_to: Vec3,
            /// Speed modifier of the walk (1 is the mob's normal speed).
            pub speed: f64,
            /// Where to look (`LOOK`).
            pub look_at: Vec3,
            /// The new target (`TARGET`).
            pub target: Uuid,
        }
        /// A goal a plugin adds to one mob (`add_goal`). Its functions run on the mob's owner
        /// during its AI tick, without a context.
        pub struct GoalSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// Priority as Vanilla's goals have it: lower runs first and may interrupt higher.
            pub priority: i32,
            /// Bits of [`goal_flag`] the goal controls.
            pub flags: u32,
            /// Non-zero for the target selector, zero for the goal selector.
            pub target: Bool,
            /// Whether it should start.
            pub can_use: GoalCheckFn,
            /// Whether it should go on (none: `can_use`).
            pub can_continue: Option<GoalCheckFn>,
            /// Called when it starts.
            pub start: Option<GoalFn>,
            /// Called when it stops.
            pub stop: Option<GoalFn>,
            /// Called every tick while it runs.
            pub tick: GoalTickFn,
            /// Frees `user` when the goal or the mob is gone.
            pub drop: Option<DropFn>,
            /// Passed to the functions.
            pub user: *mut c_void,
        }
        /// An NPC to spawn (`spawn_npc`): an entity a plugin controls, which is never saved and
        /// never despawns.
        pub struct NpcSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The entity type: `minecraft:player` for a player NPC (clients see a player with
            /// the profile below; the server keeps a mannequin), else a living entity's type.
            pub kind: Key,
            /// Where it spawns.
            pub pos: Vec3,
            /// Yaw (also of its head and body) in degrees.
            pub yaw: f32,
            /// Pitch in degrees.
            pub pitch: f32,
            /// Its UUID; [`Uuid::NIL`] for a random one.
            pub uuid: Uuid,
            /// A player NPC's profile name (1 to 16 characters).
            pub name: Str,
            /// A player NPC's profile properties as a JSON array of `{"name", "value",
            /// "signature"}` (`textures` carries the skin); empty for none.
            pub properties: Str,
            /// Bits of [`npc_flag`].
            pub flags: u32,
        }
        /// Since 1.1. A goal a plugin adds to one mob whose functions get a context
        /// (`add_context_goal`), as Paper's `Goal` calls the API in `shouldActivate` and `tick`.
        /// The context reads the mob's world as events fired during its tick do (`[read]`
        /// functions); of the `[write]` functions it answers this interface's on the goal's own
        /// mob (`set_target`, `navigate`, `move_to`, `attack`, `find_path`, `look_at`,
        /// `set_nav_flags`) at once, others with [`status::WRONG_OWNER`] (schedule a task).
        pub struct ContextGoalSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// Priority as Vanilla's goals have it: lower runs first and may interrupt higher.
            pub priority: i32,
            /// Bits of [`goal_flag`] the goal controls.
            pub flags: u32,
            /// Non-zero for the target selector, zero for the goal selector.
            pub target: Bool,
            /// The goal's key (Paper's `GoalKey`), listed by `goals`.
            pub key: Key,
            /// Whether it should start.
            pub can_use: ContextGoalCheckFn,
            /// Whether it should go on (none: `can_use`).
            pub can_continue: Option<ContextGoalCheckFn>,
            /// Called when it starts.
            pub start: Option<ContextGoalFn>,
            /// Called when it stops.
            pub stop: Option<ContextGoalFn>,
            /// Called every tick while it runs; what it writes to `action` happens after it.
            pub tick: ContextGoalTickFn,
            /// Frees `user` when the goal or the mob is gone.
            pub drop: Option<DropFn>,
            /// Passed to the functions.
            pub user: *mut c_void,
        }
        /// Since 1.1. A goal of a mob (`goals`).
        pub struct GoalInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its key: a Vanilla goal's class name in snake case without `Goal`
            /// (`minecraft:melee_attack`), a plugin goal's own key or `hybrid:plugin` for one
            /// without.
            pub key: Key,
            /// A plugin goal's id; 0 for a Vanilla goal.
            pub id: u64,
            /// Its priority.
            pub priority: i32,
            /// Bits of [`goal_flag`] it controls.
            pub flags: u32,
            /// It runs now.
            pub running: Bool,
            /// It belongs to the target selector.
            pub target: Bool,
        }
        /// Since 1.1. A point of a path (`find_path`, `path`).
        pub struct PathPoint {
            /// Size of this record in bytes.
            pub size: u32,
            /// Bits of [`path_point`].
            pub flags: u32,
            /// The block the point stands in.
            pub pos: BlockPos,
        }
    }
}

interface! {
    /// Mobs' AI and NPCs.
    pub interface Ai = "hybrid.ai" (1, 1), export hybrid_ai {
        /// The mob's target; [`status::NOT_FOUND`] for none.
        fn target(ctx: Ctx, mob: Uuid) -> Uuid [read(mob)];
        /// Sets the mob's target ([`Uuid::NIL`] forgets it), with the target event.
        fn set_target(ctx: Ctx, mob: Uuid, target: Uuid) [write(mob)];
        /// Lets the mob walk to a position with a speed modifier (1 normal) by its own path
        /// finding; a speed of 0 or less stops it. [`status::NOT_FOUND`] when no path is found.
        fn navigate(ctx: Ctx, mob: Uuid, to: Vec3, speed: f64) [write(mob)];
        /// Makes the mob walk straight towards a point at a speed modifier, for one AI tick,
        /// without path finding; a plugin that finds its own paths calls it every tick.
        fn move_to(ctx: Ctx, mob: Uuid, to: Vec3, speed: f64) [write(mob)];
        /// The mob's melee attack on an entity (`Mob.doHurtTarget`: its attack damage with its
        /// weapon, knockback and enchantments, the attack event), with the swing of its arm;
        /// writes whether it hit.
        fn attack(ctx: Ctx, mob: Uuid, target: Uuid) -> Bool [write(mob)];
        /// Adds a plugin goal to the mob; writes its id. Mobs without plugin goals keep
        /// Vanilla's goals and random sequence unchanged.
        fn add_goal(ctx: Ctx, mob: Uuid, goal: In<GoalSpec>) -> u64 [write(mob)];
        /// Removes a plugin goal; its `drop` runs.
        fn remove_goal(ctx: Ctx, mob: Uuid, goal: u64) [write(mob)];
        /// Removes the mob's Vanilla goals ([`goal_clear`] bits).
        fn clear_goals(ctx: Ctx, mob: Uuid, which: u32) [write(mob)];
        /// Spawns an NPC and writes its UUID: a mob, or a player NPC that clients see as a
        /// player with the spec's profile and tab list entry. It moves with the server's
        /// physics; `navigate`, `move_to`, `attack` and entity properties control it. It is
        /// never saved and never despawns. [`status::INVALID_ARGUMENT`] for an unknown or
        /// non-living type, a bad name or properties, a UUID in use.
        fn spawn_npc(ctx: Ctx, world: WorldHandle, spec: In<NpcSpec>) -> Uuid [write(world)];
        /// Changes a player NPC's profile (name and properties as in [`NpcSpec`]); its viewers
        /// get the player again.
        fn set_npc_profile(ctx: Ctx, npc: Uuid, name: Str, properties: Str) [write(npc)];
        /// Since 1.1. Adds a plugin goal whose functions get a context ([`ContextGoalSpec`]);
        /// writes its id. `remove_goal` removes it.
        fn add_context_goal(ctx: Ctx, mob: Uuid, goal: In<ContextGoalSpec>) -> u64 [write(mob)];
        /// Since 1.1. The mob's goals (`MobGoals.getAllGoals`): the goal selector's, then the
        /// target selector's, each with its Vanilla goals before its plugin goals.
        /// [`status::UNSUPPORTED`] for brain mobs (villagers, piglins, ...), which act through
        /// their brain.
        fn goals(ctx: Ctx, mob: Uuid) -> Each<GoalInfo> [read(mob)];
        /// Since 1.1. Removes the mob's Vanilla goals with a key from both selectors
        /// (`MobGoals.removeGoal(mob, key)`), with its next AI tick (a running one stops then).
        /// [`status::NOT_FOUND`] when it has none with that key.
        fn remove_vanilla_goals(ctx: Ctx, mob: Uuid, key: Key) [write(mob)];
        /// Since 1.1. Finds a path of the mob to a position with its own navigation
        /// (`Pathfinder.findPath(location, radius)`: `createPath` with `reach` as its reach
        /// range, 0 to 256) without following it; writes its points. [`status::NOT_FOUND`] when
        /// there is none.
        fn find_path(ctx: Ctx, mob: Uuid, to: Vec3, reach: i32) -> Each<PathPoint> [write(mob)];
        /// Since 1.1. The path the mob follows (`Pathfinder.getCurrentPath`);
        /// [`status::NOT_FOUND`] when it follows none.
        fn path(ctx: Ctx, mob: Uuid) -> Each<PathPoint> [read(mob)];
        /// Since 1.1. Bits of [`nav_flag`] of the mob's navigation.
        fn nav_flags(ctx: Ctx, mob: Uuid) -> u32 [read(mob)];
        /// Since 1.1. Sets the bits of [`nav_flag`] of the mob's navigation.
        fn set_nav_flags(ctx: Ctx, mob: Uuid, flags: u32) [write(mob)];
        /// Since 1.1. Turns the mob's head towards a point through its look control
        /// (`Mob.lookAt(x, y, z, headRotationSpeed, maxHeadPitch)`), for its next tick. A
        /// negative speed or pitch takes the mob's own (`getHeadRotSpeed`, `getMaxHeadXRot`).
        fn look_at(ctx: Ctx, mob: Uuid, at: Vec3, yaw_speed: f32, pitch_max: f32) [write(mob)];
    }
}

unit!(Ai);
