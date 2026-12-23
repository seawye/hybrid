//! Live borrows and scratch buffers shared across a tick.
use crate::state::survival::combat::AttackerName;

use crate::item::ItemStack;
use crate::output::Effect;
use crate::rules::{Difficulty, GameRules};
use crate::state::environment::Environment;
use crate::state::mob::{MobSettings, boss, nav, path, world_action::WorldAction};
use crate::state::survival::blocks::{BlockAccess, BlockFacts};
use crate::state::survival::player::ahead::PlayerAhead;
use crate::state::{Entities, Level, PlayerData};
use hybrid_base::random::LegacyRandom;
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_item::damage::DamageTypes;
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_protocol::text::Component;
use hybrid_world::entity::{EntityId, EntityMut};
use lend::PlayerLend;

/// What the survival logic reads and writes besides the player.
pub struct Env<'a> {
    /// The server's game data (loot tables, recipes, tags); `None` without data packs.
    pub data: Option<&'a hybrid_gamedata::GameData>,
    /// The level (its blocks; its entities may be out). `None`: nothing of it is known.
    pub level: Option<&'a crate::state::Level>,
    /// The level's seeds of new entities and sounds.
    pub seeds: &'a crate::seeds::Seeds,
    pub types: &'a DamageTypes,
    pub facts: &'a BlockFacts,
    pub blocks: &'a dyn BlockAccess,
    pub rules: &'a GameRules,
    pub difficulty: Difficulty,
    pub game_time: i64,
    /// The world's lowest block.
    pub min_y: i32,
    /// The world's void damage (Paper's settings).
    pub void_damage: crate::state::level::settings::VoidDamage,
    /// Invulnerable players spend exhaustion when they heal naturally
    /// (`LevelSettings::invulnerable_heal_exhaustion`).
    pub invulnerable_heal_exhaustion: bool,
    /// `logicalHeight` of the world's dimension type.
    pub logical_height: i32,
    /// The world's dimension, e.g. `minecraft:overworld`.
    pub dimension: &'a str,
    /// `Level.isRainingAt`.
    pub raining_at: &'a dyn Fn(BlockPos) -> bool,
    /// The world border, where players take `outsideBorder` damage.
    pub border: Option<&'a crate::state::level::border::WorldBorder>,
    /// An End gateway at the position takes a player: `false` while it cools down, else it
    /// starts its cooldown (`TheEndGatewayBlockEntity.triggerCooldown`).
    pub enter_gateway: &'a mut dyn FnMut(BlockPos) -> bool,
    pub random: &'a mut LegacyRandom,
    pub out: &'a mut Vec<Effect>,
    /// Plugin hooks (damage).
    pub hooks: &'a dyn crate::state::hooks::GameHooks,
    /// What plugins may read during these hooks.
    pub hook_world: crate::state::hooks::HookWorld<'a>,
    /// The world lent to the players' ticks ([`with_player`]): the plugins' damage and death
    /// events of the ticking player borrow it back. `None`: they see [`Self::hook_world`].
    pub lend: Option<&'a mut PlayerLend<'a>>,
    /// `Player.getDisplayName` by name and UUID: the name in its team's format.
    pub display_name: &'a dyn Fn(&str, u128) -> Component,
    /// `Entity.getTeam` by score holder (a player's name, another entity's UUID string): its
    /// scoreboard team.
    pub entity_team: &'a dyn Fn(&str) -> Option<crate::scoreboard::TeamFacts>,
    /// What the players' ticks ask of the blocks, worked out ahead by player row
    /// ([`PlayerAhead::work_out`]); empty: none.
    pub ahead: &'a [PlayerAhead],
}

pub(crate) mod lend {
    use crate::state::PlayerData;

    /// What holds a player's place while its tick has its entity store and data out
    /// ([`PlayerLend`]); kept from tick to tick.
    #[derive(Debug)]
    pub struct LendSpares {
        pub(crate) player: Box<PlayerData>,
        pub(crate) store: Box<hybrid_world::entity::EntityStore>,
    }

    /// A world whose players tick one at a time with their entity and data borrowed
    /// ([`with_player`]). While a plugin listens to the damage, resurrect, death, drops, regain
    /// health, exhaustion or level change events,
    /// the ticking player's entity store and data are out of the entities during its tick and go
    /// back in while such an event fires, so the plugins see the whole world (the victim's
    /// vehicle, passengers and position, the killer). Without such a plugin nothing moves.
    #[derive(Debug)]
    pub struct PlayerLend<'a> {
        /// The level of the entities (blocks); `None`: plugins read only the entities.
        pub(crate) level: Option<&'a crate::state::Level>,
        pub(crate) entities: &'a mut crate::state::Entities,
        /// The places of the store and data that are out; `None` when nothing is lent.
        pub(crate) spares: &'a mut Option<LendSpares>,
        /// The place of the player whose store and data are out.
        pub(crate) out: Option<u32>,
    }
}

/// A player using an item on a mob (`mobInteract`).
pub struct Interact<'a, 'e> {
    pub level: &'a Level,
    pub ents: &'a mut Entities,
    pub env: &'a mut Env<'e>,
    pub cx: &'a mut MobContext,
    pub player: EntityId,
    pub target: EntityId,
    pub hand: Hand,
    pub sneaking: bool,
    /// The held stack (a copy; change the player's inventory through the helpers in
    /// `animal.rs`).
    pub stack: &'a ItemStack,
}

/// The most entries a reused list keeps its capacity for ([`MobContext::clear`]): a larger one
/// (a command over many entities) is given back to the allocator.
pub(crate) const KEPT_CAPACITY: usize = 64;

/// Empties `v`, keeping its capacity unless it is beyond [`KEPT_CAPACITY`].
fn emptied<T>(v: &mut Vec<T>) {
    v.clear();
    if v.capacity() > KEPT_CAPACITY {
        *v = Vec::new();
    }
}

/// [`emptied`] for a map.
fn emptied_map<K: Eq + std::hash::Hash, V>(m: &mut hybrid_base::hash::FxHashMap<K, V>) {
    m.clear();
    if m.capacity() > KEPT_CAPACITY {
        m.shrink_to(KEPT_CAPACITY);
    }
}

/// The mob state of a world besides the entities: search buffers, queued world changes and
/// this tick's environment.
#[derive(Debug, Default)]
pub struct MobContext {
    /// The places of a hurt player's entity store and data while its hurt lends the world
    /// to the plugins' events ([`crate::survival::player::lend_player`]), kept between hurts.
    pub lend_spares: Option<lend::LendSpares>,
    /// This tick's team collision rules (`pushEntities`); `None` while no team has one.
    pub team_push: Option<crate::scoreboard::TeamPush>,
    pub finder: path::PathFinder,
    /// The path searches queued for the parallel path phase.
    pub paths: nav::PathQueue,
    pub boxes: Vec<Aabb>,
    /// The shapes of `Entity.collide`, reused between moves.
    pub colliders: Vec<crate::state::motion::Collider>,
    /// `movementThisTick` of the mob that ticks: the moves of `Entity.move`, for the blocks
    /// on their way (`applyEffectsFromBlocks`).
    pub movements: Vec<crate::state::motion::Movement>,
    pub actions: Vec<WorldAction>,
    /// Mobs whose first `aiStep` created their movement speed instance: the tracking sends it.
    pub speed_instances: Vec<EntityId>,
    pub env: Environment,
    pub settings: MobSettings,
    /// Path nodes left this tick (`u64::MAX` = unlimited).
    pub path_budget: u64,
    pub ids: Vec<EntityId>,
    /// The world has at least one player.
    pub has_players: bool,
    /// Entities to remove after the tick (`discard` of other entities).
    pub discarded: Vec<EntityId>,
    /// Why entities of `discarded` go, where it is not `DISCARD` (`remove_cause`, as plugins
    /// see it).
    pub discard_causes: hybrid_base::hash::FxHashMap<EntityId, u32>,
    /// The vehicles of `discarded` that go by `kill`: `entity_die` follows their removal.
    pub killed: Vec<EntityId>,
    /// The boss bars of entities (the wither's), by entity; see
    /// [`boss::wither::sweep_boss_bars`].
    pub boss_bars: hybrid_base::hash::FxHashMap<EntityId, crate::boss_bar::BossBar>,
    /// The End fight as the dragon and the crystals see it; `None` outside the End.
    pub dragon_fight: Option<boss::dragon::FightView>,
    /// What the dragon and the crystals report to the fight, handled after each tick.
    pub dragon_events: Vec<boss::dragon::DragonEvent>,
    /// Menus players opened at entities (chest boats, container minecarts), opened once the
    /// entities are back in the level.
    pub menus: Vec<crate::state::menu::container::MenuRequest>,
    /// End gateways that took an entity this tick: they start their cooldown after the
    /// entities' tick ([`crate::block::portal::trigger_gateway_cooldown`]).
    pub gateways: Vec<BlockPos>,
    /// What the entities' tick asks of the world: chunk tickets, gateway exits to load, ender
    /// pearl owners to bring over.
    pub travel: Vec<crate::state::portal::TravelRequest>,
    /// The ticking mob skips its goal and target selectors and its brain this tick (dynamic
    /// activation, [`activation::Decision::Throttled`]).
    pub ai_throttled: bool,
    /// The range of `Sensor`'s targeting conditions: static in Vanilla, set to the follow
    /// range of the last mob whose sensor ticked (`updateTargetingConditionRanges`), so a
    /// brain tests visibility with that mob's range until its own sensors tick. Kept per
    /// world: Vanilla also carries it from one dimension's tick into the next. `None` = 16.
    pub sensor_range: Option<f64>,
}

impl MobContext {
    /// Back to [`MobContext::default`] in place, keeping the capacity of small lists and the
    /// spare places of a player's hurt (an [`EntitySession`](crate::state::level::EntitySession)
    /// between uses).
    pub fn clear(&mut self) {
        // Every field by name: a new one must say how it is cleared.
        let MobContext {
            lend_spares: _,
            team_push,
            finder,
            paths,
            boxes,
            colliders,
            movements,
            actions,
            speed_instances,
            env,
            settings,
            path_budget,
            ids,
            has_players,
            discarded,
            discard_causes,
            killed,
            boss_bars,
            dragon_fight,
            dragon_events,
            menus,
            gateways,
            travel,
            ai_throttled,
            sensor_range,
        } = self;
        *team_push = None;
        finder.reset();
        paths.reset();
        emptied(boxes);
        emptied(colliders);
        emptied(movements);
        emptied(actions);
        emptied(speed_instances);
        *env = Environment::default();
        *settings = MobSettings::default();
        *path_budget = 0;
        emptied(ids);
        *has_players = false;
        emptied(discarded);
        emptied(killed);
        emptied_map(discard_causes);
        emptied_map(boss_bars);
        *dragon_fight = None;
        emptied(dragon_events);
        emptied(menus);
        emptied(gateways);
        emptied(travel);
        *ai_throttled = false;
        *sensor_range = None;
    }
}

impl crate::state::level::EntitySession {
    /// Back to a fresh session, keeping the capacity of small lists.
    pub(crate) fn reset(&mut self) {
        emptied(&mut self.out);
        self.cx.clear();
    }
}

/// What one special entity tick works on (like [`crate::mob::Tick`]).
pub struct SpecialTick<'a, 'e> {
    pub level: &'a Level,
    pub ents: &'a mut Entities,
    pub env: &'a mut Env<'e>,
    pub cx: &'a mut MobContext,
    pub id: EntityId,
}

/// What one projectile tick works on.
pub struct MissileTick<'a, 'e> {
    pub level: &'a Level,
    pub ents: &'a mut Entities,
    pub env: &'a mut Env<'e>,
    pub cx: &'a mut MobContext,
    pub id: EntityId,
}

/// A player as the target of its effects.
pub struct PlayerHost<'a, 'b, 'c> {
    pub entity: &'a mut EntityMut<'b>,
    pub player: &'a mut PlayerData,
    pub env: &'a mut Env<'c>,
    /// The players among the entities that may cause the damage, with their UUIDs and whether
    /// they are in creative mode, for the pvp rule of player-caused damage and
    /// `isCreativePlayer`; empty where effects hurt without a causing entity (ticking effects).
    pub players: &'a [(EntityId, u128, bool)],
    /// Names and positions for death messages and knockback, resolved before borrowing the player.
    pub names: &'a [(EntityId, AttackerName, Vec3)],
    /// The entities that may cause the damage, for the player's enchantments.
    pub attackers: Option<&'a crate::state::damage::Attackers>,
}

/// The entities of an enchantment context, for the parts of `entity_properties` its facts do
/// not answer: the complete predicate, tested where the loot conditions test it.
#[derive(Clone, Copy, Debug)]
pub struct EnchantWorld<'a> {
    pub level: Option<&'a crate::state::Level>,
    /// The level's entities (they may be taken out of it), with every entity of the context.
    pub ents: &'a crate::state::Entities,
}

impl<'a> EnchantWorld<'a> {
    pub fn new(
        level: Option<&'a crate::state::Level>,
        ents: &'a crate::state::Entities,
    ) -> EnchantWorld<'a> {
        EnchantWorld { level, ents }
    }
}
