//! Plugin event dispatch through the C ABI into the bench plugin (`tests/plugins/bench`): a
//! block break whose handler does nothing (one dispatch), a block place whose handler makes one
//! upcall (a permission check), and 100 block breaks in a row.
//!
//! The plugin library is `$HYBRID_BENCH_PLUGIN` (`cargo xtask microbench` builds it next to
//! the bench); without it the bench builds it with cargo (release-fast when measuring).

use std::path::{Path, PathBuf};
use std::process::Command;

use microbench::{Bench, bench_group, bench_main, black_box};
use hybrid_plugin_host::{NoWorlds, PlaceFacts, PluginHost, Settings, loader};

const LIBRARY: &str = "hybrid_bench_plugin";

/// The built plugin library.
fn library() -> PathBuf {
    if let Some(path) = std::env::var_os("HYBRID_BENCH_PLUGIN") {
        return PathBuf::from(path);
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| root.join("target"), PathBuf::from)
        .join("plugin-tests");
    let measure = std::env::args().any(|a| a == "--bench");
    let profile = if measure { "release-fast" } else { "debug" };
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .current_dir(&root)
        .args([
            "build",
            "-q",
            "-p",
            "hybrid-bench-plugin",
            "--target-dir",
        ])
        .arg(&target)
        .args(if measure {
            &["--profile", "release-fast"][..]
        } else {
            &[]
        })
        .status()
        .unwrap();
    assert!(status.success(), "building the bench plugin failed");
    target.join(profile).join(loader::library_file(LIBRARY))
}

/// A host with the bench plugin loaded and enabled; the folder is removed on drop.
struct Loaded {
    host: PluginHost,
    dir: PathBuf,
}

impl Drop for Loaded {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn load() -> Loaded {
    let dir = std::env::temp_dir().join(format!("hybrid-bench-plugins-{}", std::process::id()));
    let package = dir.join("bench");
    std::fs::create_dir_all(&package).unwrap();
    // Embedded: the binary may run on another machine than the one it was built on.
    std::fs::write(
        package.join("plugin.toml"),
        include_str!("../tests/plugins/bench/plugin.toml"),
    )
    .unwrap();
    let library = library();
    std::fs::copy(&library, package.join(library.file_name().unwrap())).unwrap();
    let host = PluginHost::load(
        &dir,
        Settings {
            enabled: true,
            data_version: 1,
            ..Settings::default()
        },
    );
    assert_eq!(host.plugins(), ["bench"], "the bench plugin loads");
    host.enable_all(&mut NoWorlds);
    Loaded { host, dir }
}

fn dispatch(c: &mut Bench) {
    let mut group = c.benchmark_group("plugin/dispatch");
    let loaded = load();
    let host = &loaded.host;
    let player = 0x1234_5678_9abc_def0_1234_5678_9abc_def0_u128;
    group.bench_function("block_break_noop", |b| {
        b.iter(|| {
            host.block_change(
                None,
                None,
                0,
                player,
                black_box([1, 64, 2]),
                "minecraft:stone",
            )
        });
    });
    let facts = PlaceFacts {
        against: [1, 63, 2],
        hand: 0,
        item: "{id:\"minecraft:stone\",count:1}",
    };
    group.bench_function("block_place_one_upcall", |b| {
        b.iter(|| {
            host.block_change(
                None,
                Some(&facts),
                0,
                player,
                black_box([1, 64, 2]),
                "minecraft:stone",
            )
        });
    });
    group.bench_function("block_break_noop_x100", |b| {
        b.iter(|| {
            let mut kept = 0;
            for x in 0..100 {
                kept += usize::from(host.block_change(
                    None,
                    None,
                    0,
                    player,
                    black_box([x, 64, 2]),
                    "minecraft:stone",
                ));
            }
            kept
        });
    });
    group.finish();
}

bench_group!(benches, dispatch);
bench_main!(benches);
