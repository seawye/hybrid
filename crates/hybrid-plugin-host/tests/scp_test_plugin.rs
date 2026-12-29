//! Builds `plugins/scp-test-plugin` as a real `cdylib` and verifies its Configuration-phase
//! `scp:handshake/v1` hold/accept/reject seam, lifecycle hooks, scheduler task execution, and
//! reload state preservation through `PluginHost`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test: a failed step fails it"
)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use hybrid_plugin_host::api::{self, Caller, Result};
use hybrid_plugin_host::{NoWorlds, PluginHost, ServerHost, Settings, Text, WorldTask, loader};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn target() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| root().join("target"), PathBuf::from)
        .join("plugin-tests")
}

type HoldCalls = Vec<(u32, u64)>;
type ConfigMessages = Vec<(u64, String, Vec<u8>)>;
type DisconnectCalls = Vec<(u64, String)>;
type RecordedSnapshot = (HoldCalls, HoldCalls, ConfigMessages, DisconnectCalls);

#[derive(Default)]
struct RecordedCalls {
    holds: HoldCalls,
    releases: HoldCalls,
    config_messages: ConfigMessages,
    disconnects: DisconnectCalls,
}

#[derive(Default)]
struct RecordingServer {
    calls: Mutex<RecordedCalls>,
}

impl RecordingServer {
    fn snapshot(&self) -> RecordedSnapshot {
        let g = self.calls.lock().unwrap();
        (
            g.holds.clone(),
            g.releases.clone(),
            g.config_messages.clone(),
            g.disconnects.clone(),
        )
    }
}

impl api::WorldHandles for RecordingServer {
    fn current_handle(&self, _index: u32) -> Option<hybrid_abi::WorldHandle> {
        None
    }
}

impl api::AdvancementsGlobal for RecordingServer {}
impl api::BedrockGlobal for RecordingServer {}
impl api::BlocksGlobal for RecordingServer {}
impl api::BossBarsGlobal for RecordingServer {}
impl api::ChunksGlobal for RecordingServer {}
impl api::ClientGlobal for RecordingServer {}
impl api::CommandsGlobal for RecordingServer {}
impl api::DataGlobal for RecordingServer {}
impl api::EntitiesGlobal for RecordingServer {}
impl api::HostingGlobal for RecordingServer {}
impl api::InventoriesGlobal for RecordingServer {}
impl api::ItemsGlobal for RecordingServer {}
impl api::MapsGlobal for RecordingServer {}
impl api::MenuStorageGlobal for RecordingServer {}
impl api::PlayersGlobal for RecordingServer {}
impl api::RecipesGlobal for RecordingServer {}
impl api::SchedulerGlobal for RecordingServer {}
impl api::ScoreboardGlobal for RecordingServer {}
impl api::ServerGlobal for RecordingServer {}
impl api::StructuresGlobal for RecordingServer {}
impl api::TrimGlobal for RecordingServer {}
impl api::WorldsGlobal for RecordingServer {}

impl api::NetworkGlobal for RecordingServer {
    fn hold_configuration(&self, caller: &Caller<'_>, connection: u64) -> Result<()> {
        self.calls
            .lock()
            .unwrap()
            .holds
            .push((caller.number(), connection));
        Ok(())
    }

    fn release_configuration(&self, caller: &Caller<'_>, connection: u64) -> Result<()> {
        self.calls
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
        self.calls.lock().unwrap().config_messages.push((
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
        self.calls
            .lock()
            .unwrap()
            .disconnects
            .push((connection, reason.as_str().to_owned()));
        Ok(())
    }
}

impl ServerHost for RecordingServer {
    fn spawn_background(&self, job: Box<dyn FnOnce() + Send>) {
        hybrid_platform::thread::named("scp-test-bg".to_owned())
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

#[test]
fn scp_test_plugin_exercises_configuration_handshake_and_lifecycle() {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .current_dir(root())
        .args(["build", "-q", "-p", "scp-test-plugin", "--target-dir"])
        .arg(target())
        .status()
        .expect("cargo build scp-test-plugin");
    assert!(status.success(), "scp-test-plugin failed to compile");

    let dir = std::env::temp_dir().join(format!("hybrid-scp-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let plugin_dir = dir.join("plugins/scp-test-plugin");
    std::fs::create_dir_all(&plugin_dir).unwrap();
    let src_dir = root().join("plugins/scp-test-plugin");
    std::fs::copy(src_dir.join("plugin.toml"), plugin_dir.join("plugin.toml")).unwrap();
    let built_lib = target()
        .join("debug")
        .join(loader::library_file("scp_test_plugin"));
    std::fs::copy(
        &built_lib,
        plugin_dir.join(loader::library_file("scp_test_plugin")),
    )
    .unwrap();

    let host = PluginHost::load(
        &dir.join("plugins"),
        Settings {
            enabled: true,
            development: true,
            data_version: 1,
            ..Settings::default()
        },
    );
    assert_eq!(host.plugins(), vec!["scp-test-plugin"]);

    let server = Arc::new(RecordingServer::default());
    host.set_server(Arc::clone(&server) as Arc<dyn ServerHost>);
    host.enable_all(&mut NoWorlds);

    assert_eq!(host.config_channels(), vec!["scp:handshake/v1"]);
    assert_eq!(host.config_hold_plugins().len(), 1);
    assert!(host.wants_config_start());
    assert!(host.wants_config_channel("scp:handshake/v1"));

    // Accepted client flow
    host.config_start(11, 0xA11CE, "Alice", "127.0.0.1:1111", 775, false);
    host.config_plugin_message(11, 0xA11CE, "scp:handshake/v1", b"ACCEPT:1");

    // Rejected client flow
    host.config_start(22, 0xB0B, "Bob", "127.0.0.1:2222", 775, false);
    host.config_plugin_message(22, 0xB0B, "scp:handshake/v1", b"MISMATCH");

    let (holds, releases, messages, disconnects) = server.snapshot();
    assert_eq!(holds.len(), 2);
    assert_eq!(holds[0].1, 11);
    assert_eq!(holds[1].1, 22);
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0].1, 11);
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].0, 11);
    assert_eq!(messages[0].1, "scp:handshake/v1");
    assert_eq!(messages[0].2, b"CHALLENGE:scp:v1");
    assert_eq!(disconnects.len(), 1);
    assert_eq!(disconnects[0].0, 22);
    assert!(
        disconnects[0]
            .1
            .contains("Incompatible SCP client handshake")
    );

    host.run_global_tasks(1, &mut NoWorlds);

    // Reload exercises save_state / restore_state
    host.restart("scp-test-plugin", &mut NoWorlds)
        .expect("scp-test-plugin restarts");
    let mut restarted = None;
    for _ in 0..500 {
        if let Some(done) = host.finish_restart(&mut NoWorlds) {
            restarted = Some(done);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let restarted = restarted.expect("restart completes within timeout");
    assert_eq!(restarted.result, Ok(()));

    host.disable_all(&mut NoWorlds);
    let _ = std::fs::remove_dir_all(&dir);
}
