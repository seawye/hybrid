use crate::state::entities::access::Riding;
use crate::state::entities::kinds::KindData;
use hybrid_base::hash::{FxHashMap, FxHashSet};
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_world::entity::{EntityId, EntityStore};

/// What a passenger that got off while only the entities were at hand leaves for the level.
#[derive(Debug)]
pub(crate) enum LeftBehind {
    /// A game event of the entity `source`, which may be gone by then: `entity_dismount` of the
    /// passenger where its vehicle was, `entity_die` of a killed vehicle. `radius`: how far it
    /// reaches, `None` where the plugins have not heard it yet.
    Event {
        event: u16,
        source: EntityId,
        uuid: u128,
        at: Vec3,
        radius: Option<i32>,
    },
    /// The vehicle's sound.
    Sound { sound: u16, at: Vec3 },
    /// The contents of a container entity that was removed, with its loot table and seed when
    /// they were never rolled.
    Contents {
        at: Vec3,
        items: Vec<crate::item::ItemStack>,
        loot: Option<(String, i64)>,
    },
}

/// A leash knot (`LeashFenceKnotEntity`).
#[derive(Clone, Copy, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct KnotData {
    /// The fence block (`BlockAttachedEntity.pos`).
    pub pos: BlockPos,
    /// Whether a lead was ever tied to it: only then does losing its last lead discard it
    /// (`notifyLeasheeRemoved`); a summoned knot stays.
    pub held: bool,
    /// `ticksSinceLastCheck`.
    pub since_check: i32,
}

/// The kind data of a `falling_block` (`FallingBlockEntity`).
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent flags of `FallingBlockEntity` as Vanilla keeps them"
)]
pub struct FallingBlockData {
    /// The falling block.
    pub state: BlockState,
    /// Ticks since it started falling.
    pub time: i32,
    /// Whether it drops as an item where it cannot land (`dropItem`).
    pub drop_item: bool,
    /// Where it started falling (`DATA_START_POS`).
    pub start: BlockPos,
    /// `hurtEntities`, `fallDamagePerDistance` and `fallDamageMax`: anvils and falling
    /// stalactite tips hurt the entities they land on.
    pub hurt_entities: bool,
    pub fall_hurt_amount: f32,
    pub fall_hurt_max: i32,
    /// `cancelDrop`: an anvil broke on landing.
    pub cancel_drop: bool,
    /// `fallDistance`.
    pub fall_distance: f64,
    /// The water tracker's `touchedWhileMoving`: a falling block never updates its fluids, so
    /// water once touched on the way keeps its fall distance multiplier at 0.
    pub water_touched: bool,
    /// `stuckSpeedMultiplier`: cobwebs and powder snow slow the next move.
    pub stuck: hybrid_base::Vec3,
    /// The seed of the entity's own random (`Entity.random`), drawn once by an anvil's chip
    /// roll.
    pub seed: i64,
    /// `blockData` (`TileEntityData`): merged into the block entity of the landed block.
    pub block_data: crate::state::cut::Tracked<Option<Box<hybrid_nbt::Compound>>>,
}

/// The kind data of a `tnt` entity (`PrimedTnt`).
#[derive(Clone, Copy, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct PrimedTntData {
    /// Ticks until it explodes (`DATA_FUSE_ID`).
    pub fuse: i32,
    /// The block it shows (`DATA_BLOCK_STATE_ID`).
    pub state: BlockState,
    /// The entity that primed it (`owner`).
    pub owner: Option<EntityId>,
    /// `explosionPower`.
    pub explosion_power: f32,
    /// `fallDistance`.
    pub fall_distance: f64,
    /// The last fluid update kept a fluid tracker (not saved; see `FluidContact::tracked`).
    pub fluid_tracked: bool,
    /// `stuckSpeedMultiplier`: cobweb or powder snow slow the next move.
    pub stuck: Vec3,
    /// `usedPortal`: it came through a portal (not saved), so its explosion spares nether
    /// portal blocks.
    pub used_portal: bool,
    /// `tickCount`: the ticks it lived (not saved).
    pub tick_count: u32,
}

/// Entity state few entities have, set by NBT.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityExtra {
    /// `Entity.customData` (the `data` tag).
    pub data: Option<hybrid_nbt::Compound>,
    /// `Mob.lootTable` (`DeathLootTable`): drops instead of the type's table.
    pub death_loot_table: Option<String>,
    /// `Mob.lootTableSeed` (`DeathLootTableSeed`); 0 = the table's random sequence.
    pub death_loot_seed: i64,
    /// The `attributes` a mob was given by NBT or a base value change, which its save keeps.
    pub attributes: crate::state::mob::entity_nbt::NbtAttributes,
}

/// How long [`Entities::look_candidate`] knows a removed player or mob: the longest a mob walks
/// to one target (`MoveToTargetSink`).
pub(crate) const REMOVED_MOB_TICKS: i64 = 250;

/// All entities of a world. Kinds without own data yet only live in the core store.
///
/// The core columns of each entity live in the store, its kind data and side state in
/// [`KindData`]. What is not one entity's (indexes, queues, the POI and raids) is the world's.
#[derive(Debug, Default)]
pub struct Entities {
    /// A foreign inventory lent for the duration of a viewer's packet handling.
    pub(crate) menu_slots: (Option<(EntityId, bool)>, Vec<crate::item::ItemStack>),
    /// The living data of the player whose own action runs, while the handlers of its events
    /// read it here ([`crate::state::acting::Acting`]); the player itself is out of the level then.
    pub(crate) acting: Option<Box<crate::state::acting::Acting>>,
    /// Whether the world has the `minecart_improvements` experiment
    /// (`AbstractMinecart.useExperimentalMovement`): minecarts move with `NewMinecartBehavior`.
    pub minecart_improvements: bool,
    /// What the world hides of the items other players see (`anticheat.obfuscation.items`).
    pub item_obfuscation: crate::item_obfuscation::ItemObfuscation,
    /// The level's game time now, for what a mob reads of its level when it is created
    /// (`Villager.registerBrainGoals`); the level keeps it current.
    pub game_time: i64,
    /// The time of the overworld day now, like [`Entities::game_time`]; the world sets it with
    /// each tick's environment.
    pub day_time: i64,
    /// The key of the level's dimension; empty for entities in no level.
    pub(crate) dimension: Box<str>,
    /// Core columns, tick order and section index.
    pub store: EntityStore,
    pub(crate) ticking_mob: Option<EntityId>,
    /// The entities a spawn, launch, transform or block drop event announces
    /// ([`Entities::spawned`], [`Entities::transforming_into`], the drops of a broken block): in
    /// the store for its handlers' reads and writes, not in the world yet, so the plugins'
    /// entity queries leave them out as Paper's do. Empty outside such events.
    pub unadded: Vec<EntityId>,
    /// The kind data and side state.
    pub(crate) kinds: KindData,
    /// Network id → entity of mobs (attack and interaction packets name their target by it).
    pub by_network_id: FxHashMap<i32, EntityId>,
    /// The plugins' NPCs ([`Entities::npc`]); empty in a world without any.
    pub npcs: FxHashMap<EntityId, crate::state::npc::Npc>,
    /// The mobs given a `waypoint_transmit_range` (base value or modifier) since they were
    /// added: the locator bar looks at these only and drops those gone or not transmitting.
    pub waypoint_mobs: FxHashSet<EntityId>,
    /// The mobs whose `waypoint_transmit_range` was updated since the last locator bar update
    /// (`onAttributeUpdated`: `trackWaypoint` remakes their connections).
    pub waypoint_retrack: FxHashSet<EntityId>,
    /// Mobs whose effects changed the synched effect data (`effectsDirty`): their invisibility
    /// and glowing flags follow after the entity tick (`ChunkMap.sendEntityChanges`, see
    /// [`crate::effect::living::update_dirty_flags`]).
    pub(crate) effect_flags: Vec<EntityId>,
    /// The UUIDs of the player NPCs removed since [`Entities::take_npcs_gone`].
    pub(crate) npcs_gone: Vec<u128>,
    /// The cause of the orbs added now ([`Entities::with_orb_cause`]).
    pub(crate) orb_cause: Option<crate::output::OrbCause>,
    /// The UUIDs of the entities (not players) destroyed since [`Entities::take_destroyed`]
    /// (`EntityCallbacks.onDestroyed`): their scores and team go (`Scoreboard.entityRemoved`).
    pub(crate) destroyed: Vec<u128>,
    /// The network ids of the entities that left the world for good since
    /// [`Entities::drain_gone_network_ids`] (destroyed, unloaded, moved to another world as a
    /// new entity, players that left the server): what plugins showed of them goes.
    pub(crate) gone_network_ids: Vec<i32>,
    /// Player entities by UUID (owners and leash holders are found by it).
    pub players_by_uuid: FxHashMap<u128, EntityId>,
    /// Players that left for another world ([`Entities::despawn_player`]) by their id here,
    /// with their UUID and the game time they left: the world's boss bars hold the id until
    /// their next player update and still reach the player through it, like Vanilla's
    /// `ServerBossEvent` holding the `ServerPlayer`.
    pub(crate) departed: FxHashMap<EntityId, (u128, i64)>,
    /// Final type and position of players and mobs that brains may still look at or walk to
    /// ([`Entities::look_candidate`]).
    pub(crate) removed_mobs: FxHashMap<EntityId, (hybrid_data::entity::EntityTypeId, Vec3, i64)>,
    /// The points of interest of the world's live chunks (`ServerLevel.getPoiManager`): here,
    /// so mob ticks can claim and release tickets while the entities are out of the level.
    pub poi: crate::poi::PoiManager,
    /// The raids of the world (`ServerLevel.getRaids`), next to the POI for the same reason.
    pub raids: crate::state::raid::Raids,
    /// Mobs whose equipment a menu changed: the next tick sends it to the players tracking
    /// them (`LivingEntity.detectEquipmentUpdates`).
    pub equipment_updates: Vec<EntityId>,
    /// The players each entity is shown to (`TrackedEntity.seenBy`). Only the world's entity
    /// tracker changes it ([`Entities::tracking_parts`]); whatever reads the entities reads it
    /// ([`Entities::viewers`]), also in the middle of a step.
    pub(crate) seen_by: hybrid_world::tracking::SeenBy,
    /// Projectiles just shot whose ammo or weapon has `projectile_spawned` effects beyond an
    /// unconditional `ignite`, with that stack (`Projectile.applyOnProjectileSpawned`; run by
    /// [`crate::mob::projectile::run_projectile_spawned`]).
    pub projectile_spawned: Vec<(EntityId, crate::item::ItemStack)>,
    /// The plugin hooks of the world (a copy of the level's), so the code that only holds the
    /// entities (mob ticks, spawning) reaches them; `None` without plugins.
    pub(crate) hooks: EntityHooks,
    /// The players of the other worlds (projectile owners that went through a portal).
    pub elsewhere: crate::state::presence::Elsewhere,
    /// What the tick owes projectile owners in other worlds, sent there after it.
    pub remote_awards: Vec<crate::state::advancements::view::RemoteAward>,
    /// Vehicles and their passengers (`Entity.vehicle`, `Entity.passengers`).
    pub(crate) riding: Riding,
    /// The passengers whose exit events run now, innermost last: the step that fired the event
    /// gets them off.
    pub(crate) leaving: Vec<EntityId>,
    /// The entities whose removal began and whose own exit event runs now: removing one of them
    /// again does nothing.
    pub(crate) removing: Vec<EntityId>,
    /// What waits for [`crate::level::Level::post_dismounts`].
    pub(crate) left_behind: Vec<LeftBehind>,
    /// The source of the game event being posted when it may be gone, with its UUID.
    pub(crate) event_source: Option<(EntityId, u128)>,
    /// The leashed entities and what holds them (`leashHolder`): a player, mob or leash knot.
    pub(crate) leashes:
        crate::state::cut::TrackedMap<EntityId, EntityId, hybrid_base::hash::FxBuildHasher>,
    /// The goals plugins added to mobs, out of line: mobs without any keep Vanilla's goals
    /// (see [`crate::mob::goals::plugin`]).
    pub plugin_goals: crate::state::mob::goals::plugin::PluginGoals,
    /// The seam where entities enter and leave the level ([`membership`]).
    pub(crate) membership: membership::Membership,
    /// What the next journal cut must write besides the tracked fields
    /// ([`crate::state::cut`]).
    pub(crate) cut: crate::state::cut::CutMarks,
}

/// The plugin hooks [`Entities`] keeps ([`Entities::hooks_for`]).
#[derive(Clone, Default)]
pub(crate) struct EntityHooks(
    pub(crate) Option<std::sync::Arc<dyn crate::state::hooks::GameHooks + Send>>,
);
pub(crate) mod access;
pub(crate) mod kinds;
pub(crate) mod membership;

/// The key of the plugins' persistent data in an entity's NBT (Paper's `BukkitValues`).
pub const PERSISTENT_DATA: &str = "BukkitValues";

/// Whether a key of saved entity data is one Paper, Spigot or Bukkit adds and Vanilla never
/// reads (`Paper.SpawnReason`, `Bukkit.Aware`, `Spigot.ticksLived`, `WorldUUIDMost`, ...) or
/// one of a mod ([`mod_data_key`]). Hybrid keeps them on the entity and saves them again, so
/// a world goes back to Paper or the mod's server with them (#461).
pub fn foreign_entity_key(key: &str) -> bool {
    key.starts_with("Paper.")
        || key.starts_with("Bukkit.")
        || key.starts_with("Spigot.")
        || key == "WorldUUIDMost"
        || key == "WorldUUIDLeast"
        || mod_data_key(key)
}

/// Whether a root key of saved entity or block entity data holds a mod's data, which Vanilla
/// never reads: a namespaced key (`neoforge:attachments`, `fabric:attachments`; Vanilla's keys
/// have no namespace) or one of the mod loaders' data roots (`ForgeCaps`, `ForgeData`,
/// `NeoForgeData`, `cardinal_components`).
pub fn mod_data_key(key: &str) -> bool {
    key.contains(':')
        || matches!(
            key,
            "ForgeCaps" | "ForgeData" | "NeoForgeData" | "cardinal_components"
        )
}

/// The keys of saved entity data that [`foreign_entity_key`] accepts; empty (and allocating
/// nothing) for data without any.
pub fn foreign_entity_data(nbt: &hybrid_nbt::Compound) -> hybrid_nbt::Compound {
    nbt.filtered(|key, _| foreign_entity_key(key))
}

/// `ServerLevel.isPositionEntityTicking`: the entities of the chunk at `pos` tick
/// (`canPositionTick`) and it is in simulation distance (`inEntityTickingRange`).
pub fn is_position_entity_ticking(
    chunks: &hybrid_world::chunks::Chunks,
    store: &EntityStore,
    pos: Vec3,
) -> bool {
    is_chunk_entity_ticking(
        chunks,
        store,
        hybrid_base::math::floor(pos.x) >> 4,
        hybrid_base::math::floor(pos.z) >> 4,
    )
}

/// [`is_position_entity_ticking`] for the chunk `x`, `z`.
pub fn is_chunk_entity_ticking(
    chunks: &hybrid_world::chunks::Chunks,
    store: &EntityStore,
    x: i32,
    z: i32,
) -> bool {
    store.is_chunk_ticking(x, z) && chunks.in_entity_ticking_range(hybrid_base::ChunkPos::new(x, z))
}

/// The iteration order of a Java `HashSet<String>` filled in the order of `items`: by the
/// bucket of the spread `String.hashCode` in a table of the capacity the size needs (16,
/// doubled past three quarters), then in insertion order.
pub fn java_hash_set_order(items: &[String]) -> Vec<&String> {
    let mut out: Vec<&String> = items.iter().collect();
    java_hash_order_by(&mut out, |s| s.as_str());
    out
}

/// Sorts `items` (in insertion order) into the iteration order of a Java `HashMap` or
/// `HashSet` keyed by the string `key` gives ([`java_hash_set_order`]).
pub fn java_hash_order_by<T>(items: &mut [T], key: impl Fn(&T) -> &str) {
    java_hash_order_by_code(items, |item| hybrid_base::math::java_string_hash(key(item)));
}

/// [`java_hash_order_by`] with the keys' `hashCode`.
pub fn java_hash_order_by_code<T>(items: &mut [T], hash_code: impl Fn(&T) -> i32) {
    java_hash_order_sized(items, items.len(), hash_code);
}

/// [`java_hash_order_by_code`] for `items` of a `HashMap` that held up to `entries` entries
/// (its table never shrinks).
pub fn java_hash_order_sized<T>(items: &mut [T], entries: usize, hash_code: impl Fn(&T) -> i32) {
    let mut capacity: usize = 16;
    while entries.max(items.len()) > capacity / 4 * 3 {
        capacity *= 2;
    }
    let bucket = |h: i32| {
        let h = u32::from_ne_bytes(h.to_ne_bytes());
        usize::try_from(h ^ (h >> 16)).unwrap_or(0) & (capacity - 1)
    };
    items.sort_by_key(|item| bucket(hash_code(item)));
}

impl Entities {
    /// Whether the acting player's inventory here misses its open menu, which its event's site
    /// holds: its cursor and slots cannot be read.
    pub fn menu_out(&self) -> bool {
        self.acting.as_deref().is_some_and(|a| a.menu_out)
    }
}
