//! Enderman staring, teleporting, dodging and block carrying.

use super::super::fam::classic;
use super::super::physics::{self, Blocks};
use super::super::{MobContext, Tick, WorldAction, nav};
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::{BlockState, ids};
use hybrid_data::names;
use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_world::entity::EntityId;

/// `EnderMan.isBeingStaredBy` behind Paper's `EndermanAttackPlayerEvent`, which starts
/// cancelled where Vanilla says no: a plugin may turn the answer either way.
pub fn is_stared_at_by(t: &Tick<'_, '_>, player: EntityId) -> bool {
    let stared = stared_at_by(t, player);
    let ents: &Entities = t.ents;
    crate::gameplay_actions::fire_split(
        t.level,
        ents,
        crate::gameplay_actions::action::ENDERMAN_ATTACK_PLAYER,
        t.id,
        |a| {
            a.other_of(ents, Some(player))
                .flags(u32::from(stared))
                .cancelled(!stared)
        },
    )
    .map_or(stared, |f| !f.cancelled)
}

/// Vanilla's `isBeingStaredBy`: the player looks at the enderman's eyes and wears no
/// `#gaze_disguise_equipment` (a carved pumpkin) on its head.
fn stared_at_by(t: &Tick<'_, '_>, player: EntityId) -> bool {
    let disguised = t.ents.player(player).is_some_and(|p| {
        let head = p.inventory.equipment(crate::item::EquipmentSlot::Head);
        !head.is_empty()
            && crate::mob::fam::wildlife::item_in_tag(
                t.level.game_data(),
                head.item,
                hybrid_data::tags::item::GAZE_DISGUISE_EQUIPMENT,
            )
    });
    if disguised {
        return false;
    }
    let Some(e) = t.ents.store.get(player) else {
        return false;
    };
    let rot = e.rot();
    // `getEyeY` of the player's pose (sneaking, swimming, …).
    let eye = e.pos().y + crate::player_size::player_eye_height(t.ents, player);
    // `getViewVector`.
    let view = super::super::view_vector(rot.x_rot, rot.y_rot).normalize();
    let p = t.pos();
    let to = Vec3::new(p.x - e.pos().x, t.eye_y() - eye, p.z - e.pos().z);
    let dist = to.length_sqr().sqrt();
    if dist == 0.0 {
        return false;
    }
    let dot = view.dot(to.normalize());
    if dot <= 1.0 - 0.025 / dist {
        return false;
    }
    physics::clip(
        t.level as &dyn Blocks,
        Vec3::new(e.pos().x, eye, e.pos().z),
        Vec3::new(p.x, t.eye_y(), p.z),
    )
    .is_none()
}

/// `EnderMan.teleportTowards(entity)`: a spot 16 blocks from it towards `to` (its eye at
/// `eye_y`).
pub fn teleport_towards(t: &mut Tick<'_, '_>, to: Vec3, eye_y: f64) -> bool {
    let p = t.pos();
    let half = p.y + f64::from(t.core().dims().height) * 0.5;
    let dir = Vec3::new(p.x - to.x, half - eye_y, p.z - to.z).normalize();
    let r = &mut t.mob().random;
    let x = p.x + (r.next_double() - 0.5) * 8.0 - dir.x * 16.0;
    let y = p.y + f64::from(r.next_int_bounded(16) - 8) - dir.y * 16.0;
    let z = p.z + (r.next_double() - 0.5) * 8.0 - dir.z * 16.0;
    let id = t.id;
    teleport_to(t.level, t.ents, t.env, t.cx, id, Vec3::new(x, y, z))
}

/// `EnderMan.teleport()`: a random spot within 32 blocks.
pub fn teleport_randomly(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
) -> bool {
    let Some(pos) = ents.store.get(id).map(|e| e.pos()) else {
        return false;
    };
    let Some(m) = ents.mob_mut(id) else {
        return false;
    };
    let x = pos.x + (m.random.next_double() - 0.5) * 64.0;
    let y = pos.y + f64::from(m.random.next_int_bounded(64) - 32);
    let z = pos.z + (m.random.next_double() - 0.5) * 64.0;
    teleport_to(level, ents, env, cx, id, Vec3::new(x, y, z))
}

/// `EnderMan.teleport(x, y, z)`: `randomTeleport(x, y, z, true,
/// #enderman_does_not_teleport_to)`, then the teleport game event, level event 2018 (the
/// trail) and the teleport sound at the old and the new position.
fn teleport_to(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
    to: Vec3,
) -> bool {
    if ents.vehicle_of(id).is_some() {
        return false;
    }
    let Some(e) = ents.store.get(id) else {
        return false;
    };
    let old = e.pos();
    let dims = e.dims();
    // `LivingEntity.randomTeleport`: walks down from the target to a block of
    // `#entities_can_teleport_to`; the height keeps its fraction.
    let clamped = level.border.clamp_vec(to.x, to.y, to.z);
    let mut pos = BlockPos::containing(clamped.x, clamped.y, clamped.z);
    let mut y = to.y;
    if !level.is_loaded(pos) {
        return false;
    }
    let mut floor = None;
    while pos.y > level.min_y() {
        pos = BlockPos::new(pos.x, pos.y - 1, pos.z);
        let state = level.block(pos);
        if can_teleport_onto(env.data, state) {
            floor = Some(state);
            break;
        }
        y -= 1.0;
    }
    let Some(floor) = floor else {
        return false;
    };
    // `checkPositionAndTeleport`.
    if enderman_avoids(env.data, floor) {
        return false;
    }
    let dest = Vec3::new(clamped.x, y, clamped.z);
    let aabb = dims.bounding_box(dest);
    let mut scratch = Vec::new();
    if !physics::no_collision(&level.view(), &aabb, &mut scratch) {
        return false;
    }
    // `containsAnyLiquid` and `findBlocksIn(aabb).filterState(isInvalidPosition)`: the blocks
    // from the minimum to the maximum corner, both included.
    let lo = BlockPos::containing(aabb.min_x, aabb.min_y, aabb.min_z);
    let hi = BlockPos::containing(aabb.max_x, aabb.max_y, aabb.max_z);
    for bx in lo.x..=hi.x {
        for by in lo.y..=hi.y {
            for bz in lo.z..=hi.z {
                if !level
                    .block(BlockPos::new(bx, by, bz))
                    .fluid_state()
                    .is_empty()
                {
                    return false;
                }
            }
        }
    }
    for bx in lo.x..=hi.x {
        for by in lo.y..=hi.y {
            for bz in lo.z..=hi.z {
                if enderman_avoids(env.data, level.block(BlockPos::new(bx, by, bz))) {
                    return false;
                }
            }
        }
    }
    // `EnderMan.canRandomlyTeleportTo`: no water below.
    let below = BlockPos::containing(dest.x, dest.y, dest.z);
    if super::super::is_water(level.block(BlockPos::new(below.x, below.y - 1, below.z))) {
        return false;
    }
    // Bukkit's `EntityTeleportEvent`: cancelled, the enderman stays.
    let Some(dest) = crate::gameplay_actions::teleport(ents, id, dest) else {
        return false;
    };
    if let Some(mut e) = ents.store.get_mut(id) {
        // `teleportTo` → `snapTo`: the old position moves along, the motion stays.
        e.set_pos(dest);
        e.set_old_pos();
    }
    // `broadcastEntityEvent(this, 46)`: the teleport particles.
    if let Some(e) = ents.store.get(id) {
        let network_id = e.network_id().0;
        env.out.push(crate::output::Effect::Tracking {
            entity: id,
            with_self: false,
            packet: hybrid_protocol::SharedPacket::of(
                &hybrid_protocol::packets::play::clientbound::EntityEvent {
                    entity_id: network_id,
                    event: 46,
                },
            ),
        });
    }
    let silent = match ents.mob_mut(id) {
        Some(m) => {
            m.nav.stop();
            (m.silent, m.kind.sound_source())
        }
        None => (true, SoundSource::Hostile),
    };
    crate::output::game_event(
        env.out,
        crate::game_events::events().teleport,
        old,
        Some(id),
    );
    if !silent.0 {
        let from = BlockPos::containing(old.x, old.y, old.z);
        let now = BlockPos::containing(dest.x, dest.y, dest.z);
        // `BlockUtil.clampedPackDifferenceInPosition(from, now, 127, 127, 127)`.
        let d = |a: i32, b: i32| ((b - a).clamp(-127, 127) + 127) & 0xFF;
        let packed = d(from.x, now.x) << 16 | d(from.y, now.y) << 8 | d(from.z, now.z);
        cx.actions
            .push(super::super::WorldAction::LevelEvent(2018, from, packed));
        // `playSound(xo, yo, zo)` after `snapTo` and `this.playSound`: both at the new spot.
        for at in [dest, dest] {
            let seed = crate::output::sound_seed(env.seeds);
            crate::output::play_sound(
                env.out,
                None,
                at,
                names::sound_event::ENTITY_ENDERMAN_TELEPORT,
                silent.1,
                1.0,
                1.0,
                seed,
            );
        }
    }
    true
}

/// `#entities_can_teleport_to` (`#blocks_motion`).
fn can_teleport_onto(data: Option<&hybrid_gamedata::GameData>, state: BlockState) -> bool {
    crate::tags::block_known(
        data,
        state.block().0,
        hybrid_data::tags::block::ENTITIES_CAN_TELEPORT_TO,
    )
    .unwrap_or_else(|| blocks_motion(state))
}

/// `#enderman_does_not_teleport_to`: `#dangerous_for_teleportation` and bedrock.
fn enderman_avoids(data: Option<&hybrid_gamedata::GameData>, state: BlockState) -> bool {
    super::super::spawn::in_block_tag(
        data,
        state,
        hybrid_data::tags::block::ENDERMAN_DOES_NOT_TELEPORT_TO,
    )
}

/// `BlockState.blocksMotion`: solid and not cobweb or bamboo sapling.
fn blocks_motion(state: BlockState) -> bool {
    state.block() != ids::COBWEB && state.block() != ids::BAMBOO_SAPLING && nav::is_solid(state)
}

/// `EnderMan.hurtServer` for projectiles: up to 64 tries to teleport away.
pub fn enderman_dodge(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
) {
    if !crate::gameplay_actions::enderman_escape(
        ents,
        id,
        crate::gameplay_actions::escape_reason::INDIRECT,
    ) {
        return;
    }
    for _ in 0..64 {
        if teleport_randomly(level, ents, env, cx, id) {
            return;
        }
    }
}

/// `Vec3.atCenterOf(pos)` (`Level.gameEvent(event, pos, context)`).
fn block_center(pos: BlockPos) -> hybrid_base::Vec3 {
    hybrid_base::Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.5,
        f64::from(pos.z) + 0.5,
    )
}

/// `EndermanLeaveBlockGoal.tick`: puts the carried block down on a full block nearby.
pub fn enderman_leave_block(t: &mut Tick<'_, '_>) {
    let p = t.pos();
    let m = t.mob();
    let x = hybrid_base::math::floor(p.x - 1.0 + m.random.next_double() * 2.0);
    let y = hybrid_base::math::floor(p.y + m.random.next_double() * 2.0);
    let z = hybrid_base::math::floor(p.z - 1.0 + m.random.next_double() * 2.0);
    let pos = BlockPos::new(x, y, z);
    let Some(carried) = *classic::enderman(t.mob_ref()).carried else {
        return;
    };
    let here = t.level.block(pos);
    let below_pos = BlockPos::new(x, y - 1, z);
    let below = t.level.block(below_pos);
    let full_below = below.collision_shape().iter().any(|b| {
        b[0] <= 0.0 && b[1] <= 0.0 && b[2] <= 0.0 && b[3] >= 1.0 && b[4] >= 1.0 && b[5] >= 1.0
    });
    if !here.is_air()
        || below.is_air()
        || below.block() == hybrid_data::block::ids::BEDROCK
        || !full_below
        || !t.level.can_survive(carried, pos)
    {
        return;
    }
    let cell = hybrid_base::Aabb::of_block(pos);
    let mut occupied = false;
    let me = t.id;
    t.ents.store.for_each_in(&cell, false, |id| {
        if id != me {
            occupied = true;
        }
    });
    if occupied || !t.may_change_block(pos, carried) {
        return;
    }
    // `setBlockAndUpdate` of the block fitted to its neighbours, `gameEvent(BLOCK_PLACE)`.
    t.cx.actions.push(WorldAction::PlaceShaped(pos, carried));
    let place = crate::game_events::events().block_place;
    super::super::living::post_game_event(t, place, block_center(pos), Some(carried));
    *classic::enderman_mut(t.mob()).carried = None;
    t.core_mut().mark_data_dirty();
}

/// `EndermanTakeBlockGoal.tick`: picks up a holdable block it can reach.
pub fn enderman_take_block(t: &mut Tick<'_, '_>) {
    let p = t.pos();
    let m = t.mob();
    let x = hybrid_base::math::floor(p.x - 2.0 + m.random.next_double() * 4.0);
    let y = hybrid_base::math::floor(p.y + m.random.next_double() * 3.0);
    let z = hybrid_base::math::floor(p.z - 2.0 + m.random.next_double() * 4.0);
    let pos = BlockPos::new(x, y, z);
    let state = t.level.block(pos);
    let holdable = t.level.game_data().is_some_and(|d| {
        d.tags.block(
            state.block().0,
            hybrid_data::tags::block::ENDERMAN_HOLDABLE,
        )
    });
    if !holdable {
        return;
    }
    let from = hybrid_base::Vec3::new(
        f64::from(hybrid_base::math::floor(p.x)) + 0.5,
        f64::from(y) + 0.5,
        f64::from(hybrid_base::math::floor(p.z)) + 0.5,
    );
    let to = hybrid_base::Vec3::new(f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5);
    let reached = match super::super::physics::clip(t.level, from, to) {
        Some((hit, _)) => hit == pos,
        None => true,
    };
    if !reached || !t.may_change_block(pos, BlockState::AIR) {
        return;
    }
    // `removeBlock(pos, false)`.
    t.cx.actions
        .push(WorldAction::SetBlock(pos, BlockState::AIR, 3));
    let destroy = crate::game_events::events().block_destroy;
    super::super::living::post_game_event(t, destroy, block_center(pos), Some(state));
    *classic::enderman_mut(t.mob()).carried = Some(state.block().default_state());
    t.core_mut().mark_data_dirty();
}

#[cfg(test)]
mod tests {
    use super::super::super::{Environment, Kind, MobData};
    use super::classic;
    use hybrid_base::{BlockPos, Vec3};
    use hybrid_world::entity::Rotation;

    /// A player stares at the eyes (the geometry of the parity scenario
    /// `mob_enderman_stare_teleport`): the first ticks only mark it stared at; the screaming
    /// face comes with the target after the aggro time (#699).
    #[test]
    fn a_stare_is_creepy_only_with_the_target() {
        let mut w = crate::mob::boss::dragon::sim_tests::World::new();
        let player = crate::block::spawner_tests::add_player(
            &mut w.level,
            Vec3::new(9.1, -60.0, 11.0),
            hybrid_config::GameMode::Survival,
        );
        w.level
            .entities
            .store
            .get_mut(player)
            .unwrap()
            .set_rot(Rotation {
                y_rot: 170.272,
                x_rot: -14.676,
                y_head_rot: 170.272,
            });
        let ids = std::sync::Arc::clone(w.level.network_ids_arc());
        let id = crate::mob::spawn(
            &mut w.level.entities,
            &ids,
            7,
            Vec3::new(8.5, -60.0, 7.5),
            Rotation::default(),
            MobData::new(Kind::Enderman, 7),
        );
        let (mut stared, mut targeted) = (false, false);
        for _ in 0..40 {
            w.tick_mob(id);
            let m = w.level.entities.mob(id).unwrap();
            let e = classic::enderman(m);
            if m.target.is_some() {
                assert!(e.creepy);
                targeted = true;
                break;
            }
            assert!(!e.creepy, "creepy before it has a target");
            stared |= e.stared_at;
        }
        assert!(stared && targeted, "stared {stared}, targeted {targeted}");
    }

    /// `Enderman.getWalkTargetValue`: 0 even in full sky light, where other monsters' is below
    /// 0, so endermen spawn on the End's surface (#696).
    #[test]
    fn walk_target_value_ignores_light() {
        let level = crate::level::tests::flat_level();
        let env = Environment::default();
        let pos = BlockPos::new(8, -60, 8);
        assert_eq!(level.light(pos).0, 15);
        assert_eq!(
            crate::mob::kinds::walk_target_value(Kind::Enderman, &level, &env, pos),
            0.0
        );
        assert!(crate::mob::kinds::walk_target_value(Kind::Zombie, &level, &env, pos) < 0.0);
    }
}
