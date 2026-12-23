//! Runs the host conformance plugin (`hybrid-abi/conformance`, built with the system's C
//! compiler) against this plugin host without a game server: every function of every
//! interface in every mode, the rules of statuses, `last_error`, buffers, contexts, threads and
//! user data. The functions the host leaves to the game server are declared in
//! `tests/host-conformance-declared.txt`; the verdict must be `pass`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test: a failed step fails it"
)]

use std::path::{Path, PathBuf};
use std::process::Command;

use hybrid_plugin_host::{NoWorlds, PluginHost, Settings, loader};

fn abi() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../hybrid-abi")
}

/// Set in the run of this test in a child process, which loads the plugin: the plugin reads
/// its report path and the declaration from the environment.
const CHILD: &str = "HYBRID_CONFORMANCE_HOST_DIR";

#[test]
fn the_host_passes_the_conformance_plugin() {
    if let Some(dir) = std::env::var_os(CHILD) {
        run_host(Path::new(&dir));
        return;
    }
    let dir = std::env::temp_dir().join(format!("hybrid-host-conformance-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let package = dir.join("plugins/host-conformance");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::copy(
        abi().join("conformance/plugin.toml"),
        package.join("plugin.toml"),
    )
    .unwrap();
    let library = package.join(loader::library_file("hybrid_host_conformance"));
    let built = Command::new("cc")
        .args([
            "-std=c11", "-Wall", "-Wextra", "-Werror", "-O1", "-shared", "-fPIC", "-pthread", "-I",
        ])
        .arg(abi().join("include"))
        .arg(format!("-DSOUL_TARGET=\"{}\"", loader::TARGET))
        .arg("-o")
        .arg(&library)
        .arg(abi().join("conformance/conformance.c"))
        .status();
    match built {
        Ok(status) => assert!(status.success(), "the conformance plugin does not build"),
        Err(e) => {
            // The plugin is C; a machine without a C compiler cannot run it.
            eprintln!("no C compiler ({e}): the host conformance test is skipped");
            return;
        }
    }
    let report = dir.join("conformance-report.txt");
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "the_host_passes_the_conformance_plugin",
            "--nocapture",
        ])
        .env(CHILD, &dir)
        .env("HYBRID_CONFORMANCE_OUT", &report)
        .env(
            "HYBRID_CONFORMANCE_DECLARED",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/host-conformance-declared.txt"),
        )
        .status()
        .unwrap();
    assert!(child.success(), "the host run of the plugin fails");
    let text = std::fs::read_to_string(&report).expect("the plugin wrote its report");
    let failures: Vec<&str> = text.lines().filter(|l| l.starts_with("FAIL ")).collect();
    assert!(
        text.lines().last() == Some("verdict: pass"),
        "the host fails the conformance plugin ({} findings, report {}):\n{}",
        failures.len(),
        report.display(),
        failures.join("\n")
    );
}

/// Loads the plugin from `dir/plugins`, enables it, runs its tasks and disables it.
fn run_host(dir: &Path) {
    let host = PluginHost::load(
        &dir.join("plugins"),
        Settings {
            enabled: true,
            skip_crashed: false,
            required: Vec::new(),
            data_version: 1,
            ..Settings::default()
        },
    );
    // Its calls of `hosting.add_child` add a hosted plugin beside it.
    assert!(
        host.plugins().iter().any(|p| p == "host-conformance"),
        "the plugin loads"
    );
    host.enable_all(&mut NoWorlds);
    for tick in 1..=3 {
        host.run_global_tasks(tick, &mut NoWorlds);
    }
    place_structures(&host);
    // A restart disables, loads and enables the plugin again; its `disable` calls back into the
    // host (a lock held across it deadlocks, debug builds fail on it at once).
    host.restart("host-conformance", &mut NoWorlds)
        .expect("the plugin restarts");
    let done = host
        .finish_restart(&mut NoWorlds)
        .expect("the restart ends once `load` returned");
    assert_eq!(
        done.result,
        Ok(()),
        "the restarted plugin loads and enables"
    );
    host.disable_all(&mut NoWorlds);
}

/// Places a structure part through the plugin's structure hook on two generation threads at
/// once, as a server's generator does: the handler and the transformer call back into the host.
fn place_structures(host: &PluginHost) {
    use hybrid_abi::BlockPos;
    use hybrid_plugin_host::api::{StructureDecision, StructurePart};
    let hook = host.structure_hook(0);
    let at = BlockPos { x: 0, y: 64, z: 0 };
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                let part = StructurePart {
                    structure: "minecraft:swamp_hut",
                    chunk: [0, 0],
                    bounds: (at, at),
                };
                if let StructureDecision::Transform(mut transformers) = hook.placing(&part) {
                    transformers.block(at, 1, 0);
                    let mut witch = "{id:\"minecraft:witch\",Pos:[0.5d,64.0d,0.5d]}".to_owned();
                    assert!(
                        transformers.entity(&mut witch),
                        "the transformer keeps the entity"
                    );
                }
            });
        }
    });
}
