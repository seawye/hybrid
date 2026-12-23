//! What `data`, `execute store`/`if data` and `function ... with` read and write
//! (`DataAccessor`: `EntityDataAccessor`, `BlockDataAccessor`, `StorageDataAccessor`).

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::BlockPos;
use hybrid_command::coords::Coordinates;
use hybrid_command::error::CommandError;
use hybrid_command::nbt_path::NbtPath;
use hybrid_command::{Arg as ErrArg, ArgValue, Args};
use hybrid_data::entity::ids;
use hybrid_game::entities::Entities;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_world::entity::EntityId;

use super::source::CommandSource;
use super::{Env, nbt_ops, select};
use crate::Parts;
use crate::WorldId;

/// Where data lives.
#[derive(Clone, Debug, PartialEq)]
pub enum DataTarget<'a> {
    /// An entity of the command's world or of another world at hand.
    Entity {
        uuid: u128,
        id: EntityId,
        world: WorldId,
    },
    /// A block entity.
    Block(BlockPos),
    /// Command storage (its id borrowed from the command while it runs).
    Storage(std::borrow::Cow<'a, str>),
}

impl DataTarget<'_> {
    /// The target with an owned storage id, to keep beyond the command.
    pub fn into_owned(self) -> DataTarget<'static> {
        match self {
            DataTarget::Entity { uuid, id, world } => DataTarget::Entity { uuid, id, world },
            DataTarget::Block(pos) => DataTarget::Block(pos),
            DataTarget::Storage(id) => {
                DataTarget::Storage(std::borrow::Cow::Owned(id.into_owned()))
            }
        }
    }
}

/// `NbtTagArgument`-style type names (`Tag.getType().getName()`).
pub fn type_name(tag: &Tag) -> &'static str {
    match tag {
        Tag::Byte(_) => "BYTE",
        Tag::Short(_) => "SHORT",
        Tag::Int(_) => "INT",
        Tag::Long(_) => "LONG",
        Tag::Float(_) => "FLOAT",
        Tag::Double(_) => "DOUBLE",
        Tag::ByteArray(_) => "BYTE[]",
        Tag::String(_) => "STRING",
        Tag::List(_) => "LIST",
        Tag::Compound(_) => "COMPOUND",
        Tag::IntArray(_) => "INT[]",
        Tag::LongArray(_) => "LONG[]",
    }
}

/// The target named `name` in `args`: a single entity, a block position or a storage id.
pub fn target<'a>(
    args: &'a Args,
    name: &str,
    source: &CommandSource,
    env: &Env<'_>,
) -> Result<DataTarget<'a>, CommandError> {
    match args.get(name) {
        Some(ArgValue::Entity(selector)) => {
            let t = select::single(env, source, selector)?;
            // An entity of another world (a player found by name or UUID) is read there when
            // that world is at hand, like Vanilla's single thread sees every level.
            let (id, world) = match t.entity {
                Some(id) => (Some(id), env.world),
                None => (
                    env.level_ref(t.world)
                        .and_then(|l| select::find_uuid(&l.entities, t.uuid)),
                    t.world,
                ),
            };
            let id =
                id.ok_or_else(|| CommandError::new("argument.entity.notfound.entity", vec![]))?;
            Ok(DataTarget::Entity {
                uuid: t.uuid,
                id,
                world,
            })
        }
        Some(ArgValue::Coordinates(c)) => {
            // `BlockPosArgument.getLoadedBlockPos`, then the block entity.
            let pos = block_pos(source, c);
            if !env.level.in_height(pos.y) {
                return Err(CommandError::new("argument.pos.outofworld", vec![]));
            }
            if source.world != env.world || !env.level.is_loaded(pos) {
                return Err(CommandError::new("argument.pos.unloaded", vec![]));
            }
            if env.level.block(pos).block().info().block_entity == u16::MAX {
                return Err(CommandError::new("commands.data.block.invalid", vec![]));
            }
            Ok(DataTarget::Block(pos))
        }
        Some(ArgValue::Identifier(id)) => Ok(DataTarget::Storage(std::borrow::Cow::Borrowed(id))),
        _ => Err(CommandError::new("command.exception", vec![])),
    }
}

/// The block position of block coordinates for a source (`BlockPos.containing`).
pub fn block_pos(source: &CommandSource, c: &Coordinates) -> BlockPos {
    use hybrid_base::math::floor;
    let p = super::exec::resolve_position(source, c);
    BlockPos::new(floor(p.x), floor(p.y), floor(p.z))
}

/// `DataAccessor.getData`.
pub fn read(target: &DataTarget<'_>, env: &Env<'_>) -> Result<Compound, CommandError> {
    match target {
        DataTarget::Storage(id) => Ok(env
            .global
            .systems
            .game
            .storage()
            .get(id)
            .cloned()
            .unwrap_or_default()),
        DataTarget::Entity { uuid, id, world } => env
            .level_ref(*world)
            .and_then(|l| entity_nbt(env.level.game_data(), &l.entities, *id))
            .map(|mut c| {
                crate::command_state::WaypointIcon::save_into(env.global, *uuid, &mut c);
                c
            })
            .ok_or_else(|| CommandError::new("argument.entity.notfound.entity", vec![])),
        DataTarget::Block(pos) => env
            .level
            .block_entity_nbt(*pos)
            .map(metadata_last)
            .ok_or_else(|| CommandError::new("commands.data.block.invalid", vec![])),
    }
    .map(|mut c| {
        c.positive_zeros();
        c
    })
}

/// The tags `path` selects in the data of `target` ([`read`], then [`nbt_ops::get`]); a command
/// storage is read in place, without a copy of all its data.
pub fn read_path(
    target: &DataTarget<'_>,
    path: &NbtPath,
    env: &Env<'_>,
) -> Result<Vec<Tag>, CommandError> {
    match target {
        DataTarget::Storage(id) => {
            let storage = env.global.systems.game.storage();
            let empty = Compound::new();
            let mut found = nbt_ops::get_in(path, storage.get(id).unwrap_or(&empty))?;
            found.iter_mut().for_each(Tag::positive_zeros);
            Ok(found)
        }
        _ => nbt_ops::get(path, &Tag::Compound(read(target, env)?)),
    }
}

/// [`read`] for `f` only: a command storage's data is read in place, with the storage
/// locked (`f` must not use it).
pub fn with_compound<R>(
    target: &DataTarget<'_>,
    env: &Env<'_>,
    f: impl FnOnce(&Compound) -> R,
) -> Result<R, CommandError> {
    if let DataTarget::Storage(id) = target {
        let storage = env.global.systems.game.storage();
        let empty = Compound::new();
        return Ok(f(storage.get(id).unwrap_or(&empty)));
    }
    read(target, env).map(|c| f(&c))
}

/// The number of tags `path` selects in the data of `target` ([`read_path`] without copying
/// what a command storage holds).
pub fn count_path(
    target: &DataTarget<'_>,
    path: &NbtPath,
    env: &Env<'_>,
) -> Result<usize, CommandError> {
    if let DataTarget::Storage(id) = target {
        let storage = env.global.systems.game.storage();
        let empty = Compound::new();
        return nbt_ops::count_in(path, storage.get(id).unwrap_or(&empty));
    }
    read_path(target, path, env).map(|found| found.len())
}

/// [`read_path`] of one tag: `f` reads it (a command storage's in place, with the storage
/// locked: `f` must not use it); `None` when `path` selects several.
pub fn with_single_path<R>(
    target: &DataTarget<'_>,
    path: &NbtPath,
    env: &Env<'_>,
    f: impl FnOnce(&Tag) -> R,
) -> Result<Option<R>, CommandError> {
    if let DataTarget::Storage(id) = target {
        let storage = env.global.systems.game.storage();
        let empty = Compound::new();
        return nbt_ops::with_single_in(path, storage.get(id).unwrap_or(&empty), f);
    }
    let found = read_path(target, path, env)?;
    Ok(match found.as_slice() {
        [only] => Some(f(only)),
        _ => None,
    })
}

/// [`read`] for a change: a command storage's data is taken out (put it back with [`write`]),
/// the others are copied. A storage never holds a `-0.0` (every value is turned positive on
/// its way in), so it is taken as it is.
pub fn take(target: &DataTarget<'_>, env: &Env<'_>) -> Result<Compound, CommandError> {
    match target {
        DataTarget::Storage(id) => Ok(env.global.systems.game.storage().take(id)),
        _ => read(target, env),
    }
}

/// The keys in the order `BlockEntity.saveWithFullMetadata` puts them into its `HashMap`
/// (`saveAdditional`, then `components`, `id`, `x`, `y`, `z`), which decides the order of
/// keys that share a hash bucket in `/data get`.
fn metadata_last(mut c: Compound) -> Compound {
    for key in ["components", "id", "x", "y", "z"] {
        if let Some(v) = c.remove(key) {
            c.insert(key, v);
        }
    }
    c
}

/// `DataAccessor.setData`.
pub fn write(
    target: &DataTarget<'_>,
    env: &mut Env<'_>,
    data: Compound,
) -> Result<(), CommandError> {
    let level_data = env.level.game_data_arc().cloned();
    match target {
        DataTarget::Storage(id) => {
            env.global.systems.game.storage().set(id, data);
            Ok(())
        }
        DataTarget::Entity { uuid, id, world } => {
            let global = env.global;
            let mut level = env
                .level_of(*world)
                .ok_or_else(|| CommandError::new("argument.entity.notfound.entity", vec![]))?;
            let level = &mut *level;
            apply_entity_nbt(
                &level.seeds,
                level_data.as_deref(),
                &mut level.entities,
                *id,
                &data,
            )?;
            join_team(global, *uuid, &data);
            Ok(())
        }
        DataTarget::Block(pos) => {
            if env.level.load_block_entity_nbt(*pos, &data) {
                // `BlockDataAccessor.setData`: `setChanged`, so comparators read the new data.
                hybrid_game::block::container_set_changed(env.level, *pos);
                Ok(())
            } else {
                Err(CommandError::new("commands.data.block.invalid", vec![]))
            }
        }
    }
}

/// `Entity.load`'s `Team`: the entity joins the scoreboard team, if there is one.
pub fn join_team(global: &Parts<'_>, uuid: u128, data: &Compound) {
    if let Some(team) = data.get("Team").and_then(Tag::as_str) {
        let holder = hybrid_protocol::types::Uuid(uuid).to_string();
        let joined = global.systems.game.scoreboard().join_team(&holder, team);
        if joined {
            crate::scoreboard::flush(global);
        } else {
            log::warn!("Unable to add entity to team {team:?} (that team probably doesn't exist)");
        }
    }
}

/// The compound of the `source` argument of `function ... with`.
pub fn read_source(
    args: &Args,
    source: &CommandSource,
    env: &Env<'_>,
) -> Result<Compound, CommandError> {
    let t = target(args, "source", source, env)?;
    read(&t, env)
}

/// `Entity.saveWithoutId` for the data the server keeps for every entity, with the kind's own
/// data for players and items.
pub fn entity_nbt(
    data: Option<&hybrid_gamedata::GameData>,
    entities: &Entities,
    id: EntityId,
) -> Option<Compound> {
    hybrid_game::mob::nbt_save_full(data, entities, id)
}

/// `Entity.load` of a whole entity compound: position, motion, rotation, tags, the common
/// keys ([`hybrid_game::mob::load_base`]) and the kind's data. Players
/// cannot be changed (`commands.data.entity.invalid`).
pub fn apply_entity_nbt(
    seeds: &hybrid_game::seeds::Seeds,
    game_data: Option<&hybrid_gamedata::GameData>,
    entities: &mut Entities,
    id: EntityId,
    data: &Compound,
) -> Result<(), CommandError> {
    let Some(e) = entities.store.get(id) else {
        return Err(CommandError::new("argument.entity.notfound.entity", vec![]));
    };
    if e.kind() == ids::PLAYER {
        return Err(CommandError::new("commands.data.entity.invalid", vec![]));
    }
    // Any key may change what the entity holds or drops: its record goes into the next cut.
    entities.cut_mark(id);
    let tags: Vec<String> = match data.get("Tags") {
        Some(Tag::List(List(l))) => l
            .iter()
            .filter_map(|t| t.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    entities.set_tags(id, tags);
    if hybrid_game::decoration::apply_nbt(game_data, entities, id, data) {
        return Ok(());
    }
    // `readAdditionalSaveData` of mobs, minecarts, boats, primed TNT and the other kinds
    // ([`apply_object_nbt`]).
    let (game_time, day_time) = (entities.game_time, entities.day_time);
    if let Some(m) = entities.mob_mut(id) {
        let before = hybrid_game::mob::mob_dimensions(m);
        hybrid_game::mob::apply_mob(m, data, game_time, day_time);
        // `refreshDimensions` of a new size or age (`Slime.setSize`, `setBaby`).
        let after = hybrid_game::mob::mob_dimensions(m);
        if after != before
            && let Some(mut e) = entities.store.get_mut(id)
        {
            e.set_dims(after);
        }
    } else if let Some(m) = entities.minecart_mut(id) {
        hybrid_game::mob::apply_minecart(m, data);
    } else if let Some(b) = entities.boat_mut(id) {
        hybrid_game::mob::apply_boat(b, data);
    } else if let Some(tnt) = entities.primed_tnt_mut(id) {
        // `PrimedTnt.readAdditionalSaveData`: the fuse, the explosion power, the block it
        // shows and who primed it.
        if let Some(fuse) = hybrid_game::mob::nbt_get_int(data, "fuse") {
            tnt.fuse = i32::from(fuse as i16);
        }
        if let Some(power) = hybrid_game::mob::nbt_get_float(data, "explosion_power") {
            tnt.explosion_power = power.clamp(0.0, 128.0);
        }
        tnt.state = data
            .get("block_state")
            .and_then(hybrid_game::level::read_state_codec)
            .unwrap_or_else(|| hybrid_data::block::ids::TNT.default_state());
        let owner = data.get_uuid("owner");
        let owner = owner.and_then(|u| entities.store.by_uuid(u));
        if let Some(tnt) = entities.primed_tnt_mut(id) {
            tnt.owner = owner;
        }
    } else {
        apply_object_nbt(seeds, game_data, entities, id, data);
    }
    if data.get("angry_at").is_some() {
        hybrid_game::mob::target_anger_on_load(entities, id);
    }
    hybrid_game::mob::load_base(entities, id, data, true);
    // `Entity.load`: head and body face the yaw.
    let rotation = hybrid_game::mob::nbt_rotation(data.get("Rotation"));
    if let Some((yaw, _)) = rotation
        && let Some(m) = entities.mob_mut(id)
    {
        m.y_body_rot = yaw;
    }
    if let Some(mut e) = entities.store.get_mut(id) {
        if let Some(pos) = hybrid_game::mob::nbt_vec3(data.get("Pos")) {
            e.set_pos(pos);
        }
        if let Some(motion) = hybrid_game::mob::nbt_motion(data.get("Motion")) {
            e.set_velocity(motion);
        }
        if let Some((y, x)) = rotation {
            // `setRot` keeps yaw and pitch modulo 360; the head keeps the stored yaw.
            let mut rot = e.as_ref().rot();
            rot.y_rot = y % 360.0;
            rot.x_rot = x % 360.0;
            rot.y_head_rot = y;
            e.set_rot(rot);
        }
        if let Some(on_ground) = data.get_bool("OnGround") {
            e.set_flags(hybrid_world::entity::EntityFlags::ON_GROUND, on_ground);
        }
        e.mark_data_dirty();
    }
    let mut renamed = false;
    if e_kind_is_item(entities, id)
        && let Some(item) = entities.item_mut(id)
    {
        // `getShortOr`: `NumericTag.shortValue()`, the low 16 bits.
        let short = |key: &str| hybrid_game::mob::nbt_get_int(data, key).map(|v| v as i16);
        if let Some(age) = short("Age") {
            item.age = age;
        }
        if let Some(delay) = short("PickupDelay") {
            item.pickup_delay = delay;
        }
        if let Some(health) = short("Health") {
            item.health = health;
        }
        if let Some(Tag::Compound(c)) = data.get("Item") {
            *item.stack = hybrid_game::inventory::stack_from_nbt(c);
        }
        // `ItemEntity.readAdditionalSaveData`: who may pick it up and who threw it.
        item.target = data.get_uuid("Owner");
        item.thrower = data.get_uuid("Thrower");
        let name = data
            .get("CustomName")
            .and_then(hybrid_game::mob::tag_component);
        renamed = item.custom_name != name;
        item.custom_name = name;
    }
    if renamed && let Some(mut e) = entities.store.get_mut(id) {
        e.mark_data_dirty();
    }
    Ok(())
}

/// `readAdditionalSaveData` of the entities that are no mob, vehicle or TNT: experience
/// orbs, arrows, area effect clouds (a new radius resizes it), falling blocks, projectiles
/// and special entities.
fn apply_object_nbt(
    seeds: &hybrid_game::seeds::Seeds,
    game_data: Option<&hybrid_gamedata::GameData>,
    entities: &mut Entities,
    id: EntityId,
    data: &Compound,
) {
    let Some(kind) = entities.store.get(id).map(|e| e.kind()) else {
        return;
    };
    if let Some(o) = entities.experience_orb_mut(id) {
        hybrid_game::mob::apply_orb(o, data);
    } else if let Some(a) = entities.arrow_mut(id) {
        hybrid_game::mob::apply_arrow(a, kind, data);
    } else if let Some(c) = entities.cloud_mut(id) {
        c.apply(data);
        let dims = hybrid_game::effect::dims_of(c.radius);
        if let Some(mut e) = entities.store.get_mut(id) {
            e.set_dims(dims);
        }
    } else if let Some(f) = entities.falling_block_mut(id) {
        hybrid_game::block::falling_load_data(game_data, f, data);
    } else if let Some(m) = entities.missile_mut(id) {
        hybrid_game::mob::missile_apply(seeds, game_data, m, data);
    } else if let Some(s) = entities.special_mut(id) {
        hybrid_game::mob::special_apply(s, kind, data);
    }
}

fn e_kind_is_item(entities: &Entities, id: EntityId) -> bool {
    entities
        .store
        .get(id)
        .is_some_and(|e| e.kind() == ids::ITEM)
}

/// Writes a number at a path of a target (`execute store ... <path> <type> <scale>`).
pub fn store_number(
    target: &DataTarget<'_>,
    path: &NbtPath,
    mut tag: Tag,
    env: &mut Env<'_>,
) -> Result<(), CommandError> {
    tag.positive_zeros();
    let mut root = Tag::Compound(take(target, env)?);
    let result = nbt_ops::set(path, &mut root, &tag);
    // A storage's data was taken out: it goes back also when the path fails.
    if let Tag::Compound(c) = root
        && (result.is_ok() || matches!(target, DataTarget::Storage(_)))
    {
        write(target, env, c)?;
    }
    result.map(|_| ())
}

/// The error of a value that is no number (`commands.data.get.invalid`).
pub fn not_numeric(path: &NbtPath) -> CommandError {
    CommandError::new(
        "commands.data.get.invalid",
        vec![ErrArg::Str(path.text.clone())],
    )
}
