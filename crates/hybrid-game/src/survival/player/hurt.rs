//! Damage taken by a player: invulnerability, the hurt pipeline, armour, blocking and kill credit.

use crate::actions::{EffectActions, Game, MobActions, MobCombat};
use hybrid_data::names;

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// `Player.isInvulnerableTo` with `ServerPlayer`'s additions (a client that has not loaded the
/// world takes no damage; a player changing dimension only takes ender pearl damage, even from
/// `/kill`).
pub(super) fn is_invulnerable_to(player: &PlayerData, env: &Env<'_>, kind: DamageKind) -> bool {
    let movement = &player.connection.movement;
    if !movement.has_client_loaded() {
        return true;
    }
    let t = env.types;
    if movement.is_changing_dimension() && t.get(kind).id != names::damage_type::ENDER_PEARL {
        return true;
    }
    let rules = env.rules;
    if t.is(kind, tag::IS_DROWNING) {
        !rules.bool(Rule::DROWNING_DAMAGE)
    } else if t.is(kind, tag::IS_FALL) {
        !rules.bool(Rule::FALL_DAMAGE)
    } else if t.is(kind, tag::IS_FIRE) {
        !rules.bool(Rule::FIRE_DAMAGE)
    } else if t.is(kind, tag::IS_FREEZING) {
        !rules.bool(Rule::FREEZE_DAMAGE)
    } else {
        false
    }
}

/// `Entity.isInvulnerableToBase`'s `Invulnerable` tag: no damage unless the source bypasses
/// invulnerability or comes from a player in creative mode.
fn invulnerable_tag(player: &PlayerData, env: &Env<'_>, source: &DamageSource) -> bool {
    player.survival.invulnerable
        && !env.types.is(source.kind, tag::BYPASSES_INVULNERABILITY)
        && !source.cause_creative_player
}

/// `hurtServer` of a player (`ServerPlayer` → `Player` → `LivingEntity`). Returns whether the
/// damage was taken.
pub fn hurt(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: DamageSource,
    amount: f32,
) -> bool {
    hurt_with(
        entity,
        player,
        env,
        source,
        amount,
        HitFacts::default(),
        (None, None),
        SourceNames::default(),
    )
}

/// Whether the plugins' damage or death events need the UUIDs of a player's attackers.
pub fn wants_attackers(hooks: &dyn crate::hooks::GameHooks) -> bool {
    hooks.wants(crate::hooks::EventKind::EntityDamage)
        || hooks.wants(crate::hooks::EventKind::PlayerDeath)
}

/// [`hurt`] with what it reads of the source's entities and the UUIDs of the causing and direct
/// entities. The plugins' events see the world of `env`; callers that can
/// lend more step through [`PlayerHurt`] themselves.
#[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
pub fn hurt_with(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: DamageSource,
    amount: f32,
    hit: HitFacts<'_>,
    attackers: (Option<u128>, Option<u128>),
    names: SourceNames,
) -> bool {
    let mut hurt = PlayerHurt::new(entity.as_ref().uuid(), source, amount, attackers, names);
    loop {
        if let Some(taken) = hurt.step(entity, player, env, hit) {
            return taken;
        }
        let (hooks, types, world) = (env.hooks, env.types, env.hook_world);
        lend_world(env, entity, player, |lent| {
            hurt.ask(
                hooks,
                types,
                lent.unwrap_or(crate::hooks::DamageWorld::Read(world)),
            );
        });
    }
}

/// A player's `hurtServer` ([`hurt_with`]) in steps. Where a plugin listens to the damage,
/// resurrect or death event, [`Self::step`] stops before it: the caller releases the entities,
/// fires it with its world lent ([`Self::ask`]) and steps on with the answer. Vanilla's
/// effects and random calls keep their order.
#[derive(Debug)]
pub struct PlayerHurt {
    pub(super) uuid: u128,
    pub(super) source: DamageSource,
    pub(super) attackers: (Option<u128>, Option<u128>),
    pub(super) names: SourceNames,
    pub(super) stage: HurtStage,
    /// A death without a hurt ([`PlayerHurt::die`]): no hurt's end.
    pub(super) direct: bool,
    /// What reduces the damage after the plugins' damage event, as it reports them.
    pub(super) reductions: crate::hooks::DamageReductions,
}

/// Where a [`PlayerHurt`] goes on; the stages before a plugin event hold its answer.
#[derive(Debug)]
pub(super) enum HurtStage {
    /// The damage asked for.
    Start(f32),
    /// The damage to apply, `None` when cancelled (`ENTITY_DAMAGE`).
    Damage(Option<f32>),
    /// Dying, with the death protection in a hand while it still saves
    /// (`ENTITY_RESURRECT`).
    Totem {
        tail: HurtTail,
        took_full: bool,
        hand: totem::Hand,
        /// Saved without a totem: a plugin allowed the resurrection the server refused.
        revive: bool,
    },
    /// Dead, with the death the plugins may change (`PLAYER_DEATH`).
    Death {
        tail: HurtTail,
        death: Box<crate::hooks::Death>,
    },
    /// Dead, with the drops the plugins may change (`ENTITY_DROPS`).
    Drops {
        tail: HurtTail,
        drops: Box<DeathDrops>,
    },
    Done,
}

/// What the end of a hurt needs ([`hurt_tail`]).
#[derive(Clone, Copy, Debug)]
pub(super) struct HurtTail {
    pub(super) damage: f32,
    pub(super) blocked_amount: f32,
}

impl PlayerHurt {
    /// The hurt of the player `uuid` by `source` (see [`hurt_with`]).
    pub fn new(
        uuid: u128,
        source: DamageSource,
        amount: f32,
        attackers: (Option<u128>, Option<u128>),
        names: SourceNames,
    ) -> Self {
        PlayerHurt {
            uuid,
            source,
            attackers,
            names,
            stage: HurtStage::Start(amount),
            direct: false,
            reductions: crate::hooks::DamageReductions::default(),
        }
    }

    /// Sets the names and ids of the source's entities (the damage event, the death message),
    /// before the first [`Self::step`].
    pub fn set_names(&mut self, names: SourceNames) {
        self.names = names;
    }

    /// What hurts the player.
    pub fn source(&self) -> &DamageSource {
        &self.source
    }

    /// Goes on to the end (`Some`: whether the damage was taken) or to the next plugin event
    /// (`None`: [`Self::ask`], then step again with the same player).
    pub fn step(
        &mut self,
        entity: &mut EntityMut<'_>,
        player: &mut PlayerData,
        env: &mut Env<'_>,
        hit: HitFacts<'_>,
    ) -> Option<bool> {
        let source = self.source;
        loop {
            match std::mem::replace(&mut self.stage, HurtStage::Done) {
                HurtStage::Start(amount) => {
                    let Some(damage) = hurt_start(entity, player, env, &source, amount, hit) else {
                        return Some(false);
                    };
                    self.stage = HurtStage::Damage(Some(damage));
                    // Paper fires the event after `hurtServer`'s cool-down check: a hit that does
                    // nothing fires none.
                    let s = &player.survival;
                    let nothing = s.cooling_down()
                        && damage <= s.last_hurt
                        && !env.types.is(source.kind, tag::BYPASSES_COOLDOWN);
                    if !nothing && env.hooks.wants(crate::hooks::EventKind::EntityDamage) {
                        self.reductions = reductions(entity, player, env, &source, hit.attackers);
                        return None;
                    }
                }
                HurtStage::Damage(damage) => {
                    let Some(damage) = damage else {
                        return Some(false);
                    };
                    if entity.as_ref().uuid() != self.uuid || player.survival.is_dead_or_dying() {
                        return Some(false);
                    }
                    let names = std::mem::take(&mut self.names);
                    let Some((tail, took_full)) =
                        hurt_apply(entity, player, env, source, damage, hit, names)
                    else {
                        return Some(false);
                    };
                    if !player.survival.is_dead_or_dying() {
                        if took_full {
                            let (id, pos) = (entity.as_ref().id(), entity.as_ref().pos());
                            let sound = env.types.get(source.kind).effects.sound();
                            player_sound(env, id, pos, sound);
                        }
                        return Some(hurt_tail(entity, player, env, source, tail));
                    }
                    let (hand, protectable) = totem::protection(player, env, source.kind);
                    let ask =
                        protectable && env.hooks.wants(crate::hooks::EventKind::EntityResurrect);
                    self.stage = HurtStage::Totem {
                        tail,
                        took_full,
                        hand,
                        revive: false,
                    };
                    if ask {
                        return None;
                    }
                }
                HurtStage::Totem {
                    tail,
                    took_full,
                    hand,
                    revive,
                } => {
                    if totem::save(entity, player, env, hand, revive) {
                        return Some(hurt_tail(entity, player, env, source, tail));
                    }
                    let death = Box::new(die_start(entity, player, env, took_full));
                    self.stage = HurtStage::Death { tail, death };
                    if env.hooks.wants(crate::hooks::EventKind::PlayerDeath) {
                        return None;
                    }
                }
                HurtStage::Death { tail, death } => {
                    if death.cancelled {
                        revive(player, death.revive_health);
                    } else if let Some(drops) = die_drops(entity, player, env, source, *death) {
                        self.stage = HurtStage::Drops { tail, drops };
                        return None;
                    }
                    return Some(!self.direct && hurt_tail(entity, player, env, source, tail));
                }
                HurtStage::Drops { tail, drops } => {
                    die_end(entity, player, env, source, *drops);
                    return Some(!self.direct && hurt_tail(entity, player, env, source, tail));
                }
                HurtStage::Done => return Some(false),
            }
        }
    }

    /// Fires the plugin event [`Self::step`] stopped before, with `world` lent, and keeps
    /// the answer for the next step.
    pub fn ask(
        &mut self,
        hooks: &dyn crate::hooks::GameHooks,
        types: &crate::state::damage::DamageTypes,
        world: crate::hooks::DamageWorld<'_>,
    ) {
        let damage_type = &types.get(self.source.kind).id;
        let (uuid, (attacker, direct)) = (self.uuid, self.attackers);
        let reductions = self.reductions;
        match &mut self.stage {
            HurtStage::Damage(damage) => {
                if let Some(amount) = *damage {
                    *damage = hooks.entity_damage(
                        world,
                        uuid,
                        names::entity_type::PLAYER,
                        damage_type,
                        amount,
                        &reductions,
                        attacker,
                        direct,
                    );
                }
            }
            HurtStage::Totem { hand, revive, .. } => {
                let saved = hooks.entity_resurrect(
                    world.read(),
                    uuid,
                    names::entity_type::PLAYER,
                    hand.is_none(),
                );
                if !saved {
                    *hand = None;
                }
                *revive = saved && hand.is_none();
            }
            HurtStage::Death { death, .. } => {
                hooks.player_death(world, uuid, damage_type, attacker, death);
            }
            HurtStage::Drops { drops, .. } => {
                if let Some(ev) = &mut drops.event {
                    ev.other = attacker.unwrap_or(0);
                    hooks.event(world.read(), ev);
                }
            }
            HurtStage::Start(_) | HurtStage::Done => {}
        }
    }
}

/// The start of `hurtServer` up to the plugins' damage event: the damage after the
/// difficulty, `None` when the player takes none.
fn hurt_start(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: &DamageSource,
    amount: f32,
    hit: HitFacts<'_>,
) -> Option<f32> {
    let types = env.types;
    let kind = source.kind;
    if is_invulnerable_to(player, env, kind)
        || invulnerable_tag(player, env, source)
        || immune_to_damage(entity, player, env, source, hit.attackers)
    {
        return None;
    }
    if player.survival.abilities.invulnerable && !types.is(kind, tag::BYPASSES_INVULNERABILITY) {
        return None;
    }
    if player.survival.is_dead_or_dying() {
        return None;
    }
    crate::survival::shoulder::remove_entities(entity, player, env);
    if types.is(kind, tag::IS_FIRE)
        && player
            .survival
            .effects
            .has(hybrid_item::effect::MobEffect::FIRE_RESISTANCE)
    {
        return None;
    }
    let mut damage = amount;
    if source.scales_with_difficulty(types, source.cause_is_mob) {
        match env.difficulty {
            Difficulty::Peaceful => damage = 0.0,
            Difficulty::Easy => damage = (damage / 2.0 + 1.0).min(damage),
            Difficulty::Normal => {}
            Difficulty::Hard => damage = damage * 3.0 / 2.0,
        }
    }
    Some(damage)
}

/// `dealDefaultKnockback` of a hurt player: away from the source position.
#[inline]
fn deal_default_knockback(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: DamageSource,
    cause_uuid: Option<u128>,
    (id, pos, blocked): (EntityId, Vec3, bool),
) {
    // `dealDefaultKnockback`: away from the source position.
    let (xd, zd) = source.knockback_direction(pos);
    let on_ground = entity.as_ref().flags().contains(EntityFlags::ON_GROUND);
    let resistance = knockback_resistance(player);
    let velocity = entity.as_ref().velocity();
    let v = Game::knockback(
        velocity,
        on_ground,
        f64::from(0.4_f32),
        xd,
        zd,
        resistance,
        // `this.random`: the player's own.
        &mut player.survival.random,
    )
    .and_then(|v| {
        use crate::gameplay_actions::{action, player_knockback, wants};
        if !wants(env.hooks, action::KNOCKBACK) {
            return Some(v);
        }
        let uuid = entity.as_ref().uuid();
        let power = f64::from(0.4_f32) * (1.0 - resistance);
        event_world(env, entity, player, |hooks, world| {
            let by = (source.cause, cause_uuid);
            player_knockback(hooks, world, uuid, by, power, velocity, v)
        })
    });
    if let Some(v) = v {
        // `needsSync`: the viewers get the motion.
        entity.set_velocity(v);
        entity.set_flags(EntityFlags::HAS_IMPULSE, true);
    }
    if !blocked {
        body::indicate_damage(entity, &mut player.survival, env, id, (xd, zd));
    }
}

/// `hurtServer` after the plugins' damage event up to the death check: what the end needs
/// and whether the damage was taken in full, `None` when none was taken.
fn hurt_apply(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: DamageSource,
    damage: f32,
    hit: HitFacts<'_>,
    names: SourceNames,
) -> Option<(HurtTail, bool)> {
    let types = env.types;
    let kind = source.kind;
    let mut damage = damage;
    if damage == 0.0 {
        return None;
    }
    // `LivingEntity.hurtServer`: a hit wakes a sleeper.
    if player.survival.sleeping_pos.is_some() {
        player.survival.wake = true;
    }
    if damage < 0.0 {
        damage = 0.0;
    }
    let (blocked_amount, blocker) = apply_item_blocking(entity, player, env, &source, damage);
    damage -= blocked_amount;
    let blocked = blocked_amount > 0.0;
    // `#damages_helmet` (falling anvils, blocks, stalactites) with a helmet on: `hurtHelmet`
    // (`doHurtEquipment(HEAD)`) and three quarters of the damage.
    if types.is(kind, tag::DAMAGES_HELMET) && !player.inventory.get(39).is_empty() {
        hurt_armor(entity, player, env, &source, damage, 39..40);
        damage *= 0.75;
    }
    if !damage.is_finite() {
        damage = f32::MAX;
    }
    let cause_name = names.cause.as_ref().map(|a| a.name.clone());
    let (source_ids, cause_uuid) = ((names.cause_id, names.direct_id), names.cause_uuid);
    let (responsible_uuid, lives) = (names.responsible_uuid, names.lives);
    let responsible_name = names.responsible.as_deref().cloned();
    let s = &mut player.survival;
    let took_full = if s.cooling_down() && !types.is(kind, tag::BYPASSES_COOLDOWN) {
        if damage <= s.last_hurt {
            return None;
        }
        let delta = damage - s.last_hurt;
        actually_hurt(entity, player, env, source, delta, hit, names);
        player.survival.last_hurt = damage;
        false
    } else {
        s.last_hurt = damage;
        s.damage_cooldown = s.max_damage_cooldown;
        actually_hurt(entity, player, env, source, damage, hit, names);
        player.survival.hurt_time = 10;
        true
    };
    let id = entity.as_ref().id();
    let pos = entity.as_ref().pos();
    // A projectile's owner in another world (`getEntityInAnyDimension`) is remembered there.
    let remote = source.remote.filter(|_| source.cause.is_none());
    // `resolveMobResponsibleForDamage`: the living entity that caused it (no falling block, no
    // arrow without an owner), unless the damage angers nobody.
    let living = source.cause_is_mob || source.responsible_player.is_some();
    let cause = source.cause.filter(|&c| living && c != id).map(Some);
    if let Some(by) = cause.or(remote.map(|_| None))
        && !types.is(kind, tag::NO_ANGER)
    {
        player.survival.last_hurt_by_mob = Some((by, player.survival.tick_count));
        player.survival.last_hurt_by_mob_uuid = cause_uuid.unwrap_or(0);
        player.survival.last_hurt_by_lives.0 = lives.0;
        player.survival.last_hurt_by_elsewhere.0 = remote.map(|r| r.world).filter(|_| by.is_none());
        player.survival.last_hurt_by_names.0 = cause_name;
    }
    // `resolvePlayerResponsibleForDamage`: remembered for 100 ticks.
    let responsible = source.responsible_player.filter(|&b| b != id).map(Some);
    if let Some(by) = responsible.or(remote.map(|_| None)) {
        player.survival.last_hurt_by_player = Some((by, LAST_HURT_BY_PLAYER_MEMORY));
        player.survival.last_hurt_by_player_uuid = responsible_uuid.unwrap_or(0);
        player.survival.last_hurt_by_lives.1 = lives.1;
        player.survival.last_hurt_by_elsewhere.1 = remote.map(|r| r.world).filter(|_| by.is_none());
        player.survival.last_hurt_by_names.1 = responsible_name;
    }
    if took_full
        && blocked
        && let Some(block_sound) = blocker
    {
        // `BlocksAttacks.onBlocked` of the item in use: the block sound, if any, instead of
        // the damage event (an item that broke has no component left: the damage event).
        if let Some(sound) = block_sound {
            let pitch = 0.8 + env.random.next_float() * 0.4;
            let seed = crate::output::sound_seed(env.seeds);
            crate::output::play_sound(
                env.out,
                None,
                pos,
                &sound,
                SoundSource::Players,
                1.0,
                pitch,
                seed,
            );
        }
    } else if took_full {
        env.out.push(Effect::Damage {
            entity: id,
            with_self: true,
            packet: DamageEvent {
                entity_id: entity.as_ref().network_id().0,
                source_type: i32::from(kind.0),
                source_cause_id: source_ids.0.unwrap_or(-1),
                source_direct_id: source_ids.1.unwrap_or(-1),
                // `sourcePositionRaw`: only a position without entities (a source with
                // entities takes theirs).
                source_position: source
                    .position
                    .filter(|_| source.cause.is_none() && source.direct.is_none())
                    .map(|p| hybrid_protocol::types::Vec3 {
                        x: p.x,
                        y: p.y,
                        z: p.z,
                    }),
            },
        });
    }
    if took_full {
        // A player's attack: Paper's `PlayerVelocityEvent` shows the velocity before the hit.
        let attack = kind == types.player_attack || kind == types.mace_smash;
        let before = attack.then(|| entity.as_ref().velocity());
        if !types.is(kind, tag::NO_IMPACT) && (!blocked || damage > 0.0) {
            entity.set_flags(EntityFlags::HURT_MARKED, true);
        }
        let fully_blocked = blocked && damage <= 0.0;
        if !types.is(kind, tag::NO_KNOCKBACK) && !fully_blocked {
            deal_default_knockback(entity, player, env, source, cause_uuid, (id, pos, blocked));
        }
        velocity::hurt_marked(entity, player, env, before);
    }
    Some((
        HurtTail {
            damage,
            blocked_amount,
        },
        took_full,
    ))
}

/// The end of `hurtServer`: the effects' `onMobHurt`, advancements and statistics. Returns
/// whether the damage was taken.
fn hurt_tail(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: DamageSource,
    tail: HurtTail,
) -> bool {
    let HurtTail {
        damage,
        blocked_amount,
    } = tail;
    let blocked = blocked_amount > 0.0;
    let pos = entity.as_ref().pos();
    if !player.survival.effects.is_empty() && (!blocked || damage > 0.0) {
        // `onMobHurt` of the effects (Infested), unless the hit was blocked completely.
        let e = entity.as_ref();
        let look = Game::effect_view_vector(e.rot().x_rot, e.rot().y_rot);
        let height = e.dims().height;
        let s = &mut player.survival;
        Game::on_hurt(
            env.seeds,
            &s.effects,
            &mut s.random,
            env.random,
            pos,
            height,
            look,
            env.out,
        );
    }
    // `ENTITY_HURT_PLAYER`, `DAMAGE_BLOCKED_BY_SHIELD` and the causing player's
    // `PLAYER_HURT_ENTITY` (resolved with the entities: `view::resolve_combat`).
    if source.cause.is_some()
        || source.remote.is_some()
        || player
            .advancements
            .listens(crate::state::advancements::trigger::TriggerKind::ENTITY_HURT_PLAYER)
    {
        player
            .advancements
            .combat
            .push(crate::advancements::view::PendingCombat::Hurt {
                source,
                damage,
                blocked,
            });
    }
    if let Some(v) = damage_stat(blocked_amount) {
        player.stats.award(custom::DAMAGE_BLOCKED_BY_SHIELD, v);
    }
    // `success = !blocked || damage > 0`: a fully blocked hit did not hurt.
    let success = !blocked || damage > 0.0;
    if success {
        player.survival.last_damage = Some((source.kind, env.game_time));
    }
    success
}

/// `Player.actuallyHurt`: apply reductions before recording damage and awarding statistics.
fn actually_hurt(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: DamageSource,
    damage: f32,
    hit: HitFacts<'_>,
    names: SourceNames,
) {
    let types = env.types;
    let kind = source.kind;
    if is_invulnerable_to(player, env, kind)
        || invulnerable_tag(player, env, &source)
        || immune_to_damage(entity, player, env, &source, hit.attackers)
    {
        return;
    }
    let mut damage = damage;
    if !types.is(kind, tag::BYPASSES_ARMOR) {
        // `hurtArmor`, then `getDamageAfterArmorAbsorb` with the equipment's armour.
        hurt_armor(entity, player, env, &source, damage, 36..40);
        let (armor, toughness) = armor_values(player);
        damage = combat::damage_after_absorb_with(damage, armor, toughness, hit.armor);
    }
    // `getDamageAfterMagicAbsorb`: Resistance (with `DAMAGE_RESISTED`), then the protection
    // enchantments.
    if !types.is(kind, tag::BYPASSES_EFFECTS) {
        if !types.is(kind, tag::BYPASSES_RESISTANCE) {
            let before = damage;
            damage = player.survival.effects.resistance_damage(damage);
            if let Some(v) = damage_stat(before - damage) {
                player.stats.award(custom::DAMAGE_RESISTED, v);
            }
        }
        if damage <= 0.0 {
            damage = 0.0;
        }
        if !types.is(kind, tag::BYPASSES_ENCHANTMENTS) && damage > 0.0 {
            let protection = protection(entity, player, env, &source, hit.attackers);
            if protection > 0.0 {
                damage = combat::damage_after_magic_absorb(damage, protection);
            }
        }
    }
    let s = &mut player.survival;
    let remaining = (damage - s.absorption).max(0.0);
    s.absorption -= damage - remaining;
    let absorbed = damage - remaining;
    if absorbed > 0.0
        && let Some(v) = damage_stat(absorbed)
    {
        player.stats.award(custom::DAMAGE_ABSORBED, v);
    }
    if remaining != 0.0 {
        let reason = crate::gameplay_events::exhaustion_reason::DAMAGED;
        exhaust_now(entity, player, env, types.get(kind).exhaustion, reason);
        let s = &mut player.survival;
        let entry = CombatEntry::new(
            &source,
            remaining,
            combat::fall_location(s),
            // `(float)this.mob.fallDistance`.
            s.fall_distance as f32,
            names,
        );
        let alive = s.health > 0.0;
        let change = s
            .combat
            .record_damage(entry, s.tick_count, alive, source.cause.is_some());
        combat_packets(env, entity.as_ref().id(), change);
        let health = s.health - remaining;
        set_health(entity, s, health);
        if let Some(recorded) = &mut player.connection.recorded {
            recorded
                .damage
                .push((types.get(kind).id.clone(), remaining));
        }
        if let Some(v) = damage_stat(remaining) {
            player.stats.award(custom::DAMAGE_TAKEN, v);
            fire_stats(entity, player, env);
        }
        crate::output::game_event(
            env.out,
            crate::game_events::events().entity_damage,
            entity.as_ref().pos(),
            Some(entity.as_ref().id()),
        );
    }
}

/// What reduces a player's damage after the plugins' damage event ([`actually_hurt`] and the
/// helmet of [`hurt_apply`]), as it is now.
fn reductions(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: &DamageSource,
    attackers: Option<&crate::state::damage::Attackers>,
) -> crate::hooks::DamageReductions {
    let (armor, toughness) = armor_values(player);
    crate::hooks::DamageReductions {
        protection: protection_preview(entity, player, env, source, attackers),
        armor,
        toughness,
        resistance: player
            .survival
            .effects
            .amplifier(hybrid_item::effect::MobEffect::RESISTANCE)
            .unwrap_or(-1),
        absorption: player.survival.absorption,
        helmet: !player.inventory.get(39).is_empty(),
    }
}

/// The armour and armour toughness of a player (`getArmorValue`, `ARMOR_TOUGHNESS`): the
/// attribute values with the modifiers its equipment had at the last `detectEquipmentUpdates`,
/// except that broken items lose their modifiers immediately.
pub fn armor_values(player: &PlayerData) -> (f32, f32) {
    (
        Game::player_data_attribute(player, names::attribute::ARMOR, 0.0, 0.0, 30.0).floor() as f32,
        Game::player_data_attribute(player, names::attribute::ARMOR_TOUGHNESS, 0.0, 0.0, 20.0)
            as f32,
    )
}

/// `applyItemBlocking`: the item a player blocks with (`blocks_attacks`, raised for its block
/// delay) takes what its damage reductions resolve for the angle of the hit, loses durability
/// and is put on cool-down by a weapon that disables blocking. Returns the blocked damage
/// and, while the item in use still has the component after the hit, its block sound.
#[allow(
    clippy::option_option,
    reason = "None: absent; Some(None): present but empty, like Vanilla's optional of an optional"
)]
fn apply_item_blocking(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: &DamageSource,
    damage: f32,
) -> (f32, Option<Option<hybrid_item::consumable::Sound>>) {
    use hybrid_protocol::packets::play::serverbound::Hand;
    if damage <= 0.0 {
        return (0.0, None);
    }
    // `getItemBlockingWith`.
    let Some(using) = player.survival.using_item else {
        return (0.0, None);
    };
    let index = match using.hand {
        Hand::MainHand => player.inventory.selected,
        Hand::OffHand => crate::inventory::OFFHAND,
    };
    let stack = player.inventory.get(index).clone();
    if stack.item != using.item || using.emptied {
        return (0.0, None);
    }
    let Some(blocks) = crate::blocking::blocks_attacks(&stack) else {
        return (0.0, None);
    };
    if using.ticks < blocks.block_delay_ticks()
        || blocks.bypassed_by(env.types, source.kind)
        || source.piercing_arrow
    {
        return (0.0, None);
    }
    let pos = entity.as_ref().pos();
    let angle = match source.position {
        Some(at) => {
            // `calculateViewVector(0, yHeadRot)`; `Math.acos` gives NaN past ±1, as in Vanilla.
            let view = Game::mob_view_vector(0.0, entity.as_ref().rot().y_head_rot);
            let to = Vec3::new(at.x - pos.x, 0.0, at.z - pos.z).normalize();
            hybrid_base::jmath::acos(to.dot(view))
        }
        None => f64::from(std::f32::consts::PI),
    };
    let blocked = blocks.resolve_blocked_damage(env.types, source.kind, damage, angle);
    // `hurtBlockingItem`: the use statistic, then the durability (`hurtAndBreak`).
    player.stats.award(
        crate::stats::Stat::of(crate::stats::StatType::Used, stack.item),
        1,
    );
    let points = blocks.item_damage(blocked);
    if points > 0 {
        let creative = player.game_mode == GameMode::Creative;
        let points = item_damage(entity, player, env, &stack, points, creative);
        if points != 0 {
            let d = crate::item::damage(player.inventory.get(index)) + points;
            let slot = if index == crate::inventory::OFFHAND {
                EquipmentSlot::OffHand
            } else {
                EquipmentSlot::MainHand
            };
            if apply_item_damage(entity, player, env, index, slot, d) {
                // `onEquippedItemBroken`: the shield's break event (sound and particles).
                let e = entity.as_ref();
                env.out.push(Effect::Tracking {
                    entity: e.id(),
                    with_self: true,
                    packet: crate::durability::break_packet(e.network_id().0, slot),
                });
                if let Some(u) = player.survival.using_item.as_mut() {
                    // Vanilla keeps using the emptied stack (`onEquippedItemBroken` does not
                    // stop it).
                    u.emptied = true;
                }
            }
        }
    }
    let emptied = player.survival.using_item.is_some_and(|u| u.emptied);
    // `blockUsingItem`: only a living entity that hit directly (no projectile).
    let melee = source.direct.is_some() && source.direct == source.cause;
    if blocked > 0.0 && !env.types.is(source.kind, tag::IS_PROJECTILE) && melee {
        if source.own_blocked_by_item {
            player.survival.blocked_by_item = Some(blocked >= damage);
        } else if blocked < damage
            && let Some(at) = source.position
        {
            // `blockedByItem`: a hit that was not fully blocked pushes the defender back.
            let on_ground = entity.as_ref().flags().contains(EntityFlags::ON_GROUND);
            let resistance = knockback_resistance(player);
            let v = Game::knockback(
                entity.as_ref().velocity(),
                on_ground,
                0.5,
                pos.x - at.x,
                pos.z - at.z,
                resistance,
                &mut player.survival.random,
            );
            if let Some(v) = v {
                entity.set_velocity(v);
            }
        }
        // `Player.blockUsingItem`: weapons that disable blocking put the item on cool-down
        // (`BlocksAttacks.disable`).
        let ticks = blocks.disable_ticks(source.disable_shield_seconds);
        // An item that just broke has no component left (`getItemBlockingWith`).
        if ticks > 0 && !emptied {
            let sink = std::sync::Arc::clone(&player.connection.sink);
            player.survival.cooldowns.add(&stack, ticks, sink.as_ref());
            // `stopUsingItem`: the item (still in hand) vibrates.
            player.set_using_item(None);
            player.survival.stabbed = Vec::new();
            if hybrid_item::consumable::use_vibrations(&stack) {
                crate::output::game_event(
                    env.out,
                    crate::game_events::events().item_interact_finish,
                    pos,
                    Some(entity.as_ref().id()),
                );
            }
            entity.mark_data_dirty();
            if let Some(sound) = &blocks.disabled_sound {
                let seed = crate::output::sound_seed(env.seeds);
                crate::output::play_sound(
                    env.out,
                    None,
                    pos,
                    sound,
                    SoundSource::Players,
                    0.8,
                    0.8 + env.random.next_float() * 0.4,
                    seed,
                );
            }
        }
    }
    (blocked, (!emptied).then_some(blocks.block_sound))
}

/// How long a player remembers the player that hurt it last (`lastHurtByPlayerMemoryTime`).
const LAST_HURT_BY_PLAYER_MEMORY: i32 = 100;

/// Where `getKillCredit` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KillCredit {
    /// In the player's world.
    Here(hybrid_world::entity::EntityId),
    /// A player in another world: its UUID and world number (an `EntityReference` keeps the
    /// player that hurt, wherever it went, until it leaves or respawns).
    Elsewhere(u128, u16),
}

/// `getKillCredit`: `lastHurtByPlayer` where it is found, else `lastHurtByMob` (`true` for
/// `lastHurtByPlayer`). A remembered player that is not found (dead and removed, or gone)
/// gives no credit: the mob is only asked while no player is remembered.
fn credit_of(s: &Survival) -> Option<(KillCredit, bool)> {
    let resolve = |by: Option<hybrid_world::entity::EntityId>, uuid, world: Option<u16>| {
        by.map(KillCredit::Here)
            .or_else(|| world.map(|w| KillCredit::Elsewhere(uuid, w)))
    };
    let (mob_world, player_world) = s.last_hurt_by_elsewhere;
    if let Some((by, _)) = s.last_hurt_by_player {
        return resolve(by, s.last_hurt_by_player_uuid, player_world).map(|c| (c, true));
    }
    s.last_hurt_by_mob
        .and_then(|(by, _)| resolve(by, s.last_hurt_by_mob_uuid, mob_world))
        .map(|c| (c, false))
}

/// The display name of `getKillCredit` for the death message, as it was when it hurt the
/// player (also while it is in another world).
pub fn kill_credit_name(s: &Survival) -> Option<hybrid_protocol::text::Component> {
    match credit_of(s)? {
        (_, true) => s.last_hurt_by_names.1.clone(),
        (_, false) => s.last_hurt_by_names.0.clone(),
    }
}

/// `LivingEntity.getKillCredit`: the player that hurt it last, else the last attacker, while
/// remembered (`baseTick` forgets them), here or in another world.
pub fn kill_credit_at(s: &Survival) -> Option<KillCredit> {
    credit_of(s).map(|(c, _)| c)
}

/// [`kill_credit_at`] in the player's world: `None` while it is in another world.
pub fn kill_credit(s: &Survival) -> Option<hybrid_world::entity::EntityId> {
    match kill_credit_at(s)? {
        KillCredit::Here(id) => Some(id),
        KillCredit::Elsewhere(..) => None,
    }
}
