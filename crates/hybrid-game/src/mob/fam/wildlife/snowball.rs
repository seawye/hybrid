//! Snowballs (`Snowball`, a `ThrowableItemProjectile`) and the flight all throwables share
//! (`ThrowableProjectile.tick`): they fall with gravity 0.03, slow down by 0.99 in air and 0.8
//! in water, go through End gateways, ride bubble columns and stop at the first block or entity they hit. A
//! snowball breaks there; blazes take 3 damage, everything else a damage-free hit.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{ExperienceOrbActions, FireworkActions, FishingActions, Game, PortalActions};
use hybrid_data::names;

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, Vec3};
use hybrid_config::GameMode;
use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_world::entity::{EntityFlags, EntityId, NetworkIds, Rotation};

use crate::item::ItemStack;
use crate::mob::WorldAction;
use crate::mob::missile::MissileData;
use crate::output::play_sound;
use crate::state::Entities;
use crate::state::context::Env;

use crate::mob::kinds::Kind;
use crate::mob::missile::{MissileKind, MissileTick};
use crate::mob::physics::{self, Blocks};
use crate::mob::projectile::{BubbleDrag, bubble_columns, lerp_rotation, segment_box};
use crate::state::damage::DamageSource;

/// `Projectile.shoot(x, y, z, power, uncertainty)`.
pub(crate) fn shoot(
    random: &mut LegacyRandom,
    dir: Vec3,
    power: f32,
    uncertainty: f32,
) -> (Vec3, Rotation) {
    crate::mob::projectile::shoot(random, dir, power, uncertainty)
}

/// `canHitEntity`: `canBeHitByProjectile` (living entities but spectators, crystals,
/// vehicles, frames, paintings, bullets, fireballs, ...), not the owner until the projectile
/// left it.
fn can_hit(t: &MissileTick<'_, '_>, id: EntityId, owner: Option<EntityId>, left: bool) -> bool {
    id != t.id && crate::mob::projectile::can_hit_entity(t.ents, id, owner, left)
}

/// The end of a throwable's flight this tick.
pub(super) enum Flight {
    /// It flew on.
    Miss,
    /// It hit an entity (`Some`) or a block (`None`) and stands where it hit; with the
    /// `PROJECTILE_LAND` place: the block that was hit, if any, and the hit location.
    Hit(Option<EntityId>, Option<hybrid_base::BlockPos>, Vec3),
    /// It is gone (below the world).
    Gone,
    /// It went through a nether or end portal into another world: its tick ends here.
    Away,
}

/// `ThrowableProjectile.tick` up to the hit (`hitTargetOrDeflectSelf` is the caller's): the
/// first tick's bubble columns, gravity and inertia, the hit on the way
/// (`getHitResultOnMoveVector`), the move, the End gateways and bubble columns on the way
/// (`applyEffectsFromBlocks`), `checkLeftOwner`, then `baseTick`'s `handlePortal` and the void.
pub(super) fn fly(t: &mut MissileTick<'_, '_>) -> Flight {
    let Some(d) = t.ents.missile(t.id) else {
        return Flight::Gone;
    };
    let (owner, mut left, life) = (d.owner, d.left_owner, d.life);
    let kind = d.kind;
    let (in_water, tracked) = (d.touching_water, d.fluid_tracked);
    let Some(core) = t.core() else {
        return Flight::Gone;
    };
    let no_gravity = core.flags().contains(EntityFlags::NO_GRAVITY);
    let drag = if kind == MissileKind::EnderPearl {
        BubbleDrag::Entity
    } else {
        BubbleDrag::Projectile
    };
    // `handleFirstTickBubbleColumn`.
    if life == 1 {
        bubble_columns(t.level, t.ents, t.env.random, t.cx, t.id, None, drag);
    }
    let Some(core) = t.core() else {
        return Flight::Gone;
    };
    let (pos, mut v, aabb, rot) = (core.pos(), core.velocity(), core.aabb(), core.rot());
    // `applyGravity` (`getDefaultGravity`: 0.07 for experience bottles) and `applyInertia`.
    if !no_gravity {
        v.y -= if kind == MissileKind::ExperienceBottle {
            0.07
        } else {
            0.03
        };
    }
    // `isInWater()`: water reaches into the box (where the last tick's `baseTick` saw it).
    let inertia = f64::from(if in_water { 0.8_f32 } else { 0.99_f32 });
    v = v * inertia;
    // `getHitResultOnMoveVector`: blocks first, then entities up to that point.
    let mut to = pos + v;
    let block_hit = physics::clip(t.level as &dyn Blocks, pos, to);
    if let Some((_, at)) = block_hit {
        to = at;
    }
    let search = expand_towards(aabb, v).inflate(1.0, 1.0, 1.0);
    let m = crate::mob::missile::margin(life);
    let mut found = std::mem::take(&mut t.cx.ids);
    found.clear();
    t.ents
        .store
        .for_each_in(&search, false, |id| found.push(id));
    let mut hit: Option<(EntityId, f64)> = None;
    for &id in &found {
        if !can_hit(t, id, owner, left) {
            continue;
        }
        let Some(e) = t.ents.store.get(id) else {
            continue;
        };
        // `AABB.clip`: nothing when the segment starts inside the box.
        let b = e.aabb().inflate(m, m, m);
        if b.contains(pos.x, pos.y, pos.z) {
            continue;
        }
        if let Some(f) = segment_box(pos, to, &b)
            && hit.is_none_or(|(_, best)| f < best)
        {
            hit = Some((id, f));
        }
    }
    t.cx.ids = found;
    // Bukkit's `ProjectileHitEvent`: a cancelled hit is ignored and the throwable flies on.
    let mut block_hit = block_hit;
    if let Some((target, _)) = hit
        && !crate::mob::missile::hit_event(
            t.level,
            t.ents,
            t.id,
            owner,
            crate::mob::missile::HitWhat::Entity(target),
        )
    {
        hit = None;
    }
    if hit.is_none()
        && let Some((block, at)) = block_hit
        && !crate::mob::missile::hit_event(
            t.level,
            t.ents,
            t.id,
            owner,
            crate::mob::missile::HitWhat::Block(block, at),
        )
    {
        block_hit = None;
        to = pos + v;
    }
    let new_pos = match hit {
        Some((_, f)) => pos + (to - pos) * f,
        None => to,
    };
    // `updateRotation`.
    let sd = (v.x * v.x + v.z * v.z).sqrt();
    let new_rot = Rotation {
        y_rot: lerp_rotation(rot.y_rot, crate::mob::atan2_deg(v.x, v.z) as f32),
        x_rot: lerp_rotation(rot.x_rot, crate::mob::atan2_deg(v.y, sd) as f32),
        y_head_rot: 0.0,
    };
    if let Some(mut e) = t.ents.store.get_mut(t.id) {
        e.set_velocity(v);
        e.set_pos(new_pos);
        e.set_rot(new_rot);
    }
    // `applyEffectsFromBlocks`: End gateways and bubble columns on the way.
    Game::enter_portals(t.level, t.ents, t.id, &mut t.cx.gateways);
    bubble_columns(t.level, t.ents, t.env.random, t.cx, t.id, Some(pos), drag);
    crate::mob::missile::shoot_after_move(t);
    // `Projectile.checkLeftOwner`, after the move.
    if !left {
        let Some(e) = t.ents.store.get(t.id) else {
            return Flight::Gone;
        };
        let area = expand_towards(e.aabb(), e.velocity()).inflate(1.0, 1.0, 1.0);
        left = crate::mob::projectile::outside_owner_range(t.ents, owner, &area);
        if let Some(d) = t.data() {
            d.left_owner = left;
        }
    }
    // `baseTick`: `handlePortal`, then `checkBelowWorld`.
    let in_end = t.env.dimension == names::dimension::THE_END;
    if Game::tick_portal(t.level, t.ents, t.id, in_end, &mut t.cx.travel) {
        return Flight::Away;
    }
    update_fluids(t, tracked);
    if t.core()
        .is_some_and(|e| e.pos().y < f64::from(t.level.min_y() - 64))
    {
        if let Some(d) = t.data() {
            d.removed = true;
        }
        return Flight::Gone;
    }
    // `hitTargetOrDeflectSelf`: a breeze turns it back (once in a row) instead of a hit.
    if let Some((target, _)) = hit
        && crate::mob::missile::deflects(t.level.game_data(), t.ents, target, kind.type_id())
    {
        deflect(t, target);
        return Flight::Miss;
    }
    match (hit, block_hit) {
        (Some((target, _)), _) => {
            // `Projectile.onHit`: a `#redirectable_projectile` it hits flies off along the
            // owner's look.
            crate::mob::attack::aim_deflect(t.ents, target, owner, owner);
            Flight::Hit(Some(target), None, new_pos)
        }
        (None, Some((block, at))) => Flight::Hit(None, Some(block), at),
        (None, None) => Flight::Miss,
    }
}

fn update_fluids(t: &mut MissileTick<'_, '_>, tracked: bool) {
    let Some(mut e) = t.ents.store.get_mut(t.id) else {
        return;
    };
    let mut velocity = e.as_ref().velocity();
    let fluids = crate::mob::projectile::flight_fluids(
        t.level,
        e.as_ref().aabb(),
        e.as_ref().pos(),
        &mut velocity,
        tracked,
        true,
    );
    e.set_velocity(velocity);
    if let Some(d) = t.data() {
        (d.touching_water, d.fluid_tracked) = fluids;
    }
}

/// `Projectile.deflect(deflection, breeze, owner, false, 1.0)` of a missile, with the
/// projectile's own random; nothing when the same entity deflected it last.
pub(crate) fn deflect(t: &mut MissileTick<'_, '_>, by: EntityId) {
    let Some(d) = t.ents.missile(t.id) else {
        return;
    };
    if d.last_deflected == Some(by) {
        return;
    }
    let mut random = LegacyRandom::from_state(d.random_state);
    let Some(core) = t.core() else {
        return;
    };
    let (v, rot) = (core.velocity(), core.rot());
    let (v, rot) = crate::mob::missile::reverse(t.ents, t.env, by, v, rot, &mut random);
    if let Some(mut e) = t.ents.store.get_mut(t.id) {
        e.set_velocity(v);
        e.set_rot(rot);
    }
    if let Some(d) = t.data() {
        d.random_state = random.state();
        d.last_deflected = Some(by);
    }
}

/// `damageSources().thrown(projectile, owner)` of the ticking projectile.
pub(super) fn thrown_source(t: &MissileTick<'_, '_>, owner: Option<EntityId>) -> DamageSource {
    let kind = t.env.types.named(names::damage_type::THROWN);
    let mut source = DamageSource::of(kind);
    source.direct = Some(t.id);
    source.cause = owner.filter(|o| t.ents.store.get(*o).is_some());
    source.position = t.core().map(|e| e.pos());
    if let Some(m) = source.cause.and_then(|c| t.ents.mob(c)) {
        source.cause_is_mob = true;
        source.cause_name = Some(m.kind.translation_key());
    }
    source
}

/// `ThrowableProjectile.tick` of a snowball or an ice ball.
pub(super) fn tick(t: &mut MissileTick<'_, '_>) {
    let Some(d) = t.ents.missile(t.id) else {
        return;
    };
    match d.kind {
        MissileKind::Snowball | MissileKind::IceBall => {}
        MissileKind::EnderPearl => return super::ender_pearl::tick(t),
        MissileKind::Egg | MissileKind::ExperienceBottle => return tick_egg_or_bottle(t),
        MissileKind::EyeOfEnder => return super::eye_of_ender::tick(t),
        MissileKind::FireworkRocket => return Game::firework_tick(t),
        MissileKind::FishingBobber => return Game::fishing_tick(t),
        _ => return,
    }
    let owner = d.owner;
    let Flight::Hit(target, block, at) = fly(t) else {
        return;
    };
    ball_hit(t, owner, target, block, at);
}

/// `ThrowableBallProjectile.onHit` of a snowball or an ice ball: `onHitEntity` hurts the
/// entity by `getDamage` (with the post attack effects of the thrown item when it took damage),
/// then the break particles, the hit sound and the ball is gone.
fn ball_hit(
    t: &mut MissileTick<'_, '_>,
    owner: Option<EntityId>,
    target: Option<EntityId>,
    block: Option<hybrid_base::BlockPos>,
    at: Vec3,
) {
    let Some(kind) = t.ents.missile(t.id).map(|d| d.kind) else {
        return;
    };
    if let Some(target) = target {
        let source = thrown_source(t, owner);
        let damage = ball_damage(t, kind, target);
        let hurt = crate::mob::combat::hurt(t.level, t.ents, t.env, t.cx, target, source, damage);
        if hurt && damage > 0.0 {
            let weapon = t.ents.missile(t.id).map(|d| d.item.clone());
            crate::mob::attack::post_attack(
                t.level,
                t.ents,
                t.env,
                t.cx,
                target,
                &source,
                weapon.as_ref().filter(|w| !w.is_empty()),
            );
        }
    }
    if let Some(block) = block {
        crate::mob::missile::hit_block(t.level, t.cx, t.id, block, at);
    }
    crate::mob::missile::land_event(t.env.out, t.level, t.id, owner, block, at);
    break_event(t);
    if kind == MissileKind::IceBall {
        let pitch = 0.4 / (t.env.random.next_float() * 0.4 + 0.8);
        play_sound(
            t.env.out,
            None,
            at,
            names::sound_event::ENTITY_ICE_BALL_BREAK,
            SoundSource::Neutral,
            0.5,
            pitch,
            crate::output::sound_seed(&t.level.seeds),
        );
    }
    if let Some(d) = t.data() {
        d.removed = true;
    }
}

/// `getDamage`: a snowball hurts blazes by 3 and nothing else; an ice ball hurts by its speed
/// times 1.3, rounded up.
fn ball_damage(t: &MissileTick<'_, '_>, kind: MissileKind, target: EntityId) -> f32 {
    if kind == MissileKind::IceBall {
        let speed = t.core().map_or(0.0, |e| e.velocity().length()) as f32;
        return (speed * 1.3).clamp(0.0, 2.147_483_6E9).ceil();
    }
    if t.ents.mob(target).is_some_and(|m| m.kind == Kind::Blaze) {
        3.0
    } else {
        0.0
    }
}

/// Paper's `Projectile.hitEntity` of a snowball, ice ball, egg, experience bottle or ender pearl: its
/// `onHit` on `target` at `at` (where it stays); false for another kind.
pub(crate) fn forced_hit(t: &mut MissileTick<'_, '_>, target: EntityId, at: Vec3) -> bool {
    let Some((kind, owner)) = t.ents.missile(t.id).map(|d| (d.kind, d.owner)) else {
        return false;
    };
    match kind {
        MissileKind::Snowball
        | MissileKind::IceBall
        | MissileKind::Egg
        | MissileKind::ExperienceBottle => {
            // `Projectile.onHit`: a `#redirectable_projectile` it hits flies off along the
            // owner's look.
            crate::mob::attack::aim_deflect(t.ents, target, owner, owner);
            if matches!(kind, MissileKind::Snowball | MissileKind::IceBall) {
                ball_hit(t, owner, Some(target), None, at);
            } else {
                egg_or_bottle_hit(t, kind, owner, Some(target), None, at, None);
            }
            true
        }
        MissileKind::EnderPearl => super::ender_pearl::forced_hit(t, target, at),
        _ => false,
    }
}

/// The break particles of a thrown item (entity event 3).
fn break_event(t: &mut MissileTick<'_, '_>) {
    if let Some(e) = t.ents.store.get(t.id) {
        let network_id = e.network_id().0;
        let id = t.id;
        // The projectile is discarded right after: the packet goes where it was.
        t.env.out.push(crate::output::Effect::TrackingAt {
            entity: id,
            pos: e.pos(),
            packet: hybrid_protocol::SharedPacket::of(
                &hybrid_protocol::packets::play::clientbound::EntityEvent {
                    entity_id: network_id,
                    event: 3,
                },
            ),
        });
    }
}

/// `AABB.expandTowards(movement)`.
fn expand_towards(b: Aabb, v: Vec3) -> Aabb {
    Aabb::new(
        if v.x < 0.0 { b.min_x + v.x } else { b.min_x },
        if v.y < 0.0 { b.min_y + v.y } else { b.min_y },
        if v.z < 0.0 { b.min_z + v.z } else { b.min_z },
        if v.x > 0.0 { b.max_x + v.x } else { b.max_x },
        if v.y > 0.0 { b.max_y + v.y } else { b.max_y },
        if v.z > 0.0 { b.max_z + v.z } else { b.max_z },
    )
}

/// The kind a thrown item flies as: snowballs, ice balls, eggs and experience bottles.
pub fn thrown_kind(stack: &ItemStack) -> Option<MissileKind> {
    if stack.is_empty() {
        return None;
    }
    match crate::item::item_id(stack).name() {
        names::entity_type::SNOWBALL => Some(MissileKind::Snowball),
        names::entity_type::ICE_BALL => Some(MissileKind::IceBall),
        names::entity_type::EGG | names::item::BLUE_EGG | names::item::BROWN_EGG => {
            Some(MissileKind::Egg)
        }
        names::entity_type::EXPERIENCE_BOTTLE => Some(MissileKind::ExperienceBottle),
        _ => None,
    }
}

/// `SnowballItem.use`, `IceBallItem.use`, `EggItem.use` and `ExperienceBottleItem.use`: the
/// throw sound, the
/// projectile from the player's eyes (`spawnProjectileFromRotation` with power 1.5, the bottle
/// 0.7 aimed 20 degrees higher), the use statistic and one item less.
pub fn player_throw(
    ents: &mut Entities,
    env: &mut Env<'_>,
    network_ids: &NetworkIds,
    player: EntityId,
    stack: &mut ItemStack,
    kind: MissileKind,
) {
    let Some(pos) = ents.store.get(player).map(|e| e.pos()) else {
        return;
    };
    let (sound, source) = match kind {
        MissileKind::Egg => (names::sound_event::ENTITY_EGG_THROW, SoundSource::Players),
        MissileKind::IceBall => (
            names::sound_event::ENTITY_ICE_BALL_THROW,
            SoundSource::Players,
        ),
        MissileKind::ExperienceBottle => (
            names::sound_event::ENTITY_EXPERIENCE_BOTTLE_THROW,
            SoundSource::Neutral,
        ),
        _ => (
            names::sound_event::ENTITY_SNOWBALL_THROW,
            SoundSource::Neutral,
        ),
    };
    let pitch = 0.4 / (env.random.next_float() * 0.4 + 0.8);
    play_sound(
        env.out,
        None,
        pos,
        sound,
        source,
        0.5,
        pitch,
        crate::output::sound_seed(env.seeds),
    );
    // `ThrowableItemProjectile(type, owner, level, stack)`: at the eyes, 0.1 lower.
    let eye = crate::mob::missile::eye_height(ents, player);
    let start = Vec3::new(pos.x, pos.y + eye - f64::from(0.1_f32), pos.z);
    let mut data = MissileData::new(kind);
    *data.item = stack.with_count(1);
    let (y_offset, pow) = if kind == MissileKind::ExperienceBottle {
        (-20.0, 0.7)
    } else {
        (0.0, 1.5)
    };
    if crate::mob::missile::spawn_from_rotation(
        env.seeds,
        ents,
        network_ids,
        player,
        start,
        y_offset,
        pow,
        1.0,
        data,
    )
    .is_none()
    {
        // A plugin cancelled the launch: the item stays.
        return;
    }
    let infinite = ents.player_mut(player).is_some_and(|p| {
        p.stats.award(
            crate::stats::Stat::of(crate::stats::StatType::Used, stack.item),
            1,
        );
        p.game_mode == GameMode::Creative
    });
    if !infinite {
        stack.shrink(1);
    }
}

/// `ThrownEgg` and `ThrownExperienceBottle`: the flight, then `onHit`.
fn tick_egg_or_bottle(t: &mut MissileTick<'_, '_>) {
    let Some(d) = t.ents.missile(t.id) else {
        return;
    };
    let (kind, owner) = (d.kind, d.owner);
    let before = t.core().map(|e| (e.pos(), e.velocity()));
    let Flight::Hit(target, block, hit_at) = fly(t) else {
        return;
    };
    egg_or_bottle_hit(t, kind, owner, target, block, hit_at, before);
}

/// `onHit` of an egg (the chicks) or an experience bottle (the experience); it is gone.
fn egg_or_bottle_hit(
    t: &mut MissileTick<'_, '_>,
    kind: MissileKind,
    owner: Option<EntityId>,
    target: Option<EntityId>,
    block: Option<hybrid_base::BlockPos>,
    hit_at: Vec3,
    before: Option<(Vec3, Vec3)>,
) {
    let Some((at, velocity)) = t.core().map(|e| (e.pos(), e.velocity())) else {
        return;
    };
    let mut random = hybrid_base::random::LegacyRandom::from_state(
        t.ents.missile(t.id).map_or(0, |d| d.random_state),
    );
    if kind == MissileKind::Egg {
        // `onHitEntity`: a damage-free hit.
        if let Some(target) = target {
            let source = thrown_source(t, owner);
            crate::mob::combat::hurt(t.level, t.ents, t.env, t.cx, target, source, 0.0);
        }
        // `Projectile.onHitBlock`: target blocks, bells, chorus flowers, pots.
        if let Some(block) = block {
            crate::mob::missile::hit_block(t.level, t.cx, t.id, block, hit_at);
        }
        crate::mob::missile::land_event(t.env.out, t.level, t.id, owner, block, hit_at);
        // `onHit`: one chick in 8, four in 256 (Bukkit's `PlayerEggThrowEvent` may change it).
        let hatching = random.next_int_bounded(8) == 0;
        let count = if hatching && random.next_int_bounded(32) == 0 {
            4
        } else {
            u32::from(hatching)
        };
        let (hatching, count, hatched) = egg_throw_event(t, owner, hatching, count);
        // Paper's `ThrownEggHatchEvent`: the hatching and the number may change.
        let (hatching, count) = match crate::gameplay_actions::fire(
            t.ents,
            crate::gameplay_actions::action::EGG_HATCH,
            t.id,
            |a| {
                a.key(hatched.name())
                    .value(i64::from(count))
                    .flags(u32::from(hatching))
            },
        ) {
            Some(f) => (
                f.flags & 1 != 0,
                u32::try_from(f.value.clamp(0, 127)).unwrap_or(count),
            ),
            None => (hatching, count),
        };
        if hatching {
            let y_rot = t.core().map_or(0.0, |e| e.rot().y_rot);
            let variant = egg_variant(t.ents.missile(t.id).map(|d| &*d.item));
            for _ in 0..count {
                if hatched != Kind::Chicken {
                    spawn_hatched(t, hatched, at, y_rot);
                } else if !spawn_chick(t, at, y_rot, variant) {
                    break;
                }
            }
        }
        break_event(t);
    } else {
        if let Some(block) = block {
            crate::mob::missile::hit_block(t.level, t.cx, t.id, block, hit_at);
        }
        crate::mob::missile::land_event(t.env.out, t.level, t.id, owner, block, hit_at);
        // `ThrownExperienceBottle.onHit`: the splash particles and sound, 3 to 11 experience.
        let block = hybrid_base::BlockPos::containing(at.x, at.y, at.z);
        let amount = 3 + random.next_int_bounded(5) + random.next_int_bounded(5);
        // Bukkit's `ExpBottleEvent`: the experience and the effect may change.
        let (amount, show) = match crate::gameplay_actions::fire(
            t.ents,
            crate::gameplay_actions::action::EXP_BOTTLE,
            t.id,
            |a| {
                a.other_of(t.ents, target)
                    .pos(block)
                    .value(i64::from(amount))
                    .flags(1)
            },
        ) {
            Some(f) => (
                i32::try_from(f.value.max(0)).unwrap_or(amount),
                f.flags & 1 != 0,
            ),
            None => (amount, true),
        };
        if show {
            t.cx.actions
                .push(WorldAction::LevelEvent(2002, block, -13_083_194));
        }
        t.cx.actions.push(WorldAction::LevelEvent(1053, block, 0));
        let direction = match (target, before) {
            (None, Some((from, _))) => {
                let to = from + velocity;
                physics::clip(t.level as &dyn Blocks, from, to)
                    .map_or(Vec3::ZERO, |(b, p)| face_normal(b, p))
            }
            _ => velocity * -1.0,
        };
        let network_ids = std::sync::Arc::clone(t.level.network_ids_arc());
        // Paper's cause: the bottle, thrown by its owner.
        let uuid =
            |id: Option<EntityId>| id.and_then(|i| t.ents.store.get(i)).map_or(0, |e| e.uuid());
        let owner = t.ents.missile(t.id).and_then(|d| d.owner);
        let cause = crate::output::orb_cause(
            crate::hooks::codes::xp_orb_reason::EXP_BOTTLE,
            uuid(Some(t.id)),
            uuid(owner),
        );
        let (level, random) = (t.level, &mut *t.env.random);
        t.ents.with_orb_cause(cause, |ents| {
            Game::award_in(
                &t.level.seeds,
                ents,
                Some(level),
                &network_ids,
                random,
                at,
                direction,
                amount,
            );
        });
    }
    if let Some(d) = t.data() {
        d.random_state = random.state();
        d.removed = true;
    }
}

/// The unit normal of the face of block `b` the point `at` lies on.
fn face_normal(b: hybrid_base::BlockPos, at: Vec3) -> Vec3 {
    let local = at - Vec3::new(f64::from(b.x), f64::from(b.y), f64::from(b.z));
    let faces = [
        (local.x.abs(), Vec3::new(-1.0, 0.0, 0.0)),
        ((1.0 - local.x).abs(), Vec3::new(1.0, 0.0, 0.0)),
        (local.y.abs(), Vec3::new(0.0, -1.0, 0.0)),
        ((1.0 - local.y).abs(), Vec3::new(0.0, 1.0, 0.0)),
        (local.z.abs(), Vec3::new(0.0, 0.0, -1.0)),
        ((1.0 - local.z).abs(), Vec3::new(0.0, 0.0, 1.0)),
    ];
    faces
        .iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Vec3::ZERO, |f| f.1)
}

/// The `chicken/variant` of an egg (`DataComponents.CHICKEN_VARIANT`): 0 cold, 1 temperate,
/// 2 warm.
fn egg_variant(item: Option<&ItemStack>) -> i32 {
    let Some(item) = item else {
        return 1;
    };
    if let Some(id) = hybrid_data::registry::DATA_COMPONENT_TYPE
        .id(names::data_component_type::CHICKEN_VARIANT)
        && let Some(v) = item.patch().and_then(|p| p.get(id))
        && let Ok(v) = hybrid_protocol::codec::Reader::new(v).varint()
    {
        return v;
    }
    match crate::item::item_id(item).name() {
        names::item::BLUE_EGG => 0,
        names::item::BROWN_EGG => 2,
        _ => 1,
    }
}

/// A chick from an egg (`EntityType.CHICKEN.create`, `setAge(-24000)`, `snapTo`, the egg's
/// variant, `fudgePositionAfterSizeChange(ZERO)`): `false` when it finds no room.
fn spawn_chick(t: &mut MissileTick<'_, '_>, at: Vec3, y_rot: f32, variant: i32) -> bool {
    let seed = crate::seeds::new_entity_seed(&t.level.seeds);
    let mut chick = crate::state::MobData::new(Kind::Chicken, seed);
    chick.age = crate::mob::age_lock::baby_start_age(chick.kind);
    chick.baby = true;
    chick.variant = variant;
    let dims = crate::mob::mob_dimensions(&chick);
    let (width, height) = (f64::from(dims.width), f64::from(dims.height));
    // fudgePositionAfterSizeChange from zero dimensions, including the horizontal fallback.
    let allowed = |h: f64| {
        let w = (width + 1.0e-6) / 2.0;
        let y = (h + 1.0e-6) / 2.0;
        Aabb::new(at.x - w, at.y - y, at.z - w, at.x + w, at.y + y, at.z + w)
    };
    let free = |h: f64| Game::find_free_position(t.level, &allowed(h), at, [width, h, width]);
    let pos = if let Some(p) = free(height) {
        Vec3::new(p.x, p.y - height / 2.0, p.z)
    } else if let Some(p) = free(0.0) {
        Vec3::new(p.x, p.y + 1.0e-6, p.z)
    } else {
        return false;
    };
    let network_ids = std::sync::Arc::clone(t.level.network_ids_arc());
    crate::mob::spawn(
        t.ents,
        &network_ids,
        crate::seeds::new_uuid(&t.level.seeds),
        pos,
        Rotation {
            y_rot,
            x_rot: 0.0,
            y_head_rot: chick.constructor_y_rot,
        },
        chick,
    );
    true
}

/// Bukkit's `PlayerEggThrowEvent` (`PLAYER_EGG_THROW`) of an egg a player threw: whether mobs
/// hatch, how many (at most 127, a byte as in Bukkit) and which (an unknown type hatches none).
fn egg_throw_event(
    t: &MissileTick<'_, '_>,
    owner: Option<EntityId>,
    hatching: bool,
    count: u32,
) -> (bool, u32, Kind) {
    let unchanged = (hatching, count, Kind::Chicken);
    let kind = crate::hooks::EventKind::PlayerEggThrow;
    let Some(hooks) = t.level.hooks_for(kind) else {
        return unchanged;
    };
    let Some(player) = owner
        .and_then(|o| t.ents.store.get(o))
        .filter(|e| e.kind() == hybrid_data::entity::ids::PLAYER)
        .map(|e| e.uuid())
    else {
        return unchanged;
    };
    let egg = t.ents.store.get(t.id).map_or(0, |e| e.uuid());
    let world = crate::hooks::HookWorld {
        level: Some(t.level),
        entities: Some(&*t.ents),
        player: None,
        attributes: None,
    };
    let Some(e) = crate::gameplay_events::player_event(&*hooks, world, kind, player, |e| {
        e.other = egg;
        e.flags = u32::from(hatching);
        e.value = i64::from(if hatching { count } else { 0 });
        names::item::CHICKEN.clone_into(&mut e.key);
    }) else {
        return unchanged;
    };
    let hatched = match &e.text_out {
        Some(crate::hooks::NewText::Plain(name)) => Kind::by_name(name),
        _ => Some(Kind::Chicken),
    };
    let count = u32::try_from(e.value.clamp(0, 127)).unwrap_or(0);
    match hatched {
        Some(hatched) => (e.flags != 0 && count > 0, count, hatched),
        None => (false, 0, Kind::Chicken),
    }
}

/// A mob of another type than a chick hatched from an egg (a handler of `PLAYER_EGG_THROW`
/// chose it): spawned as an adult where the egg broke.
fn spawn_hatched(t: &mut MissileTick<'_, '_>, kind: Kind, at: Vec3, y_rot: f32) {
    let mob = crate::state::MobData::new(kind, crate::seeds::new_entity_seed(&t.level.seeds));
    let network_ids = std::sync::Arc::clone(t.level.network_ids_arc());
    crate::mob::spawn(
        t.ents,
        &network_ids,
        crate::seeds::new_uuid(&t.level.seeds),
        at,
        Rotation {
            y_rot,
            x_rot: 0.0,
            y_head_rot: y_rot,
        },
        mob,
    );
}
