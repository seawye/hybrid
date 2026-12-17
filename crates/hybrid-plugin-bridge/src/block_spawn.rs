//! Block entity NBT (`/data`) and the world spawn (`/setworldspawn`) for plugins.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use super::ReadWorld;

use hybrid_abi::status;
use hybrid_base::{BlockPos, Vec3};
use hybrid_config::ExtraData;
use hybrid_game::hooks::Place;
use hybrid_nbt::{Compound, Tag};
use hybrid_server_state::WorldId;
use hybrid_server_state::level::{SpawnReader, spawn_place};
use hybrid_storage::level_dat::Spawn;
use hybrid_storage::saved_data::SavedDataStore;

use super::PluginWorld;

type Result<T> = std::result::Result<T, i32>;

pub(super) fn block_entity_nbt(w: &impl ReadWorld, [x, y, z]: [i32; 3]) -> Result<Compound> {
    w.level()?
        .block_entity_nbt(BlockPos::new(x, y, z))
        .ok_or(status::NOT_FOUND)
}

/// `/data merge block`.
pub(super) fn merge_block_entity_nbt(
    w: &mut impl super::LevelWrite,
    [x, y, z]: [i32; 3],
    nbt: &Compound,
) -> Result<()> {
    merge_into(w.level_mut()?, BlockPos::new(x, y, z), nbt)
}

/// [`merge_block_entity_nbt`] on the level.
pub(super) fn merge_into(
    level: &mut hybrid_game::level::Level,
    pos: BlockPos,
    nbt: &Compound,
) -> Result<()> {
    let old = level.block_entity_nbt(pos).ok_or(status::NOT_FOUND)?;
    let mut merged = old.clone();
    hybrid_command_exec::merge_compound(&mut merged, nbt);
    // A foreign key (Bukkit's persistent data) is the plugin's whole value: it replaces the old
    // one, so a removed persistent data key goes; an empty compound removes the key.
    for (key, value) in nbt.iter() {
        if hybrid_game::level::foreign_key(key) {
            merged.insert(key, value.clone());
        }
    }
    if merged == old || level.load_block_entity_nbt(pos, &merged) {
        Ok(())
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

/// Paper's data of a dimension's own settings; it holds the plugin-set spawn of the default
/// world's Nether and End.
const LEVEL_OVERRIDES: &str = "paper:level_overrides";
/// Hybrid's own place of that spawn (`storage.extra-data` other than `paper`): Vanilla and
/// Spigot keep none.
const OWN_SPAWN: &str = "hybrid:own_spawn";

/// The saved data holding the own spawn with `keys`, then the other one (a world played with
/// other keys before).
fn spawn_files(keys: ExtraData) -> [&'static str; 2] {
    match keys {
        ExtraData::Paper => [LEVEL_OVERRIDES, OWN_SPAWN],
        ExtraData::Hybrid | ExtraData::Spigot => [OWN_SPAWN, LEVEL_OVERRIDES],
    }
}

/// The own spawn a plugin stored for a dimension, from the place `keys` says, else the other.
pub fn own_spawn(data: &SavedDataStore, keys: ExtraData) -> Option<Spawn> {
    spawn_files(keys)
        .into_iter()
        .find_map(|file| match data.read(file) {
            Ok(found) => found.and_then(|d| match d.get("spawn") {
                Some(Tag::Compound(spawn)) => Some(Spawn::from_nbt(spawn)),
                _ => None,
            }),
            Err(e) => {
                log::error!("Cannot read {file}: {e}");
                None
            }
        })
}

/// Writes `spawn` into the place `keys` says, keeping the file's other entries.
fn store_own_spawn(data: &SavedDataStore, keys: ExtraData, spawn: &Spawn) {
    let [file, _] = spawn_files(keys);
    let mut overrides = data.read(file).ok().flatten().unwrap_or_default();
    overrides.insert("spawn", spawn.to_nbt());
    data.write(file, overrides);
}

/// Stores a new own spawn of the Nether or End (its first start, as Paper's initial spawn of
/// each dimension).
pub fn init_own_spawn(
    data: &SavedDataStore,
    keys: ExtraData,
    dimension: String,
    pos: BlockPos,
) -> Spawn {
    let spawn = Spawn {
        dimension,
        pos: [pos.x, pos.y, pos.z],
        yaw: 0.0,
        pitch: 0.0,
    };
    store_own_spawn(data, keys, &spawn);
    spawn
}

/// The world's spawn block, falling back to the current server spawn only for worlds using it.
pub(super) fn spawn(
    level: &hybrid_game::level::Level,
    server: Option<&SpawnReader>,
) -> Option<Place> {
    level.own_spawn.or_else(|| server?.read())
}

/// Sets the world's spawn: an extra world's own; the Nether's or End's own, kept in its
/// [`LEVEL_OVERRIDES`] like Paper (or Hybrid's own place, `storage.extra-data`); else the server's (`/setworldspawn`).
pub fn set_spawn(w: &mut PluginWorld<'_>, pos: [f64; 3], yaw: f32, pitch: f32) {
    let id = w.0.id();
    let block = BlockPos::new(
        pos[0].floor() as i32,
        pos[1].floor() as i32,
        pos[2].floor() as i32,
    );
    let dimensions = &w.1.parts().world.dimensions;
    let dimension = dimensions.name_or_overworld(id);
    if id == WorldId(0) {
        hybrid_command_exec::world_cmd::set_respawn(
            &w.1.parts(),
            w.0.frame(),
            dimension,
            block,
            yaw,
            pitch,
        );
    } else {
        let spawn = Spawn {
            dimension: dimension.to_owned(),
            pos: [block.x, block.y, block.z],
            yaw,
            pitch,
        };
        w.0.level_mut().own_spawn = Some(spawn_place(&spawn));
        if dimensions.folder(id).is_none() {
            store_own_spawn(w.0.saved_data(), w.1.parts().world.extra_data, &spawn);
            return;
        }
    }
    // Update player placement here too, before the next tick.
    w.0.set_spawn(
        Vec3::new(
            f64::from(block.x) + 0.5,
            f64::from(block.y),
            f64::from(block.z) + 0.5,
        ),
        yaw,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plugin filling the chest above a sleeping hopper wakes it: the hopper pulls in the
    /// same tick as an awake one (#800).
    #[test]
    fn plugin_container_write_wakes_hopper() {
        use hybrid_game::level::{BlockEntity, update};
        let mut level = crate::test_level::flat_level();
        let hopper = BlockPos::new(4, -59, 4);
        let chest = BlockPos::new(4, -58, 4);
        for (pos, name) in [(hopper, "minecraft:hopper"), (chest, "minecraft:chest")] {
            let block = hybrid_data::block::BlockId::by_name(name).expect("block");
            level.set_block(pos, block.default_state(), update::ALL);
        }
        let tick = |level: &mut hybrid_game::level::Level| {
            level.tick_time();
            level.tick_block_entities();
        };
        let items = |level: &hybrid_game::level::Level| match level.block_entity(hopper) {
            Some(BlockEntity::Hopper(h)) => h.items.iter().map(|s| s.count).sum::<i32>(),
            _ => -1,
        };
        for _ in 0..3 {
            tick(&mut level);
        }
        assert!(
            matches!(level.block_entity(hopper), Some(BlockEntity::Hopper(h)) if h.sleep.is_asleep())
        );
        let nbt = hybrid_nbt::snbt::parse_compound(
            "{Items:[{Slot:0b,id:\"minecraft:stone\",count:2}]}",
        )
        .expect("snbt");
        assert_eq!(merge_into(&mut level, chest, &nbt), Ok(()));
        tick(&mut level);
        assert_eq!(
            items(&level),
            1,
            "the hopper pulled in the tick after the write"
        );
    }

    /// A plugin's Nether spawn goes into the dimension's level overrides beside Paper's other
    /// entries and is read back on the next start.
    #[test]
    fn own_spawn_is_kept_in_level_overrides() {
        let dir = std::env::temp_dir().join(format!("hybrid-own-spawn-{}", std::process::id()));
        let writer = hybrid_storage::writer::FileWriter::start().expect("writer");
        let data = SavedDataStore::new(&dir, writer.clone());
        data.write(LEVEL_OVERRIDES, Compound::new().with("other", 1));
        writer.flush();
        assert_eq!(own_spawn(&data, ExtraData::Paper), None);
        let spawn = Spawn {
            dimension: "minecraft:the_nether".to_owned(),
            pos: [22, 33, 0],
            yaw: 90.0,
            pitch: 0.0,
        };
        store_own_spawn(&data, ExtraData::Paper, &spawn);
        writer.flush();
        let again = SavedDataStore::new(&dir, writer.clone());
        assert_eq!(own_spawn(&again, ExtraData::Paper), Some(spawn.clone()));
        let overrides = again.read(LEVEL_OVERRIDES).expect("read").expect("file");
        assert_eq!(overrides.get("other"), Some(&Tag::Int(1)));
        // Without Paper's keys the spawn kept by Paper is still read; a new one goes into the
        // own place and wins from then on.
        assert_eq!(own_spawn(&again, ExtraData::Hybrid), Some(spawn.clone()));
        let moved = Spawn {
            pos: [1, 2, 3],
            ..spawn.clone()
        };
        store_own_spawn(&again, ExtraData::Hybrid, &moved);
        writer.flush();
        assert_eq!(own_spawn(&again, ExtraData::Hybrid), Some(moved));
        assert_eq!(own_spawn(&again, ExtraData::Paper), Some(spawn));
        let _ = hybrid_platform::fs::remove_dir_all(&dir);
    }
}
