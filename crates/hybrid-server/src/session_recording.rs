//! Session recording (`debug.session-recording`): for `cargo xtask parity replay`.
//!
//! A session runs from the first player that joins until the last one has left (test bots do
//! not start or keep a session, but are recorded while one runs) or it reaches
//! `debug.session-max-minutes`; then the next one starts at once. It covers every dimension:
//! at its start each world is saved and its chunk, entity and POI files are copied (all in the
//! same tick, [`recorder`]); then every tick the serverbound play packets each player's
//! connection handled are written, in the format of the parity scenarios' `packet` action. A
//! player that changes dimension keeps its anonymous id; its change is written as a
//! `dimension` entry. `cargo xtask parity replay` turns a session
//! into a scenario on the copied world and compares Vanilla and Hybrid tick by tick.
//!
//! `<dir>/<start time>/`:
//! - `world/`: `region/`, `entities/` and `poi/` of the overworld at the start (Anvil); of a
//!   world in the own format they are copied into `world-own/` first and converted to Anvil
//!   in the background (verified like `ss world-format`), then the folder is renamed to `world/`;
//! - `dimensions/<namespace>/<path>/` (`dimensions/minecraft/the_nether/`, ...): the same of
//!   every other dimension ([`dimension_folder`]);
//! - `complete`: an empty file written once the session ended and nothing writes into the
//!   folder any more (it can be uploaded or moved);
//! - `level/datapacks/`: a copy of each data pack of the world's `datapacks/` folder that is
//!   enabled at the start, named `<nnn>-<file name>` in load order (so a replay that enables
//!   them as new packs, sorted by name, loads them in the same order). A reload that changes
//!   the loaded packs (`/reload`, `/datapack enable|disable`) ends the session; the next one
//!   starts at once with a copy of the new packs, so every session replays on exactly the
//!   packs it ran with;
//! - `meta.json`: `format` ([`FORMAT`]; 1: recorded the overworld alone, without
//!   `dimension` fields and entries), `minecraft` (the version the packets are of), `protocol` and
//!   `data_version` (its protocol and data version; absent in recordings made before they were
//!   added, whose replay reads the data version from `level/level.dat`), `hybrid` (the
//!   server's version), `seed`, `day_time`, `game_time`, `weather`, `difficulty`,
//!   `datapacks` (the enabled packs in load order: `id`, and for a pack of the world's folder
//!   `copy`, its name in `level/datapacks/`, and `sha256` of its content, or `error` when it
//!   could not be copied); written
//!   again every minute, on a mark and at the end with `ticks` (so far), `ended`, `marked`,
//!   `marks` (`[{"tick":t,"note":"..."}]`, `/hybrid session mark [<note>]`; the note is
//!   not in the packets), `activity` (counts of what the Java players did, and its `score`, to pick
//!   busy sessions first; idle ticks and Bedrock players add nothing) and
//!   `bedrock_players` (their anonymous ids), `server` (the settings of `server.properties`
//!   and `hybrid.toml` that change the simulation: `profile`, `spawn_protection`,
//!   `allow_flight`, ...) and `settings` (at the start: `view_distance`, `simulation_distance`,
//!   `spawn`, `border`, the game `rules` that are not at their default, `packs`, `features`,
//!   whether the server has `operators`; a checkpoint's `state.json` has its own);
//! - `packets.jsonl`, one entry per line, `tick` counting from 0 at the snapshot:
//!   - `{"tick":0,"join":"p0","pos":[x,y,z],"rot":[yaw,pitch],"game_mode":"survival",
//!     "food":20,"health":20.0,"container_counter":4,"inventory":[[slot,"minecraft:stone",64],...],
//!     "edition":"java","dimension":"minecraft:overworld"}` (Vanilla `Inventory` slots; item components are not
//!     kept; `health`: the player's health then, `container_counter`: the id of its last opened
//!     menu (`containerCounter`), both missing in older recordings; `random_state`: the player random at join; `edition` is `bedrock` for a player of the Bedrock frontend or with a Floodgate
//!     UUID; `op`: an operator, exempt from spawn protection; `dimension`: where it joined);
//!   - `{"tick":4,"dimension":"minecraft:the_nether","player":"p0","cause":"portal",
//!     "pos":[x,y,z],"rot":[yaw,pitch]}`: the player changed dimension or respawned
//!     (`cause`: `portal`, also riding through one, `respawn`, `ender_pearl` or `teleport`). It
//!     follows from the recorded packets and commands; a replay checks the region there;
//!   - `{"tick":8,"player":"p0","damage":[["minecraft:mob_attack",3.0]],"health":17.0}`:
//!     damage types and amounts after absorption, and health at the end of that tick;
//!   - `{"tick":3,"player":"p0","packet":"use_item_on","data":"<hex body>"}`, with
//!     `"target"` for packets that name an entity (`attack`, `interact`, `player_command`,
//!     `pick_item_from_entity`, `spectator_action`): the anonymous id of a recorded player,
//!     `uuid:<hex>` of another entity or `none`; their entity id (or UUID) in `data` is zeroed;
//!   - `{"tick":5,"player":"p0","command":"fill ~ ~ ~ ~2 ~ ~2 stone"}`: a command the player
//!     ran (without the slash), only of the game commands in [`COMMANDS`] (no chat text, no
//!     administration) and only of players with at least the game master level (the replay
//!     runs them as the player's bot at that level, in the replay world), with the names of online players replaced by their anonymous ids
//!     (`none` for players that are not recorded);
//!   - `{"tick":9,"leave":"p0"}` (left the server);
//!   - `{"tick":7,"untracked":"command spawn","kind":"command","player":"p0"}`: something
//!     that may have changed the world or a player outside what the session keeps happened in
//!     or right before that tick, so a replay cannot follow it from there; `kind` says what
//!     ([`Untracked`]): `command`, a command that is not kept ([`untracked_effect`]: plugin
//!     commands and Vanilla commands outside [`COMMANDS`]; kept commands of a player below the
//!     game master level are not, they fail) with its root, or `console <root>` or
//!     `rcon <root>` for commands of the server; `own`, an own `hybrid` subcommand that may change it
//!     (`HybridOp::changes_replay`, counted when it runs, whoever ran it); `plugin`, plugin
//!     calls that may change a world (`[write]` functions, the `[global]` and `[host]`
//!     functions that change something, generators and populators) or events whose handlers
//!     changed whether they are cancelled, a field of their record, the items or the command
//!     text they return (`PluginHost::interventions`). Packets plugin listeners cancel or
//!     replace need no entry: the session records serverbound packets as the server got them.
//!     A replay compares nothing from such an entry to the next checkpoint and counts those
//!     ticks as not comparable;
//! - `checkpoints/<tick>/` (`debug.session-checkpoint-minutes`): every few minutes, and as soon
//!   as possible after a respawn or an `untracked` entry (at most one per [`RESUME_GAP`] ticks), the
//!   state before that tick's packets, from which the replay starts a segment of its own:
//!   `world/` and `dimensions/<namespace>/<path>/` (`region/`, `entities/`, `poi/` in Anvil)
//!   with the full chunks within the view distance of the recorded players in that dimension,
//!   their block entities, entities and POI, and
//!   `state.json` (`tick`, `day_time`, `game_time`, `weather`, `difficulty`, `players`: per
//!   recorded player its anonymous `name`, the fields of its join entry and its `dig`
//!   ([`dig_json`]), and what it cost:
//!   `chunks`, `bytes`, `capture_ms` on the world threads, `write_ms` in the background). The
//!   world threads only take shared references to the chunks; background threads encode
//!   and write them into `checkpoints/<tick>.tmp/`, the last one renames that when done. No
//!   checkpoint is taken while a player travels between worlds. Chunks outside it come from
//!   the session's snapshot in the replay.
//!
//! Bedrock players are recorded like Java players (the frontend's translated packets),
//! but their inputs are not a Java client's: `cargo xtask parity replay` leaves them out
//! ([`bedrock_players`] also finds them in recordings without `edition`).
//!
//! Players get anonymous ids in join order (`p0`, `p1`, ..., a new one per join); names,
//! addresses and UUIDs are not written. Left out: chat and other commands, signs, books, plugin
//! messages, cookies, and what the replay harness plays itself (keep-alives, pongs, chunk
//! batch acknowledgements, teleport confirmations, `player_loaded`). `client_tick_end` stays: two
//! moves in one server tick are valid only with the client's tick end between them.

mod checkpoint;
mod copy;
mod recorder;

use hybrid_data::names;
pub(crate) use recorder::Recorder;
pub(crate) use recorder::players::Cause;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use hybrid_game::player::PlayerData;

/// The format of a recording (`meta.json`'s `format`): 2 records every dimension.
pub const FORMAT: u32 = 2;

/// The folder of `dimension`'s files in a session or checkpoint: `world` for the overworld
/// (as in recordings of format 1), else `dimensions/<namespace>/<path>`.
#[must_use]
pub fn dimension_folder(dimension: &str) -> String {
    if dimension == names::dimension::OVERWORLD {
        return "world".to_owned();
    }
    let (namespace, path) = hybrid_data::registry::split_identifier(dimension);
    format!("dimensions/{namespace}/{path}")
}

/// What a session snapshot records of the world besides its chunks.
pub(crate) struct SessionStart {
    pub(crate) seed: i64,
    pub(crate) day_time: i64,
    pub(crate) game_time: i64,
    pub(crate) weather: &'static str,
    pub(crate) difficulty: &'static str,
    /// What else changes the simulation now ([`settings`]), a JSON object.
    pub(crate) settings: String,
    /// The enabled data packs in load order: id and, for one of the world's folder, its
    /// folder or zip file.
    pub(crate) packs: Vec<(String, Option<PathBuf>)>,
}

/// File put into a session's folder once nothing writes into it any more (the snapshot is
/// converted, the last checkpoint written): it can be uploaded or moved.
pub(crate) const COMPLETE: &str = "complete";

fn mark_complete(dir: &Path) {
    if let Err(e) = hybrid_platform::fs::write(dir.join(COMPLETE), b"") {
        log::warn!("Session {}: {e}", dir.display());
    }
}

/// What the players of a session did: busy sessions can be picked first.
#[derive(Default)]
struct Activity {
    /// Digging and other `player_action`s.
    digging: u64,
    /// `use_item_on`: placing and using blocks.
    block_uses: u64,
    /// `use_item`.
    item_uses: u64,
    /// `attack` and `interact`.
    entities: u64,
    /// Container clicks, held slot, creative slots, recipes, ...
    inventory: u64,
    /// Recorded commands.
    commands: u64,
    /// Ticks in which a player moved (changed position).
    moving_ticks: u64,
}

impl Activity {
    /// One point per action, one per second of movement.
    fn score(&self) -> u64 {
        self.digging
            + self.block_uses
            + self.item_uses
            + self.entities
            + self.inventory
            + self.commands
            + self.moving_ticks / 20
    }

    /// Counts a recorded packet.
    fn count(&mut self, packet: &str) {
        match packet {
            "player_action" => self.digging += 1,
            "use_item_on" => self.block_uses += 1,
            "use_item" => self.item_uses += 1,
            "attack" | "interact" => self.entities += 1,
            "container_click"
            | "container_button_click"
            | "container_slot_state_changed"
            | "set_carried_item"
            | "set_creative_mode_slot"
            | "place_recipe"
            | "pick_item_from_block"
            | "pick_item_from_entity"
            | "select_trade"
            | "rename_item"
            | "set_beacon"
            | "select_bundle_item" => self.inventory += 1,
            _ => {}
        }
    }
}

/// The state of the session recording for `/hybrid session`.
pub(crate) struct RecordingState {
    /// Whether recording is on.
    pub(crate) on: bool,
    /// The running session: its folder name (start time, UTC), ticks and marks.
    pub(crate) session: Option<(String, u64, usize)>,
}

/// Packets the replay leaves out: private text, plugin data, and the client's part of the
/// protocol the harness plays itself.
const LEFT_OUT: &[&str] = &[
    "chat",
    "chat_ack",
    "chat_command",
    "chat_command_signed",
    "chat_session_update",
    "command_suggestion",
    "custom_payload",
    "custom_click_action",
    "cookie_response",
    "sign_update",
    "edit_book",
    "teleport_to_entity",
    "block_entity_tag_query",
    "entity_tag_query",
    "keep_alive",
    "pong",
    "ping_request",
    "chunk_batch_received",
    "accept_teleportation",
    "player_loaded",
    "configuration_acknowledged",
    "resource_pack",
    "seen_advancements",
    "unhandled",
];

/// Command roots a session keeps: game commands without chat text that name no offline
/// player. `execute` is kept when everything it runs is one of them.
/// Marks one session keeps.
const MAX_MARKS: usize = 100;
/// The fewest ticks between two checkpoints written after untracked changes.
const RESUME_GAP: u64 = 20;
/// Characters of a mark's note.
const MAX_MARK_NOTE: usize = 256;

/// What an `untracked` entry of a session is (its `kind`): a replay counts the ticks it cannot
/// compare by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Untracked {
    /// A command outside the recording: of the server, a plugin's, or a Vanilla command a
    /// session does not keep (`command`).
    Command,
    /// An own `hybrid` subcommand that changes the world, a player or the settings (`own`).
    Own,
    /// A plugin's change of a world, a player or an event (`plugin`).
    Plugin,
}

impl Untracked {
    /// Every kind.
    pub const ALL: [Untracked; 3] = [Untracked::Command, Untracked::Own, Untracked::Plugin];

    /// Its name in the recording.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Untracked::Command => "command",
            Untracked::Own => "own",
            Untracked::Plugin => "plugin",
        }
    }

    /// The kind of a recording's `untracked` entry; one without `kind` (older recordings) is
    /// guessed from its text.
    #[must_use]
    pub fn of_entry(kind: Option<&str>, what: &str) -> Untracked {
        if let Some(k) = Untracked::ALL.into_iter().find(|k| Some(k.name()) == kind) {
            return k;
        }
        if what == "plugin" {
            Untracked::Plugin
        } else if what.split_whitespace().nth(1).is_some_and(|r| {
            let r = r.rsplit(':').next().unwrap_or(r);
            r == "hybrid" || r == "soul"
        }) {
            Untracked::Own
        } else {
            Untracked::Command
        }
    }
}

/// What `/hybrid session mark` did.
pub(crate) enum Mark {
    /// Marked at this tick.
    Marked(u64),
    /// No session is being recorded.
    NoSession,
    /// Too many marks, or one less than a second ago.
    Limited,
}

/// Whether a session keeps `command`: its root and everything `execute` runs are in
/// [`COMMANDS`].
pub(crate) fn kept_command(command: &str) -> bool {
    let command = command.trim().trim_start_matches('/');
    let words: Vec<&str> = command.split_whitespace().collect();
    let kept = |root: Option<&&str>| root.is_some_and(|r| COMMANDS.contains(r));
    kept(words.first())
        && words
            .iter()
            .enumerate()
            .all(|(i, word)| *word != "run" || words[0] != "execute" || kept(words.get(i + 1)))
}

/// Whether `command` (of a player, the console or RCON) may change the world or a player in a
/// way the replay compares: every command except those of [`WITHOUT_EFFECT`] (messages, lists,
/// measurements, administration whose effects are recorded as leaves) and `hybrid`, whose
/// subcommands are marked when they run (`HybridOp::changes_replay`).
pub(crate) fn untracked_effect(command: &str) -> bool {
    let mut words = command
        .trim()
        .trim_start_matches('/')
        .split_whitespace()
        .map(str::to_ascii_lowercase);
    let Some(root) = words.next() else {
        return false;
    };
    let root = root.rsplit(':').next().unwrap_or(&root);
    !WITHOUT_EFFECT.contains(&root) && !matches!(root, "hybrid" | "soul")
}

/// Commands that change nothing a replay compares: chat, lists, saving, administration whose
/// effect is a leave (`kick`, `ban`), measurements and the plugin layer's information.
const WITHOUT_EFFECT: &[&str] = &[
    "?",
    "about",
    "ban",
    "ban-ip",
    "banlist",
    "debug",
    "deop",
    "help",
    "icanhasbukkit",
    "jfr",
    "kick",
    "list",
    "locate",
    "me",
    "msg",
    "mspt",
    "op",
    "pardon",
    "pardon-ip",
    "perf",
    "pl",
    "plugins",
    "save-all",
    "save-off",
    "save-on",
    "say",
    "seed",
    "stop",
    "teammsg",
    "tell",
    "tellraw",
    "title",
    "tm",
    "tps",
    "ver",
    "version",
    "w",
    "whitelist",
];

const COMMANDS: &[&str] = &[
    "advancement",
    "attribute",
    "clear",
    "clone",
    "damage",
    "difficulty",
    "effect",
    "enchant",
    "execute",
    "experience",
    "fill",
    "fillbiome",
    "gamemode",
    "gamerule",
    "give",
    "item",
    "kill",
    "loot",
    "particle",
    "place",
    "playsound",
    "recipe",
    "ride",
    "rotate",
    "setblock",
    "setworldspawn",
    "spawnpoint",
    "spreadplayers",
    "stopsound",
    "summon",
    "teleport",
    "time",
    "tp",
    "weather",
    "worldborder",
    "xp",
];

/// Packets whose body starts with the VarInt id of an entity.
const ENTITY_TARGET: &[&str] = &[
    "attack",
    "interact",
    "player_command",
    "pick_item_from_entity",
];

/// Whether a player keeps a session running (test bots do not).
fn counts(player: &PlayerData) -> bool {
    !player.connection.chunks.is_memory_connection()
}

/// Whether a player plays Bedrock Edition: a remote virtual connection of the Bedrock
/// frontend, or a Floodgate-style UUID (`00000000-0000-0000-<XUID>`, Bedrock players behind
/// a proxy).
fn is_bedrock(uuid: u128, player: &PlayerData) -> bool {
    player.connection.is_bedrock() || (uuid >> 64 == 0 && uuid != 0)
}

/// Moves a player sends before its move packets tell its edition ([`bedrock_players`]).
const EDITION_MOVES: u32 = 200;

/// The anonymous ids of the Bedrock players of a session's `packets.jsonl` text: those
/// whose join says `"edition":"bedrock"`, and those whose moves show the Bedrock frontend (a
/// recording without `edition`, or a Bedrock player the server could not tell): at least
/// [`EDITION_MOVES`] `move_player_pos_rot` and no `move_player_pos` or
/// `move_player_status_only` (the frontend sends `move_player_pos_rot` every tick, or
/// `move_player_rot` while riding), where a Java client sends `move_player_pos` while it walks
/// without turning and at least every second while it stands.
pub fn bedrock_players(packets: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // Per player: `move_player_pos_rot`s, whether a Java client's move came.
    let mut moves: Vec<(String, u32, bool)> = Vec::new();
    for line in packets.lines() {
        let join = line.contains("\"join\"");
        if !join && !line.contains("\"packet\":\"move_player_") {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if join {
            if let Some(name) = entry["join"].as_str()
                && entry["edition"].as_str() == Some("bedrock")
                && !out.iter().any(|n| n == name)
            {
                out.push(name.to_owned());
            }
            continue;
        }
        let (Some(player), Some(packet)) = (entry["player"].as_str(), entry["packet"].as_str())
        else {
            continue;
        };
        let i = if let Some(i) = moves.iter().position(|m| m.0 == player) {
            i
        } else {
            moves.push((player.to_owned(), 0, false));
            moves.len() - 1
        };
        match packet {
            "move_player_pos_rot" => moves[i].1 += 1,
            "move_player_pos" | "move_player_status_only" => moves[i].2 = true,
            _ => {}
        }
    }
    for (name, rotated, other) in moves {
        if !other && rotated >= EDITION_MOVES && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// The state of a player as a join entry and a checkpoint keep it: `"pos"`, `"rot"`,
/// `"game_mode"`, `"food"`, `"health"`, `"container_counter"`, `"inventory"`, `"edition"` (`java` or `bedrock`) and
/// `"dimension"`.
fn player_fields(
    pos: hybrid_base::Vec3,
    rot: hybrid_world::entity::Rotation,
    player: &PlayerData,
    bedrock: bool,
    dimension: &str,
) -> String {
    let mut inventory = String::new();
    for slot in 0..=hybrid_game::inventory::OFFHAND {
        let stack = player.inventory.get(slot);
        if !stack.is_empty() {
            let item = hybrid_data::item::ItemId(stack.item).name();
            let _ = write!(
                inventory,
                "{}[{slot},\"{item}\",{}]",
                if inventory.is_empty() { "" } else { "," },
                stack.count
            );
        }
    }
    format!(
        "\"random_state\":{},\"pos\":[{},{},{}],\"rot\":[{},{}],\"game_mode\":\"{}\",\"food\":{},\
         \"health\":{},\"container_counter\":{},\"inventory\":[{inventory}],\"edition\":\"{}\",\"dimension\":\"{dimension}\"",
        player.survival.random.state(),
        json_f64(pos.x),
        json_f64(pos.y),
        json_f64(pos.z),
        json_f64(f64::from(rot.y_rot)),
        json_f64(f64::from(rot.x_rot)),
        player.game_mode.name(),
        player.survival.food.food_level,
        json_f64(f64::from(player.survival.health)),
        player.inventory.container_counter,
        if bedrock { "bedrock" } else { "java" },
    )
}

/// A checkpointed player's `"dig"`: the target of its last start (`"pos"`, `"face"`), the ticks
/// since that start (`"elapsed"`), whether it still digs (`"active"`), the crack stage last sent
/// (`"crack"`) and a delayed destroy (`"delayed"`: `"pos"`, `"elapsed"`), or `null`.
fn dig_json(dig: Option<hybrid_game::player::DigState>) -> String {
    let Some(d) = dig else {
        return "null".to_owned();
    };
    let pos = |p: hybrid_base::BlockPos| format!("[{},{},{}]", p.x, p.y, p.z);
    let delayed = d.delayed.map_or_else(
        || "null".to_owned(),
        |(p, elapsed)| format!("{{\"pos\":{},\"elapsed\":{elapsed}}}", pos(p)),
    );
    format!(
        "{{\"pos\":{},\"face\":{},\"elapsed\":{},\"active\":{},\"crack\":{},\"delayed\":{delayed}}}",
        pos(d.pos),
        d.face,
        d.elapsed,
        d.active,
        d.crack
    )
}

/// The settings of `server.properties` and `hybrid.toml` that change the simulation, as
/// `meta.json` keeps them in `server`: the profile (a replay compares Hybrid's `vanilla`
/// profile with Vanilla on the same inputs; the others deviate by design) and the properties
/// Vanilla also has.
fn server_settings(config: &hybrid_config::Config) -> String {
    let p = &config.properties;
    serde_json::json!({
        "profile": config.profile.name(),
        "spawn_protection": p.spawn_protection,
        "op_permission_level": p.op_permission_level,
        "allow_flight": p.allow_flight,
        "force_gamemode": p.force_gamemode,
        "hardcore": p.hardcore,
        "max_chained_neighbor_updates": p.max_chained_neighbor_updates,
        "entity_broadcast_range_percentage": p.entity_broadcast_range_percentage,
        "max_world_size": p.max_world_size,
        "player_idle_timeout": p.player_idle_timeout,
        "rate_limit": p.rate_limit,
    })
    .to_string()
}

/// The root of a command line in lower case, without a namespace (at most 32 characters).
fn root(command: &str) -> String {
    let word = command
        .trim()
        .trim_start_matches('/')
        .split_whitespace()
        .next()
        .unwrap_or("");
    word.rsplit(':')
        .next()
        .unwrap_or(word)
        .chars()
        .filter(|c| c.is_ascii_graphic() && *c != '"' && *c != '\\')
        .take(32)
        .collect::<String>()
        .to_ascii_lowercase()
}

fn uuid_reference(uuid: u128) -> String {
    format!("uuid:{uuid:032x}")
}

/// A float as JSON (non-finite values as 0).
fn json_f64(v: f64) -> String {
    if v.is_finite() {
        format!("{v:?}")
    } else {
        "0.0".to_owned()
    }
}

/// `YYYY-MM-DD_HH-MM-SS` in UTC.
pub(crate) fn utc_name(time: hybrid_platform::time::SystemTime) -> String {
    let secs = time
        .duration_since(hybrid_platform::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rest = secs % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}_{:02}-{:02}-{:02}",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}
