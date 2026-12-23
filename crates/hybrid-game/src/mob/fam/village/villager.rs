//! Villagers (`Villager`): professions and levels, gossip and reputation, food and
//! breeding, sleeping, golem summoning and the brain set up of [`super::ai`].

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{Game, RidingActions};
use hybrid_data::names;

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_data::block::property::OCCUPIED;
use hybrid_data::item::ids as items;
use hybrid_nbt::Compound;
use hybrid_world::entity::{EntityFlags, EntityId, Pose};

use super::super::{FamilyHooks, Hurt, Interact, SpawnContext, SpawnReason};
use super::gossip::{GossipType, Gossips};
use super::{ai, merchant, state, state_mut};
use crate::effect::{EffectInstance, MobEffect};
use crate::item::ItemStack;
use crate::mob::brain::{self, Activity, Brain, MemValue, MemoryType as M, brain_ref};
use crate::mob::path::{MalusTable, PathType};
use crate::mob::{Kind, MobData, Tick, WorldAction};
use crate::poi::PoiType;

mod hooks;

/// The family's hooks for villagers.
#[derive(Debug)]
pub struct Hooks;

// --- Professions and types -------------------------------------------------------------

/// `VillagerProfession` registry ids (registration order).
#[allow(
    dead_code,
    reason = "the complete id table of the registry, also ids no code names yet"
)]
pub mod profession {
    pub const NONE: u16 = 0;
    pub const ARMORER: u16 = 1;
    pub const FARMER: u16 = 5;
    pub const NITWIT: u16 = 11;
    pub const WEAPONSMITH: u16 = 14;
}

/// The profession name without namespace (`farmer`).
pub fn profession_name(p: u16) -> &'static str {
    let n = hybrid_data::registry::VILLAGER_PROFESSION
        .name(p)
        .unwrap_or(names::villager_profession::NONE);
    n.strip_prefix("minecraft:").unwrap_or(n)
}

/// `Villager.getTypeName`: the profession's name (`entity.<namespace>.villager.<path>`).
pub fn type_name_key(m: &MobData) -> Option<String> {
    if m.kind != Kind::Villager {
        return None;
    }
    let n = hybrid_data::registry::VILLAGER_PROFESSION
        .name(state(m).villager.profession)
        .unwrap_or(names::villager_profession::NONE);
    let (namespace, path) = n.split_once(':').unwrap_or(("minecraft", n));
    Some(format!("entity.{namespace}.villager.{path}"))
}

/// The job site of a working profession.
fn job_poi(p: u16) -> Option<PoiType> {
    match p {
        profession::NONE | profession::NITWIT => None,
        _ => PoiType::by_name(profession_name(p)),
    }
}

/// `VillagerProfession.heldJobSite().test(type)`.
pub fn held_job_site(p: u16, ty: PoiType) -> bool {
    job_poi(p) == Some(ty)
}

/// `VillagerProfession.acquirableJobSite().test(type)`: the unemployed take any job site.
pub fn acquirable_job_site(p: u16, ty: PoiType) -> bool {
    match p {
        profession::NONE => ty.is_job_site(),
        _ => held_job_site(p, ty),
    }
}

/// The first profession (registry order) whose job site is `ty`.
pub fn profession_of_job_site(ty: PoiType) -> Option<u16> {
    let n = u16::try_from(hybrid_data::registry::VILLAGER_PROFESSION.len()).unwrap_or(0);
    (0..n).find(|&p| held_job_site(p, ty))
}

/// `requestedItems`: farmers want wheat, seeds and bone meal.
pub fn requested_items(p: u16) -> &'static [u16] {
    const FARMER: &[u16] = &[
        items::WHEAT.0,
        items::WHEAT_SEEDS.0,
        items::BEETROOT_SEEDS.0,
        items::BONE_MEAL.0,
    ];
    if p == profession::FARMER { FARMER } else { &[] }
}

/// Whether the profession has a `secondaryPoi` (only farmers: farmland).
pub fn has_secondary_poi(p: u16) -> bool {
    p == profession::FARMER
}

/// `secondaryPoi`: farmers work farmland.
pub fn secondary_poi(p: u16, state: BlockState) -> bool {
    has_secondary_poi(p) && state.block() == hybrid_data::block::ids::FARMLAND
}

/// `workSound`.
pub fn work_sound(p: u16) -> Option<&'static str> {
    Some(match profession_name(p) {
        "armorer" => names::sound_event::ENTITY_VILLAGER_WORK_ARMORER,
        "butcher" => names::sound_event::ENTITY_VILLAGER_WORK_BUTCHER,
        "cartographer" => names::sound_event::ENTITY_VILLAGER_WORK_CARTOGRAPHER,
        "cleric" => names::sound_event::ENTITY_VILLAGER_WORK_CLERIC,
        "farmer" => names::sound_event::ENTITY_VILLAGER_WORK_FARMER,
        "fisherman" => names::sound_event::ENTITY_VILLAGER_WORK_FISHERMAN,
        "fletcher" => names::sound_event::ENTITY_VILLAGER_WORK_FLETCHER,
        "leatherworker" => names::sound_event::ENTITY_VILLAGER_WORK_LEATHERWORKER,
        "librarian" => names::sound_event::ENTITY_VILLAGER_WORK_LIBRARIAN,
        "mason" => names::sound_event::ENTITY_VILLAGER_WORK_MASON,
        "shepherd" => names::sound_event::ENTITY_VILLAGER_WORK_SHEPHERD,
        "toolsmith" => names::sound_event::ENTITY_VILLAGER_WORK_TOOLSMITH,
        "weaponsmith" => names::sound_event::ENTITY_VILLAGER_WORK_WEAPONSMITH,
        _ => return None,
    })
}

fn type_id(name: &str) -> u16 {
    hybrid_data::registry::VILLAGER_TYPE.id(name).unwrap_or(2)
}

/// The plains villager type id (`VillagerData.DEFAULT_TYPE`).
pub fn plains() -> u16 {
    type_id(names::worldgen::biome::PLAINS)
}

/// The biome name at `pos` (`level.getBiome(pos)`).
pub fn biome_at(level: &crate::state::Level, pos: BlockPos) -> String {
    level.climate().map_or_else(
        || names::worldgen::biome::PLAINS.to_owned(),
        |c| c.biomes.get(level.biome(pos)).name.clone(),
    )
}

pub use crate::state::mob::fam::village::villager::{Lobotomy, Retry, Villager};

impl Retry {
    pub fn new(random: &mut impl RandomSource, at: i64) -> Retry {
        let mut r = Retry {
            previous: 0,
            next: 0,
            delay: 0,
        };
        r.mark(random, at);
        r
    }

    /// `markAttempt`.
    pub fn mark(&mut self, random: &mut impl RandomSource, at: i64) {
        self.previous = at;
        let suggested = self.delay + random.next_int_bounded(40) + 40;
        self.delay = suggested.min(400);
        self.next = at + i64::from(self.delay);
    }
}

impl Default for Villager {
    fn default() -> Self {
        Villager {
            villager_type: plains(),
            profession: profession::NONE,
            level: 1,
            data_finalized: false,
            food_level: 0,
            gossips: Gossips::default(),
            last_gossip_time: 0,
            last_gossip_decay: 0,
            sleeping_pos: None,
            brain_baby: false,
            acquire_cache: Default::default(),
            bed_cache: Vec::new(),
            bed_tried: 0,
            bed_last_update: 0,
            home_cache: Vec::new(),
            home_last_update: 0,
            farmland: Vec::new(),
            shown_player_stack: None,
            display_items: Vec::new(),
            willing_trades: Vec::new(),
            ticks_hidden: 0,
            kicked_out: false,
            lobotomy: Lobotomy::default(),
        }
    }
}

/// The villager state of a mob.
pub fn vs(m: &MobData) -> &Villager {
    &state(m).villager
}

/// The villager state of a mob, mutably.
pub fn vs_mut(m: &mut MobData) -> &mut Villager {
    &mut state_mut(m).villager
}

/// Villagers have no goals.
#[derive(Clone, Copy, Debug)]
pub enum NoGoal {}

/// `setPathfindingMalus` of `AbstractVillager`.
const MALUS: &MalusTable = &[(PathType::FireInNeighbor, 16.0), (PathType::Fire, -1.0)];

// --- Inventory (`SimpleContainer`) --------------------------------------------------------

fn same(a: &ItemStack, b: &ItemStack) -> bool {
    a.same_item_same_components(b)
}

/// `SimpleContainer.canAddItem`.
pub fn can_add_item(inv: &[ItemStack; 8], stack: &ItemStack) -> bool {
    inv.iter()
        .any(|s| s.is_empty() || (same(s, stack) && s.count < crate::item::max_stack_size(s)))
}

/// `SimpleContainer.addItem`: fills stacks of the same item, then empty slots; returns
/// what did not fit.
pub fn add_item(inv: &mut [ItemStack; 8], stack: &ItemStack) -> ItemStack {
    let mut rest = stack.clone();
    if rest.is_empty() {
        return rest;
    }
    for s in inv.iter_mut() {
        if !s.is_empty() && same(s, &rest) {
            let max = crate::item::max_stack_size(s);
            let moved = rest.count.min(max - s.count).max(0);
            if moved > 0 {
                s.grow(moved);
                rest.shrink(moved);
                if rest.is_empty() {
                    return rest;
                }
            }
        }
    }
    for s in inv.iter_mut() {
        if s.is_empty() {
            *s = rest;
            return ItemStack::EMPTY;
        }
    }
    rest
}

/// `SimpleContainer.countItem`.
pub fn count_item(inv: &[ItemStack; 8], item: u16) -> i32 {
    inv.iter()
        .filter(|s| s.item == item && !s.is_empty())
        .map(|s| s.count)
        .sum()
}

/// `SimpleContainer.removeItemType(item, count)`.
pub fn remove_item_type(inv: &mut [ItemStack; 8], item: u16, count: i32) -> i32 {
    let mut left = count;
    for s in inv.iter_mut().rev() {
        if s.is_empty() || s.item != item {
            continue;
        }
        let take = left.min(s.count);
        s.shrink(take);
        left -= take;
        if s.is_empty() {
            *s = ItemStack::EMPTY;
        }
        if left == 0 {
            break;
        }
    }
    count - left
}

/// `VILLAGER_FOOD` nutrition of a stack: its own (patched or removed) component, else the
/// item's default.
pub fn stack_villager_food(stack: &ItemStack) -> Option<i32> {
    use hybrid_protocol::components::ids::VILLAGER_FOOD;
    if stack.is_empty() {
        return None;
    }
    if let Some(p) = stack.patch() {
        if let Some(v) = p.get(VILLAGER_FOOD) {
            return hybrid_protocol::codec::Reader::new(v).varint().ok();
        }
        if p.is_removed(VILLAGER_FOOD) {
            return None;
        }
    }
    villager_food(stack.item)
}

/// `VILLAGER_FOOD` nutrition of an item (bread 4, potato, carrot and beetroot 1).
pub fn villager_food(item: u16) -> Option<i32> {
    match item {
        i if i == items::BREAD.0 => Some(4),
        i if i == items::POTATO.0 || i == items::CARROT.0 || i == items::BEETROOT.0 => Some(1),
        _ => None,
    }
}

fn item_in_tag(
    data: Option<&hybrid_gamedata::GameData>,
    item: u16,
    tag: hybrid_data::tags::ItemTag,
) -> bool {
    data.is_some_and(|d| d.tags.item(item, tag))
}

/// `countFoodPointsInInventory`.
pub fn food_points(m: &MobData) -> i32 {
    state(m)
        .merchant
        .inventory
        .iter()
        .filter_map(|s| stack_villager_food(s).map(|n| n * s.count))
        .sum()
}

/// `hasExcessFood`.
pub fn has_excess_food(m: &MobData) -> bool {
    food_points(m) >= 24
}

/// `wantsMoreFood`.
pub fn wants_more_food(m: &MobData) -> bool {
    food_points(m) < 12
}

/// `hasFarmSeeds`.
pub fn has_farm_seeds(data: Option<&hybrid_gamedata::GameData>, m: &MobData) -> bool {
    state(m).merchant.inventory.iter().any(|s| {
        !s.is_empty()
            && item_in_tag(
                data,
                s.item,
                hybrid_data::tags::item::VILLAGER_PLANTABLE_SEEDS,
            )
    })
}

/// `canBreed`: enough food, awake and an adult without breeding cooldown.
pub fn can_breed(m: &MobData) -> bool {
    vs(m).food_level + food_points(m) >= 12 && vs(m).sleeping_pos.is_none() && m.age == 0
}

/// `eatAndDigestFood`: eat until full (12), then digest 12.
pub fn eat_and_digest(m: &mut MobData) {
    let s = state_mut(m);
    if s.villager.food_level < 12 {
        'slots: for slot in 0..8 {
            let stack = &s.merchant.inventory[slot];
            let Some(n) = stack_villager_food(stack) else {
                continue;
            };
            let count = stack.count;
            let mut to_remove = 0;
            for _ in 0..count {
                s.villager.food_level += n;
                to_remove += 1;
                if s.villager.food_level >= 12 {
                    s.merchant.inventory[slot].shrink(to_remove);
                    break 'slots;
                }
            }
            s.merchant.inventory[slot].shrink(to_remove);
        }
    }
    s.villager.food_level -= 12;
}

/// `wantsToPickUp`.
pub fn wants_to_pick_up(
    data: Option<&hybrid_gamedata::GameData>,
    m: &MobData,
    stack: &ItemStack,
) -> bool {
    let item = stack.item;
    (item_in_tag(data, item, hybrid_data::tags::item::VILLAGER_PICKS_UP)
        || stack_villager_food(stack).is_some()
        || requested_items(vs(m).profession).contains(&item))
        && can_add_item(&state(m).merchant.inventory, stack)
}

/// `InventoryCarrier.pickUpItem`.
fn pick_up(t: &mut Tick<'_, '_>, item: EntityId) -> bool {
    let Some(stack) = t.ents.item(item).map(|d| d.stack.clone()) else {
        return false;
    };
    if !wants_to_pick_up(t.level.game_data(), t.mob_ref(), &stack) {
        return false;
    }
    let rest = add_item(&mut state_mut(t.mob()).merchant.inventory, &stack);
    crate::mob::equipment::take(t, item, stack.count - rest.count);
    true
}

// --- Brain --------------------------------------------------------------------------------

/// Builds the brain for the profession and age (`BRAIN_PROVIDER.makeBrain(body, packed)` and
/// `registerBrainGoals`), keeping the serializable memories of the old one (`pack`).
pub fn rebuild_brain(m: &mut MobData, time: Option<(i64, i64)>) {
    let mut packed = Compound::new();
    if let Some(b) = m.brain.as_deref() {
        brain::save(b, &mut packed);
    }
    let baby = m.baby;
    let profession = vs(m).profession;
    let mut b = Brain::new(ai::brain_spec(profession, baby), &mut m.random);
    brain::load(&mut b, &packed);
    b.schedule = Some(if baby {
        brain::Schedule::baby_villager()
    } else {
        brain::Schedule::villager()
    });
    if let Some((game_time, day_time)) = time {
        b.update_activity_from_schedule(game_time, day_time);
    }
    m.brain = Some(Box::new(b));
    vs_mut(m).brain_baby = baby;
}

/// `refreshBrain(level)`: stops every behaviour, then builds the brain again.
pub fn refresh_brain(t: &mut Tick<'_, '_>) {
    brain::stop_all(t);
    if !t.exists() {
        return;
    }
    let time = (t.game_time(), t.cx.env.day_time);
    rebuild_brain(t.mob(), Some(time));
}

/// `Brain.updateActivityFromSchedule` with the world's day.
pub fn update_activity_from_schedule(t: &mut Tick<'_, '_>) {
    let (game, day) = (t.game_time(), t.cx.env.day_time);
    brain::brain(t).update_activity_from_schedule(game, day);
}

/// `setVillagerData` with a profession change: the offers start over.
pub fn set_profession(m: &mut MobData, p: u16) {
    let s = state_mut(m);
    if s.villager.profession != p {
        *s.merchant.offers = None;
    }
    s.villager.profession = p;
}

// --- Sounds, events -----------------------------------------------------------------------

/// `level.broadcastEntityEvent(entity, event)`.
pub fn entity_event(t: &mut Tick<'_, '_>, id: EntityId, event: i8) {
    crate::mob::living::entity_event(t, id, event);
}

/// `makeSound(sound)`.
pub fn make_sound(t: &mut Tick<'_, '_>, sound: &str) {
    let id = t.id;
    crate::mob::combat::mob_sound(t.ents, t.env, id, sound);
}

// --- Lobotomy (`performance.mobs.villager-lobotomy`) ---------------------------------------

/// Whether the villager skips its brain this tick: it was trapped at the last check. Only
/// villagers with a job site are trapped (a new one still takes the workstation next to it);
/// a hurt or sleeping villager, one in a raid or with a panicking brain thinks.
fn lobotomized(t: &mut Tick<'_, '_>) -> bool {
    let Some(interval) = t.cx.settings.villager_lobotomy else {
        return false;
    };
    let now = t.game_time();
    let m = t.mob_ref();
    let awake = m.hurt_time > 0
        || is_sleeping(m)
        || m.brain.as_ref().is_some_and(|b| {
            b.is_active(Activity::Panic)
                || b.is_active(Activity::Raid)
                || b.is_active(Activity::PreRaid)
                || b.is_active(Activity::Hide)
        });
    if awake {
        let l = &mut vs_mut(t.mob()).lobotomy;
        l.trapped = false;
        l.next_check = now + i64::from(interval);
        return false;
    }
    if now >= vs(t.mob_ref()).lobotomy.next_check {
        let pos = t.block_pos();
        let raid = t
            .ents
            .raids
            .raid_at(pos)
            .is_some_and(|r| r.is_active() && !r.is_over());
        let trapped = !raid && brain_ref(t).has(M::JobSite) && is_trapped(t);
        let l = &mut vs_mut(t.mob()).lobotomy;
        l.trapped = trapped;
        l.next_check = now + i64::from(interval);
    }
    vs(t.mob_ref()).lobotomy.trapped
}

/// Whether the villager cannot walk away: it rides, or its box moved one block to any side
/// (also one block up, a jump) collides with blocks.
fn is_trapped(t: &mut Tick<'_, '_>) -> bool {
    if t.ents.vehicle_of(t.id).is_some() {
        return true;
    }
    let body = t.aabb();
    let view = t.level.view();
    for (dx, dz) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        for dy in [0.0, 1.0] {
            if crate::mob::physics::no_collision(&view, &body.offset(dx, dy, dz), &mut t.cx.boxes) {
                return false;
            }
        }
    }
    true
}

/// What a trapped villager keeps of `WorkAtPoi`: during its work time, every 300 ticks at an
/// adjacent job site, the work sound and a restock when one is due.
fn work_while_trapped(t: &mut Tick<'_, '_>) {
    let now = t.game_time();
    if now - vs(t.mob_ref()).lobotomy.last_work < 300 {
        return;
    }
    let day_time = t.cx.env.day_time;
    let working = brain_ref(t)
        .schedule
        .as_ref()
        .is_some_and(|s| s.activity_at(day_time) == Activity::Work);
    if !working || !ai::near_job_site(t) {
        return;
    }
    vs_mut(t.mob()).lobotomy.last_work = now;
    brain::brain(t).set(M::LastWorkedAtPoi, MemValue::Long(now));
    play_work_sound(t);
    if merchant::should_restock(t) {
        merchant::restock(t);
    }
}

/// `playWorkSound`.
pub fn play_work_sound(t: &mut Tick<'_, '_>) {
    if let Some(s) = work_sound(vs(t.mob_ref()).profession) {
        make_sound(t, s);
    }
}

// --- Reputation ---------------------------------------------------------------------------

/// `ReputationEventType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReputationEvent {
    ZombieVillagerCured,
    #[allow(dead_code, reason = "Vanilla's event; golem kills are not tracked yet")]
    GolemKilled,
    VillagerHurt,
    VillagerKilled,
    Trade,
}

/// `Villager.onReputationEventFrom(type, source)`.
pub fn on_reputation_event(m: &mut MobData, ev: ReputationEvent, source: u128) {
    if m.kind != Kind::Villager {
        return;
    }
    let g = &mut vs_mut(m).gossips;
    match ev {
        ReputationEvent::ZombieVillagerCured => {
            g.add(source, GossipType::MajorPositive, 20);
            g.add(source, GossipType::MinorPositive, 25);
        }
        ReputationEvent::Trade => g.add(source, GossipType::Trading, 2),
        ReputationEvent::VillagerHurt => g.add(source, GossipType::MinorNegative, 25),
        ReputationEvent::VillagerKilled => g.add(source, GossipType::MajorNegative, 25),
        ReputationEvent::GolemKilled => {}
    }
}

/// `ServerLevel.onReputationEvent(type, source, target)` for a target entity.
pub fn reputation_event(
    ents: &mut crate::state::Entities,
    ev: ReputationEvent,
    source: EntityId,
    target: EntityId,
) {
    let Some(uuid) = ents.store.get(source).map(|e| e.uuid()) else {
        return;
    };
    let Some(m) = ents.mob_mut(target) else {
        return;
    };
    if m.kind != Kind::Villager {
        return;
    }
    on_reputation_event(m, ev, uuid);
    merchant::refresh_prices(ents, target, Some(uuid));
}

/// `Villager.getPlayerReputation`: the gossip about a player (`GossipContainer.getReputation`
/// over every type).
pub fn player_reputation(m: &MobData, player: u128) -> i32 {
    vs(m).gossips.reputation(player, |_| true)
}

/// `Villager.gossip(level, target, timestamp)`.
pub fn gossip(t: &mut Tick<'_, '_>, target: EntityId, now: i64) {
    let ok = |last: i64| now < last || now >= last + 1200;
    let mine = vs(t.mob_ref()).last_gossip_time;
    let Some(theirs) = t.ents.mob(target).map(|m| vs(m).last_gossip_time) else {
        return;
    };
    if !(ok(mine) && ok(theirs)) {
        return;
    }
    let Some(source) = t.ents.mob(target).map(|m| vs(m).gossips.clone()) else {
        return;
    };
    let m = t.mob();
    let mut random = std::mem::replace(&mut m.random, LegacyRandom::new(0));
    let new_gossip = vs_mut(m).gossips.transfer_from(&source, &mut random, 10);
    m.random = random;
    vs_mut(m).last_gossip_time = now;
    if let Some(o) = t.ents.mob_mut(target) {
        vs_mut(o).last_gossip_time = now;
    }
    spawn_golem_if_needed(t, now, 5);
    if new_gossip > 0 && t.exists() {
        let me = t.id;
        merchant::refresh_prices(t.ents, me, None);
    }
}

/// `maybeDecayGossip`.
fn maybe_decay_gossip(t: &mut Tick<'_, '_>) {
    let now = t.game_time();
    let v = vs_mut(t.mob());
    if v.last_gossip_decay == 0 {
        v.last_gossip_decay = now;
    } else if now >= v.last_gossip_decay + 24000 {
        v.gossips.decay();
        v.last_gossip_decay = now;
    }
}

// --- Golems -------------------------------------------------------------------------------

/// `golemSpawnConditionsMet` and no golem seen recently (`wantsToSpawnGolem`).
fn wants_to_spawn_golem(m: &MobData, game_time: i64) -> bool {
    let Some(b) = m.brain.as_deref() else {
        return false;
    };
    let slept = b.long(M::LastSlept).is_some_and(|s| game_time - s < 24000);
    slept && !b.has(M::GolemDetectedRecently)
}

/// `GolemSensor.golemDetected`.
pub fn golem_detected(m: &mut MobData) {
    if let Some(b) = m.brain.as_deref_mut() {
        b.set_with_expiry(M::GolemDetectedRecently, MemValue::Bool(true), 599);
    }
}

/// `spawnGolemIfNeeded(level, timestamp, villagersNeededToAgree)`.
pub fn spawn_golem_if_needed(t: &mut Tick<'_, '_>, _now: i64, needed: usize) {
    let game_time = t.game_time();
    if !wants_to_spawn_golem(t.mob_ref(), game_time) {
        return;
    }
    let area = t.aabb().inflate(10.0, 10.0, 10.0);
    let mut nearby = Vec::new();
    let ents = &*t.ents;
    ents.store.for_each_in(&area, false, |id| {
        if ents.mob(id).is_some_and(|m| m.kind == Kind::Villager) {
            nearby.push(id);
        }
    });
    let agreeing = nearby
        .iter()
        .filter(|&&id| {
            t.ents
                .mob(id)
                .is_some_and(|m| wants_to_spawn_golem(m, game_time))
        })
        .take(5)
        .count();
    if agreeing < needed {
        return;
    }
    if try_spawn_golem(t) {
        for id in nearby {
            if let Some(m) = t.ents.mob_mut(id) {
                golem_detected(m);
            }
        }
    }
}

/// `SpawnUtil.Strategy.LEGACY_IRON_GOLEM`.
fn legacy_golem_can_spawn_on(state: BlockState, above: BlockState) -> bool {
    let name = state.block().name();
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    let excluded = matches!(
        name,
        "cobweb"
            | "cactus"
            | "glass_pane"
            | "conduit"
            | "ice"
            | "tnt"
            | "glowstone"
            | "beacon"
            | "sea_lantern"
            | "frosted_ice"
            | "tinted_glass"
            | "glass"
            | "brittle_ice"
    ) || name.ends_with("stained_glass_pane")
        || name.ends_with("stained_glass")
        || name.ends_with("leaves");
    if excluded {
        return false;
    }
    (above.is_air() || !above.fluid_state().is_empty())
        && (crate::mob::nav::is_solid(state) || name == "powder_snow")
}

/// `SpawnUtil.trySpawnMob(IRON_GOLEM, MOB_SUMMONED, level, pos, 10, 8, 6, LEGACY_IRON_GOLEM,
/// false)`.
fn try_spawn_golem(t: &mut Tick<'_, '_>) -> bool {
    let start = t.block_pos();
    for _ in 0..10 {
        let dx = t.env.random.next_int_between_inclusive(-8, 8);
        let dz = t.env.random.next_int_between_inclusive(-8, 8);
        let mut pos = start.offset(dx, 6, dz);
        if t.env.border.is_some_and(|b| !b.is_block_within_bounds(pos)) {
            continue;
        }
        let mut above = t.level.block(pos);
        let mut found = false;
        for _ in (-6..=6).rev() {
            pos = pos.offset(0, -1, 0);
            let current = t.level.block(pos);
            if legacy_golem_can_spawn_on(current, above) {
                pos = pos.offset(0, 1, 0);
                found = true;
                break;
            }
            above = current;
        }
        if !found {
            continue;
        }
        let mut mob = MobData::new(
            Kind::IronGolem,
            crate::seeds::new_entity_seed(&t.level.seeds),
        );
        // `EntityType.create`: `snapTo` with a random yaw before `finalizeSpawn`.
        let yaw = hybrid_base::math::wrap_degrees_f(t.env.random.next_float() * 360.0);
        mob.y_body_rot = yaw;
        let at = Vec3::new(
            f64::from(pos.x) + 0.5,
            f64::from(pos.y),
            f64::from(pos.z) + 0.5,
        );
        let env = t.cx.env;
        let difficulty = t.env.difficulty;
        let extra = crate::mob::spawn::finalize(
            t.level,
            None,
            &env,
            &mut mob,
            pos,
            difficulty,
            0,
            SpawnReason::MobSummoned,
            t.env.random,
        );
        let rules_ok = crate::mob::fam::check_spawn_rules(
            Kind::IronGolem,
            t.level,
            &env,
            pos,
            t.env.random,
            SpawnReason::MobSummoned,
        );
        if !rules_ok || !crate::mob::spawn::check_spawn_obstruction(t.level, &env, &mob, at) {
            // The rejected golem was created all the same: its entity id is taken.
            let _ = t.level.network_ids().next();
            continue;
        }
        let uuid = crate::seeds::new_uuid(&t.level.seeds);
        let y_rot = mob.y_body_rot;
        let id = crate::mob::spawn(
            t.ents,
            t.level.network_ids(),
            uuid,
            at,
            hybrid_world::entity::Rotation {
                y_rot,
                x_rot: 0.0,
                y_head_rot: y_rot,
            },
            mob,
        );
        if !t.spawned(id, crate::hooks::codes::spawn_reason::MOB_SUMMONED, 0) {
            return true;
        }
        crate::mob::fam::undead::spawn_extras(
            t.ents,
            t.level,
            id,
            at,
            extra,
            SpawnReason::MobSummoned,
        );
        if let Some(sound) = t
            .ents
            .mob_mut(id)
            .and_then(|m| crate::mob::kinds::ambient_sound(t.level.game_data(), m))
        {
            crate::mob::combat::mob_sound(t.ents, t.env, id, sound);
        }
        return true;
    }
    false
}

// --- Sleeping -----------------------------------------------------------------------------

/// `#villagers_can_sleep_on_bed`.
pub fn is_villager_bed(data: Option<&hybrid_gamedata::GameData>, state: BlockState) -> bool {
    crate::block::place::tags::VILLAGERS_CAN_SLEEP_ON_BED.has(data, state)
}

/// `LivingEntity.startSleeping(bedPos)`.
pub fn start_sleeping(t: &mut Tick<'_, '_>, bed: BlockPos) -> bool {
    let state = t.level.block(bed);
    if !is_villager_bed(t.level.game_data(), state) {
        return false;
    }
    let Some(h) = crate::block::bed::sleep_height(t.level, state, bed) else {
        return false;
    };
    if t.ents.vehicle_of(t.id).is_some() {
        let id = t.id;
        Game::stop_riding(t.ents, t.env, id);
    }
    let pos = Vec3::new(
        f64::from(bed.x) + 0.5,
        f64::from(bed.y) + h + 0.125,
        f64::from(bed.z) + 0.5,
    );
    if let Some(occupied) = state.with(OCCUPIED, true) {
        t.cx.actions.push(WorldAction::SetBlock(
            bed,
            occupied,
            crate::level::update::ALL,
        ));
    }
    vs_mut(t.mob()).sleeping_pos = Some(bed);
    let dims = crate::mob::kinds::mob_dimensions(t.mob_ref());
    let mut e = t.core_mut();
    e.set_pos(pos);
    e.set_pose(Pose::Sleeping);
    e.set_dims(dims);
    e.set_velocity(Vec3::ZERO);
    e.set_flags(EntityFlags::HAS_IMPULSE, true);
    e.mark_data_dirty();
    true
}

/// `LivingEntity.stopSleeping`.
pub fn stop_sleeping(t: &mut Tick<'_, '_>) {
    let Some(bed) = vs(t.mob_ref()).sleeping_pos else {
        return;
    };
    vs_mut(t.mob()).sleeping_pos = None;
    if t.level.is_loaded(bed) {
        let state = t.level.block(bed);
        if is_villager_bed(t.level.game_data(), state) {
            if let Some(free) = state.with(OCCUPIED, false) {
                t.cx.actions
                    .push(WorldAction::SetBlock(bed, free, crate::level::update::ALL));
            }
            let forward = state
                .get(hybrid_data::block::property::FACING)
                .unwrap_or(hybrid_base::Direction::North);
            let yaw = t.core().rot().y_rot;
            let dims = crate::mob::kinds::mob_dimensions(t.mob_ref());
            let stand =
                crate::block::bed::stand_up_position(t.level, bed, forward, yaw, dims, false)
                    .unwrap_or(Vec3::new(
                        f64::from(bed.x) + 0.5,
                        f64::from(bed.y) + 1.1,
                        f64::from(bed.z) + 0.5,
                    ));
            let look = Vec3::new(
                f64::from(bed.x) + 0.5 - stand.x,
                f64::from(bed.y) - stand.y,
                f64::from(bed.z) + 0.5 - stand.z,
            )
            .normalize();
            let yaw = hybrid_base::math::wrap_degrees_f(
                (crate::mob::atan2_deg(look.z, look.x) - 90.0) as f32,
            );
            let mut e = t.core_mut();
            e.set_pos(stand);
            let mut rot = e.as_ref().rot();
            rot.y_rot = yaw;
            rot.x_rot = 0.0;
            e.set_rot(rot);
        }
    }
    let dims = crate::mob::kinds::mob_dimensions(t.mob_ref());
    let mut e = t.core_mut();
    e.set_pose(Pose::Standing);
    e.set_dims(dims);
    e.mark_data_dirty();
    // `Villager.stopSleeping`.
    let now = t.game_time();
    brain::brain(t).set(M::LastWoken, MemValue::Long(now));
}

/// `isSleeping`.
pub fn is_sleeping(m: &MobData) -> bool {
    vs(m).sleeping_pos.is_some()
}

/// A villager asleep (`Villager` with `isSleeping`).
pub fn is_villager_sleeping(m: &MobData) -> bool {
    m.kind == Kind::Villager && is_sleeping(m)
}

/// `kickVillagerOutOfBed`: the villager wakes at its next tick.
pub fn kick_out(m: &mut MobData) {
    if m.kind == Kind::Villager {
        vs_mut(m).kicked_out = true;
    }
}

// --- POI ----------------------------------------------------------------------------------

/// `POI_MEMORIES` test of a memory and POI type.
fn poi_memory_matches(m: &MobData, memory: M, ty: PoiType) -> bool {
    match memory {
        M::Home => ty == PoiType::Home,
        M::JobSite => held_job_site(vs(m).profession, ty),
        M::PotentialJobSite => ty.is_job_site(),
        M::MeetingPoint => ty == PoiType::Meeting,
        _ => false,
    }
}

/// `releasePoi(memoryType)`: frees the ticket of the remembered POI.
pub fn release_poi(t: &mut Tick<'_, '_>, memory: M) {
    let Some(MemValue::GlobalPos(g)) = brain_ref(t).get(memory).cloned() else {
        return;
    };
    if *g.dimension != *t.env.dimension {
        return;
    }
    if let Some(ty) = t.ents.poi.get_type(g.pos)
        && poi_memory_matches(t.mob_ref(), memory, ty)
    {
        t.ents.poi.release(g.pos);
    }
}

/// `releaseAllPois`.
pub fn release_all_pois(t: &mut Tick<'_, '_>) {
    for m in [M::Home, M::JobSite, M::PotentialJobSite, M::MeetingPoint] {
        release_poi(t, m);
    }
}

// --- Hooks --------------------------------------------------------------------------------

/// `Villager.getBreedOffspring(level, this)` of a spawn egg used on `parent` at `pos`: the
/// biome's type, else the parent's.
pub fn egg_offspring(
    level: &crate::state::Level,
    parent: &mut MobData,
    pos: BlockPos,
    seed: i64,
) -> MobData {
    let roll = parent.random.next_double();
    let ty = if roll < 0.5 {
        type_id(crate::mob::fam::undead::zombies::villager_type_of_biome(
            &biome_at(level, pos),
        ))
    } else {
        vs(parent).villager_type
    };
    let mut child = MobData::new(Kind::Villager, seed);
    {
        let v = vs_mut(&mut child);
        v.villager_type = ty;
        v.profession = profession::NONE;
        v.data_finalized = true;
    }
    child.age = crate::mob::age_lock::baby_start_age(child.kind);
    child.baby = true;
    rebuild_brain(&mut child, None);
    child
}

/// `getBreedOffspring` and `VillagerMakeLove.breed`: a baby villager of the biome's or a
/// parent's type next to `source`; returns it.
pub fn breed(t: &mut Tick<'_, '_>, partner: EntityId) -> Option<EntityId> {
    let roll = t.mob().random.next_double();
    let ty = if roll < 0.5 {
        type_id(crate::mob::fam::undead::zombies::villager_type_of_biome(
            &biome_at(t.level, t.block_pos()),
        ))
    } else if roll < 0.75 {
        vs(t.mob_ref()).villager_type
    } else {
        t.ents.mob(partner).map(|m| vs(m).villager_type)?
    };
    let mut child = MobData::new(
        Kind::Villager,
        crate::seeds::new_entity_seed(&t.level.seeds),
    );
    {
        let v = vs_mut(&mut child);
        v.villager_type = ty;
        v.profession = profession::NONE;
        v.data_finalized = true;
    }
    t.mob().age = 6000;
    if let Some(p) = t.ents.mob_mut(partner) {
        p.age = 6000;
    }
    child.age = crate::mob::age_lock::baby_start_age(child.kind);
    child.baby = true;
    rebuild_brain(&mut child, Some((t.game_time(), t.cx.env.day_time)));
    let pos = t.pos();
    let uuid = crate::seeds::new_uuid(&t.level.seeds);
    if let Some(hooks) = t.ents.hooks_for(crate::hooks::EventKind::EntityBreed)
        && crate::mob::animal::breed_event(
            &*hooks,
            t.ents,
            (uuid, Kind::Villager),
            t.id,
            partner,
            0,
            0,
        )
        .is_none()
    {
        return None;
    }
    let id = crate::mob::spawn(
        t.ents,
        t.level.network_ids(),
        uuid,
        pos,
        hybrid_world::entity::Rotation::default(),
        child,
    );
    let parent = t.ents.store.get(t.id).map_or(0, |e| e.uuid());
    if !t.spawned(id, crate::hooks::codes::spawn_reason::BREEDING, parent) {
        return None;
    }
    entity_event(t, id, 12);
    Some(id)
}

/// `BehaviorUtils.throwItem(villager, stack, target)`.
pub fn throw_item(t: &mut Tick<'_, '_>, stack: ItemStack, target: Vec3) {
    if stack.is_empty() {
        return;
    }
    crate::mob::brain::behavior::swing(t, false);
    let p = t.pos();
    let start = Vec3::new(p.x, t.eye_y() - f64::from(0.3_f32), p.z);
    let aim = Vec3::new(target.x, target.y + 1.0, target.z);
    let d = Vec3::new(aim.x - p.x, aim.y - p.y, aim.z - p.z).normalize();
    let v = f64::from(0.3_f32);
    let velocity = Vec3::new(d.x * v, d.y * v, d.z * v);
    let (uuid, y_rot, _, item_random) = crate::seeds::new_item_entity(&t.level.seeds);
    let dropper = Some((t.core().uuid(), t.core().kind()));
    t.env.out.push(crate::output::Effect::DropItem {
        dropper,
        random: item_random,
        uuid,
        pos: start,
        velocity,
        y_rot,
        pickup_delay: 10,
        stack,
    });
}

/// The villager after a cure (`ZombieVillager.finishConversion`'s set up of the villager):
/// data, gossip, offers, experience, nausea.
#[allow(clippy::too_many_arguments, reason = "one parameter per field")]
pub fn cured(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    villager_type: u16,
    profession: u16,
    level: i32,
    finalized: bool,
    gossips: &Gossips,
    offers: Option<hybrid_gamedata::trading::MerchantOffers>,
    xp: i32,
) {
    let s = state_mut(m);
    s.villager.villager_type = villager_type;
    s.villager.profession = profession;
    s.villager.level = level;
    s.villager.data_finalized = finalized;
    s.villager.gossips.put_all(gossips);
    *s.merchant.offers = offers;
    s.merchant.villager_xp = xp;
    rebuild_brain(m, None);
    crate::effect::living::add_to_mob(data, m, EffectInstance::new(MobEffect::NAUSEA, 200, 0));
}

#[cfg(test)]
mod villager_food_tests;
