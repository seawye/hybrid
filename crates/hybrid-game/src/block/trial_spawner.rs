//! Trial spawners (`TrialSpawnerBlockEntity`, `TrialSpawner`, `TrialSpawnerStateData`,
//! `TrialSpawnerState`): the state machine in the `trial_spawner_state` property, the players
//! a spawner detected, the mobs it tracks, turning ominous through the trial omen, the reward
//! ejection and the cooldown. Configurations come from the `minecraft:trial_spawner` registry
//! (by id) or inline.
//!
//! Ominous spawners drop items on players and mobs through `OminousItemSpawner` entities
//! ([`OminousItemSpawner`], ticked by [`tick_item_spawner`]).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{Game, Spawn};

use hybrid_data::block::property::{OMINOUS, TRIAL_SPAWNER_STATE};
use hybrid_data::block::values::TrialSpawnerState;

use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_config::GameMode;
use hybrid_data::block::BlockState;
use hybrid_data::registry::qualify;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_world::entity::EntityId;

use super::sound_id;

mod ominous;
pub use ominous::*;

use super::spawner::{
    SpawnData, center, create_mob, custom_rules_valid, entity_place_event, fixed_pos,
    mob_spawn_checks, no_collision_at, random_spawn_pos, spawner_spawn_rules,
};
use crate::item::ItemStack;
use crate::mob_kind::Kind;
use crate::output::SOUND_BLOCKS as SOUND;
use crate::physics;
use crate::rules::Difficulty;
use crate::state::level::Level;
use crate::state::level::block_entity::BlockEntity;
use crate::status::EffectInstance;
use crate::status::MobEffect;
use crate::update;
use hybrid_gamedata::trial_spawner::num_i32;
pub use hybrid_gamedata::trial_spawner::{TrialConfig, TrialConfigs};

/// `MAX_MOB_TRACKING_DISTANCE`.
const MAX_MOB_TRACKING_DISTANCE: i32 = 47;
/// `TIME_BETWEEN_EACH_EJECTION`.
const TIME_BETWEEN_EACH_EJECTION: i64 = 30;

/// `TrialSpawnerState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrialState {
    Inactive,
    WaitingForPlayers,
    Active,
    WaitingForRewardEjection,
    EjectingReward,
    Cooldown,
}

impl TrialState {
    const ALL: [TrialState; 6] = [
        TrialState::Inactive,
        TrialState::WaitingForPlayers,
        TrialState::Active,
        TrialState::WaitingForRewardEjection,
        TrialState::EjectingReward,
        TrialState::Cooldown,
    ];

    /// The property value.
    pub fn name(self) -> &'static str {
        match self {
            TrialState::Inactive => "inactive",
            TrialState::WaitingForPlayers => "waiting_for_players",
            TrialState::Active => "active",
            TrialState::WaitingForRewardEjection => "waiting_for_reward_ejection",
            TrialState::EjectingReward => "ejecting_reward",
            TrialState::Cooldown => "cooldown",
        }
    }

    /// The state of a block state (`INACTIVE` without the property).
    pub fn of(state: BlockState) -> TrialState {
        state
            .get(TRIAL_SPAWNER_STATE)
            // Both enums list the states in the same (Vanilla) order.
            .map_or(TrialState::Inactive, |v| TrialState::ALL[v as usize])
    }
}

pub use crate::state::block::trial_spawner::{ConfigRef, TrialSpawner};

impl Default for ConfigRef {
    fn default() -> Self {
        ConfigRef::Inline(Box::default(), Compound::new())
    }
}

impl ConfigRef {
    fn load(tag: Option<&Tag>) -> ConfigRef {
        match tag {
            Some(Tag::String(id)) => ConfigRef::Named(qualify(id).into_owned()),
            Some(Tag::Compound(c)) => {
                ConfigRef::Inline(Box::new(TrialConfig::from_nbt(c)), c.clone())
            }
            _ => ConfigRef::default(),
        }
    }

    fn save(&self) -> Tag {
        match self {
            ConfigRef::Named(id) => Tag::String(id.clone()),
            ConfigRef::Inline(_, c) => Tag::Compound(c.clone()),
        }
    }

    /// The configuration; unknown ids fall back to the default.
    pub fn get(&self, data: Option<&hybrid_gamedata::GameData>) -> TrialConfig {
        match self {
            ConfigRef::Inline(c, _) => (**c).clone(),
            ConfigRef::Named(id) => data
                .and_then(|d| d.trial_spawner_configs.get(id).cloned())
                .unwrap_or_default(),
        }
    }
}

impl Default for TrialSpawner {
    fn default() -> Self {
        TrialSpawner {
            normal_config: ConfigRef::default(),
            ominous_config: ConfigRef::default(),
            target_cooldown_length: 36000,
            required_player_range: 14,
            detected_players: Vec::new(),
            current_mobs: Vec::new(),
            cooldown_ends_at: 0,
            next_mob_spawns_at: 0,
            total_mobs_spawned: 0,
            next_spawn_data: None,
            ejecting_loot_table: None,
            display: false,
            ominous: false,
            dispensing: None,
        }
    }
}

/// A UUID set (`UUIDUtil.CODEC_SET`) from NBT.
pub fn uuid_list(tag: Option<&Tag>) -> Vec<u128> {
    let mut out = Vec::new();
    if let Some(Tag::List(l)) = tag {
        for u in l.0.iter().filter_map(Tag::as_uuid) {
            if !out.contains(&u) {
                out.push(u);
            }
        }
    }
    out
}

/// A UUID set as NBT.
pub fn uuid_list_tag(uuids: impl Iterator<Item = u128>) -> Tag {
    Tag::List(List(uuids.map(Tag::uuid).collect()))
}

impl TrialSpawner {
    /// `TrialSpawner.load` (state data and configuration).
    pub fn load(c: &Compound) -> TrialSpawner {
        let long = |k: &str| c.get(k).and_then(Tag::as_i64).unwrap_or(0);
        // `FullConfig.MAP_CODEC`: a field out of its codec's range takes its default.
        let cooldown = Some(num_i32(c.get("target_cooldown_length"), 36000))
            .filter(|v| *v >= 0)
            .unwrap_or(36000);
        let range = Some(num_i32(c.get("required_player_range"), 14))
            .filter(|v| (1..=128).contains(v))
            .unwrap_or(14);
        let (normal_config, ominous_config) = (
            ConfigRef::load(c.get("normal_config")),
            ConfigRef::load(c.get("ominous_config")),
        );
        TrialSpawner {
            normal_config,
            ominous_config,
            target_cooldown_length: cooldown,
            required_player_range: range,
            detected_players: uuid_list(c.get("registered_players")),
            current_mobs: uuid_list(c.get("current_mobs"))
                .into_iter()
                .map(|u| (u, None))
                .collect(),
            cooldown_ends_at: long("cooldown_ends_at"),
            next_mob_spawns_at: long("next_mob_spawns_at"),
            total_mobs_spawned: num_i32(c.get("total_mobs_spawned"), 0).max(0),
            next_spawn_data: c
                .get("spawn_data")
                .and_then(Tag::as_compound)
                .map(|d| SpawnData::from_nbt(d.clone())),
            ejecting_loot_table: c
                .get("ejecting_loot_table")
                .and_then(Tag::as_str)
                .map(|s| qualify(s).into_owned()),
            display: false,
            ominous: false,
            dispensing: None,
        }
    }

    /// `TrialSpawner.store`: the fields that differ from their defaults.
    pub fn save(&self, out: &mut Compound) {
        if !self.detected_players.is_empty() {
            out.insert(
                "registered_players",
                uuid_list_tag(self.detected_players.iter().copied()),
            );
        }
        if !self.current_mobs.is_empty() {
            out.insert(
                "current_mobs",
                uuid_list_tag(self.current_mobs.iter().map(|(u, _)| *u)),
            );
        }
        if self.cooldown_ends_at != 0 {
            out.insert("cooldown_ends_at", self.cooldown_ends_at);
        }
        if self.next_mob_spawns_at != 0 {
            out.insert("next_mob_spawns_at", self.next_mob_spawns_at);
        }
        if self.total_mobs_spawned != 0 {
            out.insert("total_mobs_spawned", self.total_mobs_spawned);
        }
        if let Some(d) = &self.next_spawn_data {
            out.insert("spawn_data", d.0.clone());
        }
        if let Some(t) = &self.ejecting_loot_table {
            out.insert("ejecting_loot_table", Tag::String(t.clone()));
        }
        if self.normal_config != ConfigRef::default() {
            out.insert("normal_config", self.normal_config.save());
        }
        if self.ominous_config != ConfigRef::default() {
            out.insert("ominous_config", self.ominous_config.save());
        }
        if self.target_cooldown_length != 36000 {
            out.insert("target_cooldown_length", self.target_cooldown_length);
        }
        if self.required_player_range != 14 {
            out.insert("required_player_range", self.required_player_range);
        }
    }

    /// `TrialSpawnerStateData.getUpdateTag(state)`.
    pub fn update_tag(&self, state: TrialState) -> Compound {
        let mut c = Compound::new();
        if state == TrialState::Active {
            c.insert("next_mob_spawns_at", self.next_mob_spawns_at);
        }
        if let Some(d) = &self.next_spawn_data {
            c.insert("spawn_data", d.0.clone());
        }
        c
    }

    /// `activeConfig`.
    pub fn active_config(&self, game_data: Option<&hybrid_gamedata::GameData>) -> TrialConfig {
        if self.ominous {
            self.ominous_config.get(game_data)
        } else {
            self.normal_config.get(game_data)
        }
    }

    /// `resetStatistics`.
    pub fn reset_statistics(&mut self) {
        self.detected_players.clear();
        self.total_mobs_spawned = 0;
        self.next_mob_spawns_at = 0;
        self.cooldown_ends_at = 0;
    }

    /// `TrialSpawner.overrideEntityToSpawn(type / entityData)` without the state change: both
    /// configurations spawn only `entity` with `extra` merged in, and the data is reset.
    pub fn override_entity(
        &mut self,
        data: Option<&hybrid_gamedata::GameData>,
        entity: &str,
        extra: &Compound,
    ) {
        self.reset();
        for config in [&mut self.normal_config, &mut self.ominous_config] {
            let c = config.get(data).with_spawning(entity, extra);
            let nbt = c.to_nbt();
            *config = ConfigRef::Inline(Box::new(c), nbt);
        }
    }

    /// `reset`.
    pub fn reset(&mut self) {
        self.current_mobs.clear();
        self.next_spawn_data = None;
        self.reset_statistics();
    }

    /// `countAdditionalPlayers`.
    pub fn additional_players(&self) -> i32 {
        i32::try_from(self.detected_players.len().saturating_sub(1)).unwrap_or(i32::MAX)
    }

    /// `hasFinishedSpawningAllMobs`.
    pub fn finished_spawning(&self, config: &TrialConfig, additional: i32) -> bool {
        self.total_mobs_spawned >= config.target_total_mobs(additional)
    }

    /// `isReadyToSpawnNextMob`.
    pub fn ready_to_spawn(&self, game_time: i64, config: &TrialConfig, additional: i32) -> bool {
        game_time >= self.next_mob_spawns_at
            && i32::try_from(self.current_mobs.len()).unwrap_or(i32::MAX)
                < config.target_simultaneous_mobs(additional)
    }

    /// `isReadyToOpenShutter`.
    pub fn ready_to_open_shutter(&self, game_time: i64) -> bool {
        let started = self.cooldown_ends_at - i64::from(self.target_cooldown_length);
        game_time as f32 >= started as f32 + 40.0
    }

    /// `isReadyToEjectItems`.
    pub fn ready_to_eject(&self, game_time: i64) -> bool {
        let started = self.cooldown_ends_at - i64::from(self.target_cooldown_length);
        (game_time - started) as f32 % TIME_BETWEEN_EACH_EJECTION as f32 == 0.0
    }
}

fn spawner_mut(level: &mut Level, pos: BlockPos) -> Option<&mut TrialSpawner> {
    match level.block_entity_mut(pos) {
        Some(BlockEntity::TrialSpawner(s)) => Some(s),
        _ => None,
    }
}

/// `markUpdated`: the clients get the block entity's update tag.
fn mark_updated(level: &mut Level, pos: BlockPos) {
    level.send_block_entity_updated(pos);
}

/// `getOrCreateNextSpawnData`.
fn next_spawn_data(level: &mut Level, pos: BlockPos) -> Option<SpawnData> {
    let level_data = level.game_data_arc().cloned();
    let s = spawner_mut(level, pos)?;
    if let Some(d) = &s.next_spawn_data {
        return Some(d.clone());
    }
    let potentials = s.active_config(level_data.as_deref()).spawn_potentials;
    let selected = if potentials.is_empty() {
        None
    } else {
        potentials.get_random(level.random()).cloned()
    };
    let data = selected.unwrap_or_default();
    if let Some(s) = spawner_mut(level, pos) {
        s.next_spawn_data = Some(data.clone());
    }
    mark_updated(level, pos);
    Some(data)
}

/// `hasMobToSpawn`.
fn has_mob_to_spawn(level: &mut Level, pos: BlockPos) -> bool {
    let level_data = level.game_data_arc().cloned();
    let has_id = next_spawn_data(level, pos).is_some_and(|d| d.entity_name().is_some());
    has_id
        || spawner_mut(level, pos).is_some_and(|s| {
            !s.active_config(level_data.as_deref())
                .spawn_potentials
                .is_empty()
        })
}

/// `canSpawnInLevel`.
fn can_spawn_in_level(level: &Level) -> bool {
    let env = &level.spawner_env;
    env.spawner_blocks_work && env.difficulty != Difficulty::Peaceful && env.spawn_mobs
}

/// `inLineOfSight(level, origin, dest)`: the ray from `dest` hits nothing before the origin's
/// block (`ClipContext.Block.VISUAL`: glass, grates and bars do not block it).
pub fn in_line_of_sight(level: &Level, origin: Vec3, dest: Vec3) -> bool {
    let origin_block = BlockPos::containing(origin.x, origin.y, origin.z);
    physics::clip_visual(level, dest, origin).is_none_or(|(hit, _)| hit == origin_block)
}

/// A detected player: entity, UUID.
pub type Detected = (EntityId, u128);

/// `PlayerDetector.NO_CREATIVE_PLAYERS` / `INCLUDING_CREATIVE_PLAYERS`: players whose block is
/// closer than `range` to `pos`, not spectators (and not creative unless `creative`), with a
/// line of sight from the block's centre to their eyes when `sight`.
pub fn detect_players(
    level: &Level,
    pos: BlockPos,
    range: f64,
    creative: bool,
    sight: bool,
    out: &mut Vec<Detected>,
) {
    out.clear();
    for (id, p) in level.entities.all_players() {
        if p.unseen() || !creative && p.game_mode == GameMode::Creative {
            continue;
        }
        let Some(e) = level.entities.store.get(id) else {
            continue;
        };
        let at = e.pos();
        let block = BlockPos::containing(at.x, at.y, at.z);
        if block.dist_sqr(pos) >= range * range {
            continue;
        }
        let eye = Vec3::new(
            at.x,
            at.y + crate::player_size::player_eye_height(&level.entities, id),
            at.z,
        );
        if sight && !in_line_of_sight(level, center(pos), eye) {
            continue;
        }
        out.push((id, e.uuid()));
    }
}

/// `findPlayerWithOminousEffect`: a player with the trial omen, else the last one with a bad
/// omen.
fn player_with_ominous_effect(level: &Level, players: &[Detected]) -> Option<(EntityId, bool)> {
    let mut bad_omen = None;
    for &(id, _) in players {
        let Some(p) = level.entities.player(id) else {
            continue;
        };
        if p.survival.effects.has(MobEffect::TRIAL_OMEN) {
            return Some((id, true));
        }
        if p.survival.effects.has(MobEffect::BAD_OMEN) {
            bad_omen = Some((id, false));
        }
    }
    bad_omen
}

/// `transformBadOmenIntoTrialOmen`.
fn bad_omen_to_trial_omen(level: &mut Level, player: EntityId) {
    let level_data = level.game_data_arc().cloned();
    let Some(amplifier) = level
        .entities
        .player(player)
        .and_then(|p| p.survival.effects.amplifier(MobEffect::BAD_OMEN))
    else {
        return;
    };
    let amplifier = amplifier + 1;
    let duration = 18000 * amplifier;
    if let Some(p) = level.entities.player_mut(player) {
        p.survival.effects.remove(MobEffect::BAD_OMEN);
    }
    level.entities.add_effect(
        level_data.as_deref(),
        player,
        EffectInstance::new(MobEffect::TRIAL_OMEN, duration, 0),
        true,
    );
}

/// `tryDetectPlayers`.
fn try_detect_players(level: &mut Level, pos: BlockPos, state: TrialState) {
    let game_time = level.game_time();
    if pos.as_long().wrapping_add(game_time) % 20 != 0 {
        return;
    }
    let Some(s) = spawner_mut(level, pos) else {
        return;
    };
    let ominous = s.ominous;
    if state == TrialState::Cooldown && ominous {
        return;
    }
    let range = f64::from(s.required_player_range);
    let mut in_sight = Vec::new();
    detect_players(level, pos, range, false, true, &mut in_sight);
    let mut became_ominous = false;
    if !ominous
        && !in_sight.is_empty()
        && let Some((player, trial_omen)) = player_with_ominous_effect(level, &in_sight)
    {
        if !trial_omen {
            bad_omen_to_trial_omen(level, player);
        }
        if let Some(e) = level.entities.store.get(player) {
            let at = e.pos();
            let eye = BlockPos::containing(
                at.x,
                at.y + crate::player_size::player_eye_height(&level.entities, player),
                at.z,
            );
            level.level_event(None, 3020, eye, 0);
        }
        apply_ominous(level, pos);
        became_ominous = true;
    }
    if state != TrialState::Cooldown || became_ominous {
        let Some(s) = spawner_mut(level, pos) else {
            return;
        };
        let found = if s.detected_players.is_empty() {
            in_sight
        } else {
            let mut all = Vec::new();
            detect_players(level, pos, range, false, false, &mut all);
            all
        };
        let Some(s) = spawner_mut(level, pos) else {
            return;
        };
        let mut added = false;
        for (_, uuid) in found {
            if !s.detected_players.contains(&uuid) {
                s.detected_players.push(uuid);
                added = true;
            }
        }
        if added {
            s.next_mob_spawns_at = (game_time + 40).max(s.next_mob_spawns_at);
            let count = i32::try_from(s.detected_players.len()).unwrap_or(i32::MAX);
            let ominous = s.ominous;
            if !became_ominous {
                level.level_event(None, if ominous { 3019 } else { 3013 }, pos, count);
            }
        }
    }
}

/// `applyOminous` with `resetAfterBecomingOminous`.
fn apply_ominous(level: &mut Level, pos: BlockPos) {
    let level_data = level.game_data_arc().cloned();
    let state = level.block(pos);
    if let Some(ominous) = state.with(OMINOUS, true) {
        level.set_block(pos, ominous, update::ALL);
    }
    level.level_event(None, 3020, pos, 1);
    let game_time = level.game_time();
    let Some(s) = spawner_mut(level, pos) else {
        return;
    };
    s.ominous = true;
    let mobs: Vec<(u128, Option<EntityId>)> = std::mem::take(&mut s.current_mobs);
    let ominous_config = s.ominous_config.get(level_data.as_deref());
    if !ominous_config.spawn_potentials.is_empty() {
        s.next_spawn_data = None;
    }
    s.total_mobs_spawned = 0;
    s.next_mob_spawns_at = game_time + i64::from(ominous_config.ticks_between_spawn);
    s.cooldown_ends_at = game_time + ominous_config.ticks_between_item_spawners();
    for (uuid, id) in mobs {
        let Some(id) = id.or_else(|| find_mob(level, pos, uuid)) else {
            continue;
        };
        if let Some(e) = level.entities.store.get(id) {
            let at = e.pos();
            level.level_event(None, 3012, BlockPos::containing(at.x, at.y, at.z), 0);
            // `Mob.dropPreservedEquipment`: what the mob picked up drops.
            for slot in crate::equip::SLOTS {
                let Some(m) = level.entities.mob_mut(id) else {
                    break;
                };
                if m.equipment.drop_chance(slot) <= 1.0 || m.equipment.get(slot).is_empty() {
                    continue;
                }
                let (stack, equipped) = crate::equip::mob_swap_slot(m, slot, ItemStack::default());
                equipped.emit(level, id);
                super::drops::spawn_item_moving(level, at, stack, None, 10, None);
            }
            level.despawn(id);
        }
    }
    mark_updated(level, pos);
}

/// `removeOminous`.
fn remove_ominous(level: &mut Level, pos: BlockPos) {
    let state = level.block(pos);
    if let Some(normal) = state.with(OMINOUS, false) {
        level.set_block(pos, normal, update::ALL);
    }
    if let Some(s) = spawner_mut(level, pos) {
        s.ominous = false;
    }
}

/// The loaded entity with `uuid` within the tracking distance of the spawner.
fn find_mob(level: &Level, pos: BlockPos, uuid: u128) -> Option<EntityId> {
    let r = f64::from(MAX_MOB_TRACKING_DISTANCE + 1);
    let c = center(pos);
    let area = Aabb::new(c.x - r, c.y - r, c.z - r, c.x + r, c.y + r, c.z + r);
    let mut found = None;
    level.entities.store.for_each_in(&area, false, |id| {
        if found.is_none()
            && level
                .entities
                .store
                .get(id)
                .is_some_and(|e| e.uuid() == uuid)
        {
            found = Some(id);
        }
    });
    found
}

/// `shouldMobBeUntracked`: gone, dead or farther than 47 blocks.
fn mob_untracked(level: &Level, pos: BlockPos, uuid: u128, id: Option<EntityId>) -> bool {
    let Some(id) = id else {
        return true;
    };
    let Some(e) = level.entities.store.get(id) else {
        return true;
    };
    if e.uuid() != uuid {
        return true;
    }
    if level.entities.mob(id).is_some_and(|m| !m.is_alive()) {
        return true;
    }
    let at = e.pos();
    let max = f64::from(MAX_MOB_TRACKING_DISTANCE);
    BlockPos::containing(at.x, at.y, at.z).dist_sqr(pos) > max * max
}

/// `TrialSpawner.spawnMob`: the UUID and entity of the spawned mob.
fn spawn_mob(level: &mut Level, pos: BlockPos) -> Option<(u128, EntityId)> {
    let level_data = level.game_data_arc().cloned();
    let data = next_spawn_data(level, pos)?;
    let s = spawner_mut(level, pos)?;
    let config = s.active_config(level_data.as_deref());
    let ominous = s.ominous;
    let type_id = data.entity_type()?;
    let spawn_pos = fixed_pos(&data)
        .unwrap_or_else(|| random_spawn_pos(level.random(), pos, config.spawn_range));
    if !no_collision_at(level, type_id, spawn_pos) {
        return None;
    }
    if !in_line_of_sight(level, center(pos), spawn_pos) {
        return None;
    }
    let block = BlockPos::containing(spawn_pos.x, spawn_pos.y, spawn_pos.z);
    if let Some(kind) = Kind::of(type_id)
        && !spawner_spawn_rules(level, kind, block, true)
    {
        return None;
    }
    if let Some(rules) = data.custom_spawn_rules()
        && !custom_rules_valid(level, rules, block)
    {
        return None;
    }
    let (mut mob, at) = create_mob(level, &data, spawn_pos)?;
    let y_rot = level.random().next_float() * 360.0;
    if !mob_spawn_checks(level, &mob, at, false) {
        // The rejected mob was created all the same: its entity id is taken.
        let _ = level.network_ids().next();
        return None;
    }
    let extra = if data.has_no_configuration() {
        super::spawner::finalize_spawner_mob(
            level,
            &mut mob,
            at,
            crate::spawn_data::SpawnReason::TrialSpawner,
        )
    } else {
        Vec::new()
    };
    mob.persistent = true;
    // `nextSpawnData.getEquipment().ifPresent(mob::equip)`.
    if let Some((table, chances)) = data.equipment() {
        let table = table.to_owned();
        super::spawner::equip_from_table(level, &mut mob, at, &table, &chances);
    }
    let id = Game::add_mob_with(
        level,
        mob,
        at,
        y_rot,
        extra,
        crate::spawn_data::SpawnReason::TrialSpawner,
    );
    // `Entity.load` turned head and body to the loaded yaw (0 without `Rotation`); the random
    // yaw of `snapTo` turns the entity only.
    if let Some(m) = level.entities.mob_mut(id) {
        m.y_body_rot = 0.0;
    }
    if let Some(mut e) = level.entities.store.get_mut(id) {
        let rot = e.as_ref().rot();
        e.set_rot(hybrid_world::entity::Rotation {
            y_head_rot: 0.0,
            ..rot
        });
    }
    let uuid = level.entities.store.get(id)?.uuid();
    let flame = i32::from(ominous);
    level.level_event(None, 3011, pos, flame);
    level.level_event(None, 3012, block, flame);
    entity_place_event(level, id, block);
    Some((uuid, id))
}

/// `DefaultDispenseItemBehavior.spawnItem(level, stack, accuracy, UP, position)`.
pub fn spawn_item_up(level: &mut Level, stack: ItemStack, accuracy: i32, at: Vec3) {
    if stack.is_empty() {
        return;
    }
    let at = Vec3::new(at.x, at.y - 0.125, at.z);
    // `new ItemEntity(level, x, y, z, stack)` draws its motion and yaw from its own random.
    let Some(id) = super::drops::spawn_item_moving(level, at, stack, None, 0, None) else {
        return;
    };
    let r = level.random();
    let pow = r.next_double() * 0.1 + 0.2;
    let spread = 0.017_227_5 * f64::from(accuracy);
    let step = Direction::Up.normal();
    let vx = r.triangle(f64::from(step[0]) * pow, spread);
    let vy = r.triangle(0.2, spread);
    let vz = r.triangle(f64::from(step[2]) * pow, spread);
    if let Some(mut e) = level.entities.store.get_mut(id) {
        e.set_velocity(Vec3::new(vx, vy, vz));
    }
}

/// `ejectReward`: the items of a loot table out of the top, then level event 3014.
fn eject_reward(level: &mut Level, pos: BlockPos, table: &str) {
    let level_data = level.game_data_arc().cloned();
    let Some(data) = level_data.as_deref() else {
        return;
    };
    let mut items = Vec::new();
    // `LootContext.Builder.create`: the table's random sequence, else the level random.
    match data.loot.random_sequence(table) {
        Some(key) => {
            level.with_random_sequence(key, |r| {
                data.random_items(level_data.as_deref(), table, None, r, &mut items);
            });
        }
        None => data.random_items(
            level_data.as_deref(),
            table,
            None,
            level.random(),
            &mut items,
        ),
    }
    if !super::hook_events::dispense_loot(level, pos, 0, table, &mut items) || items.is_empty() {
        return;
    }
    let at = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 1.2,
        f64::from(pos.z) + 0.5,
    );
    for item in items {
        spawn_item_up(level, item, 2, at);
    }
    level.level_event(None, 3014, pos, 0);
}

/// `TrialSpawnerBlockEntity.setEntityId` / `setEntityData` (a spawn egg used on it, an
/// operator's with its `entity_data` as `extra`): the override, then `setState(INACTIVE)`.
pub fn set_entity_id(level: &mut Level, pos: BlockPos, entity: &str, extra: &Compound) {
    let level_data = level.game_data_arc().cloned();
    let Some(s) = spawner_mut(level, pos) else {
        return;
    };
    s.override_entity(level_data.as_deref(), entity, extra);
    set_state(level, pos, TrialState::Inactive);
}

/// `setState`.
fn set_state(level: &mut Level, pos: BlockPos, state: TrialState) {
    let block = level.block(pos);
    if let Some(next) = block.with(TRIAL_SPAWNER_STATE, TrialSpawnerState::ALL[state as usize]) {
        level.set_block(pos, next, update::ALL);
    }
}

/// `TrialSpawnerState.tickAndGetNext` of an active spawner: spawns its mobs until it is done.
fn tick_active(
    level: &mut Level,
    pos: BlockPos,
    state: TrialState,
    game_time: i64,
    config: &TrialConfig,
) -> TrialState {
    if !can_spawn_in_level(level) {
        if let Some(s) = spawner_mut(level, pos) {
            s.reset_statistics();
        }
        return TrialState::WaitingForPlayers;
    }
    if !has_mob_to_spawn(level, pos) {
        return TrialState::Inactive;
    }
    let additional = spawner_mut(level, pos).map_or(0, |s| s.additional_players());
    try_detect_players(level, pos, state);
    if spawner_mut(level, pos).is_some_and(|s| s.ominous) {
        spawn_ominous_item_spawner(level, pos);
    }
    let Some(s) = spawner_mut(level, pos) else {
        return state;
    };
    if s.finished_spawning(config, additional) {
        if s.current_mobs.is_empty() {
            s.cooldown_ends_at = game_time + i64::from(s.target_cooldown_length);
            s.total_mobs_spawned = 0;
            s.next_mob_spawns_at = 0;
            return TrialState::WaitingForRewardEjection;
        }
    } else if s.ready_to_spawn(game_time, config, additional)
        && let Some((uuid, id)) = spawn_mob(level, pos)
    {
        let next = config.spawn_potentials.get_random(level.random()).cloned();
        if let Some(s) = spawner_mut(level, pos) {
            s.current_mobs.push((uuid, Some(id)));
            s.total_mobs_spawned += 1;
            s.next_mob_spawns_at = game_time + i64::from(config.ticks_between_spawn);
            if let Some(next) = next {
                s.next_spawn_data = Some(next);
            }
        }
        mark_updated(level, pos);
    }
    state
}

/// `TrialSpawnerState.tickAndGetNext`.
fn tick_and_get_next(level: &mut Level, pos: BlockPos, state: TrialState) -> TrialState {
    let level_data = level.game_data_arc().cloned();
    let game_time = level.game_time();
    let Some(s) = spawner_mut(level, pos) else {
        return state;
    };
    let config = s.active_config(level_data.as_deref());
    match state {
        TrialState::Inactive => {
            // `getOrCreateDisplayEntity(..., WAITING_FOR_PLAYERS)`.
            if !s.display {
                let data = next_spawn_data(level, pos);
                let has = data.is_some_and(|d| d.entity_type().is_some());
                if has {
                    // `EntityType.loadEntityRecursive` of the display entity: it takes the
                    // next entity id, and its random the next seed of the stream.
                    let _ = level.network_ids().next();
                    let _ = crate::seeds::new_entity_seed(&level.seeds);
                }
                if let Some(s) = spawner_mut(level, pos) {
                    s.display = has;
                }
            }
            if spawner_mut(level, pos).is_some_and(|s| s.display) {
                TrialState::WaitingForPlayers
            } else {
                state
            }
        }
        TrialState::WaitingForPlayers => {
            if !can_spawn_in_level(level) {
                if let Some(s) = spawner_mut(level, pos) {
                    s.reset_statistics();
                }
                state
            } else if !has_mob_to_spawn(level, pos) {
                TrialState::Inactive
            } else {
                try_detect_players(level, pos, state);
                if spawner_mut(level, pos).is_some_and(|s| s.detected_players.is_empty()) {
                    state
                } else {
                    TrialState::Active
                }
            }
        }
        TrialState::Active => tick_active(level, pos, state, game_time, &config),
        TrialState::WaitingForRewardEjection => {
            if s.ready_to_open_shutter(game_time) {
                level.play_block_sound(
                    None,
                    pos,
                    sound_id("block.trial_spawner.open_shutter"),
                    SOUND,
                    1.0,
                    1.0,
                );
                TrialState::EjectingReward
            } else {
                state
            }
        }
        TrialState::EjectingReward => {
            if !s.ready_to_eject(game_time) {
                return state;
            }
            if s.detected_players.is_empty() {
                s.ejecting_loot_table = None;
                level.play_block_sound(
                    None,
                    pos,
                    sound_id("block.trial_spawner.close_shutter"),
                    SOUND,
                    1.0,
                    1.0,
                );
                return TrialState::Cooldown;
            }
            let table = if let Some(t) = s.ejecting_loot_table.clone() {
                Some(t)
            } else {
                let total: i32 = config.loot_tables_to_eject.iter().map(|(_, w)| *w).sum();
                let picked = if total > 0 {
                    let mut roll = level.random().next_int_bounded(total);
                    config
                        .loot_tables_to_eject
                        .iter()
                        .find(|(_, w)| {
                            let hit = roll < *w;
                            roll -= w;
                            hit
                        })
                        .map(|(t, _)| t.clone())
                } else {
                    None
                };
                if let Some(s) = spawner_mut(level, pos) {
                    s.ejecting_loot_table.clone_from(&picked);
                }
                picked
            };
            if let Some(table) = table {
                eject_reward(level, pos, &table);
            }
            if let Some(s) = spawner_mut(level, pos)
                && !s.detected_players.is_empty()
            {
                s.detected_players.remove(0);
            }
            state
        }
        TrialState::Cooldown => {
            try_detect_players(level, pos, state);
            let Some(s) = spawner_mut(level, pos) else {
                return state;
            };
            if !s.detected_players.is_empty() {
                s.total_mobs_spawned = 0;
                s.next_mob_spawns_at = 0;
                TrialState::Active
            } else if game_time >= s.cooldown_ends_at {
                remove_ominous(level, pos);
                if let Some(s) = spawner_mut(level, pos) {
                    s.reset();
                }
                TrialState::WaitingForPlayers
            } else {
                state
            }
        }
    }
}

/// `TrialSpawnerBlock`'s server ticker (`TrialSpawner.tickServer`).
pub fn tick(level: &mut Level, pos: BlockPos, block: BlockState) {
    let level_data = level.game_data_arc().cloned();
    let ominous = block.get(OMINOUS) == Some(true);
    let game_time = level.game_time();
    let Some(s) = spawner_mut(level, pos) else {
        return;
    };
    s.ominous = ominous;
    let ticks_between = i64::from(s.active_config(level_data.as_deref()).ticks_between_spawn);
    let mobs = std::mem::take(&mut s.current_mobs);
    let mut kept = Vec::with_capacity(mobs.len());
    let mut removed = false;
    for (uuid, id) in mobs {
        let id = id.or_else(|| find_mob(level, pos, uuid));
        if mob_untracked(level, pos, uuid, id) {
            removed = true;
        } else {
            kept.push((uuid, id));
        }
    }
    let Some(s) = spawner_mut(level, pos) else {
        return;
    };
    s.current_mobs = kept;
    if removed {
        s.next_mob_spawns_at = game_time + ticks_between;
    }
    let state = TrialState::of(block);
    let next = tick_and_get_next(level, pos, state);
    if next != state {
        set_state(level, pos, next);
    }
}

#[cfg(test)]
mod tests;
