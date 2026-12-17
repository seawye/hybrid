//! Microbenchmark of what the client views cost the server's hooks: a join, an arrival in a
//! world, a leave, the tick and the per-player check of a world border broadcast, once without
//! any plugin using client views and once with a plugin that shows the player 10 boss bars, a
//! board and its own border. Run it with
//! `cargo test --release -p hybrid-server client_view_hooks -- --ignored --nocapture`.

use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

use hybrid_game::player::PacketSink;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{BossBarColor, BossBarFlags, BossBarOverlay};
use hybrid_protocol::text::Component;

use crate::client_views::{BarState, OwnBorder, arrived, joined, left, send_scoreboard, tick};
use crate::plugins::PluginFrame;
use crate::server::ServerBuilder;

struct NullSink;

impl PacketSink for NullSink {
    fn send_body(&self, _: Vec<u8>) -> bool {
        true
    }
    fn send_shared(&self, _: &Arc<SharedPacket>) -> bool {
        true
    }
    fn close(&self) {}
    fn is_closed(&self) -> bool {
        false
    }
    fn latency_ms(&self) -> u32 {
        0
    }
}

/// Median nanoseconds per call of `f` over 21 samples of `n` calls.
fn per_call(name: &str, n: u32, mut f: impl FnMut()) -> f64 {
    for _ in 0..n {
        f();
    }
    let mut samples: Vec<f64> = (0..21)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..n {
                f();
            }
            start.elapsed().as_secs_f64() * 1e9 / f64::from(n)
        })
        .collect();
    samples.sort_by(f64::total_cmp);
    let median = samples[samples.len() / 2];
    println!("{name:<48} {median:>10.1} ns");
    median
}

fn hooks(global: &dyn PluginFrame, case: &str, player: u128, others: &[u128]) {
    let sink = NullSink;
    per_call(&format!("{case}: join hook"), 100_000, || {
        joined(global, &sink, black_box(player));
    });
    per_call(&format!("{case}: join scoreboard"), 10_000, || {
        send_scoreboard(global, &sink, black_box(player));
    });
    per_call(&format!("{case}: arrival hook"), 100_000, || {
        arrived(global, &sink, black_box(player));
    });
    per_call(
        &format!("{case}: leave hook (reconfiguration)"),
        100_000,
        || {
            left(global, black_box(player), true);
        },
    );
    per_call(&format!("{case}: tick hook"), 1_000_000, || tick(global));
    let views = &global.plugin().client_views;
    per_call(
        &format!("{case}: border broadcast check, 100 players"),
        100_000,
        || {
            let skip_own = views.any_own_border();
            let sent = others
                .iter()
                .filter(|&&p| !skip_own || !views.has_own_border(p))
                .count();
            black_box(sent);
        },
    );
}

#[test]
#[ignore = "a microbenchmark: run it in release mode with --ignored --nocapture"]
fn client_view_hooks() {
    let dir = std::env::temp_dir().join(format!("hybrid-client-views-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    std::fs::write(
        dir.join("server.properties"),
        "view-distance=2\nsimulation-distance=2\nlevel-seed=671\n",
    )
    .unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder
        .vanilla_pack(crate::net::VanillaPack::None)
        .network(false);
    let server = builder.start().expect("server starts");
    let global: &dyn PluginFrame = &**server.frame();
    let player = 0x1234_u128;
    let others: Vec<u128> = (0..100).collect();

    hooks(global, "no plugin", player, &others);

    let views = &global.plugin().client_views;
    let mut bars = Vec::new();
    for i in 0..10 {
        let bar = views
            .bar_create(
                "bench",
                BarState {
                    name: Component::text(format!("bar {i}")),
                    progress: 0.5,
                    color: BossBarColor::Red,
                    overlay: BossBarOverlay::Progress,
                    flags: BossBarFlags::default(),
                },
            )
            .unwrap();
        bars.push(bar);
    }
    let board = views.board_create("bench").unwrap();
    let border = OwnBorder {
        center_x: 10.0,
        center_z: 10.0,
        diameter: 50.0,
        target: 50.0,
        lerp_ticks: 0,
        warning_blocks: 5,
        warning_time: 15,
        max_size: 29_999_984,
        set_at: 0,
    };
    assert!(views.lock().show_quietly(player, &bars, board, border));
    hooks(
        global,
        "plugin with 10 bars, a board, a border",
        player,
        &others,
    );
    drop(server);
    let _ = std::fs::remove_dir_all(&dir);
}
