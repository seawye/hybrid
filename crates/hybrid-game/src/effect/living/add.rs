//! Moved out of the parent module to keep it within the file size limit.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// `player.addEffect` from a block entity (beacon powers, conduit power): see
/// [`add_detached`].
pub fn add_to_player(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    player: EntityId,
    new: EffectInstance,
) -> bool {
    add_detached_by(data, ents, player, new, None, active::effect_cause::BEACON)
}

/// `addEffect` on a player or mob outside its tick and without the world's environment
/// (beacons, conduits, bosses, trial spawners), with `canBeAffected`: non-instant effects; the
/// packets, flags, attributes and the sound follow with the entity's next tick. Returns
/// whether the effect changed.
pub fn add_detached(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    id: EntityId,
    new: EffectInstance,
) -> bool {
    add_detached_from(data, ents, id, new, None)
}

/// [`add_detached`] with the entity that applies the effect (`addEffect(effect, source)`).
pub fn add_detached_from(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    id: EntityId,
    new: EffectInstance,
    source: Option<EntityId>,
) -> bool {
    add_detached_by(data, ents, id, new, source, active::effect_cause::UNKNOWN)
}

/// [`add_detached_from`] for a plugin `cause` (`effect_cause`).
pub fn add_detached_by(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    id: EntityId,
    new: EffectInstance,
    source: Option<EntityId>,
    cause: u32,
) -> bool {
    !new.effect.is_instantaneous() && add_bare(data, ents, id, new, source, cause)
}

/// `addEffect` from a command (`/effect give`) on a player or mob of this world, with
/// `canBeAffected`: like [`add_detached`], but instantaneous effects are kept too and apply
/// with the entity's next effect tick (`InstantenousMobEffect.shouldApplyEffectTickThisTick`).
/// Returns whether the effect changed.
pub fn add_queued(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    id: EntityId,
    new: EffectInstance,
) -> bool {
    add_queued_from(data, ents, id, new, None)
}

/// [`add_queued`] with the entity that applies the effect (`addEffect(effect, source)`, the
/// command source's entity of `/effect give`).
pub fn add_queued_from(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    id: EntityId,
    new: EffectInstance,
    source: Option<EntityId>,
) -> bool {
    add_bare(data, ents, id, new, source, active::effect_cause::COMMAND)
}

/// [`add_queued`] for a plugin's call (Bukkit's cause `PLUGIN`).
pub fn add_queued_by_plugin(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    id: EntityId,
    new: EffectInstance,
) -> bool {
    add_bare(data, ents, id, new, None, active::effect_cause::PLUGIN)
}

/// A plugin adding an effect outside a tick can lend the entire level to the event.
pub fn add_in_level(
    data: Option<&hybrid_gamedata::GameData>,
    level: &mut Level,
    id: EntityId,
    new: EffectInstance,
) -> bool {
    let Some(gate) = bare::Gate::of(&level.entities, id, None) else {
        return add_queued_by_plugin(data, &mut level.entities, id, new);
    };
    let Some(e) = level.entities.store.get(id) else {
        return false;
    };
    let kind = e.kind();
    let at = (e.network_id().0, e.pos());
    if !super::super::can_be_affected(data, kind, new.effect)
        || super::super::refuses_all_effects(kind)
    {
        return false;
    }
    let Some(fx) = level.entities.effects_mut(id) else {
        return false;
    };
    fx.set_cause(active::effect_cause::PLUGIN);
    let gate = Some(gate);
    let gone = ActiveEffects::default();
    if level.entities.mob(id).is_some() {
        let m = bare::Holder::Level { level, id, gone };
        return active::add_from(&mut BareMobHost { m, kind, gate }, new, None);
    }
    let player = bare::Holder::Level { level, id, gone };
    let changed = active::add_from(&mut BareHost { player, gate }, new, None);
    if let Some(player) = level.entities.player_mut(id) {
        send_now(player, at);
    }
    changed
}

/// Apply an effect to the live survival state while the player handles a packet.
/// The regular effect sync sends the update with the player's tick.
pub fn add_lent(
    ents: &Entities,
    id: EntityId,
    survival: &mut crate::survival::Survival,
    new: EffectInstance,
) -> bool {
    let gate = bare::Gate::of(ents, id, None);
    if gate.is_some() {
        survival.effects.set_cause(active::effect_cause::PLUGIN);
    }
    let player = bare::Holder::Lent(survival, ents);
    active::add_from(&mut BareHost { player, gate }, new, None)
}

pub(super) fn add_bare(
    game_data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    id: EntityId,
    new: EffectInstance,
    source: Option<EntityId>,
    cause: u32,
) -> bool {
    let Some(kind) = ents.store.get(id).map(|e| e.kind()) else {
        return false;
    };
    if !super::super::can_be_affected(game_data, kind, new.effect)
        || super::super::refuses_all_effects(kind)
    {
        return false;
    }
    let gate = bare::Gate::of(ents, id, source);
    if ents.mob(id).is_some() {
        let Some(m) = bare::Holder::of(ents, id, gate.as_ref()) else {
            return false;
        };
        let mut host = BareMobHost { m, kind, gate };
        if host.wants_effect_changes() {
            host.effects().set_cause(cause);
        }
        return active::add_from(&mut host, new, source);
    }
    let Some(at) = ents.store.get(id).map(|e| (e.network_id().0, e.pos())) else {
        return false;
    };
    let Some(player) = bare::Holder::of(ents, id, gate.as_ref()) else {
        return false;
    };
    let mut host = BareHost { player, gate };
    if host.wants_effect_changes() {
        host.effects().set_cause(cause);
    }
    let changed = active::add_from(&mut host, new, source);
    if let Some(data) = ents.player_mut(id) {
        send_now(data, at);
    }
    changed
}

/// `onEffectAdded` and its kin outside the player's tick: the effect packets go out at once,
/// the sounds with the player's next tick.
fn send_now(player: &mut PlayerData, (network_id, pos): (i32, hybrid_base::Vec3)) {
    for sound in send_player_events(network_id, pos, player) {
        player.survival.effects.push_sound(&sound);
    }
}

/// `addEffect(effect, source)` on any living entity: players and mobs, with `canBeAffected`.
/// Returns whether the effect changed.
pub fn add_to_entity(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    new: EffectInstance,
) -> bool {
    add_to_entity_from(level, ents, env, cx, target, new, None)
}

/// [`add_to_entity`] with the entity that applies the effect (`addEffect(effect, source)`).
pub fn add_to_entity_from(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    new: EffectInstance,
    source: Option<EntityId>,
) -> bool {
    add_to_entity_by(
        level,
        ents,
        env,
        cx,
        target,
        new,
        source,
        active::effect_cause::UNKNOWN,
    )
}

/// [`add_to_entity_from`] for a plugin `cause` (`effect_cause`).
#[allow(
    clippy::too_many_arguments,
    reason = "add_to_entity_from's with the cause"
)]
pub fn add_to_entity_by(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    new: EffectInstance,
    source: Option<EntityId>,
    cause: u32,
) -> bool {
    let Some(kind) = ents.store.get(target).map(|e| e.kind()) else {
        return false;
    };
    if !super::super::can_be_affected(env.data, kind, new.effect)
        || super::super::refuses_all_effects(kind)
    {
        return false;
    }
    with_host(level, ents, env, cx, target, |host| {
        if host.wants_effect_changes() {
            host.effects().set_cause(cause);
        }
        active::add_from(host, new, source)
    })
    .unwrap_or(false)
}

/// `removeEffect` (with `only`) or `removeAllEffects` from a command (`/effect clear`) on a
/// player or mob of this world: Bukkit's `EntityPotionEffectEvent` (cause `COMMAND`) per
/// effect first while plugins listen; the sync follows with the entity's next tick. Returns
/// whether any effect was removed.
pub fn remove_queued(ents: &mut Entities, id: EntityId, only: Option<MobEffect>) -> bool {
    let Some(kind) = ents.store.get(id).map(|e| e.kind()) else {
        return false;
    };
    let gate = bare::Gate::of(ents, id, None);
    let cause = active::effect_cause::COMMAND;
    let remove = |host: &mut dyn EffectHost| match only {
        Some(effect) => active::remove_by(host, effect, cause),
        None => active::clear_by(host, cause),
    };
    if ents.mob(id).is_some() {
        let Some(m) = bare::Holder::of(ents, id, gate.as_ref()) else {
            return false;
        };
        return remove(&mut BareMobHost { m, kind, gate });
    }
    let Some(at) = ents.store.get(id).map(|e| (e.network_id().0, e.pos())) else {
        return false;
    };
    let Some(player) = bare::Holder::of(ents, id, gate.as_ref()) else {
        return false;
    };
    let mut host = BareHost { player, gate };
    let removed = remove(&mut host);
    if let Some(data) = ents.player_mut(id) {
        send_now(data, at);
    }
    removed
}
