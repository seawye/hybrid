//! `cargo xtask vectors`: records the packet test vectors again from the pinned Vanilla
//! server, so a version update only has to run this once.
//!
//! The server runs offline on a flat world without compression, with `Alice` as operator
//! (`target/vectors/`); the client side is the example
//! `crates/hybrid-protocol/examples/capture_vectors.rs`, which joins `Alice` and `Bob`,
//! plays a fixed session and rewrites the vector files that exist. Nothing of the server is
//! committed besides those captures.

use std::path::Path;
use std::process::Command;

use crate::Result;
use crate::golden::{Key, vanilla_work};
use crate::parity_worlds::{Exchange, free_port, vanilla_server};
use crate::vanilla::{remove_dir, run};

/// The offline UUID of `Alice`.
const ALICE_UUID: &str = "10920508-d5d8-3eed-93d2-92f193afe7d7";

pub fn capture(root: &Path) -> Result<()> {
    let key = Key::current(root)?;
    let work = vanilla_work(root, &key)?;
    let example = ["-p", "hybrid-protocol", "--example", "capture_vectors"];
    run(Command::new("cargo")
        .current_dir(root)
        .arg("build")
        .args(example))?;
    let dir = root.join("target/vectors");
    remove_dir(&dir)?;
    let run_dir = dir.join("run");
    std::fs::create_dir_all(&run_dir).map_err(|e| format!("{}: {e}", run_dir.display()))?;
    let port = free_port()?;
    let files = [
        ("eula.txt", "eula=true\n".to_owned()),
        (
            "server.properties",
            format!(
                "level-name=world\nlevel-type=minecraft\\:flat\nlevel-seed=1\nonline-mode=false\n\
                 server-ip=127.0.0.1\nserver-port={port}\nenable-query=false\nenable-rcon=false\n\
                 spawn-protection=0\nmax-tick-time=-1\nview-distance=3\nsimulation-distance=3\n\
                 network-compression-threshold=-1\nwhite-list=false\ngenerate-structures=false\n\
                 difficulty=easy\n"
            ),
        ),
        (
            "ops.json",
            format!(
                "[{{\"uuid\":\"{ALICE_UUID}\",\"name\":\"Alice\",\"level\":4,\
                 \"bypassesPlayerLimit\":false}}]\n"
            ),
        ),
    ];
    for (name, text) in files {
        std::fs::write(run_dir.join(name), text).map_err(|e| format!("{name}: {e}"))?;
    }
    let log = dir.join("vanilla.log");
    println!("vectors: Vanilla {} on port {port}", key.minecraft);
    vanilla_server(&work, &run_dir, false, &log, &mut |_: &mut Exchange<'_>| {
        run(Command::new("cargo")
            .current_dir(root)
            .arg("run")
            .args(example)
            .arg("--")
            .arg(format!("127.0.0.1:{port}"))
            .arg(root))
    })
}
