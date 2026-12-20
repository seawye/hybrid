//! Hook points of the built-in events: food level,
//! regained health, combustion, bow shots, blocks changed by entities and splash potions. The
//! hooks name them by their kind. Each helper asks [`GameHooks::wants`] first, so nothing
//! is built while no plugin listens.

use crate::hooks::EventKind;
pub use crate::hooks::codes::{combust_cause, regain_reason};
use hybrid_base::BlockPos;
use hybrid_data::block::BlockState;
use hybrid_data::names;

use crate::hooks::{Event, GameHooks, HookWorld, item_snbt};
use crate::item::ItemStack;

/// Whether a plugin listens to `PLAYER_FOOD_LEVEL_CHANGE`.
pub fn wants_food(hooks: &dyn GameHooks) -> bool {
    hooks.wants(EventKind::PlayerFoodLevelChange)
}

/// `CraftEventFactory.callFoodLevelChangeEvent`: a player's food level is about to become
/// `level` (`item`: the food eaten). The level to set, `None` when cancelled; `Some(level)`
/// while no plugin listens.
pub fn food_level(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    player: u128,
    level: i32,
    item: Option<&ItemStack>,
) -> Option<i32> {
    if !wants_food(hooks) {
        return Some(level);
    }
    let mut ev = Event {
        entity: player,
        entity_type: names::entity_type::PLAYER.to_owned(),
        value: i64::from(level),
        item: item.map(item_snbt).unwrap_or_default(),
        ..Event::new(EventKind::PlayerFoodLevelChange)
    };
    hooks.event(world, &mut ev);
    (!ev.cancelled).then(|| i32::try_from(ev.value.clamp(0, i64::from(i32::MAX))).unwrap_or(0))
}

/// Whether a plugin listens to `ENTITY_REGAIN_HEALTH`.
pub fn wants_regain(hooks: &dyn GameHooks) -> bool {
    hooks.wants(EventKind::EntityRegainHealth)
}

/// `EntityRegainHealthEvent`: `entity` is about to regain `amount` for `reason`
/// ([`regain_reason`]). The amount to heal, `None` when cancelled.
pub fn regain(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    entity: u128,
    entity_type: &str,
    amount: f32,
    (reason, fast): (u32, bool),
) -> Option<f32> {
    if !wants_regain(hooks) {
        return Some(amount);
    }
    let mut ev = Event {
        entity,
        entity_type: entity_type.to_owned(),
        amount: f64::from(amount),
        cause: reason,
        value: i64::from(fast),
        ..Event::new(EventKind::EntityRegainHealth)
    };
    hooks.event(world, &mut ev);
    #[allow(clippy::cast_possible_truncation, reason = "health is f32")]
    (!ev.cancelled).then_some(ev.amount as f32)
}

/// [`regain`] for the entity `id` of `entities` (the world of `level` lent to the plugins).
pub fn regain_of(
    level: &crate::state::Level,
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    amount: f32,
    reason: u32,
) -> Option<f32> {
    let Some(hooks) = entities.hooks_for(EventKind::EntityRegainHealth) else {
        return Some(amount);
    };
    let Some((uuid, kind)) = entities.store.get(id).map(|e| (e.uuid(), e.kind().name())) else {
        return Some(amount);
    };
    regain(
        &*hooks,
        HookWorld::split(level, entities),
        uuid,
        kind,
        amount,
        (reason, false),
    )
}

/// What sets an entity on fire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combuster {
    /// Neither a block nor an entity (sunlight, lightning).
    Other,
    /// An entity (UUID).
    Entity(u128),
    /// A block.
    Block(BlockPos),
}

impl Combuster {
    /// The entity `id` of `entities` (none or gone: [`Combuster::Other`]).
    pub fn of(
        entities: &crate::state::Entities,
        id: Option<hybrid_world::entity::EntityId>,
    ) -> Combuster {
        id.and_then(|id| entities.store.get(id))
            .map_or(Combuster::Other, |e| Combuster::Entity(e.uuid()))
    }
}

/// Whether a plugin listens to `ENTITY_COMBUST`.
pub fn wants_combust(hooks: &dyn GameHooks) -> bool {
    hooks.wants(EventKind::EntityCombust)
}

/// `EntityCombustEvent` (and its by-entity and by-block forms): `entity` is about to burn for
/// `seconds`. The seconds to burn, `None` when cancelled.
pub fn combust(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    entity: u128,
    entity_type: &str,
    seconds: f32,
    by: Combuster,
) -> Option<f32> {
    if !wants_combust(hooks) {
        return Some(seconds);
    }
    let (cause, other, pos) = match by {
        Combuster::Other => (combust_cause::OTHER, 0, BlockPos::new(0, 0, 0)),
        Combuster::Entity(id) => (combust_cause::ENTITY, id, BlockPos::new(0, 0, 0)),
        Combuster::Block(pos) => (combust_cause::BLOCK, 0, pos),
    };
    let mut ev = Event {
        entity,
        entity_type: entity_type.to_owned(),
        amount: f64::from(seconds),
        cause,
        other,
        pos,
        ..Event::new(EventKind::EntityCombust)
    };
    hooks.event(world, &mut ev);
    #[allow(clippy::cast_possible_truncation, reason = "seconds of fire are f32")]
    (!ev.cancelled).then_some(ev.amount as f32)
}

/// [`combust`] in ticks (`igniteForTicks`): the ticks to burn (`Mth.floor` of the seconds a
/// plugin set), `None` when cancelled.
pub fn combust_ticks(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    entity: (u128, &str),
    ticks: i32,
    by: Combuster,
) -> Option<i32> {
    if !wants_combust(hooks) {
        return Some(ticks);
    }
    #[allow(clippy::cast_precision_loss, reason = "fire ticks are small")]
    let seconds = ticks as f32 / 20.0;
    #[allow(clippy::cast_possible_truncation, reason = "`Mth.floor(seconds * 20)`")]
    combust(hooks, world, entity.0, entity.1, seconds, by).map(|s| (s * 20.0).floor() as i32)
}

/// [`combust_ticks`] of the entity `id` of `entities` (with `level` when the caller has it).
pub fn combust_of(
    level: Option<&crate::state::Level>,
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    ticks: i32,
    by: Combuster,
) -> Option<i32> {
    let Some(hooks) = entities.hooks_for(EventKind::EntityCombust) else {
        return Some(ticks);
    };
    let Some((uuid, kind)) = entities.store.get(id).map(|e| (e.uuid(), e.kind().name())) else {
        return Some(ticks);
    };
    let world = match level {
        Some(level) => HookWorld::split(level, entities),
        None => HookWorld::entities(entities),
    };
    combust_ticks(&*hooks, world, (uuid, kind), ticks, by)
}

/// A bow or crossbow shot about to happen ([`shoot_bow`]).
#[derive(Debug)]
pub struct BowShot<'a> {
    /// The shooter and its type.
    pub shooter: (u128, &'a str),
    /// The bow or crossbow.
    pub bow: &'a ItemStack,
    /// The ammunition.
    pub consumable: &'a ItemStack,
    /// The arrow or firework rocket and its type before spawning.
    pub projectile: (u128, &'a str),
    /// `crate::hooks::codes::hand`.
    pub hand: u32,
    /// A bow's draw (0 to 1) or a crossbow's projectile speed.
    pub force: f32,
}

/// Whether a plugin listens to `ENTITY_SHOOT_BOW`.
pub fn wants_shoot_bow(hooks: &dyn GameHooks) -> bool {
    hooks.wants(EventKind::EntityShootBow)
}

/// `EntityShootBowEvent`: cancellation stops this projectile and the rest of the volley.
/// A crossbow keeps its charge only if no projectile has fired.
pub fn shoot_bow(hooks: &dyn GameHooks, world: HookWorld<'_>, shot: &BowShot<'_>) -> bool {
    if !wants_shoot_bow(hooks) {
        return true;
    }
    let mut ev = Event {
        entity: shot.shooter.0,
        entity_type: shot.shooter.1.to_owned(),
        item: item_snbt(shot.bow),
        other_item: item_snbt(shot.consumable),
        other: shot.projectile.0,
        other_type: shot.projectile.1.to_owned(),
        cause: shot.hand,
        amount: f64::from(shot.force),
        ..Event::new(EventKind::EntityShootBow)
    };
    hooks.event(world, &mut ev);
    !ev.cancelled
}

/// Bukkit's `EntityShootBowEvent` of `shooter` firing `weapon` (the hand that holds it, the
/// main hand otherwise): whether the shot goes on.
pub fn shoot_bow_of(
    ents: &crate::state::Entities,
    shooter: hybrid_world::entity::EntityId,
    weapon: &ItemStack,
    ammo: &ItemStack,
    projectile: (u128, &str),
    force: f32,
) -> bool {
    use crate::item::EquipmentSlot;
    let Some(hooks) = ents.hooks_for(EventKind::EntityShootBow) else {
        return true;
    };
    let Some((uuid, kind)) = ents.store.get(shooter).map(|e| (e.uuid(), e.kind().name())) else {
        return true;
    };
    let off = if let Some(p) = ents.player(shooter) {
        p.inventory.offhand.item == weapon.item && p.inventory.selected_item().item != weapon.item
    } else {
        ents.mob(shooter).is_some_and(|m| {
            m.equipment.get(EquipmentSlot::OffHand).item == weapon.item
                && m.equipment.get(EquipmentSlot::MainHand).item != weapon.item
        })
    };
    let shot = BowShot {
        shooter: (uuid, kind),
        bow: weapon,
        consumable: ammo,
        projectile,
        hand: if off {
            crate::hooks::codes::hand::OFF
        } else {
            crate::hooks::codes::hand::MAIN
        },
        force,
    };
    shoot_bow(&*hooks, HookWorld::entities(ents), &shot)
}

/// Whether a plugin listens to `ENTITY_CHANGE_BLOCK`.
pub fn wants_change_block(hooks: &dyn GameHooks) -> bool {
    hooks.wants(EventKind::EntityChangeBlock)
}

/// `EntityChangeBlockEvent`: whether `entity` may set the block at `pos` to `state`.
pub fn change_block(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    entity: (u128, &str),
    pos: BlockPos,
    state: BlockState,
) -> bool {
    if !wants_change_block(hooks) {
        return true;
    }
    let mut ev = Event {
        entity: entity.0,
        entity_type: entity.1.to_owned(),
        pos,
        state: Some(state),
        ..Event::new(EventKind::EntityChangeBlock)
    };
    hooks.event(world, &mut ev);
    !ev.cancelled
}

/// [`change_block`] of the entity `id` of `entities` (the world of `level` lent to the
/// plugins).
pub fn change_block_of(
    level: &crate::state::Level,
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    pos: BlockPos,
    state: BlockState,
) -> bool {
    let Some(hooks) = entities.hooks_for(EventKind::EntityChangeBlock) else {
        return true;
    };
    let Some((uuid, kind)) = entities.store.get(id).map(|e| (e.uuid(), e.kind().name())) else {
        return true;
    };
    change_block(
        &*hooks,
        HookWorld::split(level, entities),
        (uuid, kind),
        pos,
        state,
    )
}

/// [`change_block`] of the entity `id` of a whole `level`.
pub fn change_block_in(
    level: &crate::state::Level,
    id: hybrid_world::entity::EntityId,
    pos: BlockPos,
    state: BlockState,
) -> bool {
    let Some(hooks) = level.hooks_for(EventKind::EntityChangeBlock) else {
        return true;
    };
    let Some((uuid, kind)) = level
        .entities
        .store
        .get(id)
        .map(|e| (e.uuid(), e.kind().name()))
    else {
        return true;
    };
    change_block(&*hooks, HookWorld::of(level), (uuid, kind), pos, state)
}

/// Whether a plugin listens to `POTION_SPLASH`.
pub fn wants_potion_splash(hooks: &dyn GameHooks) -> bool {
    hooks.wants(EventKind::PotionSplash)
}

/// `PotionSplashEvent`: the entities in reach with their intensities. The intensities to
/// apply (those a plugin set to 0 or less are left out), `None` when cancelled.
pub fn potion_splash(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    potion: u128,
    thrower: u128,
    affected: Vec<(u128, f64)>,
) -> Option<Vec<(u128, f64)>> {
    affected_event(
        EventKind::PotionSplash,
        hooks,
        world,
        (potion, thrower),
        affected,
    )
}

/// `AreaEffectCloudApplyEvent`: the living entities the cloud `cloud` of `owner` is about to
/// affect (intensity 1 each). Those to affect (a plugin leaves one out with 0), `None` when
/// cancelled.
pub fn area_effect_cloud_apply(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    cloud: u128,
    owner: u128,
    affected: Vec<u128>,
) -> Option<Vec<u128>> {
    let affected = affected.into_iter().map(|id| (id, 1.0)).collect();
    let kept = affected_event(
        EventKind::AreaEffectCloudApply,
        hooks,
        world,
        (cloud, owner),
        affected,
    )?;
    Some(kept.into_iter().map(|(id, _)| id).collect())
}

/// The event of `kind` with the entities in reach of `source` (the potion or cloud and its
/// owner) and their intensities as `uuid=intensity;...`: the kept ones, `None` when cancelled.
fn affected_event(
    kind: EventKind,
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    (potion, thrower): (u128, u128),
    affected: Vec<(u128, f64)>,
) -> Option<Vec<(u128, f64)>> {
    use std::fmt::Write as _;
    if !hooks.wants(kind) {
        return Some(affected);
    }
    let mut text = String::new();
    for (id, intensity) in &affected {
        if !text.is_empty() {
            text.push(';');
        }
        let _ = write!(text, "{id:032x}={intensity}");
    }
    let mut ev = Event {
        entity: potion,
        other: thrower,
        text,
        ..Event::new(kind)
    };
    hooks.event(world, &mut ev);
    if ev.cancelled {
        return None;
    }
    let Some(new) = ev.text_out else {
        return Some(affected);
    };
    let changed = new
        .as_str()
        .split(';')
        .filter_map(|entry| {
            let (id, intensity) = entry.split_once('=')?;
            let id = u128::from_str_radix(id.trim(), 16).ok()?;
            let intensity = intensity.trim().parse::<f64>().ok()?;
            (intensity > 0.0).then_some((id, intensity.min(1.0)))
        })
        .collect();
    Some(changed)
}

/// Bukkit's `EntityDropItemEvent`: `dropper` (UUID and type) drops the stack of the item entity
/// `item`, made but not yet in the world. Whether it may join the world; the caller removes it
/// again when not (the stack is not dropped, as on Paper).
pub fn entity_drop_item(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    (dropper, kind): (u128, hybrid_data::entity::EntityTypeId),
    item: u128,
    stack: hybrid_data::item::ItemId,
) -> bool {
    let mut ev = Event {
        entity: dropper,
        entity_type: kind.name().to_owned(),
        other: item,
        other_type: names::entity_type::ITEM.to_owned(),
        key: stack.name().to_owned(),
        ..Event::new(EventKind::EntityDropItem)
    };
    hooks.event(world, &mut ev);
    !ev.cancelled
}
