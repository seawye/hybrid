//! `Player.attack`: melee attacks of players on mobs and players with the held item's attack
//! damage and speed, the attack cooldown, critical hits, sweeping, knockback and the combat
//! effects of enchantments (damage, knockback, post attack effects like Fire Aspect), and the
//! weapon's durability.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{ArmorStand, ExperienceOrbActions, Game, RaidActions, SpearActions};
use hybrid_data::names;

use hybrid_base::Vec3;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{Animate, SetEntityMotion, SoundSource};
use hybrid_protocol::types::LpVec3;
use hybrid_world::entity::{EntityFlags, EntityId};

use super::MobContext;
use super::combat::{self, entity_source};
use crate::item::{self, EquipmentSlot, ItemStack};
use crate::loot::EnchantWorld;
use crate::state::Entities;
use crate::state::Level;
use crate::state::damage::DamageSource;
use crate::state::player::connection::AttackPose;
use crate::survival::player::{self, Env};
use crate::survival::{Effect, play_sound};
use hybrid_gamedata::enchant::Enchantments;
use hybrid_gamedata::enchant::Party;
use hybrid_gamedata::enchant::{ContextEntities, EnchantContext};
use hybrid_gamedata::predicate::{EntityFacts, EntityTags, SourceFacts};

mod teams;

pub use teams::{
    can_harm_player, can_harm_player_elsewhere, is_allied, team_of, teams_allow_damage,
};
mod wear;
pub(crate) use wear::hurt_inventory_item;
use wear::hurt_mob_equipment;

mod enchant_effects;
mod mace;
mod player_hit;
pub use enchant_effects::*;
pub use mace::*;
pub use player_hit::{PlayerHit, attackers, step_player_hurt};

/// Entity type tags when no data packs are loaded.
/// The loaded game data with the enchantments and entity tags (empty without data packs).
pub fn combat_data(data: Option<&hybrid_gamedata::GameData>) -> &hybrid_gamedata::GameData {
    static EMPTY: std::sync::OnceLock<hybrid_gamedata::GameData> = std::sync::OnceLock::new();
    data.unwrap_or_else(|| EMPTY.get_or_init(Default::default))
}

/// The facts predicates test of a living entity.
pub fn facts(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &Entities,
    id: EntityId,
) -> Option<EntityFacts> {
    let e = ents.store.get(id)?;
    let flags = e.flags();
    let sheep = ents
        .mob(id)
        .filter(|m| m.kind == super::Kind::Sheep)
        .map(|m| (crate::mob::fam::classic::sheep(m).color & 15, *m.sheared));
    let (on_fire, baby) = if let Some(m) = ents.mob(id) {
        (m.is_on_fire(), m.baby)
    } else if let Some(p) = ents.player(id) {
        (p.survival.fire_ticks > 0, false)
    } else {
        (flags.contains(EntityFlags::ON_FIRE), false)
    };
    Some(EntityFacts {
        kind: Some(e.kind()),
        on_fire,
        baby,
        sneaking: flags.contains(EntityFlags::CROUCHING),
        sprinting: flags.contains(EntityFlags::SPRINTING),
        swimming: flags.contains(EntityFlags::SWIMMING),
        on_ground: flags.contains(EntityFlags::ON_GROUND),
        smelts_loot: ents.player(id).is_some_and(|p| {
            data.is_some_and(|d| {
                d.enchantment_level(p.inventory.selected_item(), names::enchantment::FIRE_ASPECT)
                    > 0
            })
        }),
        sheep_color: sheep.map(|s| s.0),
        sheared: sheep.is_some_and(|s| s.1),
        villager_variant: None,
        farm_variant: ents
            .mob(id)
            .filter(|m| {
                matches!(
                    m.kind,
                    super::Kind::Chicken | super::Kind::Cow | super::Kind::Pig
                )
            })
            .and_then(|m| u8::try_from(m.variant).ok()),
        flying: flags.contains(EntityFlags::FALL_FLYING)
            || ents.player(id).is_some_and(|p| p.survival.flying),
        fall_distance: ents.player(id).map_or_else(
            || ents.mob(id).map_or(0.0, |m| m.fall_distance),
            |p| p.survival.fall_distance,
        ),
        fishing_hook: None,
        vehicle: ents
            .vehicle_of(id)
            .and_then(|v| ents.store.get(v))
            .map(|v| v.kind()),
        cube_size: ents
            .mob(id)
            .filter(|m| {
                matches!(
                    m.kind,
                    super::Kind::Slime | super::Kind::MagmaCube | super::Kind::SulfurCube
                )
            })
            .map(crate::mob::fam::undead::cubes::size),
        raider: ents.mob(id).filter(|m| m.kind.is_raider()).map(|m| {
            use crate::mob::fam::illager::{raider, st};
            let captain = st(m).patrol_leader
                && raider::is_ominous_banner(
                    data,
                    m.equipment.get(crate::item::EquipmentSlot::Head),
                );
            // `Raider.hasRaid`: its raid or a raid at its block position.
            let at = ents.store.get(id).map(|e| {
                let p = e.pos();
                hybrid_base::BlockPos::containing(p.x, p.y, p.z)
            });
            let has_raid = Game::current_raid(ents, m).is_some()
                || at.is_some_and(|b| ents.raids.raid_at(b).is_some());
            (has_raid, captain)
        }),
        mooshroom_variant: ents
            .mob(id)
            .filter(|m| m.kind == super::Kind::Mooshroom)
            .and_then(|m| u8::try_from(crate::mob::fam::wildlife::st(m).variant).ok()),
        fall_flying: flags.contains(EntityFlags::FALL_FLYING),
        in_water: ents.player(id).map_or_else(
            || ents.mob(id).is_some_and(|m| m.fluids.in_water()),
            |p| p.survival.fluids.in_water(),
        ),
        player: ents.player(id).map(|p| {
            (
                crate::state::player::facts::game_mode_id(p.game_mode),
                p.survival.food.food_level,
            )
        }),
        tick_count: ents.player(id).map_or_else(
            || ents.mob(id).map_or(0, |m| m.tick_count),
            |p| p.survival.tick_count,
        ),
        movement: Game::known_movement(ents, id),
        pos: Some(e.pos()),
        supporting: ents.supporting(id),
    })
}

/// `Enchantment.damageContext(victim, source)`.
pub fn damage_context<'a>(
    world: &'a EnchantWorld<'a>,
    data: Option<&hybrid_gamedata::GameData>,
    types: &'a crate::state::damage::DamageTypes,
    tags: &'a dyn EntityTags,
    victim: EntityId,
    source: &DamageSource,
) -> EnchantContext<'a> {
    let EnchantWorld { level, ents } = *world;
    let attacker = source.cause.and_then(|c| facts(data, ents, c));
    let direct = source.direct.and_then(|c| facts(data, ents, c));
    let attacking_player = source
        .cause
        .filter(|&c| ents.player(c).is_some())
        .and_then(|c| facts(data, ents, c));
    EnchantContext {
        types,
        tags,
        this: facts(data, ents, victim),
        attacker,
        direct_attacker: direct,
        attacking_player,
        source: Some(SourceFacts {
            kind: source.kind,
            is_direct: source.is_direct(),
            direct,
            cause: attacker,
        }),
        raining: level.is_some_and(Level::is_raining),
        thundering: level.is_some_and(Level::is_thundering),
        location: origin(level, ents, victim),
        entities: ContextEntities {
            this: Some(victim),
            attacker: source.cause,
            direct_attacker: source.direct,
            world: Some(world),
        },
        enchantment_active: None,
        block_state: None,
    }
}

/// `Enchantment.entityContext(entity, position)`: the entity `id` alone, at its position.
pub fn entity_context<'a>(
    world: &'a EnchantWorld<'a>,
    data: Option<&hybrid_gamedata::GameData>,
    types: &'a crate::state::damage::DamageTypes,
    tags: &'a dyn EntityTags,
    id: EntityId,
) -> EnchantContext<'a> {
    let EnchantWorld { level, ents } = *world;
    EnchantContext {
        types,
        tags,
        this: facts(data, ents, id),
        attacker: None,
        direct_attacker: None,
        attacking_player: None,
        source: None,
        raining: level.is_some_and(Level::is_raining),
        thundering: level.is_some_and(Level::is_thundering),
        location: origin(level, ents, id),
        entities: ContextEntities {
            this: Some(id),
            world: Some(world),
            ..ContextEntities::default()
        },
        enchantment_active: None,
        block_state: None,
    }
}

/// The origin of an enchantment context: the entity's position in its level.
fn origin<'a>(
    level: Option<&'a Level>,
    ents: &Entities,
    id: EntityId,
) -> Option<(Vec3, &'a dyn hybrid_gamedata::enchant::LocationWorld)> {
    Some((ents.store.get(id)?.pos(), level?))
}

/// A player's attribute value from the base, the modifiers of its equipment and those of
/// its status effects (Strength, Weakness, Haste, Mining Fatigue, Luck, ...).
pub fn player_attribute(
    ents: &Entities,
    player: EntityId,
    name: &str,
    base: f64,
    min: f64,
    max: f64,
) -> f64 {
    let Some(p) = ents.player(player) else {
        return base;
    };
    player_data_attribute(p, name, base, min, max)
}

/// [`player_attribute`] of a player's data: the modifiers its equipment had at the last
/// `detectEquipmentUpdates` (an item switched to or taken off this tick counts from the next
/// tick on, as in `getAttributeValue`), with those of its status effects.
pub fn player_data_attribute(
    p: &crate::state::PlayerData,
    name: &str,
    base: f64,
    min: f64,
    max: f64,
) -> f64 {
    survival_attribute(&p.survival, name, base, min, max)
}

fn survival_attribute(
    s: &crate::survival::Survival,
    name: &str,
    base: f64,
    min: f64,
    max: f64,
) -> f64 {
    let Some(attribute) = item::attribute_id(name)
        .and_then(|id| u8::try_from(id).ok())
        .map(crate::effect::attribute::Attribute)
    else {
        return base.clamp(min, max);
    };
    let own = &s.effects.modifiers;
    // A base value set by a command or plugin.
    let base = own.base(attribute).unwrap_or(base);
    own.value_with(&s.equipment_modifiers, attribute, base)
        .clamp(min, max)
}

/// `getCurrentItemAttackStrengthDelay`: ticks until a full-strength attack.
pub fn attack_strength_delay(ents: &Entities, player: EntityId) -> f32 {
    let speed = player_attribute(
        ents,
        player,
        names::attribute::ATTACK_SPEED,
        4.0,
        0.0,
        1024.0,
    );

    (1.0 / speed * 20.0) as f32
}

/// `getAttackStrengthScale(a)`.
pub fn attack_strength_scale(ents: &Entities, player: EntityId, a: f32) -> f32 {
    let Some(p) = ents.player(player) else {
        return 1.0;
    };
    survival_attack_strength(&p.survival, a)
}

/// Attack strength while a player is handling its own packets outside the entity store.
pub fn survival_attack_strength(s: &crate::survival::Survival, a: f32) -> f32 {
    let speed = survival_attribute(s, names::attribute::ATTACK_SPEED, 4.0, 0.0, 1024.0);
    let delay = (1.0 / speed * 20.0) as f32;
    ((s.attack_ticker as f32 + a) / delay).clamp(0.0, 1.0)
}

/// Plays a player sound at the player's position, heard by everyone
/// (`playServerSideSound`).
fn player_sound(env: &mut Env<'_>, pos: Vec3, sound: &str) {
    let seed = crate::output::sound_seed(env.seeds);
    play_sound(
        env.out,
        None,
        pos,
        sound,
        SoundSource::Players,
        1.0,
        1.0,
        seed,
    );
}

/// Whether `id` is a living entity that is alive.
fn is_alive(ents: &Entities, id: EntityId) -> bool {
    ents.mob(id).is_some_and(super::MobData::is_alive)
        || ents
            .player(id)
            .is_some_and(|p| !p.survival.is_dead_or_dying())
}

/// Whether the attacked entity is a `LivingEntity` (a mob, armor stand or player). The
/// dragon's body is hit through its parts, which are not.
pub(crate) fn is_living_target(ents: &Entities, id: EntityId) -> bool {
    ents.player(id).is_some()
        || ents
            .mob(id)
            .is_some_and(|m| m.kind != super::Kind::EnderDragon)
}

/// `isAttackable`: not items, experience orbs, arrows and tridents, falling blocks, eyes of
/// ender or firework rockets.
pub(crate) fn is_attackable(ents: &Entities, id: EntityId) -> bool {
    use hybrid_data::entity::ids;
    ents.store.get(id).is_some_and(|e| {
        ![
            ids::ITEM,
            ids::EXPERIENCE_ORB,
            ids::ARROW,
            ids::SPECTRAL_ARROW,
            ids::TRIDENT,
            ids::FALLING_BLOCK,
            ids::EYE_OF_ENDER,
            ids::FIREWORK_ROCKET,
        ]
        .contains(&e.kind())
    })
}

/// `Projectile.deflect(ProjectileDeflection.AIM_DEFLECT, by, owner, true, 1.0)` of a
/// `#redirectable_projectile` (ghast fireballs, wind charges): it flies on along the look of
/// `by` (keeps its motion without one), belongs to `owner` and accelerates again
/// (`onDeflection(true)`); a wind charge refuses while its `noDeflectTicks` run. `false` for
/// other entities.
pub(crate) fn aim_deflect(
    ents: &mut Entities,
    target: EntityId,
    by: Option<EntityId>,
    owner: Option<EntityId>,
) -> bool {
    let look = by
        .and_then(|b| Some((b, ents.store.get(b)?.rot())))
        .map(|(b, r)| super::view_vector(r.x_rot, super::view_y_rot(ents, b, r)));
    redirect(ents, target, look, owner)
}

/// `ShulkerBullet.onRedirectProjectile`: `MOMENTUM_DEFLECT` by the bullet, a hit
/// `#redirectable_projectile` flies on along the bullet's motion (`getKnownSpeed().normalize()`).
pub(crate) fn momentum_deflect(
    ents: &mut Entities,
    target: EntityId,
    by: EntityId,
    owner: Option<EntityId>,
) -> bool {
    let dir = ents.store.get(by).map(|e| e.velocity().normalize());
    redirect(ents, target, dir, owner)
}

/// The shared part of [`aim_deflect`] and [`momentum_deflect`].
fn redirect(
    ents: &mut Entities,
    target: EntityId,
    dir: Option<Vec3>,
    owner: Option<EntityId>,
) -> bool {
    use super::missile::MissileKind;
    let Some(d) = ents.missile(target) else {
        return false;
    };
    let redirectable = matches!(
        d.kind,
        MissileKind::Fireball | MissileKind::WindCharge | MissileKind::BreezeWindCharge
    );
    if !redirectable || d.removed || super::fam::mount::wind::refuses_deflection(d) {
        return false;
    }
    let owner_uuid = owner.and_then(|o| ents.store.get(o)).map(|e| e.uuid());
    if let Some(d) = ents.missile_mut(target) {
        d.owner = owner;
        d.owner_uuid = owner_uuid;
        d.acceleration = 0.1;
    }
    if let Some(dir) = dir
        && let Some(mut e) = ents.store.get_mut(target)
    {
        e.set_velocity(dir);
        // `needsSync`.
        e.set_flags(EntityFlags::HAS_IMPULSE, true);
    }
    true
}

/// `Player.deflectProjectile`: a player's hit sends a `#redirectable_projectile` off along the
/// player's look as its new owner ([`aim_deflect`]), with the `attack.nodamage` sound.
pub(crate) fn deflect_projectile(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    target: EntityId,
) -> bool {
    if !aim_deflect(ents, target, Some(player), Some(player)) {
        return false;
    }
    if let Some(pos) = ents.store.get(player).map(|e| e.pos()) {
        player_sound(env, pos, names::sound_event::ENTITY_PLAYER_ATTACK_NODAMAGE);
    }
    true
}

/// `Player.attack(entity)`.
pub fn player_attack(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    attacker: EntityId,
    target: EntityId,
) {
    if let Some(hit) = prepare_attack(level, ents, env, cx, attacker, target) {
        let hurt = combat::hurt(level, ents, env, cx, target, hit.source, hit.total());
        finish_hit(level, ents, env, cx, &hit, hurt);
        post_piercing_attack(level, ents, env, cx, attacker);
    }
}

fn prepare_attack(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    attacker: EntityId,
    target: EntityId,
) -> Option<PreparedHit> {
    // `cannotAttack` (a player may hit itself through the API; the packet handler refuses it).
    if !is_attackable(ents, target) {
        return None;
    }
    // `ArmorStand.skipAttackInteraction`: no hit where the player may not interact (spawn
    // protection, outside the world border).
    if ents.store.get(target).is_some_and(|e| {
        e.kind() == hybrid_data::entity::ids::ARMOR_STAND
            && !level.may_interact(attacker, player::block_pos(e.pos()))
    }) {
        return None;
    }
    let e = ents.store.get(attacker)?;
    let ppos = e.pos();
    let flags = e.flags();
    let y_rot = e.rot().y_rot;
    let p = ents.player(attacker)?;
    // `getWeaponItem`: the riptide trident while spinning.
    let spin = p
        .survival
        .spin_attack
        .as_ref()
        .map(|s| (s.damage, s.item.clone()));
    let weapon = spin
        .as_ref()
        .map_or_else(|| p.inventory.selected_item().clone(), |s| s.1.clone());
    let fall_distance = p.survival.fall_distance;
    let in_water = p.survival.fluids.in_water();
    // `onClimbable` and `isMobilityRestricted` (blindness) of `canCriticalAttack`.
    let climbing = p.game_mode != hybrid_config::GameMode::Spectator
        && env
            .blocks
            .block_state(player::block_pos(ppos))
            .is_some_and(|s| env.facts.is_climbable(s.block()));
    let blind = p
        .survival
        .effects
        .has(hybrid_item::effect::MobEffect::BLINDNESS);
    let combat = combat_data(env.data);
    let (enchants, tags): (&Enchantments, &dyn EntityTags) = (&combat.enchants, combat);

    let base = player_attribute(
        ents,
        attacker,
        names::attribute::ATTACK_DAMAGE,
        1.0,
        0.0,
        2048.0,
    );
    let mut base_damage = spin.as_ref().map_or(base as f32, |s| s.0);
    // `ItemStack.getDamageSource`: the stack's `damage_type`, else `getItemDamageSource` (a
    // smash attack is `mace_smash` damage), else `player_attack`.
    let smash = can_smash_attack(ents, attacker, &weapon);
    let kind = if let Some(kind) = item::damage_type(&weapon)
        .as_deref()
        .and_then(|t| env.types.kind(t))
    {
        kind
    } else if smash {
        env.types.mace_smash
    } else {
        env.types.player_attack
    };
    let mut source = entity_source(ents, kind, attacker, attacker);
    source.cause_is_mob = false;
    source.disable_shield_seconds =
        item::weapon(&weapon).map_or(0.0, |w| w.disable_blocking_for_seconds);
    let scale = attack_strength_scale(ents, attacker, 0.5);
    let enchanted = {
        let world = crate::loot::EnchantWorld::new(env.level, ents);
        let ecx = damage_context(&world, env.data, env.types, tags, target, &source);
        enchants.modify_damage(env.data, &weapon, &ecx, env.random, base_damage)
    };
    let magic_boost = scale * (enchanted - base_damage);
    base_damage *= 0.2 + scale * scale * 0.8;
    // `onAttack`: `resetOnlyAttackStrengthTicker` (Paper's `PlayerAttackEntityCooldownResetEvent`
    // may keep the cooldown going).
    if crate::gameplay_actions::attack_cooldown_reset(ents, attacker, target, scale)
        && let Some(p) = ents.player_mut(attacker)
    {
        p.survival.attack_ticker = 0;
    }
    if deflect_projectile(ents, env, attacker, target) {
        return None;
    }
    if base_damage > 0.0 || magic_boost > 0.0 {
        let hit = Hit {
            weapon,
            source,
            base_damage,
            magic_boost,
            scale,
            smash,
            fall_distance,
            in_water,
            climbing,
            blind,
            ppos,
            flags,
            y_rot,
        };
        return Some(prepare_hit(level, ents, env, attacker, target, hit));
    }
    post_piercing_attack(level, ents, env, cx, attacker);
    None
}

mod packet;
pub use packet::PacketAttack;
mod pose;
pub use pose::{SavedPose, with_attack_pose};

/// `LivingEntity.postPiercingAttack` of a player after a melee attack or a jab
/// (`EnchantmentHelper.doPostPiercingAttackEffects`): the `post_piercing_attack` effects of
/// its weapon in the main hand (Lunge) on the player itself.
pub fn post_piercing_attack(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    user: EntityId,
) {
    let Some(p) = ents.player(user) else {
        return;
    };
    // `getWeaponItem`.
    let weapon = p
        .survival
        .spin_attack
        .as_ref()
        .map_or_else(|| p.inventory.selected_item().clone(), |s| s.item.clone());
    if weapon.is_empty() {
        return;
    }
    let combat = combat_data(env.data);
    let (enchants, tags): (&Enchantments, &dyn EntityTags) = (&combat.enchants, combat);
    let effects = {
        let world = EnchantWorld::new(Some(level), ents);
        let ecx = entity_context(&world, env.data, env.types, tags, user);
        enchants.post_piercing_attack_effects(env.data, &weapon, &ecx, env.random)
    };
    for (effect, ench_level) in effects {
        run_entity_effect(
            level,
            ents,
            env,
            cx,
            &effect,
            ench_level,
            user,
            Some((user, EquipmentSlot::MainHand)),
        );
    }
}

/// The attack values `Player.attack` computed before the hit.
struct Hit {
    weapon: ItemStack,
    source: DamageSource,
    base_damage: f32,
    magic_boost: f32,
    scale: f32,
    smash: bool,
    fall_distance: f64,
    in_water: bool,
    climbing: bool,
    blind: bool,
    ppos: Vec3,
    flags: EntityFlags,
    y_rot: f32,
}

/// The hit of `Player.attack` with damage to deal: knockback, critical and sweep attacks,
/// the hurt and what follows it.
#[allow(
    clippy::needless_pass_by_value,
    reason = "destructured into its fields like the locals of Vanilla"
)]
fn prepare_hit(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    attacker: EntityId,
    target: EntityId,
    hit: Hit,
) -> PreparedHit {
    let Hit {
        weapon,
        source,
        mut base_damage,
        magic_boost,
        scale,
        smash,
        fall_distance,
        in_water,
        climbing,
        blind,
        ppos,
        flags,
        y_rot,
    } = hit;
    let living = is_living_target(ents, target);
    let full = scale > 0.9;
    let sprinting = flags.contains(EntityFlags::SPRINTING);
    let on_ground = flags.contains(EntityFlags::ON_GROUND);
    let knockback_attack = sprinting && full;
    if knockback_attack {
        player_sound(
            env,
            ppos,
            names::sound_event::ENTITY_PLAYER_ATTACK_KNOCKBACK,
        );
    }
    base_damage += mace_bonus(ents, env, attacker, target, &weapon, &source, fall_distance);
    let passenger = ents.vehicle_of(attacker).is_some();
    // `canCriticalAttack`: only living entities.
    let crit = full
        && fall_distance > 0.0
        && !on_ground
        && !climbing
        && !in_water
        && !blind
        && !passenger
        && !sprinting
        && living;
    if crit {
        base_damage *= 1.5;
    }
    // `isSweepAttack`: a full strength sword hit on the ground while moving slower than 2.5
    // times the speed (`getSpeed`: the movement speed attribute; the sprint modifier never
    // counts, a sprinting full strength hit is a knockback attack).
    let sweep = full && !crit && !knockback_attack && on_ground && {
        let known = Game::known_movement(ents, attacker);
        let speed = player_attribute(
            ents,
            attacker,
            names::attribute::MOVEMENT_SPEED,
            0.1,
            0.0,
            1024.0,
        ) as f32;
        let max = f64::from(speed) * 2.5;
        known.x * known.x + known.z * known.z < max * max
            && level
                .game_data()
                .is_some_and(|d| d.tags.item(weapon.item, hybrid_data::tags::item::SWORDS))
    };
    let old_movement = ents.store.get(target).map(|e| e.velocity());
    let old_health = living_health(ents, target);
    PreparedHit {
        attacker,
        target,
        weapon,
        source,
        base_damage,
        magic_boost,
        scale,
        smash,
        fall_distance,
        ppos,
        y_rot,
        living,
        knockback_attack,
        crit,
        sweep,
        old_movement,
        old_health,
    }
}

#[derive(Debug)]
struct PreparedHit {
    attacker: EntityId,
    target: EntityId,
    weapon: ItemStack,
    source: DamageSource,
    base_damage: f32,
    magic_boost: f32,
    scale: f32,
    smash: bool,
    fall_distance: f64,
    ppos: Vec3,
    y_rot: f32,
    living: bool,
    knockback_attack: bool,
    crit: bool,
    sweep: bool,
    old_movement: Option<Vec3>,
    old_health: Option<f32>,
}

impl PreparedHit {
    fn total(&self) -> f32 {
        self.base_damage + self.magic_boost
    }
}

fn finish_hit(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    hit: &PreparedHit,
    hurt: bool,
) {
    let total = hit.total();
    let PreparedHit {
        attacker,
        target,
        ref weapon,
        source,
        base_damage,
        magic_boost,
        scale,
        smash,
        fall_distance,
        ppos,
        y_rot,
        living,
        knockback_attack,
        crit,
        sweep,
        old_movement,
        old_health,
    } = *hit;
    let full = scale > 0.9;
    let combat = combat_data(env.data);
    let (enchants, tags): (&Enchantments, &dyn EntityTags) = (&combat.enchants, combat);
    if !hurt {
        player_sound(env, ppos, names::sound_event::ENTITY_PLAYER_ATTACK_NODAMAGE);
        return;
    }
    // `getKnockback`: the attack knockback attribute through the enchantments, halved.
    let kb_base = player_attribute(
        ents,
        attacker,
        names::attribute::ATTACK_KNOCKBACK,
        0.0,
        0.0,
        5.0,
    );
    let kb = {
        let world = crate::loot::EnchantWorld::new(env.level, ents);
        let ecx = damage_context(&world, env.data, env.types, tags, target, &source);
        enchants.modify_knockback(env.data, weapon, &ecx, env.random, kb_base as f32) / 2.0
    };
    let kb = kb + if knockback_attack { 0.5 } else { 0.0 };
    let by = Some((attacker, total, true));
    extra_knockback(ents, env, attacker, target, kb, y_rot, old_movement, by);
    if sweep {
        sweep_attack(
            level,
            ents,
            env,
            cx,
            attacker,
            target,
            base_damage,
            &source,
            scale,
        );
    }
    let network_id = ents.store.get(target).map_or(0, |e| e.network_id().0);
    if crit {
        player_sound(env, ppos, names::sound_event::ENTITY_PLAYER_ATTACK_CRIT);
        animate(env, target, network_id, CRITICAL_HIT);
    }
    if !crit && !sweep {
        player_sound(
            env,
            ppos,
            if full {
                names::sound_event::ENTITY_PLAYER_ATTACK_STRONG
            } else {
                names::sound_event::ENTITY_PLAYER_ATTACK_WEAK
            },
        );
    }
    if magic_boost > 0.0 {
        animate(env, target, network_id, MAGIC_CRITICAL_HIT);
    }
    // `setLastHurtMob`: no mob for entities that are not living.
    if let Some(p) = ents.player_mut(attacker) {
        p.survival.last_hurt_mob = living.then_some((target, p.survival.tick_count));
    }
    // `itemAttackInteraction`: `hurtEnemy`, the post attack effects, `postHurtEnemy`; the item
    // only hurts living entities (the dragon through its parts).
    let enemy = ents.mob(target).is_some() || ents.player(target).is_some();
    if enemy && smash {
        mace_hurt_enemy(ents, env, cx, attacker, target, fall_distance);
    }
    weapon_used_stat(ents, attacker, weapon, target);
    post_attack(level, ents, env, cx, target, &source, Some(weapon));
    if enemy {
        hurt_weapon(ents, env, attacker, weapon);
        if smash && let Some(p) = ents.player_mut(attacker) {
            // `MaceItem.postHurtEnemy`: `resetFallDistance` (`FALL_FROM_HEIGHT`).
            crate::advancements::tracking::reset_fall_distance(p);
        }
    }
    damage_stats_and_hearts(ents, cx, attacker, target, old_health);
    crate::gameplay_events::exhaust_player(
        ents,
        attacker,
        0.1,
        crate::gameplay_events::exhaustion_reason::ATTACK,
    );
}

/// `Player.damageStatsAndHearts`: `DAMAGE_DEALT` of the health the living target lost, then
/// dark hearts for more than one heart of damage.
pub(crate) fn damage_stats_and_hearts(
    ents: &mut Entities,
    cx: &mut MobContext,
    attacker: EntityId,
    target: EntityId,
    old_health: Option<f32>,
) {
    if !is_living_target(ents, target) {
        return;
    }
    if let (Some(old), Some(now)) = (old_health, living_health(ents, target)) {
        let damage = old - now;
        if let Some(p) = ents.player_mut(attacker) {
            let v = (damage * 10.0).round() as i32;
            p.stats.award(crate::stats::custom::DAMAGE_DEALT, v);
            crate::gameplay_events::fire_player_stats(None, ents, attacker);
        }
        if damage > 2.0
            && let Some(e) = ents.store.get(target)
        {
            let (pos, height) = (e.pos(), f64::from(e.dims().height));
            let count = (f64::from(damage) * 0.5) as i32;
            cx.send_particles(
                crate::level::particles::simple(names::particle_type::DAMAGE_INDICATOR),
                Vec3::new(pos.x, pos.y + height * 0.5, pos.z),
                count,
                Vec3::new(0.1, 0.0, 0.1),
                0.2,
            );
        }
    }
}

/// `LivingEntity.getHealth` of a mob or player.
pub(crate) fn living_health(ents: &Entities, id: EntityId) -> Option<f32> {
    ents.mob(id)
        .map(|m| m.health)
        .or_else(|| ents.player(id).map(|p| p.survival.health))
}

/// `ClientboundAnimatePacket.CRITICAL_HIT` (`ServerPlayer.crit`).
const CRITICAL_HIT: u8 = 1;
/// `ClientboundAnimatePacket.MAGIC_CRITICAL_HIT` (`ServerPlayer.magicCrit`).
pub(crate) const MAGIC_CRITICAL_HIT: u8 = 2;

/// `sendToTrackingPlayersAndSelf(new ClientboundAnimatePacket(entity, action))`.
pub(crate) fn animate(env: &mut Env<'_>, target: EntityId, network_id: i32, action: u8) {
    env.out.push(Effect::Tracking {
        entity: target,
        with_self: true,
        packet: SharedPacket::of(&Animate {
            entity_id: network_id,
            action,
        }),
    });
}

fn ents_is_player(e: &hybrid_world::entity::EntityMut<'_>) -> bool {
    e.as_ref().kind() == hybrid_data::entity::ids::PLAYER
}

/// The `knockback_resistance` attribute of a living entity.
pub(crate) fn knockback_resistance(ents: &Entities, id: EntityId) -> f64 {
    if let Some(m) = ents.mob(id) {
        return m.attrs.knockback_resistance;
    }
    player_attribute(
        ents,
        id,
        names::attribute::KNOCKBACK_RESISTANCE,
        0.0,
        0.0,
        1.0,
    )
}

/// `Entity.push(x, y, z)` of an entity that is not living (`needsSync`); wind charges keep
/// their course.
fn push_entity(ents: &mut Entities, id: EntityId, push: Vec3) {
    use super::missile::MissileKind;
    if ents.missile(id).is_some_and(|d| {
        matches!(
            d.kind,
            MissileKind::WindCharge | MissileKind::BreezeWindCharge
        )
    }) {
        return;
    }
    if let Some(mut e) = ents.store.get_mut(id) {
        let v = e.as_ref().velocity();
        e.set_velocity(v + push);
        e.set_flags(EntityFlags::HAS_IMPULSE, true);
    }
}

/// `causeExtraKnockback`: knocks the target back in the attacker's facing and slows the
/// attacker; a hit player gets its new motion at once.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub(crate) fn extra_knockback(
    ents: &mut Entities,
    env: &mut Env<'_>,
    attacker: EntityId,
    target: EntityId,
    amount: f32,
    y_rot: f32,
    old_movement: Option<Vec3>,
    by: Option<(EntityId, f32, bool)>,
) {
    if amount > 0.0 {
        let rad = f64::from(y_rot * super::DEG_TO_RAD);
        let (sin, cos) = (
            f64::from(hybrid_base::math::sin(rad)),
            f64::from(hybrid_base::math::cos(rad)),
        );
        if is_living_target(ents, target) {
            combat::knock_living(ents, env, target, f64::from(amount), sin, -cos, by);
        } else if ents.mob(target).is_none() {
            // Other entities are pushed (`Entity.push`); the dragon's parts take only the hit.
            let (s, c) = (hybrid_base::math::sin(rad), hybrid_base::math::cos(rad));
            let push = Vec3::new(f64::from(-s * amount), 0.1, f64::from(c * amount));
            push_entity(ents, target, push);
        }
        if let Some(mut e) = ents.store.get_mut(attacker) {
            let v = e.as_ref().velocity();
            e.set_velocity(v.multiply(0.6, 1.0, 0.6));
            e.set_flags(EntityFlags::SPRINTING, false);
        }
    }
    // A hit player learns its knockback right away (`syncVelocity`).
    if ents.player(target).is_some()
        && let Some(mut e) = ents.store.get_mut(target)
        && e.as_ref().flags().contains(EntityFlags::HURT_MARKED)
    {
        let v = e.as_ref().velocity();
        let id = e.as_ref().network_id().0;
        e.set_flags(EntityFlags::HURT_MARKED, false);
        if let Some(old) = old_movement {
            e.set_velocity(old);
        }
        env.out.push(Effect::To {
            player: target,
            packet: SharedPacket::of(&SetEntityMotion {
                entity_id: id,
                movement: LpVec3(hybrid_protocol::types::Vec3 {
                    x: v.x,
                    y: v.y,
                    z: v.z,
                }),
            }),
        });
    }
}

/// `doSweepAttack`: the living entities around the target take sweeping damage.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
fn sweep_attack(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    attacker: EntityId,
    target: EntityId,
    base_damage: f32,
    source: &DamageSource,
    scale: f32,
) {
    let Some(ppos) = ents.store.get(attacker).map(|e| e.pos()) else {
        return;
    };
    let y_rot = ents.store.get(attacker).map_or(0.0, |e| e.rot().y_rot);
    player_sound(env, ppos, names::sound_event::ENTITY_PLAYER_ATTACK_SWEEP);
    let ratio = player_attribute(
        ents,
        attacker,
        names::attribute::SWEEPING_DAMAGE_RATIO,
        0.0,
        0.0,
        1.0,
    );
    let sweep_damage = 1.0 + ratio as f32 * base_damage;
    let Some(area) = ents
        .store
        .get(target)
        .map(|e| e.aabb().inflate(1.0, 0.25, 1.0))
    else {
        return;
    };
    let mut near = Vec::new();
    ents.store.for_each_in(&area, false, |e| near.push(e));
    let weapon = ents
        .player(attacker)
        .map(|p| p.inventory.selected_item().clone())
        .unwrap_or_default();
    let combat = combat_data(env.data);
    let (enchants, tags): (&Enchantments, &dyn EntityTags) = (&combat.enchants, combat);
    for id in near {
        if id == attacker || id == target || !is_alive(ents, id) {
            continue;
        }
        // Allies (teammates, the player's tamed animals, an allay that likes it) and marker
        // armor stands are spared.
        let marker = ents
            .mob(id)
            .is_some_and(|m| m.kind == super::Kind::ArmorStand && Game::is_marker(m));
        if marker || is_allied(ents, env, attacker, id) {
            continue;
        }
        let Some(pos) = ents.store.get(id).map(|e| e.pos()) else {
            continue;
        };
        if pos.distance_to_sqr(ppos) >= 9.0 {
            continue;
        }
        let damage = {
            let world = crate::loot::EnchantWorld::new(env.level, ents);
            let ecx = damage_context(&world, env.data, env.types, tags, id, source);
            enchants.modify_damage(env.data, &weapon, &ecx, env.random, sweep_damage) * scale
        };
        if combat::hurt(level, ents, env, cx, id, *source, damage) {
            let rad = f64::from(y_rot * super::DEG_TO_RAD);
            combat::knock_living(
                ents,
                env,
                id,
                f64::from(0.4_f32),
                f64::from(hybrid_base::math::sin(rad)),
                -f64::from(hybrid_base::math::cos(rad)),
                Some((attacker, damage, false)),
            );
            post_attack(level, ents, env, cx, id, source, Some(&weapon));
        }
    }
    let rad = f64::from(y_rot * super::DEG_TO_RAD);
    let dx = -f64::from(hybrid_base::math::sin(rad));
    let dz = f64::from(hybrid_base::math::cos(rad));
    let height = ents
        .store
        .get(attacker)
        .map_or(0.0, |e| f64::from(e.dims().height));
    cx.send_particles(
        crate::level::particles::simple(names::particle_type::SWEEP_ATTACK),
        Vec3::new(ppos.x + dx, ppos.y + height * 0.5, ppos.z + dz),
        0,
        Vec3::new(dx, 0.0, dz),
        0.0,
    );
}

/// `EnchantmentHelper.doPostAttackEffectsWithItemSource`: the post attack effects of the
/// victim's equipment (Thorns hurts the attacker), then those of the attacker's `weapon`
/// (Fire Aspect sets the victim on fire, Bane of Arthropods slows arthropods). The victim's
/// gear counts for players and mobs alike.
pub fn post_attack(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    victim: EntityId,
    source: &DamageSource,
    weapon: Option<&ItemStack>,
) {
    let combat = combat_data(env.data);
    let (enchants, tags): (&Enchantments, &dyn EntityTags) = (&combat.enchants, combat);
    // `runIterationOnEquipment` of the victim (`EquipmentSlot` order).
    for (slot, stack) in equipment(ents, victim) {
        let effects = {
            let world = crate::loot::EnchantWorld::new(env.level, ents);
            let ecx = damage_context(&world, env.data, env.types, tags, victim, source);
            enchants.post_attack_effects(
                env.data,
                &stack,
                Some(slot),
                Party::Victim,
                &ecx,
                env.random,
            )
        };
        for (effect, ench_level, affected) in effects {
            let target = affected_entity(affected, victim, source);
            if let Some(target) = target {
                run_entity_effect(
                    level,
                    ents,
                    env,
                    cx,
                    &effect,
                    ench_level,
                    target,
                    Some((victim, slot)),
                );
            }
        }
    }
    // The weapon of a living attacker (`runIterationOnItem(source, MAINHAND, attacker)`).
    let Some(weapon) = weapon else {
        return;
    };
    let Some(attacker) = source
        .cause
        .filter(|&c| ents.mob(c).is_some() || ents.player(c).is_some())
    else {
        return;
    };
    let effects = {
        let world = crate::loot::EnchantWorld::new(env.level, ents);
        let ecx = damage_context(&world, env.data, env.types, tags, victim, source);
        enchants.post_attack_effects(
            env.data,
            weapon,
            Some(EquipmentSlot::MainHand),
            Party::Attacker,
            &ecx,
            env.random,
        )
    };
    for (effect, ench_level, affected) in effects {
        if let Some(target) = affected_entity(affected, victim, source) {
            run_entity_effect(
                level,
                ents,
                env,
                cx,
                &effect,
                ench_level,
                target,
                Some((attacker, EquipmentSlot::MainHand)),
            );
        }
    }
}

/// The burst sounds of the `explode` effects as static names.
pub(crate) fn static_sound(sound: &str) -> &'static str {
    match sound {
        names::sound_event::ENTITY_WIND_CHARGE_WIND_BURST => {
            names::sound_event::ENTITY_WIND_CHARGE_WIND_BURST
        }
        names::sound_event::ENTITY_GENERIC_EXPLODE => names::sound_event::ENTITY_GENERIC_EXPLODE,
        _ => names::sound_event::ENTITY_WIND_CHARGE_WIND_BURST,
    }
}

/// `ItemStack.hurtAndBreak(amount, level, player)` of a player's equipment piece: Unbreaking
/// saves points (armour: 2·level / (5·level + 5) each, other items level / (level + 1));
/// creative players' items take no damage.
pub(crate) fn hurt_equipment(
    ents: &mut Entities,
    env: &mut Env<'_>,
    owner: EntityId,
    slot: EquipmentSlot,
    amount: i32,
) {
    if ents.mob(owner).is_some() {
        hurt_mob_equipment(ents, env, owner, slot, amount);
        return;
    }
    let Some(p) = ents.player(owner) else {
        return;
    };
    let index = match slot {
        EquipmentSlot::MainHand => p.inventory.selected,
        EquipmentSlot::OffHand => crate::inventory::OFFHAND,
        EquipmentSlot::Feet => 36,
        EquipmentSlot::Legs => 37,
        EquipmentSlot::Chest => 38,
        EquipmentSlot::Head => 39,
        EquipmentSlot::Body | EquipmentSlot::Saddle => return,
    };
    hurt_inventory_item(ents, env, owner, index, amount);
}

/// The equipment slot of a player's inventory index (selected hotbar slot, off hand, armour).
pub(crate) fn inventory_slot(selected: usize, index: usize) -> EquipmentSlot {
    match index {
        crate::inventory::OFFHAND => EquipmentSlot::OffHand,
        36 => EquipmentSlot::Feet,
        37 => EquipmentSlot::Legs,
        38 => EquipmentSlot::Chest,
        39 => EquipmentSlot::Head,
        i if i == selected => EquipmentSlot::MainHand,
        _ => EquipmentSlot::MainHand,
    }
}

/// The armour effectiveness of the damage source's weapon (`DamageSource.getWeaponItem`) for
/// `CombatRules.getDamageAfterAbsorb` (`EnchantmentHelper.modifyArmorEffectiveness`: Breach); `None` when its enchantments do
/// not change it.
pub fn armor_effectiveness<'t>(
    seeds: &'t crate::seeds::Seeds,
    data: Option<&'t hybrid_gamedata::GameData>,
    level: Option<&'t Level>,
    ents: &Entities,
    types: &'t crate::state::damage::DamageTypes,
    victim: EntityId,
    source: &DamageSource,
) -> Option<Box<dyn Fn(f32) -> f32 + 't>> {
    let weapon = player_hit::weapon_item(ents, source)?;
    let combat = combat_data(data);
    let (enchants, tags): (&Enchantments, &dyn EntityTags) = (&combat.enchants, combat);
    if !enchants
        .of(weapon)
        .any(|(e, _)| !e.armor_effectiveness.is_empty())
    {
        return None;
    }
    let weapon = weapon.clone();
    let world = EnchantWorld::new(level, ents);
    let ecx = damage_context(&world, data, types, tags, victim, source);
    let answers = enchants.armor_effectiveness_answers(&weapon, &ecx);
    let facts = (
        ecx.this,
        ecx.attacker,
        ecx.direct_attacker,
        ecx.attacking_player,
        ecx.source,
    );
    let (raining, thundering, entities) = (ecx.raining, ecx.thundering, ecx.entities);
    let ids = (entities.this, entities.attacker, entities.direct_attacker);
    let location = origin(level, ents, victim);
    Some(Box::new(move |fraction| {
        let (this, attacker, direct_attacker, attacking_player, source) = facts;
        let ecx = hybrid_gamedata::enchant::EnchantContext {
            types,
            tags: &*combat,
            this,
            attacker,
            direct_attacker,
            attacking_player,
            source,
            raining,
            thundering,
            location,
            entities: ContextEntities {
                this: ids.0,
                attacker: ids.1,
                direct_attacker: ids.2,
                world: Some(&answers),
            },
            enchantment_active: None,
            block_state: None,
        };
        Game::with_entity_random(seeds, |r| {
            combat
                .enchants
                .modify_armor_effectiveness(data, &weapon, &ecx, r, fraction)
        })
    }))
}

/// `igniteForTicks`: burns at least `ticks` more ticks.
pub fn ignite(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    id: EntityId,
    ticks: i32,
) {
    if let Some(m) = ents.mob_mut(id) {
        if ignite_mob(data, m, ticks)
            && let Some(mut e) = ents.store.get_mut(id)
        {
            e.mark_data_dirty();
        }
    } else if ents.player(id).is_some() {
        let burning = player_attribute(ents, id, names::attribute::BURNING_TIME, 1.0, 0.0, 1024.0);
        let ticks = burning_ticks(ticks, burning);
        if let Some(p) = ents.player_mut(id) {
            if p.survival.fire_ticks < ticks {
                p.survival.fire_ticks = ticks;
            }
            p.survival.ticks_frozen = 0;
        }
    }
}

/// `LivingEntity.igniteForTicks`: `ceil(ticks * burning_time)` (Fire Protection shortens it).
pub fn burning_ticks(ticks: i32, burning_time: f64) -> i32 {
    (f64::from(ticks) * burning_time).ceil() as i32
}

/// `LivingEntity.igniteForTicks` of a mob: scaled by its `burning_time`, then
/// `Entity.igniteForTicks` with `clearFreeze`. Returns whether the synched frozen ticks
/// changed.
pub fn ignite_mob(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut crate::state::MobData,
    ticks: i32,
) -> bool {
    let burning =
        super::equipment::attribute(data, m, names::attribute::BURNING_TIME, 1.0, 0.0, 1024.0);
    let ticks = burning_ticks(ticks, burning);
    if m.fire_ticks < ticks {
        m.fire_ticks = ticks;
    }
    std::mem::replace(&mut m.ticks_frozen, 0) != 0
}

/// `ItemStack.hurtEnemy` on a living target: a player's weapon (an item with the `weapon`
/// component) counts as used.
pub fn weapon_used_stat(
    ents: &mut Entities,
    attacker: EntityId,
    weapon: &ItemStack,
    target: EntityId,
) {
    let living = ents.mob(target).is_some() || ents.player(target).is_some();
    if living
        && item::weapon(weapon).is_some()
        && let Some(p) = ents.player_mut(attacker)
    {
        p.stats.award(
            crate::stats::Stat::of(crate::stats::StatType::Used, weapon.item),
            1,
        );
        // As Paper: the statistic's event at once, before the weapon's durability event.
        crate::gameplay_events::fire_player_stats(None, ents, attacker);
    }
}

/// `ItemStack.postHurtEnemy` of the main hand weapon: it loses `item_damage_per_attack`
/// durability ([`hurt_equipment`]: Unbreaking, not in creative mode).
fn hurt_weapon(ents: &mut Entities, env: &mut Env<'_>, attacker: EntityId, weapon: &ItemStack) {
    // While spinning the riptide trident is the weapon, in whichever hand it was used.
    if let Some(index) = ents
        .player(attacker)
        .and_then(|p| p.survival.spin_attack.as_ref())
        .map(|s| s.index)
    {
        if let Some(w) = item::weapon(weapon) {
            let amount = i32::try_from(w.item_damage_per_attack).unwrap_or(i32::MAX);
            hurt_inventory_item(ents, env, attacker, index, amount);
        }
        return;
    }
    hurt_weapon_in(ents, env, attacker, weapon, EquipmentSlot::MainHand);
}

/// `ItemStack.postHurtEnemy` of the weapon in `slot`.
pub(crate) fn hurt_weapon_in(
    ents: &mut Entities,
    env: &mut Env<'_>,
    attacker: EntityId,
    weapon: &ItemStack,
    slot: EquipmentSlot,
) {
    let Some(w) = item::weapon(weapon) else {
        return;
    };
    let amount = i32::try_from(w.item_damage_per_attack).unwrap_or(i32::MAX);
    hurt_equipment(ents, env, attacker, slot, amount);
}

/// The equipment of a player for armour and protection (`getArmorSlots` plus the hands).
pub fn equipment(ents: &Entities, player: EntityId) -> Vec<(EquipmentSlot, ItemStack)> {
    if let Some(m) = ents.mob(player) {
        // A mob's equipment in `EquipmentSlot` order.
        return (0..8)
            .filter_map(EquipmentSlot::from_ordinal)
            .map(|s| (s, m.equipment.get(s).clone()))
            .filter(|(_, s)| !s.is_empty())
            .collect();
    }
    let Some(p) = ents.player(player) else {
        return Vec::new();
    };
    crate::entity_data::EQUIPMENT_SLOTS
        .iter()
        .map(|&s| (s, p.inventory.equipment(s).clone()))
        .filter(|(_, s)| !s.is_empty())
        .collect()
}
