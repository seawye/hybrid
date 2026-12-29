//! Concurrency & multithreading regression tests for `PluginHost` and plugin execution.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test: a failed step fails it"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use hybrid_plugin_host::{EventWorlds, NoWorlds, PluginHost, Settings};

#[test]
fn plugin_host_concurrent_ownerless_config_and_world_dispatches_are_safe() {
    let temp = std::env::temp_dir().join(format!("hybrid-concurrency-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).unwrap();

    let host = Arc::new(PluginHost::load(
        &temp,
        Settings {
            enabled: true,
            data_version: 1,
            ..Settings::default()
        },
    ));
    host.enable_all(&mut NoWorlds);

    assert_eq!(host.config_channels(), Vec::<String>::new());
    assert_eq!(host.config_hold_plugins(), [] as [u32; 0]);
    assert!(!host.wants_config_start());
    assert!(!host.wants_config_channel("scp:handshake/v1"));

    let completed = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for worker in 0..4usize {
            let host = Arc::clone(&host);
            let completed = &completed;
            scope.spawn(move || {
                for i in 0..16u64 {
                    let conn = (worker as u64) * 100 + i;
                    host.config_start(
                        conn,
                        u128::from(conn),
                        "Test",
                        "127.0.0.1:25565",
                        775,
                        false,
                    );
                    host.config_plugin_message(conn, u128::from(conn), "scp:handshake/v1", b"PING");
                    host.player_join(EventWorlds::Own(None), u128::from(conn), "Test", "");
                    completed.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });

    assert_eq!(completed.load(Ordering::Relaxed), 64);
    host.disable_all(&mut NoWorlds);
    let _ = std::fs::remove_dir_all(&temp);
}
