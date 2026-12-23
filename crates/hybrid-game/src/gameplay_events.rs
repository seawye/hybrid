//! Hook points of the gameplay events: exhaustion, item
//! durability, mending, experience levels, toggles, item entities and spawning. The hooks name
//! them by their kind. Each helper asks [`GameHooks::wants`] first, so nothing is built
//! while no plugin listens.

use crate::hooks::EventKind;
use crate::hooks::stat_events::StatEventsExt as _;
use crate::hooks::{Event, GameHooks, HookWorld, Place, item_snbt};
use crate::item::ItemStack;
use hybrid_data::names;

pub use crate::hooks::codes::{exhaustion_reason, toggle_kind};

/// `EntityExhaustionEvent`: `player` is about to get `amount` exhaustion for `reason`
/// ([`exhaustion_reason`]). The exhaustion to add, `None` when cancelled.
pub fn exhaustion(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    player: u128,
    reason: u32,
    amount: f32,
) -> Option<f32> {
    if !hooks.wants(EventKind::EntityExhaustion) {
        return Some(amount);
    }
    let mut ev = Event {
        entity: player,
        entity_type: names::entity_type::PLAYER.to_owned(),
        cause: reason,
        amount: f64::from(amount),
        ..Event::new(EventKind::EntityExhaustion)
    };
    hooks.event(world, &mut ev);
    #[allow(clippy::cast_possible_truncation, reason = "exhaustion is f32")]
    (!ev.cancelled).then_some((ev.amount as f32).max(0.0))
}

/// The entity whose item loses durability, for the item events.
#[derive(Clone, Copy)]
pub struct ItemOwner<'a> {
    /// The hooks.
    pub hooks: &'a dyn GameHooks,
    /// What plugins may read meanwhile.
    pub world: HookWorld<'a>,
    /// The entity.
    pub uuid: u128,
    /// Its type, e.g. `minecraft:player`.
    pub kind: &'a str,
}

impl std::fmt::Debug for ItemOwner<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ItemOwner")
            .field("uuid", &self.uuid)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl<'a> ItemOwner<'a> {
    /// A player.
    pub fn player(hooks: &'a dyn GameHooks, world: HookWorld<'a>, uuid: u128) -> Self {
        ItemOwner {
            hooks,
            world,
            uuid,
            kind: names::entity_type::PLAYER,
        }
    }

    /// The entity `id` of `entities`; `None` while no plugin listens to the item events.
    /// Plugins read the entities from `entities`, which may be out of `world`'s level (the
    /// actions and ticks lend them), so the owner and the others are found in its events.
    pub fn of(
        entities: &'a crate::state::Entities,
        hooks: &'a dyn GameHooks,
        world: HookWorld<'a>,
        id: hybrid_world::entity::EntityId,
    ) -> Option<Self> {
        if !wants_item(hooks) {
            return None;
        }
        let e = entities.store.get(id)?;
        Some(ItemOwner {
            hooks,
            world: HookWorld {
                entities: Some(entities),
                ..world
            },
            uuid: e.uuid(),
            kind: e.kind().name(),
        })
    }

    fn is_player(&self) -> bool {
        self.kind == names::entity_type::PLAYER
    }
}

/// Whether a plugin listens to an item durability event.
pub fn wants_item(hooks: &dyn GameHooks) -> bool {
    hooks.wants(EventKind::ItemDamage) || hooks.wants(EventKind::ItemBreak)
}

/// Bukkit's `PlayerItemDamageEvent` (players) or Paper's `EntityDamageItemEvent` (other
/// entities): `stack` of `owner` is about to lose `damage` durability (`original` before
/// Unbreaking). The damage to apply (0 when cancelled).
pub fn item_damage(
    owner: Option<ItemOwner<'_>>,
    stack: &ItemStack,
    damage: i32,
    original: i32,
) -> i32 {
    let Some(o) = owner.filter(|o| o.hooks.wants(EventKind::ItemDamage)) else {
        return damage;
    };
    let mut ev = Event {
        entity: o.uuid,
        entity_type: o.kind.to_owned(),
        item: item_snbt(stack),
        value: i64::from(damage),
        extra: i64::from(original),
        ..Event::new(EventKind::ItemDamage)
    };
    o.hooks.event(o.world, &mut ev);
    if ev.cancelled {
        0
    } else {
        i32::try_from(ev.value.max(0)).unwrap_or(i32::MAX)
    }
}

/// `stack` as it is before a durability change, kept while a plugin listens to Bukkit's
/// `PlayerItemBreakEvent` ([`broke_in`]).
pub fn before_break(hooks: &dyn GameHooks, stack: &ItemStack) -> Option<ItemStack> {
    hooks.wants(EventKind::ItemBreak).then(|| stack.clone())
}

/// Bukkit's `PlayerItemBreakEvent` of the player `id` of `entities` when its item `broke`,
/// with the stack [`before_break`] kept; fired once the item is changed, so plugins read the
/// player and its inventory in `entities`.
pub fn broke_in(
    entities: &crate::state::Entities,
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    id: hybrid_world::entity::EntityId,
    before: Option<ItemStack>,
    broke: bool,
) {
    if broke
        && let Some(before) = before
        && let Some(o) = ItemOwner::of(entities, hooks, world, id).filter(ItemOwner::is_player)
    {
        item_break(o, &before);
    }
}

/// Bukkit's `PlayerItemBreakEvent`: `stack` (as it was) of `owner` broke.
pub fn item_break(owner: ItemOwner<'_>, stack: &ItemStack) {
    if !owner.hooks.wants(EventKind::ItemBreak) {
        return;
    }
    let mut ev = Event {
        entity: owner.uuid,
        entity_type: owner.kind.to_owned(),
        item: item_snbt(stack),
        ..Event::new(EventKind::ItemBreak)
    };
    owner.hooks.event(owner.world, &mut ev);
}

/// Bukkit's `PlayerItemMendEvent`: an orb is about to repair `repair` durability of `stack` in
/// `slot` (`players::equipment_slot`) of `player` for `experience`. The repair, `None` when
/// cancelled.
#[allow(clippy::too_many_arguments, reason = "one parameter per field")]
pub fn item_mend(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    player: u128,
    orb: u128,
    stack: &ItemStack,
    slot: u32,
    repair: i32,
    experience: i32,
) -> Option<i32> {
    if !hooks.wants(EventKind::PlayerItemMend) {
        return Some(repair);
    }
    let mut ev = Event {
        entity: player,
        entity_type: names::entity_type::PLAYER.to_owned(),
        other: orb,
        item: item_snbt(stack),
        cause: slot,
        value: i64::from(repair),
        extra: i64::from(experience),
        ..Event::new(EventKind::PlayerItemMend)
    };
    hooks.event(world, &mut ev);
    (!ev.cancelled).then(|| i32::try_from(ev.value.max(0)).unwrap_or(i32::MAX))
}

/// The number of `players::equipment_slot` of an equipment slot.
pub fn equipment_slot(slot: crate::item::EquipmentSlot) -> u32 {
    use crate::item::EquipmentSlot as S;
    match slot {
        S::MainHand => 0,
        S::OffHand => 1,
        S::Feet => 2,
        S::Legs => 3,
        S::Chest => 4,
        S::Head => 5,
        S::Body => 6,
        S::Saddle => 7,
    }
}

/// Bukkit's `PlayerLevelChangeEvent`: `player`'s level changed from `old` to `new`.
pub fn level_change(hooks: &dyn GameHooks, world: HookWorld<'_>, player: u128, old: i32, new: i32) {
    if old == new || !hooks.wants(EventKind::PlayerLevelChange) {
        return;
    }
    let mut ev = Event {
        entity: player,
        entity_type: names::entity_type::PLAYER.to_owned(),
        value: i64::from(old),
        extra: i64::from(new),
        ..Event::new(EventKind::PlayerLevelChange)
    };
    hooks.event(world, &mut ev);
}

/// `EntityToggleGlideEvent`, `EntityToggleSwimEvent`, Paper's `EntityToggleSitEvent`: `entity`
/// is about to start (`on`) or stop `toggle` ([`toggle_kind`]). Whether it may.
pub fn toggle(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    entity: u128,
    entity_type: &str,
    toggle: u32,
    on: bool,
) -> bool {
    if !hooks.wants(EventKind::EntityToggle) {
        return true;
    }
    let mut ev = Event {
        entity,
        entity_type: entity_type.to_owned(),
        cause: toggle,
        flags: u32::from(on),
        ..Event::new(EventKind::EntityToggle)
    };
    hooks.event(world, &mut ev);
    !ev.cancelled
}

/// [`toggle`] for the entity `id` of `entities`.
pub fn toggle_of(
    entities: &crate::state::Entities,
    world: HookWorld<'_>,
    id: hybrid_world::entity::EntityId,
    toggle_kind: u32,
    on: bool,
) -> bool {
    let Some(hooks) = entities.hooks_for(EventKind::EntityToggle) else {
        return true;
    };
    let Some(e) = entities.store.get(id) else {
        return true;
    };
    toggle(&*hooks, world, e.uuid(), e.kind().name(), toggle_kind, on)
}

/// `ItemDespawnEvent` of the item entity `id`: whether it may despawn.
pub fn item_despawn(entities: &crate::state::Entities, id: hybrid_world::entity::EntityId) -> bool {
    let Some(hooks) = entities.hooks_for(EventKind::ItemDespawn) else {
        return true;
    };
    let Some(e) = entities.store.get(id) else {
        return true;
    };
    let mut ev = Event {
        entity: e.uuid(),
        entity_type: e.kind().name().to_owned(),
        to: Place::at(e.pos()),
        ..Event::new(EventKind::ItemDespawn)
    };
    hooks.event(HookWorld::entities(entities), &mut ev);
    !ev.cancelled
}

/// `ItemMergeEvent` and Paper's `ExperienceOrbMergeEvent`: `id` is about to merge into
/// `target`. Whether it may.
pub fn merge(
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    target: hybrid_world::entity::EntityId,
) -> bool {
    let Some(hooks) = entities.hooks_for(EventKind::EntityMerge) else {
        return true;
    };
    let (Some(e), Some(t)) = (entities.store.get(id), entities.store.get(target)) else {
        return true;
    };
    let mut ev = Event {
        entity: e.uuid(),
        entity_type: e.kind().name().to_owned(),
        other: t.uuid(),
        other_type: t.kind().name().to_owned(),
        ..Event::new(EventKind::EntityMerge)
    };
    hooks.event(HookWorld::entities(entities), &mut ev);
    !ev.cancelled
}

/// What a cancelled [`pre_spawn`] decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreSpawn {
    /// The mob is made.
    Spawn,
    /// No mob here; the cycle goes on.
    Skip,
    /// No mob, and the spawner or spawn cycle stops trying this tick.
    Abort,
}

/// Paper's `PreCreatureSpawnEvent` (and `PreSpawnerSpawnEvent` with a `spawner`): a mob of
/// `kind` is about to be made at `pos` for `reason` (`spawn_reason`).
pub fn pre_spawn(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    kind: &str,
    pos: hybrid_base::Vec3,
    reason: u32,
    spawner: Option<hybrid_base::BlockPos>,
) -> PreSpawn {
    if !hooks.wants(EventKind::PreCreatureSpawn) {
        return PreSpawn::Spawn;
    }
    let mut ev = Event {
        entity_type: kind.to_owned(),
        to: Place::at(pos),
        cause: reason,
        pos: spawner.unwrap_or(hybrid_base::BlockPos::new(0, 0, 0)),
        ..Event::new(EventKind::PreCreatureSpawn)
    };
    hooks.event(world, &mut ev);
    match (ev.cancelled, ev.flags & 1 != 0) {
        (false, _) => PreSpawn::Spawn,
        (true, false) => PreSpawn::Skip,
        (true, true) => PreSpawn::Abort,
    }
}

/// [`pre_spawn`] in `level` for natural spawning, or for the spawner at `spawner`.
pub fn pre_spawn_in(
    level: &crate::state::Level,
    kind: hybrid_data::entity::EntityTypeId,
    pos: hybrid_base::Vec3,
    spawner: Option<hybrid_base::BlockPos>,
) -> PreSpawn {
    let Some(hooks) = level.hooks_for(EventKind::PreCreatureSpawn) else {
        return PreSpawn::Spawn;
    };
    let reason = if spawner.is_some() {
        crate::hooks::codes::spawn_reason::SPAWNER
    } else {
        crate::hooks::codes::spawn_reason::NATURAL
    };
    pre_spawn(
        &*hooks,
        HookWorld::of(level),
        kind.name(),
        pos,
        reason,
        spawner,
    )
}

/// `causeFoodExhaustion` of the player `id` of `ents` outside its tick, with
/// `EntityExhaustionEvent` at once (as Paper fires it).
pub fn exhaust_player(
    ents: &mut crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    amount: f32,
    reason: u32,
) {
    if ents
        .player(id)
        .is_none_or(|p| p.survival.abilities.invulnerable)
    {
        return;
    }
    let amount = match (
        ents.hooks_for(EventKind::EntityExhaustion),
        ents.store.get(id),
    ) {
        (Some(hooks), Some(e)) => {
            let uuid = e.uuid();
            exhaustion(&*hooks, HookWorld::entities(ents), uuid, reason, amount)
        }
        _ => Some(amount),
    };
    if let (Some(amount), Some(p)) = (amount, ents.player_mut(id)) {
        p.survival.food.add_exhaustion(amount);
    }
}

/// `PlayerStatisticIncrementEvent` of the increases of the player `id` of `ents` so far, at
/// once (as Paper fires it inside `awardStat`), with the player in `ents` while they fire;
/// `level` holds the blocks (`None`: plugins read only the entities).
pub fn fire_player_stats(
    level: Option<&crate::state::Level>,
    ents: &mut crate::state::Entities,
    id: hybrid_world::entity::EntityId,
) {
    let (Some(hooks), Some(uuid)) = (
        ents.hooks_for(EventKind::PlayerStatistic),
        ents.store.get(id).map(|e| e.uuid()),
    ) else {
        return;
    };
    let Some(mut events) = ents.player_mut(id).and_then(|p| {
        p.stats
            .prepare_new(crate::hooks::stat_events::listened(&*hooks))
    }) else {
        return;
    };
    let world = match level {
        Some(level) => HookWorld::split(level, ents),
        None => HookWorld::entities(ents),
    };
    events.fire(&*hooks, world, uuid);
    if let Some(p) = ents.player_mut(id) {
        p.stats.apply_new(events);
    }
}

/// Fires a player event of `kind` ([`crate::hooks::EventKind`]; `entity` the player) when a plugin
/// listens: `fill` sets the kind's other fields; handlers may read `world` (the player's).
/// Returns the event with the handlers' changes, `None` when nobody listens (nothing is built
/// then).
pub fn player_event(
    hooks: &dyn crate::hooks::GameHooks,
    world: crate::hooks::HookWorld<'_>,
    kind: crate::hooks::EventKind,
    player: u128,
    fill: impl FnOnce(&mut crate::hooks::Event),
) -> Option<crate::hooks::Event> {
    if !hooks.wants(kind) {
        return None;
    }
    let mut event = crate::hooks::Event {
        entity: player,
        entity_type: names::entity_type::PLAYER.to_owned(),
        ..crate::hooks::Event::new(kind)
    };
    fill(&mut event);
    hooks.event(world, &mut event);
    Some(event)
}

/// The UUID of `id` in the hook world (its entities or its level's), 0 when unknown.
pub fn uuid_in(
    world: &crate::hooks::HookWorld<'_>,
    id: Option<hybrid_world::entity::EntityId>,
) -> u128 {
    let Some(id) = id else {
        return 0;
    };
    world
        .entities
        .or(world.level.map(|l| &*l.entities))
        .and_then(|e| e.store.get(id))
        .map_or(0, |e| e.uuid())
}

/// The sound of a death as the plugins' death event left it.
pub fn death_sound(
    env: &mut crate::state::context::Env<'_>,
    except: Option<hybrid_world::entity::EntityId>,
    pos: hybrid_base::Vec3,
    sound: &crate::hooks::DeathSound,
) {
    let seed = crate::output::sound_seed(env.seeds);
    crate::output::play_sound(
        env.out,
        except,
        pos,
        &sound.name,
        sound.source,
        sound.volume,
        sound.pitch,
        seed,
    );
}

/// The experience a dead player (`dead`) drops at `pos`, with the killer's UUID as the trigger.
pub fn player_death_orbs(
    env: &mut crate::state::context::Env<'_>,
    pos: hybrid_base::Vec3,
    amount: i32,
    dead: u128,
    killer: Option<hybrid_world::entity::EntityId>,
) {
    let reason = crate::hooks::codes::xp_orb_reason::PLAYER_DEATH;
    let cause = crate::output::orb_cause(reason, dead, uuid_in(&env.hook_world, killer));
    env.out
        .push(crate::output::Effect::Experience { pos, amount, cause });
}
