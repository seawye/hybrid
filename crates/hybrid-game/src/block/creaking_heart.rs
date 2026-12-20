//! Creaking hearts (`CreakingHeartBlock`, `CreakingHeartBlockEntity`): a heart between two
//! pale oak logs of its axis wakes up at night (`EnvironmentAttributes.CREAKING_ACTIVE`) and
//! spawns a creaking that protects it. The creaking cannot be hurt while its heart lives;
//! players hitting it make the heart grow resin clumps on the logs around it. Breaking the heart
//! kills the creaking, a heart that loses its creaking for too long forgets it.
//!
//! The creaking side (home position, damage transfer, tearing down) is in
//! [`crate::mob::fam::mount::creaking`].

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{Game, MobFamily, MobKinds, MobMount, Spawn};
use hybrid_data::names;

use hybrid_data::block::property::{AXIS, CREAKING_HEART_STATE, LEVEL, NATURAL, WATERLOGGED};
use hybrid_data::block::values::CreakingHeartState;
use std::collections::VecDeque;

use hybrid_base::hash::FxHashSet;
use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_block::StateExt;
use hybrid_data::block::{BlockId, BlockState, ids};
use hybrid_nbt::{Compound, Tag};
use hybrid_world::entity::EntityId;

use super::place::{tags, util};
use super::{BlockBehaviour, sound_id};
use crate::game_events::events;
use crate::mob_kind::Kind;
use crate::output::GameEventContext;
use crate::output::SOUND_BLOCKS;
use crate::state::level::Level;
use crate::state::level::block_entity::BlockEntity;
use crate::state::mob::fam::mount::creaking::HeartDeath;

/// `PLAYER_DETECTION_RANGE`.
const PLAYER_DETECTION_RANGE: f64 = 32.0;
/// `DISTANCE_CREAKING_TOO_FAR`.
const DISTANCE_CREAKING_TOO_FAR: f64 = 34.0;
/// `SPAWN_RANGE_XZ`.
const SPAWN_RANGE_XZ: i32 = 16;
/// `SPAWN_RANGE_Y`.
const SPAWN_RANGE_Y: i32 = 8;
/// `ATTEMPTS_PER_SPAWN`.
const ATTEMPTS_PER_SPAWN: i32 = 5;
/// `TICKS_GRACE_PERIOD`: how long an unresolved creaking UUID is kept.
const TICKS_GRACE_PERIOD: i64 = 30;
/// How far the heart looks for its creaking by UUID (`getEntity(uuid)` is level wide; a
/// creaking farther than [`DISTANCE_CREAKING_TOO_FAR`] is torn down anyway).
const SEARCH_RADIUS: f64 = 64.0;
/// `Creaking.CREAKING_ORANGE`.
const CREAKING_ORANGE: i32 = 16_545_810;
/// `Creaking.CREAKING_GRAY`.
const CREAKING_GRAY: i32 = 6_250_335;

pub use crate::state::block::creaking_heart::{CreakingHeart, Link};

impl CreakingHeart {
    /// `loadAdditional`: the creaking's UUID, unresolved.
    pub fn load(&mut self, nbt: &Compound) {
        match nbt.get_uuid("creaking") {
            Some(uuid) => self.set_uuid(uuid),
            None => self.creaking = None,
        }
    }

    /// `saveAdditional`.
    pub fn save(&self, nbt: &mut Compound) {
        if let Some(link) = self.creaking {
            nbt.insert("creaking", Tag::uuid(link.uuid));
        }
    }

    /// `setCreakingInfo(uuid)`.
    fn set_uuid(&mut self, uuid: u128) {
        self.creaking = Some(Link { uuid, entity: None });
        self.ticks_existed = 0;
    }
}

/// Fills the creaking heart behaviours.
pub(super) fn fill(block: BlockId, b: &mut BlockBehaviour) {
    if block == ids::CREAKING_HEART {
        b.tick = Some(tick);
        b.analog_output = Some(analog_output);
        b.affect_neighbors_after_removal = Some(super::dispenser::container_removed);
    }
}

fn heart(level: &Level, pos: BlockPos) -> Option<&CreakingHeart> {
    match level.block_entity(pos) {
        Some(BlockEntity::CreakingHeart(h)) => Some(h),
        _ => None,
    }
}

fn heart_mut(level: &mut Level, pos: BlockPos) -> Option<&mut CreakingHeart> {
    match level.block_entity_mut(pos) {
        Some(BlockEntity::CreakingHeart(h)) => Some(h),
        _ => None,
    }
}

fn heart_state(state: BlockState) -> CreakingHeartState {
    state
        .get(CREAKING_HEART_STATE)
        .unwrap_or(CreakingHeartState::Uprooted)
}

/// `CreakingHeartBlock.hasRequiredLogs`: pale oak logs of the heart's axis on both sides.
pub fn has_required_logs(level: &Level, state: BlockState, pos: BlockPos) -> bool {
    let Some(axis) = state.get(AXIS) else {
        return false;
    };
    [util::from_axis(axis, false), util::from_axis(axis, true)]
        .into_iter()
        .all(|d| {
            let n = level.block(pos.relative(d));
            tags::PALE_OAK_LOGS.has(level.game_data(), n) && n.get(AXIS) == Some(axis)
        })
}

/// `EnvironmentAttributes.CREAKING_ACTIVE` at the heart.
fn creaking_active(level: &Level, pos: BlockPos) -> bool {
    level.bool_attribute_at(
        hybrid_gamedata::environment::attr::CREAKING_ACTIVE,
        crate::game_events::center(pos),
        level.spawner_env.env.creaking_active,
    )
}

/// `CreakingHeartBlock.updateState`: an uprooted heart between logs becomes awake or dormant.
fn update_state(level: &Level, state: BlockState, pos: BlockPos) -> BlockState {
    if has_required_logs(level, state, pos) && heart_state(state) == CreakingHeartState::Uprooted {
        state.set(
            CREAKING_HEART_STATE,
            if creaking_active(level, pos) {
                CreakingHeartState::Awake
            } else {
                CreakingHeartState::Dormant
            },
        )
    } else {
        state
    }
}

/// `CreakingHeartBlock.getStateForPlacement` after the shape: awake at night.
pub fn placement_state(level: &Level, state: BlockState, pos: BlockPos) -> BlockState {
    if state.is(ids::CREAKING_HEART)
        && heart_state(state) == CreakingHeartState::Dormant
        && creaking_active(level, pos)
    {
        state.set(CREAKING_HEART_STATE, CreakingHeartState::Awake)
    } else {
        state
    }
}

/// `CreakingHeartBlock.tick` (scheduled by `updateShape`).
fn tick(level: &mut Level, state: BlockState, pos: BlockPos) {
    let updated = update_state(level, state, pos);
    if updated != state {
        level.set_block_and_update(pos, updated);
    }
}

/// `CreakingHeartBlock.getAnalogOutputSignal`.
fn analog_output(level: &Level, state: BlockState, pos: BlockPos, _: Direction) -> i32 {
    if heart_state(state) == CreakingHeartState::Uprooted {
        return 0;
    }
    heart(level, pos).map_or(0, |h| h.output_signal)
}

/// Whether the creaking with `uuid` is the one the heart at `pos` protects (`isProtector`).
pub fn is_protector(level: &Level, pos: BlockPos, uuid: u128) -> bool {
    heart(level, pos).is_some_and(|h| h.creaking.is_some_and(|l| l.uuid == uuid))
}

/// The live creaking with `uuid` near `pos`.
fn find_creaking(level: &Level, pos: BlockPos, uuid: u128) -> Option<EntityId> {
    let c = super::spawner::center(pos);
    let r = SEARCH_RADIUS;
    let area = Aabb::new(c.x - r, c.y - r, c.z - r, c.x + r, c.y + r, c.z + r);
    let mut found = None;
    level.entities.store.for_each_in(&area, false, |id| {
        if found.is_none() && live_creaking(level, id, uuid, pos) {
            found = Some(id);
        }
    });
    found
}

/// Whether `id` is the creaking with `uuid`, not removed and not bound to another heart.
fn live_creaking(level: &Level, id: EntityId, uuid: u128, pos: BlockPos) -> bool {
    level
        .entities
        .store
        .get(id)
        .is_some_and(|e| e.uuid() == uuid)
        && level.entities.mob(id).is_some_and(|m| {
            m.kind == Kind::Creaking && !m.removed && home_of(m).is_none_or(|h| h == pos)
        })
}

/// The heart a creaking is bound to (`getHomePos`).
fn home_of(m: &crate::state::mob::MobData) -> Option<BlockPos> {
    use crate::state::mob::fam::{Ext, mount::State};
    match &m.ext {
        Ext::Mount(State::Creaking(c)) => c.home,
        _ => None,
    }
}

/// Whether the creaking with `uuid` is loaded and bound to a heart other than `pos`: a stale
/// link a rebinding left behind.
fn bound_elsewhere(level: &Level, pos: BlockPos, uuid: u128) -> bool {
    level
        .entities
        .store
        .by_uuid(uuid)
        .and_then(|id| level.entities.mob(id))
        .and_then(home_of)
        .is_some_and(|h| h != pos)
}

/// `getCreakingProtector`: the creaking, resolving its UUID; an unresolved UUID is forgotten
/// after the grace period.
fn protector(level: &mut Level, pos: BlockPos) -> Option<EntityId> {
    let link = heart(level, pos)?.creaking?;
    if let Some(id) = link.entity {
        if live_creaking(level, id, link.uuid, pos) {
            return Some(id);
        }
        heart_mut(level, pos)?.set_uuid(link.uuid);
    }
    if let Some(id) = find_creaking(level, pos, link.uuid) {
        heart_mut(level, pos)?.creaking = Some(Link {
            uuid: link.uuid,
            entity: Some(id),
        });
        return Some(id);
    }
    let h = heart_mut(level, pos)?;
    if h.ticks_existed >= TICKS_GRACE_PERIOD {
        h.creaking = None;
        level.block_entities.touch(pos.chunk());
    }
    None
}

fn creaking_box(level: &Level, id: EntityId) -> Option<Aabb> {
    level.entities.store.get(id).map(|e| e.aabb())
}

fn box_center(b: &Aabb) -> Vec3 {
    Vec3::new(
        (b.min_x + b.max_x) / 2.0,
        (b.min_y + b.max_y) / 2.0,
        (b.min_z + b.max_z) / 2.0,
    )
}

/// `distanceToCreaking`: from the heart's bottom centre, 0 without a creaking.
fn distance_to_creaking(level: &mut Level, pos: BlockPos) -> f64 {
    let Some(id) = protector(level, pos) else {
        return 0.0;
    };
    let bottom = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y),
        f64::from(pos.z) + 0.5,
    );
    level
        .entities
        .store
        .get(id)
        .map_or(0.0, |e| e.pos().distance_to_sqr(bottom).sqrt())
}

/// `computeAnalogOutputSignal`: 15 next to the heart, down to 0 at 32 blocks.
fn compute_output(level: &mut Level, pos: BlockPos) -> i32 {
    if heart(level, pos).is_none_or(|h| h.creaking.is_none()) || protector(level, pos).is_none() {
        return 0;
    }
    let distance = distance_to_creaking(level, pos);
    let scaled = distance.clamp(0.0, 32.0) / 32.0;
    let floor = (scaled * 15.0).floor() as i32;
    15 - floor
}

/// `CreakingHeartBlockEntity.serverTick`. An uprooted heart has no ticker in Vanilla
/// (`getTicker`); here it skips the tick.
pub fn server_tick(level: &mut Level, pos: BlockPos, state: BlockState) {
    if heart_state(state) == CreakingHeartState::Uprooted {
        return;
    }
    let Some(h) = heart_mut(level, pos) else {
        return;
    };
    h.ticks_existed += 1;
    let computed = compute_output(level, pos);
    let Some(h) = heart_mut(level, pos) else {
        return;
    };
    if h.output_signal != computed {
        h.output_signal = computed;
        level.update_neighbour_for_output_signal(pos, ids::CREAKING_HEART);
    }
    tick_emitter(level, pos);
    let Some(h) = heart_mut(level, pos) else {
        return;
    };
    let ticker = h.ticker;
    h.ticker -= 1;
    if ticker >= 0 {
        return;
    }
    let next = level.random().next_int_bounded(5) + 20;
    if let Some(h) = heart_mut(level, pos) {
        h.ticker = next;
    }
    let updated = update_creaking_state(level, state, pos);
    if updated != state {
        level.set_block_and_update(pos, updated);
        if heart_state(updated) == CreakingHeartState::Uprooted {
            return;
        }
    }
    let has_info = heart(level, pos).is_some_and(|h| h.creaking.is_some());
    if !has_info {
        let env = level.spawner_env;
        if heart_state(updated) == CreakingHeartState::Awake
            && env.spawn_mobs
            && env.spawn_monsters
            && env.difficulty != crate::rules::Difficulty::Peaceful
            && nearest_player_near(level, pos)
            && let Some(id) = spawn_protector(level, pos)
        {
            bind_spawned(level, pos, id);
        }
    } else if let Some(id) = protector(level, pos) {
        let persistent = level.entities.mob(id).is_some_and(|m| m.persistent);
        if (!creaking_active(level, pos) && !persistent)
            || distance_to_creaking(level, pos) > DISTANCE_CREAKING_TOO_FAR
            || player_is_stuck_in(level, id)
        {
            remove_protector(level, pos, None);
        }
    }
}

/// A creaking `spawnProtector` added becomes the heart's (`setCreakingInfo`), with the spawn
/// sounds.
fn bind_spawned(level: &mut Level, pos: BlockPos, id: EntityId) {
    let uuid = level.entities.store.get(id).map_or(0, |e| e.uuid());
    if let Some(h) = heart_mut(level, pos) {
        h.creaking = Some(Link {
            uuid,
            entity: Some(id),
        });
    }
    level.block_entities.touch(pos.chunk());
    creaking_sound(level, id, names::sound_event::ENTITY_CREAKING_SPAWN);
    level.play_block_sound(
        None,
        pos,
        sound_id("block.creaking_heart.spawn"),
        SOUND_BLOCKS,
        1.0,
        1.0,
    );
}

/// The UUID of the creaking the heart at `pos` knows (`creakingInfo`); `None` for a block
/// that is no creaking heart.
pub fn creaking_of(level: &Level, pos: BlockPos) -> Option<Option<u128>> {
    heart(level, pos).map(|h| {
        h.creaking
            .map(|l| l.uuid)
            .filter(|&u| !bound_elsewhere(level, pos, u))
    })
}

/// Binds the creaking `id` to the heart at `pos` (Paper's `setCreaking`: `setCreakingInfo`,
/// the creaking's home becomes the heart), `None` forgets the old one (`clearCreakingInfo`).
/// False for a block that is no creaking heart or an entity that is no creaking.
pub fn set_creaking(level: &mut Level, pos: BlockPos, id: Option<EntityId>) -> bool {
    if heart(level, pos).is_none() {
        return false;
    }
    let link = match id {
        Some(id) => {
            let Some(m) = level.entities.mob_mut(id) else {
                return false;
            };
            if m.kind != Kind::Creaking {
                return false;
            }
            let old_home = home_of(m).filter(|&h| h != pos);
            Game::set_transient(m, pos);
            let uuid = level.entities.store.get(id).map_or(0, |e| e.uuid());
            if let Some(old) = old_home
                && is_protector(level, old, uuid)
                && let Some(h) = heart_mut(level, old)
            {
                h.creaking = None;
                level.block_entities.touch(old.chunk());
            }
            Some(Link {
                uuid,
                entity: Some(id),
            })
        }
        None => None,
    };
    if let Some(h) = heart_mut(level, pos) {
        h.creaking = link;
        h.ticks_existed = 0;
    }
    level.block_entities.touch(pos.chunk());
    true
}

/// Paper's `spawnCreaking`: `spawnProtector` now, the creaking bound to the heart. `None` for
/// a block that is no creaking heart, `Some(None)` when none could spawn.
pub fn spawn_creaking(level: &mut Level, pos: BlockPos) -> Option<Option<EntityId>> {
    heart(level, pos)?;
    let id = spawn_protector(level, pos);
    if let Some(id) = id {
        bind_spawned(level, pos, id);
    }
    Some(id)
}

/// Paper's `spreadResin`: one resin clump around the heart at `pos`. `None` for a block that
/// is no creaking heart, `Some(None)` when it went nowhere.
pub fn plugin_spread_resin(level: &mut Level, pos: BlockPos) -> Option<Option<BlockPos>> {
    heart(level, pos)?;
    Some(spread_resin(level, pos))
}

/// The hurt effect of the last player hit: trail particles and the heart's sound wandering
/// from the creaking to the heart.
fn tick_emitter(level: &mut Level, pos: BlockPos) {
    let Some(h) = heart(level, pos) else {
        return;
    };
    let emitter = h.emitter;
    if emitter <= 0 {
        return;
    }
    if emitter > 50 {
        emit_particles(level, pos, 1, true);
        emit_particles(level, pos, 1, false);
    }
    if emitter % 10 == 0 && heart(level, pos).is_some_and(|h| h.emitter_target.is_some()) {
        if let Some(id) = protector(level, pos)
            && let Some(b) = creaking_box(level, id)
            && let Some(h) = heart_mut(level, pos)
        {
            h.emitter_target = Some(box_center(&b));
        }
        let Some(target) = heart(level, pos).and_then(|h| h.emitter_target) else {
            return;
        };
        let center = super::spawner::center(pos);
        let progress = 0.2_f32 + 0.8_f32 * (100 - emitter) as f32 / 100.0;
        let p = f64::from(progress);
        let at = Vec3::new(
            (center.x - target.x) * p + target.x,
            (center.y - target.y) * p + target.y,
            (center.z - target.z) * p + target.z,
        );
        let sound_pos = BlockPos::containing(at.x, at.y, at.z);
        let volume = emitter as f32 / 2.0 / 100.0 + 0.5;
        level.play_block_sound(
            None,
            sound_pos,
            sound_id("block.creaking_heart.hurt"),
            SOUND_BLOCKS,
            volume,
            1.0,
        );
    }
    if let Some(h) = heart_mut(level, pos) {
        h.emitter -= 1;
    }
}

/// `updateCreakingState`: uprooted without logs and creaking, else awake or dormant by the
/// time.
fn update_creaking_state(level: &Level, state: BlockState, pos: BlockPos) -> BlockState {
    let no_info = heart(level, pos).is_none_or(|h| h.creaking.is_none());
    if !has_required_logs(level, state, pos) && no_info {
        state.set(CREAKING_HEART_STATE, CreakingHeartState::Uprooted)
    } else {
        state.set(
            CREAKING_HEART_STATE,
            if creaking_active(level, pos) {
                CreakingHeartState::Awake
            } else {
                CreakingHeartState::Dormant
            },
        )
    }
}

/// `level.getNearestPlayer(x, y, z, 32, false) != null`: a non-spectator player within 32
/// blocks of the heart's corner.
fn nearest_player_near(level: &Level, pos: BlockPos) -> bool {
    let at = Vec3::new(f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
    let range = PLAYER_DETECTION_RANGE * PLAYER_DETECTION_RANGE;
    level.entities.all_players().any(|(id, p)| {
        !p.unseen()
            && level
                .entities
                .store
                .get(id)
                .is_some_and(|e| e.pos().distance_to_sqr(at) < range)
    })
}

/// `Creaking.playerIsStuckInYou`: a nearby player's eyes were inside the creaking for more
/// than 4 checks.
fn player_is_stuck_in(level: &mut Level, id: EntityId) -> bool {
    let Some(own) = creaking_box(level, id) else {
        return false;
    };
    let players: Vec<EntityId> = level
        .entities
        .mob(id)
        .and_then(|m| m.brain.as_deref())
        .map(|b| {
            b.entities(crate::state::mob::brain::memory::MemoryType::NearestPlayers)
                .to_vec()
        })
        .unwrap_or_default();
    let inside = players.iter().any(|&p| {
        level.entities.store.get(p).is_some_and(|e| {
            let info = e.kind().info();
            let eye =
                f64::from(info.eye_height) * f64::from(e.dims().height / info.height.max(0.01));
            let at = e.pos();
            own.contains(at.x, at.y + eye, at.z)
        })
    });
    let Some(m) = level.entities.mob_mut(id) else {
        return false;
    };
    let c = Game::creaking_mut(m);
    if players.is_empty() || !inside {
        c.player_stuck_counter = 0;
        return false;
    }
    c.player_stuck_counter += 1;
    c.player_stuck_counter > 4
}

/// `spawnProtector`: `SpawnUtil.trySpawnMob(CREAKING, SPAWNER, level, pos, 5, 16, 8,
/// ON_TOP_OF_COLLIDER_NO_LEAVES, true)`, then the creaking is bound to the heart.
fn spawn_protector(level: &mut Level, pos: BlockPos) -> Option<EntityId> {
    let type_id = Kind::Creaking.type_id();
    for _ in 0..ATTEMPTS_PER_SPAWN {
        let dx = level
            .random()
            .next_int_between_inclusive(-SPAWN_RANGE_XZ, SPAWN_RANGE_XZ);
        let dz = level
            .random()
            .next_int_between_inclusive(-SPAWN_RANGE_XZ, SPAWN_RANGE_XZ);
        let search = pos.offset(dx, SPAWN_RANGE_Y, dz);
        if !level
            .border
            .is_within_bounds(f64::from(search.x), f64::from(search.z))
        {
            continue;
        }
        let Some(at_block) = spawn_position(level, search) else {
            continue;
        };
        let at = Vec3::new(
            f64::from(at_block.x) + 0.5,
            f64::from(at_block.y),
            f64::from(at_block.z) + 0.5,
        );
        if !super::spawner::no_collision_at(level, type_id, at) {
            continue;
        }
        // `EntityType.create`: the yaw, then `finalizeSpawn(SPAWNER)`.
        let mut mob =
            crate::state::MobData::new(Kind::Creaking, crate::seeds::new_entity_seed(&level.seeds));
        let y_rot = hybrid_base::math::wrap_degrees_f(level.random().next_float() * 360.0);
        let extra = super::spawner::finalize_spawner_mob(
            level,
            &mut mob,
            at,
            crate::spawn_data::SpawnReason::Spawner,
        );
        if !super::spawner::mob_spawn_checks(level, &mob, at, true) {
            continue;
        }
        Game::set_transient(&mut mob, pos);
        let id = Game::add_mob_with(
            level,
            mob,
            at,
            y_rot,
            extra,
            crate::spawn_data::SpawnReason::Spawner,
        );
        // `playAmbientSound`.
        let data = level.game_data_arc().cloned();
        if let Some(sound) = level
            .entities
            .mob_mut(id)
            .and_then(|m| Game::ambient_sound(data.as_deref(), m))
        {
            creaking_sound(level, id, sound);
        }
        level.game_event(events().entity_place, at, GameEventContext::of(Some(id)));
        // The poof particles at the new creaking.
        level.broadcast_entity_event(id, 60);
        return Some(id);
    }
    None
}

/// `SpawnUtil.moveToPossibleSpawnPosition` with `ON_TOP_OF_COLLIDER_NO_LEAVES`: the first
/// block top below `search` with an empty collision above that is no leaves.
fn spawn_position(level: &Level, search: BlockPos) -> Option<BlockPos> {
    let mut pos = search;
    let mut above = level.block(pos);
    for _ in -SPAWN_RANGE_Y..=SPAWN_RANGE_Y {
        pos = pos.offset(0, -1, 0);
        let current = level.block(pos);
        if above.collision_shape().is_empty()
            && !tags::LEAVES.has(level.game_data(), current)
            && util::face_full(current.collision_shape(), Direction::Up)
        {
            return Some(pos.offset(0, 1, 0));
        }
        above = current;
    }
    None
}

/// `creakingHurt`: a player hit the protecting creaking. Trail particles, and an awake heart
/// grows 2 or 3 resin clumps on its logs.
pub fn creaking_hurt(level: &mut Level, pos: BlockPos) {
    let Some(id) = protector(level, pos) else {
        return;
    };
    if heart(level, pos).is_none_or(|h| h.emitter > 0) {
        return;
    }
    emit_particles(level, pos, 20, false);
    let state = level.block(pos);
    if heart_state(state) == CreakingHeartState::Awake {
        let clumps = level.random().next_int_between_inclusive(2, 3);
        for _ in 0..clumps {
            if let Some(placed) = spread_resin(level, pos) {
                level.play_block_sound(
                    None,
                    placed,
                    sound_id("block.resin.place"),
                    SOUND_BLOCKS,
                    1.0,
                    1.0,
                );
                level.game_event_block(
                    events().block_place,
                    placed,
                    GameEventContext::with_state(None, state),
                );
            }
        }
    }
    let target = creaking_box(level, id).map(|b| box_center(&b));
    if let Some(h) = heart_mut(level, pos) {
        h.emitter = 100;
        h.emitter_target = target;
    }
}

/// `Util.shuffledCopy(Direction.values(), random)`.
fn shuffled_directions(level: &mut Level) -> [Direction; 6] {
    let mut dirs = Direction::ALL;
    for i in (2..=dirs.len()).rev() {
        let swap = level.random().next_int_bounded(i as i32) as usize;
        dirs.swap(i - 1, swap);
    }
    dirs
}

/// `spreadResin`: a breadth first walk over the pale oak logs (depth 2, 64 nodes) that puts a
/// resin clump face on the first free side of a log.
fn spread_resin(level: &mut Level, start: BlockPos) -> Option<BlockPos> {
    let mut nodes: VecDeque<(BlockPos, i32)> = VecDeque::new();
    let mut visited: FxHashSet<i64> = FxHashSet::default();
    nodes.push_back((start, 0));
    let mut count = 0;
    while let Some((current, depth)) = nodes.pop_front() {
        if !visited.insert(current.as_long()) {
            continue;
        }
        // The node processor.
        if tags::PALE_OAK_LOGS.has(level.game_data(), level.block(current)) {
            for dir in shuffled_directions(level) {
                let n = current.relative(dir);
                let mut neighbour = level.block(n);
                let opposite = dir.opposite();
                if neighbour.is_air() {
                    neighbour = ids::RESIN_CLUMP.default_state();
                } else if neighbour.is(ids::WATER) && neighbour.get(LEVEL) == Some(0) {
                    neighbour = ids::RESIN_CLUMP.default_state().set(WATERLOGGED, true);
                }
                let face = util::direction_property(opposite);
                if neighbour.is(ids::RESIN_CLUMP) && !neighbour.flag(face) {
                    level.set_block_and_update(n, neighbour.set(face, true));
                    return Some(n);
                }
            }
        }
        count += 1;
        if count >= 64 {
            return None;
        }
        if depth < 2 {
            // The neighbour provider: the logs around, in a shuffled order.
            for dir in shuffled_directions(level) {
                let n = current.relative(dir);
                if tags::PALE_OAK_LOGS.has(level.game_data(), level.block(n)) {
                    nodes.push_back((n, depth + 1));
                }
            }
        }
    }
    None
}

/// `emitParticles`: trail particles between the creaking and the heart (orange towards the
/// creaking, grey towards the heart).
fn emit_particles(level: &mut Level, pos: BlockPos, count: i32, towards_creaking: bool) {
    let Some(id) = protector(level, pos) else {
        return;
    };
    let Some(b) = creaking_box(level, id) else {
        return;
    };
    let color = if towards_creaking {
        CREAKING_ORANGE
    } else {
        CREAKING_GRAY
    };
    for _ in 0..count {
        let r = level.random();
        let mut source = Vec3::new(
            b.min_x + r.next_double() * (b.max_x - b.min_x),
            b.min_y + r.next_double() * (b.max_y - b.min_y),
            b.min_z + r.next_double() * (b.max_z - b.min_z),
        );
        let mut destination = Vec3::new(
            f64::from(pos.x) + r.next_double(),
            f64::from(pos.y) + r.next_double(),
            f64::from(pos.z) + r.next_double(),
        );
        if towards_creaking {
            std::mem::swap(&mut source, &mut destination);
        }
        let duration = r.next_int_bounded(40) + 10;
        // `TrailParticleOption(target, color, duration)`.
        let mut options = Vec::with_capacity(32);
        for v in [destination.x, destination.y, destination.z] {
            options.extend_from_slice(&v.to_be_bytes());
        }
        options.extend_from_slice(&color.to_be_bytes());
        hybrid_protocol::codec::write_varint(&mut options, duration);
        let particle = crate::particles::Particle {
            kind: i32::from(
                hybrid_data::registry::PARTICLE_TYPE
                    .id(names::particle_type::TRAIL)
                    .unwrap_or(0),
            ),
            options,
        };
        let mut packet = crate::particles::packet(particle, source, 1, Vec3::ZERO, 0.0);
        packet.override_limiter = true;
        packet.always_show = true;
        level.send_particles_packet(packet);
    }
}

/// `removeProtector(damageSource)`: without a source the creaking crumbles at once
/// (`tearDown`); with one it dies (`creakingDeathEffects`) and twitches until it crumbles.
pub fn remove_protector(level: &mut Level, pos: BlockPos, death: Option<HeartDeath>) {
    let Some(id) = protector(level, pos) else {
        return;
    };
    match death {
        None => tear_down(level, id),
        Some(death) => {
            if let Some(m) = level.entities.mob_mut(id) {
                let c = Game::creaking_mut(m);
                c.pending_death = Some(death);
                c.tearing_down = true;
                m.health = 0.0;
            }
            if let Some(mut e) = level.entities.store.get_mut(id) {
                e.mark_data_dirty();
            }
        }
    }
    if let Some(h) = heart_mut(level, pos) {
        h.creaking = None;
    }
    level.block_entities.touch(pos.chunk());
}

/// `Creaking.tearDown` from the level: the death sound, then the creaking is discarded.
fn tear_down(level: &mut Level, id: EntityId) {
    if let Some(sound) = level
        .entities
        .mob(id)
        .map(|m| Game::death_sound(level.game_data(), m))
    {
        creaking_sound(level, id, sound);
    }
    level.entities.despawn(id);
}

/// `Mob.makeSound(sound)` of a creaking from the level: the mob's voice pitch.
fn creaking_sound(level: &mut Level, id: EntityId, sound: &str) {
    let Some(pos) = level.entities.store.get(id).map(|e| e.pos()) else {
        return;
    };
    let Some(m) = level.entities.mob_mut(id) else {
        return;
    };
    if m.silent {
        return;
    }
    let volume = Game::mob_sound_volume(m);
    let a = m.random.next_float();
    let b = m.random.next_float();
    let pitch = (a - b) * 0.2 + if m.baby { 1.5 } else { 1.0 };
    let source = m.kind.sound_source() as u8;
    let name = sound.strip_prefix("minecraft:").unwrap_or(sound);
    level.play_sound(
        None,
        pos.x,
        pos.y,
        pos.z,
        sound_id(name),
        source,
        volume,
        pitch,
    );
}

/// `CreakingHeartBlock.tryAwardExperience`: 20 to 24 experience for a natural heart, unless
/// the player prevents drops or spectates.
fn try_award_experience(level: &mut Level, state: BlockState, pos: BlockPos, prevents: bool) {
    if prevents || !state.flag(NATURAL) {
        return;
    }
    let amount = level.random().next_int_between_inclusive(20, 24);
    if level.settings.block_drops {
        level.award_experience(super::spawner::center(pos), amount);
    }
}

/// `CreakingHeartBlock.playerWillDestroy`: the creaking dies by the player's attack.
/// `prevents_drops` is `preventsBlockDrops() || isSpectator()`.
pub fn player_will_destroy(
    level: &mut Level,
    pos: BlockPos,
    state: BlockState,
    player: EntityId,
    prevents_drops: bool,
) {
    if heart(level, pos).is_none() {
        return;
    }
    remove_protector(level, pos, Some(HeartDeath::Player(player)));
    try_award_experience(level, state, pos, prevents_drops);
}

/// `CreakingHeartBlock.onExplosionHit` of a block breaking explosion: the creaking dies by the
/// explosion, a player who caused it gets the experience.
pub fn on_explosion_hit(
    level: &mut Level,
    pos: BlockPos,
    state: BlockState,
    source: Option<EntityId>,
    indirect: Option<EntityId>,
    center: Vec3,
) {
    if heart(level, pos).is_none() {
        return;
    }
    remove_protector(
        level,
        pos,
        Some(HeartDeath::Explosion {
            source,
            indirect,
            center,
        }),
    );
    if let Some(player) = indirect.and_then(|i| level.entities.player(i)) {
        let prevents = player.game_mode == hybrid_config::GameMode::Creative;
        try_award_experience(level, state, pos, prevents);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebinding_a_creaking_releases_its_old_heart() {
        let mut level = crate::level::tests::flat_level();
        let (a, b) = (BlockPos::new(2, -60, 2), BlockPos::new(6, -60, 2));
        for p in [a, b] {
            let heart = ids::CREAKING_HEART.default_state();
            assert!(level.set_block(p, heart, crate::level::update::ALL));
        }
        let id = crate::mob::spawn::add_mob(
            &mut level,
            crate::mob::MobData::new(Kind::Creaking, 1),
            Vec3::new(4.5, -60.0, 4.5),
            0.0,
            crate::mob::fam::SpawnReason::Command,
        );
        let uuid = level
            .entities
            .store
            .get(id)
            .map(|e| e.uuid())
            .expect("creaking");
        assert!(set_creaking(&mut level, a, Some(id)));
        assert!(set_creaking(&mut level, b, Some(id)));
        assert_eq!(creaking_of(&level, a), Some(None));
        assert_eq!(creaking_of(&level, b), Some(Some(uuid)));
        // A stale link as saved before: the old heart neither reports nor removes it.
        heart_mut(&mut level, a).expect("heart").creaking = Some(Link { uuid, entity: None });
        assert_eq!(creaking_of(&level, a), Some(None));
        remove_protector(&mut level, a, None);
        assert!(level.entities.mob(id).is_some_and(|m| !m.removed));
        assert!(is_protector(&level, b, uuid));
        assert_eq!(protector(&mut level, b), Some(id));
    }
}
