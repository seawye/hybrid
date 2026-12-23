//! The cube mobs (`AbstractCubeMob`): slimes, magma cubes and sulfur cubes. They hop in a
//! direction (`CubeMobMoveControl`), hurt what they touch, and split when they die.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, Vec3};
use hybrid_data::names;
use hybrid_nbt::Compound;
use hybrid_world::entity::{Dimensions, EntityId};

use super::{Goal, State, goal, sound, state, state_mut};
use crate::entity_data::DataWriter;
use crate::item::{EquipmentSlot, ItemStack};
use crate::mob::common::CommonGoal;
use crate::mob::fam::{Hurt, SpawnContext};
use crate::mob::goals::{self, flag};
use crate::mob::nav::{self, MoveKind, NavKind, Operation};
use crate::mob::{Kind, MobData, Tick, kinds};
use crate::state::Level;
mod touch;
pub use touch::player_touch;

mod interact;
mod paper;
mod sulfur;
pub use hybrid_gamedata::archetypes::{ArchetypeItems, Archetypes};
pub use interact::*;
pub use paper::*;
pub use sulfur::*;

pub use crate::state::mob::fam::undead::cubes::{CubeState, Traits};

impl Default for Traits {
    fn default() -> Self {
        Traits {
            floats: false,
            explosion: None,
            contact: Vec::new(),
            knockback: (0.33, 0.06),
            sounds: None,
            bounciness: 0.0,
        }
    }
}

impl Default for CubeState {
    fn default() -> Self {
        CubeState {
            size: 1,
            size_initialized: false,
            was_on_ground: false,
            move_yaw: 0.0,
            aggressive: false,
            jump_delay: 0,
            from_bucket: false,
            pickup_timer: 0,
            fuse: -1,
            max_fuse: -1,
            push_sound_cooldown: 0,
            invulnerable: false,
            last_body: ItemStack::EMPTY,
            traits: Traits::default(),
            was_baby: false,
        }
    }
}

fn cs_mut(m: &mut MobData) -> &mut CubeState {
    let s = state_mut(m);
    if !matches!(s, State::Cube(_)) {
        *s = State::Cube(CubeState::default());
    }
    match s {
        State::Cube(c) => c,
        _ => unreachable!("the cube state was just set"),
    }
}

fn cs(m: &MobData) -> Option<&CubeState> {
    match state(m) {
        State::Cube(c) => Some(c),
        _ => None,
    }
}

/// `getSize` of the cube mobs (`AbstractCubeMob`); `None` for other kinds.
pub fn cube_size(m: &MobData) -> Option<i32> {
    matches!(m.kind, Kind::Slime | Kind::MagmaCube | Kind::SulfurCube).then(|| size(m))
}

/// `getSize`.
pub fn size(m: &MobData) -> i32 {
    cs(m).map_or(1, |c| c.size)
}

fn is_tiny(m: &MobData) -> bool {
    size(m) <= 1
}

/// `setSize(size, updateHealth)`: health, speed, damage, armour and experience follow the
/// size.
pub fn set_size(m: &mut MobData, size: i32, update_health: bool) {
    let size = size.clamp(1, 127);
    let cube = cs_mut(m);
    cube.size = size;
    cube.size_initialized = true;
    let sulfur = m.kind == Kind::SulfurCube;
    m.attrs.max_health = if sulfur {
        f64::from(4 * size)
    } else {
        f64::from(size * size)
    };
    {
        m.attrs.movement_speed = f64::from(0.2_f32 + 0.1_f32 * size as f32);
    }
    match m.kind {
        Kind::Slime => m.attrs.attack_damage = f64::from(size),
        Kind::MagmaCube => {
            m.attrs.attack_damage = f64::from(size);
            m.attrs.armor = f64::from(size * 3);
        }
        _ => {}
    }
    if update_health {
        m.health = m.max_health();
        if sulfur && size == 1 && !m.baby {
            m.baby = true;
            m.age = crate::mob::age_lock::baby_start_age(m.kind);
        }
    }
}

/// `getSoundVolume`: 0.4 per size.
pub fn sound_volume(m: &MobData) -> f32 {
    0.4 * size(m) as f32
}

// --- Properties -------------------------------------------------------------------------

pub fn ambient_sound(_m: &MobData) -> Option<&'static str> {
    None
}

pub fn hurt_sound(_data: Option<&hybrid_gamedata::GameData>, m: &MobData) -> &'static str {
    match (m.kind, is_tiny(m)) {
        (Kind::Slime, true) => names::sound_event::ENTITY_SLIME_HURT_SMALL,
        (Kind::Slime, false) => names::sound_event::ENTITY_SLIME_HURT,
        (Kind::MagmaCube, true) => names::sound_event::ENTITY_MAGMA_CUBE_HURT_SMALL,
        (Kind::MagmaCube, false) => names::sound_event::ENTITY_MAGMA_CUBE_HURT,
        (_, true) => names::sound_event::ENTITY_SMALL_SULFUR_CUBE_HURT,
        (_, false) => names::sound_event::ENTITY_SULFUR_CUBE_HURT,
    }
}

pub fn death_sound(_data: Option<&hybrid_gamedata::GameData>, m: &MobData) -> &'static str {
    match (m.kind, is_tiny(m)) {
        (Kind::Slime, true) => names::sound_event::ENTITY_SLIME_DEATH_SMALL,
        (Kind::Slime, false) => names::sound_event::ENTITY_SLIME_DEATH,
        (Kind::MagmaCube, true) => names::sound_event::ENTITY_MAGMA_CUBE_DEATH_SMALL,
        (Kind::MagmaCube, false) => names::sound_event::ENTITY_MAGMA_CUBE_DEATH,
        (_, true) => names::sound_event::ENTITY_SMALL_SULFUR_CUBE_DEATH,
        (_, false) => names::sound_event::ENTITY_SULFUR_CUBE_DEATH,
    }
}

fn squish_sound(m: &MobData) -> &'static str {
    match (m.kind, is_tiny(m)) {
        (Kind::Slime, true) => names::sound_event::ENTITY_SLIME_SQUISH_SMALL,
        (Kind::Slime, false) => names::sound_event::ENTITY_SLIME_SQUISH,
        (Kind::MagmaCube, true) => names::sound_event::ENTITY_MAGMA_CUBE_SQUISH_SMALL,
        (Kind::MagmaCube, false) => names::sound_event::ENTITY_MAGMA_CUBE_SQUISH,
        (_, true) => names::sound_event::ENTITY_SMALL_SULFUR_CUBE_SQUISH,
        (_, false) if has_body_item(m) => names::sound_event::ENTITY_SULFUR_CUBE_BOUNCE,
        (_, false) => names::sound_event::ENTITY_SULFUR_CUBE_SQUISH,
    }
}

fn jump_sound(m: &MobData) -> &'static str {
    match (m.kind, is_tiny(m)) {
        (Kind::Slime, true) => names::sound_event::ENTITY_SLIME_JUMP_SMALL,
        (Kind::Slime, false) => names::sound_event::ENTITY_SLIME_JUMP,
        (Kind::MagmaCube, _) => names::sound_event::ENTITY_MAGMA_CUBE_JUMP,
        (_, true) => names::sound_event::ENTITY_SMALL_SULFUR_CUBE_JUMP,
        (_, false) => names::sound_event::ENTITY_SULFUR_CUBE_JUMP,
    }
}

/// The experience: the size for slimes and magma cubes (`xpReward`), 1–2 for adult sulfur
/// cubes.
pub fn experience_reward(m: &mut MobData) -> i32 {
    if m.kind == Kind::SulfurCube {
        return if m.baby {
            0
        } else {
            1 + m.random.next_int_bounded(2)
        };
    }
    let reward = cs(m).filter(|c| c.size_initialized).map_or(0, |c| c.size);
    super::zombies::equipment_experience(m, reward)
}

/// `getDefaultDimensions`: the type's size times the cube size (babies at half).
pub fn dimensions(m: &MobData) -> Option<Dimensions> {
    let d = Dimensions::of(m.kind.type_id());
    let scale = size(m) as f32 * if m.baby { 0.5 } else { 1.0 };
    Some(Dimensions {
        width: d.width * scale,
        height: d.height * scale,
    })
}

// --- Setup ------------------------------------------------------------------------------

/// `CubeMobMoveControl`'s constructor: its direction is `180 * yRot / PI` of the yaw the
/// `LivingEntity` constructor rolled (radians taken as degrees).
pub fn construct_move_yaw(m: &mut MobData, y_rot: f32) {
    if cs(m).is_some() {
        cs_mut(m).move_yaw = 180.0 * y_rot / std::f32::consts::PI;
    }
}

pub fn init(m: &mut MobData) {
    cs_mut(m);
    m.nav.kind = NavKind::Ground;
    m.move_ctl.kind = MoveKind::Custom;
    // The constructor keeps size 1 from the synced data's default but does not call `setSize`:
    // health and speed stay the type's default attributes until `finalizeSpawn` or loading.
    if m.kind == Kind::SulfurCube {
        // A fresh sulfur cube is not a baby until it spawns as one.
        m.baby = false;
        m.age = 0;
        m.look.kind = nav::LookKind::Custom;
    }
}

fn iron_golem(t: &Tick<'_, '_>, id: EntityId) -> bool {
    crate::mob::common::iron_golem(t, id)
}

/// The player target of slimes and magma cubes: within 4 blocks of height.
fn level_player(t: &Tick<'_, '_>, id: EntityId) -> bool {
    t.ents.player(id).is_some()
        && t.ents
            .store
            .get(id)
            .is_some_and(|e| (e.pos().y - t.pos().y).abs() <= 4.0)
}

pub fn register_goals(m: &mut MobData) {
    let g = &mut m.goals;
    let tg = &mut m.targets;
    g.add(1, goal(Goal::CubeFloat));
    g.add(
        4,
        goal(Goal::CubeRandomDirection {
            chosen: 0.0,
            next: 0,
        }),
    );
    g.add(5, goal(Goal::CubeKeepOnJumping));
    m.nav.can_float = true;
    if m.kind == Kind::SulfurCube {
        g.add(
            2,
            goal(Goal::SulfurTempt {
                player: None,
                calm_down: 0,
            }),
        );
        g.add(3, goal(Goal::SulfurCubeSearchForItems { item: None }));
    } else {
        g.add(2, goal(Goal::CubeAttack { grow_tired: 0 }));
        tg.add(
            1,
            goals::Goal::Common(CommonGoal::nearest(10, true, level_player)),
        );
        tg.add(
            3,
            goals::Goal::Common(
                CommonGoal::nearest(10, true, iron_golem)
                    .of_kinds(&crate::mob::common::IRON_GOLEMS),
            ),
        );
    }
}

/// `AbstractCubeMob.finalizeSpawn`: the babies of sulfur cube groups, then the spawn size.
pub fn finalize_spawn(
    _data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    ctx: &mut SpawnContext<'_>,
    random: &mut crate::mob::fam::SpawnRandom,
) {
    if m.kind == Kind::SulfurCube {
        // `AgeableMob.finalizeSpawn` (5 % babies after the first of a group).
        if ctx.group_index > 0 && random.next_float() <= 0.05 {
            m.age = crate::mob::age_lock::baby_start_age(m.kind);
            m.baby = true;
        }
        let size = if m.baby { 1 } else { 2 };
        set_size(m, size, true);
        return;
    }
    // `setSpawnSize`: 1, 2 or 4, larger on harder difficulties.
    let mut scale = random.next_int_bounded(3);
    if scale < 2 && random.next_float() < 0.5 * ctx.special_multiplier {
        scale += 1;
    }
    set_size(m, 1 << scale, true);
}

// --- Tick -------------------------------------------------------------------------------

pub fn before_tick(t: &mut Tick<'_, '_>) {
    if t.mob_ref().kind == Kind::SulfurCube {
        sulfur_tick(t);
        if t.mob_ref().removed {
            return;
        }
    }
    // The split happens when the dead cube is removed (`remove`), the tick its death time
    // reaches 20.
    let m = t.mob_ref();
    if m.is_dead_or_dying() && m.death_time == 19 && size(m) > 1 {
        split(t);
    }
}

/// `AbstractCubeMob.tick` after `LivingEntity.tick`: landing squishes.
pub fn after_tick(t: &mut Tick<'_, '_>) {
    let on_ground = t.on_ground();
    let was = cs(t.mob_ref()).is_some_and(|c| c.was_on_ground);
    if on_ground && !was {
        // The landing particles roll their positions on the server too.
        let width = t.core().dims().width * 2.0;
        let mut i = 0.0_f32;
        while i < width * 16.0 {
            let r = &mut t.mob().random;
            let _ = (r.next_float(), r.next_float());
            i += 1.0;
        }
        let volume = sound_volume(t.mob_ref());
        let r = &mut t.mob().random;
        let pitch = ((r.next_float() - r.next_float()) * 0.2 + 1.0) / 0.8;
        let s = squish_sound(t.mob_ref());
        sound(t, s, volume, pitch);
    }
    cs_mut(t.mob()).was_on_ground = on_ground;
}

pub fn ai_step(t: &mut Tick<'_, '_>) {
    let kind = t.mob_ref().kind;
    if kind == Kind::SulfurCube {
        let m = t.mob();
        let baby = m.baby;
        let was_baby = std::mem::replace(&mut cs_mut(m).was_baby, baby);
        // `ageBoundaryReached`: a cube that grew up is of size 2; an adult of size 1 from
        // saved data or a command stays so.
        if was_baby && !baby && m.is_alive() {
            set_size(m, 2, true);
            let dims = kinds::mob_dimensions(t.mob_ref());
            t.core_mut().set_dims(dims);
            t.core_mut().mark_data_dirty();
        }
    }
}

/// `isDealsDamage` of a living cube.
fn deals_damage(m: &MobData) -> bool {
    let can_deal = if m.kind == Kind::MagmaCube {
        !m.no_ai
    } else {
        !is_tiny(m) && !m.no_ai
    };
    can_deal && m.is_alive()
}

/// `AbstractCubeMob.push(IronGolem)` runs during the golem's push, before the cube moves.
pub(crate) fn pushed_by_golem(t: &mut Tick<'_, '_>, cube: EntityId) {
    if t.ents
        .mob(cube)
        .is_some_and(|m| matches!(m.kind, Kind::Slime | Kind::MagmaCube) && deals_damage(m))
    {
        let golem = t.id;
        let mut attacker = Tick {
            level: t.level,
            ents: t.ents,
            env: t.env,
            cx: t.cx,
            id: cube,
        };
        deal_damage(&mut attacker, golem);
    }
}

/// `dealDamage`: within melee range and in sight.
fn deal_damage(t: &mut Tick<'_, '_>, target: EntityId) {
    let Some(o) = t.other(target) else {
        return;
    };
    let reach = f64::from(2.04_f32).sqrt() - f64::from(0.6_f32);
    if !t.aabb().inflate(reach, 0.0, reach).intersects(&o.aabb) {
        return;
    }
    if !crate::mob::living::direct_sight(t, target) {
        return;
    }
    if let Some(p) = t.ents.player(target)
        && p.unseen_or_creative()
    {
        return;
    }
    let mut damage = t.mob_ref().attrs.attack_damage as f32;
    if t.mob_ref().kind == Kind::MagmaCube {
        damage += 2.0;
    }
    let source = crate::mob::combat::entity_source(t.ents, t.env.types.mob_attack, t.id, t.id);
    if crate::mob::combat::hurt(t.level, t.ents, t.env, t.cx, target, source, damage) && t.exists()
    {
        let r = &mut t.mob().random;
        let pitch = (r.next_float() - r.next_float()) * 0.2 + 1.0;
        sound(t, names::sound_event::ENTITY_SLIME_ATTACK, 1.0, pitch);
        crate::mob::attack::post_attack_effects(t.level, t.ents, t.env, t.cx, target, &source);
    }
}

/// The split when a large cube dies: 2–4 cubes of half the size (sulfur cubes: 2 babies).
fn split(t: &mut Tick<'_, '_>) {
    let m = t.mob_ref();
    let size = size(m);
    let kind = m.kind;
    let width = t.core().dims().width;
    let offset = width / 2.0;
    let half = size / 2;
    let count = if kind == Kind::SulfurCube {
        if cs(m).is_some_and(|c| c.fuse >= 0) {
            0
        } else {
            2
        }
    } else {
        2 + t.mob().random.next_int_bounded(3)
    };
    // Bukkit's `SlimeSplitEvent`: cancelled, no cubes.
    let count = if count > 0 {
        match crate::gameplay_actions::fire(
            t.ents,
            crate::gameplay_actions::action::SLIME_SPLIT,
            t.id,
            |a| a.value(i64::from(count)),
        ) {
            Some(f) if f.cancelled => return,
            Some(f) => i32::try_from(f.value).unwrap_or(count),
            None => count,
        }
    } else {
        count
    };
    if count > 0
        && !t.ents.transforming(
            t.id,
            kind.type_id(),
            0,
            crate::hooks::codes::transform_reason::SPLIT,
        )
    {
        return;
    }
    let pos = t.pos();
    let parent = t.core().uuid();
    for i in 0..count {
        let xd = ((i % 2) as f32 - 0.5) * offset;
        let zd = ((i / 2) as f32 - 0.5) * offset;
        let seed = crate::seeds::new_entity_seed(&t.level.seeds);
        let old = t.mob_ref();
        let mut new = MobData::new(kind, seed);
        for e in old.effects.iter() {
            crate::effect::living::add_to_mob(t.level.game_data(), &mut new, e.clone());
        }
        new.left_handed = old.left_handed;
        new.no_ai = old.no_ai;
        new.persistent = old.persistent;
        new.silent = old.silent;
        new.custom_name.clone_from(&old.custom_name);
        if kind == Kind::SulfurCube {
            new.baby = true;
            new.age = crate::mob::age_lock::baby_start_age(new.kind);
        }
        set_size(&mut new, half, true);
        // The head keeps the constructor's yaw; a size change (`onSyncedDataUpdated(ID_SIZE)`)
        // turns the body to it, then `snapTo` sets only the yaw.
        let head = crate::mob::constructor_y_rot(seed);
        new.y_body_rot = if half == 1 { 0.0 } else { head };
        let y_rot = t.mob().random.next_float() * 360.0;
        let at = Vec3::new(pos.x + f64::from(xd), pos.y + 0.5, pos.z + f64::from(zd));
        let uuid = crate::seeds::new_uuid(&t.level.seeds);
        let id = crate::mob::spawn(
            t.ents,
            t.level.network_ids(),
            uuid,
            at,
            hybrid_world::entity::Rotation {
                y_rot,
                x_rot: 0.0,
                y_head_rot: head,
            },
            new,
        );
        t.spawned(id, crate::hooks::codes::spawn_reason::TRIGGERED, parent);
    }
}

pub fn custom_server_ai_step(t: &mut Tick<'_, '_>) {
    if t.mob_ref().kind == Kind::SulfurCube {
        let c = cs_mut(t.mob());
        if c.pickup_timer > 0 {
            c.pickup_timer -= 1;
        }
        if c.push_sound_cooldown > 0 {
            c.push_sound_cooldown -= 1;
        }
    }
}

/// `setSpeed`: the speed and the forward input.
fn set_speed(m: &mut MobData, speed: f32) {
    m.speed = speed;
    m.zza = speed;
}

/// `CubeMobMoveControl.tick` (sulfur cubes holding a block do not hop).
pub fn move_control(t: &mut Tick<'_, '_>) -> bool {
    if t.mob_ref().kind == Kind::SulfurCube && has_body_item(t.mob_ref()) {
        return true;
    }
    let yaw = cs(t.mob_ref()).map_or(0.0, |c| c.move_yaw);
    let mut rot = t.core().rot();
    rot.y_rot = nav::rotlerp(rot.y_rot, yaw, 90.0);
    rot.y_head_rot = rot.y_rot;
    t.core_mut().set_rot(rot);
    t.mob().y_body_rot = rot.y_rot;
    let ctl = t.mob_ref().move_ctl;
    if ctl.operation != Operation::MoveTo {
        t.mob().zza = 0.0;
        return true;
    }
    t.mob().move_ctl.operation = Operation::Wait;
    let speed = (ctl.speed_modifier * t.mob_ref().attrs.movement_speed) as f32;
    if !t.on_ground() {
        set_speed(t.mob(), speed);
        return true;
    }
    set_speed(t.mob(), speed);
    let delay = cs(t.mob_ref()).map_or(0, |c| c.jump_delay);
    cs_mut(t.mob()).jump_delay = delay - 1;
    if delay <= 0 {
        let mut next = t.mob().random.next_int_bounded(20) + 10;
        if t.mob_ref().kind == Kind::MagmaCube {
            next *= 4;
        }
        if cs(t.mob_ref()).is_some_and(|c| c.aggressive) {
            next /= 3;
        }
        cs_mut(t.mob()).jump_delay = next;
        t.mob().jump = true;
        if size(t.mob_ref()) > 0 {
            let volume = sound_volume(t.mob_ref());
            let tiny = is_tiny(t.mob_ref());
            let r = &mut t.mob().random;
            let pitch =
                ((r.next_float() - r.next_float()) * 0.2 + 1.0) * if tiny { 1.4 } else { 0.8 };
            let s = jump_sound(t.mob_ref());
            sound(t, s, volume, pitch);
        }
    } else {
        let m = t.mob();
        m.xxa = 0.0;
        m.zza = 0.0;
        set_speed(m, 0.0);
    }
    true
}

pub fn travel(_t: &mut Tick<'_, '_>, _input: Vec3) -> bool {
    false
}

/// `MagmaCube.jumpInLiquid` in lava only: a jump by the size.
pub fn jump_in_liquid(t: &mut Tick<'_, '_>) -> bool {
    if t.mob_ref().kind != Kind::MagmaCube {
        return false;
    }
    // 26.4: the fluids to jump in are lava alone.
    let threshold = if t.on_ground() {
        crate::mob::living::fluids::fluid_jump_threshold(t)
    } else {
        0.0
    };
    let fluids = t.mob_ref().fluids;
    if !(fluids.lava_height > threshold && fluids.water_height <= threshold) {
        return false;
    }
    let y = 0.22_f32 + size(t.mob_ref()) as f32 * 0.05;
    let v = t.velocity();
    t.set_velocity(Vec3::new(v.x, f64::from(y), v.z));
    true
}

/// `setDirection(yRot, aggressive)`.
fn set_direction(m: &mut MobData, yaw: f32, aggressive: bool) {
    let c = cs_mut(m);
    c.move_yaw = yaw;
    c.aggressive = aggressive;
}

/// `setWantedMovement(speed)`.
fn set_wanted_movement(m: &mut MobData, speed: f64) {
    m.move_ctl.speed_modifier = speed;
    m.move_ctl.operation = Operation::MoveTo;
}

// --- Combat ---------------------------------------------------------------------------------

pub fn do_hurt_target(_t: &mut Tick<'_, '_>, _target: EntityId) -> Option<bool> {
    None
}

pub fn hurt_filter(_h: &mut Hurt<'_, '_>, amount: f32) -> Option<f32> {
    Some(amount)
}

pub fn after_hurt(_h: &mut Hurt<'_, '_>, _amount: f32) {}

pub fn on_die(_h: &mut Hurt<'_, '_>) {}

// --- Sulfur cubes -------------------------------------------------------------------------

pub fn has_body_item(m: &MobData) -> bool {
    !m.equipment.get(EquipmentSlot::Body).is_empty()
}

/// `SulfurCube.loadFromBucketTag` after the default data: `setAge`, `setAgeLocked`, then
/// `setFromBucket(true)`.
pub fn load_from_bucket(m: &mut MobData, age: i32, age_locked: bool) {
    m.age = age;
    m.baby = age < 0;
    m.age_locked = age_locked;
    cs_mut(m).from_bucket = true;
}

/// `requiresCustomPersistence`: a block inside or from a bucket.
pub fn sulfur_persistent(m: &MobData) -> bool {
    has_body_item(m) || cs(m).is_some_and(|c| c.from_bucket)
}

fn in_tag(
    data: Option<&hybrid_gamedata::GameData>,
    item: u16,
    tag: hybrid_data::tags::ItemTag,
) -> bool {
    data.is_some_and(|d| d.tags.item(item, tag))
}

/// `#sulfur_cube_food` (what babies eat).
pub fn sulfur_is_food(data: Option<&hybrid_gamedata::GameData>, item: u16) -> bool {
    in_tag(data, item, hybrid_data::tags::item::SULFUR_CUBE_FOOD)
}

/// `isSwallowableItem`.
pub(crate) fn swallowable(data: Option<&hybrid_gamedata::GameData>, s: &ItemStack) -> bool {
    !s.is_empty()
        && in_tag(
            data,
            s.item,
            hybrid_data::tags::item::SULFUR_CUBE_SWALLOWABLE,
        )
}

/// `getEntityBounciness` of a sulfur cube (its archetypes' `bounciness`).
pub fn bounciness(m: &MobData) -> f64 {
    cs(m).map_or(0.0, |c| c.traits.bounciness)
}

/// `maxUpStep`: a cube holding a block does not step up.
pub fn steps_up(m: &MobData) -> bool {
    m.kind != Kind::SulfurCube || !has_body_item(m)
}

/// `getFluidJumpThreshold` of sulfur cubes: a fifth of their height.
pub fn fluid_jump_threshold(m: &MobData, height: f32) -> Option<f64> {
    (m.kind == Kind::SulfurCube).then(|| f64::from(height) * 0.2)
}

/// `SulfurCube.travelInFluid` after `super.travelInFluid`: a buoyant cube holding a block
/// bobs up.
pub fn buoyancy(t: &mut Tick<'_, '_>) {
    let m = t.mob_ref();
    if m.kind != Kind::SulfurCube || !has_body_item(m) || !cs(m).is_some_and(|c| c.traits.floats) {
        return;
    }
    let vibe = 0.2_f32 * hybrid_base::math::sin(f64::from(m.tick_count as f32 * 0.4));
    let height = if m.fluids.in_water() {
        m.fluids.water_height
    } else {
        m.fluids.lava_height
    };
    let threshold = f64::from(t.core().dims().height) * 0.2;
    let immersion = height - threshold + f64::from(vibe);
    if immersion > 0.0 {
        let v = t.velocity();
        t.set_velocity(Vec3::new(
            v.x,
            v.y + immersion.min(1.0) * f64::from(0.04_f32),
            v.z,
        ));
    }
}

/// `SulfurCubeLookControl.tick`: a cube holding a block snaps its yaw to a multiple of 90°.
pub fn look_control(t: &mut Tick<'_, '_>) -> bool {
    if !has_body_item(t.mob_ref()) {
        return false;
    }
    let mut rot = t.core().rot();
    // `Mth.wrapDegrees90`.
    let mut close = rot.y_rot % 90.0;
    if close >= 45.0 {
        close -= 90.0;
    }
    if close < -45.0 {
        close += 90.0;
    }
    rot.y_rot -= close;
    rot.y_head_rot = rot.y_rot;
    t.core_mut().set_rot(rot);
    true
}

pub fn encode_data(w: &mut DataWriter<'_>, m: &MobData) {
    let c = cs(m).cloned().unwrap_or_default();
    w.boolean(16, m.baby, false);
    w.boolean(17, m.age_locked, false);
    w.int(18, c.size, 1);
    if m.kind == Kind::SulfurCube {
        w.int(19, c.max_fuse, -1);
        w.boolean(20, c.from_bucket, false);
    }
}

pub fn save(_data: Option<&hybrid_gamedata::GameData>, m: &MobData, out: &mut Compound) {
    let c = cs(m).cloned().unwrap_or_default();
    out.insert("Size", c.size - 1);
    out.insert("wasOnGround", c.was_on_ground);
    if m.kind == Kind::SulfurCube {
        out.insert("Age", m.age);
        out.insert("ForcedAge", m.forced_age);
        out.insert("AgeLocked", m.age_locked);
        out.insert("pickup_timer", c.pickup_timer);
        out.insert("from_bucket", c.from_bucket);
        out.insert("fuse", c.fuse);
        if c.invulnerable {
            out.insert("Invulnerable", true);
        }
    }
}

pub fn load(m: &mut MobData, tag: &Compound) {
    let int = |k: &str| crate::mob::entity_nbt::get_int(tag, k);
    let health = m.health;
    set_size(m, int("Size").unwrap_or(0) + 1, false);
    m.health = health.min(m.max_health());
    cs_mut(m).was_on_ground = tag.get_bool_or("wasOnGround", false);
    if m.kind == Kind::SulfurCube {
        m.age = int("Age").unwrap_or(0);
        m.baby = m.age < 0;
        m.forced_age = int("ForcedAge").unwrap_or(0);
        m.age_locked = tag.get_bool_or("AgeLocked", false);
        let c = cs_mut(m);
        c.pickup_timer = int("pickup_timer").unwrap_or(0);
        c.from_bucket = tag.get_bool_or("from_bucket", false);
        c.fuse = int("fuse").unwrap_or(-1);
        c.max_fuse = c.fuse;
        c.invulnerable = tag.get_bool_or("Invulnerable", false);
    }
}

// --- Goals --------------------------------------------------------------------------------

pub fn goal_flags(g: &Goal) -> u8 {
    match g {
        Goal::CubeFloat | Goal::CubeKeepOnJumping => flag::JUMP | flag::MOVE,
        Goal::CubeAttack { .. }
        | Goal::CubeRandomDirection { .. }
        | Goal::SulfurTempt { .. }
        | Goal::SulfurCubeSearchForItems { .. } => flag::LOOK,
        _ => 0,
    }
}

pub fn goal_every_tick(g: &Goal) -> bool {
    matches!(g, Goal::CubeFloat | Goal::CubeAttack { .. })
}

/// `TemptGoal.canUse` of sulfur cubes (tempt range 8).
fn tempting_player(t: &mut Tick<'_, '_>) -> Option<EntityId> {
    let range = 8.0;
    let baby = t.mob_ref().baby;
    let p = t.pos();
    let at = Vec3::new(p.x, t.eye_y(), p.z);
    let area = Aabb::new(
        p.x - range,
        p.y - range,
        p.z - range,
        p.x + range,
        p.y + range,
        p.z + range,
    );
    let mut found = std::mem::take(&mut t.cx.ids);
    found.clear();
    t.ents.store.for_each_in(&area, true, |id| found.push(id));
    let mut best: Option<(EntityId, f64)> = None;
    for &id in &found {
        let Some(pd) = t.ents.player(id) else {
            continue;
        };
        if pd.survival.is_dead_or_dying() || pd.unseen() {
            continue;
        }
        let holds = [EquipmentSlot::MainHand, EquipmentSlot::OffHand]
            .iter()
            .any(|&s| {
                let stack = pd.inventory.equipment(s);
                if baby {
                    !stack.is_empty() && sulfur_is_food(t.level.game_data(), stack.item)
                } else {
                    swallowable(t.level.game_data(), stack)
                }
            });
        let Some(e) = t.ents.store.get(id) else {
            continue;
        };
        let d = e.pos().distance_to_sqr(at);
        if holds && d <= range * range && best.is_none_or(|(_, b)| d < b) {
            best = Some((id, d));
        }
    }
    t.cx.ids = found;
    best.map(|(id, _)| id)
}

/// Paper's `canWander`: whether the cube wanders and jumps on its own (true without a
/// plugin's change).
fn wanders(t: &Tick<'_, '_>) -> bool {
    t.ents.paper(t.id).is_none_or(|p| p.more.cube_wander)
}

/// Paper's slime pathfinder events (`SLIME_PATHFIND`): whether plugins let the cube do
/// `action` (towards `other`).
fn cube_allowed(t: &Tick<'_, '_>, action: u32, other: Option<EntityId>) -> bool {
    let ents: &crate::state::Entities = t.ents;
    crate::gameplay_actions::allowed_split(t.level, ents, action, t.id, |a| a.other_of(ents, other))
}

pub fn goal_can_use(t: &mut Tick<'_, '_>, g: &mut Goal) -> bool {
    use crate::gameplay_actions::action;
    match g {
        Goal::CubeFloat => {
            let f = t.mob_ref().fluids;
            (f.in_water() || f.in_lava()) && cube_allowed(t, action::SLIME_SWIM, None)
        }
        Goal::CubeAttack { .. } => t.target().is_some_and(|id| {
            goals::can_attack(t, id) && cube_allowed(t, action::SLIME_TARGET, Some(id))
        }),
        Goal::CubeRandomDirection { .. } => {
            let wanders = wanders(t);
            let m = t.mob_ref();
            wanders
                && t.target().is_none()
                && (t.on_ground()
                    || m.fluids.in_water()
                    || m.fluids.in_lava()
                    || m.effects.has(hybrid_item::effect::MobEffect::LEVITATION))
        }
        Goal::CubeKeepOnJumping => {
            wanders(t)
                && t.ents.vehicle_of(t.id).is_none()
                && cube_allowed(t, action::SLIME_WANDER, None)
        }
        Goal::SulfurTempt { player, calm_down } => {
            if *calm_down > 0 {
                *calm_down -= 1;
                return false;
            }
            *player = tempting_player(t);
            player.is_some()
        }
        Goal::SulfurCubeSearchForItems { item } => {
            let m = t.mob_ref();
            if m.baby || cs(m).is_some_and(|c| c.pickup_timer > 0) {
                return false;
            }
            let area = t.aabb().inflate(8.0, 8.0, 8.0);
            let p = t.pos();
            let mut found = std::mem::take(&mut t.cx.ids);
            found.clear();
            t.ents.store.for_each_in(&area, false, |id| found.push(id));
            let mut best: Option<(EntityId, f64)> = None;
            for &id in &found {
                let (Some(d), Some(e)) = (t.ents.item(id), t.ents.store.get(id)) else {
                    continue;
                };
                if d.pickup_delay > 0 || !swallowable(t.level.game_data(), &d.stack) {
                    continue;
                }
                let dist = e.pos().distance_to_sqr(p);
                if best.is_none_or(|(_, b)| dist < b) {
                    best = Some((id, dist));
                }
            }
            t.cx.ids = found;
            *item = best.map(|(id, _)| id);
            item.is_some()
        }
        _ => false,
    }
}

pub fn goal_can_continue(t: &mut Tick<'_, '_>, g: &mut Goal) -> bool {
    match g {
        Goal::CubeAttack { grow_tired } => {
            let ok = t.target().is_some_and(|id| {
                goals::can_attack(t, id)
                    && cube_allowed(t, crate::gameplay_actions::action::SLIME_TARGET, Some(id))
            });
            if !ok {
                return false;
            }
            *grow_tired -= 1;
            *grow_tired > 0
        }
        Goal::SulfurTempt { player, .. } => {
            *player = tempting_player(t);
            player.is_some()
        }
        _ => goal_can_use(t, g),
    }
}

pub fn goal_start(_t: &mut Tick<'_, '_>, g: &mut Goal) {
    if let Goal::CubeAttack { grow_tired } = g {
        *grow_tired = goals::reduced(300);
    }
}

pub fn goal_stop(t: &mut Tick<'_, '_>, g: &mut Goal) {
    if let Goal::SulfurTempt { player, calm_down } = g {
        *player = None;
        set_wanted_movement(t.mob(), 0.0);
        *calm_down = goals::reduced(100);
    }
}

/// `Mob.lookAt(entity, 10, 10)` towards a point.
fn look_at(t: &mut Tick<'_, '_>, id: EntityId) {
    if let Some(o) = t.other(id) {
        kinds::look_at_entity(t, o, 10.0, 10.0);
    } else if let Some(e) = t.ents.store.get(id) {
        let o = crate::mob::Other {
            pos: e.pos(),
            eye_y: e.pos().y + f64::from(e.dims().height) / 2.0,
            aabb: e.aabb(),
            height: e.dims().height,
            is_player: false,
        };
        kinds::look_at_entity(t, o, 10.0, 10.0);
    }
}

pub fn goal_tick(t: &mut Tick<'_, '_>, g: &mut Goal) {
    match g {
        Goal::CubeFloat => {
            if t.mob().random.next_float() < 0.8 {
                t.mob().jump = true;
            }
            set_wanted_movement(t.mob(), 1.2);
        }
        Goal::CubeAttack { .. } => {
            if let Some(target) = t.target() {
                look_at(t, target);
            }
            let yaw = t.core().rot().y_rot;
            let deal = {
                let m = t.mob_ref();
                if m.kind == Kind::MagmaCube {
                    !m.no_ai
                } else {
                    !is_tiny(m) && !m.no_ai
                }
            };
            set_direction(t.mob(), yaw, deal);
        }
        Goal::CubeRandomDirection { chosen, next } => {
            *next -= 1;
            if *next <= 0 {
                let r = &mut t.mob().random;
                *next = goals::reduced(40 + r.next_int_bounded(60));
                *chosen = r.next_int_bounded(360) as f32;
                // Paper's `SlimeChangeDirectionEvent`: a cancelled one leaves the cube's
                // direction for this tick (the new one applies from the next).
                let ents: &crate::state::Entities = t.ents;
                let degrees = f64::from(*chosen);
                if let Some(f) = crate::gameplay_actions::fire_split(
                    t.level,
                    ents,
                    crate::gameplay_actions::action::SLIME_CHANGE_DIRECTION,
                    t.id,
                    |a| a.amount(degrees),
                ) {
                    if f.cancelled {
                        return;
                    }
                    *chosen = f.amount as f32;
                }
            }
            let yaw = *chosen;
            set_direction(t.mob(), yaw, false);
        }
        Goal::CubeKeepOnJumping => set_wanted_movement(t.mob(), 1.0),
        Goal::SulfurTempt { player, .. } => {
            let Some(p) = *player else {
                return;
            };
            let Some(o) = t.other(p) else {
                return;
            };
            if t.pos().distance_to_sqr(o.pos) < 1.0 {
                set_wanted_movement(t.mob(), 0.0);
            } else {
                look_at(t, p);
                let yaw = t.core().rot().y_rot;
                set_direction(t.mob(), yaw, true);
            }
        }
        Goal::SulfurCubeSearchForItems { item: Some(id) } => {
            let id = *id;
            look_at(t, id);
            let yaw = t.core().rot().y_rot;
            set_direction(t.mob(), yaw, true);
        }
        _ => {}
    }
}

mod spawn;
pub use spawn::check_spawn_rules;
#[cfg(test)]
mod tests;
