//! Worlds 2.10: whether a world is hardcore, its points of interest, its clocks and the
//! structures at a block.

use hybrid_abi::worlds::{ClockInfo, PoiHit, poi_occupancy, query_limits};
use hybrid_abi::{BlockPos as AbiPos, Key, Value, status};
use hybrid_game::level::Level;
use hybrid_game::poi::Occupancy;
use hybrid_plugin_host::api::{Error, Result, keys};

use super::PluginWorld;
use super::entity_gaps::{boolean, flag};
use crate::PluginFrame;

fn at(pos: AbiPos) -> hybrid_base::BlockPos {
    hybrid_base::BlockPos::new(pos.x, pos.y, pos.z)
}

/// Whether the world is hardcore (`LevelData.isHardcore`), as its players see it.
pub(super) fn hardcore(w: &PluginWorld<'_>) -> Value {
    flag(w.0.hardcore())
}

/// `World.setHardcore`: players who join or respawn see the new flag; a hardcore death
/// respawns as a spectator.
pub(super) fn set_hardcore(w: &mut PluginWorld<'_>, value: &Value) -> Result<()> {
    w.0.set_hardcore(boolean(value).map_err(|_| Error::invalid("not a boolean"))?);
    Ok(())
}

/// `PoiManager.findAllClosestFirstWithType` over the loaded POI sections.
pub(super) fn poi(
    level: &Level,
    center: AbiPos,
    radius: i32,
    occupancy: u32,
    out: &mut dyn FnMut(&PoiHit),
) -> Result<()> {
    if radius < 0 {
        return Err(Error::invalid("the radius is negative"));
    }
    let occupancy = match occupancy {
        poi_occupancy::HAS_SPACE => Occupancy::HasSpace,
        poi_occupancy::IS_OCCUPIED => Occupancy::IsOccupied,
        poi_occupancy::ANY => Occupancy::Any,
        _ => return Err(Error::invalid("unknown occupancy")),
    };
    let radius = radius.min(query_limits::MAX_POI_RADIUS.cast_signed());
    let hits = level.entities.poi.find_all_closest_first_with_type(
        |_| true,
        |_| true,
        at(center),
        radius,
        occupancy,
    );
    for (ty, pos) in hits {
        out(&PoiHit {
            pos: AbiPos {
                x: pos.x,
                y: pos.y,
                z: pos.z,
            },
            kind: keys::intern(ty.name())?,
        });
    }
    Ok(())
}

fn clock_index(global: &dyn PluginFrame, clock: Key) -> Result<usize> {
    let id = keys::require(clock)?;
    global
        .parts()
        .world
        .level
        .clocks()
        .index(id)
        .ok_or_else(|| Error::not_found("no such world clock"))
}

/// A world clock (`WorldClockManager`).
pub(super) fn clock(global: &dyn PluginFrame, clock: Key) -> Result<ClockInfo> {
    let index = clock_index(global, clock)?;
    let clocks = global.parts().world.level.clocks();
    let c = clocks
        .clocks
        .get(index)
        .ok_or_else(|| Error::not_found("no such world clock"))?;
    Ok(ClockInfo {
        size: hybrid_abi::size_of::<ClockInfo>(),
        total_ticks: c.total_ticks,
        rate: c.rate,
        paused: u32::from(c.paused),
    })
}

/// Sets a world clock as `/time set`, `/time rate` and `/time pause` do, and sends it to the
/// players.
pub(super) fn set_clock(global: &dyn PluginFrame, clock: Key, info: &ClockInfo) -> Result<()> {
    if (info.size as usize) < std::mem::size_of::<ClockInfo>() {
        return Err(Error::invalid("the clock record is too small"));
    }
    if !info.rate.is_finite() || info.rate <= 0.0 {
        return Err(Error::invalid("the rate must be above 0"));
    }
    let index = clock_index(global, clock)?;
    {
        let mut clocks = global.parts().world.level.clocks();
        clocks.set_total_ticks(index, info.total_ticks);
        if let Some(c) = clocks.clocks.get_mut(index) {
            c.rate = info.rate;
            c.paused = info.paused != 0;
        }
    }
    hybrid_command_exec::clock_changed(&global.parts(), index);
    Ok(())
}

/// `StructureManager.getStructureWithPieceAt` for one structure, from the structure starts
/// of the loaded chunks.
pub(super) fn structure_at(w: &PluginWorld<'_>, pos: AbiPos, structure: &str) -> Result<bool> {
    let level = w.0.level();
    let pos = at(pos);
    let name = level
        .generation
        .as_ref()
        .and_then(|g| {
            let terrain = g.terrain();
            let registry = terrain.structures();
            let id = registry.structure_id(structure)?;
            Some(registry.structure(id).name.clone())
        })
        .ok_or_else(|| Error::not_found("no such structure"))?;
    if level.loaded_block(pos).is_none() {
        return Err(Error::new(status::NOT_LOADED, "the chunk is not loaded"));
    }
    let mut found = false;
    hybrid_game::mob::StructureIndex::default().structures_at_of(
        level,
        pos,
        None,
        |n| n == name,
        |_, in_piece, _| found |= in_piece,
    );
    Ok(found)
}
