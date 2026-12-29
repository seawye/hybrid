//! Builds `plugins/scp/scp-bundle` as a real `cdylib` and verifies end-to-end through `PluginHost`:
//! 1. Configuration-phase `scp:handshake/v1` (`ConfigStart -> ServerHello -> ClientHello -> ServerAccept + release_configuration`,
//!    and incompatible `ClientHello -> ProtocolReject + disconnect_connection`).
//! 2. Full SCP round lifecycle (`Lobby -> ActiveRound -> RoleAssign -> SCP-173 blink/freeze & lethal snap ->
//!    SCP-096 trigger -> Keycard Door -> Alpha Warhead -> Radio/Comms -> RoundEnding -> deterministic cleanup/reset`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "an integration test: a failed step fails it"
)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use hybrid_abi::entities::DamageSpec;
use hybrid_abi::events::event;
use hybrid_abi::worlds::{RayHit, RaySpec, ray_hit};
use hybrid_abi::{
    BlockPos, BlockState as AbiBlockState, Location as AbiLocation, Uuid, Vec3, WorldHandle,
};
use hybrid_plugin_host::api::{self, Caller, Owned, Result, Subject};
use hybrid_plugin_host::{
    Arg, ArgValue, EventWorlds, GameEvent, GlobalWorlds, PluginHost, Sender, ServerHost, Settings,
    Text, WorldTask, loader,
};

const MAGIC: u16 = 0x5343;
const SCHEMA_VERSION: u16 = 1;
const ALL_BASELINE_FEATURES: u64 = 0x7F;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scp_target() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| root().join("plugins/scp/target"), PathBuf::from)
}

fn build_scp_bundle() -> PathBuf {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT
        .get_or_init(|| {
            let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
            let target_dir = scp_target();
            let status = Command::new(cargo)
                .current_dir(root())
                .env("CARGO_PROFILE_DEV_DEBUG", "0")
                .env("CARGO_INCREMENTAL", "0")
                .args([
                    "build",
                    "-q",
                    "--manifest-path",
                    "plugins/scp/Cargo.toml",
                    "-p",
                    "scp-bundle",
                    "--target-dir",
                ])
                .arg(&target_dir)
                .status()
                .expect("cargo build scp-bundle");
            assert!(status.success(), "scp-bundle failed to compile");
            target_dir
                .join("debug")
                .join(loader::library_file("scp_bundle"))
        })
        .clone()
}

fn install_scp_bundle(tag: &str, built_lib: &Path, config_toml: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hybrid-scp-bundle-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let plugin_dir = dir.join("plugins/scp-bundle");
    std::fs::create_dir_all(&plugin_dir).unwrap();
    let src_dir = root().join("plugins/scp/scp-bundle");
    std::fs::copy(src_dir.join("plugin.toml"), plugin_dir.join("plugin.toml")).unwrap();
    std::fs::write(plugin_dir.join("config.toml"), config_toml).unwrap();
    std::fs::copy(
        built_lib,
        plugin_dir.join(loader::library_file("scp_bundle")),
    )
    .unwrap();
    dir
}

// --- Minimal SCP wire codec helpers (avoids unpublished dep in hybrid-plugin-host) ---

fn write_var_u32(out: &mut Vec<u8>, mut v: u32) {
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
}

fn encode_packet(msg_type: u8, seq: u32, body: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(&MAGIC.to_be_bytes());
    out.extend_from_slice(&SCHEMA_VERSION.to_be_bytes());
    out.push(msg_type);
    out.extend_from_slice(&seq.to_be_bytes());
    body(&mut out);
    out
}

fn encode_client_hello(major: u16, minor: u16, features: u64) -> Vec<u8> {
    encode_packet(0x02, 1, |w| {
        w.extend_from_slice(&major.to_be_bytes());
        w.extend_from_slice(&minor.to_be_bytes());
        let ver = "0.1.0-client";
        write_var_u32(w, u32::try_from(ver.len()).unwrap());
        w.extend_from_slice(ver.as_bytes());
        w.extend_from_slice(&features.to_be_bytes());
        w.extend_from_slice(&[0u8; 32]);
    })
}

fn encode_blink_report(blinking: bool, remaining_ms: u16) -> Vec<u8> {
    encode_packet(0x10, 1, |w| {
        w.push(u8::from(blinking));
        w.extend_from_slice(&remaining_ms.to_be_bytes());
    })
}

fn encode_door_interact(x: i32, y: i32, z: i32, keycard_slot: u8) -> Vec<u8> {
    encode_packet(0x10, 1, |w| {
        w.extend_from_slice(&x.to_be_bytes());
        w.extend_from_slice(&y.to_be_bytes());
        w.extend_from_slice(&z.to_be_bytes());
        w.push(keycard_slot);
    })
}

fn encode_warhead_switch(action: u8) -> Vec<u8> {
    encode_packet(0x12, 1, |w| {
        w.push(action);
    })
}

fn encode_radio_control(power: bool, channel: u8, ptt_mode: u8) -> Vec<u8> {
    encode_packet(0x10, 1, |w| {
        w.push(u8::from(power));
        w.push(channel);
        w.push(ptt_mode);
    })
}

fn parse_header(bytes: &[u8]) -> (u8, u32, &[u8]) {
    assert!(bytes.len() >= 9, "SCP packet shorter than 9-byte header");
    let magic = u16::from_be_bytes([bytes[0], bytes[1]]);
    let schema = u16::from_be_bytes([bytes[2], bytes[3]]);
    assert_eq!(magic, MAGIC);
    assert_eq!(schema, SCHEMA_VERSION);
    let msg_type = bytes[4];
    let seq = u32::from_be_bytes([bytes[5], bytes[6], bytes[7], bytes[8]]);
    (msg_type, seq, &bytes[9..])
}

fn read_var_u32(buf: &[u8]) -> (u32, &[u8]) {
    let mut val = 0u32;
    for (i, &b) in buf.iter().take(5).enumerate() {
        val |= u32::from(b & 0x7F) << (i * 7);
        if b & 0x80 == 0 {
            return (val, &buf[i + 1..]);
        }
    }
    panic!("malformed varint");
}

fn read_str(buf: &[u8]) -> (&str, &[u8]) {
    let (len, rest) = read_var_u32(buf);
    let len = len as usize;
    let s = std::str::from_utf8(&rest[..len]).unwrap();
    (s, &rest[len..])
}

// --- Mock Hybrid ServerHost + World ---

#[derive(Default)]
struct RecordedState {
    holds: Vec<(u32, u64)>,
    releases: Vec<(u32, u64)>,
    config_messages: Vec<(u64, String, Vec<u8>)>,
    disconnects: Vec<(u64, String)>,
    play_messages: Vec<(u128, String, Vec<u8>)>,
    kicks: Vec<(u128, String)>,
    teleports: Vec<(u128, [f64; 3])>,
    damages: Vec<(u128, f32)>,
    blocks_set: usize,
    locations: HashMap<u128, AbiLocation>,
}

struct IntegrationServer {
    world_handle: WorldHandle,
    los_clear: AtomicBool,
    state: Mutex<RecordedState>,
}

impl IntegrationServer {
    fn new() -> Self {
        Self {
            world_handle: WorldHandle {
                index: 0,
                generation: 1,
            },
            los_clear: AtomicBool::new(true),
            state: Mutex::new(RecordedState::default()),
        }
    }

    fn set_player_pose(&self, uuid: u128, pos: [f64; 3], yaw: f32, pitch: f32) {
        self.state.lock().unwrap().locations.insert(
            uuid,
            AbiLocation {
                world: self.world_handle,
                pos: Vec3 {
                    x: pos[0],
                    y: pos[1],
                    z: pos[2],
                },
                yaw,
                pitch,
            },
        );
    }

    fn take_play_messages(&self) -> Vec<(u128, String, Vec<u8>)> {
        std::mem::take(&mut self.state.lock().unwrap().play_messages)
    }

    fn take_damages(&self) -> Vec<(u128, f32)> {
        std::mem::take(&mut self.state.lock().unwrap().damages)
    }
}

impl api::WorldHandles for IntegrationServer {
    fn current_handle(&self, index: u32) -> Option<WorldHandle> {
        (index == 0).then_some(self.world_handle)
    }
}

impl api::AdvancementsGlobal for IntegrationServer {}
impl api::BedrockGlobal for IntegrationServer {}
impl api::BossBarsGlobal for IntegrationServer {}
impl api::ChunksGlobal for IntegrationServer {}
impl api::ClientGlobal for IntegrationServer {}
impl api::CommandsGlobal for IntegrationServer {}
impl api::DataGlobal for IntegrationServer {}
impl api::EntitiesGlobal for IntegrationServer {}
impl api::HostingGlobal for IntegrationServer {}
impl api::InventoriesGlobal for IntegrationServer {}
impl api::ItemsGlobal for IntegrationServer {}
impl api::MapsGlobal for IntegrationServer {}
impl api::MenuStorageGlobal for IntegrationServer {}
impl api::RecipesGlobal for IntegrationServer {}
impl api::SchedulerGlobal for IntegrationServer {}
impl api::ScoreboardGlobal for IntegrationServer {}
impl api::StructuresGlobal for IntegrationServer {}
impl api::TrimGlobal for IntegrationServer {}

impl api::BlocksGlobal for IntegrationServer {
    fn parse_state(&self, _caller: &Caller<'_>, _name: &str) -> Result<AbiBlockState> {
        Ok(1)
    }
}

impl api::ServerGlobal for IntegrationServer {
    fn broadcast(&self, _caller: &Caller<'_>, _message: Text<'_>) -> Result<()> {
        Ok(())
    }
}

impl api::WorldsGlobal for IntegrationServer {
    fn list(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&WorldHandle)) -> Result<()> {
        out(&self.world_handle);
        Ok(())
    }
}

impl api::NetworkGlobal for IntegrationServer {
    fn hold_configuration(&self, caller: &Caller<'_>, connection: u64) -> Result<()> {
        self.state
            .lock()
            .unwrap()
            .holds
            .push((caller.number(), connection));
        Ok(())
    }

    fn release_configuration(&self, caller: &Caller<'_>, connection: u64) -> Result<()> {
        self.state
            .lock()
            .unwrap()
            .releases
            .push((caller.number(), connection));
        Ok(())
    }

    fn send_config_plugin_message(
        &self,
        _caller: &Caller<'_>,
        connection: u64,
        channel: &str,
        data: &[u8],
    ) -> Result<()> {
        self.state.lock().unwrap().config_messages.push((
            connection,
            channel.to_owned(),
            data.to_vec(),
        ));
        Ok(())
    }

    fn disconnect_connection(
        &self,
        _caller: &Caller<'_>,
        connection: u64,
        reason: Text<'_>,
    ) -> Result<()> {
        self.state
            .lock()
            .unwrap()
            .disconnects
            .push((connection, reason.as_str().to_owned()));
        Ok(())
    }

    fn send_plugin_message(
        &self,
        _caller: &Caller<'_>,
        player: Uuid,
        channel: &str,
        data: &[u8],
    ) -> Result<()> {
        self.state.lock().unwrap().play_messages.push((
            player.to_u128(),
            channel.to_owned(),
            data.to_vec(),
        ));
        Ok(())
    }
}

impl api::PlayersGlobal for IntegrationServer {
    fn send_message(&self, _caller: &Caller<'_>, _player: Uuid, _message: Text<'_>) -> Result<()> {
        Ok(())
    }

    fn kick(&self, _caller: &Caller<'_>, player: Uuid, reason: Text<'_>) -> Result<()> {
        self.state
            .lock()
            .unwrap()
            .kicks
            .push((player.to_u128(), reason.as_str().to_owned()));
        Ok(())
    }

    fn move_to(&self, _caller: &Caller<'_>, player: Uuid, to: &AbiLocation) -> Result<()> {
        let mut st = self.state.lock().unwrap();
        st.teleports
            .push((player.to_u128(), [to.pos.x, to.pos.y, to.pos.z]));
        st.locations.insert(player.to_u128(), *to);
        Ok(())
    }
}

impl ServerHost for IntegrationServer {
    fn spawn_background(&self, job: Box<dyn FnOnce() + Send>) {
        hybrid_platform::thread::named("scp-int-bg".to_owned())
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
        Some(0)
    }
}

struct IntegrationWorld {
    server: Arc<IntegrationServer>,
}

impl Owned for IntegrationWorld {
    fn handle(&self) -> WorldHandle {
        self.server.world_handle
    }

    fn owns(&self, _subject: &Subject) -> bool {
        true
    }
}

impl api::AdvancementsRead for IntegrationWorld {}
impl api::AiRead for IntegrationWorld {}
impl api::AiWrite for IntegrationWorld {}
impl api::BlocksRead for IntegrationWorld {}
impl api::BossBarsRead for IntegrationWorld {}
impl api::BossBarsWrite for IntegrationWorld {}
impl api::ChunksRead for IntegrationWorld {}
impl api::ChunksWrite for IntegrationWorld {}
impl api::CommandsWrite for IntegrationWorld {}
impl api::InventoriesRead for IntegrationWorld {}
impl api::InventoriesWrite for IntegrationWorld {}
impl api::LootRead for IntegrationWorld {}
impl api::MenuStorageWrite for IntegrationWorld {}
impl api::MenuTargetsRead for IntegrationWorld {}
impl api::MenuTargetsWrite for IntegrationWorld {}
impl api::PlayersRead for IntegrationWorld {}
impl api::PlayersWrite for IntegrationWorld {}
impl api::RaidsRead for IntegrationWorld {}
impl api::RaidsWrite for IntegrationWorld {}
impl api::RecipesRead for IntegrationWorld {}
impl api::RecipesWrite for IntegrationWorld {}
impl api::StructuresRead for IntegrationWorld {}
impl api::StructuresWrite for IntegrationWorld {}
impl api::WorldsWrite for IntegrationWorld {}

impl api::BlocksWrite for IntegrationWorld {
    fn set(
        &mut self,
        _world: WorldHandle,
        _pos: BlockPos,
        _state: AbiBlockState,
        _mode: u32,
    ) -> Result<bool> {
        self.server.state.lock().unwrap().blocks_set += 1;
        Ok(true)
    }
}

impl api::EntitiesRead for IntegrationWorld {
    fn location(&self, entity: Uuid) -> Result<AbiLocation> {
        Ok(self
            .server
            .state
            .lock()
            .unwrap()
            .locations
            .get(&entity.to_u128())
            .copied()
            .unwrap_or(AbiLocation {
                world: self.server.world_handle,
                pos: Vec3 {
                    x: 0.0,
                    y: 80.0,
                    z: 0.0,
                },
                yaw: 0.0,
                pitch: 0.0,
            }))
    }
}

impl api::EntitiesWrite for IntegrationWorld {
    fn damage(&mut self, entity: Uuid, amount: f32, _source: &DamageSpec) -> Result<bool> {
        self.server
            .state
            .lock()
            .unwrap()
            .damages
            .push((entity.to_u128(), amount));
        Ok(true)
    }
}

impl api::WorldsRead for IntegrationWorld {
    fn raytrace(&self, _world: WorldHandle, ray: &RaySpec) -> Result<RayHit> {
        let clear = self.server.los_clear.load(Ordering::Acquire);
        Ok(RayHit {
            size: u32::try_from(size_of::<RayHit>()).unwrap(),
            kind: if clear { ray_hit::MISS } else { ray_hit::BLOCK },
            pos: ray.to,
            block: BlockPos { x: 0, y: 0, z: 0 },
            face: 0,
            entity: Uuid::NIL,
        })
    }
}

struct IntegrationGlobalWorlds {
    world: IntegrationWorld,
}

impl GlobalWorlds for IntegrationGlobalWorlds {
    fn lend(&mut self) {}

    fn with_world(
        &mut self,
        world: u32,
        f: &mut dyn FnMut(&mut dyn api::World) -> hybrid_abi::Status,
    ) -> hybrid_abi::Status {
        if world == 0 {
            f(&mut self.world)
        } else {
            hybrid_abi::status::NOT_FOUND
        }
    }

    fn open_world(
        &mut self,
        _creator: &hybrid_plugin_host::WorldCreator<'_>,
        _create: bool,
    ) -> std::result::Result<u32, hybrid_abi::Status> {
        Err(hybrid_abi::status::UNSUPPORTED)
    }

    fn entity_world(&mut self, _entity: u128) -> Option<u32> {
        Some(0)
    }
}

fn find_exec_id(trees: &[hybrid_plugin_host::CommandTree], name: &str) -> u32 {
    fn walk(node: &hybrid_plugin_host::CommandNode) -> Option<u32> {
        if let Some(id) = node.executes {
            return Some(id);
        }
        node.children.iter().find_map(walk)
    }
    let tree = trees
        .iter()
        .find(|t| t.root.name == name)
        .unwrap_or_else(|| panic!("missing command tree /{name}"));
    walk(&tree.root).unwrap_or_else(|| panic!("missing executes node for /{name}"))
}

fn move_player(
    host: &PluginHost,
    server: &IntegrationServer,
    world: &mut IntegrationWorld,
    uuid: u128,
    pos: [f64; 3],
    yaw: f32,
    pitch: f32,
) -> bool {
    server.set_player_pose(uuid, pos, yaw, pitch);
    let mut ev = GameEvent {
        kind: event::PLAYER_MOVE,
        entity: uuid,
        player: uuid,
        from: hybrid_plugin_host::Location {
            world: 0,
            pos,
            yaw,
            pitch,
        },
        to: hybrid_plugin_host::Location {
            world: 0,
            pos,
            yaw,
            pitch,
        },
        ..Default::default()
    };
    host.game_event(Some(world), &mut ev);
    ev.cancelled
}

#[test]
fn scp_bundle_configuration_handshake_accept_and_reject() {
    let built_lib = build_scp_bundle();
    let cfg = "\
[round]
min_players = 2
lobby_countdown_secs = 1
max_round_secs = 60
ending_secs = 1
respawn_wave_secs = 30

[handshake]
enforce_scp_client = true
allow_play_handshake_fallback = false
timeout_secs = 5

[facility]
build_rooms_on_enable = false
";
    let dir = install_scp_bundle("hs", &built_lib, cfg);
    let host = PluginHost::load(
        &dir.join("plugins"),
        Settings {
            enabled: true,
            data_version: 1,
            ..Settings::default()
        },
    );
    assert_eq!(host.plugins(), vec!["scp-bundle"]);

    let server = Arc::new(IntegrationServer::new());
    host.set_server(Arc::clone(&server) as Arc<dyn hybrid_plugin_host::ServerHost>);
    let mut globals = IntegrationGlobalWorlds {
        world: IntegrationWorld {
            server: Arc::clone(&server),
        },
    };
    host.enable_all(&mut globals);

    assert_eq!(host.config_channels(), vec!["scp:handshake/v1"]);
    assert!(host.wants_config_start());
    assert!(host.wants_config_channel("scp:handshake/v1"));

    // 1. Compatible ClientHello -> ServerHello -> ClientHello -> ServerAccept + release_configuration
    let alice = 0xA11CE_u128;
    host.config_start(101, alice, "Alice", "127.0.0.1:101", 775, false);
    let valid_hello = encode_client_hello(1, 0, ALL_BASELINE_FEATURES);
    host.config_plugin_message(101, alice, "scp:handshake/v1", &valid_hello);

    // 2. Incompatible ClientHello -> ServerHello -> bad ClientHello -> ProtocolReject + disconnect_connection
    let bob = 0xB0B_u128;
    host.config_start(202, bob, "Bob", "127.0.0.1:202", 775, false);
    let bad_hello = encode_client_hello(2, 0, ALL_BASELINE_FEATURES);
    host.config_plugin_message(202, bob, "scp:handshake/v1", &bad_hello);

    let st = server.state.lock().unwrap();
    assert_eq!(st.holds.len(), 2);
    assert_eq!(st.holds[0].1, 101);
    assert_eq!(st.holds[1].1, 202);
    assert_eq!(st.releases.len(), 1);
    assert_eq!(st.releases[0].1, 101);
    assert_eq!(st.disconnects.len(), 1);
    assert_eq!(st.disconnects[0].0, 202);
    assert!(st.disconnects[0].1.contains("Incompatible SCP protocol"));

    // Verify exact ServerHello, ServerAccept, and ProtocolReject messages emitted on scp:handshake/v1
    let alice_msgs: Vec<&[u8]> = st
        .config_messages
        .iter()
        .filter(|(c, ch, _)| *c == 101 && ch == "scp:handshake/v1")
        .map(|(_, _, b)| b.as_slice())
        .collect();
    assert_eq!(alice_msgs.len(), 2);
    assert_eq!(parse_header(alice_msgs[0]).0, 0x01); // ServerHello
    let (accept_type, _, accept_body) = parse_header(alice_msgs[1]);
    assert_eq!(accept_type, 0x03); // ServerAccept
    assert_eq!(
        u64::from_be_bytes(accept_body[0..8].try_into().unwrap()),
        ALL_BASELINE_FEATURES
    );
    assert_eq!(
        u16::from_be_bytes(accept_body[16..18].try_into().unwrap()),
        20
    );

    let bob_msgs: Vec<&[u8]> = st
        .config_messages
        .iter()
        .filter(|(c, ch, _)| *c == 202 && ch == "scp:handshake/v1")
        .map(|(_, _, b)| b.as_slice())
        .collect();
    assert_eq!(bob_msgs.len(), 2);
    assert_eq!(parse_header(bob_msgs[0]).0, 0x01); // ServerHello
    let (rej_type, _, rej_body) = parse_header(bob_msgs[1]);
    assert_eq!(rej_type, 0x04); // ProtocolReject
    assert_eq!(u16::from_be_bytes([rej_body[0], rej_body[1]]), 4001);
    let (reason, _) = read_str(&rej_body[2..]);
    assert!(reason.contains("Incompatible SCP protocol"));

    drop(st);
    host.disable_all(&mut globals);
    let _ = std::fs::remove_dir_all(&dir);
}

struct E2eContext {
    dir: PathBuf,
    host: PluginHost,
    server: Arc<IntegrationServer>,
    world: IntegrationWorld,
    globals: IntegrationGlobalWorlds,
    round_cmd: u32,
}

fn setup_e2e_round(alice: u128, bob: u128, carol: u128, dave: u128) -> E2eContext {
    let built_lib = build_scp_bundle();
    let cfg = "\
[round]
min_players = 2
lobby_countdown_secs = 1
max_round_secs = 300
ending_secs = 1
respawn_wave_secs = 120

[handshake]
enforce_scp_client = true
allow_play_handshake_fallback = false
timeout_secs = 5

[facility]
build_rooms_on_enable = false
";
    let dir = install_scp_bundle("e2e", &built_lib, cfg);
    let host = PluginHost::load(
        &dir.join("plugins"),
        Settings {
            enabled: true,
            data_version: 1,
            ..Settings::default()
        },
    );

    let server = Arc::new(IntegrationServer::new());
    host.set_server(Arc::clone(&server) as Arc<dyn hybrid_plugin_host::ServerHost>);
    let mut world = IntegrationWorld {
        server: Arc::clone(&server),
    };
    let mut globals = IntegrationGlobalWorlds {
        world: IntegrationWorld {
            server: Arc::clone(&server),
        },
    };
    host.enable_all(&mut globals);

    let players = [
        (1u64, alice, "Alice"),
        (2u64, bob, "Bob"),
        (3u64, carol, "Carol"),
        (4u64, dave, "Dave"),
    ];

    // 1. Complete Configuration handshake for all 4 players, then join Play
    let valid_hello = encode_client_hello(1, 0, ALL_BASELINE_FEATURES);
    for &(conn, uuid, name) in &players {
        host.config_start(conn, uuid, name, "127.0.0.1:25565", 775, false);
        host.config_plugin_message(conn, uuid, "scp:handshake/v1", &valid_hello);
        host.player_join(EventWorlds::Own(Some(&mut world)), uuid, name, "");
    }
    assert_eq!(
        server.state.lock().unwrap().kicks,
        Vec::<(u128, String)>::new()
    );

    // 2. Advance Lobby countdown (1s = 20 ticks) -> ActiveRound + RoleAssign
    let _ = server.take_play_messages();
    for tick in 1..=25u64 {
        host.run_world_tasks(&mut world, tick);
    }
    let start_msgs = server.take_play_messages();
    let role_assigns = start_msgs
        .iter()
        .filter(|(_, ch, bytes)| ch == "scp:role/v1" && parse_header(bytes).0 == 0x01)
        .count();
    assert_eq!(role_assigns, 4, "all 4 players must receive RoleAssign");
    let active_round_broadcast = start_msgs.iter().any(|(_, ch, bytes)| {
        if ch != "scp:role/v1" {
            return false;
        }
        let (t, _, body) = parse_header(bytes);
        t == 0x02 && body[0] == 1 // RoundPhase::ActiveRound == 1
    });
    assert!(active_round_broadcast, "RoundState(ActiveRound) emitted");

    // 3. Deterministically assign roles for targeted E2E mechanics via /forceclass
    let trees = host.command_trees();
    let fc_cmd = find_exec_id(&trees, "forceclass");
    let round_cmd = find_exec_id(&trees, "round");
    for (uuid, role_name) in [
        (alice, "scp173"),
        (bob, "scp096"),
        (carol, "mtfcaptain"),
        (dave, "classd"),
    ] {
        let res = host.execute_command(
            fc_cmd,
            &Sender::default(),
            role_name,
            &[
                Arg {
                    name: "target".to_owned(),
                    value: ArgValue::Players(vec![uuid]),
                },
                Arg {
                    name: "role".to_owned(),
                    value: ArgValue::Text(role_name.to_owned()),
                },
            ],
            Some(&mut world),
        );
        assert_eq!(res, Some(1), "forceclass {role_name} succeeded");
    }

    E2eContext {
        dir,
        host,
        server,
        world,
        globals,
        round_cmd,
    }
}

fn verify_scp173_and_scp096_e2e(
    ctx: &mut E2eContext,
    alice: u128,
    bob: u128,
    carol: u128,
    dave: u128,
) {
    // Move Bob and Carol far away initially so they don't interfere with SCP-173 test
    assert!(!move_player(
        &ctx.host,
        &ctx.server,
        &mut ctx.world,
        bob,
        [100.0, 32.0, 100.0],
        0.0,
        0.0
    ));
    assert!(!move_player(
        &ctx.host,
        &ctx.server,
        &mut ctx.world,
        carol,
        [200.0, 48.0, 200.0],
        0.0,
        0.0
    ));

    // 4. SCP-173 blink/freeze & lethal snap
    ctx.server.los_clear.store(true, Ordering::Release);
    assert!(!move_player(
        &ctx.host,
        &ctx.server,
        &mut ctx.world,
        alice,
        [0.0, 16.0, 2.5],
        0.0,
        0.0
    ));
    assert!(!move_player(
        &ctx.host,
        &ctx.server,
        &mut ctx.world,
        dave,
        [0.0, 16.0, 0.0],
        0.0,
        0.0
    )); // Dave looks +Z right at Alice (SCP-173)
    let _ = ctx.server.take_damages();
    ctx.host.run_world_tasks(&mut ctx.world, 26);
    assert!(
        ctx.server.take_damages().is_empty(),
        "observed SCP-173 must not snap"
    );
    // Attempting to move SCP-173 while observed must be cancelled
    let cancelled_173_move = move_player(
        &ctx.host,
        &ctx.server,
        &mut ctx.world,
        alice,
        [0.0, 16.0, 1.5],
        0.0,
        0.0,
    );
    assert!(cancelled_173_move, "observed SCP-173 movement must freeze");

    // Dave blinks -> server performs lethal snap
    let blink_on = encode_blink_report(true, 250);
    ctx.host.plugin_message(
        EventWorlds::Own(Some(&mut ctx.world)),
        dave,
        "scp:entity/v1",
        &blink_on,
    );
    ctx.host.run_world_tasks(&mut ctx.world, 27);
    let damages = ctx.server.take_damages();
    assert!(
        damages.iter().any(|(v, amt)| *v == dave && *amt >= 1000.0),
        "blinking viewer within snap range must be lethally snapped: {damages:?}"
    );
    ctx.host.player_death(
        Some(&mut ctx.world),
        0,
        dave,
        "generic",
        Some(alice),
        "",
        false,
    );

    // 5. SCP-096 trigger: Carol looks directly at Bob (SCP-096)
    let _ = ctx.server.take_play_messages();
    assert!(!move_player(
        &ctx.host,
        &ctx.server,
        &mut ctx.world,
        bob,
        [10.0, 32.0, 10.0],
        0.0,
        0.0
    ));
    assert!(!move_player(
        &ctx.host,
        &ctx.server,
        &mut ctx.world,
        carol,
        [10.0, 32.0, 6.0],
        0.0,
        0.0
    ));
    ctx.host.run_world_tasks(&mut ctx.world, 28);
    let msgs_096 = ctx.server.take_play_messages();
    let panic_sent = msgs_096.iter().any(|(to, ch, bytes)| {
        *to == carol && ch == "scp:hud/v1" && {
            let (t, _, body) = parse_header(bytes);
            t == 0x03 && body[0] == 2 // ScreenEffectKind::Scp096Panic == 2
        }
    });
    assert!(
        panic_sent,
        "looking at SCP-096 must emit Scp096Panic HUD effect"
    );
}

fn verify_facility_comms_and_reset_e2e(ctx: &mut E2eContext, carol: u128) {
    // 6. Keycard Door interaction by Carol (MtfCaptain has FacilityManager keycard) on Gate A (20, 49, 42)
    let door_req = encode_door_interact(20, 49, 42, 0);
    ctx.host.plugin_message(
        EventWorlds::Own(Some(&mut ctx.world)),
        carol,
        "scp:facility/v1",
        &door_req,
    );
    let door_msgs = ctx.server.take_play_messages();
    let door_opened = door_msgs.iter().any(|(_, ch, bytes)| {
        ch == "scp:facility/v1" && {
            let (t, _, body) = parse_header(bytes);
            t == 0x02 && body[12] == 1 // DoorState.open == true
        }
    });
    assert!(door_opened, "DoorInteract must broadcast open DoorState");
    assert!(ctx.server.state.lock().unwrap().blocks_set > 0);

    // 7. Radio / Comms
    let radio_req = encode_radio_control(true, 2, 1); // Long channel, PTT active
    ctx.host.plugin_message(
        EventWorlds::Own(Some(&mut ctx.world)),
        carol,
        "scp:comms/v1",
        &radio_req,
    );
    let comms_msgs = ctx.server.take_play_messages();
    let radio_state_ok = comms_msgs.iter().any(|(to, ch, bytes)| {
        *to == carol && ch == "scp:comms/v1" && {
            let (t, _, body) = parse_header(bytes);
            t == 0x01 && body[0] == 1 && body[1] == 2 // enabled=true, channel=Long(2)
        }
    });
    assert!(radio_state_ok, "RadioControl must emit RadioState");

    // 8. Alpha Warhead arm + start detonation
    ctx.host.plugin_message(
        EventWorlds::Own(Some(&mut ctx.world)),
        carol,
        "scp:facility/v1",
        &encode_warhead_switch(0), // Arm
    );
    ctx.host.plugin_message(
        EventWorlds::Own(Some(&mut ctx.world)),
        carol,
        "scp:facility/v1",
        &encode_warhead_switch(2), // StartDetonation
    );
    let warhead_msgs = ctx.server.take_play_messages();
    let warhead_detonating = warhead_msgs.iter().any(|(_, ch, bytes)| {
        ch == "scp:facility/v1" && {
            let (t, _, body) = parse_header(bytes);
            t == 0x05 && body[0] == 1 && body[1] == 1 // armed=true, detonating=true
        }
    });
    assert!(
        warhead_detonating,
        "WarheadSwitch must broadcast detonating WarheadState"
    );

    // 9. RoundEnding -> deterministic cleanup/reset to Lobby
    let end_res = ctx.host.execute_command(
        ctx.round_cmd,
        &Sender::default(),
        "end",
        &[Arg {
            name: "action".to_owned(),
            value: ArgValue::Text("end".to_owned()),
        }],
        Some(&mut ctx.world),
    );
    assert_eq!(end_res, Some(1));

    let _ = ctx.server.take_play_messages();
    for tick in 29..=75u64 {
        ctx.host.run_world_tasks(&mut ctx.world, tick);
    }
    let reset_msgs = ctx.server.take_play_messages();
    let lobby_reset = reset_msgs.iter().any(|(_, ch, bytes)| {
        ch == "scp:role/v1" && {
            let (t, _, body) = parse_header(bytes);
            t == 0x02 && body[0] == 0 && body[9] == 0 // RoundPhase::Lobby, WarheadStatus::Idle
        }
    });
    assert!(
        lobby_reset,
        "RoundEnding must deterministically reset to Lobby"
    );
    let spectator_resets = reset_msgs
        .iter()
        .filter(|(_, ch, bytes)| {
            ch == "scp:role/v1" && {
                let (t, _, body) = parse_header(bytes);
                t == 0x01 && body[16] == 0 // RoleId::Spectator == 0
            }
        })
        .count();
    assert_eq!(spectator_resets, 4, "all 4 players must reset to Spectator");
}

#[test]
fn scp_bundle_full_round_lifecycle_e2e() {
    let alice = 0x1111_u128; // Scp173
    let bob = 0x2222_u128; // Scp096
    let carol = 0x3333_u128; // MtfCaptain (FacilityManager keycard + Radio)
    let dave = 0x4444_u128; // ClassD

    let mut ctx = setup_e2e_round(alice, bob, carol, dave);
    verify_scp173_and_scp096_e2e(&mut ctx, alice, bob, carol, dave);
    verify_facility_comms_and_reset_e2e(&mut ctx, carol);

    ctx.host.disable_all(&mut ctx.globals);
    let _ = std::fs::remove_dir_all(&ctx.dir);
}
