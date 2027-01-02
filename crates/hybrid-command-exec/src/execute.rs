//! The subcommands of `execute` (Vanilla's `ExecuteCommand`): the redirect modifiers that
//! change or fork the source, `store` callbacks, and the conditions, both as modifiers and as
//! the command at the end of a chain.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_data::names;
use std::sync::Arc;

use crate::syntax::{
    CommandId, CompareOp, DataKind, ExecuteCondition, ExecuteOp, NumType, Relation, StoreTarget,
};
use hybrid_base::{BlockPos, Vec3};
use hybrid_command::error::CommandError;
use hybrid_command::nbt_path::NbtPath;
use hybrid_command::values::Anchor;
use hybrid_command::{Arg as ErrArg, Args, GameValue, HeightmapKind, ResourceOrTag};
use hybrid_data::block::BlockState;
use hybrid_data::entity::{EntityTypeId, ids};
use hybrid_data::registry::qualify;
use hybrid_game::level::Level;
use hybrid_nbt::Tag;
use hybrid_protocol::text::{Arg, Component};
use hybrid_world::entity::{EntityId, NewEntity};

use super::Env;
use super::data::{self, DataTarget};
use super::engine::Callback;
use super::scores;
use super::select::{self, Target};
use super::source::CommandSource;
use crate::WorldId;

/// Where `execute store` writes the result.
#[derive(Debug)]
pub enum StoreKind {
    /// Scores of holders.
    Score {
        holders: Vec<String>,
        objective: String,
    },
    /// A number at a path.
    Data {
        target: DataTarget<'static>,
        path: NbtPath,
        ty: NumType,
        scale: f64,
    },
    /// A boss bar's value or maximum.
    Bossbar { id: String, max: bool },
}

/// An `execute store` callback.
#[derive(Debug)]
pub struct Store {
    kind: StoreKind,
    /// `result` (else `success`).
    result: bool,
}

/// The callback of `execute store result|success score` for one holder by name.
pub fn score_store(holder: &str, objective: &str, result: bool) -> Callback {
    Callback::Store(Arc::new(Store {
        kind: StoreKind::Score {
            holders: vec![holder.to_owned()],
            objective: objective.to_owned(),
        },
        result,
    }))
}

/// The callback of `execute store result|success storage <id> <path> <type> <scale>`: a
/// storage target needs nothing of the run, so a function line makes it once.
pub fn storage_store(args: &Args, ty: NumType, result: bool) -> Option<Callback> {
    let Some(hybrid_command::ArgValue::Identifier(id)) = args.get("target") else {
        return None;
    };
    Some(Callback::Store(Arc::new(Store {
        kind: StoreKind::Data {
            target: DataTarget::Storage(std::borrow::Cow::Owned(id.clone())),
            path: args.nbt_path("path")?.clone(),
            ty,
            scale: args.double("scale").copied().unwrap_or(1.0),
        },
        result,
    })))
}

/// `onResult` of a store callback.
pub fn store(store: &Store, env: &mut Env<'_>, success: bool, result: i32) {
    let value = if store.result {
        result
    } else {
        i32::from(success)
    };
    match &store.kind {
        StoreKind::Score { holders, objective } => {
            let mut board = env.global.systems.game.scoreboard();
            for holder in holders {
                board.set_score(holder, objective, value, None);
            }
        }
        StoreKind::Data {
            target,
            path,
            ty,
            scale,
        } => {
            let tag = number_tag(*ty, f64::from(value) * scale);
            // Errors are dropped like Vanilla's `catch (CommandSyntaxException)`.
            let _ = data::store_number(target, path, tag, env);
        }
        StoreKind::Bossbar { id, max } => {
            let mut out = Vec::new();
            env.global
                .systems
                .game
                .set_bossbar_value(id, *max, value, &mut out);
            crate::bossbars::send(env.global, out);
        }
    }
}

/// Java's narrowing of the scaled value: `(int)`, `(float)`, `(short)(int)`, `(long)`,
/// `(byte)(int)`.
fn number_tag(ty: NumType, v: f64) -> Tag {
    match ty {
        NumType::Int => Tag::Int(v as i32),
        NumType::Float => Tag::Float(v as f32),
        NumType::Short => Tag::Short((v as i32) as i16),
        NumType::Long => Tag::Long(v as i64),
        NumType::Double => Tag::Double(v),
        NumType::Byte => Tag::Byte((v as i32) as i8),
    }
}

fn missing(name: &str) -> CommandError {
    CommandError::new(
        "command.exception",
        vec![ErrArg::Str(format!("missing argument {name}"))],
    )
}

fn selector<'a>(
    args: &'a Args,
    name: &str,
) -> Result<&'a hybrid_command::selector::EntitySelector, CommandError> {
    args.selector(name).ok_or_else(|| missing(name))
}

/// `CommandSourceStack.withEntity`.
fn with_entity(source: &CommandSource, target: &Target) -> CommandSource {
    let mut out = source.clone();
    out.entity = Some(Arc::new(target.source_entity()));
    out
}

/// The targets of an `execute` modifier that uses their place: an entity of another world at
/// hand (a player found by name from the console) is placed there, like Vanilla sees every
/// level; one of a world not at hand keeps no place.
fn located(
    env: &Env<'_>,
    source: &CommandSource,
    args: &Args,
) -> Result<Vec<Target>, CommandError> {
    let mut targets = select::optional(env, source, selector(args, "targets")?)?;
    for t in targets.iter_mut().filter(|t| t.place.is_none()) {
        t.place = env.level_ref(t.world).and_then(|level| {
            let id = select::find_uuid(&level.entities, t.uuid)?;
            let e = level.entities.store.get(id)?;
            Some((e.pos(), e.rot().y_rot, e.rot().x_rot))
        });
    }
    Ok(targets)
}

/// `withLevel(e.level).withPosition(e.position).withRotation(e.getRotationVector())`.
fn at_entity(source: &CommandSource, target: &Target) -> Option<CommandSource> {
    let (pos, y_rot, x_rot) = target.place?;
    let mut out = source.clone();
    out.world = target.world;
    out.pos = pos;
    out.rot = (y_rot, x_rot);
    Some(out)
}

/// `EntityAnchorArgument.Anchor.apply(entity)`.
fn anchor_of(target: &Target, anchor: Anchor) -> Option<Vec3> {
    let (pos, _, _) = target.place?;
    Some(match anchor {
        Anchor::Feet => pos,
        Anchor::Eyes => pos + Vec3::new(0.0, f64::from(target.kind.info().eye_height), 0.0),
    })
}

/// `Mth.wrapDegrees` for floats.
fn wrap_degrees(v: f32) -> f32 {
    let w = v % 360.0;
    if w >= 180.0 {
        w - 360.0
    } else if w < -180.0 {
        w + 360.0
    } else {
        w
    }
}

/// `CommandSourceStack.facing(Vec3)`.
fn facing(source: &CommandSource, at: Vec3) -> CommandSource {
    let from = source.anchor_pos();
    let (xd, yd, zd) = (at.x - from.x, at.y - from.y, at.z - from.z);
    let sd = (xd * xd + zd * zd).sqrt();
    // `Mth.atan2(..) * 180.0F / (float)Math.PI`: the float constant folded, the product in
    // double.
    let to_degrees = f64::from(180.0_f32 / std::f32::consts::PI);
    let atan2 = hybrid_base::math::atan2;
    let x_rot = wrap_degrees((-(atan2(yd, sd) * to_degrees)) as f32);
    let y_rot = wrap_degrees((atan2(zd, xd) * to_degrees) as f32 - 90.0);
    let mut out = source.clone();
    out.rot = (y_rot, x_rot);
    out
}

/// `DimensionType.getTeleportationScale` between two worlds.
fn teleport_scale(global: &crate::Parts<'_>, from: WorldId, to: WorldId) -> f64 {
    let scale = |w: WorldId| {
        global
            .world
            .dimensions
            .facts(w)
            .map_or(1.0, |t| t.coordinate_scale)
    };
    scale(from) / scale(to)
}

/// The world of a dimension argument (`DimensionArgument.getDimension`).
pub fn dimension(
    global: &crate::Parts<'_>,
    args: &Args,
    name: &str,
) -> Result<WorldId, CommandError> {
    let id = args.identifier(name).ok_or_else(|| missing(name))?;
    global.world.dimensions.world(id).ok_or_else(|| {
        CommandError::new("argument.dimension.invalid", vec![ErrArg::Str(id.clone())])
    })
}

/// `BlockPosArgument.getLoadedBlockPos`.
pub fn loaded_block_pos(
    args: &Args,
    name: &str,
    source: &CommandSource,
    env: &Env<'_>,
) -> Result<BlockPos, CommandError> {
    let c = args.coordinates(name).ok_or_else(|| missing(name))?;
    let pos = data::block_pos(source, c);
    if !env.level.in_height(pos.y) {
        return Err(CommandError::new("argument.pos.outofworld", vec![]));
    }
    if source.world != env.world || !env.level.is_loaded(pos) {
        return Err(CommandError::new("argument.pos.unloaded", vec![]));
    }
    Ok(pos)
}

/// The block predicate of `execute if block`, `clone filtered` and `fill replace`.
pub fn block_matches(
    env: &Env<'_>,
    pred: &hybrid_command::BlockPredicateArg,
    pos: BlockPos,
    state: BlockState,
) -> bool {
    let name = state.block().name();
    let block_ok = match &pred.block {
        ResourceOrTag::Resource(id) => id == name,
        ResourceOrTag::Tag(tag) => {
            env.global
                .systems
                .game
                .in_tag(names::registry::BLOCK, tag, name)
        }
    };
    block_ok
        && pred
            .properties
            .iter()
            .all(|(k, v)| state.value_by_name(k) == Some(v.as_str()))
        && pred.nbt.as_ref().is_none_or(|nbt| {
            env.level.block_entity_nbt(pos).is_some_and(|actual| {
                super::nbt_ops::matches(&Tag::Compound(nbt.clone()), &Tag::Compound(actual))
            })
        })
}

/// Score holder names of an argument, `*` for all tracked holders.
fn holder_names(
    args: &Args,
    name: &str,
    source: &CommandSource,
    env: &Env<'_>,
) -> Result<Vec<String>, CommandError> {
    Ok(scores::holders(args, name, source, env, true)?
        .into_iter()
        .map(|h| h.name.into_owned())
        .collect())
}

/// `ObjectiveArgument.getObjective`.
fn objective<'a>(env: &Env<'_>, args: &'a Args, name: &str) -> Result<&'a String, CommandError> {
    scores::objective(env, args, name)
}

/// Runs a redirect modifier for one source (`RedirectModifier.apply`).
pub fn modify(
    modifier: CommandId,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<Vec<CommandSource>, CommandError> {
    let CommandId::Execute(op) = modifier else {
        return Ok(vec![source.clone()]);
    };
    let one = |s: CommandSource| Ok(vec![s]);
    match op {
        ExecuteOp::Test { condition, unless } => {
            let count = test(condition, args, source, env)?;
            Ok(if (count > 0) == unless {
                Vec::new()
            } else {
                vec![source.clone()]
            })
        }
        ExecuteOp::As => Ok(select::optional(env, source, selector(args, "targets")?)?
            .iter()
            .map(|t| with_entity(source, t))
            .collect()),
        ExecuteOp::At => Ok(located(env, source, args)?
            .iter()
            .filter_map(|t| at_entity(source, t))
            .collect()),
        ExecuteOp::Positioned => {
            let c = args.coordinates("pos").ok_or_else(|| missing("pos"))?;
            let mut out = source.clone();
            out.pos = super::exec::resolve_position(source, c);
            out.anchor = Anchor::Feet;
            one(out)
        }
        ExecuteOp::PositionedAs => Ok(located(env, source, args)?
            .iter()
            .filter_map(|t| {
                let (pos, _, _) = t.place?;
                let mut out = source.clone();
                out.pos = pos;
                Some(out)
            })
            .collect()),
        ExecuteOp::PositionedOver => {
            let Some(GameValue::Heightmap(kind)) = args.game("heightmap") else {
                return Err(missing("heightmap"));
            };
            let pos = source.pos;
            let block = BlockPos::new(floor(pos.x), 0, floor(pos.z));
            if source.world != env.world || !env.level.is_loaded(block) {
                return Err(CommandError::new("argument.pos.unloaded", vec![]));
            }
            let height = height(env, *kind, block);
            let mut out = source.clone();
            out.pos = Vec3::new(pos.x, f64::from(height), pos.z);
            one(out)
        }
        ExecuteOp::Rotated => {
            let c = args.coordinates("rot").ok_or_else(|| missing("rot"))?;
            let mut out = source.clone();
            out.rot = super::exec::resolve_rotation(source, c);
            one(out)
        }
        ExecuteOp::RotatedAs => Ok(located(env, source, args)?
            .iter()
            .filter_map(|t| {
                let (_, y, x) = t.place?;
                let mut out = source.clone();
                out.rot = (y, x);
                Some(out)
            })
            .collect()),
        ExecuteOp::Facing => {
            let c = args.coordinates("pos").ok_or_else(|| missing("pos"))?;
            let at = super::exec::resolve_position(source, c);
            one(facing(source, at))
        }
        ExecuteOp::FacingEntity => {
            let anchor = args.anchor("anchor").copied().unwrap_or(Anchor::Feet);
            Ok(located(env, source, args)?
                .iter()
                .filter_map(|t| Some(facing(source, anchor_of(t, anchor)?)))
                .collect())
        }
        ExecuteOp::Align => {
            let Some(GameValue::Swizzle(axes)) = args.game("axes") else {
                return Err(missing("axes"));
            };
            let p = source.pos;
            let mut out = source.clone();
            out.pos = Vec3::new(
                if axes.x { p.x.floor() } else { p.x },
                if axes.y { p.y.floor() } else { p.y },
                if axes.z { p.z.floor() } else { p.z },
            );
            one(out)
        }
        ExecuteOp::Anchored => {
            let mut out = source.clone();
            out.anchor = args.anchor("anchor").copied().unwrap_or(Anchor::Feet);
            one(out)
        }
        ExecuteOp::In => {
            let world = dimension(env.global, args, "dimension")?;
            let mut out = source.clone();
            if world != source.world {
                let scale = teleport_scale(env.global, source.world, world);
                out.pos = Vec3::new(source.pos.x * scale, source.pos.y, source.pos.z * scale);
                out.world = world;
            }
            one(out)
        }
        ExecuteOp::Summon => {
            let id = args.identifier("entity").ok_or_else(|| missing("entity"))?;
            let empty = hybrid_nbt::Compound::new();
            let target = summon(env, source, id, source.pos, &empty, true)?;
            one(with_entity(source, &target))
        }
        ExecuteOp::On(relation) => Ok(on_relation(relation, source, env)),
        ExecuteOp::Store { target, result } => store_modifier(target, result, args, source, env),
    }
}

/// `execute on`: the related entity of the source's entity.
fn on_relation(relation: Relation, source: &CommandSource, env: &Env<'_>) -> Vec<CommandSource> {
    // `Entity.getPassengers` and the others reach into the entity's own level: an entity of
    // another world at hand (`execute as` keeps the execution's level) is read there.
    let Some(entity) = source.entity.as_ref() else {
        return Vec::new();
    };
    let world = entity.world;
    let Some(level) = env.level_ref(world) else {
        return Vec::new();
    };
    let own = if world == env.world {
        entity.id
    } else {
        select::find_uuid(&level.entities, entity.uuid)
    };
    let Some(own) = own else {
        return Vec::new();
    };
    let related = match relation {
        // `TraceableEntity.getOwner` of item entities: the thrower.
        Relation::Origin => level
            .entities
            .item(own)
            .and_then(|i| i.thrower)
            .and_then(|u| select::find_uuid(&level.entities, u))
            .into_iter()
            .collect(),
        // `OwnableEntity.getOwner`: tamed animals.
        Relation::Owner => {
            let ents = &level.entities;
            ents.mob(own)
                .and_then(|m| m.owner)
                .and_then(|u| select::find_uuid(ents, u))
                .into_iter()
                .collect()
        }
        Relation::Leasher => level.entities.leash_holder(own).into_iter().collect(),
        // `Targeting.getTarget`.
        Relation::Target => level
            .entities
            .mob(own)
            .and_then(|m| m.target)
            .or_else(|| hybrid_game::decoration::display_target(&level.entities, own))
            .into_iter()
            .collect(),
        // `LivingEntity.getLastAttacker`.
        Relation::Attacker => {
            let ents = &level.entities;
            ents.mob(own)
                .and_then(|m| m.last_hurt_by_mob)
                .or_else(|| {
                    ents.player(own)
                        .and_then(|p| p.survival.last_hurt_by_mob)
                        .and_then(|(id, _)| id)
                })
                .or_else(|| hybrid_game::decoration::last_attacker(ents, own))
                .into_iter()
                .collect()
        }
        Relation::Vehicle => level.entities.vehicle_of(own).into_iter().collect(),
        // `getControllingPassenger`.
        Relation::Controller => {
            let ents = &level.entities;
            ents.passengers_of(own)
                .first()
                .copied()
                .filter(|&p| hybrid_game::riding::controls(ents, p, own))
                .into_iter()
                .collect()
        }
        Relation::Passengers => level.entities.passengers_of(own).to_vec(),
    };
    related
        .into_iter()
        .filter_map(|id| select::local(&level.entities, world, id))
        // An entity of another world is known by its UUID there (`SourceEntity::id`).
        .map(|mut t| {
            if world != env.world {
                t.entity = None;
            }
            with_entity(source, &t)
        })
        .collect()
}

/// `execute store`: the source with the store callback chained to its callback.
fn store_modifier(
    target: StoreTarget,
    result: bool,
    args: &Args,
    source: &CommandSource,
    env: &Env<'_>,
) -> Result<Vec<CommandSource>, CommandError> {
    let kind = match target {
        StoreTarget::Score => StoreKind::Score {
            holders: holder_names(args, "targets", source, env)?,
            objective: objective(env, args, "objective")?.clone(),
        },
        StoreTarget::BossbarValue | StoreTarget::BossbarMax => {
            let id = args.identifier("id").ok_or_else(|| missing("id"))?;
            if !env.global.systems.game.bossbar_exists(id) {
                return Err(CommandError::new(
                    "commands.bossbar.unknown",
                    vec![ErrArg::Str(id.clone())],
                ));
            }
            StoreKind::Bossbar {
                id: id.clone(),
                max: target == StoreTarget::BossbarMax,
            }
        }
        StoreTarget::Data(_, ty) => StoreKind::Data {
            target: data::target(args, "target", source, env)?.into_owned(),
            path: args
                .nbt_path("path")
                .ok_or_else(|| missing("path"))?
                .clone(),
            ty,
            scale: args.double("scale").copied().unwrap_or(1.0),
        },
    };
    let store = Callback::Store(Arc::new(Store { kind, result }));
    Ok(vec![
        source.with_callback(Callback::chain(&source.callback, &store)),
    ])
}

fn floor(v: f64) -> i32 {
    v.floor().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

/// `Level.getHeight(heightmap, x, z)`.
fn height(env: &Env<'_>, kind: HeightmapKind, pos: BlockPos) -> i32 {
    use hybrid_chunk::HeightmapKind as H;
    let kind = match kind {
        HeightmapKind::WorldSurface => H::WorldSurface,
        HeightmapKind::OceanFloor => H::OceanFloor,
        HeightmapKind::MotionBlocking => H::MotionBlocking,
        HeightmapKind::MotionBlockingNoLeaves => H::MotionBlockingNoLeaves,
    };
    let min = env.level.min_y();
    let Some(chunk) = env.level.chunks.chunk(pos.chunk()) else {
        return min;
    };
    let Some(heights) = chunk.chunk.heightmaps().get(kind) else {
        return min;
    };
    let (x, z) = (
        u32::try_from(pos.x & 15).unwrap_or(0),
        u32::try_from(pos.z & 15).unwrap_or(0),
    );
    i32::try_from(heights.get(x, z))
        .unwrap_or(0)
        .saturating_add(chunk.chunk.min_y())
}

/// `ResourceArgument.getSummonableEntityType` and `SummonCommand.createEntity`: the entity
/// loaded from `nbt` and moved to `pos`. Items, falling blocks and TNT get their kind data from
/// the NBT like their `readAdditionalSaveData`; other kinds keep what
/// [`data::apply_entity_nbt`] reads (mobs have no data of their own yet).
pub fn summon(
    env: &mut Env<'_>,
    source: &CommandSource,
    id: &str,
    pos: Vec3,
    nbt: &hybrid_nbt::Compound,
    finalize: bool,
) -> Result<Target, CommandError> {
    summon_for(
        env,
        source,
        id,
        pos,
        nbt,
        finalize,
        hybrid_abi::events::spawn_reason::COMMAND,
    )
}

/// [`summon`] for a plugin's spawn reason (`hybrid_abi::events::spawn_reason`: `COMMAND`, or
/// `PLUGIN` for `entity_spawn`); a plugin that cancels the spawn makes it fail. `finalize`:
/// mobs get `finalizeSpawn` (`/summon` without NBT).
pub fn summon_for(
    env: &mut Env<'_>,
    source: &CommandSource,
    id: &str,
    pos: Vec3,
    nbt: &hybrid_nbt::Compound,
    finalize: bool,
    reason: u32,
) -> Result<Target, CommandError> {
    let target = summon_one(env, source, id, pos, nbt, finalize, reason, None)?;
    super::data::join_team(env.global, target.uuid, nbt);
    // `EntityType.loadEntityRecursive`: the `Passengers` (each with its own `Passengers`)
    // are made at the same position and ride the entity (`startRiding(vehicle, true)`); one
    // that cannot be made is left out.
    if let (Some(Tag::List(passengers)), Some(vehicle)) = (nbt.get("Passengers"), target.entity) {
        let dimension = super::entities_cmd::dimension_of(env.global, env.world);
        for passenger in &passengers.0 {
            let Tag::Compound(tag) = passenger else {
                continue;
            };
            let Some(Tag::String(kind)) = tag.get("id") else {
                continue;
            };
            let kind = qualify(kind);
            let Ok(rider) = summon_for(env, source, &kind, pos, tag, false, reason) else {
                continue;
            };
            if let Some(rider) = rider.entity {
                super::entities_cmd::mount(env.level, env.frame, dimension, rider, vehicle);
                // `startRiding` leaves the passenger where it was made: its first `rideTick`
                // places it on the vehicle.
                if let Some(mut e) = env.level.entities.store.get_mut(rider) {
                    e.set_pos(pos);
                }
            }
        }
    }
    Ok(target)
}

/// Spawn a single item or armor stand during a player action. The action lends only
/// its level, so passengers and scoreboard membership cannot be applied here.
pub fn summon_in_level(
    level: &mut Level,
    kind: EntityTypeId,
    pos: Vec3,
    nbt: &hybrid_nbt::Compound,
) -> Option<u128> {
    if !super::exec::in_spawnable_bounds(pos)
        || nbt.get("Passengers").is_some()
        || nbt.get("Team").is_some()
    {
        return None;
    }
    let given = nbt.get_uuid("UUID");
    let id = match kind {
        ids::ITEM => {
            let (uuid, seed) = level.new_uuid_and_seed();
            let uuid = given.unwrap_or(uuid);
            if select::find_uuid(&level.entities, uuid).is_some() {
                return None;
            }
            load_plain(level, kind, uuid, pos, nbt, Some(seed)).ok()?
        }
        ids::ARMOR_STAND => load_decor(level, kind, given, pos, nbt).ok()?,
        _ => return None,
    };
    let reason = hybrid_abi::events::spawn_reason::PLUGIN;
    plugin_data(&mut level.entities, id, reason, nbt);
    if !level.spawned(id, reason, 0) {
        return None;
    }
    Some(level.entities.store.get(id)?.uuid())
}

/// Insert one finalized plugin mob with its additional spawn data.
pub fn spawn_prepared(
    env: &mut Env<'_>,
    source: &CommandSource,
    mob: hybrid_game::mob::PreparedMob,
    pos: Vec3,
    nbt: &hybrid_nbt::Compound,
) -> Result<Target, CommandError> {
    let kind = mob.data.kind.type_id().name();
    let target = summon_one(
        env,
        source,
        kind,
        pos,
        nbt,
        true,
        hybrid_abi::events::spawn_reason::PLUGIN,
        Some(mob),
    )?;
    super::data::join_team(env.global, target.uuid, nbt);
    Ok(target)
}

/// [`summon_for`] of one entity, without its passengers.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
fn summon_one(
    env: &mut Env<'_>,
    source: &CommandSource,
    id: &str,
    pos: Vec3,
    nbt: &hybrid_nbt::Compound,
    finalize: bool,
    reason: u32,
    prepared: Option<hybrid_game::mob::PreparedMob>,
) -> Result<Target, CommandError> {
    let failed = || CommandError::new("commands.summon.failed", vec![]);
    let duplicate = || CommandError::new("commands.summon.failed.uuid", vec![]);
    let kind = EntityTypeId::by_name(id)
        .filter(|k| k.info().summonable)
        .ok_or_else(|| CommandError::new("entity.not_summonable", vec![ErrArg::from(id)]))?;
    if !super::exec::in_spawnable_bounds(pos) {
        return Err(CommandError::new("commands.summon.invalidPosition", vec![]));
    }
    let path = id.strip_prefix("minecraft:").unwrap_or(id);
    if env.global.world.level.difficulty() == hybrid_game::survival::Difficulty::Peaceful
        && !hybrid_game::mob::allowed_in_peaceful(path)
    {
        return Err(CommandError::new("commands.summon.failed.peaceful", vec![]));
    }
    // Only the level of the command's world is reachable here.
    if source.world != env.world || kind == ids::PLAYER {
        return Err(failed());
    }
    // Armor stands, mannequins and mobs take their seed when their data is created.
    let mob_kind = hybrid_game::mob::Kind::by_name(id);
    let own_seed = mob_kind.is_some();
    // The seed a fresh UUID's new entity took (its own random).
    let mut fresh_seed = None;
    let mut fresh_uuid = || {
        if own_seed {
            hybrid_game::seeds::new_uuid(&env.level.seeds)
        } else {
            let (uuid, seed) = env.level.new_uuid_and_seed();
            fresh_seed = Some(seed);
            uuid
        }
    };
    let uuid = match nbt.get_uuid("UUID") {
        Some(uuid) => {
            // The entity's constructor still creates its random (and a UUID from it)
            // before the NBT replaces the UUID.
            if !own_seed {
                let _ = fresh_uuid();
            }
            uuid
        }
        None => fresh_uuid(),
    };
    if select::find_uuid(&env.level.entities, uuid).is_some() {
        return Err(duplicate());
    }
    if let Some(mob) = mob_kind.filter(|k| k.family() != hybrid_game::mob::Family::Decor) {
        // Mobs with behaviour: `finalizeSpawn` with the command reason.
        let table = env.global.systems.game.mob_spawns.get().map(Arc::as_ref);
        let difficulty = env.global.world.level.difficulty();
        let given_uuid = nbt.get_uuid("UUID").is_some();
        // `EntityType.loadEntityRecursive` before `addFreshEntity`: the spawn event and the
        // pairing see the given data.
        let mut applied = Ok(());
        let load = |level: &mut hybrid_game::level::Level, id| {
            let data = level.game_data_arc().cloned();
            plugin_data(&mut level.entities, id, reason, nbt);
            applied = load_summoned(
                &level.seeds,
                data.as_deref(),
                &mut level.entities,
                id,
                given_uuid.then_some(uuid),
                nbt,
                finalize,
            );
        };
        // The constructor's seed is the one the fresh UUID's entity took.
        let prepared = prepared.unwrap_or_else(|| {
            hybrid_game::mob::prepare_mob(
                env.level, table, mob, pos, difficulty, finalize, fresh_seed,
            )
        });
        let id = prepared.spawn(env.level, pos, reason, load);
        if !env.level.entities.store.contains(id) {
            // A plugin cancelled the spawn.
            return cancelled(made(env, kind, uuid), reason);
        }
        applied?;
        return select::local(&env.level.entities, env.world, id).ok_or_else(failed);
    }
    if mob_kind.is_some() {
        let given_uuid = nbt.get_uuid("UUID").is_some();
        let id = load_decor(env.level, kind, given_uuid.then_some(uuid), pos, nbt)?;
        return spawned(env, id, reason, nbt);
    }
    if kind == ids::LIGHTNING_BOLT {
        if !hybrid_game::lightning::may_strike(
            env.level,
            pos,
            false,
            hybrid_abi::events::lightning_cause::COMMAND,
        ) {
            return cancelled(made(env, kind, uuid), reason);
        }
        let id = hybrid_game::lightning::spawn(env.level, pos, false);
        return spawned(env, id, reason, nbt);
    }
    if kind == ids::LEASH_KNOT {
        // `snapTo` after the load (`LeashFenceKnotEntity.setPos`): on the block that holds the
        // position, whatever the NBT's `block_pos` said.
        let block = hybrid_base::BlockPos::containing(pos.x, pos.y, pos.z);
        let network_ids = Arc::clone(env.level.network_ids_arc());
        let entities = &mut env.level.entities;
        let id = hybrid_game::mob::new_knot(entities, &network_ids, block, uuid);
        return spawned(env, id, reason, nbt);
    }
    if kind != ids::ITEM
        && kind != ids::FALLING_BLOCK
        && kind != ids::TNT
        && hybrid_game::entities::Entities::has_kind_store(kind)
    {
        return summon_with_data(env, kind, uuid, pos, nbt, fresh_seed, reason);
    }
    let id = load_plain(env.level, kind, uuid, pos, nbt, fresh_seed)?;
    spawned(env, id, reason, nbt)
}

/// `Entity.load` of the data given to `/summon` on a mob just made (with `finalizeSpawn`
/// when `finalize`): its `UUID` (`uuid`) replaces the constructor's, the given tags go on top
/// of what the mob has (like `data merge`).
fn load_summoned(
    seeds: &hybrid_game::seeds::Seeds,
    game_data: Option<&hybrid_gamedata::GameData>,
    entities: &mut hybrid_game::entities::Entities,
    id: hybrid_world::entity::EntityId,
    uuid: Option<u128>,
    nbt: &hybrid_nbt::Compound,
    finalize: bool,
) -> Result<(), CommandError> {
    if let Some(uuid) = uuid {
        entities.store.set_uuid(id, uuid);
    }
    let mut loaded = data::entity_nbt(game_data, entities, id).unwrap_or_default();
    // Without `Health` the mob has its full health.
    if !finalize {
        loaded.remove("Health");
    }
    // Only a given `Brain` makes a new brain (`readAdditionalSaveData`): the saved one would
    // draw the sensor delays again.
    loaded.remove("Brain");
    // Only the given `attributes` become instances (`AttributeMap.load`): the saved list
    // holds every attribute the kind writes, which would all count as given and go out
    // with the mob's pairing.
    loaded.remove("attributes");
    // `Bat.readAdditionalSaveData` reads a missing `BatFlags` as 0: a summoned bat flies
    // unless the given data says it rests, though its constructor made it rest.
    loaded.remove("BatFlags");
    super::data_cmd::merge_compound(&mut loaded, nbt);
    loaded.remove("Pos");
    data::apply_entity_nbt(seeds, game_data, entities, id, &loaded)
}

/// [`summon_one`] of an armor stand or mannequin; `uuid` is the given one, else the entity
/// draws its own.
fn load_decor(
    level: &mut Level,
    kind: EntityTypeId,
    uuid: Option<u128>,
    pos: Vec3,
    nbt: &hybrid_nbt::Compound,
) -> Result<EntityId, CommandError> {
    let failed = || CommandError::new("commands.summon.failed", vec![]);
    // Armor stands and mannequins are no `Mob`: loaded without `finalizeSpawn`.
    let mut full = nbt.clone();
    full.insert("id", kind.name());
    full.insert(
        "Pos",
        hybrid_nbt::List(vec![
            Tag::Double(pos.x),
            Tag::Double(pos.y),
            Tag::Double(pos.z),
        ]),
    );
    // The constructor takes the entity's seed, then its UUID from it (`createInsecureUUID`);
    // the load replaces a given one.
    let seed = hybrid_game::seeds::new_entity_seed(&level.seeds);
    let uuid = uuid.unwrap_or_else(|| level.seeds.uuid());
    if select::find_uuid(&level.entities, uuid).is_some() {
        return Err(CommandError::new("commands.summon.failed.uuid", vec![]));
    }
    full.insert("UUID", Tag::uuid(uuid));
    let loaded = hybrid_game::mob::load_mob(&full, seed).ok_or_else(failed)?;
    let network_ids = Arc::clone(level.network_ids_arc());
    let id = hybrid_game::mob::spawn(
        &mut level.entities,
        &network_ids,
        loaded.uuid,
        loaded.pos,
        loaded.rot,
        loaded.data,
    );
    let tags: Vec<String> = match nbt.get("Tags") {
        Some(Tag::List(l)) => {
            l.0.iter()
                .filter_map(|t| t.as_str().map(str::to_owned))
                .collect()
        }
        _ => Vec::new(),
    };
    if let Some(mut e) = level.entities.store.get_mut(id) {
        e.set_velocity(loaded.velocity);
    }
    level.entities.set_tags(id, tags);
    hybrid_game::mob::load_base(&mut level.entities, id, &full, true);
    Ok(id)
}

/// [`summon_one`] of the other kinds with data of their own.
fn summon_with_data(
    env: &mut Env<'_>,
    kind: EntityTypeId,
    uuid: u128,
    pos: Vec3,
    nbt: &hybrid_nbt::Compound,
    fresh_seed: Option<i64>,
    reason: u32,
) -> Result<Target, CommandError> {
    let failed = || CommandError::new("commands.summon.failed", vec![]);
    // `EntityType.loadEntityRecursive` of the kinds with data: the NBT with the command's
    // type, position and UUID.
    let mut full = nbt.clone();
    full.insert("id", kind.name());
    full.insert(
        "Pos",
        hybrid_nbt::List(vec![
            Tag::Double(pos.x),
            Tag::Double(pos.y),
            Tag::Double(pos.z),
        ]),
    );
    full.insert("UUID", Tag::uuid(uuid));
    // A projectile's or decoration's own random starts from the seed its constructor took.
    let seed = fresh_seed.filter(|_| {
        hybrid_game::mob::is_arrow_kind(kind)
            || hybrid_game::mob::is_missile_kind(kind)
            || hybrid_game::decoration::is_decor_kind(kind)
    });
    let loaded = if reason == hybrid_abi::events::spawn_reason::PLUGIN
        && matches!(
            kind,
            ids::BLOCK_DISPLAY | ids::ITEM_DISPLAY | ids::TEXT_DISPLAY
        )
        && nbt.get("Passengers").is_none()
    {
        env.level.load_plugin_display(full, seed)
    } else {
        env.level.load_entity_seeded(full, seed)
    };
    if !loaded {
        return Err(failed());
    }
    let entities = &mut env.level.entities;
    let id = entities.store.last_row().ok_or_else(failed)?;
    if entities.store.get(id).is_none_or(|e| e.uuid() != uuid) {
        return Err(failed());
    }
    // The orb's own random: the seed its constructor took.
    if let (Some(seed), Some(orb)) = (fresh_seed, entities.experience_orb_mut(id)) {
        orb.random_state = hybrid_base::random::LegacyRandom::new(seed).state();
    }
    spawned(env, id, reason, nbt)
}

/// [`summon_one`] of items, falling blocks, TNT and the kinds without data.
fn load_plain(
    level: &mut Level,
    kind: EntityTypeId,
    uuid: u128,
    pos: Vec3,
    nbt: &hybrid_nbt::Compound,
    fresh_seed: Option<i64>,
) -> Result<EntityId, CommandError> {
    use hybrid_game::entities::{FallingBlockData, PrimedTntData};
    let level_data = level.game_data_arc().cloned();
    let seeds = level.seeds.clone();
    let duplicate = || CommandError::new("commands.summon.failed.uuid", vec![]);
    let short = |key: &str, default: i32| {
        nbt.get(key)
            .and_then(Tag::as_i64)
            .and_then(|v| i16::try_from(v).ok())
            .map_or(default, i32::from)
    };
    // `BlockState.CODEC`: a block id or `{id, properties}` (`{Name, Properties}` too).
    let block_state = |key: &str, default: BlockState| {
        nbt.get(key)
            .and_then(hybrid_game::level::read_state_codec)
            .unwrap_or(default)
    };
    // The level's allocator (the server's shared one).
    let network_id = level.network_ids_arc().next();
    let new = NewEntity::new(kind, network_id, uuid, pos);
    let entities = &mut level.entities;
    let id = if kind == ids::ITEM {
        let stack = match nbt.get("Item") {
            Some(Tag::Compound(c)) => hybrid_game::inventory::stack_from_nbt(c),
            _ => hybrid_protocol::item::ItemStack::EMPTY,
        };
        // An item entity without an item discards itself while loading, and
        // `tryAddFreshEntityWithPassengers` refuses removed entities.
        if stack.is_empty() {
            return Err(duplicate());
        }
        let short = |name: &str, default: i16| {
            nbt.get(name)
                .and_then(Tag::as_i64)
                .map_or(default, |v| v as i16)
        };
        let mut data = hybrid_game::item_entity::ItemData::new(
            stack,
            short("PickupDelay", 0),
            None,
            hybrid_game::item_entity::loaded_random(
                fresh_seed.unwrap_or_else(|| seeds.entity_seed()),
            ),
        );
        data.age = short("Age", 0);
        data.health = short("Health", 5);
        data.fire_ticks = i32::from(short("Fire", 0)).max(0);
        entities.spawn_item(network_id, uuid, pos, Vec3::new(0.0, 0.0, 0.0), 0.0, data)
    } else if kind == ids::FALLING_BLOCK {
        let mut data = FallingBlockData::new(
            block_state("BlockState", hybrid_data::block::ids::SAND.default_state()),
            nbt.get_bool_or("DropItem", true),
            BlockPos::new(0, 0, 0),
            // The seed the fresh UUID's entity took: one draw of the seed stream per entity.
            fresh_seed.unwrap_or_else(|| seeds.entity_seed()),
        );
        data.time = nbt
            .get("Time")
            .and_then(Tag::as_i64)
            .and_then(|v| i32::try_from(v).ok())
            .unwrap_or(0);
        data.hurt_entities = nbt.get_bool("HurtEntities").unwrap_or_else(|| {
            hybrid_game::block::is_anvil(level_data.as_deref(), data.state.block())
        });
        if let Some(Tag::Float(v)) = nbt.get("FallHurtAmount") {
            data.fall_hurt_amount = *v;
        }
        if let Some(v) = nbt.get("FallHurtMax").and_then(Tag::as_i64) {
            data.fall_hurt_max = i32::try_from(v).unwrap_or(40);
        }
        data.cancel_drop = nbt.get_bool_or("CancelDrop", false);
        if let Some(Tag::Compound(c)) = nbt.get("TileEntityData") {
            *data.block_data = Some(Box::new(c.clone()));
        }
        entities.spawn_falling_block(new, data)
    } else if kind == ids::TNT {
        let power = match nbt.get("explosion_power") {
            Some(Tag::Float(v)) => v.clamp(0.0, 128.0),
            _ => 4.0,
        };
        let data = PrimedTntData {
            fuse: short("fuse", 80),
            state: block_state("block_state", hybrid_data::block::ids::TNT.default_state()),
            owner: None,
            explosion_power: power,
            fluid_tracked: false,
            fall_distance: match nbt.get("fall_distance") {
                Some(Tag::Double(v)) => *v,
                _ => 0.0,
            },
            stuck: hybrid_base::Vec3::ZERO,
            used_portal: false,
            tick_count: 0,
        };
        entities.spawn_primed_tnt(new, data)
    } else {
        entities.store.spawn(new, |_| 0)
    };
    // `snapTo(pos)` after loading: the position is the command's, the rest the NBT's.
    let mut loaded = nbt.clone();
    loaded.remove("Pos");
    data::apply_entity_nbt(&seeds, level_data.as_deref(), entities, id, &loaded)?;
    Ok(id)
}

fn plugin_data(
    entities: &mut hybrid_game::entities::Entities,
    id: hybrid_world::entity::EntityId,
    reason: u32,
    nbt: &hybrid_nbt::Compound,
) {
    if reason != hybrid_abi::events::spawn_reason::PLUGIN {
        return;
    }
    if nbt.get_bool_or("Hybrid.HiddenByDefault", false)
        && let Some(mut entity) = entities.store.get_mut(id)
    {
        entity.set_flags(hybrid_world::entity::EntityFlags::HIDDEN_BY_DEFAULT, true);
    }
    if !nbt.get_bool_or("Bukkit.persist", true) {
        entities.change_paper(id, |state| state.saved = false);
    }
    if let Some(Tag::Compound(data)) = nbt.get(hybrid_game::entities::PERSISTENT_DATA) {
        entities.set_persistent_data(id, Some(data.clone()));
    }
}

/// The spawn event of a summoned entity (`tryAddFreshEntityWithPassengers`) and the entity.
fn spawned(
    env: &mut Env<'_>,
    id: hybrid_world::entity::EntityId,
    reason: u32,
    nbt: &hybrid_nbt::Compound,
) -> Result<Target, CommandError> {
    plugin_data(&mut env.level.entities, id, reason, nbt);
    let failed = || CommandError::new("commands.summon.failed", vec![]);
    // Only commands report the original target on cancellation.
    let made = if reason == hybrid_abi::events::spawn_reason::COMMAND {
        Some(select::local(&env.level.entities, env.world, id).ok_or_else(failed)?)
    } else {
        None
    };
    if env.level.spawned(id, reason, 0) {
        return select::local(&env.level.entities, env.world, id).ok_or_else(failed);
    }
    cancelled(made.ok_or_else(failed)?, reason)
}

/// A summoned entity whose spawn a plugin cancelled: Paper's `tryAddFreshEntityWithPassengers`
/// still counts it as added, so `/summon` reports the entity it made (no longer in the world);
/// a plugin's own spawn fails.
fn cancelled(made: Target, reason: u32) -> Result<Target, CommandError> {
    if reason != hybrid_abi::events::spawn_reason::COMMAND {
        return Err(CommandError::new("commands.summon.failed", vec![]));
    }
    Ok(Target {
        entity: None,
        place: None,
        ..made
    })
}

/// The entity `/summon` made of `kind` before its spawn was cancelled, for [`cancelled`].
fn made(env: &Env<'_>, kind: EntityTypeId, uuid: u128) -> Target {
    Target {
        uuid,
        name: select::type_name(kind),
        world: env.world,
        entity: None,
        place: None,
        game_mode: hybrid_config::GameMode::Survival,
        kind,
        custom: None,
        type_key: None,
    }
}

/// A condition's count: 1/0 for the boolean conditions, the number of matches for `entity`,
/// `data`, `blocks` and `items` (`CommandPredicate`, `CommandNumericPredicate`).
pub(super) fn test(
    condition: ExecuteCondition,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let count = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
    Ok(match condition {
        ExecuteCondition::Block => {
            let pos = loaded_block_pos(args, "pos", source, env)?;
            let Some(GameValue::BlockPredicate(pred)) = args.game("block") else {
                return Err(missing("block"));
            };
            i32::from(block_matches(env, pred, pos, env.level.block(pos)))
        }
        ExecuteCondition::Biome => {
            let pos = loaded_block_pos(args, "pos", source, env)?;
            let biome = env.level.biome(pos);
            let registries = &env.global.world.registries;
            let biomes = registries.get(names::registry::WORLDGEN_BIOME);
            let name = biomes
                .and_then(|b| b.get(usize::from(biome)))
                .cloned()
                .unwrap_or_default();
            let Some(GameValue::ResourceOrTag(pred)) = args.game("biome") else {
                return Err(missing("biome"));
            };
            i32::from(match pred {
                ResourceOrTag::Resource(id) => *id == name,
                ResourceOrTag::Tag(tag) => {
                    env.global
                        .systems
                        .game
                        .in_tag(names::registry::WORLDGEN_BIOME, tag, &name)
                }
            })
        }
        ExecuteCondition::Loaded => {
            let c = args.coordinates("pos").ok_or_else(|| missing("pos"))?;
            let pos = data::block_pos(source, c);
            if !env.level.in_height(pos.y) {
                return Err(CommandError::new("argument.pos.outofworld", vec![]));
            }
            let loaded = source.world == env.world
                && env.level.is_loaded(pos)
                && env.level.chunks.is_entity_ticking_loaded(pos.chunk());
            i32::from(loaded)
        }
        ExecuteCondition::Dimension => {
            i32::from(dimension(env.global, args, "dimension")? == source.world)
        }
        ExecuteCondition::Score(op) => {
            let board_check = |holder: &str, objective: &str| {
                env.global
                    .systems
                    .game
                    .scoreboard()
                    .score(holder, objective)
                    .map(|s| s.value)
            };
            let target = scores::single_holder(args, "target", source, env)?;
            let target_objective = objective(env, args, "targetObjective")?;
            let other = scores::single_holder(args, "source", source, env)?;
            let source_objective = objective(env, args, "sourceObjective")?;
            let a = board_check(&target, target_objective);
            let b = board_check(&other, source_objective);
            i32::from(match (a, b) {
                (Some(a), Some(b)) => match op {
                    CompareOp::Eq => a == b,
                    CompareOp::Lt => a < b,
                    CompareOp::Le => a <= b,
                    CompareOp::Gt => a > b,
                    CompareOp::Ge => a >= b,
                },
                _ => false,
            })
        }
        ExecuteCondition::ScoreMatches => {
            let target = scores::single_holder(args, "target", source, env)?;
            let target_objective = objective(env, args, "targetObjective")?;
            let range = args.int_range("range").ok_or_else(|| missing("range"))?;
            let value = env
                .global
                .systems
                .game
                .scoreboard()
                .score(&target, target_objective)
                .map(|s| s.value);
            i32::from(value.is_some_and(|v| range.matches(v)))
        }
        ExecuteCondition::Blocks(masked) => regions(args, source, env, masked)?.unwrap_or(0),
        ExecuteCondition::Entity => count(select::count(env, source, selector(args, "entities")?)?),
        // `checkCustomPredicate` with the level's random.
        ExecuteCondition::Predicate => {
            let predicate = super::loot_cmd::resource_or_inline(args, "predicate")?;
            let this = source
                .entity
                .as_ref()
                .filter(|e| e.world == env.world)
                .and_then(|e| e.id);
            let level = &mut *env.level;
            let weather = (level.is_raining(), level.is_thundering());
            let mut random = level.lend_random();
            let result = super::loot_cmd::test_predicate(
                level.game_data(),
                &level.entities,
                Some(&*level),
                env.global,
                env.frame.loot(),
                this,
                source.pos,
                weather,
                (predicate.0.as_deref(), predicate.1.as_ref()),
                &mut random,
            );
            level.restore_random(random);
            i32::from(
                result.map_err(|e| CommandError::new("command.exception", vec![ErrArg::Str(e)]))?,
            )
        }
        ExecuteCondition::Stopwatch => {
            let id = args.identifier("id").ok_or_else(|| missing("id"))?;
            let range = args.float_range("range").ok_or_else(|| missing("range"))?;
            let elapsed = env
                .global
                .systems
                .game
                .stopwatch_seconds(id)
                .ok_or_else(|| {
                    CommandError::new(
                        "commands.stopwatch.does_not_exist",
                        vec![ErrArg::Str(id.clone())],
                    )
                })?;
            i32::from(range.matches(elapsed))
        }
        ExecuteCondition::Data(_) => {
            let target = data::target(args, "source", source, env)?;
            let path = args.nbt_path("path").ok_or_else(|| missing("path"))?;
            count(data::count_path(&target, path, env).unwrap_or(0))
        }
        // `countItems`: the count of the matching stacks.
        ExecuteCondition::Items(kind) => {
            let stacks = super::items::selected_stacks(kind == DataKind::Block, args, source, env)?;
            let accepted = super::items::accepted_items_of(args, "item_predicate", env)?;
            stacks
                .iter()
                .filter(|s| accepted.matches(env.level.game_data(), s))
                .map(|s| s.count)
                .sum()
        }
        // `countSlots`: the number of selected slots.
        ExecuteCondition::Slots(kind) => {
            count(super::items::selected_stacks(kind == DataKind::Block, args, source, env)?.len())
        }
    })
}

/// `checkRegions`: the number of compared blocks, `None` when a block differs.
fn regions(
    args: &Args,
    source: &CommandSource,
    env: &Env<'_>,
    masked: bool,
) -> Result<Option<i32>, CommandError> {
    let start = loaded_block_pos(args, "start", source, env)?;
    let end = loaded_block_pos(args, "end", source, env)?;
    let dest = loaded_block_pos(args, "destination", source, env)?;
    let (min, max) = (
        BlockPos::new(start.x.min(end.x), start.y.min(end.y), start.z.min(end.z)),
        BlockPos::new(start.x.max(end.x), start.y.max(end.y), start.z.max(end.z)),
    );
    let span = |a: i32, b: i32| i64::from(b) - i64::from(a) + 1;
    let area = span(min.x, max.x)
        .saturating_mul(span(min.y, max.y))
        .saturating_mul(span(min.z, max.z));
    if area > 32768 {
        return Err(CommandError::new(
            "commands.execute.blocks.toobig",
            vec![ErrArg::Int(32768), ErrArg::Long(area)],
        ));
    }
    let offset = (
        dest.x.saturating_sub(min.x),
        dest.y.saturating_sub(min.y),
        dest.z.saturating_sub(min.z),
    );
    let mut count = 0i32;
    for z in min.z..=max.z {
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                let from = env.level.block(BlockPos::new(x, y, z));
                if masked && from.is_air() {
                    continue;
                }
                let to = env.level.block(BlockPos::new(
                    x.saturating_add(offset.0),
                    y.saturating_add(offset.1),
                    z.saturating_add(offset.2),
                ));
                if from != to {
                    return Ok(None);
                }
                count = count.saturating_add(1);
            }
        }
    }
    Ok(Some(count))
}

/// A condition as the last command of a chain: the pass message and its count, or the
/// failure (`addConditional`'s `executes`, `addIfBlocksConditional`).
pub fn run_condition(
    condition: ExecuteCondition,
    unless: bool,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let counted = matches!(
        condition,
        ExecuteCondition::Entity
            | ExecuteCondition::Data(_)
            | ExecuteCondition::Items(_)
            | ExecuteCondition::Slots(_)
    );
    let fail = || CommandError::new("commands.execute.conditional.fail", vec![]);
    let pass = |source: &CommandSource, env: &Env<'_>| {
        source.send_success(
            env.global,
            Component::translatable("commands.execute.conditional.pass", vec![]),
            false,
        );
    };
    if let ExecuteCondition::Blocks(masked) = condition {
        let found = regions(args, source, env, masked)?;
        return match (found, unless) {
            (Some(count), false) => {
                pass_count(source, env, count);
                Ok(count)
            }
            (None, false) => Err(fail()),
            (Some(count), true) => Err(fail_count(count)),
            (None, true) => {
                pass(source, env);
                Ok(1)
            }
        };
    }
    let count = test(condition, args, source, env)?;
    if !counted {
        return if (count > 0) == unless {
            Err(fail())
        } else {
            pass(source, env);
            Ok(1)
        };
    }
    match (count > 0, unless) {
        (true, false) => {
            pass_count(source, env, count);
            Ok(count)
        }
        (false, false) => Err(fail()),
        (false, true) => {
            pass(source, env);
            Ok(1)
        }
        (true, true) => Err(fail_count(count)),
    }
}

fn pass_count(source: &CommandSource, env: &Env<'_>, count: i32) {
    source.send_success(
        env.global,
        Component::translatable_args(
            "commands.execute.conditional.pass_count",
            vec![Arg::Int(count)],
        ),
        false,
    );
}

fn fail_count(count: i32) -> CommandError {
    CommandError::new(
        "commands.execute.conditional.fail_count",
        vec![ErrArg::Int(count)],
    )
}
