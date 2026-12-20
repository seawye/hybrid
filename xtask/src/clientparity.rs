//! `cargo xtask multiversion client-parity`: what a client of an older version sees from a real
//! Vanilla server of its own version, compared with what it sees from Hybrid through the
//! multi-version layer.
//!
//! Every version plays the session of `real-clients` (Mojang's client under Xvfb, driven by
//! `xdotool`, the scene set over RCON) twice: once against Mojang's server of that version and
//! once against Hybrid built from this checkout. A relay between client and server reads the
//! clientbound packets of both runs and names them with the packet list of that version (the
//! data cache of the multi-version layer). Compared per protocol state and per session step:
//! the kinds of packets the client got, the order of the configuration phase, the registry
//! entries, tags, feature flags and known packs it was told, which steps passed, the client's
//! warnings and the packets the layer dropped. Both servers run a void superflat world (no mob
//! spawns, the same on every version), so what the terrain of a version adds stays out.
//!
//! The server's own version (the pinned one, always run) is compared too: its differences come from
//! the server, not from the translation. Every difference must be listed in
//! `crates/hybrid-multiversion/client-differences.toml` with its cause and owner; a
//! difference that is not listed fails the run. Output: `report.md` and `result.json` in
//! `target/client-parity/` (or `--work`). Needs Java, Xvfb and xdotool; a run takes minutes.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{Read as _, Write as _};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use hybrid_datagen::{cache, vanilla};

use crate::Result;
use crate::realclients::{self, Client, Server, VersionResult};

mod compare;
use compare::Difference;

/// The list of known differences, relative to the repository root.
const KNOWN: &str = "crates/hybrid-multiversion/client-differences.toml";

/// Properties of both servers: no compression (the relay reads the frames) and a void
/// superflat world (bedrock only, the void biome: no terrain or mobs that differ by version).
const PROPERTIES: &str = "network-compression-threshold=-1\nwhite-list=false\nlevel-type=minecraft:flat\n\
     generator-settings={\"layers\":[{\"block\":\"minecraft:bedrock\",\"height\":1}],\
     \"biome\":\"minecraft:the_void\"}\ngenerate-structures=false\n";

/// Packets whose bodies the comparison reads.
const READ_BODIES: &[&str] = &[
    "minecraft:registry_data",
    "minecraft:update_tags",
    "minecraft:update_enabled_features",
    "minecraft:select_known_packs",
];

#[derive(Debug)]
struct Options {
    versions: Vec<String>,
    jobs: usize,
    port: u16,
    binary: Option<PathBuf>,
    profile: String,
    work: Option<PathBuf>,
    cache: Option<PathBuf>,
    shard: Option<(usize, usize)>,
}

fn parse(args: &[&str]) -> Result<Options> {
    let mut o = Options {
        versions: realclients::DEFAULT_VERSIONS
            .iter()
            .map(|v| (*v).to_owned())
            .collect(),
        jobs: 2,
        port: 25600,
        binary: None,
        profile: "release-fast".to_owned(),
        work: None,
        cache: None,
        shard: None,
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .map(|v| (*v).to_owned())
                .ok_or(format!("{arg} needs a value"))
        };
        match *arg {
            "--versions" => {
                o.versions = value()?
                    .split(',')
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            "--jobs" => o.jobs = value()?.parse().map_err(|e| format!("--jobs: {e}"))?,
            "--port" => o.port = value()?.parse().map_err(|e| format!("--port: {e}"))?,
            "--binary" => o.binary = Some(PathBuf::from(value()?)),
            "--profile" => o.profile = value()?,
            "--work" => o.work = Some(PathBuf::from(value()?)),
            "--cache" => o.cache = Some(PathBuf::from(value()?)),
            "--shard" => {
                let v = value()?;
                let (i, n) = v
                    .split_once('/')
                    .and_then(|(i, n)| Some((i.parse().ok()?, n.parse().ok()?)))
                    .filter(|&(i, n): &(usize, usize)| n > 0 && i < n)
                    .ok_or(format!("--shard {v}: expected <i>/<n> with i < n"))?;
                o.shard = Some((i, n));
            }
            _ => return Err(crate::USAGE.to_owned()),
        }
    }
    o.jobs = o.jobs.max(1);
    if let Some((i, n)) = o.shard {
        o.versions = o
            .versions
            .iter()
            .enumerate()
            .filter(|(k, _)| k % n == i)
            .map(|(_, v)| v.clone())
            .collect();
    }
    if o.versions.is_empty() {
        return Err("--versions: no version given".to_owned());
    }
    Ok(o)
}

/// `cargo xtask multiversion client-parity [options]`.
pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    let mut o = parse(args)?;
    // The tags of every version are classified against the current version's: it always runs.
    let pin = cache::current_pin(root)?;
    let current_id = pin.id.clone();
    if !o.versions.contains(&current_id) {
        o.versions.push(current_id.clone());
    }
    for tool in ["Xvfb", "xdotool"] {
        if Command::new("which")
            .arg(tool)
            .output()
            .is_ok_and(|out| !out.status.success())
        {
            return Err(format!("{tool} not found (apt install xvfb xdotool)"));
        }
    }
    let known = Known::load(&root.join(KNOWN))?;
    let cache_dir = o
        .cache
        .clone()
        .unwrap_or_else(|| cache::cache_root(root).join("clients"));
    let work = o
        .work
        .clone()
        .unwrap_or_else(|| crate::target_dir(root).join("client-parity"));
    if work.exists() {
        vanilla::remove_dir(&work)?;
    }
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;

    let names = packet_lists(root, o.jobs)?;
    let manifest = vanilla::manifest()?;
    let mut legs = Vec::new();
    for version in &o.versions {
        println!("{version}: preparing client and server");
        let client = realclients::prepare(&cache_dir, &manifest, version)?;
        let jar = server_jar(&cache_dir, version)?;
        if *version == current_id {
            pinned_jar(&jar, &pin)?;
        }
        let list = names.get(version).cloned().ok_or(format!(
            "{version}: no packet list in the data cache (not a kept version)"
        ))?;
        legs.push((client, jar, Arc::new(list)));
    }
    let java_for = |major: u64| -> Result<PathBuf> {
        Ok(match vanilla::java_home(major, &cache::cache_root(root))? {
            Some(home) => home.join("bin").join("java"),
            None => PathBuf::from("java"),
        })
    };
    let newest_java = java_for(legs.iter().map(|l| l.0.java_major).max().unwrap_or(21))?;

    let binary = realclients::hybrid_binary(root, o.binary.as_deref(), &o.profile)?;
    binary_version(&binary, &current_id)?;
    let queue = Mutex::new(legs.iter().enumerate().rev().collect::<Vec<_>>());
    let results = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..o.jobs.min(legs.len()) {
            s.spawn(|| {
                loop {
                    let next = queue.lock().map(|mut q| q.pop()).ok().flatten();
                    let Some((index, (client, jar, list))) = next else {
                        break;
                    };
                    let ports = Ports::of(o.port, index);
                    let r = compare_version(
                        &binary,
                        &newest_java,
                        &work,
                        (client, jar, list),
                        index,
                        ports,
                    );
                    println!("{}: {}", client.version, r.summary());
                    if let Ok(mut all) = results.lock() {
                        all.push(r);
                    }
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap_or_default();
    results.sort_by_key(|r| o.versions.iter().position(|v| *v == r.version));
    let current = results
        .iter()
        .find(|r| r.version == current_id)
        .and_then(|r| r.vanilla.as_ref().map(|l| compare::read_tags(l, &r.data)));
    for r in &mut results {
        let now = current.as_ref().filter(|_| r.version != current_id);
        r.differences = r.compare(now);
    }
    finish(&work, &known, &results)
}

/// Writes the report and fails on a version that did not run or on an unlisted difference.
fn finish(work: &Path, known: &Known, results: &[VersionDiff]) -> Result<()> {
    let report = markdown(known, results);
    std::fs::write(work.join("report.md"), &report)
        .map_err(|e| format!("{}: {e}", work.display()))?;
    let json: Vec<Value> = results.iter().map(|r| r.json(known)).collect();
    std::fs::write(
        work.join("result.json"),
        serde_json::to_string_pretty(&json).unwrap_or_default(),
    )
    .map_err(|e| format!("{}: {e}", work.display()))?;
    println!("\n{report}");
    println!("report: {}", work.join("report.md").display());
    let mut failed = Vec::new();
    // Mojang's client not joining Mojang's server is the machine, not Hybrid: name it as the
    // cause first (without the current version's tags every tag difference looks unlisted).
    for r in results.iter().filter(|r| r.error.is_none()) {
        let joined = |leg: &Option<Leg>| {
            leg.as_ref()
                .and_then(|l| l.result.steps.first())
                .is_some_and(|(_, step)| step.is_ok())
        };
        if !joined(&r.vanilla) {
            failed.push(format!(
                "{}: Mojang's client did not join Mojang's server (graphics or Java on this \
                 machine? see {})",
                r.version,
                work.join("vanilla")
                    .join(&r.version)
                    .join("clients")
                    .display()
            ));
        }
    }
    for r in results {
        if let Some(e) = &r.error {
            failed.push(format!("{}: {e}", r.version));
        }
        let new = r
            .differences
            .iter()
            .filter(|d| known.cause(&r.version, &d.key).is_none())
            .count();
        if new > 0 {
            failed.push(format!("{}: {new} unlisted difference(s)", r.version));
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "client parity: {} (list a difference with its cause and owner in {KNOWN})",
            failed.join("; ")
        ))
    }
}

/// The ports of one version: its two servers (RCON on the next port each) and two relays.
#[derive(Debug, Clone, Copy)]
struct Ports {
    vanilla: u16,
    hybrid: u16,
    relay_vanilla: u16,
    relay_hybrid: u16,
}

impl Ports {
    fn of(base: u16, index: usize) -> Self {
        let first = u16::try_from(index)
            .unwrap_or(0)
            .saturating_mul(6)
            .saturating_add(base);
        Self {
            vanilla: first,
            hybrid: first.saturating_add(2),
            relay_vanilla: first.saturating_add(4),
            relay_hybrid: first.saturating_add(5),
        }
    }
}

/// What the comparison knows of a version: its clientbound packet names by state, in id order,
/// and the entry names of its static registries, in id order.
#[derive(Debug, Default, Clone)]
struct PacketList {
    packets: BTreeMap<String, Vec<String>>,
    ids: BTreeMap<String, Vec<String>>,
}

impl PacketList {
    fn contains_key(&self, state: &str) -> bool {
        self.packets.contains_key(state)
    }

    fn get(&self, state: &str) -> Option<&Vec<String>> {
        self.packets.get(state)
    }

    /// The name of entry `id` of `registry`, or the id.
    fn entry(&self, registry: &str, id: i32) -> String {
        usize::try_from(id)
            .ok()
            .and_then(|i| self.ids.get(registry)?.get(i).cloned())
            .unwrap_or_else(|| format!("#{id}"))
    }
}

fn packet_lists(root: &Path, jobs: usize) -> Result<BTreeMap<String, PacketList>> {
    let mut dirs = cache::kept(root, jobs)?;
    dirs.push(cache::current(root)?);
    let mut lists = BTreeMap::new();
    for dir in dirs {
        let id = cache::Pin::load(&dir)?.id;
        let file = dir.join("packets.json");
        let packets: Value = serde_json::from_slice(
            &std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?,
        )
        .map_err(|e| format!("{}: {e}", file.display()))?;
        let mut list = PacketList::default();
        for (state, sides) in packets.as_object().into_iter().flatten() {
            let names = sides["clientbound"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|n| n.as_str().map(str::to_owned))
                .collect();
            list.packets.insert(state.clone(), names);
        }
        let file = dir.join("registries.json");
        let registries: Value = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        // `entries` lists the names in id order.
        for (registry, value) in registries.as_object().into_iter().flatten() {
            let names = value["entries"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|n| n.as_str().unwrap_or_default().to_owned())
                .collect();
            list.ids.insert(registry.clone(), names);
        }
        lists.insert(id, list);
    }
    Ok(lists)
}

/// Mojang's server jar of `version` (next to its client in the cache).
fn server_jar(cache: &Path, version: &str) -> Result<PathBuf> {
    let dir = cache.join("versions").join(version);
    let meta_path = dir.join(format!("{version}.json"));
    let meta: Value = serde_json::from_slice(
        &std::fs::read(&meta_path).map_err(|e| format!("{}: {e}", meta_path.display()))?,
    )
    .map_err(|e| format!("{}: {e}", meta_path.display()))?;
    let jar = dir.join("server.jar");
    realclients::fetch(
        vanilla::str_at(&meta, &["downloads", "server", "url"])?,
        &jar,
        meta["downloads"]["server"]["sha1"].as_str(),
    )?;
    Ok(jar)
}

/// The current version's server is the pinned jar (`data/vanilla/version.toml`), not whatever
/// Mojang's manifest names under that id: a comparison against another jar fails the run.
fn pinned_jar(jar: &Path, pin: &cache::Pin) -> Result<()> {
    let sha1 = vanilla::sha1_file(jar)?;
    if sha1 != pin.jar_sha1 {
        return Err(format!(
            "version mismatch: {} has SHA-1 {sha1}, the pinned server jar of {} is {}",
            jar.display(),
            pin.id,
            pin.jar_sha1
        ));
    }
    Ok(())
}

/// The Hybrid binary (`--binary` may name another build) speaks the pinned version: its
/// `--version` line names it (`Hybrid 0.1.0 (Minecraft 26.4, 1ca222f)`).
fn binary_version(binary: &Path, id: &str) -> Result<()> {
    let out = Command::new(binary)
        .arg("--version")
        .output()
        .map_err(|e| format!("{}: {e}", binary.display()))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().next().unwrap_or_default();
    if names_version(line, id) {
        Ok(())
    } else {
        Err(format!(
            "version mismatch: {} reports `{line}`, the pinned version is Minecraft {id}",
            binary.display()
        ))
    }
}

/// Whether a `--version` line names Minecraft `id` exactly (26.4 is not 26.4.1).
fn names_version(line: &str, id: &str) -> bool {
    line.split("(Minecraft ")
        .nth(1)
        .and_then(|rest| rest.split([',', ')']).next())
        .is_some_and(|v| v.trim() == id)
}

/// One version: the session against Vanilla, then against Hybrid; each server serves only
/// this client, so no other player shows up in what it gets.
fn compare_version(
    binary: &Path,
    java: &Path,
    work: &Path,
    (client, jar, list): (&Client, &PathBuf, &Arc<PacketList>),
    index: usize,
    ports: Ports,
) -> VersionDiff {
    let mut diff = VersionDiff {
        version: client.version.clone(),
        data: Arc::clone(list),
        vanilla: None,
        hybrid: None,
        error: None,
        differences: Vec::new(),
    };
    let dir = work.join("vanilla").join(&client.version);
    let mut cmd = Command::new(java);
    // One player in a void world: 1 GiB leaves room for the client within the nightly's 5 GiB.
    cmd.args(["-Xmx1G", "-jar"]).arg(jar).arg("nogui");
    let vanilla_server = match Server::launch(cmd, &dir.join("server"), ports.vanilla, PROPERTIES) {
        Ok(s) => s,
        Err(e) => {
            diff.error = Some(format!("Vanilla server: {e}"));
            return diff;
        }
    };
    let leg = play(
        &vanilla_server,
        java,
        &dir,
        client,
        index,
        ports.relay_vanilla,
        list,
    );
    vanilla_server.stop();
    match leg {
        Ok(l) => diff.vanilla = Some(l),
        Err(e) => {
            diff.error = Some(format!("Vanilla leg: {e}"));
            return diff;
        }
    }
    let dir = work.join("hybrid").join(&client.version);
    let hybrid = match Server::start(binary, &dir.join("server"), ports.hybrid, PROPERTIES) {
        Ok(s) => s,
        Err(e) => {
            diff.error = Some(format!("Hybrid server: {e}"));
            return diff;
        }
    };
    let leg = play(
        &hybrid,
        java,
        &dir,
        client,
        index,
        ports.relay_hybrid,
        list,
    );
    let server_log = hybrid.stop();
    match leg {
        Ok(mut l) => {
            l.result.server_lines = realclients::server_lines(&server_log, &l.result);
            diff.hybrid = Some(l);
        }
        Err(e) => diff.error = Some(format!("Hybrid leg: {e}")),
    }
    diff
}

/// The session of one client through a relay to `server`, once more if the client did not
/// join (a loaded machine can make a client's own start fail).
fn play(
    server: &Server,
    java: &Path,
    dir: &Path,
    client: &Client,
    index: usize,
    relay_port: u16,
    list: &Arc<PacketList>,
) -> Result<Leg> {
    let leg = play_once(server, java, dir, client, index, relay_port, list)?;
    if leg.result.steps.first().is_some_and(|(_, r)| r.is_ok()) {
        return Ok(leg);
    }
    println!("{}: the client did not join, once more", client.version);
    play_once(server, java, dir, client, index, relay_port, list)
}

/// One session of one client through a relay to `server`.
fn play_once(
    server: &Server,
    java: &Path,
    dir: &Path,
    client: &Client,
    index: usize,
    relay_port: u16,
    list: &Arc<PacketList>,
) -> Result<Leg> {
    let tap = Arc::new(Tap::new(Arc::clone(list)));
    let relay = Relay::start(relay_port, server.port, Arc::clone(&tap))?;
    let result = realclients::run_client(server, java, dir, client, index, relay_port, &|step| {
        if let Ok(mut s) = tap.step.lock() {
            step.clone_into(&mut s);
        }
    });
    relay.stop();
    let seen = tap.seen.lock().map(|s| s.clone()).unwrap_or_default();
    let mut tsv = String::from("step\tstate\tpacket\tbytes\n");
    for p in &seen {
        let _ = writeln!(tsv, "{}\t{}\t{}\t{}", p.step, p.state, p.name, p.len);
    }
    let file = dir.join("packets.tsv");
    std::fs::write(&file, tsv).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(Leg { result, seen })
}

/// A clientbound packet as the client got it.
#[derive(Debug, Clone)]
struct Seen {
    step: String,
    state: &'static str,
    name: String,
    len: usize,
    body: Option<Vec<u8>>,
}

/// What the relay of one client saw.
#[derive(Debug)]
struct Tap {
    list: Arc<PacketList>,
    step: Mutex<String>,
    seen: Mutex<Vec<Seen>>,
}

impl Tap {
    fn new(list: Arc<PacketList>) -> Self {
        Self {
            list,
            step: Mutex::new("join".to_owned()),
            seen: Mutex::new(Vec::new()),
        }
    }

    fn name(&self, state: &str, id: i32) -> String {
        usize::try_from(id)
            .ok()
            .and_then(|i| self.list.get(state)?.get(i).cloned())
            .unwrap_or_else(|| format!("{state}#0x{id:02x}"))
    }
}

/// A TCP relay that passes every byte through and reads the clientbound frames.
#[derive(Debug)]
struct Relay {
    stop: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<()>,
}

impl Relay {
    #[allow(
        clippy::disallowed_methods,
        reason = "relay threads of a test tool, not server threads"
    )]
    fn start(listen: u16, target: u16, tap: Arc<Tap>) -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", listen))
            .map_err(|e| format!("relay on port {listen}: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("relay: {e}"))?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((client, _)) => {
                        let tap = Arc::clone(&tap);
                        std::thread::spawn(move || {
                            let _ = connection(client, target, &tap);
                        });
                    }
                    Err(_) => realclients::sleep_ms(20),
                }
            }
        });
        Ok(Self { stop, thread })
    }

    fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.thread.join();
    }
}

/// Passes one connection through; a login connection's clientbound frames go to `tap`.
#[allow(
    clippy::disallowed_methods,
    reason = "relay threads of a test tool, not server threads"
)]
fn connection(client: TcpStream, target: u16, tap: &Tap) -> std::io::Result<()> {
    client.set_nonblocking(false)?;
    let server = TcpStream::connect(("127.0.0.1", target))?;
    let mut from_client = client.try_clone()?;
    let mut to_server = server.try_clone()?;
    // The handshake: its intent says whether this is a login (2) or a transfer (3).
    let handshake = read_frame(&mut from_client)?;
    to_server.write_all(&handshake.raw)?;
    let login = handshake_intent(&handshake.body).is_some_and(|i| i == 2 || i == 3);
    let upstream = std::thread::spawn(move || {
        let _ = std::io::copy(&mut from_client, &mut to_server);
        let _ = to_server.shutdown(Shutdown::Write);
    });
    let mut from_server = server;
    let mut to_client = client;
    if login {
        let mut reader = Clientbound::new(tap);
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = from_server.read(&mut buf)?;
            if n == 0 {
                break;
            }
            let chunk = buf.get(..n).unwrap_or_default();
            to_client.write_all(chunk)?;
            reader.feed(chunk);
        }
    } else {
        std::io::copy(&mut from_server, &mut to_client)?;
    }
    let _ = to_client.shutdown(Shutdown::Write);
    let _ = upstream.join();
    Ok(())
}

/// A frame as sent and its (uncompressed) body.
struct Frame {
    raw: Vec<u8>,
    body: Vec<u8>,
}

fn read_frame(stream: &mut TcpStream) -> std::io::Result<Frame> {
    let mut raw = Vec::new();
    let mut len: u32 = 0;
    for shift in (0..35).step_by(7) {
        let mut b = [0u8; 1];
        stream.read_exact(&mut b)?;
        raw.push(b[0]);
        len |= u32::from(b[0] & 0x7f) << shift;
        if b[0] & 0x80 == 0 {
            break;
        }
    }
    let len = usize::try_from(len).unwrap_or(usize::MAX).min(1 << 21);
    let mut body = vec![0u8; len];
    stream.read_exact(&mut body)?;
    raw.extend_from_slice(&body);
    Ok(Frame { raw, body })
}

fn handshake_intent(body: &[u8]) -> Option<i32> {
    let mut r = body;
    let id = varint(&mut r)?;
    if id != 0 {
        return None;
    }
    varint(&mut r)?;
    string(&mut r)?;
    r = r.get(2..)?;
    varint(&mut r)
}

fn varint(r: &mut &[u8]) -> Option<i32> {
    let mut value: u32 = 0;
    for shift in (0..35).step_by(7) {
        let (&b, rest) = r.split_first()?;
        *r = rest;
        value |= u32::from(b & 0x7f) << shift;
        if b & 0x80 == 0 {
            return Some(i32::from_ne_bytes(value.to_ne_bytes()));
        }
    }
    None
}

fn string(r: &mut &[u8]) -> Option<String> {
    let len = usize::try_from(varint(r)?).ok()?;
    let s = r.get(..len)?;
    *r = r.get(len..)?;
    Some(String::from_utf8_lossy(s).into_owned())
}

/// Reads the clientbound frames of one connection and follows its protocol state.
struct Clientbound<'a> {
    tap: &'a Tap,
    buffer: Vec<u8>,
    state: &'static str,
    compressed: bool,
}

impl<'a> Clientbound<'a> {
    fn new(tap: &'a Tap) -> Self {
        Self {
            tap,
            buffer: Vec::new(),
            state: "login",
            compressed: false,
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
        let mut used = 0;
        loop {
            let mut r = self.buffer.get(used..).unwrap_or_default();
            let before = r.len();
            let Some(len) = varint(&mut r).and_then(|l| usize::try_from(l).ok()) else {
                break;
            };
            let Some(frame) = r.get(..len) else { break };
            let frame = frame.to_vec();
            used += before - r.len() + len;
            self.packet(&frame);
        }
        self.buffer.drain(..used.min(self.buffer.len()));
    }

    fn packet(&mut self, frame: &[u8]) {
        let mut r = frame;
        let inflated;
        if self.compressed {
            let Some(size) = varint(&mut r) else { return };
            if size != 0 {
                let mut out = Vec::new();
                if flate2::read::ZlibDecoder::new(r)
                    .read_to_end(&mut out)
                    .is_err()
                {
                    return;
                }
                inflated = out;
                r = &inflated;
            }
        }
        let Some(id) = varint(&mut r) else { return };
        let name = self.tap.name(self.state, id);
        let body = READ_BODIES.contains(&name.as_str()).then(|| r.to_vec());
        let step = self.tap.step.lock().map(|s| s.clone()).unwrap_or_default();
        let state = self.state;
        match (state, name.as_str()) {
            ("login", "minecraft:login_compression" | "minecraft:setup_compression") => {
                self.compressed = true;
            }
            ("login", "minecraft:game_profile" | "minecraft:login_finished") => {
                self.state = if self.tap.list.contains_key("configuration") {
                    "configuration"
                } else {
                    "play"
                };
            }
            ("configuration", "minecraft:finish_configuration") => self.state = "play",
            ("play", "minecraft:start_configuration") => self.state = "configuration",
            _ => {}
        }
        if let Ok(mut seen) = self.tap.seen.lock() {
            seen.push(Seen {
                step,
                state,
                name,
                len: r.len(),
                body,
            });
        }
    }
}

/// One run of the session.
#[derive(Debug)]
struct Leg {
    result: VersionResult,
    seen: Vec<Seen>,
}

/// Both runs of one version and their differences.
#[derive(Debug)]
struct VersionDiff {
    version: String,
    data: Arc<PacketList>,
    vanilla: Option<Leg>,
    hybrid: Option<Leg>,
    error: Option<String>,
    differences: Vec<Difference>,
}

impl VersionDiff {
    fn summary(&self) -> String {
        match &self.error {
            Some(e) => format!("did not run: {e}"),
            None => "both runs done".to_owned(),
        }
    }

    /// The differences of both runs; `current` holds the tags the client of the server's own
    /// version got from Vanilla, by name.
    fn compare(&self, current: Option<&compare::TagNames>) -> Vec<Difference> {
        let (Some(v), Some(s)) = (&self.vanilla, &self.hybrid) else {
            return Vec::new();
        };
        compare::all(v, s, &self.data, current)
    }

    fn json(&self, known: &Known) -> Value {
        let steps = |l: &Option<Leg>| {
            l.as_ref().map(|l| {
                l.result
                    .steps
                    .iter()
                    .map(|(n, r)| json!({"step": n, "passed": r.is_ok()}))
                    .collect::<Vec<_>>()
            })
        };
        json!({
            "version": self.version,
            "error": self.error,
            "vanilla_steps": steps(&self.vanilla),
            "hybrid_steps": steps(&self.hybrid),
            "differences": self.differences.iter().map(|d| json!({
                "key": d.key,
                "detail": d.detail,
                "known": known.cause(&self.version, &d.key).map(|k| json!({
                    "cause": k.cause, "owner": k.owner,
                })),
            })).collect::<Vec<_>>(),
        })
    }
}

/// `client-differences.toml`: differences with their cause and owner.
#[derive(Debug)]
struct Known {
    entries: Vec<KnownEntry>,
}

#[derive(Debug)]
struct KnownEntry {
    versions: Vec<String>,
    key: String,
    cause: String,
    owner: String,
}

impl Known {
    fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let table: toml::Table = text
            .parse()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let mut entries = Vec::new();
        for (i, entry) in table
            .get("difference")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let s = |k: &str| {
                entry
                    .get(k)
                    .and_then(toml::Value::as_str)
                    .filter(|v| !v.trim().is_empty())
                    .map(str::to_owned)
                    .ok_or(format!("{}: difference {i} needs `{k}`", path.display()))
            };
            let versions = entry
                .get("versions")
                .and_then(toml::Value::as_array)
                .ok_or(format!(
                    "{}: difference {i} needs `versions`",
                    path.display()
                ))?
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            entries.push(KnownEntry {
                versions,
                key: s("key")?,
                cause: s("cause")?,
                owner: s("owner")?,
            });
        }
        Ok(Self { entries })
    }

    /// The entry that lists `key` for `version`: its key matches with `*` standing for any
    /// text; `versions` holds the version or `*`.
    fn cause(&self, version: &str, key: &str) -> Option<&KnownEntry> {
        self.entries.iter().find(|e| {
            e.versions.iter().any(|v| v == "*" || v == version) && matches_pattern(&e.key, key)
        })
    }
}

/// Whether `text` matches `pattern`, in which every `*` stands for any text.
fn matches_pattern(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        return rest.is_empty();
    };
    for part in middle {
        match rest.find(part) {
            Some(i) => rest = &rest[i + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

fn markdown(known: &Known, results: &[VersionDiff]) -> String {
    let mut s = String::from(
        "| version | packets (Vanilla / Hybrid) | steps passed (Vanilla / Hybrid) | differences | unlisted |\n|---|---|---|---|---|\n",
    );
    for r in results {
        let count = |l: &Option<Leg>| l.as_ref().map_or(0, |l| l.seen.len());
        let passed = |l: &Option<Leg>| {
            l.as_ref().map_or(0, |l| {
                l.result.steps.iter().filter(|(_, x)| x.is_ok()).count()
            })
        };
        let unlisted = r
            .differences
            .iter()
            .filter(|d| known.cause(&r.version, &d.key).is_none())
            .count();
        let _ = writeln!(
            s,
            "| {} | {} / {} | {} / {} | {} | {} |",
            r.version,
            count(&r.vanilla),
            count(&r.hybrid),
            passed(&r.vanilla),
            passed(&r.hybrid),
            r.differences.len(),
            unlisted
        );
    }
    for r in results {
        let _ = write!(s, "\n### {}\n\n", r.version);
        if let Some(e) = &r.error {
            let _ = writeln!(s, "Did not run: {}", e.replace('\n', "\n  "));
        }
        for d in &r.differences {
            let cause = known
                .cause(&r.version, &d.key)
                .map_or("**not listed**".to_owned(), |k| {
                    format!("listed ({}): {}", k.owner, k.cause)
                });
            let _ = writeln!(
                s,
                "- `{}`: {}\n  {}",
                d.key,
                d.detail.replace('\n', "\n  "),
                cause
            );
        }
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_line_names_the_exact_version() {
        let line = "Hybrid 0.1.0-beta.34 (Minecraft 26.4, 1ca222f)";
        assert!(super::names_version(line, "26.4"));
        assert!(!super::names_version(line, "26.4.1"));
        assert!(!super::names_version(
            "Hybrid 0.1.0 (Minecraft 26.4.1, 1)",
            "26.4"
        ));
        assert!(!super::names_version("hybrid", "26.4"));
    }
}
