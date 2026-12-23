//! Worlds 2.7: Paper's void damage settings and the block entity counts of a world, where
//! lightning strikes, and the plugin data of a world (`BukkitValues` of `level.dat`) and of
//! its chunks (`ChunkBukkitValues`).

use hybrid_abi::worlds::{data_scope, world_prop};
use hybrid_abi::{BlockPos, Value};
use hybrid_base::ChunkPos;
use hybrid_data::names;
use hybrid_game::level::Level;
use hybrid_nbt::read::Budget;
use hybrid_nbt::{Compound, Tag};
use hybrid_plugin_host::api::{Error, Result};

use super::entity_gaps::{boolean, flag, float, int};
use super::{PluginWorld, ReadWorld};
use crate::PluginFrame;

/// `level.dat` key of the overworld's plugin data (Paper's).
const WORLD_KEY: &str = "BukkitValues";
/// `level.dat` key of the other worlds' plugin data, by dimension.
const OTHER_WORLDS_KEY: &str = "HybridBukkitValues";
/// The chunk tag of a chunk's plugin data (Paper's).
const CHUNK_KEY: &str = "ChunkBukkitValues";

fn invalid() -> Error {
    Error::invalid("no such world property")
}

/// The rain or thunder flag of `prop` ([`world_prop::RAINING`], [`world_prop::THUNDERING`]);
/// `None` for other properties.
pub(super) fn weather_flag(
    weather: &hybrid_game::survival::WeatherData,
    prop: u32,
) -> Option<Value> {
    match prop {
        world_prop::RAINING => Some(flag(weather.raining)),
        world_prop::THUNDERING => Some(flag(weather.thundering)),
        _ => None,
    }
}

/// A property of the world.
pub(super) fn get(w: &impl ReadWorld, prop: u32) -> Result<Value> {
    let level = w.level()?;
    let v = level.settings.void_damage;
    Ok(match prop {
        world_prop::VOID_DAMAGE => flag(v.enabled),
        world_prop::VOID_DAMAGE_AMOUNT => float(f64::from(v.amount)),
        world_prop::VOID_DAMAGE_OFFSET => float(v.offset),
        world_prop::BLOCK_ENTITIES => {
            int(i64::try_from(level.block_entities.len()).unwrap_or(i64::MAX))
        }
        world_prop::TICKING_BLOCK_ENTITIES => {
            int(i64::try_from(level.block_entities.ticking()).unwrap_or(i64::MAX))
        }
        // Kept with the world's players and the server, which a view while the world ticks
        // does not reach.
        world_prop::HARDCORE
        | world_prop::DIFFICULTY
        | world_prop::RAINING
        | world_prop::THUNDERING
        | world_prop::MAX_TNT_PER_TICK => return Err(Error::wrong_owner()),
        _ => return Err(invalid()),
    })
}

fn number(v: &Value) -> Result<f64> {
    let n = match v.tag {
        hybrid_abi::value_tag::FLOAT => v.f,
        #[allow(
            clippy::cast_precision_loss,
            reason = "plugin settings are small numbers"
        )]
        hybrid_abi::value_tag::INT | hybrid_abi::value_tag::BOOL => v.i as f64,
        _ => return Err(Error::invalid("not a number")),
    };
    if n.is_finite() {
        Ok(n)
    } else {
        Err(Error::invalid("not finite"))
    }
}

/// [`world_prop::MAX_TNT_PER_TICK`] of a limit: 0 for none.
pub(super) fn tnt_limit(limit: Option<u32>) -> Value {
    int(limit.map_or(0, i64::from))
}

/// The limit a [`world_prop::MAX_TNT_PER_TICK`] value sets: 0 is none.
fn parse_tnt_limit(value: &Value) -> Result<Option<u32>> {
    let n = number(value)?;
    if n < 0.0 || n.fract() != 0.0 {
        return Err(Error::invalid("not a TNT limit"));
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a whole number from 0, saturating"
    )]
    let n = n.min(f64::from(u32::MAX)) as u32;
    Ok((n > 0).then_some(n))
}

/// Sets the world's rain or thunder flag (`prop` is [`world_prop::RAINING`] or
/// [`world_prop::THUNDERING`]) as Paper's `setStorm` and `setThundering`: the flag's duration and
/// the clear weather's start at 0, the other flag stays.
pub(super) fn set_weather_flag(
    weather: &mut hybrid_game::survival::WeatherData,
    prop: u32,
    value: &Value,
) -> Result<()> {
    let on = boolean(value).map_err(|_| Error::invalid("not a boolean"))?;
    if prop == world_prop::RAINING {
        weather.raining = on;
        weather.rain_time = 0;
    } else {
        weather.thundering = on;
        weather.thunder_time = 0;
    }
    weather.clear_weather_time = 0;
    Ok(())
}

/// Sets a property of the world.
pub(super) fn set(w: &mut PluginWorld<'_>, prop: u32, value: &Value) -> Result<()> {
    if prop == world_prop::HARDCORE {
        return super::world_queries::set_hardcore(w, value);
    }
    if prop == world_prop::DIFFICULTY {
        return set_difficulty(w, value);
    }
    if matches!(prop, world_prop::RAINING | world_prop::THUNDERING) {
        return set_weather_flag(&mut w.0.level().values.weather(), prop, value);
    }
    if prop == world_prop::MAX_TNT_PER_TICK {
        let limit = parse_tnt_limit(value)?;
        w.0.mobs_mut().set_max_tnt_per_tick(limit);
        return Ok(());
    }
    let mut v = w.0.level().settings.void_damage;
    match prop {
        world_prop::VOID_DAMAGE => {
            v.enabled = boolean(value).map_err(|_| Error::invalid("not a boolean"))?;
        }
        world_prop::VOID_DAMAGE_AMOUNT => {
            #[allow(clippy::cast_possible_truncation, reason = "Paper keeps a float")]
            let amount = number(value)? as f32;
            v.amount = amount;
        }
        world_prop::VOID_DAMAGE_OFFSET => v.offset = number(value)?,
        _ => return Err(invalid()),
    }
    w.0.level_mut().settings.void_damage = v;
    w.0.set_void_damage(v);
    Ok(())
}

/// Bukkit's `World.setDifficulty` (`MinecraftServer.setDifficulty` without a command): the
/// difficulty, sent to the players, with `DIFFICULTY_CHANGE` of this world.
fn set_difficulty(w: &mut PluginWorld<'_>, value: &Value) -> Result<()> {
    let id = number(value)?;
    if !(0.0..=3.0).contains(&id) || id.fract() != 0.0 {
        return Err(Error::invalid("not a difficulty"));
    }
    #[allow(clippy::cast_possible_truncation, reason = "checked to be 0 to 3")]
    let difficulty = hybrid_game::survival::Difficulty::from_id(id as i32);
    let global = w.1;
    let values = std::sync::Arc::clone(&w.0.level().values);
    let previous = values.difficulty();
    if previous == difficulty {
        return Ok(());
    }
    let parts = global.parts();
    parts.world.level.set_difficulty(&values, difficulty);
    hybrid_command_exec::world_sync::broadcast_difficulty(&parts, w.0.id());
    if global
        .plugin()
        .plugins
        .wants(hybrid_abi::events::event::DIFFICULTY_CHANGE)
    {
        let mut ev = hybrid_game::hooks::Event {
            value: i64::from(difficulty.id()),
            extra: i64::from(previous.id()),
            ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::DifficultyChange)
        };
        crate::fire_detached(global.plugin(), global.parts().world, w.0.id(), &mut ev);
    }
    Ok(())
}

/// `findLightningTargetAround` or, with `rod_only`, `findLightningRod`.
pub(super) fn lightning_target(w: &mut PluginWorld<'_>, pos: BlockPos, rod_only: bool) -> Value {
    let level = w.0.level_mut();
    let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
    if rod_only {
        return lightning_rod(level, pos);
    }
    target_value(Some(hybrid_game::lightning::find_target_around(level, at)))
}

/// `findLightningRod`: the point above the closest rod. A read: a view serves it, unlike
/// [`lightning_target`] without `rod_only`, which may draw from the level's random.
pub(super) fn lightning_rod(level: &Level, pos: BlockPos) -> Value {
    let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
    target_value(
        hybrid_game::lightning::find_lightning_rod(level, at)
            .map(|p| hybrid_base::BlockPos::new(p.x, p.y.saturating_add(1), p.z)),
    )
}

fn target_value(hit: Option<hybrid_base::BlockPos>) -> Value {
    hit.map_or_else(
        || Value {
            tag: hybrid_abi::value_tag::NONE,
            ..flag(false)
        },
        |p| Value {
            tag: hybrid_abi::value_tag::VEC3,
            v: hybrid_abi::Vec3 {
                x: f64::from(p.x),
                y: f64::from(p.y),
                z: f64::from(p.z),
            },
            ..flag(false)
        },
    )
}

/// `findRespawnAndUseSpawnBlock` for the respawn point `at` without using an anchor charge.
pub(super) fn respawn_position(
    level: &mut Level,
    world: hybrid_abi::WorldHandle,
    at: &hybrid_abi::Location,
    forced: bool,
) -> Result<hybrid_abi::Location> {
    let config = respawn_config(at, forced)?;
    let found = hybrid_game::survival::find_respawn_and_use_spawn_block(level, &config, false);
    respawn_location(world, found)
}

/// [`respawn_position`] on a level lent read-only: it reads the loaded chunks as the search
/// would, and needs the world (`WRONG_OWNER`) when it would load one.
pub(super) fn respawn_position_loaded(
    level: &Level,
    world: hybrid_abi::WorldHandle,
    at: &hybrid_abi::Location,
    forced: bool,
) -> Result<hybrid_abi::Location> {
    let config = respawn_config(at, forced)?;
    if !hybrid_game::survival::respawn_chunks_loaded(level, config.pos) {
        return Err(Error::wrong_owner());
    }
    respawn_location(world, hybrid_game::survival::find_respawn(level, &config))
}

fn respawn_config(
    at: &hybrid_abi::Location,
    forced: bool,
) -> Result<hybrid_game::survival::RespawnConfig> {
    let finite = [
        at.pos.x,
        at.pos.y,
        at.pos.z,
        f64::from(at.yaw),
        f64::from(at.pitch),
    ];
    if !finite.iter().all(|v| v.is_finite()) {
        return Err(Error::invalid("the respawn point is not finite"));
    }
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a block coordinate, Java's (int) floor"
    )]
    let block = |v: f64| v.floor() as i32;
    Ok(hybrid_game::survival::RespawnConfig {
        dimension: String::new(),
        pos: hybrid_base::BlockPos::new(block(at.pos.x), block(at.pos.y), block(at.pos.z)),
        yaw: at.yaw,
        pitch: at.pitch,
        forced,
    })
}

fn respawn_location(
    world: hybrid_abi::WorldHandle,
    found: Option<(hybrid_base::Vec3, f32, f32)>,
) -> Result<hybrid_abi::Location> {
    found
        .map(|(p, yaw, pitch)| hybrid_abi::Location {
            world,
            pos: hybrid_abi::Vec3 {
                x: p.x,
                y: p.y,
                z: p.z,
            },
            yaw,
            pitch,
        })
        .ok_or_else(|| Error::not_found("no usable respawn block there"))
}

/// The stored tags of a loaded chunk besides those the game decodes.
fn chunk_tags(level: &Level, x: i32, z: i32) -> Result<Compound> {
    let chunk = level
        .chunks
        .chunk(ChunkPos::new(x, z))
        .ok_or_else(|| Error::not_found("the chunk is not loaded"))?;
    let Some(bytes) = chunk.extra.clone() else {
        return Ok(Compound::new());
    };
    match hybrid_nbt::read::read_network(&mut &bytes[..], &mut Budget::record(bytes.len())) {
        Ok(Some(Tag::Compound(c))) => Ok(c),
        _ => Ok(Compound::new()),
    }
}

fn named(c: &Compound) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    hybrid_nbt::write::write_named("", c, &mut out)
        .map_err(|_| Error::invalid("the data cannot be written"))?;
    Ok(out)
}

/// The world's plugin data in `level.dat`.
fn world_data(global: &dyn PluginFrame, dimension: &str) -> Option<Compound> {
    if dimension == names::dimension::OVERWORLD {
        return global
            .parts()
            .world
            .level
            .legacy(WORLD_KEY)
            .and_then(|t| t.as_compound().cloned());
    }
    global
        .parts()
        .world
        .level
        .legacy(OTHER_WORLDS_KEY)
        .and_then(|t| {
            t.as_compound()
                .and_then(|c| c.get(dimension))
                .and_then(Tag::as_compound)
                .cloned()
        })
}

/// The plugin data of the world (`global` needed) or a loaded chunk.
pub(super) fn plugin_data(
    level: &Level,
    global: Option<&dyn PluginFrame>,
    scope: u32,
    x: i32,
    z: i32,
) -> Result<Vec<u8>> {
    let data = match scope {
        data_scope::WORLD => {
            let global = global.ok_or_else(Error::wrong_owner)?;
            world_data(global, &level.settings.dimension)
        }
        data_scope::CHUNK => chunk_tags(level, x, z)?
            .get(CHUNK_KEY)
            .and_then(Tag::as_compound)
            .cloned(),
        _ => return Err(Error::invalid("no such data scope")),
    };
    match data {
        Some(c) if !c.is_empty() => named(&c),
        _ => Ok(Vec::new()),
    }
}

/// Replaces the plugin data of the world (`global` needed) or a loaded chunk.
pub(super) fn set_plugin_data(
    w: &mut impl super::ChunkDataWrite,
    scope: u32,
    x: i32,
    z: i32,
    nbt: &[u8],
) -> Result<()> {
    let data = if nbt.is_empty() {
        Compound::new()
    } else {
        hybrid_nbt::read::read_named(&mut &nbt[..], &mut Budget::record(nbt.len()))
            .map_err(|_| Error::invalid("the data is no named compound"))?
    };
    let value = (!data.is_empty()).then_some(Tag::Compound(data));
    match scope {
        data_scope::WORLD => {
            let dimension = w.level()?.settings.dimension.clone();
            let global = w.global().ok_or_else(Error::wrong_owner)?;
            let level = &global.parts().world.level;
            if dimension == names::dimension::OVERWORLD {
                level.set_other(WORLD_KEY, value);
            } else {
                let mut all = level
                    .legacy(OTHER_WORLDS_KEY)
                    .and_then(|t| t.as_compound().cloned())
                    .unwrap_or_default();
                match value {
                    Some(v) => all.insert(dimension, v),
                    None => {
                        all.remove(&dimension);
                    }
                }
                level.set_other(
                    OTHER_WORLDS_KEY,
                    (!all.is_empty()).then_some(Tag::Compound(all)),
                );
            }
            Ok(())
        }
        data_scope::CHUNK => {
            let level = w.plugin_data_level()?;
            let mut tags = chunk_tags(level, x, z)?;
            match value {
                Some(v) => tags.insert(CHUNK_KEY, v),
                None => {
                    if tags.remove(CHUNK_KEY).is_none() {
                        return Ok(());
                    }
                }
            }
            let extra = if tags.is_empty() {
                None
            } else {
                let mut out = Vec::new();
                hybrid_nbt::write::write_network_compound(&tags, &mut out)
                    .map_err(|_| Error::invalid("the data cannot be written"))?;
                Some(out.into())
            };
            level.chunks.set_stored_extra(ChunkPos::new(x, z), extra);
            Ok(())
        }
        _ => Err(Error::invalid("no such data scope")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tnt_limit_values() {
        assert_eq!(parse_tnt_limit(&int(0)).ok(), Some(None));
        assert_eq!(parse_tnt_limit(&int(250)).ok(), Some(Some(250)));
        assert_eq!(
            parse_tnt_limit(&int(i64::from(i32::MAX))).ok(),
            Some(Some(i32::MAX.unsigned_abs()))
        );
        assert!(parse_tnt_limit(&int(-1)).is_err());
        assert!(parse_tnt_limit(&float(1.5)).is_err());
        assert_eq!(tnt_limit(None).i, 0);
        assert_eq!(tnt_limit(Some(100)).i, 100);
    }
}
