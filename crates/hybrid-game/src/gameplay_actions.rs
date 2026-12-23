//! Hook points of the status effect event and the smaller actions of entities
//!: `ENTITY_POTION_EFFECT` and the `ActionEvent` kinds
//! (`GAMEPLAY_ACTION`, `ENTITY_AIR_CHANGE`, `ENTITY_WORLD_CHANGE`). Every site asks
//! [`wants`] (or [`crate::state::Entities::hooks_for`]) first, so nothing is built while no
//! plugin listens.

use crate::hooks::EventKind;
pub use crate::hooks::codes::{
    effect_action, effect_cause, escape_reason, gameplay_action as action, hanging_cause,
    knockback_cause, power_cause, remove_cause, unleash_reason,
};
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::names;

use crate::hooks::{Event, GameHooks, HookWorld, Place, item_snbt};
use crate::item::ItemStack;
use hybrid_item::effect::EffectInstance;

/// The event kind an action is fired as.
pub fn kind_of(action: u32) -> EventKind {
    if let Some(kind) = kind_of_2_16(action) {
        return kind;
    }
    match action {
        action::AIR_CHANGE => EventKind::EntityAirChange,
        action::ADD_TO_WORLD | action::REMOVE_FROM_WORLD => EventKind::EntityWorldChange,
        _ => EventKind::GameplayAction,
    }
}

/// Whether a plugin listens to `action`.
pub fn wants(hooks: &dyn GameHooks, action: u32) -> bool {
    hooks.wants(kind_of(action))
}

/// An action event being built ([`Action::fire`]).
#[derive(Debug)]
pub struct Action {
    ev: Event,
}

/// What the handlers decided about an [`Action`].
#[derive(Clone, Copy, Debug)]
pub struct Fired {
    /// Cancelled.
    pub cancelled: bool,
    /// The `to` position (or vector).
    pub to: Vec3,
    /// Its yaw and pitch.
    pub rotation: (f32, f32),
    /// The number.
    pub amount: f64,
    /// The integer.
    pub value: i64,
    /// The action's flags.
    pub flags: u32,
}

impl Action {
    /// `action` of `entity` (of type `kind`).
    pub fn new(action: u32, entity: u128, kind: &str) -> Action {
        Action {
            ev: Event {
                entity,
                entity_type: kind.to_owned(),
                flags: action << 24,
                ..Event::new(kind_of(action))
            },
        }
    }

    /// `action` of the entity `id` of `entities`; `None` when it is gone.
    pub fn of(
        entities: &crate::state::Entities,
        action: u32,
        id: hybrid_world::entity::EntityId,
    ) -> Option<Action> {
        let e = entities.store.get(id)?;
        Some(Action::new(action, e.uuid(), e.kind().name()))
    }

    /// The second entity.
    #[must_use]
    pub fn other(mut self, uuid: u128, kind: &str) -> Action {
        self.ev.other = uuid;
        kind.clone_into(&mut self.ev.other_type);
        self
    }

    /// The second entity, the entity `id` of `entities`.
    #[must_use]
    pub fn other_of(
        self,
        entities: &crate::state::Entities,
        id: Option<hybrid_world::entity::EntityId>,
    ) -> Action {
        match id.and_then(|id| entities.store.get(id)) {
            Some(e) => self.other(e.uuid(), e.kind().name()),
            None => self,
        }
    }

    /// The third entity.
    #[must_use]
    pub fn holder(mut self, uuid: u128) -> Action {
        self.ev.source = uuid;
        self
    }

    /// The code.
    #[must_use]
    pub fn cause(mut self, cause: u32) -> Action {
        self.ev.cause = cause;
        self
    }

    /// The identifier.
    #[must_use]
    pub fn key(mut self, key: &str) -> Action {
        key.clone_into(&mut self.ev.key);
        self
    }

    /// The item.
    #[must_use]
    pub fn item(mut self, stack: &ItemStack) -> Action {
        self.ev.item = item_snbt(stack);
        self
    }

    /// The second item.
    #[must_use]
    pub fn other_item(mut self, stack: &ItemStack) -> Action {
        self.ev.other_item = item_snbt(stack);
        self
    }

    /// The block.
    #[must_use]
    pub fn pos(mut self, pos: BlockPos) -> Action {
        self.ev.pos = pos;
        self
    }

    /// Where from.
    #[must_use]
    pub fn from(mut self, pos: Vec3, yaw: f32, pitch: f32) -> Action {
        self.ev.from = Place::looking(pos, yaw, pitch);
        self
    }

    /// Where to (or a vector).
    #[must_use]
    pub fn to(mut self, pos: Vec3, yaw: f32, pitch: f32) -> Action {
        self.ev.to = Place::looking(pos, yaw, pitch);
        self
    }

    /// The number.
    #[must_use]
    pub fn amount(mut self, amount: f64) -> Action {
        self.ev.amount = amount;
        self
    }

    /// The integer.
    #[must_use]
    pub fn value(mut self, value: i64) -> Action {
        self.ev.value = value;
        self
    }

    /// The second integer.
    #[must_use]
    pub fn extra(mut self, extra: i64) -> Action {
        self.ev.extra = extra;
        self
    }

    /// The action's flags (24 bits).
    #[must_use]
    pub fn flags(mut self, flags: u32) -> Action {
        self.ev.flags = (self.ev.flags & 0xFF00_0000) | (flags & 0x00FF_FFFF);
        self
    }

    /// Starts it cancelled (`on`): the handlers see what the server would do otherwise.
    #[must_use]
    pub fn cancelled(mut self, on: bool) -> Action {
        self.ev.cancelled = on;
        self
    }

    /// Fires it; the handlers' decision.
    pub fn fire(mut self, hooks: &dyn GameHooks, world: HookWorld<'_>) -> Fired {
        hooks.event(world, &mut self.ev);
        let [x, y, z] = self.ev.to.pos;
        Fired {
            cancelled: self.ev.cancelled,
            to: Vec3::new(x, y, z),
            rotation: (self.ev.to.yaw, self.ev.to.pitch),
            amount: self.ev.amount,
            value: self.ev.value,
            flags: self.ev.flags & 0x00FF_FFFF,
        }
    }

    /// Fires it in `entities` where a plugin listens; `None` otherwise.
    pub fn fire_in(self, entities: &crate::state::Entities) -> Option<Fired> {
        let hooks = entities.hooks_for(self.ev.kind)?;
        Some(self.fire(&*hooks, HookWorld::entities(entities)))
    }
}

/// Fires `action` of the entity `id` of `entities` with what `build` adds, where a plugin
/// listens; whether it may happen (not cancelled).
pub fn allowed(
    entities: &crate::state::Entities,
    action: u32,
    id: hybrid_world::entity::EntityId,
    build: impl FnOnce(Action) -> Action,
) -> bool {
    fire(entities, action, id, build).is_none_or(|f| !f.cancelled)
}

/// [`allowed`] with the whole `level` readable by the handlers (the blocks too).
pub fn allowed_in(
    level: &crate::state::Level,
    action: u32,
    id: hybrid_world::entity::EntityId,
    build: impl FnOnce(Action) -> Action,
) -> bool {
    let Some(hooks) = level.hooks_for(kind_of(action)) else {
        return true;
    };
    let Some(a) = Action::of(&level.entities, action, id) else {
        return true;
    };
    !build(a).fire(&*hooks, HookWorld::of(level)).cancelled
}

/// Paper's `EntityInsideBlockEvent` (`INSIDE_BLOCK`) of the entity `uuid` (of type `kind`)
/// as the veto of [`crate::survival::blocks::inside_blocks_vetoed`]: whether the block of a
/// cell may act; `None` where no plugin listens (the walk stays as it is).
pub fn inside_veto<'a>(
    hooks: &'a dyn GameHooks,
    world: HookWorld<'a>,
    uuid: u128,
    kind: &'a str,
) -> Option<impl Fn(&crate::state::motion::Cell) -> bool + 'a> {
    wants(hooks, action::INSIDE_BLOCK).then_some(move |cell: &crate::state::motion::Cell| {
        inside_allowed(hooks, world, uuid, kind, cell.pos)
    })
}

/// [`inside_veto`] of the entity `id` of `entities`, lent out of `level`.
pub fn inside_veto_of<'a>(
    level: &'a crate::state::Level,
    entities: &'a crate::state::Entities,
    id: hybrid_world::entity::EntityId,
) -> Option<impl Fn(&crate::state::motion::Cell) -> bool + 'a> {
    let hooks = entities.hooks_for(kind_of(action::INSIDE_BLOCK))?;
    let e = entities.store.get(id)?;
    let (uuid, kind) = (e.uuid(), e.kind().name());
    let world = HookWorld::split(level, entities);
    Some(move |cell: &crate::state::motion::Cell| {
        inside_allowed(&*hooks, world, uuid, kind, cell.pos)
    })
}

/// [`inside_veto`] of the item entity `id` of `entities` for its tick, which keeps the item's
/// data apart and its place and motion in locals until it ends: the veto gets them
/// ([`HookWorld::held`]), the handlers read `level`'s blocks and `entities`.
pub fn item_inside_veto<'a>(
    level: &'a crate::state::Level,
    entities: &'a crate::state::Entities,
    id: hybrid_world::entity::EntityId,
) -> Option<impl Fn(Vec3, Vec3, &crate::state::motion::Cell) -> bool + 'a> {
    let hooks = entities.hooks_for(kind_of(action::INSIDE_BLOCK))?;
    let uuid = entities.store.get(id)?.uuid();
    Some(
        move |pos: Vec3, velocity: Vec3, cell: &crate::state::motion::Cell| {
            let held = crate::hooks::HeldEntity {
                uuid,
                pos,
                velocity,
            };
            let world = HookWorld::split(level, entities).with_held(&held);
            inside_allowed(&*hooks, world, uuid, names::registry::ITEM, cell.pos)
        },
    )
}

/// [`veto_portals`] of the entity `id` of `entities`, lent out of `level`.
pub fn veto_portals_of(
    level: &crate::state::Level,
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    portals: &mut crate::state::survival::blocks::InsidePortals,
) {
    let Some(hooks) = entities.hooks_for(kind_of(action::INSIDE_BLOCK)) else {
        return;
    };
    let Some(e) = entities.store.get(id) else {
        return;
    };
    let world = HookWorld::split(level, entities);
    veto_portals(&*hooks, world, e.uuid(), e.kind().name(), portals);
}

/// `INSIDE_BLOCK` of the entity `uuid` (of type `kind`) at `pos`: whether the block may act.
fn inside_allowed(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    uuid: u128,
    kind: &str,
    pos: BlockPos,
) -> bool {
    !Action::new(action::INSIDE_BLOCK, uuid, kind)
        .pos(pos)
        .fire(hooks, world)
        .cancelled
}

/// `INSIDE_BLOCK` of the portal blocks an entity found on its way
/// ([`crate::survival::blocks::inside_portals`]), where a plugin listens: a cancelled one is
/// left out (`NetherPortalBlock`, `EndPortalBlock` and `EndGatewayBlock.entityInside`).
pub fn veto_portals(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    uuid: u128,
    kind: &str,
    portals: &mut crate::state::survival::blocks::InsidePortals,
) {
    if !wants(hooks, action::INSIDE_BLOCK) {
        return;
    }
    for portal in [&mut portals.nether, &mut portals.end, &mut portals.gateway] {
        if let Some(pos) = *portal
            && !inside_allowed(hooks, world, uuid, kind, pos)
        {
            *portal = None;
        }
    }
}

/// Fires `action` of the entity `id` of `entities` with what `build` adds, where a plugin
/// listens; the handlers' decision, `None` where none listens.
pub fn fire(
    entities: &crate::state::Entities,
    action: u32,
    id: hybrid_world::entity::EntityId,
    build: impl FnOnce(Action) -> Action,
) -> Option<Fired> {
    let hooks = entities.hooks_for(kind_of(action))?;
    let a = build(Action::of(entities, action, id)?);
    Some(a.fire(&*hooks, HookWorld::entities(entities)))
}

/// [`fire`] with `level` readable by the handlers too (its blocks): a mob's tick, which has
/// the entities lent out of the level. Plugins read the world around the mob in its events
/// (a protection plugin traces the block a wandering slime looks at).
pub fn fire_split(
    level: &crate::state::Level,
    entities: &crate::state::Entities,
    action: u32,
    id: hybrid_world::entity::EntityId,
    build: impl FnOnce(Action) -> Action,
) -> Option<Fired> {
    let hooks = entities.hooks_for(kind_of(action))?;
    let a = build(Action::of(entities, action, id)?);
    Some(a.fire(&*hooks, HookWorld::split(level, entities)))
}

/// [`allowed`] with `level` readable by the handlers too ([`fire_split`]).
pub fn allowed_split(
    level: &crate::state::Level,
    entities: &crate::state::Entities,
    action: u32,
    id: hybrid_world::entity::EntityId,
    build: impl FnOnce(Action) -> Action,
) -> bool {
    fire_split(level, entities, action, id, build).is_none_or(|f| !f.cancelled)
}

/// Bukkit's `HangingPlaceEvent` (`HANGING_PLACE`, face 6: `SELF`) of the leash knot `knot` a
/// player just tied to the fence at `pos`: whether it stays; a cancelled one goes again.
pub fn knot_placed(
    ents: &mut crate::state::Entities,
    knot: hybrid_world::entity::EntityId,
    player: hybrid_world::entity::EntityId,
    pos: BlockPos,
) -> bool {
    let placed = allowed(ents, action::HANGING_PLACE, knot, |a| {
        a.other_of(ents, Some(player)).pos(pos).cause(6)
    });
    if !placed {
        ents.despawn(knot);
    }
    placed
}

/// Who places an entity with an item and where: the subject of `HANGING_PLACE` and
/// `ENTITY_PLACE` ([`crate::state::Level::place_event`]).
#[derive(Clone, Copy, Debug)]
pub struct Placing<'a> {
    /// The player (`None` for none).
    pub player: Option<hybrid_world::entity::EntityId>,
    /// The block clicked.
    pub against: BlockPos,
    /// Its face.
    pub face: hybrid_base::Direction,
    /// The hand (`players::hand`).
    pub hand: u32,
    /// The item placed.
    pub item: &'a ItemStack,
}

/// A status effect change for [`effect_change`].
#[derive(Clone, Copy, Debug)]
pub struct EffectChange<'a> {
    /// The effect before.
    pub old: Option<&'a EffectInstance>,
    /// The effect after.
    pub new: Option<&'a EffectInstance>,
    /// One of [`effect_action`].
    pub action: u32,
    /// One of [`effect_cause`].
    pub cause: u32,
    /// The entity that applies it (0 for none).
    pub source: u128,
}

impl EffectChange<'_> {
    /// The effect it is about.
    fn effect(&self) -> Option<hybrid_item::effect::MobEffect> {
        self.new.or(self.old).map(|e| e.effect)
    }
}

/// What the handlers of an [`effect_change`] decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectVerdict {
    /// Nothing changes.
    Cancelled,
    /// As asked; for a change, whether the new effect replaces the old one.
    Go { replace: bool },
}

fn effect_bits(e: &EffectInstance) -> u32 {
    use crate::hooks::codes::effect_flag;
    let mut f = 0x100;
    if e.ambient {
        f |= effect_flag::AMBIENT;
    }
    if !e.visible {
        f |= effect_flag::HIDE_PARTICLES;
    }
    if !e.show_icon {
        f |= effect_flag::HIDE_ICON;
    }
    f
}

/// The event's `isOverride` before plugins: as Paper's `addEffect`, a new effect overrides
/// nothing and a changed one only when it updates the active one (`MobEffectInstance.update`
/// on a copy); a removal is an override.
fn initial_override(change: &EffectChange<'_>) -> bool {
    match (change.old, change.new) {
        (None, Some(_)) => false,
        (Some(old), Some(new)) => old.clone().update(new),
        _ => true,
    }
}

/// Bukkit's `EntityPotionEffectEvent`: a status effect of the living `entity` (of type `kind`)
/// is about to change.
pub fn effect_change(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    entity: u128,
    kind: &str,
    change: EffectChange<'_>,
) -> EffectVerdict {
    if !hooks.wants(EventKind::EntityPotionEffect) {
        return EffectVerdict::Go { replace: true };
    }
    effect_change_in(entity, kind, change, |event| hooks.event(world, event))
}

pub(crate) fn effect_change_in(
    entity: u128,
    kind: &str,
    change: EffectChange<'_>,
    fire: impl FnOnce(&mut Event),
) -> EffectVerdict {
    let Some(effect) = change.effect() else {
        return EffectVerdict::Go { replace: true };
    };
    let (old_pos, old_flags) = match change.old {
        Some(o) => (
            BlockPos::new(o.amplifier(), o.duration, 0),
            effect_bits(o).cast_signed(),
        ),
        None => (BlockPos::new(0, 0, 0), 0),
    };
    let (value, extra, new_flags) = match change.new {
        Some(n) => (
            i64::from(n.amplifier()),
            i64::from(n.duration),
            effect_bits(n),
        ),
        None => (0, 0, 0),
    };
    let mut ev = Event {
        entity,
        entity_type: kind.to_owned(),
        key: effect.key(),
        cause: change.cause,
        source: change.source,
        pos: BlockPos::new(old_pos.x, old_pos.y, old_flags),
        value,
        extra,
        flags: new_flags | (change.action << 12) | (u32::from(initial_override(&change)) << 16),
        ..Event::new(EventKind::EntityPotionEffect)
    };
    fire(&mut ev);
    if ev.cancelled {
        EffectVerdict::Cancelled
    } else {
        EffectVerdict::Go {
            replace: ev.flags & (1 << 16) != 0,
        }
    }
}

/// Bukkit's `ExplosionPrimeEvent` of the entity `id` about to explode with `radius` and
/// `fire`: what it explodes with, `None` when cancelled.
pub fn explosion_prime(
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    radius: f32,
    fire: bool,
) -> Option<(f32, bool)> {
    let lit = fire;
    let Some(f) = self::fire(entities, action::EXPLOSION_PRIME, id, |a| {
        a.amount(f64::from(radius)).flags(u32::from(lit))
    }) else {
        return Some((radius, fire));
    };
    #[allow(clippy::cast_possible_truncation, reason = "the radius is f32")]
    (!f.cancelled).then_some((f.amount as f32, f.flags & 1 != 0))
}

/// Bukkit's `EntityTeleportEvent` of the entity `id` about to teleport to `to`: where it goes,
/// `None` when cancelled.
pub fn teleport(
    level: &crate::state::Level,
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    to: Vec3,
) -> Option<Vec3> {
    let e = entities.store.get(id)?;
    let (from, rot) = (e.pos(), e.rot());
    let (yaw, pitch) = (rot.y_rot, rot.x_rot);
    let Some(f) = fire_split(level, entities, action::ENTITY_TELEPORT, id, |a| {
        a.from(from, yaw, pitch).to(to, yaw, pitch)
    }) else {
        return Some(to);
    };
    (!f.cancelled).then_some(f.to)
}

/// Bukkit's `EntityAirChangeEvent` of the entity `id` whose air goes from `old` to `new`
/// (only on a change): the air it gets.
pub fn air(
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    old: i32,
    new: i32,
) -> i32 {
    if old == new {
        return new;
    }
    match fire(entities, action::AIR_CHANGE, id, |a| {
        a.value(i64::from(new))
    }) {
        None => new,
        Some(f) if f.cancelled => old,
        Some(f) => i32::try_from(f.value).unwrap_or(new),
    }
}

/// Paper's `EntityKnockbackEvent` of a player (`uuid`) whose hooks are at hand, about to go
/// from `velocity` to `v` with `power` (after the knockback resistance), pushed by the damage of the entity `by`
/// (`EntityKnockbackByEntityEvent`) or of none: the velocity it gets, `None` when cancelled.
pub fn player_knockback(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    uuid: u128,
    (by, by_uuid): (Option<hybrid_world::entity::EntityId>, Option<u128>),
    power: f64,
    velocity: Vec3,
    v: Vec3,
) -> Option<Vec3> {
    if !wants(hooks, action::KNOCKBACK) {
        return Some(v);
    }
    let cause = if by.is_some() || by_uuid.is_some() {
        knockback_cause::ENTITY_ATTACK
    } else {
        knockback_cause::DAMAGE
    };
    let by = by
        .and_then(|by| {
            world
                .entities
                .or(world.level.map(|l| &*l.entities))?
                .store
                .get(by)
        })
        .map(|e| (e.uuid(), e.kind().name()))
        // A lent attacker (another player) by its UUID.
        .or(by_uuid.map(|u| (u, "")));
    let (by, by_kind) = by.unwrap_or((0, ""));
    let f = Action::new(action::KNOCKBACK, uuid, names::entity_type::PLAYER)
        .other(by, by_kind)
        .cause(cause)
        .amount(power)
        .from(velocity, 0.0, 0.0)
        .to(v - velocity, 0.0, 0.0)
        .fire(hooks, world);
    (!f.cancelled).then(|| velocity + f.to)
}

/// Bukkit's `PlayerLeashEntityEvent`: `player` is about to leash `id` to `holder` with `hand`
/// (`players::hand`, 0 main). Whether it may.
pub fn leash(
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    holder: hybrid_world::entity::EntityId,
    player: hybrid_world::entity::EntityId,
    hand: u32,
) -> bool {
    let holder_uuid = entities.store.get(holder).map_or(0, |e| e.uuid());
    allowed(entities, action::LEASH_ENTITY, id, |a| {
        a.other_of(entities, Some(player))
            .holder(holder_uuid)
            .cause(hand)
    })
}

/// Bukkit's `EntityUnleashEvent` (`PlayerUnleashEntityEvent` with a `player`): `id` is about
/// to lose its lead for `reason` (`unleash_reason`), dropping it when `drop`. Whether the lead
/// drops, `None` when a player's unleashing is cancelled.
pub fn unleash(
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    reason: u32,
    player: Option<hybrid_world::entity::EntityId>,
    drop: bool,
) -> Option<bool> {
    let Some(f) = fire(entities, action::UNLEASH_ENTITY, id, |a| {
        a.other_of(entities, player)
            .cause(reason)
            .flags(u32::from(drop))
    }) else {
        return Some(drop);
    };
    if f.cancelled && player.is_some() {
        return None;
    }
    Some(f.flags & 1 != 0)
}

/// Bukkit's `PlayerShearEntityEvent`: `player` is about to shear `target` with `tool` in hand
/// `hand` (0 main, 1 off). Whether it may.
pub fn player_shear(
    entities: &crate::state::Entities,
    player: hybrid_world::entity::EntityId,
    target: hybrid_world::entity::EntityId,
    hand: u32,
    tool: &ItemStack,
) -> bool {
    allowed(entities, action::SHEAR_ENTITY, player, |a| {
        a.other_of(entities, Some(target)).cause(hand).item(tool)
    })
}

/// [`player_shear`] of a mob interaction.
pub fn shear_ok(ix: &crate::state::context::Interact<'_, '_>) -> bool {
    player_shear(
        ix.ents,
        ix.player,
        ix.target,
        u32::from(ix.hand == hybrid_protocol::packets::play::serverbound::Hand::OffHand),
        ix.stack,
    )
}

/// `UseCooldown.apply` on the player `player` of `entities` for the group of `used`, with
/// Bukkit's `PlayerItemCooldownEvent` (the ticks may change, cancelled: no cooldown).
pub fn apply_use_cooldown(
    entities: &mut crate::state::Entities,
    player: hybrid_world::entity::EntityId,
    used: &ItemStack,
) {
    let Some(ticks) = crate::cooldowns::use_cooldown_ticks(used).filter(|&t| t > 0) else {
        return;
    };
    let ticks = match fire(entities, action::ITEM_COOLDOWN, player, |a| {
        a.key(&crate::cooldowns::group(used))
            .item(used)
            .value(i64::from(ticks))
    }) {
        Some(f) if f.cancelled => return,
        Some(f) => i32::try_from(f.value).unwrap_or(ticks),
        None => ticks,
    };
    if let Some(p) = entities.player_mut(player) {
        let sink = std::sync::Arc::clone(&p.connection.sink);
        p.survival.cooldowns.add(used, ticks, sink.as_ref());
    }
}

/// Paper's `EntityAddToWorldEvent` of the entity `id` just added to `entities`.
pub fn added_to_world(entities: &crate::state::Entities, id: hybrid_world::entity::EntityId) {
    fire(entities, action::ADD_TO_WORLD, id, |a| a);
}

/// Paper's `EntityRemoveFromWorldEvent` and Bukkit's `EntityRemoveEvent` of the entity `id`
/// about to leave `entities` for `cause` (`remove_cause`).
pub fn removed_from_world(
    entities: &crate::state::Entities,
    level: Option<&crate::state::Level>,
    id: hybrid_world::entity::EntityId,
    cause: u32,
) {
    // also for a plugin that watches this entity's removal only (`entities.watch_removal`)
    let Some(hooks) = entities.removal_hooks(id) else {
        return;
    };
    if let Some(a) = Action::of(entities, action::REMOVE_FROM_WORLD, id) {
        let world = level.map_or(HookWorld::entities(entities), |l| {
            HookWorld::split(l, entities)
        });
        a.cause(cause).fire(&*hooks, world);
    }
}

/// Bukkit's `EntityRemoveEvent` once more for `cause` of the entity `uuid` (of type `kind`)
/// that a plugin removed already: Paper fires it on every `setRemoved`, also of an entity
/// that is gone (a picked up item a pickup handler removed, `ItemEntity.playerTouch`).
pub fn removed_again(entities: &crate::state::Entities, uuid: u128, kind: &str, cause: u32) {
    let action = action::REMOVE_FROM_WORLD;
    if let Some(hooks) = entities.hooks_for(kind_of(action)) {
        Action::new(action, uuid, kind)
            .cause(cause)
            .fire(&*hooks, HookWorld::entities(entities));
    }
}

/// Paper's `PlayerAttackEntityCooldownResetEvent` of the player `player` attacking `target`
/// with attack strength `strength`: whether its attack cooldown starts again.
pub fn attack_cooldown_reset(
    entities: &crate::state::Entities,
    player: hybrid_world::entity::EntityId,
    target: hybrid_world::entity::EntityId,
    strength: f32,
) -> bool {
    allowed(entities, action::ATTACK_COOLDOWN_RESET, player, |a| {
        a.other_of(entities, Some(target))
            .amount(f64::from(strength))
    })
}

/// Paper's `EntityLandEvent` of `id` landing on the block `on` after falling `distance`
/// blocks: the fall its landing counts (a plugin may change it), `None` when a plugin
/// cancelled the landing (it does nothing).
pub fn entity_land(
    level: &crate::state::Level,
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    on: BlockPos,
    distance: f64,
) -> Option<f64> {
    // The handlers read the block it lands on: the world with its blocks.
    let fired = entities
        .hooks_for(EventKind::GameplayAction)
        .and_then(|hooks| {
            let a = Action::of(entities, action::ENTITY_LAND, id)?
                .pos(on)
                .amount(distance);
            Some(a.fire(&*hooks, HookWorld::split(level, entities)))
        });
    match fired {
        None => Some(distance),
        Some(f) if f.cancelled => None,
        Some(f) => Some(f.amount),
    }
}

/// Bukkit's `EntityPoseChangeEvent` of `id` whose pose became `pose`.
pub fn pose_changed(
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    pose: hybrid_world::entity::Pose,
) {
    fire(entities, action::POSE_CHANGE, id, |a| {
        a.value(i64::from(pose as u8))
    });
}

/// Bukkit's `EntityPoseChangeEvent` of the player `uuid` whose pose became `pose`.
pub fn player_pose_changed(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    uuid: u128,
    pose: hybrid_world::entity::Pose,
) {
    if wants(hooks, action::POSE_CHANGE) {
        Action::new(action::POSE_CHANGE, uuid, names::entity_type::PLAYER)
            .value(i64::from(pose as u8))
            .fire(hooks, world);
    }
}

/// Bukkit's `ArrowBodyCountChangeEvent` (`LivingEntity.setArrowCount`) of the living entity
/// `uuid` (of type `kind`) whose stuck arrows are about to go from `old` to `new`: the count it
/// gets, `None` when cancelled.
pub fn arrow_body_count(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    (uuid, kind): (u128, &str),
    old: i32,
    new: i32,
) -> Option<i32> {
    if !wants(hooks, action::ARROW_BODY_COUNT) {
        return Some(new);
    }
    let f = Action::new(action::ARROW_BODY_COUNT, uuid, kind)
        .value(i64::from(new))
        .extra(i64::from(old))
        .fire(hooks, world);
    (!f.cancelled).then(|| i32::try_from(f.value.max(0)).unwrap_or(i32::MAX))
}

/// [`arrow_body_count`] of the entity `id` of `entities` (`level` readable by the handlers).
pub fn arrow_body_count_of(
    level: &crate::state::Level,
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    old: i32,
    new: i32,
) -> Option<i32> {
    let Some(hooks) = entities.hooks_for(kind_of(action::ARROW_BODY_COUNT)) else {
        return Some(new);
    };
    let Some(e) = entities.store.get(id) else {
        return Some(new);
    };
    let who = (e.uuid(), e.kind().name());
    arrow_body_count(&*hooks, HookWorld::split(level, entities), who, old, new)
}

/// Paper's `EndermanEscapeEvent` of the enderman `id` about to teleport away for `reason`
/// (`escape_reason`): whether it may.
pub fn enderman_escape(
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    reason: u32,
) -> bool {
    allowed(entities, action::ENDERMAN_ESCAPE, id, |a| a.cause(reason))
}

/// Paper's `PlayerArmorChangeEvent` of the player `uuid`: its armour in `slot` changed from
/// `old` to `new`.
pub fn armor_change(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    uuid: u128,
    slot: crate::item::EquipmentSlot,
    old: &ItemStack,
    new: &ItemStack,
) {
    Action::new(action::ARMOR_CHANGE, uuid, names::entity_type::PLAYER)
        .cause(crate::gameplay_events::equipment_slot(slot))
        .item(new)
        .other_item(old)
        .fire(hooks, world);
}

/// Paper's `PlayerJumpEvent` of the player `entity` that jumped from `from` to `to`.
pub fn player_jump(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    (uuid, rot): (u128, hybrid_world::entity::Rotation),
    from: Vec3,
    to: Vec3,
) {
    if !wants(hooks, action::PLAYER_JUMP) {
        return;
    }
    Action::new(action::PLAYER_JUMP, uuid, names::entity_type::PLAYER)
        .from(from, rot.y_rot, rot.x_rot)
        .to(to, rot.y_rot, rot.x_rot)
        .fire(hooks, world);
}

/// The event kinds of the actions of 2.16 that come too often to share `GAMEPLAY_ACTION`.
pub(crate) fn kind_of_2_16(action: u32) -> Option<EventKind> {
    Some(match action {
        action::CLIENT_TICK_END => EventKind::ClientTickEnd,
        action::ENTITY_MOVE => EventKind::EntityMove,
        action::PLAYER_CHUNK_LOAD | action::PLAYER_CHUNK_UNLOAD => EventKind::PlayerChunkSend,
        action::ENTITY_COLLIDE => EventKind::EntityCollide,
        action::EFFECT_TICK => EventKind::EntityEffectTick,
        action::ENTITY_JUMP => EventKind::EntityJump,
        action::ENTITY_PATHFIND => EventKind::EntityPathfind,
        action::ENDERMAN_ATTACK_PLAYER => EventKind::EndermanAttackPlayer,
        action::INSIDE_BLOCK => EventKind::EntityInsideBlock,
        action::SLIME_SWIM
        | action::SLIME_TARGET
        | action::SLIME_WANDER
        | action::SLIME_CHANGE_DIRECTION => EventKind::SlimePathfind,
        action::PLAYER_NATURAL_SPAWN => EventKind::PlayerNaturalSpawn,
        _ => return None,
    })
}

/// Paper's `ClientTickEndEvent` of the player `uuid`.
pub fn client_tick_end(hooks: &dyn GameHooks, world: HookWorld<'_>, uuid: u128) {
    if wants(hooks, action::CLIENT_TICK_END) {
        Action::new(action::CLIENT_TICK_END, uuid, names::entity_type::PLAYER).fire(hooks, world);
    }
}

/// Paper's `PlayerChunkLoadEvent` (`loaded`) or `PlayerChunkUnloadEvent` of the player `uuid`
/// for each chunk of `chunks`.
pub fn player_chunks(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    uuid: u128,
    chunks: &[(hybrid_base::ChunkPos, bool)],
) {
    if chunks.is_empty() || !hooks.wants(EventKind::PlayerChunkSend) {
        return;
    }
    for &(pos, loaded) in chunks {
        let a = if loaded {
            action::PLAYER_CHUNK_LOAD
        } else {
            action::PLAYER_CHUNK_UNLOAD
        };
        Action::new(a, uuid, names::entity_type::PLAYER)
            .pos(BlockPos::new(pos.x, 0, pos.z))
            .fire(hooks, world);
    }
}

/// Paper's `EntityMoveEvent` of the mob `id` that moved or turned from `from` (with its yaw
/// and pitch) in its tick: where it ends up (`None`: where it is).
pub fn entity_move(
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    from: (Vec3, f32, f32),
) -> Option<(Vec3, f32, f32)> {
    let e = entities.store.get(id)?;
    let (pos, rot) = (e.pos(), e.rot());
    let same = |a: (Vec3, f32, f32), b: (Vec3, f32, f32)| {
        a.0 == b.0 && a.1.to_bits() == b.1.to_bits() && a.2.to_bits() == b.2.to_bits()
    };
    let now = (pos, rot.y_rot, rot.x_rot);
    if same(now, from) {
        return None;
    }
    let f = fire(entities, action::ENTITY_MOVE, id, |a| {
        a.from(from.0, from.1, from.2).to(pos, rot.y_rot, rot.x_rot)
    })?;
    if f.cancelled {
        return Some(from);
    }
    let (y, x) = f.rotation;
    (!same((f.to, y, x), now)).then_some((f.to, y, x))
}

/// Paper's `EntityCollideWithEntityEvent` of the mob `id` about to push `other`: whether
/// they push each other.
pub fn collide(
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    other: hybrid_world::entity::EntityId,
) -> bool {
    allowed(entities, action::ENTITY_COLLIDE, id, |a| {
        a.other_of(entities, Some(other))
    })
}

/// Paper's `EntityJumpEvent` of the mob `id` about to jump: whether it may.
pub fn entity_jump(entities: &crate::state::Entities, id: hybrid_world::entity::EntityId) -> bool {
    allowed(entities, action::ENTITY_JUMP, id, |a| a)
}

/// Paper's `EntityPathfindEvent` of the mob `id` about to search a path to `target`
/// (following `follows`): whether it may.
pub fn entity_pathfind(
    level: &crate::state::Level,
    entities: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
    target: BlockPos,
    follows: Option<hybrid_world::entity::EntityId>,
) -> bool {
    let Some(hooks) = entities.hooks_for(EventKind::EntityPathfind) else {
        return true;
    };
    let Some(a) = Action::of(entities, action::ENTITY_PATHFIND, id) else {
        return true;
    };
    !a.pos(target)
        .other_of(entities, follows)
        .fire(&*hooks, HookWorld::split(level, entities))
        .cancelled
}

/// Paper's `EntityEffectTickEvent` of the entity `uuid` (of type `kind`) whose `effect` with
/// `amplifier` is about to apply its tick: whether it applies.
pub fn effect_tick(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    uuid: u128,
    kind: &str,
    effect: hybrid_item::effect::MobEffect,
    amplifier: i32,
) -> bool {
    if !wants(hooks, action::EFFECT_TICK) {
        return true;
    }
    !Action::new(action::EFFECT_TICK, uuid, kind)
        .key(&effect.key())
        .value(i64::from(amplifier))
        .fire(hooks, world)
        .cancelled
}

/// Bukkit's `PlayerVelocityEvent` of the player `uuid` about to be sent `velocity`: the
/// velocity it gets, `None` when cancelled.
pub fn player_velocity(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    uuid: u128,
    velocity: Vec3,
) -> Option<Vec3> {
    if !wants(hooks, action::PLAYER_VELOCITY) {
        return Some(velocity);
    }
    let f = Action::new(action::PLAYER_VELOCITY, uuid, names::entity_type::PLAYER)
        .to(velocity, 0.0, 0.0)
        .fire(hooks, world);
    (!f.cancelled).then_some(f.to)
}
