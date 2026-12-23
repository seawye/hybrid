use crate::state::entities::{EntityExtra, FallingBlockData, KnotData, PrimedTntData};
use crate::state::experience_orb::ExperienceOrbData;
use crate::state::item_entity::ItemData;
use crate::state::mob::boss::special::SpecialData;
use crate::state::mob::projectile::ArrowData;
use crate::state::{MobData, PlayerData};
use hybrid_base::hash::{FxHashMap, FxHashSet};
use hybrid_world::entity::{Dense, EntityId};

/// The kind stores and the side state of the entities of [`super::Entities`]: everything of an
/// entity besides its core columns. Side maps are keyed by the entity and hold only the
/// entities that have such state.
#[derive(Debug, Default)]
pub struct KindData {
    /// Player kind data.
    pub players: Dense<PlayerData>,
    /// Item entity kind data.
    pub items: Dense<ItemData>,
    /// Falling block kind data.
    pub falling_blocks: Dense<FallingBlockData>,
    /// Mob kind data (every type with a [`crate::mob::Kind`]).
    pub mobs: Dense<MobData>,
    /// Arrow kind data.
    pub arrows: Dense<ArrowData>,
    /// Primed TNT kind data.
    pub primed_tnts: Dense<PrimedTntData>,
    /// Area effect cloud kind data.
    pub clouds: Dense<crate::state::effect::cloud::CloudData>,
    /// Experience orb kind data.
    pub experience_orbs: Dense<ExperienceOrbData>,
    /// Kind data of the bosses' non-living entities (skulls, crystals, fireballs).
    pub specials: Dense<SpecialData>,
    /// Boat kind data (every type of [`crate::vehicle::BoatKind`]).
    pub boats: Dense<crate::state::vehicle::BoatData>,
    /// Leash knot kind data.
    pub knots: Dense<KnotData>,
    /// Projectile kind data besides arrows (every type of [`crate::mob::missile::MissileKind`]).
    pub missiles: Dense<crate::state::mob::missile::MissileData>,
    /// Minecart kind data (every type of [`crate::minecart::MinecartKind`]).
    pub minecarts: Dense<crate::state::minecart::MinecartData>,
    /// Lightning bolt kind data.
    pub bolts: Dense<crate::state::lightning::LightningData>,
    /// Decoration kind data: item frames, paintings, cushions, markers, interactions and
    /// displays (see [`crate::decoration`]).
    pub decor: Dense<crate::state::decoration::Decor>,
    /// Entity tags (`Entity.tags`) of the entities that have any.
    pub(crate) tags:
        crate::state::cut::TrackedMap<EntityId, Vec<String>, hybrid_base::hash::FxBuildHasher>,
    /// Plugins' persistent data (`BukkitValues`, as Paper saves it) of the entities that have
    /// any.
    pub(crate) persistent: crate::state::cut::TrackedMap<EntityId, hybrid_nbt::Compound>,
    /// The keys Paper, Spigot and Bukkit add to saved entities
    /// ([`super::foreign_entity_key`]) of the entities loaded with any: kept as they are and
    /// saved again.
    pub(crate) foreign: crate::state::cut::TrackedMap<EntityId, hybrid_nbt::Compound>,
    /// The Paper state of the entities a plugin changed ([`super::Entities::paper`]); empty
    /// in a world without any.
    pub(crate) paper: crate::state::cut::TrackedMap<
        EntityId,
        crate::state::plugin_state::entity::PaperState,
        hybrid_base::hash::FxBuildHasher,
    >,
    /// Why and where entities were added while plugins were loaded
    /// ([`super::Entities::spawn_info`]); empty in a world without plugins.
    pub(crate) spawn_info: FxHashMap<EntityId, crate::state::plugin_state::extra::SpawnInfo>,
    /// Why experience orbs were added while plugins were loaded
    /// ([`super::Entities::orb_cause`]); empty in a world without plugins.
    pub(crate) orb_info: FxHashMap<EntityId, crate::output::OrbCause>,
    /// `DATA_ARROW_COUNT_ID` and `removeArrowTime` of the mobs with arrows stuck in them
    /// (players keep theirs in their survival state).
    pub stuck_arrows: FxHashMap<EntityId, crate::state::mob::projectile::StuckArrows>,
    /// The combat trackers of the mobs that took damage (players keep theirs in their
    /// survival state; `recheckStatus` runs when one is recorded to or read).
    pub combat: FxHashMap<EntityId, crate::state::survival::combat::CombatTracker>,
    /// Rare `Entity` and `Mob` NBT state of the entities that have any.
    pub(crate) extras:
        crate::state::cut::TrackedMap<EntityId, EntityExtra, hybrid_base::hash::FxBuildHasher>,
    /// `LeashData.angularMomentum` of the leashed entities.
    pub leash_momentum: FxHashMap<EntityId, f64>,
    /// The portal state (`portalProcess`, `portalCooldown`) of the entities besides players
    /// that are in a portal or cool down after one; players keep theirs in their data.
    pub portals: FxHashMap<EntityId, crate::state::portal::PortalState>,
    /// The mobs a plugin gave other ticks of invulnerability after a full hit than Vanilla's
    /// 20 (`LivingEntity.setMaximumNoDamageTicks`; not saved).
    pub max_damage_cooldown: FxHashMap<EntityId, i32>,
    /// The attributes plugins gave mobs and players beyond their type's
    /// (`Attributable.registerAttribute`; not saved).
    pub registered_attributes: FxHashMap<EntityId, Vec<hybrid_item::effect::attribute::Attribute>>,
    /// The equipment of the mobs that held any when a plugin listening to
    /// `EQUIPMENT_CHANGE` last saw them (`lastEquipmentItems`, by `EquipmentSlot` ordinal):
    /// empty while no plugin listens ([`crate::mob::equipment::changed_event`]).
    pub equipment_seen: FxHashMap<EntityId, Box<[crate::item::ItemStack; 8]>>,
    /// The mobs given a path since they last had none or finished one
    /// (`ServerLevel.navigatingMobs` narrowed to those that can react): a block shape change
    /// looks at these only ([`crate::mob::nav::block_shape_changed`]), which also drops those
    /// whose path is gone or done.
    pub(crate) pathing: FxHashSet<EntityId>,
    /// The item entities brains remember, with those mobs: their memories keep the item's final
    /// position when it leaves the world, as Vanilla's keep the removed `ItemEntity`.
    pub(crate) wanted_items: FxHashMap<EntityId, Vec<EntityId>>,
}
