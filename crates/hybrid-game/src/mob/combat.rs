//! Damage, knockback and death of mobs (`LivingEntity.hurtServer`, `actuallyHurt`,
//! `knockback`, `die`), melee attacks of mobs (`Mob.doHurtTarget`) and of players
//! (`Player.attack`), and experience drops (`ExperienceOrb.award`).

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{
    ArmorStand, DecorationActions, Game, MinecartActions, PlayerActions, VehicleActions,
};

use hybrid_base::Vec3;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::DamageEvent;
use hybrid_world::entity::{EntityFlags, EntityId};

use super::{Kind, MobContext, kinds};
use crate::advancements::trigger::{Event, TriggerKind};
use crate::advancements::view;
use crate::rules::Rule;
use crate::state::Entities;
use crate::state::Level;
use crate::state::damage::{DamageKind, DamageSource, tag};
use crate::survival::player::{self, Env};
use crate::survival::{Effect, play_sound};
use hybrid_gamedata::advancements::predicate::EntityView;

mod hit;
pub use hit::MobHurt;
mod names;

pub use names::{attacker_name, custom_name_of, own_type_name_key, source_names};
pub(crate) use names::{custom_named_item, mob_name};
mod knock;
pub use knock::apply_knockback_by;
pub use knock::knockback;
use knock::knockback_event;

mod death;
pub use death::*;

mod tracker;
use crate::loot::RollLoot as _;
pub use tracker::current as combat_tracker;

/// A damage source caused by an entity (`damageSources().mobAttack(mob)` and friends): the
/// source position is the attacker's.
pub fn entity_source(
    ents: &Entities,
    kind: DamageKind,
    cause: EntityId,
    direct: EntityId,
) -> DamageSource {
    let mut source = DamageSource::of(kind);
    source.cause = Some(cause);
    source.direct = Some(direct);
    if let Some(e) = ents.store.get(direct) {
        source.position = Some(e.pos());
    }
    if let Some(m) = ents.mob(cause) {
        source.cause_is_mob = true;
        source.cause_name = Some(m.kind.translation_key());
    }
    source
}

/// The plugins' `ENTITY_DAMAGE` (Bukkit's `EntityDamageEvent`) of `amount` damage to `target`:
/// the damage to apply, `None` when a plugin cancelled it.
pub(crate) fn plugin_damage(
    level: Option<&Level>,
    ents: &mut Entities,
    env: &Env<'_>,
    target: EntityId,
    source: &DamageSource,
    amount: f32,
) -> Option<f32> {
    damage_event(
        crate::hooks::DamageWorld::Split(level, ents),
        env.hooks,
        env.data,
        env.types,
        target,
        source,
        amount,
    )
}

fn damage_event(
    world: crate::hooks::DamageWorld<'_>,
    hooks: &dyn crate::hooks::GameHooks,
    data: Option<&hybrid_gamedata::GameData>,
    types: &crate::state::damage::DamageTypes,
    target: EntityId,
    source: &DamageSource,
    amount: f32,
) -> Option<f32> {
    let ents = world.read().entities?;
    let Some(e) = ents.store.get(target) else {
        return Some(amount);
    };
    let uuid_of = |id: Option<EntityId>| id.and_then(|i| ents.store.get(i)).map(|e| e.uuid());
    // `getDamageAfterMagicAbsorb`'s protection, for the event's modifiers
    let bypasses = types.is(source.kind, tag::BYPASSES_EFFECTS)
        || types.is(source.kind, tag::BYPASSES_ENCHANTMENTS);
    let protection = if bypasses || !hooks.wants(crate::hooks::EventKind::EntityDamage) {
        0.0
    } else {
        protection_with(
            data,
            ents,
            types,
            target,
            source,
            &mut hybrid_gamedata::enchant::MetChances,
        )
    };
    let (uuid, name) = (e.uuid(), e.kind().name());
    let (cause, direct) = (uuid_of(source.cause), uuid_of(source.direct));
    hooks.entity_damage(
        world,
        uuid,
        name,
        &types.get(source.kind).id,
        amount,
        protection,
        cause,
        direct,
    )
}

/// `invulnerableTime > 10` with no more damage than the last hit (after a helmet's share): the
/// hit does nothing, and the plugins' damage event does not fire (Paper fires it after this
/// check). The mob stops idling all the same (`noActionTime = 0`).
fn within_cooldown(
    ents: &mut Entities,
    types: &crate::state::damage::DamageTypes,
    target: EntityId,
    kind: DamageKind,
    amount: f32,
) -> bool {
    if types.is(kind, tag::BYPASSES_COOLDOWN) {
        return false;
    }
    let max = ents.max_damage_cooldown_of(target);
    let Some(m) = ents.mob_mut(target) else {
        return false;
    };
    if m.damage_cooldown <= max / 2 {
        return false;
    }
    let mut damage = amount.max(0.0);
    if types.is(kind, tag::DAMAGES_HELMET)
        && !m.equipment.get(crate::item::EquipmentSlot::Head).is_empty()
    {
        damage *= 0.75;
    }
    if !damage.is_finite() {
        damage = f32::MAX;
    }
    if damage > m.last_hurt {
        return false;
    }
    m.no_action_time = 0;
    true
}

/// `HANGING_BREAK` (Bukkit's `HangingBreakEvent`) of the hanging entity `id` broken by
/// `source` (`None`: it lost its support, `obstructed`: a block took its place): whether it
/// may break.
pub(crate) fn hanging_break(
    ents: &Entities,
    env: &Env<'_>,
    id: EntityId,
    source: Option<&DamageSource>,
    obstructed: bool,
) -> bool {
    use crate::gameplay_actions::{action, hanging_cause};
    let cause = match source {
        None if obstructed => hanging_cause::OBSTRUCTION,
        None => hanging_cause::PHYSICS,
        Some(s) if env.types.is(s.kind, tag::IS_EXPLOSION) => hanging_cause::EXPLOSION,
        Some(s) if s.cause.is_some() => hanging_cause::ENTITY,
        Some(_) => hanging_cause::DEFAULT,
    };
    crate::gameplay_actions::allowed(ents, action::HANGING_BREAK, id, |a| {
        a.cause(cause)
            .other_of(ents, source.and_then(|s| s.cause.or(s.direct)))
    })
}

/// `hurtServer` of any living entity, decoration or vehicle: players go through the survival
/// logic, mobs through [`hurt_mob`]. Returns whether the damage was taken.
pub fn hurt(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    source: DamageSource,
    amount: f32,
) -> bool {
    let source = with_projectile_motion(ents, source);
    if ents.mob(target).is_some() {
        return hurt_mob(level, ents, env, cx, target, source, amount);
    }
    if ents.special(target).is_some() {
        return super::boss::special::hurt(ents, env, cx, target, &source, amount);
    }
    if ents.decor(target).is_some() {
        return Game::decoration_hurt(level, ents, env, cx, target, &source, amount);
    }
    if ents
        .missile(target)
        .is_some_and(|d| d.kind == super::missile::MissileKind::ShulkerBullet && !d.removed)
    {
        return super::fam::illager::missiles::hurt_bullet(ents, env, cx, target);
    }
    // `BlockAttachedEntity.hurtServer` of a leash knot: a mob's hit needs `mobGriefing`, then
    // it breaks (`kill`, `dropItem`).
    if ents
        .store
        .get(target)
        .is_some_and(|e| e.kind() == hybrid_data::entity::ids::LEASH_KNOT)
    {
        if source.cause.is_some_and(|c| ents.mob(c).is_some())
            && !env.rules.bool(Rule::MOB_GRIEFING)
        {
            return false;
        }
        if cx.discarded.contains(&target) {
            return true;
        }
        if plugin_damage(Some(level), ents, env, target, &source, amount).is_none()
            || !hanging_break(ents, env, target, Some(&source), false)
        {
            return false;
        }
        crate::mob::tame::break_knot(ents, env, target, &mut cx.discarded);
        return true;
    }
    // `VehicleEntity.hurtServer`.
    if ents.minecart(target).is_some() {
        return Game::minecart_hurt(ents, env, cx, target, source, amount);
    }
    if ents.boat(target).is_some() {
        return Game::hurt_boat(ents, env, cx, target, source, amount);
    }
    if ents.player(target).is_none() {
        return false;
    }
    let Some(source) = player_source(ents, env, target, source) else {
        return false;
    };
    let armor =
        super::attack::armor_effectiveness(env.seeds, env.data, ents, env.types, target, &source);
    let attackers = if player::wants_attackers(env.hooks) {
        let uuid_of = |id: Option<EntityId>| id.and_then(|i| ents.store.get(i)).map(|e| e.uuid());
        (uuid_of(source.cause), uuid_of(source.direct))
    } else {
        (None, None)
    };
    let names = source_names(ents, env, &source);
    // The plugins' events of the hurt (damage, knockback, armour, death) see the whole world
    // with the player in it, as in its own tick.
    let hurt = player::lend_player(
        Some(level),
        ents,
        env,
        &mut cx.lend_spares,
        target,
        |entity, data, env| {
            let alive = !data.survival.is_dead_or_dying();
            let hurt = player::hurt_with(
                entity,
                data,
                env,
                source,
                amount,
                armor.as_deref(),
                attackers,
                names,
            );
            let died = alive && data.survival.is_dead_or_dying();
            (hurt, died, data.survival.blocked_by_item.take())
        },
    );
    let Some((hurt, died, blocked_by_item)) = hurt else {
        return false;
    };
    after_player_hit(
        level,
        ents,
        env,
        cx,
        target,
        died,
        source
            .direct
            .filter(|_| source.own_blocked_by_item && blocked_by_item.is_some()),
    );
    hurt
}

pub(super) fn player_source(
    ents: &Entities,
    env: &Env<'_>,
    target: EntityId,
    source: DamageSource,
) -> Option<DamageSource> {
    let mut source = with_blocking_facts(ents, source);
    // `resolvePlayerResponsibleForDamage`: the causing player, or a tame wolf's owner.
    source.responsible_player = source.cause.and_then(|c| {
        if ents.player(c).is_some() {
            return Some(c);
        }
        ents.mob(c)
            .filter(|m| m.kind == Kind::Wolf && m.tame)
            .and_then(|m| super::tame::owner_of(ents, m))
    });
    source.cause_creative_player = source
        .cause
        .and_then(|c| ents.player(c))
        .is_some_and(|p| p.game_mode == hybrid_config::GameMode::Creative);
    // `ServerPlayer.hurtServer`: a player-caused hit (also through projectiles, potions and
    // arrows of a player) fails `canHarmPlayer` (the pvp rule, teams without friendly fire).
    let harmer = source
        .cause
        .filter(|&c| ents.player(c).is_some())
        .or_else(|| {
            source
                .direct
                .and_then(|d| ents.arrow(d))
                .and_then(|a| a.owner)
                .filter(|&o| ents.player(o).is_some())
        });
    if harmer.is_some_and(|h| !super::attack::can_harm_player(ents, env, target, h))
        || source
            .remote
            .is_some_and(|r| !super::attack::can_harm_player_elsewhere(ents, env, target, r.uuid))
    {
        return None;
    }
    Some(source)
}

pub(super) fn after_player_hit(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    died: bool,
    attacker_of_block: Option<EntityId>,
) {
    // The killer's type while it is still there (`ENTITY_KILLED_BY`).
    if died {
        let mut credit = None;
        for effect in env.out.iter_mut().rev() {
            if let Effect::Died {
                victim,
                killer,
                killer_kind,
                ..
            } = effect
                && *victim == target
            {
                *killer_kind = killer.and_then(|k| ents.store.get(k)).map(|e| e.kind());
                credit = *killer;
                break;
            }
        }
        // `ServerPlayer.die` → `createWitherRose(killer)`.
        if let Some(pos) = ents.store.get(target).map(|e| e.pos()) {
            create_wither_rose(level, ents, env, cx, pos, credit);
        }
    }
    Game::apply_pending_teleports(ents, env, target);
    view::resolve_combat(env.data, ents, env.types, target);
    // `blockUsingItem` → the attacker's own `blockedByItem`.
    if let Some(attacker) = attacker_of_block {
        let mut t = super::Tick {
            level,
            ents,
            env,
            cx,
            id: attacker,
        };
        match t.mob_ref().kind {
            Kind::Ravager => super::fam::illager::ravager::blocked_by_item(&mut t, target),
            Kind::Hoglin | Kind::Zoglin if !t.mob_ref().baby => {
                super::fam::brainy::hoglin::throw_target(&mut t, target);
            }
            _ => {}
        }
    }
    // `ServerPlayer.die` → `tellNeutralMobsThatIDied`: at once, so an attacker calms down
    // within its own tick.
    if died && env.rules.bool(Rule::FORGIVE_DEAD_PLAYERS) {
        super::common::tell_neutral_mobs_player_died(ents, target);
    }
}

/// What `applyItemBlocking` of a player needs of the entities: whether a piercing arrow hit
/// and, for a mob's melee hit, `getSecondsToDisableBlocking` of its main hand weapon.
fn with_blocking_facts(ents: &Entities, mut source: DamageSource) -> DamageSource {
    let Some(direct) = source.direct else {
        return source;
    };
    source.piercing_arrow = ents.arrow(direct).is_some_and(|a| a.pierce_level > 0);
    if source.cause != Some(direct) {
        return source;
    }
    // `getSecondsToDisableBlocking`: the `weapon` of the main hand item, unless the attacker
    // uses the item of its other hand (`getActiveItem`).
    let weapon = if let Some(m) = ents.mob(direct) {
        if m.kind == Kind::Warden {
            // `Warden.getSecondsToDisableBlocking`.
            source.disable_shield_seconds = 5.0;
            return source;
        }
        Some(m.equipment.get(crate::item::EquipmentSlot::MainHand))
    } else {
        ents.player(direct).and_then(|p| {
            let off_hand = p.survival.using_item.is_some_and(|u| {
                u.hand == hybrid_protocol::packets::play::serverbound::Hand::OffHand
            });
            (!off_hand).then(|| p.inventory.selected_item())
        })
    };
    source.own_blocked_by_item = ents
        .mob(direct)
        .is_some_and(|m| matches!(m.kind, Kind::Hoglin | Kind::Zoglin | Kind::Ravager));
    if let Some(weapon) = weapon {
        source.disable_shield_seconds =
            crate::item::weapon(weapon).map_or(0.0, |w| w.disable_blocking_for_seconds);
    }
    source
}

/// The motion of a projectile that hits (arrows, tridents, fireballs, thrown items, …: every
/// `Projectile` but potions and fireworks, which push away from their position), for the
/// knockback direction.
fn with_projectile_motion(ents: &Entities, mut source: DamageSource) -> DamageSource {
    if source.projectile_motion.is_some() {
        return source;
    }
    if let Some(e) = source.direct.and_then(|d| ents.store.get(d))
        && matches!(
            e.kind().name(),
            hybrid_data::names::entity_type::ARROW
                | hybrid_data::names::entity_type::SPECTRAL_ARROW
                | hybrid_data::names::entity_type::TRIDENT
                | hybrid_data::names::entity_type::FIREBALL
                | hybrid_data::names::entity_type::SMALL_FIREBALL
                | hybrid_data::names::entity_type::DRAGON_FIREBALL
                | hybrid_data::names::entity_type::WITHER_SKULL
                | hybrid_data::names::entity_type::WIND_CHARGE
                | hybrid_data::names::entity_type::BREEZE_WIND_CHARGE
                | hybrid_data::names::entity_type::SNOWBALL
                | hybrid_data::names::entity_type::ICE_BALL
                | hybrid_data::names::entity_type::EGG
                | hybrid_data::names::entity_type::ENDER_PEARL
                | hybrid_data::names::entity_type::EXPERIENCE_BOTTLE
                | hybrid_data::names::entity_type::LLAMA_SPIT
                | hybrid_data::names::entity_type::SHULKER_BULLET
                | hybrid_data::names::entity_type::FISHING_BOBBER
        )
    {
        source.projectile_motion = Some(e.velocity());
    }
    source
}

/// `isInvulnerableTo` of a mob: also the `Invulnerable` flag, unless the damage bypasses it
/// or comes from a creative player (`isCreativePlayer`).
fn invulnerable_to(
    ents: &Entities,
    env: &Env<'_>,
    target: EntityId,
    source: &DamageSource,
) -> bool {
    let types = env.types;
    let kind = source.kind;
    let Some(e) = ents.store.get(target) else {
        return true;
    };
    let Some(m) = ents.mob(target) else {
        return true;
    };
    let creative = source
        .cause
        .and_then(|c| ents.player(c))
        .is_some_and(|p| p.game_mode == hybrid_config::GameMode::Creative);
    m.removed
        || super::entity_nbt::is_invulnerable(ents, target)
            && !types.is(kind, tag::BYPASSES_INVULNERABILITY)
            && !creative
        || types.is(kind, tag::IS_FIRE)
            && (e.kind().info().fire_immune
                || m.effects
                    .has(hybrid_item::effect::MobEffect::FIRE_RESISTANCE))
        || types.is(kind, tag::IS_FALL) && m.kind.fall_damage_immune(env.data)
}

/// `LivingEntity.hurtServer` of a mob.
pub fn hurt_mob(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    source: DamageSource,
    amount: f32,
) -> bool {
    let mut hit = MobHurt::start(level, ents, env, cx, target, source, amount);
    hit.ask(
        crate::hooks::DamageWorld::Split(Some(level), ents),
        env.hooks,
        env.data,
        env.types,
    );
    hit.finish(level, ents, env, cx)
}

#[allow(
    clippy::too_many_lines,
    reason = "ports Vanilla's `LivingEntity.hurt` in one piece for parity review"
)]
fn apply_hit(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    source: DamageSource,
    amount: f32,
) -> bool {
    let kind = source.kind;
    let types = env.types;
    let max = ents.max_damage_cooldown_of(target);
    let Some(m) = ents.mob_mut(target) else {
        return false;
    };
    if m.is_dead_or_dying() {
        return false;
    }
    let mob_kind = m.kind;
    m.no_action_time = 0;
    let mut damage = amount.max(0.0);
    // `#damages_helmet` with a helmet on: three quarters (`hurtHelmet` wears only players').
    if types.is(kind, tag::DAMAGES_HELMET)
        && !m.equipment.get(crate::item::EquipmentSlot::Head).is_empty()
    {
        damage *= 0.75;
    }
    if !damage.is_finite() {
        damage = f32::MAX;
    }

    let took_full = if m.damage_cooldown > max / 2 && !types.is(kind, tag::BYPASSES_COOLDOWN) {
        if damage <= m.last_hurt {
            return false;
        }
        let delta = damage - m.last_hurt;
        actually_hurt(ents, env, target, source, delta);
        if let Some(m) = ents.mob_mut(target) {
            m.last_hurt = damage;
        }
        false
    } else {
        m.last_hurt = damage;
        m.damage_cooldown = max;
        actually_hurt(ents, env, target, source, damage);
        if let Some(m) = ents.mob_mut(target) {
            m.hurt_time = 10;
        }
        true
    };
    // What the kinds' `actuallyHurt` overrides do after `super.actuallyHurt`.
    if mob_kind.family() != super::Family::Classic {
        let mut h = super::fam::Hurt {
            level,
            ents,
            env,
            cx,
            target,
            source,
        };
        super::fam::actually_hurt(&mut h, mob_kind);
    }
    // `resolveMobResponsibleForDamage` / `resolvePlayerResponsibleForDamage`.
    if let Some(cause) = source.cause {
        let is_player = ents.player(cause).is_some();
        let living = (is_player || ents.mob(cause).is_some())
            && angers(env.data, ents, env.types, target, &source);
        // `resolvePlayerResponsibleForDamage`: a tame wolf's hit counts for its owner (none
        // without an owner).
        let wolf_owner = ents
            .mob(cause)
            .filter(|m| m.kind == Kind::Wolf && m.tame)
            .map(|m| super::tame::owner_of(ents, m));
        if let Some(owner) = wolf_owner
            && let Some(m) = ents.mob_mut(target)
        {
            m.last_hurt_by_player = owner;
            m.last_hurt_by_player_time = if owner.is_some() { 100 } else { 0 };
            m.last_hurt_by_remote = None;
        }
        if let Some(m) = ents.mob_mut(target) {
            if living {
                m.last_hurt_by_mob = Some(cause);
                m.last_hurt_by_mob_time = m.tick_count;
            }
            if is_player {
                m.last_hurt_by_player = Some(cause);
                m.last_hurt_by_player_time = 100;
                m.last_hurt_by_remote = None;
            }
        }
    } else if let Some(remote) = source.remote
        && let Some(m) = ents.mob_mut(target)
    {
        // A player in another world: `lastHurtByPlayer`, and as `lastHurtByMob` it replaces
        // the attacker before (no mob of this world can reach it).
        m.last_hurt_by_player = None;
        m.last_hurt_by_player_time = 100;
        m.last_hurt_by_remote = Some(Box::new(remote));
        if angers(env.data, ents, env.types, target, &source)
            && let Some(m) = ents.mob_mut(target)
        {
            m.last_hurt_by_mob = None;
        }
    }
    let Some(e) = ents.store.get(target) else {
        return false;
    };
    let network_id = e.network_id().0;
    let pos = e.pos();
    if took_full {
        let cause_id = source
            .cause
            .and_then(|c| ents.store.get(c))
            .map_or(-1, |c| c.network_id().0);
        let direct_id = source
            .direct
            .and_then(|c| ents.store.get(c))
            .map_or(-1, |c| c.network_id().0);
        env.out.push(Effect::Tracking {
            entity: target,
            with_self: false,
            packet: SharedPacket::of(&DamageEvent {
                entity_id: network_id,
                source_type: i32::from(kind.0),
                source_cause_id: cause_id,
                source_direct_id: direct_id,
                source_position: None,
            }),
        });
        if let Some(mut e) = ents.store.get_mut(target)
            && !types.is(kind, tag::NO_IMPACT)
        {
            e.set_flags(EntityFlags::HURT_MARKED, true);
        }
        if !types.is(kind, tag::NO_KNOCKBACK) {
            // Against the projectile's motion, else away from `getSourcePosition`: the explicit
            // position, else the direct entity's (a thrown potion pushes away from where it
            // splashed).
            let (xd, zd) = default_knockback_direction(ents, &source, pos);
            let by = source.cause.map(|c| (c, damage, false));
            knock_mob(ents, env, target, f64::from(0.4_f32), xd, zd, by);
        }
    }
    // A death protection that saves the mob plays neither the death nor the hurt sound.
    let dying = ents
        .mob(target)
        .is_some_and(super::MobData::is_dead_or_dying);
    if dying {
        if !mob_totem(level, ents, env, cx, target, source.kind) {
            if took_full {
                let sound = ents
                    .mob(target)
                    .map(|m| kinds::death_sound(level.game_data(), m));
                if let Some(sound) = sound {
                    mob_sound(ents, env, target, sound);
                }
            }
            die(level, ents, env, cx, target, source);
        }
    } else if took_full {
        let vehicle = !ents.passengers_of(target).is_empty();
        let sound = ents.mob_mut(target).map(|m| {
            m.ambient_sound_time = -kinds::ambient_sound_interval(m.kind, vehicle);
            kinds::hurt_sound(env.data, m)
        });
        if let Some(sound) = sound {
            mob_sound(ents, env, target, sound);
        }
    }
    let removed = dying && (ents.store.detached(target) || !ents.store.contains(target));
    if !removed && let Some(m) = ents.mob_mut(target) {
        m.last_damage = Some((kind, env.game_time));
        m.last_damage_cause = source.cause;
    }
    // `onMobHurt` of the effects (Infested).
    let view = ents.store.get(target).map(|e| (e.rot(), e.dims().height));
    if !removed
        && let Some((rot, height)) = view
        && let Some(m) = ents.mob_mut(target).filter(|m| !m.effects.is_empty())
    {
        let look = crate::effect::living::view_vector(rot.x_rot, rot.y_head_rot);
        let fx = std::mem::take(&mut m.effects);
        crate::effect::living::on_hurt(
            env.seeds,
            &fx,
            &mut m.random,
            env.random,
            pos,
            height,
            look,
            env.out,
        );
        m.effects = fx;
    }
    // What the kinds' `hurtServer` overrides do after `super.hurtServer` (even when it died).
    if !removed && mob_kind.family() == super::Family::Classic {
        if mob_kind == Kind::Zombie {
            // `Zombie.hurtServer`: reinforcements on Hard.
            let mut h = super::fam::Hurt {
                level,
                ents,
                env,
                cx,
                target,
                source,
            };
            super::fam::undead::zombies::reinforcements(&mut h);
        }
    } else if !removed {
        let mut h = super::fam::Hurt {
            level,
            ents,
            env,
            cx,
            target,
            source,
        };
        super::fam::after_hurt(&mut h, mob_kind, damage);
    }
    // `PLAYER_HURT_ENTITY` of the player that caused it, also in another world.
    let types = env.types;
    let event = |ents: &Entities| {
        let victim = view::snapshot(env.data, ents, target)
            .unwrap_or_else(|| Box::new(EntityView::new(mob_kind.name(), pos)));
        Event::PlayerHurtEntity(
            victim,
            view::damage_event(env.data, ents, types, &source, damage, damage, false),
        )
    };
    if let Some(player) = source.cause.filter(|&c| ents.player(c).is_some()) {
        view::fire(ents, player, TriggerKind::PLAYER_HURT_ENTITY, event);
    } else if let Some(remote) = source.remote {
        let event = Box::new(event(ents));
        ents.remote_awards.push(view::RemoteAward::Trigger {
            player: remote.uuid,
            world: remote.world,
            kind: TriggerKind::PLAYER_HURT_ENTITY,
            event,
        });
    }
    true
}

/// The direction of `dealDefaultKnockback` for a mob at `pos`: against the projectile's
/// motion, else away from `getSourcePosition` (the explicit position, else the direct
/// entity's).
pub fn default_knockback_direction(
    ents: &Entities,
    source: &DamageSource,
    pos: Vec3,
) -> (f64, f64) {
    match source.projectile_motion {
        Some(m) => (-m.x, -m.z),
        None => source
            .position
            .or_else(|| {
                source
                    .direct
                    .and_then(|d| ents.store.get(d))
                    .map(|e| e.pos())
            })
            .map_or((0.0, 0.0), |p| (p.x - pos.x, p.z - pos.z)),
    }
}

/// `knockback(power, xd, zd, source, damage, comesFromEffect)` of a mob; `by` is the
/// source's causing entity, the damage and `comesFromEffect` (a sulfur cube holding a block
/// takes its own knockback from an entity).
pub fn knock_mob(
    ents: &mut Entities,
    env: &mut Env<'_>,
    target: EntityId,
    power: f64,
    xd: f64,
    zd: f64,
    by: Option<(EntityId, f32, bool)>,
) {
    if let Some((cause, damage, from_effect)) = by
        && super::fam::undead::cubes::knockback(
            ents,
            env,
            target,
            power,
            xd,
            zd,
            cause,
            damage,
            from_effect,
        )
    {
        return;
    }
    apply_knockback_by(env.data, ents, target, power, xd, zd, by.map(|b| b.0));
}

/// The armour and armour toughness of a mob: its attributes with the modifiers of its
/// equipment.
fn mob_armor_values(data: Option<&hybrid_gamedata::GameData>, m: &super::MobData) -> (f32, f32) {
    let mut armor = Vec::new();
    let mut toughness = Vec::new();
    for slot in (0..8).filter_map(crate::item::EquipmentSlot::from_ordinal) {
        let stack = m.equipment.get(slot);
        if stack.is_empty() {
            continue;
        }
        crate::item::attribute_modifiers(
            data,
            stack,
            slot,
            hybrid_data::names::attribute::ARMOR,
            &mut armor,
        );
        crate::item::attribute_modifiers(
            data,
            stack,
            slot,
            hybrid_data::names::attribute::ARMOR_TOUGHNESS,
            &mut toughness,
        );
    }
    let value = |base: f64, mods: &[_], max: f64| {
        if mods.is_empty() {
            base
        } else {
            crate::item::attribute_value(base, mods, 0.0, max)
        }
    };
    (
        value(m.attrs.armor, &armor, 30.0) as f32,
        value(m.attrs.armor_toughness, &toughness, 20.0) as f32,
    )
}

/// `EnchantmentHelper.getDamageProtection` of a mob's equipment (Protection, Fire Protection,
/// ...).
fn mob_protection(
    ents: &Entities,
    env: &mut Env<'_>,
    target: EntityId,
    source: &DamageSource,
) -> f32 {
    protection_with(env.data, ents, env.types, target, source, env.random)
}

/// [`mob_protection`] drawing from `random`.
fn protection_with(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &Entities,
    types: &crate::state::damage::DamageTypes,
    target: EntityId,
    source: &DamageSource,
    random: &mut dyn hybrid_gamedata::enchant::FloatRandom,
) -> f32 {
    let Some(m) = ents.mob(target) else {
        return 0.0;
    };
    let equipment: Vec<(crate::item::EquipmentSlot, &crate::item::ItemStack)> = (0..8)
        .filter_map(crate::item::EquipmentSlot::from_ordinal)
        .map(|s| (s, m.equipment.get(s)))
        .filter(|(_, s)| !s.is_empty() && !crate::item::enchantments(s).is_empty())
        .collect();
    if equipment.is_empty() {
        return 0.0;
    }
    let combat = super::attack::combat_data(data);
    let tags: &dyn hybrid_gamedata::predicate::EntityTags = combat;
    let cx = super::attack::damage_context(data, ents, types, tags, target, source);
    combat
        .enchants
        .damage_protection(data, &equipment, &cx, random)
}

/// `EnchantmentHelper.processMobExperience`: the `mob_experience` effects of a living
/// killer's equipment change the experience of the killed mob.
fn mob_experience(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    types: &crate::state::damage::DamageTypes,
    killed: EntityId,
    killer: Option<EntityId>,
    amount: i32,
) -> i32 {
    use crate::item::{EquipmentSlot, ItemStack};
    let combat = super::attack::combat_data(data);
    let Some(killer) = killer.filter(|_| combat.enchants.has_mob_experience()) else {
        return amount;
    };
    let equipment: Vec<(EquipmentSlot, ItemStack)> = if let Some(p) = ents.player(killer) {
        crate::entity_data::EQUIPMENT_SLOTS
            .iter()
            .map(|&s| (s, p.inventory.equipment(s).clone()))
            .collect()
    } else if let Some(m) = ents.mob(killer) {
        (0..8)
            .filter_map(EquipmentSlot::from_ordinal)
            .map(|s| (s, m.equipment.get(s).clone()))
            .collect()
    } else {
        return amount;
    };
    let equipment: Vec<(EquipmentSlot, &ItemStack)> = equipment
        .iter()
        .filter(|(_, s)| !s.is_empty())
        .map(|(slot, s)| (*slot, s))
        .collect();
    let tags: &dyn hybrid_gamedata::predicate::EntityTags = combat;
    // `Enchantment.entityContext`: only the killed mob and its position.
    let cx = hybrid_gamedata::enchant::EnchantContext {
        types,
        tags,
        this: super::attack::facts(data, ents, killed),
        attacker: None,
        direct_attacker: None,
        attacking_player: None,
        source: None,
        raining: false,
        thundering: false,
        location: None,
        enchantment_active: None,
        block_state: None,
    };
    let Some(m) = ents.mob_mut(killed) else {
        return amount;
    };
    combat
        .enchants
        .mob_experience(data, &equipment, &cx, &mut m.random, amount)
}

/// `EnchantmentHelper.processEquipmentDropChance` for each slot with a drop chance: the
/// `equipment_drops` effects (Looting) of a living killer's equipment change the chances.
fn equipment_drop_chances(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    types: &crate::state::damage::DamageTypes,
    source: &DamageSource,
    chances: [f32; 8],
) -> [f32; 8] {
    use crate::item::{EquipmentSlot, ItemStack};
    let combat = super::attack::combat_data(data);
    let Some(killer) = source
        .cause
        .filter(|_| combat.enchants.has_equipment_drops())
    else {
        return chances;
    };
    let equipment: Vec<(EquipmentSlot, ItemStack)> = if let Some(p) = ents.player(killer) {
        crate::entity_data::EQUIPMENT_SLOTS
            .iter()
            .map(|&s| (s, p.inventory.equipment(s).clone()))
            .collect()
    } else if let Some(m) = ents.mob(killer) {
        (0..8)
            .filter_map(EquipmentSlot::from_ordinal)
            .map(|s| (s, m.equipment.get(s).clone()))
            .collect()
    } else {
        return chances;
    };
    let equipment: Vec<(EquipmentSlot, &ItemStack)> = equipment
        .iter()
        .filter(|(_, s)| !s.is_empty())
        .map(|(slot, s)| (*slot, s))
        .collect();
    let tags: &dyn hybrid_gamedata::predicate::EntityTags = combat;
    // `Enchantment.damageContext` with the killer as the entity (as Vanilla passes it).
    let cx = super::attack::damage_context(data, ents, types, tags, killer, source);
    let random: &mut dyn hybrid_gamedata::enchant::FloatRandom = if ents.player(killer).is_some()
    {
        match ents.player_mut(killer) {
            Some(p) => &mut p.survival.random,
            None => return chances,
        }
    } else {
        match ents.mob_mut(killer) {
            Some(m) => &mut m.random,
            None => return chances,
        }
    };
    chances.map(|c| {
        if c == 0.0 {
            c
        } else {
            combat
                .enchants
                .equipment_drop_chance(data, &equipment, &cx, random, c)
        }
    })
}

/// `EnchantmentHelper.isImmuneToDamage` of a mob's equipment (Frost Walker on magma).
fn immune_to_damage(
    ents: &Entities,
    env: &mut Env<'_>,
    target: EntityId,
    source: &DamageSource,
) -> bool {
    let Some(m) = ents.mob(target) else {
        return false;
    };
    let equipment: Vec<(crate::item::EquipmentSlot, &crate::item::ItemStack)> = (0..8)
        .filter_map(crate::item::EquipmentSlot::from_ordinal)
        .map(|s| (s, m.equipment.get(s)))
        .filter(|(_, s)| !s.is_empty() && !crate::item::enchantments(s).is_empty())
        .collect();
    if equipment.is_empty() {
        return false;
    }
    let combat = super::attack::combat_data(env.data);
    let tags: &dyn hybrid_gamedata::predicate::EntityTags = combat;
    let cx = super::attack::damage_context(env.data, ents, env.types, tags, target, source);
    combat
        .enchants
        .immune_to_damage(env.data, &equipment, &cx, env.random)
}

/// `LivingEntity.actuallyHurt` of a mob: armour, then health.
fn actually_hurt(
    ents: &mut Entities,
    env: &mut Env<'_>,
    target: EntityId,
    source: DamageSource,
    damage: f32,
) {
    let types = env.types;
    let effectiveness =
        super::attack::armor_effectiveness(env.seeds, env.data, ents, types, target, &source);
    // `EnchantmentHelper.getDamageProtection` of the mob's equipment.
    let protection = if types.is(source.kind, tag::BYPASSES_EFFECTS)
        || types.is(source.kind, tag::BYPASSES_ENCHANTMENTS)
    {
        0.0
    } else {
        mob_protection(ents, env, target, &source)
    };
    let Some(m) = ents.mob_mut(target) else {
        return;
    };
    // `Animal.actuallyHurt`: `resetLove()` (only animals are ever in love).
    m.in_love = 0;
    let mut damage = damage;
    if !types.is(source.kind, tag::BYPASSES_ARMOR) {
        // `getArmorValue` and `ARMOR_TOUGHNESS` with the equipment's modifiers.
        let (armor, toughness) = mob_armor_values(env.data, m);
        damage = crate::survival::combat::damage_after_absorb_with(
            damage,
            armor,
            toughness,
            effectiveness.as_deref(),
        );
    }
    // `getDamageAfterMagicAbsorb`: Resistance.
    let mut resisted = 0.0;
    if !types.is(source.kind, tag::BYPASSES_EFFECTS) {
        if !types.is(source.kind, tag::BYPASSES_RESISTANCE) {
            let before = damage;
            damage = m.effects.resistance_damage(damage);
            resisted = before - damage;
        }
        if damage <= 0.0 {
            damage = 0.0;
        } else if protection > 0.0 {
            damage = crate::survival::combat::damage_after_magic_absorb(damage, protection);
        }
    }
    // `Witch.getDamageAfterMagicAbsorb`: nothing of what it caused itself (its own potions).
    if m.kind == super::Kind::Witch && source.cause == Some(target) {
        damage = 0.0;
    }
    damage = super::fam::absorb(m, &source, env, damage);
    // Absorption takes the damage first.
    let remaining = (damage - m.absorption).max(0.0);
    m.absorption -= damage - remaining;
    let absorbed = damage - remaining;
    let damage = remaining;
    if damage != 0.0 {
        let alive = m.health > 0.0 && !m.dead;
        tracker::record(ents, env, target, source, damage, alive);
        if let Some(m) = ents.mob_mut(target) {
            m.health = (m.health - damage).max(0.0);
        }
        if let Some(mut e) = ents.store.get_mut(target) {
            e.mark_data_dirty();
        }
        let event = crate::game_events::events().entity_damage;
        super::animal::entity_game_event(ents, env, target, event, Some(target));
    }
    // `DAMAGE_DEALT_RESISTED` and `DAMAGE_DEALT_ABSORBED` of the player that caused it.
    if let Some(p) = source.cause.and_then(|c| ents.player_mut(c)) {
        if let Some(v) = crate::survival::player::damage_stat(resisted) {
            p.stats
                .award(crate::stats::custom::DAMAGE_DEALT_RESISTED, v);
        }
        if let Some(v) = crate::survival::player::damage_stat(absorbed) {
            p.stats
                .award(crate::stats::custom::DAMAGE_DEALT_ABSORBED, v);
        }
    }
}

/// `resolveMobResponsibleForDamage` / `resolvePlayerResponsibleForDamage` without damage
/// (`Creaking.blameSourceForDamage`): the responsible player, if any.
pub fn blame(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    types: &crate::state::damage::DamageTypes,
    target: EntityId,
    source: &DamageSource,
) -> Option<EntityId> {
    let cause = source.cause?;
    let is_player = ents.player(cause).is_some();
    let living =
        (is_player || ents.mob(cause).is_some()) && angers(data, ents, types, target, source);
    let m = ents.mob_mut(target)?;
    if living {
        m.last_hurt_by_mob = Some(cause);
        m.last_hurt_by_mob_time = m.tick_count;
    }
    if is_player {
        m.last_hurt_by_player = Some(cause);
        m.last_hurt_by_player_time = 100;
    }
    is_player.then_some(cause)
}

/// The conditions of `resolveMobResponsibleForDamage` on the damage: not `#no_anger`
/// (`mob_attack_no_aggro`), and no wind charge damage to a `#no_anger_from_wind_charge` mob.
fn angers(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &Entities,
    types: &crate::state::damage::DamageTypes,
    target: EntityId,
    source: &DamageSource,
) -> bool {
    if types.is(source.kind, crate::state::damage::tag::NO_ANGER) {
        return false;
    }
    let id = types.get(source.kind).id.as_str();
    !(id == hybrid_data::names::damage_type::WIND_CHARGE
        && ents.store.get(target).is_some_and(|e| {
            crate::status::entity_in_tag(
                data,
                e.kind(),
                hybrid_data::tags::entity_type::NO_ANGER_FROM_WIND_CHARGE,
            )
        }))
}

/// `getVoicePitch`: two draws around 1 (1.5 for babies, 2 for baby zombie villagers), the
/// bat's a little lower; the happy ghast's is constant (no draws).
pub fn voice_pitch(m: &mut super::MobData) -> f32 {
    if m.kind == Kind::HappyGhast {
        return 1.0;
    }
    let a = m.random.next_float();
    let b = m.random.next_float();
    let base = match (m.baby, m.kind) {
        (true, Kind::ZombieVillager) => 2.0,
        (true, _) => 1.5,
        (false, _) => 1.0,
    };
    let pitch = (a - b) * 0.2 + base;
    if m.kind == Kind::Bat {
        pitch * 0.95
    } else {
        pitch
    }
}

/// Plays a mob's sound at its position with its volume and voice pitch (`makeSound`).
pub fn mob_sound(ents: &mut Entities, env: &mut Env<'_>, id: EntityId, sound: &str) {
    let Some(pos) = ents.store.get(id).map(|e| e.pos()) else {
        return;
    };
    let Some(m) = ents.mob_mut(id) else {
        return;
    };
    let volume = super::fam::mob_sound_volume(m);
    let pitch = voice_pitch(m);
    // `playSound` checks `isSilent` after the pitch is drawn.
    if m.silent {
        return;
    }
    let source = m.sound_source();
    let seed = crate::output::sound_seed(env.seeds);
    play_sound(env.out, None, pos, sound, source, volume, pitch, seed);
}

/// `Mob.doHurtTarget`: a melee hit with the mob's attack damage.
pub fn mob_attack(
    data: Option<&hybrid_gamedata::GameData>,
    t: &mut super::Tick<'_, '_>,
    target: EntityId,
) -> bool {
    // `Creeper.doHurtTarget`: a creeper's melee hit does nothing.
    if t.mob_ref().kind == Kind::Creeper {
        return true;
    }
    if t.mob_ref().kind.family() != super::Family::Classic
        && let Some(r) = super::fam::do_hurt_target(t, target)
    {
        return r;
    }
    base_mob_attack(data, t, target)
}

/// `Mob.doHurtTarget` itself (families call it from their override).
/// `getAttributeValue(ATTACK_DAMAGE)`: the mob's attack damage with the attribute modifiers of
/// its equipment (a vex's iron sword, a vindicator's axe).
pub fn attack_damage(data: Option<&hybrid_gamedata::GameData>, m: &super::MobData) -> f32 {
    let mut mods = Vec::new();
    for slot in (0..8).filter_map(crate::item::EquipmentSlot::from_ordinal) {
        crate::item::attribute_modifiers(
            data,
            m.equipment.get(slot),
            slot,
            hybrid_data::names::attribute::ATTACK_DAMAGE,
            &mut mods,
        );
    }
    let value = if mods.is_empty() {
        m.attrs.attack_damage
    } else {
        crate::item::attribute_value(m.attrs.attack_damage, &mods, 0.0, 2048.0)
    };

    value as f32
}

pub fn base_mob_attack(
    data: Option<&hybrid_gamedata::GameData>,
    t: &mut super::Tick<'_, '_>,
    target: EntityId,
) -> bool {
    use hybrid_gamedata::predicate::EntityTags;
    let weapon = t
        .mob_ref()
        .equipment
        .get(crate::item::EquipmentSlot::MainHand)
        .clone();
    // `weapon.getDamageSource(this)`: the weapon's `damage_type`, else `mob_attack`.
    let kind = crate::item::damage_type(&weapon)
        .as_deref()
        .and_then(|n| t.env.types.kind(n))
        .unwrap_or(t.env.types.mob_attack);
    let source = entity_source(t.ents, kind, t.id, t.id);
    let combat = super::attack::combat_data(data);
    let tags: &dyn EntityTags = combat;
    // `EnchantmentHelper.modifyDamage` of the weapon.
    let damage = attack_damage(data, t.mob_ref());
    let damage = if weapon.is_empty() {
        damage
    } else {
        let ecx = super::attack::damage_context(data, t.ents, t.env.types, tags, target, &source);
        combat
            .enchants
            .modify_damage(data, &weapon, &ecx, t.env.random, damage)
    };
    let hurt_ok = hurt(t.level, t.ents, t.env, t.cx, target, source, damage);
    if hurt_ok {
        // `getKnockback`: the attribute through the weapon's enchantments, halved.
        let base = t.mob_ref().attrs.attack_knockback as f32;
        let kb = if weapon.is_empty() {
            base
        } else {
            let ecx =
                super::attack::damage_context(data, t.ents, t.env.types, tags, target, &source);
            combat
                .enchants
                .modify_knockback(data, &weapon, &ecx, t.env.random, base)
        } / 2.0;
        let living = t.ents.mob(target).is_some() || t.ents.player(target).is_some();
        if kb > 0.0 && living {
            let rad = f64::from(t.core().rot().y_rot * super::DEG_TO_RAD);
            let (sin, cos) = (
                f64::from(hybrid_base::math::sin(rad)),
                f64::from(hybrid_base::math::cos(rad)),
            );
            let by = Some((t.id, damage, true));
            knock_living(t.ents, t.env, target, f64::from(kb), sin, -cos, by);
            let v = t.velocity();
            t.set_velocity(v.multiply(0.6, 1.0, 0.6));
        }
        // `weaponItem.hurtEnemy` wears nothing: only `Player.attack` runs `postHurtEnemy`.
        // `EnchantmentHelper.doPostAttackEffects`: the target's equipment (Thorns), then the
        // weapon (Fire Aspect).
        let weapon = (!weapon.is_empty()).then_some(&weapon);
        super::attack::post_attack(t.level, t.ents, t.env, t.cx, target, &source, weapon);
        t.mob().last_hurt_mob = Some(target);
        kinds::after_attack(t, target);
    }
    hurt_ok
}

/// Knocks a player or a mob back (`LivingEntity.knockback`).
pub fn knock_living(
    ents: &mut Entities,
    env: &mut Env<'_>,
    target: EntityId,
    power: f64,
    xd: f64,
    zd: f64,
    by: Option<(EntityId, f32, bool)>,
) {
    if ents.mob(target).is_some() {
        knock_mob(ents, env, target, power, xd, zd, by);
        return;
    }
    // `KNOCKBACK_RESISTANCE`: netherite armour, attribute modifiers and commands.
    let resistance = super::attack::knockback_resistance(ents, target);
    let Some((e, p)) = ents.player_entity_mut(target) else {
        return;
    };
    let on_ground = e.as_ref().flags().contains(EntityFlags::ON_GROUND);
    let velocity = e.as_ref().velocity();
    // `this.random`: the player's own.
    let Some(v) = knockback(
        velocity,
        on_ground,
        power,
        xd,
        zd,
        resistance,
        &mut p.survival.random,
    ) else {
        return;
    };
    let power = power * (1.0 - resistance);
    let Some(v) = knockback_event(ents, target, by.map(|b| b.0), power, velocity, v) else {
        return;
    };
    // `needsSync`: the viewers get the motion; the player itself only through the
    // `hurtMarked` of a hit that took full damage.
    if let Some(mut e) = ents.store.get_mut(target) {
        e.set_velocity(v);
        e.set_flags(EntityFlags::HAS_IMPULSE, true);
    }
}

/// The drops of the mob's `entities/<type>` loot table from the data packs, `None` without
/// that table.
fn table_loot(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    target: EntityId,
    source: &DamageSource,
) -> Option<Vec<crate::item::ItemStack>> {
    let name = ents.store.get(target)?.kind().info().name;
    let (ns, path) = name.split_once(':').unwrap_or(("minecraft", name));
    // `Mob.getLootTable`: `DeathLootTable` replaces the type's table.
    let (replaced, seed) = ents.extra(target).map_or((None, 0), |x| {
        (x.death_loot_table.clone(), x.death_loot_seed)
    });
    let table = replaced
        .clone()
        .unwrap_or_else(|| format!("{ns}:entities/{path}"));
    let drops = named_table_loot(level, ents, env, target, source, &table, seed);
    if replaced.is_none() {
        return drops;
    }
    // `Mob.dropFromLootTable` forgets its `DeathLootTable`.
    if let Some(x) = ents.extra_mut(target) {
        x.death_loot_table = None;
    }
    // An unknown table is the empty one: nothing drops.
    Some(drops.unwrap_or_default())
}

/// `dropFromLootTable` of the loot table `table` for the dying `target`; a `seed` of 0 means
/// none.
fn named_table_loot(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    target: EntityId,
    source: &DamageSource,
    table: &str,
    seed: i64,
) -> Option<Vec<crate::item::ItemStack>> {
    let data = level.game_data()?;
    if !data.loot.contains(table) {
        return None;
    }
    let this = super::attack::facts(env.data, ents, target)?;
    // A player in another world is known by its type only.
    let remote_player = hybrid_gamedata::predicate::EntityFacts {
        kind: Some(hybrid_data::entity::ids::PLAYER),
        ..Default::default()
    };
    let attacker = source
        .cause
        .and_then(|c| super::attack::facts(env.data, ents, c))
        .or(source.remote.map(|_| remote_player));
    let direct = source
        .direct
        .and_then(|c| super::attack::facts(env.data, ents, c));
    let m = ents.mob(target)?;
    let last_hurt_by_player = death::last_hurt_by_player(ents, m);
    let attacking_player = match last_hurt_by_player {
        Some(death::LastPlayer::Here(p)) => Some(p),
        _ => None,
    };
    let last_player = match last_hurt_by_player {
        Some(death::LastPlayer::Here(p)) => super::attack::facts(env.data, ents, p),
        Some(death::LastPlayer::Elsewhere(_)) => Some(remote_player),
        None => None,
    };
    // `ATTACKING_ENTITY`'s equipment: a mob killer's Looting counts like a player's.
    let killer_equipment = source
        .cause
        .map(|c| super::attack::equipment(ents, c))
        .unwrap_or_default();
    let ench_level = |name: &str| data.equipment_enchantment_level(&killer_equipment, name);
    let entity = crate::loot::EntityLootContext {
        this,
        attacker,
        direct_attacker: direct,
        last_damage_player: last_player,
        source: Some(hybrid_gamedata::predicate::SourceFacts {
            kind: source.kind,
            is_direct: source.cause.is_some() && source.cause == source.direct,
            direct,
            cause: attacker,
        }),
        types: env.types,
        tags: data,
        attacker_enchantment_level: &ench_level,
        ids: crate::loot::LootEntities {
            attacker: source.cause,
            direct_attacker: source.direct,
            attacking_player,
        },
    };
    let origin = ents.store.get(target).map(|e| e.pos());
    let world = crate::loot::LevelLootWorld::of(level, &*ents, Some(target));
    let none = |_: &str| 0;
    let in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
    let empty = crate::item::ItemStack::default();
    let ctx = crate::loot::BlockLootContext {
        state: hybrid_data::block::BlockState::AIR,
        tool: &empty,
        enchantment_level: &none,
        item_in_tag: &in_tag,
        explosion_radius: None,
        this_present: true,
        entity: Some(&entity),
        block_entity: None,
        this_entity: Some(target),
        origin,
        block_entity_nbt: None,
        world: world.as_ref().map(crate::loot::LevelLootWorld::as_dyn),
    };
    let mut out = Vec::new();
    if seed == 0 {
        // `dropFromLootTable` without a loot table seed: the table's random sequence, else
        // the level random.
        data.loot
            .roll_table(level, table, &ctx, env.random, &mut out);
    } else {
        let mut random = hybrid_base::random::LegacyRandom::new(seed);
        data.loot
            .table_drops(env.data, table, &ctx, &mut random, &mut out);
    }
    Some(out)
}
