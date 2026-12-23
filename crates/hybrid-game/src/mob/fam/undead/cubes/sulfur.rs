//! Sulfur cube priming and explosion, sounds, knockback and contact damage.

use crate::actions::{Game, SpearActions};
use hybrid_data::names;

use super::{cs, cs_mut, has_body_item};
use crate::mob::{Kind, MobData, Tick};
use crate::state::Level;
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_gamedata::archetypes::SoundSettings;
use hybrid_world::entity::EntityId;

/// `SulfurCube.isPrimed`: the fuse burns.
pub fn is_primed(m: &MobData) -> bool {
    cs(m).is_some_and(|c| c.fuse >= 0)
}

/// `canExplode`.
pub fn can_explode(m: &MobData) -> bool {
    cs(m).is_some_and(|c| c.traits.explosion.is_some()) && m.is_alive() && !is_primed(m)
}

/// `SulfurCube.tick` before `super.tick()`: `tickFuse` and `primeWhenOnPoweredPosition`.
pub(super) fn sulfur_tick(t: &mut Tick<'_, '_>) {
    let c = cs_mut(t.mob());
    if c.fuse > 0 {
        c.fuse -= 1;
    }
    if let Some((power, fire, _)) = c.traits.explosion
        && c.fuse == 0
    {
        let m = t.mob();
        m.dead = true;
        if t.level.settings.tnt_explodes {
            let griefing = t.env.rules.bool(crate::rules::Rule::MOB_GRIEFING);
            let p = t.pos();
            let y = p.y + f64::from(t.core().dims().height) * 0.0625;
            let id = t.id;
            // `mobGriefing ? ExplosionInteraction.TNT : NONE`.
            t.cx.actions.push(crate::mob::WorldAction::Explode(
                crate::mob::ExplosionRequest {
                    source: Some(id),
                    indirect: None,
                    pos: Vec3::new(p.x, y, p.z),
                    radius: f32::from(power),
                    mob: !griefing,
                    resistance: crate::level::explosion::BlockResistance::Default,
                    fire,
                },
            ));
        }
        t.mob().removed = true;
        return;
    }
    if can_explode(t.mob_ref()) {
        let p = t.pos();
        let pos = BlockPos::containing(p.x, p.y, p.z);
        let state = t.level.block(pos);
        // `getBestOwnOrNeighbourSignal`: the own signal of a signal source is its strongest.
        let own = if t.level.is_signal_source(state) {
            hybrid_base::Direction::ALL
                .into_iter()
                .map(|d| t.level.state_signal(state, pos, d))
                .max()
                .unwrap_or(0)
        } else {
            0
        };
        if t.level.best_neighbor_signal(pos).max(own) != 0 {
            let (level, id) = (t.level, t.id);
            prime(level, t.ents, t.env, id, false);
        }
    }
}

/// `primeTime(imminent)`: lights the fuse (a short random one for explosions).
pub fn prime(
    level: &Level,
    ents: &mut crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    id: EntityId,
    imminent: bool,
) -> bool {
    let Some(m) = ents.mob_mut(id) else {
        return false;
    };
    let Some((_, _, fuse)) = cs(m).and_then(|c| c.traits.explosion) else {
        return false;
    };
    if !m.is_alive() || !level.settings.tnt_explodes || is_primed(m) {
        return false;
    }
    let time = if imminent {
        m.random.next_int_bounded((fuse / 4).max(1)) + fuse / 8
    } else {
        fuse
    };
    let c = cs_mut(m);
    c.invulnerable = true;
    c.fuse = time;
    c.max_fuse = time;
    if let Some(mut e) = ents.store.get_mut(id) {
        e.mark_data_dirty();
    }
    crate::mob::combat::mob_sound(ents, env, id, names::sound_event::ENTITY_TNT_PRIMED);
    crate::mob::animal::entity_game_event(
        ents,
        env,
        id,
        crate::game_events::events().prime_fuse,
        None,
    );
    true
}

/// Plays a sound of the cube at full volume and pitch (`playSound(sound)`).
fn cube_sound(
    ents: &crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    id: EntityId,
    name: &str,
) {
    let (Some(e), Some(m)) = (ents.store.get(id), ents.mob(id)) else {
        return;
    };
    if m.silent {
        return;
    }
    crate::output::play_sound(
        env.out,
        None,
        e.pos(),
        name,
        hybrid_protocol::packets::play::clientbound::SoundSource::Neutral,
        1.0,
        1.0,
        crate::output::sound_seed(env.seeds),
    );
}

/// The sound settings of the cube's archetypes (`soundSettings`).
fn sound_settings(game_data: Option<&hybrid_gamedata::GameData>, m: &MobData) -> SoundSettings {
    cs(m)
        .and_then(|c| c.traits.sounds)
        .and_then(|i| {
            let data = game_data?;
            data.sulfur_archetypes.get(i).map(|a| a.sounds.clone())
        })
        .unwrap_or_default()
}

fn archetype_sound(data: Option<&hybrid_gamedata::GameData>, m: &MobData, which: &str) -> String {
    let s = sound_settings(data, m);
    if which == "hit" { s.hit } else { s.push }
}

/// `SulfurCube.hurtServer` before `super.hurtServer`: a cube holding a block primes on fire
/// or explosions and only gets knocked back by `#sulfur_cube_with_block_immune_to`; a primed
/// cube is invulnerable (`permanentlyInvulnerable`). `None` goes on with the normal damage.
pub fn sulfur_hurt(
    level: &Level,
    ents: &mut crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    target: EntityId,
    source: &crate::state::damage::DamageSource,
    amount: f32,
) -> Option<bool> {
    use crate::state::damage::tag;
    let m = ents.mob(target)?;
    if m.kind != Kind::SulfurCube {
        return None;
    }
    let types = env.types;
    if has_body_item(m) {
        if can_explode(m) {
            let burning_arrow = source.direct.is_some_and(|d| {
                ents.store.get(d).is_some_and(|e| {
                    matches!(
                        e.kind().name(),
                        names::entity_type::ARROW
                            | names::entity_type::SPECTRAL_ARROW
                            | names::entity_type::TRIDENT
                    ) && e
                        .flags()
                        .contains(hybrid_world::entity::EntityFlags::ON_FIRE)
                })
            });
            if types.is(source.kind, tag::IS_FIRE) || burning_arrow {
                prime(level, ents, env, target, false);
            } else if types.is(source.kind, tag::IS_EXPLOSION) {
                prime(level, ents, env, target, true);
            }
        }
        if types.is(source.kind, tag::SULFUR_CUBE_WITH_BLOCK_IMMUNE_TO) {
            if !types.is(source.kind, tag::NO_KNOCKBACK) {
                // `dealDefaultKnockback(source, damage, true)`.
                let pos = ents.store.get(target).map_or(Vec3::ZERO, |e| e.pos());
                let (xd, zd) = crate::mob::combat::default_knockback_direction(ents, source, pos);
                crate::mob::combat::knock_mob(
                    ents,
                    env,
                    target,
                    f64::from(0.4_f32),
                    xd,
                    zd,
                    source.cause.map(|c| (c, amount, false)),
                );
            }
            return Some(true);
        }
    }
    let invulnerable = ents
        .mob(target)
        .and_then(cs)
        .is_some_and(|c| c.invulnerable);
    let creative = source
        .cause
        .and_then(|c| ents.player(c))
        .is_some_and(|p| p.game_mode == hybrid_config::GameMode::Creative);
    (invulnerable && !types.is(source.kind, tag::BYPASSES_INVULNERABILITY) && !creative)
        .then_some(false)
}

/// The eye position and the look direction of an entity.
fn eye_and_look(ents: &crate::state::Entities, id: EntityId) -> Option<(Vec3, Vec3, Vec3)> {
    let e = ents.store.get(id)?;
    let eye = if let Some(m) = ents.mob(id) {
        crate::mob::eye_height(m)
    } else {
        f64::from(e.kind().info().eye_height)
            * f64::from(e.dims().height / e.kind().info().height.max(0.01))
    };
    let p = e.pos();
    let rot = e.rot();
    let look = crate::effect::living::view_vector(rot.x_rot, crate::mob::view_y_rot(ents, id, rot))
        .normalize();
    Some((p, Vec3::new(p.x, p.y + eye, p.z), look))
}

/// `Vec2.rotate(angle)`.
fn rotate((x, y): (f32, f32), angle: f64) -> (f32, f32) {
    let (cos, sin) = (hybrid_base::math::cos(angle), hybrid_base::math::sin(angle));
    (x * cos - y * sin, y * cos + x * sin)
}

/// `SulfurCube.knockback` of a cube holding a block, hit by `cause`: the archetype's power,
/// turned by where the hit lands. `false` when the default knockback applies.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn knockback(
    ents: &mut crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    target: EntityId,
    power: f64,
    xd: f64,
    zd: f64,
    cause: EntityId,
    damage: f32,
    from_effect: bool,
) -> bool {
    let Some(m) = ents.mob(target) else {
        return false;
    };
    if m.kind != Kind::SulfurCube || !has_body_item(m) {
        return false;
    }
    let (h0, v0) = cs(m).map_or((0.33, 0.06), |c| c.traits.knockback);
    let resistance = m.attrs.knockback_resistance;
    let Some((src_pos, eye, look)) = eye_and_look(ents, cause) else {
        return false;
    };
    let Some(e) = ents.store.get(target) else {
        return false;
    };
    let aabb = e.aabb();
    let center = Vec3::new(
        aabb.min_x + 0.5 * (aabb.max_x - aabb.min_x),
        aabb.min_y + 0.5 * (aabb.max_y - aabb.min_y),
        aabb.min_z + 0.5 * (aabb.max_z - aabb.min_z),
    );
    let height = e.dims().height;
    let pos = e.pos();
    // `applyHorizontalHitAngleScale(1.6)`.
    let to = (center - eye).normalize();
    let diff =
        hybrid_base::jmath::atan2(look.x * to.z - look.z * to.x, look.x * to.x + look.z * to.z)
            as f32;
    let (nx, nz) = rotate((xd as f32, zd as f32), f64::from(diff * 1.6));
    // `applyVerticalHitAnglePowerTransfer(0.5)`.
    let half = f64::from(0.5 * height);
    let to_top = (center + Vec3::new(0.0, half, 0.0) - eye).normalize();
    let to_bottom = (center + Vec3::new(0.0, -half, 0.0) - eye).normalize();
    let t = (look.y - to_top.y) / (to_bottom.y - to_top.y);
    let factor = if t < 0.0 {
        -1.0
    } else if t > 1.0 {
        1.0
    } else {
        -1.0 + t * 2.0
    } as f32;
    let mut ratio = (factor * 0.5).abs();
    if factor < 0.0 {
        ratio = -ratio;
    }
    let (px, py) = (h0 * (1.0 - ratio), v0 * (1.0 + ratio));
    // `applyVerticalPositionAnglePowerRotation(0.8)`.
    let d = pos - src_pos;
    let angle = hybrid_base::jmath::atan2(-d.y, (d.x * d.x + d.z * d.z).sqrt()) as f32;
    let (mut hp, mut vp) = rotate((px, py), f64::from(-angle * 0.8));
    let hr = if h0 > 0.0 { hp.abs() / h0 } else { 0.0 };
    let vr = if v0 > 0.0 { vp.abs() / v0 } else { 0.0 };
    let max = hr.max(vr);
    if max > 1.0 {
        hp *= 1.0 / max;
        vp *= 1.0 / max;
    }
    let multiplier = damage.sqrt()
        * if from_effect {
            power as f32 * 0.25
        } else {
            1.0
        };
    hp *= multiplier;
    vp *= multiplier;
    hp *= (1.0 - resistance) as f32;
    vp *= (1.0 - resistance) as f32;
    hp *= 0.4;
    let hp = hp.clamp(-128.0, 128.0);
    let vp = vp.clamp(-128.0, 128.0);
    let k = Vec3::new(f64::from(nx), 0.0, f64::from(nz)).normalize() * f64::from(hp);
    if let Some(mut e) = ents.store.get_mut(target) {
        let v = e.as_ref().velocity();
        e.set_velocity(Vec3::new(v.x - k.x, v.y + f64::from(vp) * 1.2, v.z - k.z));
        e.set_flags(hybrid_world::entity::EntityFlags::HAS_IMPULSE, true);
    }
    let hit = ents
        .mob(target)
        .map(|m| archetype_sound(env.data, m, "hit"));
    if let Some(hit) = hit {
        cube_sound(ents, env, target, &hit);
    }
    true
}

/// `applyContactDamage`: a hot cube burns what it pushes or what pushes it (the player as the
/// attacker of its own push).
pub fn contact_damage(
    level: &Level,
    ents: &mut crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    cx: &mut crate::mob::MobContext,
    cube: EntityId,
    other: EntityId,
) {
    let Some(m) = ents.mob(cube) else {
        return;
    };
    let contact = cs(m).map(|c| c.traits.contact.clone()).unwrap_or_default();
    if contact.is_empty() {
        return;
    }
    let Some(data) = level.game_data() else {
        return;
    };
    for i in contact {
        let Some(damage) = data
            .sulfur_archetypes
            .get(i)
            .and_then(|a| a.contact_damage.as_ref())
        else {
            continue;
        };
        let Some(kind) = env.types.kind(&damage.damage_type) else {
            continue;
        };
        let source = if damage.attribute_to_source || ents.player(other).is_some() {
            crate::mob::combat::entity_source(ents, kind, cube, cube)
        } else {
            crate::state::damage::DamageSource::of(kind)
        };
        let Some(m) = ents.mob_mut(cube) else {
            return;
        };
        let amount = damage.amount.sample(&mut m.random);
        crate::mob::combat::hurt(level, ents, env, cx, other, source, amount);
    }
}

/// `SulfurCube.playerPush`: a player walking into a cube holding a block pushes it.
pub(super) fn player_push(
    level: &Level,
    ents: &mut crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    cx: &mut crate::mob::MobContext,
    cube: EntityId,
    player: EntityId,
) {
    let Some(m) = ents.mob(cube) else {
        return;
    };
    if !has_body_item(m) {
        return;
    }
    let resistance = m.attrs.knockback_resistance;
    let settings = sound_settings(env.data, m);
    let (threshold, cooldown) = (settings.push_impulse_threshold, settings.push_cooldown);
    let passenger = ents.vehicle_of(player).is_some();
    let mut pusher = player;
    while let Some(v) = ents.vehicle_of(pusher) {
        pusher = v;
    }
    let (Some(c), Some(p)) = (ents.store.get(cube), ents.store.get(pusher)) else {
        return;
    };
    let to = c.pos() - p.pos();
    let bottom = c.pos().y;
    let top = bottom + f64::from(c.dims().height);
    let feet = p.pos().y;
    let pusher_top = feet + f64::from(p.dims().height);
    let on_ground = c
        .flags()
        .contains(hybrid_world::entity::EntityFlags::ON_GROUND);
    if (to.x * to.x + to.z * to.z).sqrt() >= f64::from(1.3_f32)
        || feet > top
        || pusher_top <= bottom
    {
        return;
    }
    let knockback = (1.0 - resistance).max(0.0);
    let dir = Vec3::new(to.x, 0.0, to.z).normalize() * knockback;
    let scale = if passenger { 0.16_f32 } else { 0.3 };
    let speed = (Game::known_speed(ents, player).length() * 2.0 * f64::from(scale)).clamp(0.0, 0.5);
    let y = if on_ground {
        knockback * f64::from(0.3_f32)
    } else {
        0.0
    };
    let push = Vec3::new(dir.x, y, dir.z) * speed;
    let Some(m) = ents.mob_mut(cube) else {
        return;
    };
    let c = cs_mut(m);
    let sound = push.length_sqr() > f64::from(threshold * threshold) && c.push_sound_cooldown <= 0;
    if sound {
        {
            c.push_sound_cooldown = (cooldown * 20.0) as i32;
        }
        let name = archetype_sound(env.data, m, "push");
        cube_sound(ents, env, cube, &name);
    }
    if let Some(mut e) = ents.store.get_mut(cube) {
        let v = e.as_ref().velocity();
        e.set_velocity(v + push);
        e.set_flags(hybrid_world::entity::EntityFlags::HAS_IMPULSE, true);
    }
    contact_damage(level, ents, env, cx, cube, player);
}

// --- Client data and storage ------------------------------------------------------------
