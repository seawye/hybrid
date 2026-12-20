//! Piglins and piglin brutes (`AbstractPiglin`, `Piglin`, `PiglinAi`, `PiglinBrute`,
//! `PiglinBruteAi`, `PiglinSpecificSensor`, `PiglinBruteSpecificSensor` and the piglin
//! behaviours): gold admiring and bartering, anger at players without gold armour, hoglin
//! hunts, retreats, celebrations, riding baby hoglins, crossbows and spears, and the
//! zombification outside the Nether.

use crate::actions::{CrossbowActions, Game, RidingActions, SpearActions};
use hybrid_data::names;

use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::property::LIT;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_world::entity::EntityId;

use super::hoglin::with_other;

mod behaviors;
mod brains;
pub use behaviors::*;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use brains::*;

use super::{SpawnContext, SpawnReason, convert_to, make_sound, nbt_int, spec, state, state_mut};
use crate::entity_data::DataWriter;
use crate::item::{EquipmentSlot, ItemStack};
use crate::loot::RollLoot as _;
use crate::mob::animal::Interaction;
use crate::mob::brain::behavior::{self as bh, Spec, for_manhattan};
use crate::mob::brain::{
    self, Activity, Brain, GlobalPos, MemValue, MemoryType as M, brain_ref, sensing,
};
use crate::mob::equipment::{self, PickupRules};
use crate::mob::fam::Interact;
use crate::mob::path::{MalusTable, PathType};
use crate::mob::{Kind, MobData, Tick, randompos};
use crate::output::Effect;
use crate::rules::{Difficulty, Rule};

/// `AbstractPiglin`'s fire maluses.
pub const MALUS: &MalusTable = &[(PathType::FireInNeighbor, 16.0), (PathType::Fire, -1.0)];

/// `PiglinSpecificSensor.requires`.
pub const SPECIFIC_SENSOR_MEMORIES: &[M] = &[
    M::NearestVisibleLivingEntities,
    M::NearestLivingEntities,
    M::NearestVisibleNemesis,
    M::NearestTargetablePlayerNotWearingGold,
    M::NearestPlayerHoldingWantedItem,
    M::NearestVisibleHuntableHoglin,
    M::NearestVisibleBabyHoglin,
    M::NearestVisibleAdultPiglins,
    M::NearbyAdultPiglins,
    M::VisibleAdultPiglinCount,
    M::VisibleAdultHoglinCount,
    M::NearestRepellent,
];

/// `PiglinBruteSpecificSensor.requires`.
pub const BRUTE_SENSOR_MEMORIES: &[M] = &[
    M::NearestVisibleLivingEntities,
    M::NearestVisibleNemesis,
    M::NearbyAdultPiglins,
];

pub use crate::state::mob::fam::brainy::piglin::Behavior;

fn p(b: Behavior) -> Spec {
    spec(super::Behavior::Piglin(b))
}

fn is_adult(t: &mut Tick<'_, '_>) -> bool {
    !t.mob_ref().baby
}

fn is_baby(t: &mut Tick<'_, '_>) -> bool {
    t.mob_ref().baby
}

fn is_player(t: &Tick<'_, '_>, id: EntityId) -> bool {
    t.ents.player(id).is_some()
}

fn is_piglin(t: &Tick<'_, '_>, id: EntityId) -> bool {
    t.ents.mob(id).is_some_and(|m| m.kind == Kind::Piglin)
}

fn is_brute(t: &Tick<'_, '_>, id: EntityId) -> bool {
    t.ents.mob(id).is_some_and(|m| m.kind == Kind::PiglinBrute)
}

/// `PiglinAi.isPlayerHoldingLovedItem`.
pub fn player_holding_loved(t: &Tick<'_, '_>, id: EntityId) -> bool {
    t.ents.player(id).is_some_and(|p| {
        [EquipmentSlot::MainHand, EquipmentSlot::OffHand]
            .iter()
            .any(|&s| is_loved(t.level.game_data(), p.inventory.equipment(s)))
    })
}

/// `PiglinAi.isLovedItem`.
pub fn is_loved(data: Option<&hybrid_gamedata::GameData>, stack: &ItemStack) -> bool {
    !stack.is_empty()
        && super::item_in_tag(data, stack.item, hybrid_data::tags::item::PIGLIN_LOVED)
}

/// [`is_loved`] with the piglin's own interest items (Paper's `interestItems`).
pub fn loved_by(
    data: Option<&hybrid_gamedata::GameData>,
    m: &MobData,
    stack: &ItemStack,
) -> bool {
    is_loved(data, stack)
        || (!stack.is_empty() && super::state(m).interest_items.contains(&stack.item))
}

/// `PiglinAi.isBarterCurrency` with the piglin's own barter items (Paper's
/// `allowedBarterItems`).
fn is_barter_currency(m: &MobData, stack: &ItemStack) -> bool {
    super::is_item(stack, names::item::GOLD_INGOT)
        || (!stack.is_empty() && super::state(m).barter_items.contains(&stack.item))
}

pub fn init(m: &mut MobData) {
    let spec = if m.kind == Kind::Piglin {
        piglin_brain()
    } else {
        brute_brain()
    };
    m.brain = Some(Box::new(Brain::new(spec, &mut m.random)));
    m.can_pick_up_loot = true;
    m.nav.can_open_doors = true;
    if m.kind == Kind::Piglin {
        *state_mut(m).inventory = vec![ItemStack::default(); 8];
    }
}

/// The base movement speed with the baby modifier (`SPEED_MODIFIER_BABY`, +20 % of base).
pub(crate) fn apply_baby_speed(m: &mut MobData) {
    let base = crate::mob::Attrs::of(m.kind.type_id()).movement_speed;
    m.attrs.movement_speed = if m.baby { base * 1.2 } else { base };
}

/// `finalizeSpawn`.
pub fn finalize_spawn(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    ctx: &mut SpawnContext<'_>,
) {
    if m.kind == Kind::PiglinBrute {
        // `PiglinBruteAi.initMemories`: home is the spawn position.
        let dimension = ctx.level.map_or_else(
            || names::dimension::THE_NETHER.into(),
            |l| l.chunks.info().dimension.clone().into(),
        );
        if let Some(b) = m.brain.as_deref_mut() {
            b.set(
                M::Home,
                MemValue::GlobalPos(GlobalPos {
                    dimension,
                    pos: ctx.pos,
                }),
            );
        }
        m.equipment.set(
            EquipmentSlot::MainHand,
            equipment::stack(names::item::GOLDEN_AXE),
        );
        return;
    }
    if ctx.reason != SpawnReason::Structure {
        if m.random.next_float() < 0.2 {
            m.baby = true;
        } else {
            // `createSpawnWeapon` draws from the piglin's own random.
            let mut own = hybrid_base::random::LegacyRandom::from_state(ctx.own_state);
            let weapon = if own.next_float() < 0.5 {
                names::item::CROSSBOW
            } else if own.next_int_bounded(10) == 0 {
                names::item::GOLDEN_SPEAR
            } else {
                names::item::GOLDEN_SWORD
            };
            ctx.own_state = own.state();
            m.equipment
                .set(EquipmentSlot::MainHand, equipment::stack(weapon));
        }
    }
    // `PiglinAi.initMemories`.
    let hunt = m.random.next_int_between_inclusive(600, 2400);
    if let Some(b) = m.brain.as_deref_mut() {
        b.set_with_expiry(M::HuntedRecently, MemValue::Bool(true), i64::from(hunt));
    }
    if !m.baby {
        for (slot, item) in [
            (EquipmentSlot::Head, names::item::GOLDEN_HELMET),
            (EquipmentSlot::Chest, names::item::GOLDEN_CHESTPLATE),
            (EquipmentSlot::Legs, names::item::GOLDEN_LEGGINGS),
            (EquipmentSlot::Feet, names::item::GOLDEN_BOOTS),
        ] {
            if m.random.next_float() < 0.1 {
                m.equipment.set(slot, equipment::stack(item));
            }
        }
    }
    equipment::populate_default_enchantments(data, m, ctx.special_multiplier);
    apply_baby_speed(m);
}

// --- Targets and predicates -------------------------------------------------------------------

fn can_hunt(t: &mut Tick<'_, '_>) -> bool {
    !state(t.mob_ref()).cannot_hunt
}

fn is_dancing(t: &mut Tick<'_, '_>) -> bool {
    state(t.mob_ref()).dancing
}

fn not_dancing(t: &mut Tick<'_, '_>) -> bool {
    !state(t.mob_ref()).dancing
}

fn is_passenger(t: &mut Tick<'_, '_>) -> bool {
    t.ents.vehicle_of(t.id).is_some()
}

fn has_crossbow(t: &mut Tick<'_, '_>) -> bool {
    [EquipmentSlot::MainHand, EquipmentSlot::OffHand]
        .iter()
        .any(|&s| super::is_item(t.mob_ref().equipment.get(s), names::item::CROSSBOW))
}

fn doesnt_see_loved_holder(t: &mut Tick<'_, '_>) -> bool {
    !brain_ref(t).has(M::NearestPlayerHoldingWantedItem)
}

fn not_holding_loved_in_off_hand(t: &mut Tick<'_, '_>) -> bool {
    let m = t.mob_ref();
    let off = m.equipment.get(EquipmentSlot::OffHand);
    off.is_empty() || !loved_by(t.level.game_data(), m, off)
}

/// `isNearZombified`: a visible zombified piglin or zoglin within 6 blocks.
fn is_near_zombified(t: &mut Tick<'_, '_>) -> bool {
    brain_ref(t)
        .entity(M::NearestVisibleZombified)
        .is_some_and(|z| bh::closer_than(t, z, 6.0))
}

fn is_zombified(t: &Tick<'_, '_>, id: EntityId) -> bool {
    t.ents
        .mob(id)
        .is_some_and(|m| matches!(m.kind, Kind::ZombifiedPiglin | Kind::Zoglin))
}

/// `PiglinAi.findNearestValidAttackTarget`.
fn find_attack_target(t: &mut Tick<'_, '_>) -> Option<EntityId> {
    if is_near_zombified(t) {
        return None;
    }
    if let Some(angry) = angry_at(t)
        && sensing::is_attackable_ignoring_los(t, angry)
    {
        return Some(angry);
    }
    let b = brain_ref(t);
    if b.has(M::UniversalAnger)
        && let Some(p) = b.entity(M::NearestVisibleAttackablePlayer)
    {
        return Some(p);
    }
    if let Some(n) = b.entity(M::NearestVisibleNemesis) {
        return Some(n);
    }
    let p = b.entity(M::NearestTargetablePlayerNotWearingGold)?;
    sensing::is_attackable(t, p).then_some(p)
}

fn not_nearest_valid_target(t: &mut Tick<'_, '_>, target: EntityId) -> bool {
    find_attack_target(t) != Some(target)
}

/// `PiglinBruteAi.findNearestValidAttackTarget`.
fn brute_attack_target(t: &mut Tick<'_, '_>) -> Option<EntityId> {
    if let Some(angry) = angry_at(t)
        && sensing::is_attackable_ignoring_los(t, angry)
    {
        return Some(angry);
    }
    let b = brain_ref(t);
    b.entity(M::NearestVisibleAttackablePlayer)
        .or_else(|| b.entity(M::NearestVisibleNemesis))
}

fn brute_not_nearest_valid_target(t: &mut Tick<'_, '_>, target: EntityId) -> bool {
    brute_attack_target(t) != Some(target)
}

/// `getLivingEntityFromUUIDMemory(ANGRY_AT)`.
fn angry_at(t: &mut Tick<'_, '_>) -> Option<EntityId> {
    let uuid = brain_ref(t).uuid(M::AngryAt)?;
    bh::living_from_uuid(t, uuid)
}

fn wants_to_stop_fleeing(t: &mut Tick<'_, '_>) -> bool {
    let Some(avoid) = brain_ref(t).entity(M::AvoidTarget) else {
        return true;
    };
    match t.ents.mob(avoid).map(|m| m.kind) {
        Some(Kind::Hoglin) => !hoglins_outnumber_piglins(t),
        _ if is_zombified(t, avoid) => !brain_ref(t).is_entity(M::NearestVisibleZombified, avoid),
        _ => false,
    }
}

fn hoglins_outnumber_piglins(t: &Tick<'_, '_>) -> bool {
    let b = brain_ref(t);
    let piglins = b.int(M::VisibleAdultPiglinCount).unwrap_or(0) + 1;
    let hoglins = b.int(M::VisibleAdultHoglinCount).unwrap_or(0);
    hoglins > piglins
}

fn wants_to_stop_riding(t: &mut Tick<'_, '_>, vehicle: EntityId) -> bool {
    let Some(v) = t.ents.mob(vehicle) else {
        return false;
    };
    let hurt = |b: Option<&Brain>| b.is_some_and(|b| b.has(M::HurtBy));
    !v.baby
        || !v.is_alive()
        || hurt(t.mob_ref().brain.as_deref())
        || hurt(v.brain.as_deref())
        || (v.kind == Kind::Piglin && t.ents.vehicle_of(vehicle).is_none())
}

/// `PiglinAi.isWearingSafeArmor` of a player: `#piglin_safe_armor` in an armour slot.
fn wears_safe_armor(t: &Tick<'_, '_>, id: EntityId) -> bool {
    t.ents.player(id).is_some_and(|p| {
        [
            EquipmentSlot::Head,
            EquipmentSlot::Chest,
            EquipmentSlot::Legs,
            EquipmentSlot::Feet,
        ]
        .iter()
        .any(|&s| {
            let st = p.inventory.equipment(s);
            !st.is_empty()
                && super::item_in_tag(
                    t.level.game_data(),
                    st.item,
                    hybrid_data::tags::item::PIGLIN_SAFE_ARMOR,
                )
        })
    })
}

// --- Sensors -----------------------------------------------------------------------------------

/// The nearest `#piglin_repellents` (lit soul campfires only).
fn nearest_repellent(t: &Tick<'_, '_>) -> Option<BlockPos> {
    let tags = crate::block::block_tags();
    let mut found = None;
    for_manhattan(t.block_pos(), 8, 4, |p| {
        let state = t.level.block(p);
        let mut ok = tags.piglin_repellents.contains(state);
        if ok && state.block().name() == names::block::SOUL_CAMPFIRE {
            ok = state.get(LIT) == Some(true);
        }
        if ok {
            found = Some(p);
        }
        ok
    });
    found
}

/// `PiglinAi.findNearbyAdultPiglins`.
fn nearby_adult_piglins(t: &Tick<'_, '_>) -> Vec<EntityId> {
    brain_ref(t)
        .entities(M::NearestLivingEntities)
        .iter()
        .copied()
        .filter(|&id| {
            t.ents
                .mob(id)
                .is_some_and(|m| matches!(m.kind, Kind::Piglin | Kind::PiglinBrute) && !m.baby)
        })
        .collect()
}

/// `PiglinSpecificSensor`.
pub fn specific_sensor(t: &mut Tick<'_, '_>) {
    let repellent = nearest_repellent(t);
    brain::brain(t).set_opt(M::NearestRepellent, repellent.map(MemValue::Pos));
    let mut all = Vec::new();
    sensing::visible_find_all(t, |_, _| true, &mut all);
    let (mut nemesis, mut huntable, mut baby_hoglin, mut baby_piglin) = (None, None, None, None);
    let (mut zombified, mut no_gold, mut holding) = (None, None, None);
    let mut hoglins = 0;
    let mut adults = Vec::new();
    for id in all {
        if let Some(m) = t.ents.mob(id) {
            match m.kind {
                Kind::Hoglin => {
                    if m.baby && baby_hoglin.is_none() {
                        baby_hoglin = Some(id);
                    } else if !m.baby {
                        hoglins += 1;
                        if huntable.is_none() && super::hoglin::can_be_hunted(m) {
                            huntable = Some(id);
                        }
                    }
                }
                Kind::PiglinBrute => adults.push(id),
                Kind::Piglin => {
                    if m.baby && baby_piglin.is_none() {
                        baby_piglin = Some(id);
                    } else if !m.baby {
                        adults.push(id);
                    }
                }
                Kind::WitherSkeleton | Kind::Wither if nemesis.is_none() => nemesis = Some(id),
                _ => {
                    if zombified.is_none() && is_zombified(t, id) {
                        zombified = Some(id);
                    }
                }
            }
        } else if t.ents.player(id).is_some() {
            if no_gold.is_none() && !wears_safe_armor(t, id) && bh::can_attack(t, id) {
                no_gold = Some(id);
            }
            let spectator = t
                .ents
                .player(id)
                .is_some_and(crate::state::PlayerData::unseen);
            if holding.is_none() && !spectator && player_holding_loved(t, id) {
                holding = Some(id);
            }
        }
    }
    let nearby = nearby_adult_piglins(t);
    let b = brain::brain(t);
    b.set_opt(M::NearestVisibleNemesis, nemesis.map(MemValue::Entity));
    b.set_opt(
        M::NearestVisibleHuntableHoglin,
        huntable.map(MemValue::Entity),
    );
    b.set_opt(
        M::NearestVisibleBabyHoglin,
        baby_hoglin.map(MemValue::Entity),
    );
    b.set_opt(M::NearestVisibleZombified, zombified.map(MemValue::Entity));
    b.set_opt(
        M::NearestTargetablePlayerNotWearingGold,
        no_gold.map(MemValue::Entity),
    );
    b.set_opt(
        M::NearestPlayerHoldingWantedItem,
        holding.map(MemValue::Entity),
    );
    b.set_entities(M::NearbyAdultPiglins, nearby.into_iter());
    let count = i32::try_from(adults.len()).unwrap_or(i32::MAX);
    b.set_entities(M::NearestVisibleAdultPiglins, adults.into_iter());
    b.set(M::VisibleAdultPiglinCount, MemValue::Int(count));
    b.set(M::VisibleAdultHoglinCount, MemValue::Int(hoglins));
}

/// `PiglinBruteSpecificSensor`.
pub fn brute_sensor(t: &mut Tick<'_, '_>) {
    let nemesis = sensing::visible_find_closest(t, |t, id| {
        t.ents
            .mob(id)
            .is_some_and(|m| matches!(m.kind, Kind::WitherSkeleton | Kind::Wither))
    });
    let nearby = nearby_adult_piglins(t);
    let b = brain::brain(t);
    b.set_opt(M::NearestVisibleNemesis, nemesis.map(MemValue::Entity));
    b.set_entities(M::NearbyAdultPiglins, nearby.into_iter());
}

// --- Activity, anger and retreat -------------------------------------------------------------

/// `PiglinAi.updateActivity` / `PiglinBruteAi.updateActivity`, then `AbstractPiglin`'s
/// conversion.
pub fn update_activity(t: &mut Tick<'_, '_>) {
    let old = brain_ref(t).active_non_core();
    if t.mob_ref().kind == Kind::PiglinBrute {
        brain::brain(t).set_active_activity_to_first_valid(&[Activity::Fight, Activity::Idle]);
        let new = brain_ref(t).active_non_core();
        if old != new && new == Some(Activity::Fight) {
            make_sound(t, names::sound_event::ENTITY_PIGLIN_BRUTE_ANGRY);
        }
        let attacking = brain_ref(t).has(M::AttackTarget);
        super::set_aggressive(t, attacking);
        // `maybePlayActivitySound`.
        if t.env.random.next_float() < 0.0125
            && brain_ref(t).active_non_core() == Some(Activity::Fight)
        {
            make_sound(t, names::sound_event::ENTITY_PIGLIN_BRUTE_ANGRY);
        }
    } else {
        brain::brain(t).set_active_activity_to_first_valid(&[
            Activity::AdmireItem,
            Activity::Fight,
            Activity::Avoid,
            Activity::Celebrate,
            Activity::Ride,
            Activity::Idle,
        ]);
        let new = brain_ref(t).active_non_core();
        if old != new
            && let Some(sound) = activity_sound(t.mob_ref(), Some(t))
        {
            make_sound(t, sound);
        }
        let attacking = brain_ref(t).has(M::AttackTarget);
        super::set_aggressive(t, attacking);
        if !brain_ref(t).has(M::RideTarget) && is_baby_riding_baby(t) {
            // `stopRiding`: off at the dismount location.
            let me = t.id;
            Game::stop_riding(t.ents, t.env, me);
        }
        if !brain_ref(t).has(M::CelebrateLocation) {
            brain::brain(t).erase(M::Dancing);
        }
        let dancing = brain_ref(t).has(M::Dancing);
        if state(t.mob_ref()).dancing != dancing {
            state_mut(t.mob()).dancing = dancing;
            t.core_mut().mark_data_dirty();
        }
    }
    // `AbstractPiglin.customServerAiStep`.
    if is_converting(t) {
        state_mut(t.mob()).time_in_overworld += 1;
    } else {
        state_mut(t.mob()).time_in_overworld = 0;
    }
    if state(t.mob_ref()).time_in_overworld > 300 {
        if t.env.difficulty != Difficulty::Peaceful {
            let sound = if t.mob_ref().kind == Kind::Piglin {
                names::sound_event::ENTITY_PIGLIN_CONVERTED_TO_ZOMBIFIED
            } else {
                names::sound_event::ENTITY_PIGLIN_BRUTE_CONVERTED_TO_ZOMBIFIED
            };
            make_sound(t, sound);
        }
        if t.mob_ref().kind == Kind::Piglin {
            cancel_admiring(t);
            drop_inventory(t);
        }
        if let Some(z) = convert_to(
            t,
            Kind::ZombifiedPiglin,
            true,
            true,
            crate::hooks::codes::transform_reason::PIGLIN_ZOMBIFIED,
        ) && let Some(m) = t.ents.mob_mut(z)
        {
            crate::effect::living::add_to_mob(
                t.level.game_data(),
                m,
                hybrid_item::effect::EffectInstance::new(
                    hybrid_item::effect::MobEffect::NAUSEA,
                    200,
                    0,
                ),
            );
        }
    }
}

fn is_converting(t: &Tick<'_, '_>) -> bool {
    !state(t.mob_ref()).immune_to_zombification && !t.mob_ref().no_ai && super::zombifies(t)
}

fn is_baby_riding_baby(t: &Tick<'_, '_>) -> bool {
    if !t.mob_ref().baby {
        return false;
    }
    t.ents
        .vehicle_of(t.id)
        .and_then(|v| t.ents.mob(v))
        .is_some_and(|v| v.baby && matches!(v.kind, Kind::Piglin | Kind::Hoglin))
}

/// `PiglinAi.getSoundForActivity` (the ambient sound of piglins).
fn activity_sound(m: &MobData, t: Option<&Tick<'_, '_>>) -> Option<&'static str> {
    let b = m.brain.as_deref()?;
    let activity = b.active_non_core()?;
    let converting = t.is_some_and(is_converting);
    let near_avoid = t.is_some_and(|t| {
        b.entity(M::AvoidTarget)
            .is_some_and(|a| bh::closer_than(t, a, 12.0))
    });
    Some(if activity == Activity::Fight {
        names::sound_event::ENTITY_PIGLIN_ANGRY
    } else if converting || (activity == Activity::Avoid && near_avoid) {
        names::sound_event::ENTITY_PIGLIN_RETREAT
    } else if activity == Activity::AdmireItem {
        names::sound_event::ENTITY_PIGLIN_ADMIRING_ITEM
    } else if activity == Activity::Celebrate {
        names::sound_event::ENTITY_PIGLIN_CELEBRATE
    } else if b.has(M::NearestPlayerHoldingWantedItem) {
        names::sound_event::ENTITY_PIGLIN_JEALOUS
    } else if b.has(M::NearestRepellent) {
        names::sound_event::ENTITY_PIGLIN_RETREAT
    } else {
        names::sound_event::ENTITY_PIGLIN_AMBIENT
    })
}

/// The ambient sound: only while idle (`AbstractPiglin.playAmbientSound`).
pub fn ambient_sound(m: &MobData) -> Option<&'static str> {
    if !m
        .brain
        .as_deref()
        .is_some_and(|b| b.is_active(Activity::Idle))
    {
        return None;
    }
    activity_sound(m, None)
}

pub fn brute_ambient_sound(m: &MobData) -> Option<&'static str> {
    m.brain
        .as_deref()
        .is_some_and(|b| b.is_active(Activity::Idle))
        .then_some(names::sound_event::ENTITY_PIGLIN_BRUTE_AMBIENT)
}

/// `PiglinAi.setAngerTarget`.
fn set_anger_target(t: &mut Tick<'_, '_>, target: EntityId) {
    if !sensing::is_attackable_ignoring_los(t, target) {
        return;
    }
    let Some(uuid) = t.ents.store.get(target).map(|e| e.uuid()) else {
        return;
    };
    {
        let b = brain::brain(t);
        b.erase(M::CantReachWalkTargetSince);
        b.set_with_expiry(M::AngryAt, MemValue::Uuid(uuid), 600);
    }
    let is_hoglin = t.ents.mob(target).is_some_and(|m| m.kind == Kind::Hoglin);
    if is_hoglin && t.mob_ref().kind == Kind::Piglin && !state(t.mob_ref()).cannot_hunt {
        dont_hunt_for_a_while(t);
    }
    if t.ents.player(target).is_some() && t.env.rules.bool(Rule::UNIVERSAL_ANGER) {
        brain::brain(t).set_with_expiry(M::UniversalAnger, MemValue::Bool(true), 600);
    }
}

/// `PiglinAi.angerNearbyPiglins`: the idle piglins within 16 blocks of the player (that see
/// it, with `only_if_seen`) get angry at it, or with `universal_anger` at the nearest
/// targetable player they see. Runs outside any mob's tick.
pub fn anger_nearby_piglins(
    level: &crate::state::Level,
    ents: &mut crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    cx: &mut crate::mob::MobContext,
    player: EntityId,
    only_if_seen: bool,
) {
    let Some(area) = ents
        .store
        .get(player)
        .map(|e| e.aabb().inflate(16.0, 16.0, 16.0))
    else {
        return;
    };
    let mut piglins = Vec::new();
    ents.store.for_each_in(&area, false, |id| {
        if ents.mob(id).is_some_and(|m| m.kind == Kind::Piglin) {
            piglins.push(id);
        }
    });
    let universal = env.rules.bool(Rule::UNIVERSAL_ANGER);
    for id in piglins {
        let mut t = Tick {
            level,
            ents: &mut *ents,
            env: &mut *env,
            cx: &mut *cx,
            id,
        };
        if t.mob_ref().brain.is_none() || !brain_ref(&t).is_active(Activity::Idle) {
            continue;
        }
        if only_if_seen && !sensing::visible_contains(&mut t, player) {
            continue;
        }
        if universal {
            set_anger_to_nearest_player_or(&mut t, player);
        } else {
            set_anger_target(&mut t, player);
        }
    }
}

fn dont_hunt_for_a_while(t: &mut Tick<'_, '_>) {
    let ttl = t.env.random.next_int_between_inclusive(600, 2400);
    brain::brain(t).set_with_expiry(M::HuntedRecently, MemValue::Bool(true), i64::from(ttl));
}

fn nearest_visible_targetable_player(t: &Tick<'_, '_>) -> Option<EntityId> {
    brain_ref(t).entity(M::NearestVisibleAttackablePlayer)
}

fn set_anger_to_nearest_player_or(t: &mut Tick<'_, '_>, fallback: EntityId) {
    let target = nearest_visible_targetable_player(t).unwrap_or(fallback);
    set_anger_target(t, target);
}

/// `PiglinAi.broadcastAngerTarget`.
fn broadcast_anger_target(t: &mut Tick<'_, '_>, target: EntityId) {
    let hoglin = t
        .ents
        .mob(target)
        .filter(|m| m.kind == Kind::Hoglin)
        .map(super::hoglin::can_be_hunted);
    for other in brain_ref(t).entities(M::NearbyAdultPiglins).to_vec() {
        with_other(t, other, |t| {
            let can_hunt = t.mob_ref().kind == Kind::Piglin && !state(t.mob_ref()).cannot_hunt;
            if let Some(huntable) = hoglin
                && (!can_hunt || !huntable)
            {
                return;
            }
            // `setAngerTargetIfCloserThanCurrent`.
            let current = angry_at(t);
            let nearest = bh::nearest_target(t, current, target);
            if current != Some(nearest) {
                set_anger_target(t, nearest);
            }
        });
    }
}

fn broadcast_universal_anger(t: &mut Tick<'_, '_>) {
    for other in brain_ref(t).entities(M::NearbyAdultPiglins).to_vec() {
        with_other(t, other, |t| {
            if let Some(p) = nearest_visible_targetable_player(t) {
                set_anger_target(t, p);
            }
        });
    }
}

/// `PiglinAi.maybeRetaliate`.
pub fn maybe_retaliate(t: &mut Tick<'_, '_>, attacker: EntityId) {
    if brain_ref(t).is_active(Activity::Avoid) {
        return;
    }
    if !sensing::is_attackable_ignoring_los(t, attacker)
        || bh::much_further_than_target(t, attacker, 4.0)
    {
        return;
    }
    if t.ents.player(attacker).is_some() && t.env.rules.bool(Rule::UNIVERSAL_ANGER) {
        set_anger_to_nearest_player_or(t, attacker);
        broadcast_universal_anger(t);
    } else {
        set_anger_target(t, attacker);
        broadcast_anger_target(t, attacker);
    }
}

fn set_avoid_target_and_dont_hunt(t: &mut Tick<'_, '_>, target: EntityId) {
    let ttl = t.env.random.next_int_between_inclusive(100, 400);
    {
        let b = brain::brain(t);
        b.erase(M::AngryAt);
        b.erase(M::AttackTarget);
        b.erase(M::WalkTarget);
        b.set_with_expiry(M::AvoidTarget, MemValue::Entity(target), i64::from(ttl));
    }
    dont_hunt_for_a_while(t);
}

fn broadcast_retreat(t: &mut Tick<'_, '_>, target: EntityId) {
    for other in brain_ref(t)
        .entities(M::NearestVisibleAdultPiglins)
        .to_vec()
    {
        with_other(t, other, |t| {
            if t.mob_ref().kind != Kind::Piglin {
                return;
            }
            let b = brain_ref(t);
            let (avoid, attack) = (b.entity(M::AvoidTarget), b.entity(M::AttackTarget));
            let nearest = bh::nearest_target(t, avoid, target);
            let nearest = bh::nearest_target(t, attack, nearest);
            set_avoid_target_and_dont_hunt(t, nearest);
        });
    }
}

/// `PiglinAi.wasHurtBy`.
pub fn was_hurt_by(t: &mut Tick<'_, '_>, attacker: EntityId) {
    if t.ents.mob(attacker).is_some_and(|m| m.kind == Kind::Piglin) {
        return;
    }
    if !t.mob_ref().equipment.get(EquipmentSlot::OffHand).is_empty() {
        stop_holding_off_hand(t, false);
    }
    {
        let b = brain::brain(t);
        b.erase(M::CelebrateLocation);
        b.erase(M::Dancing);
        b.erase(M::AdmiringItem);
    }
    if t.ents.player(attacker).is_some() {
        brain::brain(t).set_with_expiry(M::AdmiringDisabled, MemValue::Bool(true), 400);
    }
    if let Some(avoid) = brain_ref(t).entity(M::AvoidTarget) {
        let kind_of = |id| t.ents.store.get(id).map(|e| e.kind());
        if kind_of(avoid) != kind_of(attacker) {
            brain::brain(t).erase(M::AvoidTarget);
        }
    }
    if t.mob_ref().baby {
        brain::brain(t).set_with_expiry(M::AvoidTarget, MemValue::Entity(attacker), 100);
        if sensing::is_attackable_ignoring_los(t, attacker) {
            broadcast_anger_target(t, attacker);
        }
    } else if t.ents.mob(attacker).is_some_and(|m| m.kind == Kind::Hoglin)
        && hoglins_outnumber_piglins(t)
    {
        set_avoid_target_and_dont_hunt(t, attacker);
        broadcast_retreat(t, attacker);
    } else {
        maybe_retaliate(t, attacker);
    }
}

/// `PiglinBruteAi.wasHurtBy`.
pub fn brute_was_hurt_by(t: &mut Tick<'_, '_>, attacker: EntityId) {
    if t.ents
        .mob(attacker)
        .is_some_and(|m| matches!(m.kind, Kind::Piglin | Kind::PiglinBrute))
    {
        return;
    }
    maybe_retaliate(t, attacker);
}

// --- Items -----------------------------------------------------------------------------------

/// `SimpleContainer.canAddItem`.
fn can_add_to_inventory(m: &MobData, stack: &ItemStack) -> bool {
    state(m).inventory.iter().any(|s| {
        s.is_empty() || (crate::item::matches(s, stack) && s.count < crate::item::max_stack_size(s))
    })
}

/// `SimpleContainer.addItem`: merges, then fills an empty slot; returns what did not fit.
fn add_to_inventory(m: &mut MobData, stack: ItemStack) -> ItemStack {
    let mut stack = stack;
    let inv = &mut state_mut(m).inventory;
    if inv.len() < 8 {
        inv.resize(8, ItemStack::default());
    }
    for s in inv.iter_mut() {
        if stack.is_empty() {
            break;
        }
        if !s.is_empty() && crate::item::matches(s, &stack) {
            let room = crate::item::max_stack_size(s) - s.count;
            let n = room.min(stack.count).max(0);
            s.count += n;
            stack.count -= n;
        }
    }
    if !stack.is_empty()
        && let Some(slot) = inv.iter_mut().find(|s| s.is_empty())
    {
        *slot = stack;
        return ItemStack::default();
    }
    if stack.count <= 0 {
        ItemStack::default()
    } else {
        stack
    }
}

/// `PiglinAi.wantsToPickup` (with `Piglin.wantsToPickUp`'s rules and loot flag).
pub fn wants_to_pick_up(t: &Tick<'_, '_>, stack: &ItemStack) -> bool {
    let m = t.mob_ref();
    if !t.env.rules.bool(Rule::MOB_GRIEFING) || !m.can_pick_up_loot {
        return false;
    }
    wants_item(t.level.game_data(), m, stack)
}

fn wants_item(data: Option<&hybrid_gamedata::GameData>, m: &MobData, stack: &ItemStack) -> bool {
    if m.baby
        && super::item_in_tag(
            data,
            stack.item,
            hybrid_data::tags::item::IGNORED_BY_PIGLIN_BABIES,
        )
    {
        return false;
    }
    if super::item_in_tag(
        data,
        stack.item,
        hybrid_data::tags::item::PIGLIN_REPELLENTS,
    ) {
        return false;
    }
    let b = m.brain.as_deref();
    if b.is_some_and(|b| b.has(M::AdmiringDisabled) && b.has(M::AttackTarget)) {
        return false;
    }
    let off = m.equipment.get(EquipmentSlot::OffHand);
    let not_holding_loved = off.is_empty() || !loved_by(data, m, off);
    if is_barter_currency(m, stack) {
        return not_holding_loved;
    }
    let space = can_add_to_inventory(m, stack);
    if super::is_item(stack, names::item::GOLD_NUGGET) {
        return space;
    }
    if super::item_in_tag(data, stack.item, hybrid_data::tags::item::PIGLIN_FOOD) {
        return !b.is_some_and(|b| b.has(M::AteRecently)) && space;
    }
    if !loved_by(data, m, stack) {
        let slot = crate::item::mob_equipment_slot(stack);
        return can_replace(data, m, stack, m.equipment.get(slot), slot);
    }
    not_holding_loved && space
}

/// `Piglin.canReplaceCurrentItem`: loved items and the preferred weapons first.
fn can_replace(
    data: Option<&hybrid_gamedata::GameData>,
    m: &MobData,
    new: &ItemStack,
    current: &ItemStack,
    slot: EquipmentSlot,
) -> bool {
    let preferred = (!m.baby).then_some(hybrid_data::tags::item::PIGLIN_PREFERRED_WEAPONS);
    let wanted = |s: &ItemStack| {
        loved_by(data, m, s)
            || preferred.is_some_and(|tag| !s.is_empty() && super::item_in_tag(data, s.item, tag))
    };
    let (n, c) = (wanted(new), wanted(current));
    if n && !c {
        return true;
    }
    if !n && c {
        return false;
    }
    equipment::can_replace_current_item(data, m, new, current, slot, preferred)
}

/// The piglin's looting (`Mob.aiStep` with `Piglin.pickUpItem`).
pub fn pick_up_items(t: &mut Tick<'_, '_>) {
    let rules = PickupRules {
        wants: |d, m, s| wants_item(d, m, s),
        preferred_weapon: None,
    };
    let griefing = t.env.rules.bool(Rule::MOB_GRIEFING);
    if !griefing {
        return;
    }
    equipment::pick_up_items(t, &rules, Some(pick_up_item), (1.0, 0.0, 1.0));
}

/// `PiglinAi.pickUpItem`.
fn pick_up_item(t: &mut Tick<'_, '_>, item: EntityId) -> bool {
    brain::brain(t).erase(M::WalkTarget);
    t.nav().stop();
    let Some(stack) = t.ents.item(item).map(|d| d.stack.clone()) else {
        return false;
    };
    let taken = if super::is_item(&stack, names::item::GOLD_NUGGET) {
        equipment::take(t, item, stack.count);
        stack
    } else {
        equipment::take(t, item, 1);
        stack.with_count(1)
    };
    if loved_by(t.level.game_data(), t.mob_ref(), &taken) {
        brain::brain(t).erase(M::TimeTryingToReachAdmireItem);
        hold_in_off_hand(t, taken);
        admire(t);
    } else if super::item_in_tag(
        t.level.game_data(),
        taken.item,
        hybrid_data::tags::item::PIGLIN_FOOD,
    ) && !brain_ref(t).has(M::AteRecently)
    {
        brain::brain(t).set_with_expiry(M::AteRecently, MemValue::Bool(true), 200);
    } else {
        let rules = PickupRules {
            wants: |_, _, _| true,
            preferred_weapon: None,
        };
        let equipped = equipment::equip_item_if_possible(t, &taken, &rules);
        if equipped.is_empty() {
            put_in_inventory(t, taken);
        }
    }
    true
}

fn admire(t: &mut Tick<'_, '_>) {
    brain::brain(t).set_with_expiry(M::AdmiringItem, MemValue::Bool(true), 119);
}

/// `holdInOffhand`: a held off hand item drops first.
fn hold_in_off_hand(t: &mut Tick<'_, '_>, stack: ItemStack) {
    let off = t.mob_ref().equipment.get(EquipmentSlot::OffHand).clone();
    if !off.is_empty() {
        equipment::spawn_at_location(t, off, 0.0);
    }
    let currency = is_barter_currency(t.mob_ref(), &stack);
    let m = t.mob();
    m.equipment.set(EquipmentSlot::OffHand, stack);
    m.equipment.set_guaranteed_drop(EquipmentSlot::OffHand);
    if !currency {
        m.persistent = true;
    }
    equipment::broadcast(t);
}

fn put_in_inventory(t: &mut Tick<'_, '_>, stack: ItemStack) {
    let rest = add_to_inventory(t.mob(), stack);
    if !rest.is_empty() {
        let target = randompos::land_pos(t, 4, 2).unwrap_or_else(|| t.pos());
        throw_items(t, vec![rest], target);
    }
}

/// `throwItemsTowardPos`: the off hand swings and the items fly at the position.
fn throw_items(t: &mut Tick<'_, '_>, items: Vec<ItemStack>, target: Vec3) {
    if items.is_empty() {
        return;
    }
    bh::swing(t, true);
    for stack in items {
        if stack.is_empty() {
            continue;
        }
        // `BehaviorUtils.throwItem`.
        let p = t.pos();
        let start = Vec3::new(p.x, t.eye_y() - f64::from(0.3_f32), p.z);
        let aim = Vec3::new(target.x, target.y + 1.0, target.z);
        let d = Vec3::new(aim.x - p.x, aim.y - p.y, aim.z - p.z).normalize();
        let v = f64::from(0.3_f32);
        let velocity = Vec3::new(d.x * v, d.y * v, d.z * v);
        let (uuid, y_rot, _, item_random) = crate::seeds::new_item_entity(&t.level.seeds);
        let dropper = Some((t.core().uuid(), t.core().kind()));
        t.env.out.push(Effect::DropItem {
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
}

/// `throwItems`: towards the nearest visible player, else a random spot.
fn throw_items_to_player_or_random(t: &mut Tick<'_, '_>, items: Vec<ItemStack>) {
    let target = match brain_ref(t)
        .entity(M::NearestVisiblePlayer)
        .and_then(|p| bh::entity_pos(t, p))
    {
        Some(p) => p,
        None => randompos::land_pos(t, 4, 2).unwrap_or_else(|| t.pos()),
    };
    throw_items(t, items, target);
}

/// The bartering loot (`gameplay/piglin_bartering`).
fn barter_items(t: &mut Tick<'_, '_>) -> Vec<ItemStack> {
    let Some(data) = t.level.game_data() else {
        return Vec::new();
    };
    let table = names::loot_table::GAMEPLAY_PIGLIN_BARTERING;
    let Some(this) = crate::mob::attack::facts(t.level.game_data(), t.ents, t.id) else {
        return Vec::new();
    };
    let none_level = |_: &str| 0;
    let entity = crate::loot::EntityLootContext {
        this,
        attacker: None,
        direct_attacker: None,
        last_damage_player: None,
        source: None,
        types: t.env.types,
        tags: data,
        attacker_enchantment_level: &none_level,
        ids: crate::loot::LootEntities::default(),
    };
    let origin = t.ents.store.get(t.id).map(|e| e.pos());
    let world = crate::loot::LevelLootWorld::of(t.level, &*t.ents, Some(t.id));
    let none = |_: &str| 0;
    let in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
    let empty = ItemStack::default();
    let ctx = crate::loot::BlockLootContext {
        state: hybrid_data::block::BlockState::AIR,
        tool: &empty,
        enchantment_level: &none,
        item_in_tag: &in_tag,
        explosion_radius: None,
        this_present: true,
        entity: Some(&entity),
        block_entity: None,
        this_entity: Some(t.id),
        origin,
        block_entity_nbt: None,
        world: world.as_ref().map(crate::loot::LevelLootWorld::as_dyn),
    };
    let mut out = Vec::new();
    // The table's random sequence, else the level random.
    data.loot
        .roll_table(t.level, table, &ctx, t.env.random, &mut out);
    out
}

/// `PiglinAi.stopHoldingOffHandItem`.
fn stop_holding_off_hand(t: &mut Tick<'_, '_>, bartering: bool) {
    let stack = t.mob_ref().equipment.get(EquipmentSlot::OffHand).clone();
    t.mob()
        .equipment
        .set(EquipmentSlot::OffHand, ItemStack::default());
    equipment::broadcast(t);
    let rules = PickupRules {
        wants: |_, _, _| true,
        preferred_weapon: None,
    };
    if t.mob_ref().baby {
        let equipped = equipment::equip_item_if_possible(t, &stack, &rules);
        if equipped.is_empty() {
            let main = t.mob_ref().equipment.get(EquipmentSlot::MainHand).clone();
            if loved_by(t.level.game_data(), t.mob_ref(), &main) {
                put_in_inventory(t, main);
            } else {
                throw_items_to_player_or_random(t, vec![main]);
            }
            let m = t.mob();
            m.equipment.set(EquipmentSlot::MainHand, stack);
            m.equipment.set_guaranteed_drop(EquipmentSlot::MainHand);
            m.persistent = true;
            equipment::broadcast(t);
        }
    } else {
        let currency = is_barter_currency(t.mob_ref(), &stack);
        if bartering && currency {
            let items = barter_items(t);
            throw_items_to_player_or_random(t, items);
        } else if !currency {
            let equipped = equipment::equip_item_if_possible(t, &stack, &rules);
            if equipped.is_empty() {
                put_in_inventory(t, stack);
            }
        }
    }
}

/// `PiglinAi.cancelAdmiring`.
fn cancel_admiring(t: &mut Tick<'_, '_>) {
    if brain_ref(t).has(M::AdmiringItem) {
        let off = t.mob_ref().equipment.get(EquipmentSlot::OffHand).clone();
        if !off.is_empty() {
            equipment::spawn_at_location(t, off, 0.0);
            t.mob()
                .equipment
                .set(EquipmentSlot::OffHand, ItemStack::default());
        }
    }
}

/// `dropCustomDeathLoot` / conversion: the inventory falls out.
pub fn drop_inventory(t: &mut Tick<'_, '_>) {
    let items = std::mem::take(&mut *state_mut(t.mob()).inventory);
    for s in items {
        if !s.is_empty() {
            equipment::spawn_at_location(t, s, 0.0);
        }
    }
    *state_mut(t.mob()).inventory = vec![ItemStack::default(); 8];
}

/// `PiglinAi.mobInteract`: an adult takes a gold ingot to admire.
pub fn interact(ix: &mut Interact<'_, '_>) -> Interaction {
    let Some(m) = ix.ents.mob(ix.target) else {
        return Interaction::Pass;
    };
    let b = m.brain.as_deref();
    let can_admire = !b.is_some_and(|b| b.has(M::AdmiringDisabled) || b.has(M::AdmiringItem))
        && !m.baby
        && is_barter_currency(m, ix.stack);
    if !can_admire {
        return Interaction::Pass;
    }
    let taken = ix.stack.with_count(1);
    crate::mob::animal::use_held_pub(ix);
    let target = ix.target;
    let mut t = Tick {
        level: ix.level,
        ents: &mut *ix.ents,
        env: &mut *ix.env,
        cx: &mut *ix.cx,
        id: target,
    };
    hold_in_off_hand(&mut t, taken);
    admire(&mut t);
    brain::brain(&mut t).erase(M::WalkTarget);
    t.nav().stop();
    Interaction::Success
}

// --- Ranged weapons ----------------------------------------------------------------------

/// `performRangedAttack` → `performCrossbowAttack(body, 1.6)`: the loaded crossbow fires at
/// the target of the brain (`AbstractPiglin.getTarget`).
pub fn shoot_crossbow(t: &mut Tick<'_, '_>, _target: EntityId, _power: f32) {
    let target = brain_ref(t).entity(M::AttackTarget);
    Game::mob_shoot(t, target, crate::state::crossbow::MOB_ARROW_POWER);
    // `onCrossbowAttackPerformed`.
    t.mob().no_action_time = 0;
}

/// `CrossbowItem.onUseTick` after `used` ticks of the crossbow.
fn crossbow_use_tick(t: &mut Tick<'_, '_>, used: i32) {
    let mut flags = state(t.mob_ref()).crossbow_sounds;
    Game::crossbow_mob_use_tick(t, &mut flags, used);
    if t.exists() {
        state_mut(t.mob()).crossbow_sounds = flags;
    }
}

/// `LivingEntity.updatingUsingItem`: the crossbow or spear use counts up.
pub fn before_tick(t: &mut Tick<'_, '_>) {
    let m = t.mob();
    if m.using_item >= 0 {
        m.using_item += 1;
        // `onUseTick` sees the ticks used before this one.
        let used = m.using_item - 1;
        // `ItemStack.onUseTick`: a kinetic weapon damages, other items tick themselves.
        if Game::mob_holds_kinetic(t.mob_ref()) {
            Game::spear_mob_use_tick(t, used);
        } else {
            crossbow_use_tick(t, used);
        }
    }
}

fn holds_spear(t: &Tick<'_, '_>) -> bool {
    Game::mob_holds_kinetic(t.mob_ref())
}

fn spear_target(t: &Tick<'_, '_>) -> Option<EntityId> {
    brain_ref(t).entity(M::AttackTarget)
}

fn spear_able(t: &Tick<'_, '_>) -> bool {
    spear_target(t).is_some() && holds_spear(t)
}

// --- Behaviours -------------------------------------------------------------------------------

/// Synched data: immunity (16); piglins also baby (17), charging (18), dancing (19).
pub fn encode(w: &mut DataWriter<'_>, m: &MobData) {
    let s = state(m);
    w.boolean(16, s.immune_to_zombification, false);
    if m.kind == Kind::Piglin {
        w.boolean(17, m.baby, false);
        w.boolean(18, s.charging_crossbow, false);
        w.boolean(19, s.dancing, false);
    }
}

pub fn save(m: &MobData, out: &mut Compound) {
    let s = state(m);
    out.insert("IsImmuneToZombification", s.immune_to_zombification);
    out.insert("TimeInOverworld", s.time_in_overworld);
    if m.kind == Kind::Piglin {
        out.insert("IsBaby", m.baby);
        out.insert("CannotHunt", s.cannot_hunt);
        let items: Vec<Tag> = s
            .inventory
            .iter()
            .filter(|i| !i.is_empty())
            .map(|i| Tag::Compound(crate::inventory::stack_to_nbt(i)))
            .collect();
        out.insert("Inventory", List(items));
    }
}

pub fn load(m: &mut MobData, tag: &Compound) {
    m.can_pick_up_loot = tag.get_bool_or("CanPickUpLoot", true);
    let baby = tag.get_bool_or("IsBaby", false);
    {
        let s = state_mut(m);
        s.immune_to_zombification = tag.get_bool_or("IsImmuneToZombification", false);
        s.time_in_overworld = nbt_int(tag, "TimeInOverworld", 0);
        s.cannot_hunt = tag.get_bool_or("CannotHunt", false);
        *s.inventory = vec![ItemStack::default(); 8];
    }
    if m.kind == Kind::Piglin {
        m.baby = baby;
        if let Some(Tag::List(l)) = tag.get("Inventory") {
            for t in &l.0 {
                if let Tag::Compound(c) = t {
                    let stack = crate::inventory::stack_from_nbt(c);
                    let _ = add_to_inventory(m, stack);
                }
            }
        }
        apply_baby_speed(m);
    }
}
