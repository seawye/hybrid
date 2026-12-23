//! `hybrid.worlds` 1.5 for plugins: a world's natural spawning as plugins change it
//! (Bukkit's spawn limits, ticks per spawn and spawn flags), its bonus chest setting, game
//! events, structure searches and the dragon fight (`DragonBattle`); 2.6 its biome search.

use hybrid_abi::worlds::{
    BiomeHit, BiomeSearch, DragonFightInfo, StructureHit, dragon_fight_action, spawn_flag,
};
use hybrid_abi::{BlockPos as AbiPos, Uuid, Vec3};
use hybrid_data::names;
use hybrid_game::mob::PluginAct;
use hybrid_plugin_host::api::{Error, Result, keys};

use super::PluginWorld;

/// A `spawn_category` as an index of `hybrid_game::mob::Category::ALL`.
fn category(c: u32) -> Result<usize> {
    usize::try_from(c)
        .ok()
        .filter(|&c| c < hybrid_game::mob::Category::ALL.len())
        .ok_or_else(|| Error::invalid("unknown spawn category"))
}

pub(super) fn spawn_limit(w: &PluginWorld<'_>, c: u32) -> Result<i32> {
    w.0.mobs()
        .spawn_limit(category(c)?)
        .ok_or_else(|| Error::invalid("unknown spawn category"))
}

pub(super) fn set_spawn_limit(w: &mut PluginWorld<'_>, c: u32, limit: i32) -> Result<()> {
    w.0.mobs_mut()
        .set_spawn_limit(category(c)?, (limit >= 0).then_some(limit));
    Ok(())
}

pub(super) fn ticks_per_spawn(w: &PluginWorld<'_>, c: u32) -> Result<i32> {
    let ticks =
        w.0.mobs()
            .ticks_per_spawn(category(c)?)
            .ok_or_else(|| Error::invalid("unknown spawn category"))?;
    Ok(i32::try_from(ticks).unwrap_or(i32::MAX))
}

pub(super) fn set_ticks_per_spawn(w: &mut PluginWorld<'_>, c: u32, ticks: i32) -> Result<()> {
    w.0.mobs_mut()
        .set_ticks_per_spawn(category(c)?, u32::try_from(ticks).ok());
    Ok(())
}

pub(super) fn set_spawn_flags(w: &mut PluginWorld<'_>, flags: u32) -> Result<()> {
    if flags & !(spawn_flag::MONSTERS | spawn_flag::ANIMALS) != 0 {
        return Err(Error::invalid("unknown spawn flags"));
    }
    w.0.mobs_mut().set_spawn_flags(flags);
    Ok(())
}

/// `Level.gameEvent(source, event, pos)`.
pub(super) fn game_event(
    w: &mut PluginWorld<'_>,
    event: &str,
    pos: Vec3,
    source: Uuid,
) -> Result<()> {
    let id = hybrid_data::registry::Registry::by_name(names::registry::GAME_EVENT)
        .and_then(|r| r.id(event))
        .ok_or_else(|| Error::not_found(format!("unknown game event {event}")))?;
    let at = hybrid_base::Vec3::new(pos.x, pos.y, pos.z);
    if ![at.x, at.y, at.z]
        .iter()
        .all(|v| v.is_finite() && v.abs() < 3.0e7)
    {
        return Err(Error::invalid("the position is not finite"));
    }
    let level = w.0.level_mut();
    let source = match source.to_u128() {
        0 => None,
        uuid => Some(
            level
                .entities
                .store
                .by_uuid(uuid)
                .ok_or_else(|| Error::not_found("no such entity in this world"))?,
        ),
    };
    let context = hybrid_game::level::GameEventContext {
        source,
        affected: None,
        owner: None,
    };
    level.game_event(id, at, context);
    Ok(())
}

/// `locateNearestStructure`.
pub(super) fn locate_structure(
    w: &mut PluginWorld<'_>,
    from: AbiPos,
    structure: &str,
    radius: i32,
    skip_known: bool,
) -> Result<StructureHit> {
    let tags = w.1.parts().systems.game.tags();
    locate_structure_in(w.0.level(), &tags, from, structure, radius, skip_known)
}

/// [`locate_structure`] in `level` with the registry tags `tags`: a read, which a hook view
/// serves.
pub(super) fn locate_structure_in(
    level: &hybrid_game::level::Level,
    tags: &hybrid_command_exec::systems::RegistryTags,
    from: AbiPos,
    structure: &str,
    radius: i32,
    skip_known: bool,
) -> Result<StructureHit> {
    if radius < 0 || from.x.unsigned_abs() >= 30_000_000 || from.z.unsigned_abs() >= 30_000_000 {
        return Err(Error::invalid("invalid search"));
    }
    let origin = hybrid_base::BlockPos::new(from.x, from.y, from.z);
    let (pos, name) =
        hybrid_command_exec::plugin_locate(level, tags, structure, origin, radius, skip_known)
            .ok_or_else(|| Error::not_found("no such structure nearby"))?;
    Ok(StructureHit {
        size: hybrid_abi::size_of::<StructureHit>(),
        pos: AbiPos {
            x: pos.x,
            y: pos.y,
            z: pos.z,
        },
        structure: keys::intern(&name)?,
    })
}

/// `locateNearestBiome`.
pub(super) fn locate_biome(w: &PluginWorld<'_>, search: &BiomeSearch) -> Result<BiomeHit> {
    let level = w.0.level();
    let tags = w.1.parts().systems.game.tags();
    let heights = (level.min_y(), level.max_y());
    locate_biome_in(level.generation.as_ref(), heights, &tags, search)
}

/// [`locate_biome`] on a world's generator and build heights, without the world.
pub(crate) fn locate_biome_in(
    generation: Option<&hybrid_game::level::Generation>,
    heights: (i32, i32),
    tags: &hybrid_command_exec::systems::RegistryTags,
    search: &BiomeSearch,
) -> Result<BiomeHit> {
    let from = search.from;
    if (search.size as usize) < std::mem::size_of::<BiomeSearch>()
        || from.x.unsigned_abs() >= 30_000_000
        || from.z.unsigned_abs() >= 30_000_000
    {
        return Err(Error::invalid("invalid biome search"));
    }
    // SAFETY: the record comes from the plugin's call, its string valid for it.
    let biomes = unsafe { super::worlds::str_of(search.biomes) }
        .ok_or_else(|| Error::invalid("the biomes are not UTF-8"))?;
    let biomes: Vec<&str> = biomes.split_ascii_whitespace().collect();
    let origin = hybrid_base::BlockPos::new(from.x, from.y, from.z);
    let steps = (search.radius, search.horizontal_step, search.vertical_step);
    let (pos, name) = hybrid_command_exec::plugin_locate_biome_in(
        generation, heights, tags, &biomes, origin, steps,
    )
    .ok_or_else(|| Error::not_found("no such biome nearby"))?;
    Ok(BiomeHit {
        size: hybrid_abi::size_of::<BiomeHit>(),
        pos: AbiPos {
            x: pos.x,
            y: pos.y,
            z: pos.z,
        },
        biome: keys::intern(&name)?,
    })
}

/// The dragon fight's state.
pub(super) fn dragon_fight(w: &PluginWorld<'_>) -> Result<DragonFightInfo> {
    let fight =
        w.0.mobs()
            .fight()
            .ok_or_else(|| Error::not_found("the world has no dragon fight"))?;
    let (stage, gateways, crystals) = fight.plugin_view();
    let portal = fight.exit_portal.unwrap_or_default();
    Ok(DragonFightInfo {
        size: hybrid_abi::size_of::<DragonFightInfo>(),
        dragon: Uuid::from_u128(fight.dragon_uuid.unwrap_or(0)),
        portal: AbiPos {
            x: portal.x,
            y: portal.y,
            z: portal.z,
        },
        has_portal: fight.exit_portal.is_some().into(),
        previously_killed: fight.previously_killed.into(),
        dragon_killed: fight.dragon_killed.into(),
        respawn_phase: stage.unwrap_or(-1),
        gateways_left: u32::try_from(gateways).unwrap_or(u32::MAX),
        crystals: u32::try_from(crystals).unwrap_or(0),
    })
}

/// An action of the dragon fight.
pub(super) fn dragon_fight_act(w: &mut PluginWorld<'_>, action: u32, arg: i64) -> Result<bool> {
    let act = match action {
        dragon_fight_action::GENERATE_PORTAL => PluginAct::GeneratePortal(arg != 0),
        dragon_fight_action::RESET_CRYSTALS => PluginAct::ResetCrystals,
        dragon_fight_action::SET_RESPAWN_PHASE => PluginAct::SetRespawnStage(arg),
        dragon_fight_action::INITIATE_RESPAWN => PluginAct::InitiateRespawn,
        dragon_fight_action::SET_PREVIOUSLY_KILLED => PluginAct::SetPreviouslyKilled(arg != 0),
        dragon_fight_action::SPAWN_GATEWAY => PluginAct::SpawnGateway,
        _ => return Err(Error::invalid("unknown dragon fight action")),
    };
    w.0.dragon_fight_act(act)
        .ok_or_else(|| Error::not_found("the world has no dragon fight"))
}
