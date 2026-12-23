//! A minimal server that hosts Hybrid plugins: one world, one player, no game.
//!
//! It shows what a server needs to run plugins through `hybrid-plugin-host`:
//!
//! - [`GlobalSnapshot`] answers the `[global]` functions, also from plugin threads: the server
//!   publishes its players and worlds once per tick and applies the writes plugins queued;
//! - a world type answers the owner-bound functions ([`api::World`], here none);
//! - the server calls the host at its hook points (load, enable, ticks, events, disable).
//!
//! Every function it leaves out answers `UNSUPPORTED`.
//!
//! ```text
//! cargo run -p hybrid-plugin-host --example mini_host -- <folder with plugins>
//! ```

use std::path::PathBuf;
use std::sync::Arc;

use hybrid_abi::{Status, Vec3, WorldHandle, status};
use hybrid_plugin_host::api::{self, Owned, Subject};
use hybrid_plugin_host::{
    EventWorlds, GlobalSnapshot, GlobalWorlds, GlobalWrite, PluginHost, ServerHost, Settings,
    Snapshot, SnapshotPlayer, SnapshotWorld, WorldCreator,
};

/// The one player.
const PLAYER: u128 = 0x0123_4567_89ab_cdef_0123_4567_89ab_cdef;
const NAME: &str = "Alex";

/// What plugin threads may read in this tick.
fn snapshot(tick: u64) -> Snapshot {
    Snapshot {
        tick,
        mspt: 1.0,
        tps: 20.0,
        tick_rate: 20.0,
        max_players: 20,
        respawn_world: Some(MiniWorld::HANDLE),
        players: vec![SnapshotPlayer {
            uuid: PLAYER,
            name: NAME.to_owned(),
            world: MiniWorld::HANDLE,
            game_mode: hybrid_abi::game_mode::SURVIVAL,
            op_level: 0,
            ping: 0,
            pos: Some(Vec3 {
                x: 0.5,
                y: 64.0,
                z: 0.5,
            }),
            eye: Vec3 {
                x: 0.5,
                y: 65.62,
                z: 0.5,
            },
            yaw: 0.0,
            pitch: 0.0,
            alive: true,
            spectator: false,
        }],
        worlds: vec![SnapshotWorld {
            handle: MiniWorld::HANDLE,
            environment: hybrid_abi::worlds::environment::NORMAL,
            flags: 0,
            seed: 0,
            dimension: "minecraft:overworld".to_owned(),
            folder: "world".to_owned(),
            dimension_dir: "world/dimensions/minecraft/overworld".to_owned(),
            uid: 1,
            dimension_type: "minecraft:overworld".to_owned(),
            min_y: -64,
            height: 384,
            time: 0,
            weather: None,
            view_distance: 10,
            simulation_distance: 10,
        }],
    }
}

/// Applies what plugins queued; a real server sends packets, kicks and teleports here.
fn apply(write: GlobalWrite) {
    match write {
        GlobalWrite::Message { text, .. } => println!("[to {NAME}] {}", text.as_text().as_str()),
        GlobalWrite::Broadcast { message } => {
            println!("[broadcast] {}", message.as_text().as_str());
        }
        GlobalWrite::Shutdown { reason } => println!("shutdown: {reason}"),
        other => println!("not applied here: {other:?}"),
    }
}

/// The world: owns everything (one thread runs the whole server).
struct MiniWorld;

impl MiniWorld {
    const HANDLE: WorldHandle = WorldHandle {
        index: 0,
        generation: 1,
    };
}

impl Owned for MiniWorld {
    fn handle(&self) -> WorldHandle {
        Self::HANDLE
    }

    fn owns(&self, _subject: &Subject) -> bool {
        true
    }
}

impl api::AdvancementsRead for MiniWorld {}
impl api::AiRead for MiniWorld {}
impl api::AiWrite for MiniWorld {}
impl api::BlocksRead for MiniWorld {}
impl api::BlocksWrite for MiniWorld {}
impl api::BossBarsRead for MiniWorld {}
impl api::BossBarsWrite for MiniWorld {}
impl api::ChunksRead for MiniWorld {}
impl api::ChunksWrite for MiniWorld {}
impl api::CommandsWrite for MiniWorld {}
impl api::EntitiesRead for MiniWorld {}
impl api::EntitiesWrite for MiniWorld {}
impl api::InventoriesRead for MiniWorld {}
impl api::InventoriesWrite for MiniWorld {}
impl api::MenuTargetsRead for MiniWorld {}
impl api::MenuTargetsWrite for MiniWorld {}
impl api::MenuStorageWrite for MiniWorld {}
impl api::LootRead for MiniWorld {}
impl api::PlayersRead for MiniWorld {}
impl api::PlayersWrite for MiniWorld {}
impl api::RaidsRead for MiniWorld {}
impl api::RaidsWrite for MiniWorld {}
impl api::FakePlayersWorld for MiniWorld {}
impl api::RecipesRead for MiniWorld {}
impl api::RecipesWrite for MiniWorld {}
impl api::StructuresRead for MiniWorld {}
impl api::StructuresWrite for MiniWorld {}
impl api::WorldsRead for MiniWorld {}
impl api::WorldsWrite for MiniWorld {}

/// The worlds for callbacks of the global owner.
struct Worlds<'a>(&'a mut MiniWorld);

impl GlobalWorlds for Worlds<'_> {
    fn lend(&mut self) {}

    fn with_world(
        &mut self,
        world: u32,
        f: &mut dyn FnMut(&mut dyn api::World) -> Status,
    ) -> Status {
        if world == MiniWorld::HANDLE.index {
            f(self.0)
        } else {
            status::NOT_FOUND
        }
    }

    fn open_world(&mut self, _: &WorldCreator<'_>, _: bool) -> std::result::Result<u32, Status> {
        Err(status::UNSUPPORTED)
    }

    fn entity_world(&mut self, entity: u128) -> Option<u32> {
        (entity == PLAYER).then_some(MiniWorld::HANDLE.index)
    }
}

fn main() {
    let dir = std::env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from("plugins"), PathBuf::from);
    let server = Arc::new(GlobalSnapshot::new());
    server.publish(snapshot(0));
    let host = PluginHost::load(
        &dir,
        Settings {
            enabled: true,
            ..Settings::default()
        },
    );
    host.set_server(Arc::clone(&server) as Arc<dyn ServerHost>);
    println!("plugins: {:?}", host.plugins());
    for tree in host.command_trees() {
        println!("command /{} of {}", tree.root.name, tree.plugin);
    }

    let mut world = MiniWorld;
    host.enable_all(&mut Worlds(&mut world));
    if let Some(text) = host.player_join(
        EventWorlds::Own(Some(&mut world)),
        PLAYER,
        NAME,
        r#"{"text":"Alex joined"}"#,
    ) {
        println!("join message: {text:?}");
    }
    for tick in 1..=40 {
        host.run_global_tasks(tick, &mut Worlds(&mut world));
        host.run_world_tasks(&mut world, tick);
        for (_world, task) in server.take_world_tasks() {
            task(&mut world);
        }
        server.take_writes().into_iter().for_each(apply);
        server.publish(snapshot(tick));
    }
    let chat = host.player_chat(
        EventWorlds::Own(Some(&mut world)),
        PLAYER,
        NAME,
        "hello",
        &[PLAYER],
    );
    println!("chat: {chat:?}");
    host.disable_all(&mut Worlds(&mut world));
    server.take_writes().into_iter().for_each(apply);
}
