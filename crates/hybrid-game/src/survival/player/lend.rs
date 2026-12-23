//! The world lent to the players' ticks: while plugins listen to a player's damage events, or a
//! data pack enchantment asks the player's entity itself, its entity store and data are out
//! during its tick and go back in while such an event fires or such a condition is tested.

use crate::hooks::EventKind;
use hybrid_data::names;
use hybrid_world::entity::{EntityId, EntityMut, EntityStore};

use super::Env;
use crate::hooks::stat_events::StatEventsExt as _;
use crate::state::PlayerData;

pub use crate::state::context::lend::{LendSpares, PlayerLend};

impl LendSpares {
    /// Empty places.
    pub fn new() -> LendSpares {
        LendSpares {
            player: Box::new(PlayerData::placeholder()),
            store: Box::default(),
        }
    }
}

impl Default for LendSpares {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> PlayerLend<'a> {
    /// The world of `level` (`None`: only the entities) with its entities lent out to
    /// `entities`. `spares` are kept from call to call while `hooks` listen to one of the
    /// player's [`lends`] events or an enchantment of `data` asks the player's entity itself
    /// (made here when missing), else dropped.
    pub fn new(
        data: Option<&hybrid_gamedata::GameData>,
        level: Option<&'a crate::state::Level>,
        entities: &'a mut crate::state::Entities,
        hooks: &dyn crate::hooks::GameHooks,
        spares: &'a mut Option<LendSpares>,
    ) -> Self {
        if !lends(hooks) && !data.is_some_and(|d| d.enchants.player_reads_world) {
            *spares = None;
        } else if spares.is_none() {
            *spares = Some(LendSpares::new());
        }
        PlayerLend {
            level,
            entities,
            spares,
            out: None,
        }
    }

    /// The entities, between the players' ticks.
    pub fn entities(&mut self) -> &mut crate::state::Entities {
        self.entities
    }
}

/// The event kinds a player fires while its entity store and data are out ([`PlayerLend`]):
/// its hurt, death and drops, knockback and velocity, the durability of its armour and
/// shield, its effects, food, burning, experience and pose, its statistics, jumps, swimming
/// and gliding, air, portals, the blocks it is inside and the powder snow it melts. Every site of these events goes
/// through [`event_world`]; while a plugin listens to one of them the players' entity stores
/// and data go out and come back for each such event.
fn lent_kinds() -> impl Iterator<Item = EventKind> {
    use crate::gameplay_actions::{action, kind_of};
    [
        EventKind::EntityDamage,
        EventKind::EntityResurrect,
        EventKind::PlayerDeath,
        EventKind::EntityDrops,
        EventKind::EntityRegainHealth,
        EventKind::EntityExhaustion,
        EventKind::PlayerLevelChange,
        EventKind::ItemDamage,
        EventKind::ItemBreak,
        EventKind::EntityPotionEffect,
        EventKind::PlayerFoodLevelChange,
        EventKind::EntityCombust,
        EventKind::PlayerStatistic,
        EventKind::EntityToggle,
        EventKind::EntityPortalReady,
        EventKind::EntityPortalEnter,
        EventKind::EntityChangeBlock,
    ]
    .into_iter()
    .chain(
        [
            action::KNOCKBACK,
            action::PLAYER_VELOCITY,
            action::EFFECT_TICK,
            action::POSE_CHANGE,
            action::PLAYER_JUMP,
            action::AIR_CHANGE,
            action::INSIDE_BLOCK,
        ]
        .map(kind_of),
    )
}

/// Whether `hooks` listen to an event of a player that [`PlayerLend`] lends the world to
/// ([`lent_kinds`]).
pub fn lends(hooks: &dyn crate::hooks::GameHooks) -> bool {
    lent_kinds().any(|kind| hooks.wants(kind))
}

/// Runs `f` on the player `id` of `entities` with the world lent to the player's events as
/// in the players' own ticks ([`PlayerLend`], [`with_player`]): for a hurt or an effect from
/// outside its tick (a mob's or another player's hit, a command), so the plugins' events of
/// it read the player in the world. `level` holds the blocks (`None`: the level of
/// [`Env::hook_world`], if any); `spares` are the caller's to keep between calls (`&mut None`
/// where hurts are rare). `None` when the player is gone.
pub fn lend_player<R>(
    level: Option<&crate::state::Level>,
    entities: &mut crate::state::Entities,
    env: &mut Env<'_>,
    spares: &mut Option<LendSpares>,
    id: EntityId,
    f: impl FnOnce(&mut EntityMut<'_>, &mut PlayerData, &mut Env<'_>) -> R,
) -> Option<R> {
    let level = level.or(env.hook_world.level);
    let mut lend = PlayerLend::new(env.data, level, entities, env.hooks, spares);
    let mut env = env.with_lend(&mut lend);
    with_player(&mut env, id, f)
}

/// Runs `f` on the player `id` of the world lent to `env` ([`Env::lend`]; `None` without one
/// or when the player is gone). While plugins listen, the player's entity store and data are
/// out during `f` ([`PlayerLend`]).
pub fn with_player<R>(
    env: &mut Env<'_>,
    id: EntityId,
    f: impl FnOnce(&mut EntityMut<'_>, &mut PlayerData, &mut Env<'_>) -> R,
) -> Option<R> {
    let lend = env.lend.take()?;
    let row = lend.entities.player_row(id);
    let spares = match row {
        Some(row) if lend.entities.player_at_row_mut(row).is_some() => lend.spares.take(),
        _ => None,
    };
    let (Some(row), Some(mut spares)) = (row, spares) else {
        let r = lend
            .entities
            .player_entity_mut(id)
            .map(|(mut entity, data)| f(&mut entity, data, env));
        env.lend = Some(lend);
        return r;
    };
    // The store and the data go out; their spares hold the places.
    std::mem::swap(&mut lend.entities.store, &mut *spares.store);
    if let Some(slot) = lend.entities.player_at_row_mut(row) {
        std::mem::swap(slot, &mut *spares.player);
    }
    lend.out = Some(row);
    env.lend = Some(lend);
    let r = spares
        .store
        .get_mut(id)
        .map(|mut entity| f(&mut entity, &mut spares.player, env));
    #[allow(clippy::expect_used, reason = "the lend was put back into `env` above")]
    let lend = env.lend.take().expect("the lend is given back");
    lend.out = None;
    if let Some(slot) = lend.entities.player_at_row_mut(row) {
        std::mem::swap(slot, &mut *spares.player);
    }
    std::mem::swap(&mut lend.entities.store, &mut *spares.store);
    *lend.spares = Some(spares);
    env.lend = Some(lend);
    r
}

/// Runs `f` with the whole world while the ticking player's store and data are back in it
/// ([`with_player`]); `None` for `f` when nothing is lent.
pub(crate) fn lend_world<R>(
    env: &mut Env<'_>,
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    f: impl FnOnce(Option<crate::hooks::DamageWorld<'_>>) -> R,
) -> R {
    let Some(lend) = env.lend.as_deref_mut() else {
        return f(None);
    };
    let Some(row) = lend.out else {
        return f(None);
    };
    entity.swap_store(&mut lend.entities.store);
    if let Some(slot) = lend.entities.player_at_row_mut(row) {
        std::mem::swap(slot, player);
    }
    let r = f(Some(crate::hooks::DamageWorld::Split(
        lend.level,
        lend.entities,
    )));
    if let Some(slot) = lend.entities.player_at_row_mut(row) {
        std::mem::swap(slot, player);
    }
    entity.swap_store(&mut lend.entities.store);
    r
}

/// Whether the ticking player's store and data can go back ([`lend_world`]).
pub(crate) fn is_lent(env: &Env<'_>) -> bool {
    env.lend.as_ref().is_some_and(|l| l.out.is_some())
}

/// Runs `f` with the hooks and what plugins may read during an event of the ticking player:
/// the whole world with the player while it is lent ([`lend_world`]), else
/// [`Env::hook_world`].
pub fn event_world<R>(
    env: &mut Env<'_>,
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    f: impl FnOnce(&dyn crate::hooks::GameHooks, crate::hooks::HookWorld<'_>) -> R,
) -> R {
    let (hooks, world) = (env.hooks, env.hook_world);
    lend_world(env, entity, player, |lent| {
        f(hooks, lent.as_ref().map_or(world, |w| w.read()))
    })
}

/// [`event_world`] while `hooks` listen to event kind `kind` (`kind_of` for an action), else
/// `idle` without moving anything.
pub(crate) fn event_world_if<R>(
    env: &mut Env<'_>,
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    kind: crate::hooks::EventKind,
    idle: R,
    f: impl FnOnce(&dyn crate::hooks::GameHooks, crate::hooks::HookWorld<'_>) -> R,
) -> R {
    if env.hooks.wants(kind) {
        event_world(env, entity, player, f)
    } else {
        idle
    }
}

/// Bukkit's `EntityRegainHealthEvent` of a ticking player (the world lent with it,
/// [`event_world`]): the amount to heal, `None` when cancelled.
pub fn regain(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    amount: f32,
    reason: (u32, bool),
) -> Option<f32> {
    if !crate::hook_events::wants_regain(env.hooks) {
        return Some(amount);
    }
    let uuid = entity.as_ref().uuid();
    event_world(env, entity, player, |hooks, world| {
        crate::hook_events::regain(
            hooks,
            world,
            uuid,
            names::entity_type::PLAYER,
            amount,
            reason,
        )
    })
}

/// `causeFoodExhaustion` of a ticking player with Bukkit's `EntityExhaustionEvent` at once (the
/// world lent with it, [`event_world`]), as Paper fires it.
pub(super) fn exhaust_now(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    amount: f32,
    reason: u32,
) {
    if player.survival.abilities.invulnerable {
        return;
    }
    let amount = if env.hooks.wants(EventKind::EntityExhaustion) {
        let uuid = entity.as_ref().uuid();
        event_world(env, entity, player, |hooks, world| {
            crate::gameplay_events::exhaustion(hooks, world, uuid, reason, amount)
        })
    } else {
        Some(amount)
    };
    if let Some(amount) = amount {
        player.survival.food.add_exhaustion(amount);
    }
}

/// [`crate::durability::change`] of `stack`, an item of a ticking or hurt player, with
/// Bukkit's `PlayerItemDamageEvent` (the world lent with it, [`event_world`]): the durability
/// to lose. `stack` is a copy while a plugin listens, so the player's own data can go back.
pub(crate) fn item_damage(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    stack: &crate::item::ItemStack,
    amount: i32,
    infinite: bool,
) -> i32 {
    let n = crate::durability::change(env.data, stack, amount, infinite, env.random);
    if !env.hooks.wants(EventKind::ItemDamage)
        || !crate::durability::fires_damage_event(stack, amount, infinite)
    {
        return n;
    }
    let uuid = entity.as_ref().uuid();
    event_world(env, entity, player, |hooks, world| {
        let owner = crate::gameplay_events::ItemOwner::player(hooks, world, uuid);
        crate::gameplay_events::item_damage(Some(owner), stack, n, amount)
    })
}

/// Sets the damage of the item in slot `index` of a ticking or hurt player to `damage`
/// ([`crate::advancements::view::apply_damage`]), then Bukkit's `PlayerItemBreakEvent` of the
/// stack as it was when it broke (the world lent with it, [`event_world`]). Returns whether it
/// broke.
pub(super) fn apply_item_damage(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    index: usize,
    slot: crate::item::EquipmentSlot,
    damage: i32,
) -> bool {
    let listen = env.hooks.wants(EventKind::ItemBreak);
    let Some(stack) = player.inventory.get_mut(index) else {
        return false;
    };
    let before = (damage >= crate::item::max_damage(stack)).then(|| stack.clone());
    let broke = crate::advancements::view::apply_damage(
        Some(&mut player.advancements),
        Some(&mut player.stats),
        stack,
        damage,
    );
    if broke && let Some(before) = before {
        remove_broken_modifiers(env.data, player, &before, slot);
        if !listen {
            return true;
        }
        let uuid = entity.as_ref().uuid();
        event_world(env, entity, player, |hooks, world| {
            let owner = crate::gameplay_events::ItemOwner::player(hooks, world, uuid);
            crate::gameplay_events::item_break(owner, &before);
        });
    }
    broke
}

/// `LivingEntity.onEquippedItemBroken` removes the broken item's modifiers before
/// `getDamageAfterArmorAbsorb` reads armour and toughness for this hit.
fn remove_broken_modifiers(
    data: Option<&hybrid_gamedata::GameData>,
    player: &mut PlayerData,
    stack: &crate::item::ItemStack,
    slot: crate::item::EquipmentSlot,
) {
    let active = &mut player.survival.equipment_modifiers;
    let mut list = Vec::new();
    for (i, a) in hybrid_data::entity::ATTRIBUTES.iter().enumerate() {
        let Ok(id) = u8::try_from(i) else {
            break;
        };
        let attribute = crate::status::attribute::Attribute(id);
        if active.of(attribute).next().is_none() {
            continue;
        }
        crate::item::attribute_modifier_ids(data, stack, slot, a.name, &mut list);
        for (key, _, _) in list.drain(..) {
            active.remove(attribute, &key);
        }
    }
    player.survival.equipment_dirty |= active.is_dirty();
}

/// Bukkit's `PlayerStatisticIncrementEvent` of a ticking player's increases so far, at once
/// (the world lent with it, [`event_world`]).
pub(super) fn fire_stats(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) {
    let Some(mut events) = player
        .stats
        .prepare_new(crate::hooks::stat_events::listened(env.hooks))
    else {
        return;
    };
    let uuid = entity.as_ref().uuid();
    event_world(env, entity, player, |hooks, world| {
        events.fire(hooks, world, uuid);
    });
    player.stats.apply_new(events);
}

/// The player leaves its world ([`crate::state::Entities::despawn_player`]): the ids of the
/// entities it remembers there may belong to others in the next world. Its attackers stay
/// remembered by UUID (`EntityReference`) and are found again where the player is
/// ([`forget_last_hurt_by_mob`]). `lastHurtMob` and the spear's hits only matter to entities
/// that see the player (pets, the spear's targets), so they are forgotten.
pub fn left_world(s: &mut crate::state::survival::player::Survival, store: &EntityStore) {
    let uuid_of = |by: Option<EntityId>| by.and_then(|by| store.get(by)).map(|e| e.uuid());
    if let Some((by, _)) = &mut s.last_hurt_by_mob {
        if s.last_hurt_by_mob_uuid == 0 {
            s.last_hurt_by_mob_uuid = uuid_of(*by).unwrap_or(0);
        }
        *by = None;
    }
    if let Some((by, _)) = &mut s.last_hurt_by_player {
        if s.last_hurt_by_player_uuid == 0 {
            s.last_hurt_by_player_uuid = uuid_of(*by).unwrap_or(0);
        }
        *by = None;
    }
    s.last_hurt_mob = None;
    s.stabbed.clear();
}

/// The id in `store` of an attacker remembered as `by` with `uuid`: `by` while it is still
/// there, else the entity with the UUID (`EntityReference.getEntity` after the entity was
/// removed, or after the player came from another world).
fn find_attacker(store: &EntityStore, by: Option<EntityId>, uuid: u128) -> Option<EntityId> {
    match by {
        Some(by) if store.contains(by) => Some(by),
        _ if uuid != 0 => store.by_uuid(uuid),
        _ => by,
    }
}

/// `baseTick`'s check of `getLastHurtByMob` for player `id`, run before its tick: the mob is
/// forgotten when it is dead or hit more than 100 ticks ago, but only while it is found
/// (Vanilla's reference to a mob that is gone stays, and is saved). `counted` is whether the
/// tick counts the player's ticks up before Vanilla's check. The remembered attackers are found
/// first by UUID where their ids no longer hold ([`find_attacker`]), then as the same player in
/// another world ([`find_elsewhere`]).
pub fn forget_last_hurt_by_mob(entities: &mut crate::state::Entities, id: EntityId, counted: bool) {
    let Some(s) = entities.player(id).map(|p| &p.survival) else {
        return;
    };
    let (mob, player) = (s.last_hurt_by_mob, s.last_hurt_by_player);
    let (mob_uuid, player_uuid) = (s.last_hurt_by_mob_uuid, s.last_hurt_by_player_uuid);
    let (mut mob_life, player_life) = s.last_hurt_by_lives;
    let age = |at: i32| {
        s.tick_count
            .wrapping_add(i32::from(counted))
            .wrapping_sub(at)
    };
    let store = &entities.store;
    let mut mob = mob.map(|(by, at)| (find_attacker(store, by, mob_uuid), at));
    // `EntityReference.getEntity`: a dead player that `tickDeath` removed is not found until
    // it respawns, then by its UUID.
    let player_uuid = match player {
        Some((Some(by), _)) if player_uuid == 0 => store.get(by).map_or(0, |e| e.uuid()),
        _ => player_uuid,
    };
    let removed = |by| entities.player(by).is_some_and(|p| p.survival.removed);
    let player = player.map(|(by, at)| {
        let by = find_attacker(store, by, player_uuid).filter(|&by| !removed(by));
        (by, at)
    });
    let elsewhere = &entities.elsewhere;
    let player_world = player
        .and_then(|(by, _)| find_elsewhere(elsewhere, by, player_uuid, player_life))
        .map(|r| r.world);
    let mut mob_world = None;
    if let Some((by, at)) = mob {
        let old = age(at) > 100;
        match find_elsewhere(elsewhere, by, mob_uuid, mob_life) {
            // Found, the same check as here.
            Some(r) if !r.alive || old => mob = None,
            Some(r) => mob_world = Some(r.world),
            // Once it could not be forgotten for its age, only its UUID is left to find it
            // by: not looked for again in other worlds.
            None if old => mob_life = 0,
            None => {}
        }
    }
    if let Some(p) = entities.player_mut(id) {
        let s = &mut p.survival;
        s.last_hurt_by_mob = mob;
        s.last_hurt_by_player = player;
        s.last_hurt_by_player_uuid = player_uuid;
        s.last_hurt_by_lives.0 = mob_life;
        s.last_hurt_by_elsewhere = (mob_world, player_world);
    }
    let Some((Some(by), at)) = mob else {
        return;
    };
    let alive = if let Some(p) = entities.player(by) {
        !p.survival.is_dead_or_dying()
    } else if let Some(m) = entities.mob(by) {
        // A removed mob is gone (Vanilla's lookup no longer finds it), a dying one is not.
        if m.removed {
            return;
        }
        m.health > 0.0
    } else if entities.store.contains(by) {
        true
    } else {
        return;
    };
    if let Some(p) = entities.player_mut(id) {
        let s = &mut p.survival;
        if !alive
            || s.tick_count
                .wrapping_add(i32::from(counted))
                .wrapping_sub(at)
                > 100
        {
            s.last_hurt_by_mob = None;
        }
    }
}

/// An attacker not found in the player's world (`by` is `None`) as the same player object in
/// another world (`life`, [`crate::state::presence::life`]): `EntityReference.getEntity` still has it
/// while it neither left the server nor respawned.
fn find_elsewhere(
    elsewhere: &crate::state::presence::Elsewhere,
    by: Option<EntityId>,
    uuid: u128,
    life: u64,
) -> Option<crate::state::presence::RemotePlayer> {
    if by.is_some() || uuid == 0 || life == 0 {
        return None;
    }
    elsewhere.find(uuid).filter(|r| r.life() == life)
}

#[cfg(test)]
mod reductions_tests;
#[cfg(test)]
mod tests;
