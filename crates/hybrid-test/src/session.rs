//! Session recordings of a server (`debug.session-recording`, #152) as parity scenarios.
//!
//! A recording (format in `hybrid-server/src/session_recording.rs`) becomes a scenario on
//! its world snapshot (`world.snapshot`): every recorded player is a client player that joins
//! at its tick with its recorded state and sends its recorded packets; a player that left
//! stays where it was and sends nothing more (`left`: Vanilla does not count it floating,
//! which could kick the idle body); a recorded command runs as the server
//! (`execute as <player> at <player> run <command>`) before its tick. The observed region is the box around the
//! players' ways (their positions and moves) with the reach of a player around it. Ticks
//! count from 1 at the snapshot (recording tick + 1); the scenario ends
//! [`TAIL`] ticks after the last packet, or after `max_ticks`. A session whose players go so
//! far that the region would exceed [`LARGE_REGION`] blocks is cut before that tick (a replay
//! that observes more is too slow and too big for the recorder).
//!
//! A session replays with `dimensions` (the whole server, so the players' clients get their
//! packets like real ones) and compares the packets of [`REPLAY_CLASSES`] the players got
//! besides the world (`client_classes`, see [`crate::packet_class`]): the whole stream would
//! show the known stream differences in every session. A session with experimental features
//! (not with `dimensions`) replays on the level alone and compares no packets.
//!
//! Dimensions: a recording has a snapshot of every dimension (`world/` the overworld,
//! `dimensions/<namespace>/<path>/` the others; both servers load them as `world.dimensions`),
//! a player joins in its recorded dimension and its `dimension` entries change it (the
//! recorded command, portal or respawn does that in the replay too). The region lies in the
//! dimension with the most moves; the players' ways in the others are `views` (entities only).
//!
//! A session with data packs (`level/datapacks/`, the enabled packs of the recorded world)
//! has them as `world.level`, so both servers load the same packs.
//!
//! Bedrock players (#434, [`bedrock_players`]) are left out like the other players of a
//! scenario with `only`: their inputs come from the Bedrock frontend, not from a Java client,
//! so Vanilla cannot judge them. The scenario lists them in `bedrock_players`; one without
//! Java players is no scenario ([`ONLY_BEDROCK`]).
//!
//! A replay ends before the first `untracked` entry (a command of the server, an own or plugin
//! command, a plugin call that may have changed the world or a player outside the recording):
//! Vanilla cannot follow it from there ([`ends_untracked`]). The server writes a checkpoint
//! right after such a change, and the comparison goes on from it as a segment of its own
//! ([`resume_checkpoints`], also without `--segments`). The ticks in between are counted as
//! not comparable, by the entry's kind (own command, plugin, command; [`not_comparable`]),
//! never as equal and never as a divergence.
//!
//! Segments (#392): a recording with checkpoints (`checkpoints/<tick>/`, written by the server
//! every few minutes) splits into segments, each from one checkpoint to the next, that replay
//! independently ([`Start`], [`segment`]): the segment's world is the session's snapshot with
//! the checkpoint's chunks over it, its players start in their checkpointed state and select
//! the hotbar slot of their last `set_carried_item` before it (a checkpoint does not keep
//! it). A matching start and stop across the boundary restore the unfinished dig.
//! The players must follow their recorded moves ([`crate::follow`]). A resync
//! after a divergence starts the rest of a segment the same way from Vanilla's state at the
//! divergent tick (`"checkpoint"` of the Vanilla recorder).

mod digs;

use digs::{checkpoint_digs, observe_dig, resume_digs};
use hybrid_base::jcast;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// The packet classes a replay compares ([`crate::packet_class`]); a class joins once the
/// known differences of its packets are fixed.
pub const REPLAY_CLASSES: &[&str] = &["dig"];

/// Ticks a replay runs on after the last packet.
pub const TAIL: u32 = 20;
/// Blocks around the players' ways that the region observes horizontally (reach and more).
const MARGIN_XZ: i32 = 6;
/// Blocks below and above the players' feet that the region observes.
const MARGIN_DOWN: i32 = 4;
const MARGIN_UP: i32 = 6;
/// Overworld build limits (the Nether's and the End's: [`build_limits`]).
const MIN_Y: i32 = -64;
const MAX_Y: i32 = 319;
/// The largest region a replay observes (blocks per frame); a session is cut before its players
/// leave it.
pub const LARGE_REGION: i64 = 1_000_000;

/// The packet that selects a hotbar slot.
const HELD_SLOT: &str = "set_carried_item";

/// Packets whose body starts with the position of the player or its vehicle (three doubles).
const MOVES: &[&str] = &["move_player_pos", "move_player_pos_rot", "move_vehicle"];

/// The start of the error of a recording whose players are all Bedrock players.
pub const ONLY_BEDROCK: &str = "only Bedrock players";

/// The anonymous ids of the Java players that joined in the recording in `dir` (not the
/// Bedrock players, #434).
pub fn players(dir: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join("packets.jsonl")).unwrap_or_default();
    let bedrock = hybrid_server::bedrock_players(&text);
    let mut out: Vec<String> = Vec::new();
    for line in text.lines().filter(|l| l.contains("\"join\"")) {
        if let Ok(entry) = serde_json::from_str::<Value>(line)
            && let Some(name) = entry["join"].as_str()
            && !out.iter().any(|n| n == name)
            && !bedrock.iter().any(|n| n == name)
        {
            out.push(name.to_owned());
        }
    }
    out
}

/// The anonymous ids of the Bedrock players of the recording in `dir` (#434): marked so in
/// their join, or recognised by their moves in a recording from before the mark.
pub fn bedrock_players(dir: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join("packets.jsonl")).unwrap_or_default();
    hybrid_server::bedrock_players(&text)
}

/// What the description of a scenario that ends at an untracked change says.
const ENDS_UNTRACKED: &str = "Ends before tick";

/// Whether the scenario of a session ends before an untracked change of the world or a player
/// (`untracked` in the recording).
pub fn ends_untracked(scenario: &Value) -> bool {
    scenario["description"]
        .as_str()
        .is_some_and(|d| d.contains(ENDS_UNTRACKED))
}

/// Whether the scenario of a session was cut ([`LARGE_REGION`]).
pub fn is_cut(scenario: &Value) -> bool {
    scenario["description"]
        .as_str()
        .is_some_and(|d| d.contains(", cut before tick"))
}

/// The marks of the recording in `dir` (`/hybrid session mark`, #374): recording tick and
/// note.
pub fn marks(dir: &Path) -> Vec<(u64, String)> {
    let meta: Value = std::fs::read_to_string(dir.join("meta.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    meta["marks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let note = m["note"].as_str().unwrap_or("").to_owned();
            m["tick"].as_u64().map(|t| (t, note))
        })
        .collect()
}

/// Where a replay of a recording starts.
#[derive(Clone, Debug)]
pub struct Start {
    /// The recording tick whose packets come first (0: the session's start).
    pub tick: u64,
    /// The world snapshot it starts on (Anvil `region/`, `entities/`, `poi/`) of the overworld.
    pub world: PathBuf,
    /// The folder whose `dimensions/<namespace>/<path>/` hold the snapshots of the other
    /// dimensions (recordings of format 2, #1124).
    pub others: PathBuf,
    /// The checkpoint's `state.json` (players, time, weather); `None` at the session's start.
    pub state: Option<Value>,
    checkpoint_entities: bool,
}

impl Start {
    /// The start of the session in `dir`.
    pub fn session(dir: &Path) -> Start {
        Start {
            tick: 0,
            world: dir.join("world"),
            others: dir.to_path_buf(),
            state: None,
            checkpoint_entities: false,
        }
    }

    /// The start from the checkpoint folder `checkpoint` (`world/`, `state.json`) at recording
    /// tick `tick`.
    pub fn checkpoint(tick: u64, checkpoint: &Path) -> Result<Start, String> {
        let path = checkpoint.join("state.json");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let state = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Start {
            tick,
            world: checkpoint.join("world"),
            others: checkpoint.to_path_buf(),
            state: Some(state),
            checkpoint_entities: false,
        })
    }

    /// The snapshots of the dimensions besides the overworld: dimension key and folder.
    pub fn dimensions(&self) -> Vec<(String, PathBuf)> {
        dimension_folders(&self.others)
    }
}

/// The `dimensions/<namespace>/<path>/` folders in `root`: dimension key and folder.
fn dimension_folders(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let list = |dir: &Path| -> Vec<(String, PathBuf)> {
        let mut entries: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
            .collect();
        entries.sort();
        entries
    };
    for (namespace, folder) in list(&root.join("dimensions")) {
        for (path, dir) in list(&folder) {
            out.push((format!("{namespace}:{path}"), dir));
        }
    }
    out
}

/// The recording ticks of the complete checkpoints of the recording in `dir`, in order.
pub fn checkpoints(dir: &Path) -> Vec<u64> {
    let mut out: Vec<u64> = std::fs::read_dir(dir.join("checkpoints"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.path().join("state.json").is_file())
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .collect();
    out.sort_unstable();
    out
}

/// The checkpoints the replay goes on from after untracked changes: for each `untracked`
/// entry the first checkpoint after it, in order.
pub fn resume_checkpoints(dir: &Path) -> Vec<u64> {
    let all = checkpoints(dir);
    let text = std::fs::read_to_string(dir.join("packets.jsonl")).unwrap_or_default();
    let mut out: Vec<u64> = text
        .lines()
        .filter(|l| l.contains("\"untracked\""))
        .filter_map(|l| serde_json::from_str::<Value>(l).ok()?["tick"].as_u64())
        .filter_map(|u| all.iter().copied().find(|&c| c > u))
        .collect();
    out.dedup();
    out
}

/// The ticks of a segment a replay does not compare because of an `untracked` entry: from it to
/// the segment's end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotComparable {
    /// The recording tick of the entry.
    pub tick: u64,
    /// The recording ticks from it to the segment's end.
    pub ticks: u64,
    /// What it was.
    pub kind: hybrid_server::Untracked,
    /// The entry's text, with the player it names (`command spawn of p0`).
    pub what: String,
}

impl NotComparable {
    /// Its JSON object in `sessions.jsonl` (`tick`, `ticks`, `kind`, `what`).
    pub fn json(&self) -> Value {
        json!({
            "tick": self.tick,
            "ticks": self.ticks,
            "kind": self.kind.name(),
            "what": self.what,
        })
    }
}

/// The first `untracked` entry of the recording in `dir` from recording tick `start` up to
/// `end` (exclusive; `None`: the recording's end) and the ticks from it to there, which a
/// replay of that segment does not compare.
pub fn not_comparable(dir: &Path, start: u64, end: Option<u64>) -> Option<NotComparable> {
    let text = std::fs::read_to_string(dir.join("packets.jsonl")).ok()?;
    let (tick, entry) = text
        .lines()
        .filter(|l| l.contains("\"untracked\""))
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|e| Some((e["tick"].as_u64()?, e)))
        .find(|(t, _)| *t >= start && end.is_none_or(|e| *t < e))?;
    let what = entry["untracked"].as_str().unwrap_or_default();
    let end = end.unwrap_or_else(|| ticks(dir)).max(tick + 1);
    Some(NotComparable {
        tick,
        ticks: end - tick,
        kind: hybrid_server::Untracked::of_entry(entry["kind"].as_str(), what),
        what: match entry["player"].as_str() {
            Some(p) => format!("{what} of {p}"),
            None => what.to_owned(),
        },
    })
}

/// The recording ticks of a recording: from `meta.json`, else the last entry's.
pub fn ticks(dir: &Path) -> u64 {
    let meta: Value = std::fs::read_to_string(dir.join("meta.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    if let Some(t) = meta["ticks"].as_u64() {
        return t;
    }
    let text = std::fs::read_to_string(dir.join("packets.jsonl")).unwrap_or_default();
    text.lines()
        .rev()
        .find_map(|l| serde_json::from_str::<Value>(l).ok()?["tick"].as_u64())
        .map_or(0, |t| t + 1)
}

/// The start of the segment from the checkpoint at recording tick `tick` of the recording in
/// `dir`: its world (the session's snapshot with the checkpoint's chunks over it) is written to
/// `world`.
pub fn segment(dir: &Path, tick: u64, world: &Path) -> Result<Start, String> {
    let checkpoint = dir.join("checkpoints").join(tick.to_string());
    let mut start = Start::checkpoint(tick, &checkpoint)?;
    let packets = dir.join("packets.jsonl");
    let targets: BTreeSet<u128> = std::fs::read_to_string(&packets)
        .map_err(|e| format!("{}: {e}", packets.display()))?
        .lines()
        .filter(|line| line.contains("uuid:"))
        .filter_map(|line| {
            let packet = serde_json::from_str::<Value>(line).ok()?;
            if packet["tick"].as_u64()? < tick {
                return None;
            }
            u128::from_str_radix(packet["target"].as_str()?.strip_prefix("uuid:")?, 16).ok()
        })
        .collect();
    start.checkpoint_entities = merge_world(&dir.join("world"), &start.world, world, &targets)?;
    // The other dimensions go below the merged overworld.
    let mut dimensions: Vec<String> = dimension_folders(dir)
        .into_iter()
        .chain(dimension_folders(&checkpoint))
        .map(|d| d.0)
        .collect();
    dimensions.sort();
    dimensions.dedup();
    for dimension in dimensions {
        let folder = hybrid_server::dimension_folder(&dimension);
        start.checkpoint_entities |= merge_world(
            &dir.join(&folder),
            &checkpoint.join(&folder),
            &world.join(&folder),
            &targets,
        )?;
    }
    start.world = world.to_path_buf();
    start.others = world.to_path_buf();
    Ok(start)
}

/// Keep pickups and packet targets (including their mounts). The End fight needs its
/// existing dragon and crystals or it creates a fresh dragon with a different attack cycle.
fn checkpoint_entity(entity: &hybrid_nbt::Compound, targets: &BTreeSet<u128>) -> bool {
    matches!(
        entity.get("id").and_then(hybrid_nbt::Tag::as_str),
        Some("minecraft:item" | "minecraft:ender_dragon" | "minecraft:end_crystal")
    ) || entity
        .get_uuid("UUID")
        .is_some_and(|u| targets.contains(&u))
        || matches!(entity.get("Passengers"), Some(hybrid_nbt::Tag::List(passengers)) if
            passengers.0.iter().any(|e| e.as_compound().is_some_and(|e| checkpoint_entity(e, targets))))
}

/// Writes the Anvil world `base` with the chunks of `over` over it to `to` (on the same file
/// system, the unchanged files of `base` as hard links). Returns whether any entities were saved.
fn merge_world(
    base: &Path,
    over: &Path,
    to: &Path,
    targets: &BTreeSet<u128>,
) -> Result<bool, String> {
    use hybrid_storage::{
        compression::Compression, entities::EntityStorage, region::RegionFile,
    };
    let mut saved = EntityStorage::new(over, Compression::Deflate);
    let mut restored = EntityStorage::new(to, Compression::Deflate);
    let mut has_entities = false;
    let err = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    if let Err(e) = std::fs::remove_dir_all(to)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(err(to, e));
    }
    for folder in ["region", "entities", "poi"] {
        let target = to.join(folder);
        std::fs::create_dir_all(&target).map_err(|e| err(&target, e))?;
        // A drop in the initial snapshot may already have been picked up. Only load
        // entities explicitly present in the checkpoint.
        if folder != "entities" {
            // Link unchanged files and copy those that will receive checkpoint chunks.
            for entry in std::fs::read_dir(base.join(folder))
                .into_iter()
                .flatten()
                .flatten()
            {
                if entry.file_type().is_ok_and(|t| t.is_file()) {
                    let dest = target.join(entry.file_name());
                    let changed = over.join(folder).join(entry.file_name()).is_file();
                    if changed || std::fs::hard_link(entry.path(), &dest).is_err() {
                        std::fs::copy(entry.path(), &dest).map_err(|e| err(&dest, e))?;
                    }
                }
            }
        }
        for entry in std::fs::read_dir(over.join(folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some((rx, rz)) = name
                .strip_prefix("r.")
                .and_then(|n| n.strip_suffix(".mca"))
                .and_then(|n| n.split_once('.'))
                .and_then(|(x, z)| Some((x.parse::<i32>().ok()?, z.parse::<i32>().ok()?)))
            else {
                continue;
            };
            if folder == "entities" {
                for i in 0..32 * 32 {
                    let pos = hybrid_base::ChunkPos::new(rx * 32 + i % 32, rz * 32 + i / 32);
                    let mut entities = saved.load(pos).map_err(|e| err(&entry.path(), e))?;
                    entities.retain(|e| checkpoint_entity(e, targets));
                    if !entities.is_empty() {
                        restored.save(pos, entities).map_err(|e| err(&target, e))?;
                        has_entities = true;
                    }
                }
                continue;
            }
            let source = RegionFile::open(&entry.path(), false)
                .map_err(|e| err(&entry.path(), e))?
                .ok_or_else(|| format!("{}: no region file", entry.path().display()))?;
            let dest = target.join(&name);
            let mut file = RegionFile::open(&dest, true)
                .map_err(|e| err(&dest, e))?
                .ok_or_else(|| format!("{}: cannot create", dest.display()))?;
            for i in 0..32 * 32 {
                let pos = hybrid_base::ChunkPos::new(rx * 32 + i % 32, rz * 32 + i / 32);
                if let Some(record) = source.read_record(pos).map_err(|e| err(&entry.path(), e))? {
                    file.write_record(pos, &record).map_err(|e| err(&dest, e))?;
                }
            }
            file.sync().map_err(|e| err(&dest, e))?;
        }
    }
    restored.flush().map_err(|e| err(to, e))?;
    Ok(has_entities)
}

/// The scenario of the recording in `dir`, at most `max_ticks` long (but at least to [`TAIL`]
/// ticks after its last mark); with `only`, of that
/// player alone (players far apart need regions of their own; what targets another player
/// targets `none`).
pub fn scenario(dir: &Path, max_ticks: Option<u32>, only: Option<&str>) -> Result<Value, String> {
    scenario_from(dir, &Start::session(dir), None, max_ticks, only)
}

/// The player `name` left the recording at `tick` (`left` of its spec): both servers keep it as
/// an idle body; Vanilla does not count it floating from there on, which would kick it after
/// the recorded server let it go.
fn mark_left(entities: &mut [Value], name: &str, tick: u32) {
    if let Some(spec) = entities.iter_mut().rev().find(|e| e["name"] == name) {
        spec["left"] = json!(tick);
    }
}

/// Ends the replay before an untracked change or the cut: drops the actions from there on.
fn end_early(
    dir: &Path,
    untracked: Option<&(u32, String)>,
    cut: Option<u32>,
    actions: &mut Vec<Value>,
    ticks: &mut u32,
) -> Result<(), String> {
    if let Some((t, what)) = untracked {
        if *t <= 1 {
            return Err(format!(
                "{}: changed outside the recording at its start ({what}): not compared",
                dir.display()
            ));
        }
        actions.retain(|a| a["tick"].as_u64().is_some_and(|a| a < u64::from(*t)));
        *ticks = (*ticks).min(t - 1);
    }
    if let Some(cut) = cut {
        actions.retain(|a| a["tick"].as_u64().is_some_and(|t| t < u64::from(cut)));
        *ticks = (*ticks).min(cut.saturating_sub(1)).max(1);
    }
    Ok(())
}

/// The scenario of the recording in `dir` from `start` up to the recording tick `end`
/// (exclusive; it then runs to that tick even without packets), else like [`scenario`].
/// Scenario tick `t` plays the packets of recording tick `start.tick + t - 1`.
pub fn scenario_from(
    dir: &Path,
    start: &Start,
    end: Option<u64>,
    max_ticks: Option<u32>,
    only: Option<&str>,
) -> Result<Value, String> {
    let read = |name: &str| {
        std::fs::read_to_string(dir.join(name)).map_err(|e| format!("{}: {e}", dir.display()))
    };
    let packets = read("packets.jsonl")?;
    let bedrock = hybrid_server::bedrock_players(&packets);
    let left_out =
        |player: &str| only.is_some_and(|o| o != player) || bedrock.iter().any(|b| b == player);
    let meta: Value = serde_json::from_str(&read("meta.json")?)
        .map_err(|e| format!("{}/meta.json: {e}", dir.display()))?;
    let state = start.state.as_ref().unwrap_or(&Value::Null);
    let max_ticks = max_ticks_for(dir, start, end, max_ticks);
    let world = std::fs::canonicalize(&start.world)
        .map_err(|e| format!("{}: {e}", start.world.display()))?;
    let mut entities = Vec::new();
    let level = dir.join("level");
    let packs_copied =
        std::fs::read_dir(level.join("datapacks")).is_ok_and(|mut d| d.next().is_some());
    let settings = Settings::of(&meta, state, packs_copied);
    let mut actions = settings.actions.clone();
    let mut encounters = Vec::new();
    let mut last = 0u32;
    let mut ways = Ways::default();
    // The dimension each player is in.
    let mut dimension_of: BTreeMap<String, String> = BTreeMap::new();
    // The tick before which the session is cut.
    let mut cut = None;
    // The tick before which it ends at an untracked change, and what it was.
    let mut untracked: Option<(u32, String)> = None;
    // The players of a checkpoint are there from the start.
    checkpoint_players(
        state,
        &left_out,
        &mut ways,
        &mut dimension_of,
        &mut entities,
    )?;
    actions.extend(select_held_slots(&packets, start.tick, &entities));
    let mut digs = checkpoint_digs(&entities);
    for (n, line) in packets.lines().enumerate() {
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            // The last line of a session that is still running may be incomplete.
            continue;
        };
        let bad = || format!("packets.jsonl line {}: {line}", n + 1);
        let recorded = entry["tick"].as_u64().ok_or_else(bad)?;
        if recorded < start.tick {
            observe_dig(&mut digs, &entry, recorded, start.tick);
            continue;
        }
        if end.is_some_and(|e| recorded >= e) {
            break;
        }
        let tick = u32::try_from(recorded - start.tick + 1).map_err(|_| bad())?;
        if max_ticks.is_some_and(|m| tick > m) {
            break;
        }
        if let Some(what) = entry["untracked"].as_str() {
            let who = entry["player"]
                .as_str()
                .map_or_else(String::new, |p| format!(" of {p}"));
            untracked = Some((tick, format!("{what}{who}")));
            break;
        }
        observe_dig(&mut digs, &entry, recorded, start.tick);
        if let Some(name) = entry["join"].as_str() {
            if left_out(name) {
                continue;
            }
            let pos = vec3(&entry["pos"]).ok_or_else(bad)?;
            let dimension = entry["dimension"].as_str().unwrap_or(OVERWORLD);
            if !ways.include(dimension, pos) {
                cut = Some(tick);
                break;
            }
            dimension_of.insert(name.to_owned(), dimension.to_owned());
            let mut spec = client_player(name, &entry);
            if tick > 1 {
                spec["join"] = json!(tick);
            }
            entities.push(spec);
        } else if let Some(name) = entry["leave"].as_str() {
            mark_left(&mut entities, name, tick);
        } else if entry["player"].as_str().is_some_and(left_out) {
            // A left-out player's actions are dropped.
        } else if entry["damage"].is_array() {
            let mut observed = entry;
            observed["tick"] = json!(tick);
            encounters.push(observed);
            last = last.max(tick);
        } else if let (Some(player), Some(dimension)) =
            (entry["player"].as_str(), entry["dimension"].as_str())
        {
            // A dimension change (#1124): it follows from the packets; the region there.
            let pos = vec3(&entry["pos"]).ok_or_else(bad)?;
            if !ways.include(dimension, pos) {
                cut = Some(tick);
                break;
            }
            dimension_of.insert(player.to_owned(), dimension.to_owned());
            if entry["cause"] == "respawn" {
                encounters.push(json!({"tick": tick, "player": player, "pos": pos}));
                last = last.max(tick);
            }
        } else if let (Some(player), Some(command)) =
            (entry["player"].as_str(), entry["command"].as_str())
        {
            actions.push(json!({
                "tick": tick,
                "op": "command",
                "command": format!("execute as {player} at {player} run {command}"),
            }));
            last = last.max(tick);
        } else if let Some(player) = entry["player"].as_str() {
            let packet = entry["packet"].as_str().ok_or_else(bad)?;
            let data = entry["data"].as_str().ok_or_else(bad)?;
            let dimension = dimension_of.get(player).map_or(OVERWORLD, String::as_str);
            if MOVES.contains(&packet)
                && let Some(p) = leading_position(data)
                && !ways.include(dimension, p)
            {
                cut = Some(tick);
                break;
            }
            actions.push(packet_action(
                &entry,
                tick,
                [player, packet, data],
                &left_out,
            ));
            last = last.max(tick);
        }
    }
    if entities.is_empty() {
        return Err(no_player_error(dir, only, &bedrock));
    }
    let mut ticks = scenario_ticks(start, end, last, max_ticks);
    end_early(dir, untracked.as_ref(), cut, &mut actions, &mut ticks)?;
    resume_digs(digs, &mut entities, &mut actions);
    let (main, views) = ways.regions();
    let mut description = description(dir, only, start, state, cut, &bedrock);
    describe_end(&mut description, untracked.as_ref(), &settings.notes);
    let mut scenario = session_world(&meta, state, &world, &settings);
    scenario["description"] = json!(description);
    scenario["region"] = main.1;
    scenario["ticks"] = json!(ticks);
    scenario["entities"] = Value::Array(entities);
    scenario["actions"] = Value::Array(actions);
    scenario["bedrock_players"] = json!(bedrock);
    let boundary = start.state.as_ref().unwrap_or(&meta);
    recording_state(&mut scenario, boundary, encounters, ticks);
    spawn_seeds(&mut scenario, settings.spawn_search);
    on_server(&mut scenario, &settings, packs_copied.then_some(&level));
    across_dimensions(&mut scenario, start, &main.0, views)?;
    Ok(scenario)
}

fn session_world(meta: &Value, state: &Value, world: &Path, settings: &Settings) -> Value {
    json!({
        "world": {
            "seed": meta["seed"].as_i64().unwrap_or(0),
            "snapshot": world.to_string_lossy(),
            // The edge of the recorded world post-processes in a varying order (#499).
            "unordered_ticks": true,
        },
        // The day count matters for the moon phase only (8 days).
        "time": state["day_time"]
            .as_i64()
            .or_else(|| meta["day_time"].as_i64())
            .unwrap_or(0)
            .rem_euclid(24_000 * 8),
        "weather": recorded(state, meta, "weather", "clear"),
        "difficulty": recorded(state, meta, "difficulty", "normal"),
        "client_tick_end": false,
        // The players' own random: every sprint particle, sound and throw must draw alike.
        "player_rng": true,
        // A replay whose players stop following their recorded moves fails (`crate::follow`).
        crate::follow::FOLLOW_MOVES: true,
        "rules": settings.rules,
        "features": settings.features,
        "server": settings.server,
    })
}

/// `PlayerSpawnFinder.findSpawn` (not in spectator or adventure mode): the square it searches.
fn spawn_search(
    x: i32,
    z: i32,
    rules: &serde_json::Map<String, Value>,
    (cx, cz, size): (f64, f64, f64),
) -> SpawnSearch {
    let rule = rules.get("respawn_radius");
    let radius = rule
        .and_then(Value::as_str)
        .and_then(|r| r.parse::<i32>().ok())
        .or_else(|| {
            rule.and_then(Value::as_i64)
                .and_then(|r| i32::try_from(r).ok())
        })
        .unwrap_or(10)
        .max(0);
    // `WorldBorder.getDistanceToBorder`.
    let edge = |c: f64, sign: f64| (c + sign * size / 2.0).clamp(-BORDER_MAX_EDGE, BORDER_MAX_EDGE);
    let (fx, fz) = (f64::from(x), f64::from(z));
    let to_border = (fx - edge(cx, -1.0))
        .min(edge(cx, 1.0) - fx)
        .min(fz - edge(cz, -1.0))
        .min(edge(cz, 1.0) - fz);
    let to_border = jcast::d2i(to_border.floor());
    let radius = if to_border <= 1 {
        1
    } else {
        radius.min(to_border)
    };
    SpawnSearch { x, z, radius }
}

/// `world.spawn_seeds`: a respawn around the world spawn tries the columns of its square from a
/// random index on, drawn from a random of its own that a session does not record. For every
/// recorded respawn in the square, the seed whose first index is the recorded column, so both
/// replays try it first (a column the session skipped would not have been its spawn).
fn spawn_seeds(scenario: &mut Value, search: Option<SpawnSearch>) {
    use hybrid_base::random::{LegacyRandom, RandomSource as _};
    let Some(search) = search else {
        return;
    };
    let side = search.radius * 2 + 1;
    let count = i32::try_from((i64::from(side) * i64::from(side)).min(1024)).unwrap_or(1024);
    let seeds: Vec<i64> = scenario["encounters"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| vec3(&e["pos"]))
        .filter_map(|[x, _, z]| {
            let dx = jcast::d2i(x.floor()) - search.x + search.radius;
            let dz = jcast::d2i(z.floor()) - search.z + search.radius;
            let index = dz * side + dx;
            ((0..side).contains(&dx) && (0..side).contains(&dz) && index < count).then_some(index)
        })
        .filter_map(|index| {
            (0..1 << 24).find(|&seed| LegacyRandom::new(seed).next_int_bounded(count) == index)
        })
        .collect();
    if !seeds.is_empty() {
        scenario["world"]["spawn_seeds"] = json!(seeds);
    }
}

fn recording_state(scenario: &mut Value, boundary: &Value, mut encounters: Vec<Value>, ticks: u32) {
    let recorded_settings = &boundary["settings"];
    if let Some(time) = boundary["game_time"].as_i64() {
        scenario["world"]["game_time"] = json!(time);
    }
    if let Some(random) = recorded_settings["overworld_random_state"].as_i64() {
        scenario["world"]["overworld_random_state"] = json!(random);
    }
    if let Some(seed) = recorded_settings["entity_seed"].as_i64() {
        scenario["entity_seed"] = json!(seed);
    }
    if !encounters.is_empty() {
        encounters.retain(|e| e["tick"].as_u64().is_some_and(|t| t <= u64::from(ticks)));
        scenario["encounters"] = Value::Array(encounters);
    }
}

/// A session in more dimensions than the overworld (#1124): the region lies in `main`, the
/// players' ways in the others are `views`, and the snapshots of the other dimensions load.
fn across_dimensions(
    scenario: &mut Value,
    start: &Start,
    main: &str,
    views: Vec<Value>,
) -> Result<(), String> {
    if start.checkpoint_entities {
        scenario["world"]["entities"] = json!(true);
    }
    let dimensions = start.dimensions();
    if main == OVERWORLD && views.is_empty() && dimensions.is_empty() {
        return Ok(());
    }
    if scenario["dimensions"].as_bool() != Some(true) {
        return Err(
            "recorded with experimental features in more dimensions than the overworld: \
             not compared"
                .to_owned(),
        );
    }
    if main != OVERWORLD {
        scenario["dimension"] = json!(main);
    }
    if !views.is_empty() {
        scenario["views"] = Value::Array(views);
    }
    if !dimensions.is_empty() {
        let mut map = serde_json::Map::new();
        for (dimension, dir) in dimensions {
            let dir = std::fs::canonicalize(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            map.insert(dimension, json!(dir.to_string_lossy()));
        }
        scenario["world"]["dimensions"] = Value::Object(map);
    }
    Ok(())
}

/// The overworld's dimension key.
const OVERWORLD: &str = "minecraft:overworld";

/// The ticks of a scenario from `start` to `end` (else [`TAIL`] ticks after its `last` packet),
/// at most `max_ticks`.
fn scenario_ticks(start: &Start, end: Option<u64>, last: u32, max_ticks: Option<u32>) -> u32 {
    match end {
        Some(e) => u32::try_from(e.saturating_sub(start.tick)).unwrap_or(u32::MAX),
        None => last.saturating_add(TAIL),
    }
    .min(max_ticks.unwrap_or(u32::MAX))
    .max(1)
}

/// The boxes around the players' ways per dimension, in the order the dimensions came.
#[derive(Default)]
struct Ways {
    /// Dimension, smallest and largest block, and the positions taken in.
    boxes: Vec<(String, [i32; 3], [i32; 3], u64)>,
}

impl Ways {
    /// Takes `p` in `dimension` into its box; false (and the boxes unchanged) when they would
    /// get too large together.
    fn include(&mut self, dimension: &str, p: [f64; 3]) -> bool {
        if !p.iter().all(|c| c.is_finite() && c.abs() < 3.0e7) {
            return true;
        }
        let i = self
            .boxes
            .iter()
            .position(|b| b.0 == dimension)
            .unwrap_or_else(|| {
                self.boxes
                    .push((dimension.to_owned(), [i32::MAX; 3], [i32::MIN; 3], 0));
                self.boxes.len() - 1
            });
        let (mut lo, mut hi) = (self.boxes[i].1, self.boxes[i].2);
        for k in 0..3 {
            let c = jcast::d2i(p[k].floor());
            lo[k] = lo[k].min(c);
            hi[k] = hi[k].max(c);
        }
        let others: i64 = self
            .boxes
            .iter()
            .enumerate()
            .filter(|(j, b)| *j != i && b.3 > 0)
            .map(|(_, b)| volume(&b.0, b.1, b.2))
            .sum();
        if others + volume(dimension, lo, hi) > LARGE_REGION {
            if self.boxes[i].3 == 0 {
                self.boxes.remove(i);
            }
            return false;
        }
        let b = &mut self.boxes[i];
        (b.1, b.2, b.3) = (lo, hi, b.3 + 1);
        true
    }

    /// The region (its dimension and box) in the dimension with the most positions (the
    /// overworld without any), and the views of the others.
    fn regions(&self) -> ((String, Value), Vec<Value>) {
        let main = self
            .boxes
            .iter()
            .enumerate()
            .max_by_key(|(i, b)| (b.3, std::cmp::Reverse(*i)))
            .map(|(i, _)| i);
        let Some(main) = main else {
            return (
                (
                    OVERWORLD.to_owned(),
                    region(OVERWORLD, [i32::MAX; 3], [i32::MIN; 3]),
                ),
                Vec::new(),
            );
        };
        let views = self
            .boxes
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != main)
            .map(|(_, b)| json!({"dimension": b.0, "region": region(&b.0, b.1, b.2)}))
            .collect();
        let b = &self.boxes[main];
        ((b.0.clone(), region(&b.0, b.1, b.2)), views)
    }
}

/// Runs the scenario on the server with all dimensions, comparing the [`REPLAY_CLASSES`]
/// (not with experimental features), and with the data packs of the session in `packs`.
fn on_server(scenario: &mut Value, settings: &Settings, packs: Option<&PathBuf>) {
    if settings.features.is_empty() {
        scenario["dimensions"] = json!(true);
        scenario["client_classes"] = json!(REPLAY_CLASSES);
    }
    // The data packs the session ran with (`level/datapacks/`) are enabled on both servers.
    if let Some(level) = packs {
        scenario["dimensions"] = json!(true);
        scenario["world"]["level"] = json!(level.to_string_lossy());
    }
}

/// Adds to a scenario's `description` where it ends at an untracked change and the notes on
/// what of the recorded settings it does not reproduce.
fn describe_end(description: &mut String, untracked: Option<&(u32, String)>, notes: &[String]) {
    if let Some((t, what)) = untracked {
        let _ = write!(
            description,
            " {ENDS_UNTRACKED} {t}: changed outside the recording ({what})."
        );
    }
    for note in notes {
        let _ = write!(description, " {note}");
    }
}

/// The players of the checkpoint `state` (not left out) into `entities` and the regions.
fn checkpoint_players(
    state: &Value,
    left_out: &impl Fn(&str) -> bool,
    ways: &mut Ways,
    dimension_of: &mut BTreeMap<String, String>,
    entities: &mut Vec<Value>,
) -> Result<(), String> {
    for player in state["players"].as_array().into_iter().flatten() {
        let Some(name) = player["name"].as_str() else {
            continue;
        };
        if left_out(name) {
            continue;
        }
        let pos = vec3(&player["pos"]).ok_or_else(|| format!("bad checkpoint player {player}"))?;
        let dimension = player["dimension"].as_str().unwrap_or(OVERWORLD);
        ways.include(dimension, pos);
        dimension_of.insert(name.to_owned(), dimension.to_owned());
        entities.push(client_player(name, player));
    }
    Ok(())
}

/// A checkpoint does not keep the hotbar slot its `players` selected: the actions that select
/// it again before their first packet (the `set_carried_item` each sent last before recording
/// tick `start` in `packets`), or they would dig and use with the item of slot 0.
fn select_held_slots(packets: &str, start: u64, players: &[Value]) -> Vec<Value> {
    let mut held = BTreeMap::new();
    for line in packets.lines().filter(|l| l.contains(HELD_SLOT)) {
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if entry["tick"].as_u64().is_none_or(|t| t >= start) {
            break;
        }
        if let (Some(player), Some(data)) = (entry["player"].as_str(), entry["data"].as_str())
            && entry["packet"].as_str() == Some(HELD_SLOT)
        {
            held.insert(player.to_owned(), data.to_owned());
        }
    }
    players
        .iter()
        .filter_map(|p| {
            let player = p["name"].as_str()?;
            Some(json!({
                "tick": 1,
                "op": "packet",
                "entity": player,
                "packet": HELD_SLOT,
                "data": held.get(player)?,
            }))
        })
        .collect()
}

/// The text `key` of the checkpoint `state`, else of the session's `meta`, else `default`.
fn recorded<'a>(state: &'a Value, meta: &'a Value, key: &str, default: &'a str) -> &'a str {
    state[key]
        .as_str()
        .or_else(|| meta[key].as_str())
        .unwrap_or(default)
}

/// The ticks at most (`max_ticks`), enough for the last mark before `end` and a tail.
fn max_ticks_for(
    dir: &Path,
    start: &Start,
    end: Option<u64>,
    max_ticks: Option<u32>,
) -> Option<u32> {
    let last_mark = marks(dir)
        .iter()
        .map(|m| m.0)
        .filter(|&t| t >= start.tick && end.is_none_or(|e| t < e))
        .map(|t| t - start.tick)
        .max();
    max_ticks.map(|m| {
        last_mark.map_or(m, |t| {
            m.max(
                u32::try_from(t)
                    .unwrap_or(u32::MAX)
                    .saturating_add(1 + TAIL),
            )
        })
    })
}

/// A client player `name` as a scenario entity, from its checkpoint state or join `v` (in its
/// `dimension`, #1124).
fn client_player(name: &str, v: &Value) -> Value {
    let mut player = json!({
        "name": name,
        "type": "minecraft:player",
        "client": true,
        "pos": v["pos"],
        "rot": v["rot"],
        "game_mode": v["game_mode"],
        "food": v["food"],
        "inventory": v["inventory"],
        "op": v["op"].as_bool().unwrap_or(false),
    });
    if let Some(random) = v["random_state"].as_i64() {
        player["random_state"] = json!(random);
    }
    // Older recordings have no health: the player keeps its full health.
    if let Some(health) = v["health"].as_f64() {
        player["health"] = json!(health);
    }
    // Nor the menu counter: the player's next menu gets id 1.
    if let Some(counter) = v["container_counter"].as_i64() {
        player["container_counter"] = json!(counter);
    }
    if let Some(dimension) = v["dimension"].as_str().filter(|d| *d != OVERWORLD) {
        player["dimension"] = json!(dimension);
    }
    // A checkpoint's own dig (`null`: none); older ones are inferred from the packets.
    if let Some(dig) = v.get("dig") {
        player["dig"] = dig.clone();
    }
    player
}

/// The `packet` action of `entry` (`[player, packet, data]`); a left-out target is `none`.
fn packet_action(
    entry: &Value,
    tick: u32,
    [player, packet, data]: [&str; 3],
    left_out: &impl Fn(&str) -> bool,
) -> Value {
    let mut action = json!({
        "tick": tick,
        "op": "packet",
        "entity": player,
        "packet": packet,
        "data": data,
    });
    if let Some(t) = entry["target"].as_str() {
        let t = if t.starts_with('p') && left_out(t) {
            "none"
        } else {
            t
        };
        action["target"] = json!(t);
    }
    action
}

/// Why a session without (Java) players has no scenario.
fn no_player_error(dir: &Path, only: Option<&str>, bedrock: &[String]) -> String {
    if !bedrock.is_empty() && only.is_none_or(|o| bedrock.iter().any(|b| b == o)) {
        return format!(
            "{ONLY_BEDROCK} ({}): not compared with Java Vanilla",
            bedrock.join(", ")
        );
    }
    format!("{}: no player joined", dir.display())
}

/// The scenario region around the players' ways `min`..`max` in `dimension`, with its
/// margins.
fn region(dimension: &str, min: [i32; 3], max: [i32; 3]) -> Value {
    let (low, high) = build_limits(dimension);
    json!([
        [
            min[0] - MARGIN_XZ,
            (min[1] - MARGIN_DOWN).clamp(low, high),
            min[2] - MARGIN_XZ
        ],
        [
            max[0] + MARGIN_XZ,
            (max[1] + MARGIN_UP).clamp(low, high),
            max[2] + MARGIN_XZ
        ],
    ])
}

/// The lowest and highest block of `dimension` (Vanilla's dimension types; others like the
/// overworld).
fn build_limits(dimension: &str) -> (i32, i32) {
    match dimension {
        "minecraft:the_nether" | "minecraft:the_end" => (0, 255),
        _ => (MIN_Y, MAX_Y),
    }
}

/// The scenario's description: the recording, where it starts, a cut and left-out players.
fn description(
    dir: &Path,
    only: Option<&str>,
    start: &Start,
    state: &Value,
    cut: Option<u32>,
    bedrock: &[String],
) -> String {
    let file_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("session");
    let mut name = match only {
        Some(p) => format!("{file_name}, player {p} alone"),
        None => file_name.to_owned(),
    };
    if start.tick > 0 {
        let what = if state["scenario_tick"].is_u64() {
            "Vanilla's state (resync)"
        } else {
            "its checkpoint"
        };
        name = format!("{name} from recording tick {} on {what}", start.tick);
    }
    let mut description = match cut {
        Some(t) => format!(
            "Session replay of the recording {name} (#152), cut before tick {t}: the players \
             went farther than the region holds."
        ),
        None => format!("Session replay of the recording {name} (#152)."),
    };
    if !bedrock.is_empty() {
        let _ = write!(
            description,
            " Bedrock players left out (not Java clients, #434): {}.",
            bedrock.join(", ")
        );
    }
    description
}

/// Game rules the scenario worlds reproduce (the game world's); a recording's others are named
/// in the description.
const REPLAYED_RULES: &[&str] = &[
    "random_tick_speed",
    "water_source_conversion",
    "lava_source_conversion",
    "block_drops",
    "entity_drops",
    "max_snow_accumulation_height",
    "fire_spread_radius_around_player",
    "spread_vines",
    "spawn_mobs",
    "spawn_monsters",
    "ender_pearls_vanish_on_death",
    "advance_time",
    "advance_weather",
    "mob_griefing",
    "mob_drops",
    "tnt_explodes",
    "tnt_explosion_drop_decay",
    "players_sleeping_percentage",
    "natural_health_regeneration",
    "max_minecart_speed",
    "respawn_radius",
];

/// The default world border (`WorldBorder.Settings.DEFAULT`): size and centre.
const BORDER_SIZE: f64 = 59_999_968.0;

/// What a recording keeps of the server's settings (`server` and `settings` of `meta.json`, a
/// checkpoint's `settings`), as the scenario reproduces it on both servers.
#[derive(Default)]
struct Settings {
    /// `"server"` of the scenario: spawn protection, flight, neighbour updates, tracking range.
    server: Value,
    /// `"rules"`: the recorded game rules the scenario worlds reproduce.
    rules: serde_json::Map<String, Value>,
    /// `"features"`: the experimental feature flags.
    features: Vec<Value>,
    /// Commands before tick 1: the world spawn and the world border.
    actions: Vec<Value>,
    /// What the description says about the rest.
    notes: Vec<String>,
    /// Where a respawn around the world spawn searches.
    spawn_search: Option<SpawnSearch>,
}

/// `PlayerSpawnFinder` around the world spawn: the square of columns within `radius` (the
/// `respawn_radius` rule, clamped to the world border) around `x`, `z`.
#[derive(Clone, Copy)]
struct SpawnSearch {
    x: i32,
    z: i32,
    radius: i32,
}

/// `WorldBorder.MAX_SIZE` / 2: the border's edges never lie further out.
const BORDER_MAX_EDGE: f64 = 29_999_984.0;

impl Settings {
    fn of(meta: &Value, state: &Value, packs_copied: bool) -> Settings {
        let server = &meta["server"];
        let now = if state["settings"].is_object() {
            &state["settings"]
        } else {
            &meta["settings"]
        };
        let mut out = Settings::default();
        if !server.is_object() || !now.is_object() {
            out.notes.push(
                "Recorded without the server's settings: the scenario's defaults.".to_owned(),
            );
            return out;
        }
        let command = |c: String| json!({"tick": 1, "op": "command", "command": c});
        let spawn = &now["spawn"];
        let spawn_pos = spawn["pos"]
            .as_array()
            .filter(|_| spawn["dimension"].as_str() == Some("minecraft:overworld"))
            .and_then(|p| {
                Some([
                    p.first()?.as_i64()?,
                    p.get(1)?.as_i64()?,
                    p.get(2)?.as_i64()?,
                ])
            });
        if let Some([x, y, z]) = spawn_pos {
            let yaw = spawn["yaw"].as_f64().unwrap_or(0.0);
            let pitch = spawn["pitch"].as_f64().unwrap_or(0.0);
            out.actions
                .push(command(format!("setworldspawn {x} {y} {z} {yaw} {pitch}")));
        }
        let border = &now["border"];
        let (cx, cz, size) = (
            border["center"][0].as_f64(),
            border["center"][1].as_f64(),
            border["size"].as_f64(),
        );
        if let (Some(cx), Some(cz), Some(size)) = (cx, cz, size) {
            if cx != 0.0 || cz != 0.0 {
                out.actions
                    .push(command(format!("worldborder center {cx} {cz}")));
            }
            if (size - BORDER_SIZE).abs() > 1.0e-6 {
                out.actions.push(command(format!("worldborder set {size}")));
            }
        }
        out.server = json!({
            "spawn_protection": server["spawn_protection"],
            "operators": now["operators"],
            "spawn": spawn_pos,
            "allow_flight": server["allow_flight"],
            "max_chained_neighbor_updates": server["max_chained_neighbor_updates"],
            "entity_broadcast_range_percentage": server["entity_broadcast_range_percentage"],
        });
        let mut skipped = Vec::new();
        for (rule, value) in now["rules"].as_object().into_iter().flatten() {
            if REPLAYED_RULES.contains(&rule.as_str()) {
                out.rules.insert(rule.clone(), value.clone());
            } else {
                skipped.push(format!("{rule}={}", value.as_str().unwrap_or("?")));
            }
        }
        out.spawn_search = spawn_pos.and_then(|[x, _, z]| {
            let border = (
                cx.unwrap_or(0.0),
                cz.unwrap_or(0.0),
                size.unwrap_or(BORDER_SIZE),
            );
            Some(spawn_search(
                i32::try_from(x).ok()?,
                i32::try_from(z).ok()?,
                &out.rules,
                border,
            ))
        });
        out.features = now["features"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| f.as_str() != Some("minecraft:vanilla"))
            .cloned()
            .collect();
        if !out.features.is_empty() {
            out.notes.push(
                "Recorded with experimental features: replayed on the level alone, without the \
                 players' packets."
                    .to_owned(),
            );
        }
        let profile = server["profile"].as_str().unwrap_or("vanilla");
        if profile != "vanilla" {
            out.notes.push(format!(
                "Recorded in the `{profile}` profile; Hybrid replays in `vanilla`, which is \
                 compared with Vanilla on the same inputs."
            ));
        }
        if !skipped.is_empty() {
            out.notes.push(format!(
                "Game rules not reproduced: {}.",
                skipped.join(", ")
            ));
        }
        let packs: Vec<&str> = now["packs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|p| *p != "vanilla" && !p.starts_with("minecraft:"))
            // Feature packs come with their flags.
            .filter(|p| {
                !out.features
                    .iter()
                    .any(|f| f.as_str() == Some(&format!("minecraft:{p}")))
            })
            .collect();
        if !packs.is_empty() && !packs_copied {
            out.notes
                .push(format!("Data packs not reproduced: {}.", packs.join(", ")));
        }
        out
    }
}

/// The number of blocks of the region around the players' ways `min`..`max` in `dimension`.
fn volume(dimension: &str, min: [i32; 3], max: [i32; 3]) -> i64 {
    let (low, high) = build_limits(dimension);
    let y0 = (min[1] - MARGIN_DOWN).clamp(low, high);
    let y1 = (max[1] + MARGIN_UP).clamp(low, high);
    let xz = |i: usize| i64::from(max[i] - min[i]) + 1 + 2 * i64::from(MARGIN_XZ);
    xz(0) * (i64::from(y1 - y0) + 1) * xz(2)
}

/// The number of blocks of a scenario's region.
pub fn region_volume(scenario: &Value) -> i64 {
    let c = |i: usize, j: usize| scenario["region"][i][j].as_i64().unwrap_or(0);
    (0..3).map(|j| c(1, j) - c(0, j) + 1).product()
}

pub(crate) fn vec3(v: &Value) -> Option<[f64; 3]> {
    Some([v[0].as_f64()?, v[1].as_f64()?, v[2].as_f64()?])
}

/// The three big-endian doubles a move packet's body starts with.
pub(crate) fn leading_position(hex: &str) -> Option<[f64; 3]> {
    let byte = |i: usize| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok();
    let mut out = [0.0; 3];
    for (k, c) in out.iter_mut().enumerate() {
        let mut bytes = [0u8; 8];
        for (j, b) in bytes.iter_mut().enumerate() {
            *b = byte(k * 8 + j)?;
        }
        *c = f64::from_be_bytes(bytes);
    }
    Some(out)
}
