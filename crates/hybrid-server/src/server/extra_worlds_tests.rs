//! Extra worlds: loaded from `[extra-worlds]`, created and unloaded through the plugin
//! services, players moved between worlds, folders locked while loaded, the same index and
//! seed after loading again, in both tick modes.

use hybrid_abi::worlds::{WorldCreate, WorldInfo, world_create_flag};
use hybrid_abi::{Location, Str, Uuid, Vec3, WorldHandle};
use hybrid_abi::{status, worlds::environment, worlds::world_flag};
use hybrid_plugin_host::WorldCreator;
use hybrid_plugin_host::api::{Caller, PlayersGlobal, WorldHandles, WorldsGlobal, WorldsRead};

use std::path::Path;

use super::*;
use crate::dimensions::Environment;

#[path = "extra_worlds_tests/display_burst.rs"]
mod display_burst;

/// How long a test waits for work on other threads (world loads, chunks for a move): long
/// enough for an unoptimised build on a machine that runs many test binaries at once.
const WAIT: Duration = Duration::from_secs(180);

fn start(name: &str, toml: &str) -> (PathBuf, Server) {
    let dir =
        std::env::temp_dir().join(format!("hybrid-extra-worlds-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    (dir.clone(), start_in(&dir, toml))
}

/// Starts a server in the folder `dir`, keeping what is in it.
fn start_in(dir: &Path, toml: &str) -> Server {
    fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    // The watchdog's limit above `WAIT`: a synchronous world open under heavy parallel test
    // load can take longer than the default 60 s tick, and the watchdog would end the whole
    // test process without a failure message.
    fs::write(
        dir.join("server.properties"),
        format!(
            "view-distance=2\nsimulation-distance=2\nmax-tick-time={}\n",
            2 * WAIT.as_millis()
        ),
    )
    .unwrap();
    fs::write(
        dir.join(HYBRID_FILE),
        format!("profile = \"vanilla\"\n{toml}"),
    )
    .unwrap();
    let mut builder = ServerBuilder::new(dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    builder.harness = true;
    builder.start().expect("server starts")
}

impl Server {
    fn step_once(&mut self) {
        self.wait_until_next_tick(0, true);
        self.tick_server();
        self.wait_until_next_tick(0, true);
    }

    /// Ticks until the player `uuid` is in `world`: a move between worlds places the player
    /// once the destination chunks are generated, on the worker threads (in wall-clock time,
    /// not in a fixed number of these unthrottled ticks).
    fn step_until_held(&mut self, world: WorldId, uuid: u128) {
        let deadline = Instant::now() + WAIT;
        while !self.holds_player(world, uuid) && Instant::now() < deadline {
            self.step_once();
        }
    }

    /// Ticks until the world `id` is loaded: a new world searches its spawn on its own
    /// thread first.
    fn step_until_loaded(&mut self, id: WorldId) {
        let deadline = Instant::now() + WAIT;
        while !self.global.world.dimensions.is_loaded(id) && Instant::now() < deadline {
            self.step_once();
        }
        assert!(
            self.global.world.dimensions.is_loaded(id),
            "world {id:?} loads"
        );
    }

    fn sync_loads_to_report(&self, id: WorldId) -> (u64, u64) {
        match &self.worlds {
            Worlds::Sequential(worlds) => worlds[id.index()]
                .as_ref()
                .expect("a loaded world")
                .sync_loads_to_report(),
            Worlds::Parallel(_) => unreachable!("sequential test server"),
        }
    }

    fn services(&self) -> crate::plugins::Services {
        crate::plugins::services(
            &self.frame,
            &self.compute,
            &self.config,
            &self.dir,
            &self.player_store,
        )
    }

    fn world_of(&self, uuid: u128) -> Option<WorldId> {
        self.global
            .roster
            .players
            .snapshot()
            .iter()
            .find(|p| p.uuid.0 == uuid)
            .map(|p| p.world)
    }

    fn holds_player(&self, world: WorldId, uuid: u128) -> bool {
        match &self.worlds {
            Worlds::Sequential(worlds) => worlds[world.index()]
                .as_ref()
                .is_some_and(|w| w.entities().player_by_uuid(uuid).is_some()),
            Worlds::Parallel(_) => false,
        }
    }
}

fn handle(services: &crate::plugins::Services, world: WorldId) -> WorldHandle {
    services
        .current_handle(u32::from(world.0))
        .expect("the world exists")
}

fn to(services: &crate::plugins::Services, world: WorldId) -> Location {
    Location {
        world: handle(services, world),
        pos: Vec3 {
            x: 0.5,
            y: 5.0,
            z: 0.5,
        },
        yaw: 0.0,
        pitch: 0.0,
    }
}

fn open(services: &crate::plugins::Services, name: &str, flags: u32) -> Result<WorldHandle, i32> {
    open_in(services, name, flags, environment::NETHER)
}

fn open_in(
    services: &crate::plugins::Services,
    name: &str,
    flags: u32,
    environment: u32,
) -> Result<WorldHandle, i32> {
    let spec = WorldCreate {
        size: hybrid_abi::size_of::<WorldCreate>(),
        name: Str::new(name),
        environment,
        generator: Str::new("void"),
        seed: 7,
        flags,
        dimension_type: Str::new(""),
        spawn: hybrid_abi::Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        spawn_yaw: 0.0,
    };
    services
        .create(&Caller::server(), &spec)
        .map_err(|e| e.code)
}

/// A world in a dimension folder as Paper 26 writes and reads it: settings under the Vanilla
/// key `stem` of its environment, the spawn and the other entries Paper's
/// `level_overrides.dat` requires, and at least two of what Multiverse-Core 5 counts as a world
/// (`level.dat`, `data/`, `region/`, ...) from the start.
fn assert_paper_world(folder: &Path, stem: &str) {
    let settings = hybrid_storage::read_saved_data(folder, "minecraft:world_gen_settings")
        .unwrap()
        .expect("world settings");
    let dimensions = settings
        .get("dimensions")
        .and_then(|d| d.as_compound())
        .unwrap();
    assert!(dimensions.get(stem).is_some(), "{dimensions:?}");
    let overrides = hybrid_storage::read_saved_data(folder, "paper:level_overrides")
        .unwrap()
        .expect("Paper's level overrides");
    for field in [
        "spawn",
        "game_time",
        "initialized",
        "game_type",
        "difficulty_settings",
    ] {
        assert!(overrides.get(field).is_some(), "{field} in {overrides:?}");
    }
    assert!(folder.join("level.dat").is_file() && folder.join("data").is_dir());
}

fn info(services: &crate::plugins::Services, world: WorldId) -> (u32, u32, i64, String, String) {
    let mut found = None;
    WorldsGlobal::info(
        services,
        &Caller::server(),
        handle(services, world),
        &mut |i: &WorldInfo| {
            let [folder, dimension_dir] = [i.folder, i.dimension_dir].map(|s| {
                // SAFETY: the record's strings are valid during the call.
                unsafe { hybrid_plugin_host::api::record_str(s) }
                    .unwrap_or_default()
                    .to_owned()
            });
            found = Some((i.environment, i.flags, i.seed, folder, dimension_dir));
        },
    )
    .expect("the world exists");
    found.expect("one record")
}

#[test]
fn extra_worlds_load_move_players_and_unload() {
    let (dir, mut server) = start(
        "sequential",
        "[extra-worlds.lobby]\ngenerator = \"flat\"\nseed = \"42\"\n",
    );
    let dims = server.global.world.dimensions.clone();
    let lobby = dims
        .world("minecraft:lobby")
        .expect("the configured world is loaded");
    assert_eq!(lobby, WorldId(3));
    assert_eq!(dims.seed(lobby), Some(42));
    assert_eq!(dims.extra_environment(lobby), Some(Environment::Normal));
    // A new world is a dimension folder of the default world, as Paper 26 keeps it.
    let lobby_dir = dir.join("world/dimensions/minecraft/lobby");
    assert!(!dir.join("lobby").exists());
    assert!(lobby_dir.join("level.dat").exists());
    assert!(
        lobby_dir
            .join("data/minecraft/world_gen_settings.dat")
            .exists()
    );
    assert!(lock_world(&lobby_dir).is_err(), "a loaded world is locked");

    // A plugin creates a world: its index now, loaded in the next global phase.
    let services = server.services();
    let arena = open(&services, "Arena", world_create_flag::SEED).unwrap();
    let arena = WorldId(u16::try_from(arena.index).unwrap());
    assert!(!dims.is_loaded(arena));
    server.step_until_loaded(arena);
    assert_eq!(dims.world("minecraft:arena"), Some(arena));
    assert_eq!(dims.extra_environment(arena), Some(Environment::Nether));
    let (env, flags, seed, folder, dimension_dir) = info(&services, arena);
    assert_eq!(env, environment::NETHER);
    assert_eq!(flags, world_flag::LOADED | world_flag::EXTRA);
    // Paper's World.getWorldFolder and getWorldPath: the dimension folder (Multiverse deletes
    // it), also the default world's overworld.
    assert_eq!(
        (seed, folder.as_str()),
        (7, "world/dimensions/minecraft/arena")
    );
    assert_eq!(dimension_dir, "world/dimensions/minecraft/arena");
    assert_paper_world(
        &dir.join("world/dimensions/minecraft/arena"),
        "minecraft:the_nether",
    );
    let overworld = info(&services, WorldId(0));
    assert_eq!(
        (overworld.3.as_str(), overworld.4.as_str()),
        ("world", "world/dimensions/minecraft/overworld")
    );
    let mut count = 0;
    services
        .list(&Caller::server(), &mut |_: &WorldHandle| count += 1)
        .unwrap();
    assert_eq!(count, 5);

    // A player goes into the lobby and back; a world with players stays loaded.
    let uuid = 0x1234;
    let _inbound = server.join_unread("Traveller", uuid, None, 2);
    for _ in 0..3 {
        server.step_once();
    }
    assert_eq!(server.world_of(uuid), Some(WorldId(0)));
    services
        .move_to(
            &Caller::server(),
            Uuid::from_u128(uuid),
            &to(&services, lobby),
        )
        .unwrap();
    server.step_until_held(lobby, uuid);
    assert_eq!(server.world_of(uuid), Some(lobby));
    assert!(server.holds_player(lobby, uuid));
    assert!(!server.holds_player(WorldId(0), uuid));
    assert_eq!(
        services
            .unload(&Caller::server(), handle(&services, lobby), true)
            .map_err(|e| e.code),
        Err(status::INVALID_ARGUMENT)
    );
    assert!(server.unload_world(lobby, true).is_err());
    services
        .move_to(
            &Caller::server(),
            Uuid::from_u128(uuid),
            &to(&services, WorldId(0)),
        )
        .unwrap();
    server.step_until_held(WorldId(0), uuid);
    assert!(server.holds_player(WorldId(0), uuid));

    // Unloading releases the folder; loading again keeps the index and the seed.
    assert_eq!(
        services
            .unload(&Caller::server(), handle(&services, WorldId(1)), true)
            .map_err(|e| e.code),
        Err(hybrid_abi::status::DENIED)
    );
    services
        .unload(&Caller::server(), handle(&services, lobby), true)
        .unwrap();
    server.step_once();
    assert!(!dims.is_loaded(lobby));
    assert_eq!(dims.world("minecraft:lobby"), None);
    drop(lock_world(&lobby_dir).expect("an unloaded world's folder is free"));
    assert_eq!(
        open(&services, "missing", world_create_flag::EXISTING).map(|h| h.index),
        Err(status::NOT_FOUND)
    );
    assert_eq!(
        open(&services, "lobby", world_create_flag::EXISTING).map(|h| h.index),
        Ok(u32::from(lobby.0))
    );
    server.step_once();
    assert_eq!(dims.world("minecraft:lobby"), Some(lobby));
    assert_eq!(dims.seed(lobby), Some(42));

    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn invalid_density_rejects_world_before_saving_generator() {
    use crate::world_setup::{BuiltInGenerators, WorldGen};
    use hybrid_storage::level_dat::{LevelData, Spawn};
    use hybrid_worldgen::template::StructureTemplateManager;

    let (dir, mut server) = start("invalid-density", "");
    let folder = dir.join("Broken");
    let key = "minecraft:broken";
    let generator = serde_json::json!({
        "type": "minecraft:noise",
        "biome_source": {},
        "settings": {
            "noise": {},
            "noise_router": {"temperature": {"type": "minecraft:interpolated"}}
        }
    });
    WorldGen::create_single(
        &folder,
        (key, "minecraft:overworld"),
        Some(&generator),
        37,
        true,
    )
    .unwrap();
    let mut level = LevelData::new("Broken");
    level.spawn = Some(Spawn {
        dimension: key.to_owned(),
        pos: [0, 64, 0],
        yaw: 0.0,
        pitch: 0.0,
    });
    level.write(&folder).unwrap();
    let file = folder.join("level.dat");
    let before = fs::read(&file).unwrap();

    let packs = hybrid_datapack::load(&[]).unwrap();
    server.factory.generator = Box::new(BuiltInGenerators {
        templates: Arc::new(StructureTemplateManager::new(&packs)),
        packs: Some(Arc::new(packs)),
        world_gen: WorldGen::empty(),
        created: Arc::clone(&server.factory.terrains),
        extra: Arc::clone(&server.factory.extra_gens),
        config: Arc::new(server.config.clone()),
        dense_chunks: 0,
        worldgen_cache_shift: 0,
        java_math: None,
    });
    let spec =
        crate::worlds::WorldSpec::from_config(&hybrid_config::ExtraWorld::new("Broken")).unwrap();
    let error = server.open_world(&spec, false).unwrap_err().to_string();
    assert!(error.contains(key), "{error}");
    assert!(
        error.contains("density function: unknown type interpolated"),
        "{error}"
    );
    assert_eq!(fs::read(file).unwrap(), before);
    assert!(!server.factory.terrains.lock().unwrap().contains_key(key));
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn imported_save_keeps_its_nested_dimension_across_restart() {
    use hybrid_storage::level_dat::{LevelData, Spawn};

    let (dir, mut server) = start("nested", "");
    let root = "world/dimensions/minecraft/imported";
    let folder = dir.join(root);
    let nested = "dimensions/minecraft/overworld";
    let region = folder.join(nested).join("region");
    fs::create_dir_all(&region).unwrap();
    fs::create_dir_all(folder.join("region")).unwrap();
    let file = region.join("r.10.10.mca");
    fs::write(&file, [0; 8192]).unwrap();
    let key = "minecraft:overworld";
    crate::world_setup::WorldGen::create_single(&folder, (key, key), None, 37, true).unwrap();
    let mut level = LevelData::new("Imported");
    level.spawn = Some(Spawn {
        dimension: key.to_owned(),
        pos: [0, 64, 0],
        yaw: 0.0,
        pitch: 0.0,
    });
    level.write(&folder).unwrap();

    let check = |server: &Server, id| {
        let (_, _, seed, world, chunks) = info(&server.services(), id);
        assert_eq!(seed, 37);
        assert_eq!(world, root);
        assert_eq!(chunks, format!("{root}/{nested}"));
    };
    let handle = open_in(
        &server.services(),
        "Imported",
        world_create_flag::EXISTING,
        environment::NORMAL,
    )
    .unwrap();
    let id = WorldId(u16::try_from(handle.index).unwrap());
    server.step_until_loaded(id);
    check(&server, id);
    server.shutdown();

    let server = start_in(&dir, "[extra-worlds.Imported]\n");
    let id = server
        .global
        .world
        .dimensions
        .world("minecraft:imported")
        .unwrap();
    check(&server, id);
    server.shutdown();

    let entities = folder.join("entities");
    fs::create_dir_all(&entities).unwrap();
    let other = entities.join("r.10.10.mca");
    fs::write(&other, b"other").unwrap();
    assert!(crate::worlds::world_folder(&dir, "world", "Imported", "minecraft:imported").is_err());
    assert_eq!(fs::read(file).unwrap(), [0; 8192]);
    assert_eq!(fs::read(other).unwrap(), b"other");
    let _ = fs::remove_dir_all(&dir);
}

fn check_extra_spawn(server: &mut Server, id: WorldId, x: i32, set: bool) {
    use crate::plugins::PluginWorld;
    use hybrid_plugin_host::api::{Owned, WorldsWrite};

    let Worlds::Sequential(worlds) = &mut server.worlds else {
        unreachable!("sequential test server")
    };
    let w = worlds[id.index()].as_mut().unwrap();
    let mut plugin = PluginWorld(w, &*server.frame);
    let world = plugin.handle();
    let x = f64::from(x);
    if set {
        let to = Location {
            world,
            pos: Vec3 {
                x: x + 0.25,
                y: 89.5,
                z: -19.75,
            },
            yaw: 47.5,
            pitch: -18.0,
        };
        WorldsWrite::set_spawn(&mut plugin, world, &to).unwrap();
    }
    let at = WorldsRead::spawn(&plugin, world).unwrap();
    assert_eq!(at.world.index, world.index);
    assert_eq!([at.pos.x, at.pos.y, at.pos.z], [x, 89.0, -20.0]);
    assert_eq!((at.yaw, at.pitch), (47.5, -18.0));
    let (pos, yaw) = w.players.level.spawn;
    assert_eq!((pos.x, pos.y, pos.z, yaw), (x + 0.5, 89.0, -19.5, 47.5));
}

/// A new world goes into the default world's dimension folder of its key also when that folder
/// exists already, empty (Multiverse-Core 5 checks that folder and refused a world kept in
/// `<name>/` beside it); it loads there after a restart. A world in its own folder from before
/// stays and loads there.
#[test]
fn new_worlds_are_dimension_folders_and_old_ones_stay() {
    let (dir, mut server) = start("layout", "");
    let hub_dir = dir.join("world/dimensions/minecraft/hub");
    fs::create_dir_all(&hub_dir).unwrap();
    let old_dir = dir.join("Old");
    crate::world_setup::WorldGen::create_single(
        &old_dir,
        ("minecraft:old", "minecraft:the_nether"),
        None,
        5,
        true,
    )
    .unwrap();
    hybrid_storage::level_dat::LevelData::new("Old")
        .write(&old_dir)
        .unwrap();

    let services = server.services();
    let hub = open(&services, "Hub", world_create_flag::SEED).unwrap();
    let hub = WorldId(u16::try_from(hub.index).unwrap());
    server.step_until_loaded(hub);
    assert!(!dir.join("Hub").exists());
    assert_paper_world(&hub_dir, "minecraft:the_nether");
    assert!(
        !hub_dir.join("hybrid/format").is_file(),
        "a new world takes storage.world-format (anvil by default)"
    );
    let old = open(&services, "Old", world_create_flag::EXISTING).unwrap();
    let old = WorldId(u16::try_from(old.index).unwrap());
    server.step_until_loaded(old);
    assert_eq!(server.global.world.dimensions.seed(old), Some(5));
    let (_, _, _, folder, dimension_dir) = info(&services, old);
    assert_eq!(
        (folder.as_str(), dimension_dir.as_str()),
        ("Old", "Old/dimensions/minecraft/old")
    );
    assert!(!dir.join("world/dimensions/minecraft/old").exists());
    let mut overrides = hybrid_storage::read_saved_data(&hub_dir, "paper:level_overrides")
        .unwrap()
        .unwrap();
    overrides.insert("custom:kept", 42);
    hybrid_storage::write_saved_data(&hub_dir, "paper:level_overrides", overrides).unwrap();
    check_extra_spawn(&mut server, hub, 20, true);
    server.unload_world(hub, true).unwrap();
    let saved = hybrid_storage::level_dat::LevelData::read(&hub_dir)
        .unwrap()
        .unwrap()
        .spawn
        .unwrap();
    assert_eq!(saved.pos, [20, 89, -20]);
    let overrides = hybrid_storage::read_saved_data(&hub_dir, "paper:level_overrides")
        .unwrap()
        .unwrap();
    assert_eq!(
        overrides.get("custom:kept"),
        Some(&hybrid_nbt::Tag::Int(42))
    );
    let paper = hybrid_storage::level_dat::LevelData::from_nbt(overrides)
        .spawn
        .unwrap();
    assert_eq!(
        (paper.pos, paper.yaw, paper.pitch),
        (saved.pos, 47.5, -18.0)
    );
    let reopened = open(&services, "Hub", world_create_flag::EXISTING).unwrap();
    assert_eq!(reopened.index, u32::from(hub.0));
    server.step_until_loaded(hub);
    check_extra_spawn(&mut server, hub, 20, false);
    check_extra_spawn(&mut server, hub, 37, true);
    check_extra_spawn(&mut server, old, -42, true);
    server.shutdown();

    // After a restart both load where they are.
    let mut server = start_in(&dir, "");
    let services = server.services();
    for (name, seed, x) in [("Hub", 7, 37), ("Old", 5, -42)] {
        let id = open(&services, name, world_create_flag::EXISTING).unwrap();
        let id = WorldId(u16::try_from(id.index).unwrap());
        server.step_until_loaded(id);
        check_extra_spawn(&mut server, id, x, false);
        assert_eq!(
            server.global.world.dimensions.seed(id),
            Some(seed),
            "{name}"
        );
    }
    assert!(!dir.join("Hub").exists());
    assert!(!dir.join("world/dimensions/minecraft/old").exists());

    // Deleted after unloading (Multiverse's /mv delete), it is created anew in the same place.
    let hub = server
        .global
        .world
        .dimensions
        .world("minecraft:hub")
        .unwrap();
    services
        .unload(&Caller::server(), handle(&services, hub), false)
        .unwrap();
    server.step_once();
    fs::remove_dir_all(&hub_dir).unwrap();
    let again = open(&services, "Hub", world_create_flag::SEED).unwrap();
    assert_eq!(again.index, u32::from(hub.0));
    server.step_until_loaded(hub);
    assert_paper_world(&hub_dir, "minecraft:the_nether");
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn extra_worlds_tick_on_their_own_threads() {
    let (dir, mut server) = start(
        "parallel",
        "[performance.tick]\nparallel-dimensions = true\n\n[extra-worlds.lobby]\ngenerator = \"void\"\n",
    );
    let dims = server.global.world.dimensions.clone();
    let lobby = dims
        .world("minecraft:lobby")
        .expect("the configured world is loaded");
    for _ in 0..3 {
        server.step_once();
    }
    server.unload_world(lobby, true).unwrap();
    assert!(!dims.is_loaded(lobby));
    server.step_once();
    let spec =
        crate::worlds::WorldSpec::from_config(&hybrid_config::ExtraWorld::new("lobby")).unwrap();
    assert_eq!(server.open_world(&spec, false).unwrap(), lobby);
    server.step_once();
    assert!(dims.is_loaded(lobby));
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn save_all_reports_level_dat_failure_and_recovery() {
    let (dir, mut server) = start("save-all-failure", "");
    // Unthrottled ticks awaiting the writer can trigger a pause save or periodic autosave.
    server.set_pause_when_empty(0);
    server.ticks_until_autosave = i64::MAX;
    let (events, received) = std::sync::mpsc::channel();
    server.events = crate::events::Events::new(Arc::new(move |event| {
        if let crate::ServerEvent::Saved {
            generation,
            flushed,
        } = event
        {
            events.send((*generation, *flushed)).unwrap();
        }
    }));
    let level = &server.global.world.level;
    let path = level.data.dir().join("level.dat");
    level.writer().flush();
    if path.exists() {
        fs::remove_file(&path).unwrap();
    }
    fs::create_dir(&path).unwrap();

    let save = |server: &mut Server, flush| {
        let (done, result) = std::sync::mpsc::channel();
        server.save_everything(
            flush,
            true,
            Some(Box::new(move |ok| done.send(ok).unwrap())),
        );
        let deadline = Instant::now() + WAIT;
        loop {
            if let Ok(ok) = result.try_recv() {
                return ok;
            }
            assert!(Instant::now() < deadline, "save did not finish");
            server.step_once();
        }
    };
    assert!(!save(&mut server, false));
    assert!(!save(&mut server, true));
    assert!(server.global.world.level.level_writes.pending());
    fs::remove_dir(&path).unwrap();
    assert!(save(&mut server, true));
    assert!(path.is_file());
    assert!(!server.global.world.level.level_writes.pending());
    assert_eq!(received.recv_timeout(WAIT).unwrap(), (1, true));
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[path = "extra_worlds_tests/world_save.rs"]
mod world_save;

#[path = "extra_worlds_tests/kills.rs"]
mod kills;

#[test]
fn failed_save_keeps_a_lent_world_and_its_generation() {
    use hybrid_plugin_host::GlobalWorlds;

    let (dir, mut server) = start(
        "save-failure",
        "[performance.tick]\nparallel-dimensions = true\n\n[extra-worlds.lobby]\ngenerator = \"void\"\n",
    );
    let dims = server.global.world.dimensions.clone();
    let id = dims.world("minecraft:lobby").unwrap();
    let generation = dims.generation(id).unwrap();
    let handle = WorldHandle {
        index: u32::from(id.0),
        generation,
    };
    let level = &server.global.world.level;
    let path = level.data.dir().join("level.dat");
    level.writer().flush();
    if path.exists() {
        fs::remove_file(&path).unwrap();
    }
    fs::create_dir_all(&path).unwrap();
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        assert_eq!(worlds.unload_now(handle, true), Err(status::ERROR));
        assert!(dims.is_loaded(id));
        assert_eq!(dims.generation(id), Some(generation));
        assert!(worlds.unload_now(handle, false).is_err());
    }
    assert!(server.handle().run_in_world(id, |_| {}));
    fs::remove_dir(&path).unwrap();
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        worlds.save_players_now().unwrap();
        worlds.save_now(handle, false).unwrap();
        assert!(worlds.unload_now(handle, false).is_err());
        worlds.unload_now(handle, true).unwrap();
        assert!(!dims.is_loaded(id));
        assert_ne!(dims.generation(id), Some(generation));
        assert_eq!(worlds.save_now(handle, true), Err(status::NOT_FOUND));
    }
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn folders_of_the_default_world_are_no_extra_worlds() {
    let (dir, mut server) = start("names", "");
    for name in ["world", "WORLD"] {
        let spec =
            crate::worlds::WorldSpec::from_config(&hybrid_config::ExtraWorld::new(name)).unwrap();
        assert!(server.open_world(&spec, true).is_err(), "{name}");
    }
    assert!(crate::worlds::dimension_key("../up").is_err());
    assert!(crate::worlds::dimension_key("").is_err());
    assert_eq!(
        crate::worlds::dimension_key("Lobby_1").unwrap(),
        "minecraft:lobby_1"
    );
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// #344: a world created while the server runs searches its spawn on its own thread, not on
/// the server thread, and the loads of a spawn search (before a world ticks, also the default
/// world's at the first start) are not reported as loads that blocked a tick.
#[test]
fn new_worlds_prepare_off_the_server_thread() {
    let (dir, mut server) = start("prepare", "");
    let (loads, to_report) = server.sync_loads_to_report(WorldId(0));
    assert!(loads > 0, "the first start searched the spawn");
    assert_eq!(to_report, 0, "the spawn search blocked no tick");

    // A void world finds no spawn column: its search loads all 121 chunks of the spiral.
    let spec = crate::worlds::WorldSpec {
        name: "Void".to_owned(),
        environment: Environment::Normal,
        generator: "void".to_owned(),
        seed: Some(1),
        generate_structures: true,
        dimension_type: None,
        spawn: None,
        base: String::new(),
    };
    let void = server.open_world_in_background(&spec, true).unwrap();
    assert!(!server.global.world.dimensions.is_loaded(void));
    assert_eq!(server.preparing.get("minecraft:void"), Some(&void));
    assert_eq!(
        server.open_world_in_background(&spec, true).unwrap(),
        void,
        "a world being prepared is opened once"
    );
    server.step_until_loaded(void);
    assert!(server.preparing.is_empty());
    let (loads, to_report) = server.sync_loads_to_report(void);
    assert_eq!(loads, 121, "the spawn search ran");
    assert_eq!(to_report, 0, "the spawn search blocked no tick");
    assert!(
        dir.join("world/dimensions/minecraft/void/level.dat")
            .exists()
    );

    // #700: a spawn its creator gives (Bukkit's getFixedSpawnLocation) is taken as it is: the
    // world opens at once and loads no chunk.
    let fixed = crate::worlds::WorldSpec {
        name: "Fixed".to_owned(),
        spawn: Some(([0.5, 96.0, 0.5], 90.0)),
        base: String::new(),
        ..spec
    };
    let fixed = server.open_world_in_background(&fixed, true).unwrap();
    assert!(
        server.global.world.dimensions.is_loaded(fixed),
        "nothing to prepare"
    );
    assert_eq!(server.sync_loads_to_report(fixed).0, 0, "no spawn search");
    assert!(
        dir.join("world/dimensions/minecraft/fixed/level.dat")
            .exists()
    );

    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn forced_chunk_has_live_block_entities_when_a_world_reopens() {
    use hybrid_abi::{BlockPos, blocks::set_mode, chunks::chunk_state};
    use hybrid_plugin_host::GlobalWorlds;
    use hybrid_plugin_host::api::{BlocksRead, BlocksWrite, ChunksRead, ChunksWrite};

    let (dir, mut server) = start("forced-sign", "");
    let creator = WorldCreator {
        name: "Arena",
        environment: environment::NORMAL,
        generator: "void",
        seed: Some(7),
        structures: false,
        dimension_type: "",
        spawn: Some(([0.0, 80.0, 0.0], 0.0)),
        base: "",
    };
    let pos = BlockPos {
        x: 16,
        y: 80,
        z: 22,
    };
    let sign = u32::from(hybrid_data::block::ids::OAK_SIGN.default_state().0);
    let reopened;
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let arena = worlds.open_world(&creator, true).unwrap();
        let mut handle = None;
        let result = worlds.with_world(arena, &mut |w| {
            let world = w.handle();
            handle = Some(world);
            ChunksWrite::load(w, world, 1, 1).unwrap();
            assert!(BlocksWrite::set(w, world, pos, sign, set_mode::NO_PHYSICS).unwrap());
            BlocksWrite::merge_entity_nbt(w, world, pos, "{is_waxed:1b}").unwrap();
            ChunksWrite::set_force_loaded(w, world, 1, 1, true).unwrap();
            status::OK
        });
        assert_eq!(result, status::OK);
        worlds.unload_now(handle.unwrap(), true).unwrap();
        reopened = worlds.open_world(&creator, false).unwrap();
        let result = worlds.with_world(reopened, &mut |w| {
            let world = w.handle();
            assert!(ChunksRead::is_force_loaded(w, world, 1, 1).unwrap());
            assert_ne!(
                ChunksRead::state(w, world, 1, 1).unwrap(),
                chunk_state::UNLOADED
            );
            assert_eq!(BlocksRead::get(w, world, pos).unwrap(), sign);
            let bytes = BlocksRead::entity_nbt_bytes(w, world, pos).unwrap();
            let data =
                hybrid_nbt::read::read_named(&mut &bytes[..], &mut hybrid_nbt::Budget::network())
                    .unwrap();
            assert!(data.get_bool_or("is_waxed", false));
            ChunksWrite::load(w, world, 1, 1).unwrap();
            BlocksWrite::merge_entity_nbt(w, world, pos, "{is_waxed:0b}").unwrap();
            status::OK
        });
        assert_eq!(result, status::OK);
    }
    server.step_once();
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let result = worlds.with_world(reopened, &mut |w| {
            let text = BlocksRead::entity_nbt(w, w.handle(), pos).unwrap();
            let data = hybrid_nbt::snbt::parse_compound(&text).unwrap();
            assert!(!data.get_bool_or("is_waxed", true));
            status::OK
        });
        assert_eq!(result, status::OK);
    }
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn global_callbacks_use_every_world_and_open_worlds_at_once() {
    use hybrid_plugin_host::GlobalWorlds;
    for (name, toml) in [
        ("lend-sequential", ""),
        (
            "lend-parallel",
            "[performance.tick]\nparallel-dimensions = true\n",
        ),
    ] {
        let (dir, mut server) = start(name, toml);
        server.step_once();
        let dims = server.global.world.dimensions.clone();
        let creator = WorldCreator {
            name: "Arena",
            environment: environment::NORMAL,
            generator: "void",
            seed: Some(7),
            structures: true,
            dimension_type: "",
            spawn: None,
            base: "",
        };
        {
            let mut worlds = lent::LentWorlds::new(&mut server);
            worlds.lend();
            for world in 0..3 {
                let mut seen = None;
                let found = worlds.with_world(world, &mut |w| {
                    seen = Some(w.handle().index);
                    status::OK
                });
                assert_eq!((found, seen), (status::OK, Some(world)), "{name}");
            }
            assert_eq!(worlds.with_world(9, &mut |_| status::OK), status::NOT_FOUND);

            // Bukkit's createWorld: loaded and usable before the call returns.
            let arena = worlds.open_world(&creator, true).unwrap();
            assert!(dims.is_loaded(WorldId(u16::try_from(arena).unwrap())));
            let mut spawn = None;
            let found = worlds.with_world(arena, &mut |w| {
                let world = w.handle();
                spawn = WorldsRead::spawn(&*w, world).ok();
                status::OK
            });
            assert_eq!(
                (found, spawn.map(|s| s.world.index)),
                (status::OK, Some(arena))
            );
            assert_eq!(worlds.open_world(&creator, true), Ok(arena));
            let missing = WorldCreator {
                name: "missing",
                ..creator
            };
            assert_eq!(worlds.open_world(&missing, false), Err(status::NOT_FOUND));
        }
        // The worlds tick again after they were given back.
        for _ in 0..2 {
            server.step_once();
        }
        assert_eq!(dims.world("minecraft:arena").map(|w| w.0), Some(3));
        server.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn event_views_read_the_current_spawn_of_each_world() {
    use crate::plugins::{PluginWorld, hooks_of_world};
    use hybrid_game::hooks::LentLevel;
    use hybrid_plugin_host::api::{Owned, WorldsWrite};

    let (dir, mut server) = start(
        "event-spawn",
        "[extra-worlds.arena]\ngenerator = \"void\"\n",
    );
    let Worlds::Sequential(worlds) = &mut server.worlds else {
        unreachable!("sequential test server")
    };
    let changes = [
        (1, [-20.25, 89.5, 20.25], 45.0, -30.0),
        (3, [20.25, 93.5, -12.75], 30.0, 15.0),
        (0, [-4.25, 78.25, 9.25], -90.0, 20.0),
    ];
    for (index, [x, y, z], yaw, pitch) in changes {
        let w = worlds[index].as_mut().unwrap();
        let hooks = hooks_of_world(&server.global, w.id());
        let mut plugin = PluginWorld(w, &*server.frame);
        let world = plugin.handle();
        let to = Location {
            world,
            pos: Vec3 { x, y, z },
            yaw,
            pitch,
        };
        WorldsWrite::set_spawn(&mut plugin, world, &to).unwrap();
        let mut lent = LentLevel::of(w.level_mut());
        let at = WorldsRead::spawn(&hooks.lent_view(&mut lent), world).unwrap();
        assert_eq!([at.pos.x, at.pos.y, at.pos.z], [x, y, z].map(f64::floor));
        assert_eq!((at.yaw, at.pitch), (yaw, pitch));
    }
    server.step_once();
    let Worlds::Sequential(worlds) = &server.worlds else {
        unreachable!("sequential test server")
    };
    for (index, pos, yaw, pitch) in changes {
        let w = worlds[index].as_ref().unwrap();
        let hooks = hooks_of_world(&server.global, w.id());
        let view = hooks.view(hybrid_game::hooks::HookWorld::of(w.level()));
        let at = WorldsRead::spawn(&view, view.handle()).unwrap();
        assert_eq!(at.world.index, u32::from(w.id().0));
        assert_eq!([at.pos.x, at.pos.y, at.pos.z], pos.map(f64::floor));
        assert_eq!((at.yaw, at.pitch), (yaw, pitch));
    }
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[path = "extra_worlds_tests/plugin_transfers.rs"]
mod plugin_transfers;

#[test]
fn exclusive_player_move_finishes_before_returning() {
    use hybrid_plugin_host::{GlobalWorlds, api::EntitiesRead};

    for (name, toml) in [
        ("move-sequential", ""),
        (
            "move-parallel",
            "[performance.tick]\nparallel-dimensions = true\n",
        ),
    ] {
        let (dir, mut server) = start(name, toml);
        let uuid = 0x1234;
        let _inbound = server.join_unread("Traveller", uuid, None, 2);
        for _ in 0..3 {
            server.step_once();
        }
        let services = server.services();
        let mut destination = to(&services, WorldId(1));
        destination.pos.y = 95.0;
        {
            let mut worlds = lent::LentWorlds::new(&mut server);
            worlds.lend();
            let mut stale = destination;
            stale.world.generation += 1;
            assert_eq!(worlds.move_player_now(uuid, &stale), Err(status::NOT_FOUND));
            assert_eq!(worlds.entity_world(uuid), Some(0));
            worlds.move_player_now(uuid, &destination).unwrap();
            assert_eq!(worlds.entity_world(uuid), Some(1));
            let mut position = None;
            worlds.with_world(1, &mut |world| {
                let pos = EntitiesRead::location(&*world, Uuid::from_u128(uuid))
                    .unwrap()
                    .pos;
                position = Some((pos.x, pos.y, pos.z));
                status::OK
            });
            assert_eq!(position, Some((0.5, 95.0, 0.5)));
        }
        server.step_once();
        assert_eq!(server.world_of(uuid), Some(WorldId(1)));
        server.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }
}

/// #473: RCON gets the output of commands that find a player in another dimension or run
/// there (`execute in`, `execute as ... at @s`), in both tick modes: like Vanilla, console
/// input runs between the ticks with every level at hand.
#[test]
fn rcon_sees_commands_in_other_dimensions() {
    for (name, toml) in [
        ("rcon-sequential", ""),
        (
            "rcon-parallel",
            "[performance.tick]\nparallel-dimensions = true\n",
        ),
    ] {
        let (dir, mut server) = start(name, toml);
        let rcon = |server: &mut Server, line: &str| {
            let out = Arc::new(Mutex::new(None));
            let sink = Arc::clone(&out);
            server.run_rcon_command(
                line.to_owned(),
                "127.0.0.1:25575".to_owned(),
                Box::new(move |text| *sink.lock().unwrap() = Some(text)),
            );
            let text = out.lock().unwrap().take();
            text.unwrap_or_else(|| panic!("{name}: `{line}` answered at once"))
        };
        let uuid = 0x4730;
        let _inbound = server.join_unread("Traveller", uuid, None, 2);
        for _ in 0..3 {
            server.step_once();
        }
        let tp = rcon(
            &mut server,
            "execute in minecraft:the_nether run tp Traveller 0 100 0",
        );
        assert!(tp.contains("commands.teleport.success"), "{name}: {tp}");
        let nether = WorldId(1);
        let deadline = Instant::now() + WAIT;
        let mut got = String::new();
        while Instant::now() < deadline {
            server.step_once();
            got = rcon(&mut server, "data get entity Traveller Pos");
            if server.world_of(uuid) == Some(nether) && got.contains("commands.data.entity.query") {
                break;
            }
        }
        assert!(got.contains("commands.data.entity.query"), "{name}: {got}");
        let found = rcon(
            &mut server,
            "execute in minecraft:the_nether if entity @a[name=Traveller,distance=0..]",
        );
        assert!(
            found.contains("commands.execute.conditional.pass"),
            "{name}: {found}"
        );
        let missing = rcon(
            &mut server,
            "execute in minecraft:overworld if entity @a[name=Traveller,distance=0..]",
        );
        assert!(
            missing.contains("commands.execute.conditional.fail"),
            "{name}: {missing}"
        );
        let at = rcon(
            &mut server,
            "execute as Traveller at @s run data get entity @s Pos",
        );
        assert!(at.contains("commands.data.entity.query"), "{name}: {at}");
        server.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }
}

#[path = "extra_worlds_tests/command_latency.rs"]
mod command_latency;

#[test]
fn load_test_can_read_each_tick_before_the_next_one() {
    let (dir, mut server) = start("tick-log", "");
    let path = dir.join("tick.log");
    server.tick_log = Some(io::BufWriter::new(File::create(&path).unwrap()));
    for count in 1..=2 {
        server.tick_server();
        let log = fs::read_to_string(&path).unwrap();
        assert_eq!(log.lines().count(), count);
        assert!(log.lines().all(|line| line.parse::<u64>().is_ok()));
    }
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[path = "extra_worlds_tests/console.rs"]
mod console;

/// With the worlds ticking in parallel, another world can get to its tick before the overworld
/// advanced the shared game time: it still runs on the advanced time, like after the overworld in
/// Vanilla. Otherwise the stored ticks it unpacks start one tick early and a fluid tick stored
/// with delay 0 is saved back with -1.
#[test]
#[allow(clippy::panic, reason = "test")]
fn other_worlds_run_on_the_advanced_time_before_the_overworld_ticks() {
    let (dir, mut server) = start("other-world-time", "");
    let time = server.global.world.level.game_time();
    let Worlds::Sequential(worlds) = &mut server.worlds else {
        panic!("sequential worlds expected");
    };
    let nether = worlds[1].as_mut().expect("the Nether is loaded");
    let mut outbox = Vec::new();
    let mut ctx = TickContext::new(
        nether.id(),
        server.tick_count + 1,
        time,
        true,
        server.next_tick,
        &server.compute,
        &server.global,
        &server.frame,
        &mut outbox,
    );
    nether.tick(&mut ctx);
    assert_eq!(
        server.global.world.level.game_time(),
        time,
        "not advanced yet"
    );
    assert_eq!(nether.level().game_time(), time + 1);
    assert_eq!(nether.survival.tick_time, Some(time + 1));
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A new player placed away from the world spawn (a plugin's spawn location, the parity
/// harness's scenario player) has its spawn chunks prepared where it will stand, not around
/// the world spawn (`PrepareSpawnTask`): it is placed only once the chunk under it is there.
/// Chunks prepared at the world spawn instead would go live (and run their generation's
/// post-processing) for a player that is never there, and the player would stand above
/// chunks that are not loaded yet.
#[test]
fn a_new_player_placed_elsewhere_waits_for_its_own_chunks() {
    let (dir, mut server) = start("join-new-at", "");
    let here = hybrid_base::ChunkPos::new(250, 250);
    let loaded = |server: &Server| match &server.worlds {
        Worlds::Sequential(worlds) => worlds[0]
            .as_ref()
            .is_some_and(|w| w.level().chunks.chunk(here).is_some()),
        Worlds::Parallel(_) => unreachable!("sequential test server"),
    };
    assert!(!loaded(&server), "the player's chunk is new terrain");
    let uuid = 0x5a7e;
    let _inbound = server.join_new_at(
        "Walker",
        uuid,
        None,
        2,
        ("minecraft:overworld", [4000.5, 100.0, 4000.5], [0.0, 0.0]),
    );
    let deadline = Instant::now() + WAIT;
    while !server.holds_player(WorldId(0), uuid) && Instant::now() < deadline {
        server.step_once();
    }
    assert!(
        server.holds_player(WorldId(0), uuid),
        "the player is placed"
    );
    assert!(loaded(&server), "placed only above its own loaded chunk");
    server.shutdown();

    // A restart and a server list ping must not pin the spawn, even with old settings.
    let mut server = start_in(
        &dir,
        r#"
[performance.chunks]
warm-spawn = true
[worlds."minecraft:overworld".performance.chunks]
warm-spawn = true
"#,
    );
    let config = fs::read_to_string(dir.join(HYBRID_FILE)).unwrap();
    assert!(!config.contains("warm-spawn"));
    server.warm_up();
    server.step_once();
    server.warm_up();
    server.run_in_world(
        WorldId(0),
        Box::new(|world| {
            let at = world.players.level.spawn.0;
            let spawn = hybrid_base::BlockPos::containing(at.x, at.y, at.z).chunk();
            for dx in -4..=4 {
                for dz in -4..=4 {
                    let pos = hybrid_base::ChunkPos::new(spawn.x + dx, spawn.z + dz);
                    assert!(world.chunks().level(pos) > hybrid_world::chunks::MAX_TICKET_LEVEL);
                }
            }
        }),
    );
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn damage_and_death_read_live_player_distances() {
    use hybrid_abi::entities::prop;
    use hybrid_command_exec::CommandFrame;
    use hybrid_game::hooks::{Death, EventKind, GameHooks, HookWorld};
    use hybrid_game::survival::DamageSource;
    use hybrid_plugin_host::api::EntitiesRead;

    #[derive(Default)]
    struct Listener(Mutex<Vec<(EventKind, i64, i64)>>);

    impl Listener {
        fn read(&self, world: HookWorld<'_>, player: u128, kind: EventKind) {
            let stacks = crate::plugins::Stacks::default();
            let view = crate::plugins::LevelView::new(world, 0, 0, &stacks);
            let get = |p| view.get(Uuid::from_u128(player), p).unwrap().i;
            let distances = (
                kind,
                get(prop::PLAYER_VIEW_DISTANCE),
                get(prop::PLAYER_SIMULATION_DISTANCE),
            );
            self.0.lock().unwrap().push(distances);
        }
    }

    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            matches!(kind, EventKind::EntityDamage | EventKind::PlayerDeath)
        }

        fn entity_damage(
            &self,
            world: hybrid_game::hooks::DamageWorld<'_>,
            entity: u128,
            _: &str,
            _: &str,
            amount: f32,
            _: f32,
            _: Option<u128>,
            _: Option<u128>,
        ) -> Option<f32> {
            self.read(world.read(), entity, EventKind::EntityDamage);
            let hybrid_game::hooks::DamageWorld::Level(level) = world else {
                panic!("damage outside the tick must lend the live level");
            };
            let id = level.entities.player_by_uuid(entity).unwrap();
            level.entities.player_mut(id).unwrap().survival.xp.level = 34;
            Some(amount)
        }

        fn player_death(
            &self,
            world: HookWorld<'_>,
            player: u128,
            _: &str,
            _: Option<u128>,
            _: &mut Death,
        ) {
            self.read(world, player, EventKind::PlayerDeath);
        }
    }

    let (dir, mut server) = start("damage-distances", "");
    let uuid = 0x1234;
    let _inbound = server.join_unread("Traveller", uuid, None, 2);
    server.step_until_held(WorldId(0), uuid);
    let Worlds::Sequential(worlds) = &mut server.worlds else {
        unreachable!("sequential test server")
    };
    let world = worlds[0].as_mut().unwrap();
    let listener = Arc::new(Listener::default());
    world.set_rule_view_distance(4);
    world.set_rule_simulation_distance(3);
    let level = world.level_mut();
    level.set_hooks(listener.clone());
    let id = level.entities.player_by_uuid(uuid).unwrap();
    level
        .entities
        .player_mut(id)
        .unwrap()
        .connection
        .movement
        .mark_client_loaded();
    let source = DamageSource::of(server.global.world.level.damage_types.generic);
    let dimension = "minecraft:overworld";
    assert!(server.frame.hurt_player(level, dimension, id, source, 2.0));
    assert_eq!(level.entities.player(id).unwrap().survival.health, 18.0);
    assert_eq!(level.entities.player(id).unwrap().survival.xp.level, 34);
    world.set_rule_view_distance(6);
    world.set_rule_simulation_distance(5);
    server.frame.kill_player(world.level_mut(), dimension, id);
    assert_eq!(
        *listener.0.lock().unwrap(),
        [
            (EventKind::EntityDamage, 4, 3),
            (EventKind::EntityDamage, 6, 5),
            (EventKind::PlayerDeath, 6, 5),
        ]
    );
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn idle_remote_menu_allows_saved_return_after_joint_save() {
    use hybrid_abi::menu_targets::{MenuTarget, menu_owner};
    use hybrid_data::item::ids::OAK_LOG;
    use hybrid_game::item::ItemStack;
    use hybrid_plugin_host::{GlobalWorlds, Text};
    use hybrid_protocol::packets::play::serverbound::{
        ContainerClick, ContainerInput, HashedStack,
    };
    use hybrid_protocol::sets::ServerboundPlay;

    let (dir, mut server) = start("remote-return", "");
    let (viewer, owner) = (1, 2);
    let _viewer = server.join_unread("Viewer", viewer, None, 2);
    let _owner = server.join_unread("Owner", owner, None, 2);
    server.step_until_held(WorldId(0), viewer);
    server.step_until_held(WorldId(0), owner);
    let global = Arc::clone(&server.global);
    let mut destination = to(&server.services(), WorldId(1));
    destination.pos.y = 95.0;
    let pos = hybrid_abi::BlockPos { x: 0, y: 0, z: 0 };
    let spec = MenuTarget {
        size: hybrid_abi::size_of::<MenuTarget>(),
        kind: menu_owner::PLAYER,
        world: destination.world,
        entity: Uuid::from_u128(owner),
        pos,
        other: pos,
        first: 0,
        second: 0,
        reachable: 0,
        session: 1,
    };
    let logs = |count| ItemStack::new(OAK_LOG.0, count);
    let restore = |world: &mut ServerWorld| world.restore_saved(&global, viewer, logs(3), 42);
    let mut worlds = lent::LentWorlds::new(&mut server);
    worlds.lend();
    worlds.move_player_now(owner, &destination).unwrap();
    let target = worlds.world(1).unwrap().entities_mut();
    let other = target.player_by_uuid(owner).unwrap();
    target.player_mut(other).unwrap().inventory.items[0] = logs(7);
    let window = worlds
        .open_remote(viewer, &spec, "minecraft:generic_9x4", Text::Plain("Items"))
        .unwrap();
    let home = worlds.world(0).unwrap().entities_mut();
    let player = home.player_by_uuid(viewer).unwrap();
    let menu = home
        .player_mut(player)
        .unwrap()
        .inventory
        .container
        .as_mut()
        .unwrap();
    menu.remote
        .as_mut()
        .unwrap()
        .push(ServerboundPlay::ContainerClick(Box::new(ContainerClick {
            container_id: i32::try_from(window).unwrap(),
            state_id: 0,
            slot: 0,
            button: 0,
            input: ContainerInput::Pickup,
            changed: Vec::new(),
            carried: HashedStack { item: None },
        })));
    worlds.save_players_now().unwrap();
    worlds.tick_menus();
    let home = worlds.world(0).unwrap();
    assert_eq!(restore(home).unwrap_err().kind(), io::ErrorKind::WouldBlock);
    // Paper's saveData does not fail here: the live state joins the joint save it requests.
    assert!(
        global
            .world
            .level
            .writer()
            .journal()
            .unwrap()
            .independent(0)
            .is_err()
    );
    assert!(home.save_player_data(&global, viewer).unwrap());
    assert_eq!(
        hybrid_game::menu::cursor(home.level(), player),
        Some(logs(7))
    );
    assert!(home.entities().player(player).unwrap().inventory.items[0].is_empty());
    let target = worlds.world(1).unwrap();
    assert!(target.entities().player(other).unwrap().inventory.items[0].is_empty());
    assert!(
        global
            .world
            .level
            .writer()
            .journal()
            .unwrap()
            .independent(1)
            .is_err()
    );
    worlds.save_players_now().unwrap();
    drop(worlds);
    server.global_pre_phase();
    let mut worlds = lent::LentWorlds::new(&mut server);
    worlds.lend();
    let home = worlds.world(0).unwrap();
    assert!(restore(home).unwrap());
    assert!(restore(home).unwrap());
    let inv = &home.entities().player(player).unwrap().inventory;
    assert_eq!(inv.items[0], logs(3));
    assert_eq!(inv.container.as_ref().unwrap().session, spec.session);
    assert_eq!(
        hybrid_game::menu::cursor(home.level(), player),
        Some(logs(7))
    );
    drop(worlds);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
