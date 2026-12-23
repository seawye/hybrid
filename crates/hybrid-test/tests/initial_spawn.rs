//! The spawn a new world searches (`MinecraftServer.setInitialSpawn`, #554) for `level-seed=1`.
//! The column it picks lies under trees of neighbouring chunks, so the height depends on the
//! order in which chunks are decorated: Vanilla 26.3 itself wrote Y 78, 78, 78, 74 and 70 in
//! five runs, Vanilla 26.4.1 Y 78, 70, 70, 78 and 78 (its Y 78 runs have the birch leaves at
//! Y 74 to 77 and leaf litter facing south below them, the Y 70 runs neither; Paper's own chunk
//! system writes Y 70 with leaf litter facing west). The search decorates in Vanilla's order in
//! every profile (the `balanced` profile otherwise decorates in its own order), which gives
//! Vanilla's most frequent result.

#![allow(
    clippy::unwrap_used,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use std::path::{Path, PathBuf};

use hybrid_server::{Server, ServerBuilder, VanillaPack};
use hybrid_storage::level_dat::LevelData;

/// The spawn of a new default overworld with `level-seed=1` in Vanilla's order of features
/// steps, the most frequent one of Vanilla 26.3 and 26.4.1.
const VANILLA_SEED_1: [i32; 3] = [160, 78, 160];

/// A new server folder with `level-seed=1` in `profile` (`name` keeps tests apart).
fn new_world(profile: &str, name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "hybrid-initial-spawn-{name}-{profile}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    std::fs::write(
        dir.join("server.properties"),
        "level-seed=1\nview-distance=2\nsimulation-distance=2\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("hybrid.toml"),
        format!("profile = \"{profile}\"\n"),
    )
    .unwrap();
    let cache = std::env::var_os("HYBRID_CACHE").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/vanilla-cache"),
        PathBuf::from,
    );
    let cache = std::fs::canonicalize(&cache).unwrap_or(cache);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&cache, dir.join("cache")).unwrap();
    dir
}

fn start(dir: &Path) -> Server {
    let mut builder = ServerBuilder::new(dir);
    builder.vanilla_pack(VanillaPack::Download).network(false);
    builder.start().unwrap()
}

/// Starts a server on a new world with `level-seed=1` in `profile`, stops it and reads the
/// spawn it wrote to `level.dat`.
fn initial_spawn(profile: &str) -> [i32; 3] {
    let dir = new_world(profile, "level");
    let mut server = start(&dir);
    server.stop();
    server.run();
    let spawn = LevelData::read(&dir.join("world"))
        .unwrap()
        .and_then(|level| level.spawn)
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(spawn.dimension, "minecraft:overworld");
    spawn.pos
}

#[test]
fn vanilla_profile_spawn_is_vanillas() {
    assert_eq!(initial_spawn("vanilla"), VANILLA_SEED_1);
}

#[test]
fn balanced_profile_spawn_is_vanillas() {
    assert_eq!(initial_spawn("balanced"), VANILLA_SEED_1);
}

/// The `#minecraft:load` functions of a data pack run after the spawn of a new world is ready
/// (the port opens before it, #663): they run at the searched spawn.
#[test]
fn load_functions_see_the_new_spawn() {
    let dir = new_world("vanilla", "load");
    let pack = dir.join("world/datapacks/spawn_check");
    std::fs::create_dir_all(pack.join("data/minecraft/tags/function")).unwrap();
    std::fs::create_dir_all(pack.join("data/spawn_check/function")).unwrap();
    std::fs::write(
        pack.join("pack.mcmeta"),
        r#"{"pack": {"description": "spawn check", "min_format": 121, "max_format": 121}}"#,
    )
    .unwrap();
    std::fs::write(
        pack.join("data/minecraft/tags/function/load.json"),
        r#"{"values": ["spawn_check:load"]}"#,
    )
    .unwrap();
    std::fs::write(
        pack.join("data/spawn_check/function/load.mcfunction"),
        "scoreboard objectives add spawn dummy\n\
         summon minecraft:marker ~ ~ ~ {Tags:[\"spawn\"]}\n\
         execute store result score x spawn run data get entity @e[type=marker,tag=spawn,limit=1] Pos[0]\n\
         execute store result score y spawn run data get entity @e[type=marker,tag=spawn,limit=1] Pos[1]\n\
         execute store result score z spawn run data get entity @e[type=marker,tag=spawn,limit=1] Pos[2]\n",
    )
    .unwrap();
    let mut server = start(&dir);
    server.step();
    let (scores, _) = server.scores_and_storage();
    server.stop();
    server.run();
    let _ = std::fs::remove_dir_all(&dir);
    let score = |holder: &str| {
        scores
            .iter()
            .find(|(objective, h, _, _)| objective == "spawn" && h == holder)
            .map(|line| line.2)
    };
    assert_eq!(
        [score("x"), score("y"), score("z")],
        VANILLA_SEED_1.map(Some)
    );
}
