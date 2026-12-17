//! The trim plugin against a server with a world storage for trims: it reaches the storage on
//! a normal start (load, connect, enable) and `/trim start` plus `/trim confirm` remove the
//! chunks the rules do not keep.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hybrid_abi::WorldHandle;
use hybrid_abi::trim::{
    TrimArea, TrimChunk, TrimRegion, TrimRemoved, TrimRestored, TrimRun, TrimWorld, trim_folder,
    trim_format, trim_keep,
};
use hybrid_plugin_host::api::{self, Caller, Error, Result};
use hybrid_plugin_host::{
    Arg, ArgValue, CommandNode, NoWorlds, PluginHost, Sender, ServerHost, Settings, WorldTask,
    loader,
};

const WORLD: WorldHandle = WorldHandle {
    index: 0,
    generation: 1,
};

/// The chunks of region 0 0: the first was inhabited too long and stays.
const CHUNKS: [((i32, i32), u32); 4] = [
    ((0, 0), trim_keep::INHABITED),
    ((1, 0), trim_keep::NONE),
    ((2, 0), trim_keep::NONE),
    ((3, 0), trim_keep::NONE),
];

#[derive(Default)]
struct Storage {
    /// Stored chunks with their stamps.
    chunks: BTreeMap<(i32, i32), u64>,
    /// `run.json` by trim id.
    runs: BTreeMap<String, Vec<u8>>,
    removed: Vec<(i32, i32)>,
}

/// One overworld with a trim storage in memory; every other function is unsupported.
#[derive(Default)]
struct TrimServer {
    storage: Mutex<Storage>,
    busy_calls: AtomicU32,
}

impl TrimServer {
    fn storage(&self) -> std::sync::MutexGuard<'_, Storage> {
        self.storage.lock().unwrap()
    }
}

fn world(handle: WorldHandle) -> Result<()> {
    if (handle.index, handle.generation) == (WORLD.index, WORLD.generation) {
        Ok(())
    } else {
        Err(Error::not_found("the world is not loaded"))
    }
}

impl api::TrimGlobal for TrimServer {
    fn world(&self, _: &Caller<'_>, w: WorldHandle) -> Result<TrimWorld> {
        world(w)?;
        Ok(TrimWorld {
            size: hybrid_abi::size_of::<TrimWorld>(),
            format: trim_format::ANVIL,
            view_distance: 10,
            plugin_generator: 0,
            free_bytes: u64::MAX,
            backups: 0,
        })
    }

    fn generator(&self, _: &Caller<'_>, w: WorldHandle) -> Result<String> {
        world(w)?;
        Ok(String::new())
    }

    fn dimension(&self, _: &Caller<'_>, w: WorldHandle) -> Result<String> {
        world(w)?;
        Ok("minecraft:overworld".to_owned())
    }

    fn regions(
        &self,
        _: &Caller<'_>,
        w: WorldHandle,
        folder: u32,
        out: &mut dyn FnMut(&TrimRegion),
    ) -> Result<()> {
        world(w)?;
        if folder == trim_folder::REGION {
            out(&TrimRegion {
                size: hybrid_abi::size_of::<TrimRegion>(),
                x: 0,
                z: 0,
            });
        }
        Ok(())
    }

    fn scan_region(
        &self,
        _: &Caller<'_>,
        w: WorldHandle,
        x: i32,
        z: i32,
        _max_inhabited_ticks: i64,
        out: &mut dyn FnMut(&TrimChunk),
    ) -> Result<()> {
        world(w)?;
        let chunks = self.storage().chunks.clone();
        for (pos, keep) in CHUNKS {
            let Some(&stamp) = chunks.get(&pos) else {
                continue;
            };
            if (pos.0 >> 5, pos.1 >> 5) == (x, z) {
                out(&TrimChunk {
                    size: hybrid_abi::size_of::<TrimChunk>(),
                    x: pos.0,
                    z: pos.1,
                    keep,
                    inhabited_ticks: 0,
                    bytes: 4096,
                    stamp,
                });
            }
        }
        Ok(())
    }

    fn places(
        &self,
        _: &Caller<'_>,
        w: WorldHandle,
        _protect_radius: i32,
        _spawn_radius: i32,
        _out: &mut dyn FnMut(&TrimArea),
    ) -> Result<()> {
        world(w)
    }

    fn poi_places(
        &self,
        _: &Caller<'_>,
        w: WorldHandle,
        _x: i32,
        _z: i32,
        _protect_radius: i32,
        _out: &mut dyn FnMut(&TrimArea),
    ) -> Result<()> {
        world(w)
    }

    fn run_create(&self, _: &Caller<'_>, w: WorldHandle) -> Result<String> {
        world(w)?;
        let mut storage = self.storage();
        let id = format!("run-{}", storage.runs.len());
        storage.runs.insert(id.clone(), b"{}".to_vec());
        Ok(id)
    }

    fn runs(&self, _: &Caller<'_>, w: WorldHandle) -> Result<String> {
        world(w)?;
        let ids: Vec<String> = self.storage().runs.keys().cloned().collect();
        Ok(ids.join("\n"))
    }

    fn run_info(&self, _: &Caller<'_>, w: WorldHandle, run: &str) -> Result<TrimRun> {
        world(w)?;
        if !self.storage().runs.contains_key(run) {
            return Err(Error::not_found("no such trim"));
        }
        Ok(TrimRun {
            size: hybrid_abi::size_of::<TrimRun>(),
            created: 0,
            bytes: 0,
        })
    }

    fn run_read(&self, _: &Caller<'_>, w: WorldHandle, run: &str) -> Result<Vec<u8>> {
        world(w)?;
        self.storage()
            .runs
            .get(run)
            .cloned()
            .ok_or_else(|| Error::not_found("no such trim"))
    }

    fn run_write(&self, _: &Caller<'_>, w: WorldHandle, run: &str, json: &[u8]) -> Result<()> {
        world(w)?;
        match self.storage().runs.get_mut(run) {
            Some(stored) => {
                json.clone_into(stored);
                Ok(())
            }
            None => Err(Error::not_found("no such trim")),
        }
    }

    fn remove(
        &self,
        _: &Caller<'_>,
        w: WorldHandle,
        _run: &str,
        chunks: &[i64],
        stamps: &[u64],
        _max_inhabited_ticks: i64,
    ) -> Result<TrimRemoved> {
        world(w)?;
        let mut storage = self.storage();
        let mut removed = 0;
        for (&packed, &stamp) in chunks.iter().zip(stamps) {
            #[allow(
                clippy::cast_possible_truncation,
                reason = "ChunkPos.toLong: x in the low 32 bits, z in the high ones"
            )]
            let pos = (packed as i32, (packed >> 32) as i32);
            if storage.chunks.get(&pos) == Some(&stamp) {
                storage.chunks.remove(&pos);
                storage.removed.push(pos);
                removed += 1;
            }
        }
        Ok(TrimRemoved {
            size: hybrid_abi::size_of::<TrimRemoved>(),
            removed,
            freed: removed * 4096,
            gone: 0,
        })
    }

    fn undo_files(&self, _: &Caller<'_>, w: WorldHandle, _run: &str) -> Result<u32> {
        world(w)?;
        Ok(0)
    }

    fn restore(
        &self,
        _: &Caller<'_>,
        w: WorldHandle,
        _run: &str,
        _index: u32,
    ) -> Result<TrimRestored> {
        world(w)?;
        Err(Error::unsupported())
    }

    fn busy(&self, _: &Caller<'_>) -> Result<bool> {
        self.busy_calls.fetch_add(1, Ordering::Relaxed);
        Ok(false)
    }
}

impl api::WorldsGlobal for TrimServer {
    fn list(&self, _: &Caller<'_>, out: &mut dyn FnMut(&WorldHandle)) -> Result<()> {
        out(&WORLD);
        Ok(())
    }
}

impl api::WorldHandles for TrimServer {
    fn current_handle(&self, index: u32) -> Option<WorldHandle> {
        (index == WORLD.index).then_some(WORLD)
    }
}

impl api::AdvancementsGlobal for TrimServer {}
impl api::BedrockGlobal for TrimServer {}
impl api::BlocksGlobal for TrimServer {}
impl api::BossBarsGlobal for TrimServer {}
impl api::ChunksGlobal for TrimServer {}
impl api::ClientGlobal for TrimServer {}
impl api::CommandsGlobal for TrimServer {}
impl api::DataGlobal for TrimServer {}
impl api::HostingGlobal for TrimServer {}
impl api::InventoriesGlobal for TrimServer {}
impl api::MenuStorageGlobal for TrimServer {}
impl api::ItemsGlobal for TrimServer {}
impl api::MapsGlobal for TrimServer {}
impl api::NetworkGlobal for TrimServer {}
impl api::PlayersGlobal for TrimServer {}
impl api::RecipesGlobal for TrimServer {}
impl api::SchedulerGlobal for TrimServer {}
impl api::ScoreboardGlobal for TrimServer {}
impl api::ServerGlobal for TrimServer {}
impl api::EntitiesGlobal for TrimServer {}
impl api::StructuresGlobal for TrimServer {}

impl ServerHost for TrimServer {
    fn spawn_background(&self, job: Box<dyn FnOnce() + Send>) {
        hybrid_platform::thread::named("plugin-background".to_owned())
            .spawn(job)
            .unwrap();
    }

    fn shutdown(&self, _reason: &str) {}

    fn run_on_world(&self, _world: u32, _task: WorldTask) -> bool {
        false
    }

    fn plugin_disabled(&self, _plugin: &str) {}

    fn is_operator(&self, _player: u128) -> bool {
        true
    }

    fn player_world(&self, _player: u128) -> Option<u32> {
        None
    }
}

/// The command key of `path` (literals and argument names) in the plugin's trees.
fn command_key(host: &PluginHost, path: &[&str]) -> u32 {
    let trees = host.command_trees();
    let root = &trees.iter().find(|t| t.root.name == path[0]).unwrap().root;
    let node = path[1..].iter().fold(root, |node: &CommandNode, name| {
        node.children.iter().find(|c| c.name == *name).unwrap()
    });
    node.executes.unwrap()
}

/// Runs `/trim <sub> overworld` from the console.
fn trim(host: &PluginHost, sub: &str) {
    let key = command_key(host, &["trim", sub, "world"]);
    let args = [Arg {
        name: "world".to_owned(),
        value: ArgValue::Text("overworld".to_owned()),
    }];
    host.execute_command(
        key,
        &Sender::default(),
        &format!("trim {sub} overworld"),
        &args,
        None,
    );
}

/// Waits up to 30 seconds for `done`, doing `step` before each look.
fn wait_for(what: &str, mut step: impl FnMut(), mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        step();
        if done() {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The trim plugin (`plugins/hybrid-trim`) loads through the ABI with its `/trim` command,
/// reaches the server's world storage once it is enabled (never during `load`, before the
/// server is connected) and trims a world end to end: `start` scans, `confirm` removes the
/// chunks the rules do not keep and records the finished trim in its `run.json`.
#[test]
fn trim_plugin_trims_through_the_server() {
    super::build(&["hybrid-trim".to_owned()]);
    let dir = std::env::temp_dir().join(format!("hybrid-plugin-trim-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let plugins = dir.join("plugins");
    let folder = super::root().join("plugins/hybrid-trim");
    let library = super::target()
        .join("debug")
        .join(loader::library_file(&super::library_name(&folder)));
    let id = super::install(&plugins, &folder, &library);
    let host = PluginHost::load(
        &plugins,
        Settings {
            enabled: true,
            skip_crashed: false,
            data_version: 1,
            ..Settings::default()
        },
    );
    assert_eq!(host.plugins(), [id]);
    assert!(host.command_trees().iter().any(|t| t.root.name == "trim"));

    let server = Arc::new(TrimServer::default());
    server.storage().chunks = CHUNKS.iter().map(|&(pos, _)| (pos, 1)).collect();
    host.set_server(Arc::clone(&server) as Arc<dyn ServerHost>);
    host.enable_all(&mut NoWorlds);
    super::assert_sleep_safe(&host);
    assert!(
        server.busy_calls.load(Ordering::Relaxed) > 0,
        "the plugin did not reach the trim storage when it was enabled"
    );

    trim(&host, "start");
    // The plan exists once the scan thread is done; until then `confirm` is refused.
    wait_for(
        "the trim to start",
        || trim(&host, "confirm"),
        || !server.storage().runs.is_empty(),
    );
    wait_for(
        "the trim to finish",
        || {},
        || {
            let storage = server.storage();
            storage
                .runs
                .values()
                .any(|json| String::from_utf8_lossy(json).contains(r#""state":"done""#))
        },
    );
    {
        let mut storage = server.storage();
        storage.removed.sort_unstable();
        assert_eq!(storage.removed, [(1, 0), (2, 0), (3, 0)]);
        assert_eq!(storage.chunks.keys().copied().collect::<Vec<_>>(), [(0, 0)]);
    }
    wait_for(
        "the trim to let the server sleep",
        || {},
        || !host.holds_awake(),
    );
    host.disable_all(&mut NoWorlds);
    let _ = std::fs::remove_dir_all(&dir);
}
