use hybrid_base::Vec3;
use hybrid_data::names;
use hybrid_nbt::{Compound, List, Tag};

pub(crate) mod entity {
    use hybrid_base::Vec3;

    /// The Paper state of one entity; [`PaperState::default`] is Vanilla's behaviour.
    #[derive(Clone, Debug, PartialEq)]
    #[allow(
        clippy::struct_excessive_bools,
        reason = "independent flags of Paper's API, each with its own setter"
    )]
    pub struct PaperState {
        /// `LivingEntity.collides`: false, it neither pushes nor is pushed.
        pub collidable: bool,
        /// The UUIDs of the entities it collides with against [`PaperState::collidable`]
        /// (`collidableExemptions`; only matters while collidable).
        pub exemptions: Vec<u128>,
        /// `Mob.aware`: false, the mob runs no AI (goals, brain, navigation, controls), only
        /// physics.
        pub aware: bool,
        /// `isIncendiary` of a fireball or primed TNT, `None`: Vanilla's choice.
        pub incendiary: Option<bool>,
        /// `maxAirTicks`, `None`: the type's maximum air.
        pub max_air: Option<i32>,
        /// A horse's `maxDomestication`, `None`: the type's (`getMaxTemper`).
        pub max_domestication: Option<i32>,
        /// An item's `canMobPickup`: false, no mob picks it up.
        pub mob_pickup: bool,
        /// An armor stand's `canTick`: false, its tick only lets it die.
        pub ticks: bool,
        /// An armor stand's `canMove`: false, no move of any kind changes its position.
        pub moves: bool,
        /// A minecart's speed and motion factors.
        pub cart: CartMods,
        /// `Entity.noPhysics` a plugin set: a mob moves through blocks without collisions.
        pub no_physics: bool,
        /// Paper's `setRiptiding`: the riptide spin flag (living flag 4) without a spin.
        pub riptide: bool,
        /// A fishing hook's wait times and lure angles.
        pub hook: crate::state::plugin_state::extra::HookMods,
        /// `Entity.persist`: false, it is not saved with its chunk.
        pub saved: bool,
        /// `Mob.despawnInPeacefulOverride`, `None`: the type's (`shouldDespawnInPeaceful`).
        pub peaceful_despawn: Option<bool>,
        /// `shouldBurnInDay` of a mob: false, it does not burn in the sun.
        pub burns_in_day: bool,
        /// A player's `affectsSpawning`: false, it neither makes mobs spawn nor keeps them from
        /// despawning, and activates no spawner.
        pub affects_spawning: bool,
        /// Paper's `frictionState`: `None` Vanilla's friction, `Some(false)` none, `Some(true)`
        /// the ground friction also in the air.
        pub friction: Option<bool>,
        /// More of Paper's state (entities 1.13): wandering traders, withers, bees, cubes,
        /// falling blocks, phantoms and piglins.
        pub more: crate::state::plugin_state::more::PaperMore,
    }

    /// The speed and motion factors Bukkit adds to a minecart; the default is Vanilla's.
    #[derive(Clone, Debug, PartialEq)]
    pub struct CartMods {
        /// `maxSpeed` on dry land (halved in water), `None`: the behaviour's.
        pub max_speed: Option<f64>,
        /// `slowWhenEmpty`: false, an empty minecart slows down like a ridden one.
        pub slow_when_empty: bool,
        /// The factors of the motion off rails on the ground (`derailedX/Y/Z`).
        pub derailed: Vec3,
        /// The factors of the motion off rails in the air (`flyingX/Y/Z`, the air drag).
        pub flying: Vec3,
    }
}

pub(crate) mod extra {
    use hybrid_base::{BlockPos, Vec3};

    /// Why and where an entity was added to its world.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct SpawnInfo {
        /// One of `crate::hooks::codes::entity::spawn_reason`.
        pub reason: u8,
        /// Where it was added; `None` when only the reason is known.
        pub origin: Option<Vec3>,
    }

    /// A fishing hook's wait times and lure angles (Paper's `FishingHook` fields); the default is
    /// Vanilla's.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct HookMods {
        /// `minWaitTime`.
        pub min_wait: i32,
        /// `maxWaitTime`.
        pub max_wait: i32,
        /// `minLureAngle`.
        pub min_angle: f32,
        /// `maxLureAngle`.
        pub max_angle: f32,
        /// `applyLure`.
        pub apply_lure: bool,
        /// `minLureTime`: the shortest wait of a lured fish before it bites.
        pub min_lure_time: i32,
        /// `maxLureTime`.
        pub max_lure_time: i32,
        /// Paper's `maxFishHookDistance`: how far the hook may be from its owner, in blocks.
        pub max_distance: f32,
        /// Paper's `rainInfluenced`: rain may shorten the wait.
        pub rain: bool,
        /// Paper's `skyInfluenced`: a covered sky may lengthen the wait.
        pub sky: bool,
    }

    /// A player's own settings plugins give it (Paper's per-player API); the default is Vanilla's.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct PaperPlayer {
        /// The handshake's intent was a transfer from another server.
        pub transferred: bool,
        /// `setViewDistance`: an own view distance.
        pub view_distance: Option<u8>,
        /// `setSimulationDistance`: an own simulation distance (only the client learns it).
        pub simulation_distance: Option<u8>,
        /// `flyingFallDamage`: `Some(true)` takes fall damage while it may fly.
        pub flying_fall_damage: Option<bool>,
        /// The blocks a plugin breaks for the player at its next tick (`Player.breakBlock`).
        pub breaks: Vec<BlockPos>,
    }
}

pub(crate) mod more {
    /// More Paper state of one entity; the default is Vanilla's behaviour.
    #[derive(Clone, Debug, PartialEq)]
    #[allow(
        clippy::struct_excessive_bools,
        reason = "independent flags of Paper's API, each with its own setter"
    )]
    pub struct PaperMore {
        /// A wandering trader's `canDrinkMilk`.
        pub trader_milk: bool,
        /// A wandering trader's `canDrinkPotion`.
        pub trader_potion: bool,
        /// A wither's `canPortal` (Vanilla's withers stay).
        pub wither_portals: bool,
        /// A bee's `rollingOverride`, `None`: Vanilla's rolling.
        pub bee_rolling: Option<bool>,
        /// A slime's, magma cube's or sulfur cube's `canWander`.
        pub cube_wander: bool,
        /// A falling block's `autoExpire`.
        pub falling_expire: bool,
        /// A phantom's `spawningEntity`.
        pub phantom_spawner: Option<u128>,
    }
}

/// Paper's origin (`Paper.Origin`, three doubles) in saved data.
pub(crate) fn load_origin(data: &Compound) -> Option<Vec3> {
    match data.get(ORIGIN_KEY) {
        Some(Tag::List(l)) => match l.0.as_slice() {
            [Tag::Double(x), Tag::Double(y), Tag::Double(z)] => Some(Vec3::new(*x, *y, *z)),
            _ => None,
        },
        _ => None,
    }
}

/// Writes Paper's origin (`Paper.Origin`) when there is one.
pub(crate) fn save_origin(origin: Option<Vec3>, out: &mut Compound) {
    if let Some(o) = origin {
        out.insert(
            ORIGIN_KEY,
            List(vec![Tag::Double(o.x), Tag::Double(o.y), Tag::Double(o.z)]),
        );
    }
}

/// `getDefaultGravity` of a type without a gravity attribute (living entities have one).
pub fn default_gravity(kind: hybrid_data::entity::EntityTypeId) -> f64 {
    match kind.name() {
        names::entity_type::EXPERIENCE_ORB
        | names::entity_type::FISHING_BOBBER
        | names::entity_type::SNOWBALL
        | names::entity_type::ICE_BALL
        | names::entity_type::EGG
        | names::entity_type::ENDER_PEARL => 0.03,
        names::entity_type::ARROW
        | names::entity_type::SPECTRAL_ARROW
        | names::entity_type::TRIDENT
        | names::entity_type::SPLASH_POTION
        | names::entity_type::LINGERING_POTION => 0.05,
        names::entity_type::EXPERIENCE_BOTTLE => 0.07,
        names::entity_type::LLAMA_SPIT => 0.06,
        name if matches!(
            name,
            names::entity_type::ITEM | names::entity_type::TNT | names::entity_type::FALLING_BLOCK
        ) || name.ends_with("minecart")
            || name.ends_with("boat")
            || name.ends_with("raft") =>
        {
            0.04
        }
        _ => 0.0,
    }
}

/// Paper's saved key of [`SpawnInfo::origin`] (three doubles).
pub const ORIGIN_KEY: &str = "Paper.Origin";

/// Paper's saved key of [`PaperState::max_air`].
pub const MAX_AIR_KEY: &str = "Bukkit.MaxAirSupply";
