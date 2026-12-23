use hybrid_base::{BlockPos, Vec3};
use hybrid_gamedata::explosion::{BlockInteraction, ExplosionLook};
use hybrid_world::entity::EntityId;

/// The block phase of an explosion that waits for the damage of the entities it hit
/// (`interactWithBlocks` and `createFire` after `hurtEntities`).
#[derive(Debug)]
pub(crate) struct PendingBlast {
    pub(crate) targets: Vec<BlockPos>,
    pub(crate) source: Option<EntityId>,
    pub(crate) indirect: Option<EntityId>,
    pub(crate) interaction: BlockInteraction,
    pub(crate) radius: f32,
    pub(crate) center: Vec3,
    pub(crate) fire: bool,
    /// The source leaves the level once this explosion is over ([`Level::despawn_exploded`]).
    ///
    /// [`Level::despawn_exploded`]: crate::state::Level::despawn_exploded
    pub(crate) source_leaves: bool,
}

/// Reused buffers of a level's explosions and the per-tick exposure cache.
#[derive(Debug, Default)]
pub(crate) struct Scratch {
    /// The block states of [`Shapes`].
    pub(crate) states: Vec<u16>,
    /// The exposures of this tick by centre and entity box.
    pub(crate) exposures: exposure::Exposures,
    /// The buffers of the block rays' [`Cube`].
    pub(crate) cube: CubeBuffers,
}

/// An explosion for the clients (`ClientboundExplodePacket`), sent to players within 64 blocks.
#[derive(Clone, Debug, PartialEq)]
pub struct ExplosionEvent {
    /// Centre.
    pub center: Vec3,
    /// Radius (power).
    pub radius: f32,
    /// Number of blocks blown up.
    pub block_count: i32,
    /// `isSmall()`: the small particle instead of the emitter.
    pub small: bool,
    /// Knockback for the clients that move what it pushed: the controlling player, the
    /// pushed entity (the player or its vehicle) and the impulse
    /// (`ClientboundAddEntityMotionPacket`).
    pub hit_players: Vec<(EntityId, EntityId, Vec3)>,
    /// The burst sound of a wind charge (gust particles, no block particles); `None` for
    /// normal explosions.
    pub wind_sound: Option<&'static str>,
    /// The particles and sound of an enchantment's explosion; `None` for the default ones.
    pub look: Option<std::sync::Arc<ExplosionLook>>,
}

/// The damage an explosion deals to a living entity (`entity.hurtServer(level,
/// damageSources().explosion(source, indirect), amount)`), applied by the mob system.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExplosionHurt {
    /// The entity hit.
    pub target: EntityId,
    /// `getEntityDamageAmount`.
    pub amount: f32,
    /// The exploding entity (`getDirectSourceEntity`).
    pub source: Option<EntityId>,
    /// The entity that caused it (`getIndirectSourceEntity`).
    pub indirect: Option<EntityId>,
    /// Centre (the damage position without a source entity).
    pub center: Vec3,
    /// `ServerExplosion.shouldAffectBlocklikeEntities` with mob griefing off: the explosion
    /// breaks blocks and is no wind charge (with mob griefing on only the wind charge part
    /// counts, see [`ExplosionHurt::wind`]).
    pub blocklike: bool,
    /// The source is a wind charge.
    pub wind: bool,
    /// `badRespawnPointExplosion` instead of `explosion`.
    pub bad_respawn_point: bool,
    /// The damage type of an enchantment's explosion, see [`ExplosionStyle::damage`].
    pub damage: Option<(hybrid_item::damage::DamageKind, bool)>,
    /// The dragon part hit (`EnderDragonPart.hurtServer`), when `target` is a dragon hit
    /// through one of its parts.
    pub part: Option<usize>,
}

/// The reused buffers of [`Cube`]: between explosions every loss is unknown and no block
/// reached.
#[derive(Debug, Default)]
pub(crate) struct CubeBuffers {
    /// Per block: [`Cube::UNKNOWN`] or the loss (0 for none).
    pub(crate) losses: Vec<f32>,
    /// Per block: whether a ray reached it.
    pub(crate) reached: Vec<bool>,
    /// The blocks with a known loss.
    pub(crate) known: Vec<u32>,
    /// The rays' powers.
    pub(crate) powers: Vec<f32>,
}
pub(crate) mod exposure {
    use hybrid_base::hash::FxHashMap;

    /// The exposures of this tick by centre and entity box, and the sections whose blocks changed
    /// since the first of them was computed.
    #[derive(Debug, Default)]
    pub(crate) struct Exposures {
        /// By centre and box bits: the exposure and [`Self::changes`] when it was computed.
        pub(crate) seen: FxHashMap<[u64; 9], (f32, u32)>,
        /// Per section (block coordinates `>> 4`): [`Self::changes`] at its last block change.
        pub(crate) changed: FxHashMap<[i32; 3], u32>,
        /// Block changes recorded since the cache started.
        pub(crate) changes: u32,
        /// The game time of the cache.
        pub(crate) time: i64,
        /// The chunk table's read key after the last change the cache saw.
        pub(crate) key: (u64, u64),
    }
}
