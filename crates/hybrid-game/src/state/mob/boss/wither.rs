use hybrid_base::Vec3;
use hybrid_world::entity::EntityId;
pub(crate) use skull::Skull;

/// The kind state.
#[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
pub struct State {
    /// `DATA_ID_INV`: ticks of the charge-up left.
    pub invulnerable_ticks: i32,
    /// `DATA_TARGET_A/B/C`: the heads' targets (entity and its network id).
    pub targets: [Option<(EntityId, i32)>; 3],
    /// `nextHeadUpdate`.
    pub next_head_update: [i32; 2],
    /// `idleHeadUpdates`.
    pub idle_head_updates: [i32; 2],
    /// `destroyBlocksTick`.
    pub destroy_blocks_tick: i32,
    /// The boss bar's UUID (`Mth.createInsecureUUID(random)`).
    pub bar_id: u128,
}

// --- Goals ----------------------------------------------------------------------------------

/// The wither's own goals.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WitherGoal {
    /// `WitherDoNothingGoal`: nothing during the charge-up.
    DoNothing,
    /// `RangedAttackGoal(this, 1.0, 40, 20.0F)`.
    RangedAttack {
        target: Option<EntityId>,
        attack_time: i32,
        see_time: i32,
    },
    /// `WaterAvoidingRandomFlyingGoal(this, 1.0)`.
    RandomFly { wanted: Vec3 },
    /// `NearestAttackableTargetGoal(LivingEntity, 0, false, false, LIVING_ENTITY_SELECTOR)`.
    NearestLiving {
        found: Option<EntityId>,
        target_mob: Option<EntityId>,
    },
}
pub(crate) mod skull {
    use hybrid_world::entity::EntityId;

    /// The kind data of a `wither_skull` (`WitherSkull`).
    #[derive(Clone, Debug, Default, PartialEq, hybrid_macros::CutTracked)]
    pub struct Skull {
        /// The shooter (`Projectile.owner`).
        pub owner: Option<EntityId>,
        /// The shooter's UUID as stored (`Owner`), when it was not resolved.
        pub owner_uuid: Option<u128>,
        /// `DATA_DANGEROUS`: the blue skull.
        pub dangerous: bool,
        /// `accelerationPower`.
        pub acceleration_power: f64,
        /// `leftOwner`.
        pub left_owner: bool,
        /// `hasBeenShot`: the `projectile_shoot` game event is posted.
        pub has_been_shot: bool,
        /// `tickCount`.
        pub tick_count: i32,
        /// The fluid contact of the last `baseTick`.
        pub fluids: crate::state::motion::FluidTracking,
        /// The state of its own random (`Entity.random`).
        pub random_state: i64,
    }
}
