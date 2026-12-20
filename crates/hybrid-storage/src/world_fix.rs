//! The file fixes of 26.1 and later (Vanilla's `FileFixerUpper`) for worlds saved by older
//! versions, run once when such a world opens, before anything of it is read.
//!
//! Before 26.1 (data version 4772), a world kept its overworld at the root (`region/`,
//! `entities/`, `poi/`, `data/`), the nether in `DIM-1/`, the end in `DIM1/`, the players in
//! `playerdata/`, `advancements/` and `stats/`, and much of its state in `level.dat` (game
//! rules, weather, the world border, world generation settings, ...). 26.1 moved the folders
//! into `dimensions/<namespace>/<path>/` and `players/`, renamed saved data files into
//! namespaced folders and split `level.dat` into saved data files. Spigot and Paper before 26.1
//! kept the nether in `<world>_nether/DIM-1/` and the end in `<world>_the_end/DIM1/`; those are
//! taken into `DIM-1/` and `DIM1/` first, so the same fixes move them.
//!
//! Like Vanilla's, the fixes run in a fixed order and every one is a rename, the deletion of an
//! obsolete file or empty folder, or a new file written atomically; `level.dat` is written
//! last, so a world whose upgrade stopped halfway is upgraded again from where it stopped on
//! the next start. Every move is planned and checked before the first one: a target that
//! exists already stops the upgrade before anything changed (Vanilla fails the same way).
//! Unlike Vanilla, folders that still hold files after the moves are kept, never deleted.
//!
//! Worlds older than 1.20 ([`OLDEST_DATA_VERSION`]) are refused before anything changes: their
//! chunks are not upgraded by this server.

use hybrid_data::names;
use hybrid_platform::fs;
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use hybrid_data::version::{DATA_VERSION, VERSION_ID};
use hybrid_nbt::{Compound, Tag};

use crate::datafix::{OLDEST_DATA_VERSION, data_version, upgrade_level, upgrade_player};
use crate::files;

/// The data version of the first file fix (26.1); worlds saved before it get all of them.
pub const FILE_FIX_VERSION: i32 = 4772;
/// `GeneratedStructuresRenameFileFix`.
const GENERATED_STRUCTURES_VERSION: i32 = 4773;
/// `ReenableSpectatorsGenerateChunksInHardcoreWorldsFileFix`.
const HARDCORE_SPECTATORS_VERSION: i32 = 4899;
/// The player file of a singleplayer world's player without a UUID.
const FALLBACK_PLAYER: &str = "players/data/00000000-0000-0000-0000-000000000000.dat";

/// Upgrades the files of the world `level_name` in `server_dir` (with the nether and end
/// folders Spigot and Paper kept next to it) to this version's layout. Returns one line per
/// change for the log; nothing for a world that needs none.
pub fn fix_world(server_dir: &Path, level_name: &str) -> io::Result<Vec<String>> {
    let siblings = [("_nether", "DIM-1"), ("_the_end", "DIM1")].map(|(suffix, dim)| {
        (
            server_dir.join(format!("{level_name}{suffix}")).join(dim),
            dim,
        )
    });
    fix(&server_dir.join(level_name), &siblings)
}

/// Upgrades the files of the world in `world_dir` (an extra world) like [`fix_world`].
pub fn fix_world_dir(world_dir: &Path) -> io::Result<Vec<String>> {
    fix(world_dir, &[])
}

fn fix(world: &Path, siblings: &[(PathBuf, &str)]) -> io::Result<Vec<String>> {
    let Some(mut root) = files::read_gzip_nbt_or_old(&world.join("level.dat"))? else {
        return Ok(Vec::new());
    };
    let mut data = match root.remove("Data") {
        Some(Tag::Compound(data)) => data,
        _ => Compound::new(),
    };
    let version = data_version(&data);
    if version > i64::from(DATA_VERSION) {
        return Ok(Vec::new());
    }
    if version < i64::from(OLDEST_DATA_VERSION) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!(
                "{} was last saved by a Minecraft version older than 1.20 (data version \
                 {version}); this server upgrades worlds from 1.20 on. Nothing was changed. \
                 Open the world once with Vanilla {VERSION_ID} (`java -jar server.jar \
                 --forceUpgrade`) and start again.",
                world.display()
            ),
        ));
    }
    let from = if version < i64::from(FILE_FIX_VERSION) {
        0
    } else {
        version
    };
    let runs = |fix: i32| from < i64::from(fix);
    if !runs(HARDCORE_SPECTATORS_VERSION) {
        return Ok(Vec::new());
    }

    let mut plan = Plan::new(world);
    if runs(FILE_FIX_VERSION) {
        for (from, dim) in siblings {
            plan.add_move(from.clone(), world.join(dim));
        }
        plan_layout(&mut plan, world)?;
    }
    if runs(GENERATED_STRUCTURES_VERSION) {
        for namespace in dirs_in(&world.join("generated"))? {
            plan.add_move(namespace.join("structures"), namespace.join("structure"));
        }
    }
    plan.check()?;

    let mut log = plan.run()?;
    if runs(FILE_FIX_VERSION) {
        upgrade_level(&mut data, version);
        extract_saved_data(world, &mut data, &mut log)?;
        upgrade_saved_files(world, &mut log)?;
    }
    if runs(HARDCORE_SPECTATORS_VERSION) {
        hardcore_spectators(world, &data)?;
    }
    write_level(world, root, data)?;
    log.push(format!(
        "upgraded the files of {} from data version {version}",
        world.display()
    ));
    Ok(log)
}

/// A step of the file fixes.
enum Op {
    /// A rename; nothing when the source is missing.
    Move(PathBuf, PathBuf),
    /// The deletion of a file, or of a folder when it is empty.
    Delete(PathBuf),
}

/// The file operations of an upgrade, in order.
struct Plan<'a> {
    world: &'a Path,
    ops: Vec<Op>,
}

impl<'a> Plan<'a> {
    fn new(world: &'a Path) -> Self {
        Plan {
            world,
            ops: Vec::new(),
        }
    }

    fn add_move(&mut self, from: PathBuf, to: PathBuf) {
        self.ops.push(Op::Move(from, to));
    }

    /// A move of `from` to `to`, both relative to the world.
    fn mv(&mut self, from: &str, to: &str) {
        self.add_move(self.world.join(from), self.world.join(to));
    }

    fn delete(&mut self, path: &str) {
        self.ops.push(Op::Delete(self.world.join(path)));
    }

    /// Fails when a move would land on a file that exists by then, before anything changed.
    fn check(&self) -> io::Result<()> {
        let mut gone = BTreeSet::new();
        let mut made = BTreeSet::new();
        for op in &self.ops {
            let Op::Move(from, to) = op else { continue };
            let exists = |p: &PathBuf| (p.exists() && !gone.contains(p)) || made.contains(p);
            if !exists(from) {
                continue;
            }
            if exists(to) {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!(
                        "cannot upgrade the world: {} would move to {}, which exists already. \
                         Nothing was changed; move one of them away and start again.",
                        from.display(),
                        to.display()
                    ),
                ));
            }
            gone.insert(from.clone());
            made.insert(to.clone());
        }
        Ok(())
    }

    /// Runs the operations; returns one line per change.
    fn run(self) -> io::Result<Vec<String>> {
        let mut log = Vec::new();
        for op in self.ops {
            match op {
                Op::Move(from, to) => {
                    if !from.exists() {
                        continue;
                    }
                    if let Some(parent) = to.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::rename(&from, &to)?;
                    log.push(format!("moved {} to {}", from.display(), to.display()));
                }
                Op::Delete(path) => {
                    if path.is_dir() {
                        if fs::read_dir(&path)?.next().is_none() {
                            fs::remove_dir(&path)?;
                        } else {
                            log.push(format!("kept {} (it holds other files)", path.display()));
                        }
                    } else if path.exists() {
                        fs::remove_file(&path)?;
                        log.push(format!("removed the obsolete {}", path.display()));
                    }
                }
            }
        }
        Ok(log)
    }
}

/// The sub-folders of `dir` (none when it is missing).
/// Saved data of Vanilla's namespace that an older version wrote is written again as this
/// version reads it ([`crate::saved_data::read_saved_data`] runs the data fixers), so the files
/// hold the current format; Vanilla writes them so the first time they change. Data of other
/// namespaces stays as it is; a file that cannot be read is left alone.
fn upgrade_saved_files(world: &Path, log: &mut Vec<String>) -> io::Result<()> {
    let mut dirs = vec![world.to_path_buf()];
    for namespace in dirs_in(&world.join("dimensions"))? {
        dirs.extend(dirs_in(&namespace)?);
    }
    for dir in dirs {
        upgrade_saved_in(&dir, &dir.join("data/minecraft"), "", log)?;
    }
    Ok(())
}

/// [`upgrade_saved_files`] for the files below `folder` (ids `minecraft:<prefix><name>`).
fn upgrade_saved_in(
    dir: &Path,
    folder: &Path,
    prefix: &str,
    log: &mut Vec<String>,
) -> io::Result<()> {
    for name in files_in(folder)? {
        let path = folder.join(&name);
        if path.is_dir() {
            upgrade_saved_in(dir, &path, &format!("{prefix}{name}/"), log)?;
            continue;
        }
        let Some(stem) = name.strip_suffix(".dat") else {
            continue;
        };
        let id = format!("minecraft:{prefix}{stem}");
        let read = files::read_gzip_nbt(&path).and_then(|root| match root {
            Some(root) if crate::datafix::is_old(data_version(&root)) => {
                crate::saved_data::read_saved_data(dir, &id)
            }
            _ => Ok(None),
        });
        match read {
            Ok(Some(data)) => {
                crate::saved_data::write_saved_data(dir, &id, data)?;
                log.push(format!("upgraded {}", path.display()));
            }
            Ok(None) => {}
            Err(e) => log.push(format!("kept {} as it is: {e}", path.display())),
        }
    }
    Ok(())
}

fn dirs_in(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    match fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                let path = entry?.path();
                if path.is_dir() {
                    out.push(path);
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    out.sort();
    Ok(out)
}

/// The file names in `dir` (none when it is missing).
fn files_in(dir: &Path) -> io::Result<Vec<String>> {
    let mut out = Vec::new();
    match fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                out.push(entry?.file_name().to_string_lossy().into_owned());
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    out.sort();
    Ok(out)
}

/// The moves and deletions of 4772: `ResourcePackLocationFileFix`, `DimensionStorageFileFix`,
/// `PlayerStorageFileFix` and `RemoveObsoleteFilesFileFix` (which runs after the extraction of
/// `level.dat`'s parts, but only deletes files that extraction never touches).
fn plan_layout(plan: &mut Plan<'_>, world: &Path) -> io::Result<()> {
    plan.mv("resources.zip", "resourcepacks/resources.zip");

    // Saved data of dimensions that already had folders of their own (data pack dimensions).
    let mut dimensions = Vec::new();
    for namespace in dirs_in(&world.join("dimensions"))? {
        dimensions.extend(dirs_in(&namespace)?);
    }
    for dim in dimensions {
        let data = dim.join("data");
        for (from, to) in [
            ("chunks.dat", "minecraft/chunk_tickets.dat"),
            ("raids.dat", "minecraft/raids.dat"),
            ("world_border.dat", "minecraft/world_border.dat"),
        ] {
            plan.add_move(data.join(from), data.join(to));
        }
    }
    let old_dims = [
        ("", "overworld"),
        ("DIM-1/", "the_nether"),
        ("DIM1/", "the_end"),
    ];
    for (old, new) in old_dims {
        for (from, to) in [
            ("chunks.dat", "chunk_tickets.dat"),
            ("raids.dat", "raids.dat"),
            ("raids_end.dat", "raids.dat"),
            ("world_border.dat", "world_border.dat"),
        ] {
            plan.mv(
                &format!("{old}data/{from}"),
                &format!("dimensions/minecraft/{new}/data/minecraft/{to}"),
            );
        }
    }
    plan.delete("DIM1/data");
    plan.delete("DIM-1/data");

    // World-wide saved data into namespaced folders.
    for (from, to) in [
        ("scoreboard.dat", "minecraft/scoreboard.dat"),
        ("stopwatches.dat", "minecraft/stopwatches.dat"),
    ] {
        plan.mv(&format!("data/{from}"), &format!("data/{to}"));
    }
    for name in files_in(&world.join("data"))? {
        if let Some(namespace) = name
            .strip_prefix("command_storage_")
            .and_then(|n| n.strip_suffix(".dat"))
            .filter(|n| {
                !n.is_empty()
                    && n.bytes()
                        .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-'))
            })
        {
            plan.mv(
                &format!("data/{name}"),
                &format!("data/{namespace}/command_storage.dat"),
            );
        }
    }
    plan.mv("data/idcounts.dat", "data/minecraft/maps/last_id.dat");
    for name in files_in(&world.join("data"))? {
        if let Some(id) = name
            .strip_prefix("map_")
            .and_then(|n| n.strip_suffix(".dat"))
            .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        {
            plan.mv(
                &format!("data/{name}"),
                &format!("data/minecraft/maps/{id}.dat"),
            );
        }
    }
    plan.mv(
        "data/random_sequences.dat",
        "data/minecraft/random_sequences.dat",
    );

    // Chunks, entities and points of interest.
    for (old, new) in old_dims {
        for part in ["region", "entities", "poi"] {
            plan.mv(
                &format!("{old}{part}"),
                &format!("dimensions/minecraft/{new}/{part}"),
            );
        }
    }
    plan.delete("DIM-1");
    plan.delete("DIM1");

    for (from, to) in [
        ("advancements", "players/advancements"),
        ("playerdata", "players/data"),
        ("stats", "players/stats"),
    ] {
        plan.mv(from, to);
    }

    for name in ["villages", "villages_end", "villages_nether"] {
        plan.delete(&format!("data/{name}.dat"));
    }
    plan.delete("data/advancements");
    plan.delete("data/functions");
    for structure in [
        "Monument",
        "Stronghold",
        "Mineshaft",
        "Temple",
        "Mansion",
        "Village",
        "Fortress",
        "EndCity",
    ] {
        plan.delete(&format!("data/{structure}.dat"));
        plan.delete(&format!("data/{structure}_index.dat"));
    }
    Ok(())
}

/// Writes saved data `data` like Vanilla's file fixer: `{data, DataVersion}` of the fix.
fn write_saved(path: &Path, data: Tag, version: i32) -> io::Result<()> {
    let root = Compound::with_capacity(2)
        .with("data", data)
        .with("DataVersion", version);
    files::write_gzip_nbt(path, &root, false)
}

/// `LevelDatToSavedDataFileFix`: the parts of `level.dat` that became saved data (prepared by
/// [`upgrade_level`]) are written to their files and leave `data`.
fn extract_saved_data(world: &Path, data: &mut Compound, log: &mut Vec<String>) -> io::Result<()> {
    let mut extract = |key: &str, file: &str, data: &mut Compound| -> io::Result<()> {
        if let Some(value) = data.remove(key) {
            let path = world.join(file);
            write_saved(&path, value, FILE_FIX_VERSION)?;
            log.push(format!("wrote {} from level.dat", path.display()));
        }
        Ok(())
    };
    extract(
        "dragon_fight",
        "dimensions/minecraft/the_end/data/minecraft/ender_dragon_fight.dat",
        data,
    )?;
    if let Some(Tag::Compound(mut player)) = data.remove("Player") {
        upgrade_player(&mut player);
        let uuid = if let Some(uuid) = player.get("UUID") {
            uuid.clone()
        } else {
            files::write_gzip_nbt(&world.join(FALLBACK_PLAYER), &player, false)?;
            Tag::IntArray(vec![0; 4])
        };
        data.insert("singleplayer_uuid", uuid);
    }
    extract(
        "wandering_trader_migration_data",
        "data/minecraft/wandering_trader.dat",
        data,
    )?;
    extract(
        "CustomBossEvents",
        "data/minecraft/custom_boss_events.dat",
        data,
    )?;
    extract("weather_data", "data/minecraft/weather.dat", data)?;
    extract(
        "scheduled_events",
        "data/minecraft/scheduled_events.dat",
        data,
    )?;
    if let Some(Tag::Compound(border)) = data.remove("world_border") {
        for (dim, divider) in [("overworld", 1.0), ("the_nether", 8.0), ("the_end", 1.0)] {
            let mut border = border.clone();
            for key in ["center_x", "center_z"] {
                let value = border.get(key).and_then(Tag::as_f64).unwrap_or(0.0);
                border.insert(key, value / divider);
            }
            let path = world.join(format!(
                "dimensions/minecraft/{dim}/data/minecraft/world_border.dat"
            ));
            write_saved(&path, Tag::Compound(border), FILE_FIX_VERSION)?;
        }
    }
    extract("game_rules", "data/minecraft/game_rules.dat", data)?;
    extract(
        "world_gen_settings",
        "data/minecraft/world_gen_settings.dat",
        data,
    )?;
    extract("world_clocks", "data/minecraft/world_clocks.dat", data)?;
    Ok(())
}

/// `ReenableSpectatorsGenerateChunksInHardcoreWorldsFileFix` (4899): a hardcore world that was
/// played in singleplayer lets spectators generate chunks again.
fn hardcore_spectators(world: &Path, data: &Compound) -> io::Result<()> {
    let hardcore = match data.get("difficulty_settings") {
        Some(Tag::Compound(s)) => s.get_bool_or("hardcore", false),
        _ => false,
    };
    if data.get("singleplayer_uuid").is_none() || !hardcore {
        return Ok(());
    }
    let path = world.join("data/minecraft/game_rules.dat");
    let Some(mut rules) = crate::saved_data::read_saved_data(
        world,
        names::test_environment_definition_type::GAME_RULES,
    )?
    else {
        return Ok(());
    };
    rules.insert(names::game_rule::SPECTATORS_GENERATE_CHUNKS, true);
    write_saved(&path, Tag::Compound(rules), HARDCORE_SPECTATORS_VERSION)
}

/// Writes the upgraded `level.dat` with this version's data version, like
/// `FileFixerUpper.writeUpdatedLevelData`; `level.dat_old` (the old format) goes.
fn write_level(world: &Path, mut root: Compound, mut data: Compound) -> io::Result<()> {
    data.insert("DataVersion", DATA_VERSION);
    data.insert("LastPlayed", crate::player_data::now_millis());
    data.insert(
        "Version",
        Compound::with_capacity(4)
            .with("Id", DATA_VERSION)
            .with("Name", VERSION_ID)
            .with("Series", "main")
            .with("Snapshot", false),
    );
    let path = world.join("level.dat");
    root.insert("Data", data);
    files::write_gzip_nbt(&path, &root, false)?;
    match fs::remove_file(files::with_suffix(&path, "_old")) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dimension_dir;
    use hybrid_nbt::List;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hybrid-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn snbt(s: &str) -> Compound {
        hybrid_nbt::snbt::parse_compound(s).unwrap()
    }

    fn saved(world: &Path, id: &str) -> Compound {
        crate::saved_data::read_saved_data(world, id)
            .unwrap()
            .unwrap()
    }

    /// A Paper 1.21.4 world: `level.dat` with the parts 26.1 moved into saved data, old saved
    /// data files, the overworld at the root and the nether next to the world.
    #[test]
    fn upgrades_a_paper_world_of_1_21_4() {
        let server = temp_dir("world-fix");
        let world = server.join("world");
        let level = snbt(
            r#"{DataVersion:4189,LevelName:"world",Time:500L,DayTime:7000L,SpawnX:5,SpawnY:70,
                SpawnZ:6,SpawnAngle:90f,Difficulty:3b,DifficultyLocked:1b,hardcore:0b,
                raining:1b,rainTime:200,thundering:0b,thunderTime:9,clearWeatherTime:0,
                BorderCenterX:16d,BorderCenterZ:-8d,BorderSize:5000d,BorderWarningTime:20,
                GameRules:{keepInventory:"true",doFireTick:"false",randomTickSpeed:"5",
                    disableRaids:"true",spawnChunkRadius:"2",unknownRule:"x"},
                CustomBossEvents:{"test:b":{Name:'{"text":"Boss"}',Max:50}},
                WanderingTraderSpawnDelay:1200,WanderingTraderSpawnChance:50,
                DragonFight:{DragonKilled:1b,NeedsStateScanning:0b},
                WorldGenSettings:{seed:461L,generate_features:1b,bonus_chest:0b,dimensions:{}},
                enabled_features:["minecraft:vanilla","minecraft:locator_bar"],
                "modtest:level":{a:1}}"#,
        );
        files::write_gzip_nbt(
            &world.join("level.dat"),
            &Compound::new()
                .with("Data", level)
                .with("FML", snbt("{ModList:[]}")),
            false,
        )
        .unwrap();
        let old_saved = |file: &str, data: &str, version: i32| {
            files::write_gzip_nbt(
                &world.join("data").join(file),
                &Compound::new()
                    .with("data", snbt(data))
                    .with("DataVersion", version),
                false,
            )
            .unwrap();
        };
        old_saved("scoreboard.dat", r#"{DisplaySlots:{slot_1:"obj"}}"#, 3463);
        old_saved("command_storage_test.dat", "{contents:{s:{v:1}}}", 4189);
        old_saved("chunks.dat", "{Forced:[L;8589934593L]}", 4189);
        old_saved("modtest_thing.dat", "{v:1}", 4189);
        for dir in [
            world.join("region"),
            world.join("playerdata"),
            server.join("world_nether/DIM-1/region"),
        ] {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("marker"), b"x").unwrap();
        }

        let log = fix_world(&server, "world").unwrap();
        assert_ne!(log, Vec::<String>::new());
        for moved in [
            "dimensions/minecraft/overworld/region/marker",
            "dimensions/minecraft/the_nether/region/marker",
            "players/data/marker",
            "data/test/command_storage.dat",
            "data/modtest_thing.dat",
        ] {
            assert!(world.join(moved).is_file(), "{moved}");
        }
        assert!(!world.join("region").exists() && !world.join("DIM-1").exists());

        let rules = saved(&world, "minecraft:game_rules");
        assert_eq!(rules.get("minecraft:keep_inventory"), Some(&Tag::Byte(1)));
        assert_eq!(rules.get("minecraft:raids"), Some(&Tag::Byte(0)));
        assert_eq!(rules.get("minecraft:random_tick_speed"), Some(&Tag::Int(5)));
        assert_eq!(
            rules.get("minecraft:fire_spread_radius_around_player"),
            Some(&Tag::Int(0))
        );
        assert_eq!(rules.get("unknownRule"), Some(&Tag::from("x")));
        assert!(rules.get("spawnChunkRadius").is_none());
        let settings = saved(&world, "minecraft:world_gen_settings");
        assert_eq!(settings.get("seed"), Some(&Tag::Long(461)));
        assert_eq!(settings.get("generate_structures"), Some(&Tag::Byte(1)));
        let weather = saved(&world, "minecraft:weather");
        assert_eq!(weather.get("rain_time"), Some(&Tag::Int(200)));
        let clocks = saved(&world, "minecraft:world_clocks");
        assert_eq!(
            clocks.get("minecraft:overworld"),
            Some(&Tag::Compound(snbt("{total_ticks:7000L,paused:0b}")))
        );
        let nether = dimension_dir(&world, "minecraft:the_nether");
        let border = saved(&nether, "minecraft:world_border");
        assert_eq!(border.get("center_x"), Some(&Tag::Double(2.0)));
        assert_eq!(border.get("warning_time"), Some(&Tag::Int(20)));
        let bars = saved(&world, "minecraft:custom_boss_events");
        assert_eq!(
            bars.get("test:b"),
            Some(&Tag::Compound(snbt(r#"{Name:{text:"Boss"},Max:50}"#)))
        );
        let board_file = files::read_gzip_nbt(&world.join("data/minecraft/scoreboard.dat"))
            .unwrap()
            .unwrap();
        assert_eq!(data_version(&board_file), i64::from(DATA_VERSION));
        let board = saved(&world, "minecraft:scoreboard");
        assert_eq!(
            board.get("DisplaySlots"),
            Some(&Tag::Compound(snbt(r#"{sidebar:"obj"}"#)))
        );
        let overworld = dimension_dir(&world, "minecraft:overworld");
        let tickets = saved(&overworld, "minecraft:chunk_tickets");
        assert_eq!(
            tickets.get("tickets"),
            Some(&Tag::List(List(vec![Tag::Compound(snbt(
                r#"{type:"minecraft:forced",level:31,ticks_left:0L,chunk_pos:[I;1,2]}"#
            ))])))
        );
        let end = dimension_dir(&world, "minecraft:the_end");
        assert_eq!(
            saved(&end, "minecraft:ender_dragon_fight").get("dragon_killed"),
            Some(&Tag::Byte(1))
        );

        let mut root = files::read_gzip_nbt(&world.join("level.dat"))
            .unwrap()
            .unwrap();
        assert_eq!(root.get("FML"), Some(&Tag::Compound(snbt("{ModList:[]}"))));
        let Some(Tag::Compound(data)) = root.remove("Data") else {
            panic!("no Data");
        };
        assert_eq!(data_version(&data), i64::from(DATA_VERSION));
        assert_eq!(
            data.get("spawn"),
            Some(&Tag::Compound(snbt(
                r#"{dimension:"minecraft:overworld",pos:[I;5,70,6],yaw:90f,pitch:0f}"#
            )))
        );
        assert_eq!(
            data.get("difficulty_settings"),
            Some(&Tag::Compound(snbt(
                r#"{difficulty:"hard",hardcore:0b,locked:1b}"#
            )))
        );
        assert_eq!(
            data.get("removed_features"),
            Some(&Tag::List(List(vec![Tag::from("minecraft:locator_bar")])))
        );
        assert_eq!(
            data.get("modtest:level"),
            Some(&Tag::Compound(snbt("{a:1}")))
        );
        for gone in [
            "GameRules",
            "WorldGenSettings",
            "DayTime",
            "BorderSize",
            "raining",
        ] {
            assert!(data.get(gone).is_none(), "{gone}");
        }
        // Upgraded once: a second start changes nothing.
        assert_eq!(fix_world(&server, "world").unwrap(), Vec::<String>::new());
        fs::remove_dir_all(&server).unwrap();
    }

    /// A world older than 1.20 is refused and left as it was.
    #[test]
    fn refuses_worlds_before_1_20() {
        let server = temp_dir("world-fix-old");
        let world = server.join("world");
        files::write_gzip_nbt(
            &world.join("level.dat"),
            &Compound::new().with("Data", snbt("{DataVersion:3337,GameRules:{}}")),
            false,
        )
        .unwrap();
        fs::create_dir_all(world.join("region")).unwrap();
        let before = fs::read(world.join("level.dat")).unwrap();
        let err = fix_world(&server, "world").unwrap_err();
        assert!(err.to_string().contains("older than 1.20"), "{err}");
        assert_eq!(fs::read(world.join("level.dat")).unwrap(), before);
        assert!(world.join("region").is_dir());
        fs::remove_dir_all(&server).unwrap();
    }
}
