pub(crate) mod active {
    use hybrid_item::effect::MobEffect;
    use hybrid_item::effect::attribute::Modifiers;
    use hybrid_item::effect::instance::EffectInstance;
    use hybrid_world::entity::EntityId;

    /// What the entity's own client is told (`ServerPlayer.onEffectAdded` /
    /// `onEffectUpdated` / `onEffectsRemoved`, and `sendEffectToPassengers` for riders).
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum EffectEvent {
        /// `update_mob_effect`; `blend` for a newly added effect; the entity that caused it
        /// (`addEffect(effect, source)`).
        Update {
            instance: EffectInstance,
            blend: bool,
            source: Option<EntityId>,
        },
        /// `remove_mob_effect`.
        Remove(MobEffect),
        /// `update_mob_effect` without a change (`sendActivePlayerEffects`): no `onEffectUpdated`.
        Resend(EffectInstance),
        /// The sound of an effect added outside the entity's tick (`onEffectAdded`), played by
        /// the owner at the entity.
        Sound(Box<str>),
    }

    /// Effect events name effects and entities, never stacks.
    impl crate::state::cut::CutState for EffectEvent {}

    /// The active effects of a living entity, sorted by effect id.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ActiveEffects {
        pub(crate) list: Vec<EffectInstance>,
        /// The attribute modifiers effects (and other sources) add.
        pub modifiers: Modifiers,
        /// `effectsDirty`: particles, invisibility and glowing must be recomputed.
        pub(crate) dirty: bool,
        /// Packets for the entity's own client (and riders), drained by the owner.
        pub(crate) events: Vec<EffectEvent>,
        /// Effects added while the effects tick (`addEffect` from inside an effect tick).
        pub(crate) deferred: Vec<EffectInstance>,
        /// Structural changes of the effect map (`HashMap.modCount`): the effects tick stops
        /// where Vanilla's iterator throws `ConcurrentModificationException`.
        pub(crate) mods: ModCount,
        /// The plugin cause (`effect_cause`) of the next change ([`Self::set_cause`]).
        pub(crate) cause: ModCount,
        /// The synched effect data as last set ([`Self::take_data_change`]).
        pub(crate) synced: SyncedDigest,
    }

    /// Effects hold no stacks.
    impl crate::state::cut::CutState for ActiveEffects {}

    /// A digest of the synched effect data that never makes two effect sets differ.
    #[derive(Clone, Copy, Debug, Default)]
    pub(crate) struct SyncedDigest(pub(crate) u64);

    /// A change counter that never makes two effect sets differ.
    #[derive(Clone, Copy, Debug, Default)]
    pub(crate) struct ModCount(pub(crate) u32);
}

pub(crate) mod cloud {
    use hybrid_item::effect::potion::PotionContents;
    use hybrid_world::entity::EntityId;

    /// The kind data of an `area_effect_cloud` entity.
    #[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
    pub struct CloudData {
        /// `DATA_RADIUS`.
        pub radius: f32,
        pub radius_on_use: f32,
        pub radius_per_tick: f32,
        /// Ticks after the wait time it lasts, `-1` forever.
        pub duration: i32,
        pub duration_on_use: i32,
        pub wait_time: i32,
        pub reapplication_delay: i32,
        /// `tickCount` (`Age`).
        pub age: i32,
        /// `DATA_WAITING`.
        pub waiting: bool,
        pub owner: Option<EntityId>,
        /// The owner's UUID (`Owner`), kept for saving.
        pub owner_uuid: Option<u128>,
        pub contents: PotionContents,
        pub duration_scale: f32,
        /// `customParticle` is the dragon's breath (the only custom particle the server sets).
        pub dragon_breath: bool,
        /// `victims`: entities and the tick they may be affected again.
        pub victims: Vec<(EntityId, i32)>,
        /// The custom name (`CustomName`, from the potion's `custom_name`), encoded.
        pub custom_name: Option<Box<[u8]>>,
    }
}

pub(crate) mod thrown {
    use crate::item::ItemStack;
    use hybrid_world::entity::EntityId;

    /// The kind data of a thrown potion.
    #[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
    pub struct ThrownPotion {
        /// The thrower (`Projectile.owner`).
        pub owner: Option<EntityId>,
        /// The thrower's UUID as stored (`Owner`), until it is found.
        pub owner_uuid: Option<u128>,
        /// The potion item (`DATA_ITEM_STACK`, count 1).
        pub stack: crate::state::cut::Tracked<ItemStack>,
        /// `leftOwner`.
        pub left_owner: bool,
        /// `tickCount`.
        pub tick_count: i32,
        /// `hasBeenShot`: the `PROJECTILE_SHOOT` game event was posted.
        pub has_been_shot: bool,
        /// `fallDistance` (`applyEffectsFromBlocks`, not saved).
        pub fall_distance: f64,
        /// The fluid contact of the last `baseTick`.
        pub fluids: crate::state::motion::FluidTracking,
        /// The state of its own random (`Entity.random`).
        pub random_state: i64,
    }
}
