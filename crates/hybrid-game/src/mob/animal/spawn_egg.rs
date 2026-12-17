//! Spawn eggs and the offspring they spawn from mobs.

use super::super::fam::classic;
use super::super::{Kind, MobData, kinds};
use super::{held, use_item};
use crate::hooks::codes::spawn_reason;
use crate::item::{self, ItemStack};
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;
use hybrid_base::{BlockPos, Vec3, random::RandomSource};
use hybrid_data::entity::EntityTypeId;
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_world::entity::{EntityId, NetworkIds, Rotation};

/// The entity type a spawn egg spawns (`SpawnEggItem.getType`): the type of the stack's
/// `entity_data` (a patched one may name any type), else the egg's own.
pub fn spawn_egg_type(stack: &ItemStack) -> Option<EntityTypeId> {
    use hybrid_protocol::components::ids;
    let name = item::item_id(stack).name();
    let base = name.strip_suffix("_spawn_egg")?;
    if let Some(wire) = stack.component(ids::ENTITY_DATA)
        && let Ok(hybrid_nbt::Tag::Compound(data)) = hybrid_protocol::components_nbt::to_nbt(
            ids::ENTITY_DATA,
            wire,
            &hybrid_protocol::item::InstalledRegistries,
        )
        && let Some(id) = data.get("id").and_then(hybrid_nbt::Tag::as_str)
    {
        return EntityTypeId::by_name(id);
    }
    EntityTypeId::by_name(base)
}

/// The mob kind a spawn egg spawns ([`spawn_egg_type`] when it is a mob).
pub fn spawn_egg_kind(stack: &ItemStack) -> Option<Kind> {
    spawn_egg_type(stack).and_then(Kind::of)
}

/// `EntityType.onlyOpCanSetNbt` (`EntityTypes.OP_ONLY_CUSTOM_DATA`): the types whose
/// `entity_data` on an item only an operator may apply.
pub fn only_op_can_set_nbt(ty: EntityTypeId) -> bool {
    use hybrid_data::entity::ids;
    ty == ids::FALLING_BLOCK || ty == ids::COMMAND_BLOCK_MINECART || ty == ids::SPAWNER_MINECART
}

/// `EntityType.create` + `snapTo(pos, yaw, 0)` + `appendDefaultStackConfig` of a spawn egg whose
/// type is no mob, as the data the new entity loads: its type, position, yaw and UUID, the
/// stack's custom name and custom data (`applyComponentsFromItemStack`), then its `entity_data`
/// merged in (`updateCustomEntityTag`: the same type only, for the op-only types only from an
/// operator; the UUID stays) and loaded into `ents`. The new entity, not yet announced.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
fn load_egg_entity(
    seeds: &crate::seeds::Seeds,
    game_data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    network_ids: &NetworkIds,
    ty: EntityTypeId,
    stack: &ItemStack,
    pos: Vec3,
    yaw: f32,
    op: bool,
) -> Option<EntityId> {
    use hybrid_nbt::{Compound, List, Tag};
    use hybrid_protocol::components::ids;
    let component = |cid: u16| {
        stack.component(cid).and_then(|wire| {
            hybrid_protocol::components_nbt::to_nbt(
                cid,
                wire,
                &hybrid_protocol::item::InstalledRegistries,
            )
            .ok()
        })
    };
    let uuid = crate::seeds::new_uuid(seeds);
    let mut nbt = Compound::new();
    nbt.insert("id", ty.name());
    nbt.insert(
        "Pos",
        List(vec![
            Tag::Double(pos.x),
            Tag::Double(pos.y),
            Tag::Double(pos.z),
        ]),
    );
    nbt.insert("Rotation", List(vec![Tag::Float(yaw), Tag::Float(0.0)]));
    nbt.insert("UUID", Tag::uuid(uuid));
    if let Some(name) = component(ids::CUSTOM_NAME) {
        nbt.insert("CustomName", name);
    }
    if let Some(data @ Tag::Compound(_)) = component(ids::CUSTOM_DATA) {
        nbt.insert("data", data);
    }
    if let Some(Tag::Compound(mut data)) = component(ids::ENTITY_DATA)
        && let Some(Tag::String(id)) = data.remove("id")
        && EntityTypeId::by_name(&id) == Some(ty)
        && (op || !only_op_can_set_nbt(ty))
    {
        nbt.merge(&data);
        nbt.insert("id", ty.name());
        nbt.insert("UUID", Tag::uuid(uuid));
    }
    crate::level::load_detached(seeds, game_data, ents, network_ids, nbt)
}

/// `SpawnEggItem.useOn` of an egg whose type is no mob (`entity_data` naming a minecart, a
/// falling block, …): `EntityType.spawn` of the type on the clicked face like
/// [`use_spawn_egg_on`], without `finalizeSpawn` and the ambient sound.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn use_spawn_egg_on_entity(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    network_ids: &NetworkIds,
    ty: EntityTypeId,
    pos: BlockPos,
    face: hybrid_base::Direction,
    stack: &mut ItemStack,
    infinite: bool,
    player: EntityId,
    op: bool,
) -> bool {
    let spawn_pos = if level.block(pos).collision_shape().is_empty() {
        pos
    } else {
        pos.relative(face)
    };
    let below_face = spawn_pos != pos && face == hybrid_base::Direction::Up;
    let y_off = spawn_y_offset(level, spawn_pos, below_face, ty);
    let p = Vec3::new(
        f64::from(spawn_pos.x) + 0.5,
        f64::from(spawn_pos.y) + y_off,
        f64::from(spawn_pos.z) + 0.5,
    );
    let yaw = hybrid_base::math::wrap_degrees_f(env.random.next_float() * 360.0);
    let Some(id) = load_egg_entity(
        env.seeds,
        env.data,
        ents,
        network_ids,
        ty,
        stack,
        p,
        yaw,
        op,
    ) else {
        return false;
    };
    if !ents.spawned(Some(level), id, spawn_reason::SPAWN_ITEM_USE, 0) {
        return true;
    }
    if !infinite {
        stack.shrink(1);
    }
    crate::output::game_event(
        env.out,
        crate::game_events::events().entity_place,
        Vec3::new(
            f64::from(spawn_pos.x) + 0.5,
            f64::from(spawn_pos.y) + 0.5,
            f64::from(spawn_pos.z) + 0.5,
        ),
        Some(player),
    );
    true
}

/// [`spawn_from_item`] of a spawn egg whose type is no mob (from a dispenser, `op` unset, or
/// into a liquid): the entity above the block's shape (with `try_move_down`), facing a random
/// yaw, with the stack's components and `entity_data`; then `addFreshEntity`.
pub fn spawn_entity_from_item(
    level: &mut Level,
    ty: EntityTypeId,
    stack: &ItemStack,
    pos: BlockPos,
    reason: super::super::fam::SpawnReason,
    try_move_down: bool,
    op: bool,
) -> Option<EntityId> {
    let level_data = level.game_data_arc().cloned();
    let y_off = if try_move_down {
        spawn_y_offset(level, pos, false, ty)
    } else {
        0.0
    };
    let p = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + y_off,
        f64::from(pos.z) + 0.5,
    );
    let yaw = hybrid_base::math::wrap_degrees_f(level.random().next_float() * 360.0);
    let seeds = level.seeds.clone();
    let (ents, network_ids, _) = level.entity_parts();
    let id = load_egg_entity(
        &seeds,
        level_data.as_deref(),
        ents,
        network_ids,
        ty,
        stack,
        p,
        yaw,
        op,
    )?;
    level.spawned(id, reason.code(), 0).then_some(id)
}

/// `SpawnEggItem.spawnOffspringFromSpawnEgg` on a mob of the egg's type: an `AgeableMob`'s
/// `getBreedOffspring` with itself as partner (none for the wandering trader), else a new
/// mob made a baby (only the zombies, piglins and zoglins can be one), then
/// `onOffspringSpawnedFromEgg`. Whether a baby came.
#[allow(
    clippy::expect_used,
    reason = "`target` was found as a mob at the start of the function"
)]
pub(super) fn spawn_offspring(
    level: &Level,
    ents: &mut Entities,
    player: EntityId,
    target: EntityId,
    hand: Hand,
) -> bool {
    let Some(pos) = ents.store.get(target).map(|e| e.pos()) else {
        return false;
    };
    let Some(m) = ents.mob(target) else {
        return false;
    };
    let kind = m.kind;
    let seed = crate::seeds::new_entity_seed(&level.seeds);
    let mut child;
    if kind.ageable() {
        if kind == Kind::WanderingTrader {
            return false;
        }
        if kind == Kind::Villager {
            child = super::super::fam::village::villager::egg_offspring(
                level,
                ents.mob_mut(target).expect("checked above"),
                BlockPos::containing(pos.x, pos.y, pos.z),
                seed,
            );
        } else {
            let child_kind = if kind.family() == super::super::Family::Classic {
                kind
            } else {
                super::super::fam::offspring_kind(m, m)
            };
            child = MobData::new(child_kind, seed);
            child.variant = m.variant;
            if let Some(c) = classic::try_sheep_mut(&mut child) {
                c.color = classic::sheep(m).color;
            }
            // `getBreedOffspring(level, this)` draws from the parent's own random.
            let parent = m.clone();
            let mut random = parent.random.clone();
            if kind.family() == super::super::Family::Classic {
                random.next_boolean();
            } else {
                super::super::fam::breed_offspring(
                    level.game_data(),
                    &parent,
                    &parent,
                    &mut child,
                    &mut random,
                );
            }
            if let Some(m) = ents.mob_mut(target) {
                m.random = random;
            }
        }
        child.age = crate::mob::age_lock::baby_start_age(child.kind);
    } else if super::super::fam::undead::zombies::is_zombie(kind)
        || matches!(kind, Kind::Piglin | Kind::Zoglin)
    {
        child = MobData::new(kind, seed);
    } else {
        return false;
    }
    // `setBaby(true)` with the zombies' and piglins' baby speed.
    if child.kind == Kind::Piglin {
        child.baby = true;
        super::super::fam::brainy::piglin::apply_baby_speed(&mut child);
    } else {
        super::super::fam::undead::set_baby(&mut child, true);
    }
    if super::super::fam::undead::zombies::is_zombie(kind) {
        // `Zombie.onOffspringSpawnedFromEgg`: loot pickup from the parent's random.
        let special =
            crate::level::difficulty::at(level, BlockPos::containing(pos.x, pos.y, pos.z))
                .special_multiplier();
        if let Some(m) = ents.mob_mut(target) {
            child.can_pick_up_loot = m.random.next_float() < 0.55 * special;
        }
    }
    // `Fox.onOffspringSpawnedFromEgg`: the fox trusts the player.
    if child.kind == Kind::Fox
        && let Some(uuid) = ents.store.get(player).map(|e| e.uuid())
    {
        super::super::fam::companion::fox::add_trusted(&mut child, uuid);
    }
    let stack = held(ents, player, hand);
    if let Some(name) = stack.component(hybrid_protocol::components::ids::CUSTOM_NAME) {
        child.custom_name = Some(name.into());
    }
    let uuid = crate::seeds::new_uuid(&level.seeds);
    // `snapTo(pos, 0, 0)` keeps the constructor's head yaw.
    let rot = Rotation {
        y_head_rot: super::super::constructor_y_rot(seed),
        ..Rotation::default()
    };
    let id = super::super::spawn(ents, level.network_ids(), uuid, pos, rot, child);
    // `offspring.applyComponentsFromItemStack(spawnEggStack)`.
    super::super::item_components::apply_components(ents, id, &stack);
    let parent = ents.store.get(target).map_or(0, |e| e.uuid());
    if !ents.spawned(Some(level), id, spawn_reason::SPAWN_ITEM_USE, parent) {
        return true;
    }
    use_item(ents, player, hand);
    true
}

/// `SpawnEggItem.useOn`: spawns the egg's mob on the clicked block face.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn use_spawn_egg_on(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    network_ids: &NetworkIds,
    kind: Kind,
    pos: hybrid_base::BlockPos,
    face: hybrid_base::Direction,
    stack: &mut ItemStack,
    infinite: bool,
    player: EntityId,
) -> bool {
    // `EntityType.canSpawn`: no monsters in Peaceful (FAIL, the egg is kept).
    if env.difficulty == crate::rules::Difficulty::Peaceful && !kind.allowed_in_peaceful() {
        return false;
    }
    let state = level.block(pos);
    // An empty collision shape: spawn inside, else on the face.
    let spawn_pos = if state.collision_shape().is_empty() {
        pos
    } else {
        pos.relative(face)
    };
    let below_face = spawn_pos != pos && face == hybrid_base::Direction::Up;
    let seed = crate::seeds::new_entity_seed(env.seeds);
    let mut m = MobData::new(kind, seed);
    // `EntityType.spawn(..., shouldOffsetY, shouldOffsetYMore)`: above the block's shape,
    // facing a random yaw, then `finalizeSpawn`.
    let y_off = spawn_y_offset(level, spawn_pos, below_face, kind.type_id());
    let p = Vec3::new(
        f64::from(spawn_pos.x) + 0.5,
        f64::from(spawn_pos.y) + y_off,
        f64::from(spawn_pos.z) + 0.5,
    );
    let yaw = hybrid_base::math::wrap_degrees_f(env.random.next_float() * 360.0);
    let mut ctx = super::super::fam::SpawnContext::at(
        level,
        spawn_pos,
        super::super::fam::SpawnReason::SpawnItemUse,
    );
    kinds::finalize_spawn(env.data, &mut m, &mut ctx, env.random);
    // `Shulker.finalizeSpawn` turns it back to yaw 0.
    let yaw = if kind == Kind::Shulker { 0.0 } else { yaw };
    if let Some(name) = stack.component(hybrid_protocol::components::ids::CUSTOM_NAME) {
        // `applyImplicitComponent(CUSTOM_NAME)` only names it (no `setPersistenceRequired`).
        m.custom_name = Some(name.into());
    }
    let rot = Rotation {
        y_rot: yaw,
        x_rot: 0.0,
        y_head_rot: yaw,
    };
    let uuid = crate::seeds::new_uuid(env.seeds);
    m.y_body_rot = yaw;
    let id = super::super::spawn(ents, network_ids, uuid, p, rot, m);
    super::super::item_components::apply_spawn_item(env.data, ents, id, stack);
    if !ents.spawned(Some(level), id, spawn_reason::SPAWN_ITEM_USE, 0) {
        return true;
    }
    play_ambient_sound(ents, env, id);
    if !infinite {
        stack.shrink(1);
    }
    // `spawnMob`: `gameEvent(user, ENTITY_PLACE, spawnPos)`.
    crate::output::game_event(
        env.out,
        crate::game_events::events().entity_place,
        Vec3::new(
            f64::from(spawn_pos.x) + 0.5,
            f64::from(spawn_pos.y) + 0.5,
            f64::from(spawn_pos.z) + 0.5,
        ),
        Some(player),
    );
    true
}

/// `EntityType.spawn(level, stack, null, pos, reason, tryMoveDown, movedUp)` of a mob made
/// from an item without a block click (spawn eggs from dispensers and on liquids, mob
/// buckets): the mob above the block's shape (with `try_move_down`), facing a random yaw,
/// `finalizeSpawn`, the item's components and `entity_data`, for buckets
/// `loadFromBucketTag` and `setFromBucket`; then `addFreshEntity` and its ambient sound.
pub fn spawn_from_item(
    level: &mut Level,
    kind: Kind,
    stack: &ItemStack,
    pos: hybrid_base::BlockPos,
    reason: super::super::fam::SpawnReason,
    try_move_down: bool,
    moved_up: bool,
) -> Option<EntityId> {
    let level_data = level.game_data_arc().cloned();
    let seed = crate::seeds::new_entity_seed(&level.seeds);
    let mut m = MobData::new(kind, seed);
    let y_off = if try_move_down {
        spawn_y_offset(level, pos, moved_up, kind.type_id())
    } else {
        0.0
    };
    let p = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + y_off,
        f64::from(pos.z) + 0.5,
    );
    let yaw = hybrid_base::math::wrap_degrees_f(level.random().next_float() * 360.0);
    let mut random = level.random().clone();
    let mut ctx = super::super::fam::SpawnContext::at(level, pos, reason);
    kinds::finalize_spawn(level_data.as_deref(), &mut m, &mut ctx, &mut random);
    *level.random() = random;
    // `Shulker.finalizeSpawn` turns it back to yaw 0.
    let yaw = if kind == Kind::Shulker { 0.0 } else { yaw };
    // `createDefaultStackConfig`: the custom name (the other components after the spawn).
    if let Some(name) = stack.component(hybrid_protocol::components::ids::CUSTOM_NAME) {
        // `applyImplicitComponent(CUSTOM_NAME)` only names it (no `setPersistenceRequired`).
        m.custom_name = Some(name.into());
    }
    if reason == super::super::fam::SpawnReason::Bucket {
        super::super::fam::load_from_bucket(&mut m, stack);
    }
    m.y_body_rot = yaw;
    let rot = Rotation {
        y_rot: yaw,
        x_rot: 0.0,
        y_head_rot: yaw,
    };
    let seeds = level.seeds.clone();
    let uuid = crate::seeds::new_uuid(&seeds);
    let (ents, network_ids, _) = level.entity_parts();
    let id = super::super::spawn(ents, network_ids, uuid, p, rot, m);
    super::super::item_components::apply_spawn_item(level_data.as_deref(), ents, id, stack);
    if reason == super::super::fam::SpawnReason::Bucket {
        super::super::fam::load_bucket_flags(ents, id, stack);
    }
    if !level.spawned(id, reason.code(), 0) {
        return None;
    }
    // `mob.playAmbientSound()`: `makeSound` draws the volume and pitch before `playSound`
    // checks `isSilent`.
    let difficulty = level.spawner_env.difficulty;
    let mut random = level.random().clone();
    let m = level.entities.mob_mut(id)?;
    let sound = kinds::ambient_sound_with(level_data.as_deref(), m, difficulty, &mut random);
    let Some(sound) = sound else {
        *level.random() = random;
        return Some(id);
    };
    let volume = super::super::fam::mob_sound_volume(m);
    let pitch = crate::mob::combat::voice_pitch(m);
    let (silent, source) = (m.silent, m.sound_source() as u8);
    *level.random() = random;
    if !silent {
        let sound = hybrid_data::registry::SOUND_EVENT.id(sound).unwrap_or(0);
        level.play_sound(None, p.x, p.y, p.z, sound, source, volume, pitch);
    }
    Some(id)
}

/// `Mob.playAmbientSound` of a new mob (`EntityType.spawn`).
fn play_ambient_sound(ents: &mut Entities, env: &mut Env<'_>, id: EntityId) {
    let Some(pos) = ents.store.get(id).map(|e| e.pos()) else {
        return;
    };
    let Some(m) = ents.mob_mut(id) else {
        return;
    };
    // `makeSound`: the volume and pitch are drawn before `playSound` checks `isSilent`.
    let Some(sound) = kinds::ambient_sound_with(env.data, m, env.difficulty, &mut *env.random)
    else {
        return;
    };
    let volume = super::super::fam::mob_sound_volume(m);
    let pitch = crate::mob::combat::voice_pitch(m);
    if m.silent {
        return;
    }
    let source = m.sound_source();
    crate::output::play_sound(
        env.out,
        None,
        pos,
        sound,
        source,
        volume,
        pitch,
        crate::output::sound_seed(env.seeds),
    );
}

/// `EntityType.getYOffset`: how far up from the block the new mob stands.
pub(crate) fn spawn_y_offset(
    level: &Level,
    spawn_pos: hybrid_base::BlockPos,
    moved_up: bool,
    ty: EntityTypeId,
) -> f64 {
    use hybrid_base::Aabb;
    let mut area = Aabb::of_block(spawn_pos);
    if moved_up {
        area = area.expand_towards(0.0, -1.0, 0.0);
    }
    let mut boxes = Vec::new();
    super::super::physics::colliders(&level.view(), &area, &mut boxes);
    let info = ty.info();
    let half = f64::from(info.width) / 2.0;
    let (x, y, z) = (
        f64::from(spawn_pos.x) + 0.5,
        f64::from(spawn_pos.y) + 1.0,
        f64::from(spawn_pos.z) + 0.5,
    );
    let entity = Aabb::new(
        x - half,
        y,
        z - half,
        x + half,
        y + f64::from(info.height),
        z + half,
    );
    1.0 + super::super::physics::collide_axis(
        &boxes,
        &entity,
        1,
        if moved_up { -2.0 } else { -1.0 },
    )
}
