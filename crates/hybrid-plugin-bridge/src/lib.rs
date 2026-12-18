//! The plugin host wired into the server (architecture 6): the services plugins call, world
//! access for calls on a world's owner, the game hooks, and the block state text form plugins
//! use instead of numeric ids.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use hybrid_base::BlockPos;
use hybrid_config::{Config, RuleSet};
use hybrid_data::block::{BlockId, BlockState};
use hybrid_game::entities::Entities;
use hybrid_game::hooks::{GameHooks, HookWorld, LentLevel, LentMenu, LentPlay, LentWrites};
use hybrid_game::level::Level;
use hybrid_plugin_host::{InteractTarget, Location, NewText, PluginHost, Settings, Text};
use hybrid_protocol::text::Component;

use hybrid_server_state::level::SpawnReader;
use hybrid_server_state::parts::WorldState;
use hybrid_server_state::player_list::Uuid;
use hybrid_server_state::{WorldId, access, dimensions, player_list};

pub use frame::{GlobalTask, MobPorts, PluginFrame, PluginParts, PluginPorts, PluginTask};

mod advancements;
mod ai;
mod bedrock;
mod bedrock_forms;
mod biomes_light;
mod block_acts;
mod block_data;
mod block_props;
pub mod block_spawn;
mod blocks;
mod body_props;
mod bossbars;
mod builtin_entries;
mod chunk_batch;
pub mod chunk_generator;
mod chunk_requests;
mod chunk_state;
pub mod chunks;
mod client;
mod client_events;
pub mod client_views;
mod combat_props;
pub mod command_tree;
mod commands;
mod data;
mod dialogs;
mod entities;
mod entity_actions;
mod entity_gap_acts;
mod entity_gaps;
mod entity_objects;
mod entity_ops;
mod entity_props;
mod frame;
pub mod game_codes;
mod goals;
mod holders;
mod host;
mod hosting;
mod hurt_props;
mod inventories;
mod items;
mod loot;
mod maps;
mod menu_extras;
mod menu_targets;
mod mob_more_props;
mod mob_props;
mod mob_state_props;
mod network;
mod npcs;
mod object_state_props;
mod openbukkit;
mod owners;
mod packet_bridge;
mod paper_props;
pub mod permission_grants;
mod physics;
pub mod player_data;
mod player_events;
mod player_profile;
mod player_props;
mod player_views;
mod players;
pub mod plugin_run;
mod populators;
mod pre_server;
mod prepared;
mod projectile_acts;
mod raids;
mod recipes;
pub mod region_readers;
mod scheduler;
mod scoreboard;
mod server;
pub mod server_ping;
mod slot_moves;
pub mod structure_hook;
mod structures;
#[cfg(test)]
mod test_level;
mod trim;
mod world_broadcast;
mod world_effects;
mod world_extras;
mod world_props;
mod world_queries;
mod worlds;

pub use bedrock_forms::BedrockForms;
pub use chunk_requests::tick_chunk_runtime;
pub use chunk_state::PluginTickets;
pub use client_events::{connection_close, server_command, spawn_location, unknown_command};
pub use data::registry_changes;
pub use hosting::VanillaJar;
pub use items::Stacks;
pub use openbukkit::LAYER_ID as OPENBUKKIT_ID;
pub use openbukkit::jars_allowed as bukkit_jars_allowed;
pub use openbukkit::java_binary;
pub use player_events::{
    game_mode_change, is_empty as text_is_empty, login, new_component, player_kick, player_message,
    plugin_game_mode, virtual_host,
};
pub use populators::with_populators;
pub use trim::{StoredRun, TrimPorts};

/// Loads the plugins of `dir/plugins` with the `plugins.*` settings, with the packet tap the
/// network layer asks about every packet. `vanilla_jar` is where plugins get Mojang's server
/// jar from. `prepared` runs when the Open Bukkit Layer and its Java runtime
/// are installed, before the plugins load; its result is returned with them.
pub fn load<T>(
    dir: &std::path::Path,
    config: &Config,
    vanilla_jar: hosting::VanillaJar<'_>,
    prepared: impl FnOnce() -> T,
) -> (PluginHost, Arc<hybrid_protocol::tap::PacketTap>, T) {
    let rules = &config.server.plugins;
    let mut skip = Vec::new();
    if rules.enabled {
        if openbukkit::jars_allowed(&dir.join("plugins"), &config.server.openbukkit) {
            openbukkit::prepare(&dir.join("plugins"), &config.server.openbukkit);
        } else {
            skip.push(openbukkit::LAYER_ID.to_owned());
        }
        // Never two Bukkit layers in one server: the one from before the rename goes.
        if openbukkit::retire_former(&dir.join("plugins")) {
            skip.push(openbukkit::FORMER_LAYER_ID.to_owned());
        }
    }
    let prepared = prepared();
    let tap = Arc::new(hybrid_protocol::tap::PacketTap::new());
    let pre: Arc<dyn hybrid_plugin_host::ServerHost> = Arc::new(pre_server::PreServer::new(config));
    let host = PluginHost::load_with_pre_server(
        &dir.join("plugins"),
        Settings {
            enabled: rules.enabled,
            skip_crashed: rules.skip_crashed,
            development: rules.development,
            pins: rules.pins.clone(),
            skip,
            data_version: hybrid_data::version::DATA_VERSION,
            server_jar: hosting::server_jar(dir, vanilla_jar),
            packet_protocol: Some(hybrid_plugin_host::Protocol(Arc::new(
                packet_bridge::TapProtocol(Arc::clone(&tap)),
            ))),
            data_registries: hybrid_data::dynamic_registries::WORLD
                .iter()
                .chain(hybrid_data::dynamic_registries::DIMENSION.iter())
                .map(|r| (*r).to_owned())
                .collect(),
            game: hybrid_plugin_host::Game {
                minecraft: hybrid_data::version::VERSION_ID.to_owned(),
                protocol: hybrid_data::version::PROTOCOL_VERSION,
                brand: "Hybrid".to_owned(),
                version: env!("CARGO_PKG_VERSION").to_owned(),
            },
            fired_events: None,
        },
        Some(pre),
    );
    maybe_load_builtin_voice(&host, &dir.join("plugins"), config);
    tap.install(Arc::new(packet_bridge::Bridge(host.downgrade())));
    (host, tap, prepared)
}

/// Loads the built-in Rust proximity voice chat when `voice-chat=true` in `server.properties`,
/// automatically yielding if an external Java voice plugin (Simple Voice Chat / Plasmo Voice)
/// is installed in `plugins/`.
#[cfg(not(target_arch = "wasm32"))]
fn maybe_load_builtin_voice(host: &PluginHost, plugins_dir: &std::path::Path, config: &Config) {
    if !config.properties.voice_chat || !config.server.plugins.enabled {
        return;
    }
    if let Some(conflict) = external_voice_plugin(plugins_dir) {
        log::info!(
            "Built-in voice chat (voice-chat=true) yielded to external voice plugin {conflict}"
        );
        return;
    }
    let manifest = hybrid_plugin_host::Manifest {
        id: "hybrid-voice".to_owned(),
        name: "Hybrid Voice".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        api: (1, 0),
        library: "hybrid_voice".to_owned(),
        depends: Vec::new(),
        soft_depends: Vec::new(),
        threading: hybrid_plugin_host::Threading::Concurrent,
        uses: vec!["network".to_owned()],
        provides: Vec::new(),
        description: "Built-in proximity voice chat (Simple Voice Chat 2.6 protocol).".to_owned(),
        authors: vec!["Hybrid Contributors".to_owned()],
        website: String::new(),
        sleep_safe: true,
    };
    if let Err(e) = host.load_builtin(manifest, hybrid_voice::hybrid_plugin_abi) {
        log::error!("Could not load built-in voice chat: {e}");
    }
}

#[cfg(target_arch = "wasm32")]
fn maybe_load_builtin_voice(_host: &PluginHost, _plugins_dir: &std::path::Path, _config: &Config) {}

/// Returns the filename of a conflicting Java voice chat plugin jar in `plugins_dir`, if any.
#[cfg(not(target_arch = "wasm32"))]
fn external_voice_plugin(plugins_dir: &std::path::Path) -> Option<String> {
    let entries = hybrid_platform::fs::read_dir(plugins_dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".jar") {
            continue;
        }
        if lower.contains("voicechat") || lower.contains("plasmo") {
            return Some(name);
        }
    }
    None
}

/// Paper's `PlayerAdvancementCriterionGrantEvent` for a player's advancements: asks the
/// plugins (`PLAYER_ADVANCEMENT_CRITERION`) before a criterion is granted, when one listens.
pub fn grant_gate(plugin: &PluginParts, player: u128) -> hybrid_game::advancements::GrantGate {
    let host = plugin.plugins.clone();
    hybrid_game::advancements::GrantGate(Arc::new(move |advancement: &str, criterion: &str| {
        let kind = hybrid_abi::events::event::PLAYER_ADVANCEMENT_CRITERION;
        if !host.wants(kind) {
            return true;
        }
        let mut event = hybrid_plugin_host::GameEvent {
            kind,
            entity: player,
            entity_type: "minecraft:player",
            key: advancement,
            text: criterion,
            ..hybrid_plugin_host::GameEvent::default()
        };
        host.game_event(None, &mut event);
        !event.cancelled
    }))
}

/// A block state as text: `minecraft:oak_log[axis=y]`.
pub fn state_text(state: BlockState) -> String {
    let mut text = state.block().name().to_owned();
    let mut properties = state.properties().peekable();
    if properties.peek().is_some() {
        text.push('[');
        for (i, (name, value)) in properties.enumerate() {
            if i > 0 {
                text.push(',');
            }
            text.push_str(name);
            text.push('=');
            text.push_str(value);
        }
        text.push(']');
    }
    text
}

/// Parses a block state text (`stone`, `minecraft:oak_log[axis=x]`); unspecified properties
/// keep their defaults.
pub fn parse_state(text: &str) -> Option<BlockState> {
    let text = text.trim();
    let (name, properties) = match text.split_once('[') {
        Some((name, rest)) => (name, Some(rest.strip_suffix(']')?)),
        None => (text, None),
    };
    let block = BlockId::by_name(name)?;
    let mut state = block.default_state();
    for pair in properties
        .into_iter()
        .flat_map(|p| p.split(','))
        .filter(|p| !p.trim().is_empty())
    {
        let (key, value) = pair.split_once('=')?;
        state = state.with_by_name(key.trim(), value.trim())?;
    }
    Some(state)
}

// --- Fields of records a plugin passes ---------------------------------------------------------
//
// A record a plugin passes to a call (an `In<T>` parameter, the elements of an `Items<T>`) holds
// its strings, texts and arrays as pointers the ABI keeps valid for that call. These read such a
// field, borrowed no longer than the record: pass only fields of a record of the current call.

/// A string field of a record of the current call; refused unless UTF-8.
pub fn field_str<R: ?Sized>(
    _record: &R,
    s: hybrid_abi::Str,
) -> hybrid_plugin_host::api::Result<&str> {
    // SAFETY: a field of a record the plugin passed to this call, valid for the call (above).
    unsafe { hybrid_plugin_host::api::record_str(s) }
}

/// A text field of a record of the current call.
pub fn field_text<R: ?Sized>(
    _record: &R,
    t: hybrid_abi::Text,
) -> hybrid_plugin_host::api::Result<Text<'_>> {
    // SAFETY: as `field_str`.
    unsafe { hybrid_plugin_host::api::record_text(t) }
}

/// An array field of a record of the current call.
pub fn field_items<R: ?Sized, T>(_record: &R, items: hybrid_abi::Items<T>) -> &[T] {
    // SAFETY: as `field_str`.
    unsafe { items.as_slice() }
}

/// A bytes field of a record of the current call.
pub fn field_bytes<R: ?Sized>(_record: &R, bytes: hybrid_abi::Bytes) -> &[u8] {
    // SAFETY: as `field_str`.
    unsafe { bytes.as_slice() }
}

pub fn component(text: Text<'_>) -> Component {
    match text {
        Text::Plain(s) => Component::text(s),
        Text::Json(s) => match serde_json::from_str::<serde_json::Value>(s) {
            Ok(v) => Component::from_json(&v),
            Err(_) => Component::text(s),
        },
    }
}

/// Runs a plugin background job on the server's threads.
pub type SpawnBackground = Arc<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

/// The server-wide services plugins call from any thread.
pub struct Services {
    /// The server.
    pub frame: Weak<dyn PluginFrame>,
    /// Runs plugin background jobs (after urgent world work).
    spawn_background: SpawnBackground,
    /// `hybrid.toml` rules as TOML text, by key (server rules and the overworld's).
    pub rules: HashMap<String, String>,
    /// The server folder (extra worlds are folders of it).
    pub dir: std::path::PathBuf,
    /// `level-name`.
    pub level_name: String,
    /// The player data files (`player_data_load`, `player_data_save`).
    pub player_store: hybrid_storage::player_data::PlayerDataStore,
    /// Batch block calls of plugin threads, per world (`chunk_read`, `chunk_write`).
    batches: chunk_batch::Queues,
    /// The item stacks plugins hold ([`PluginParts::item_stacks`]).
    stacks: Arc<Stacks>,
}

/// Collects server and world rules as TOML text for `hybrid.data.server_rule`.
pub(super) fn collect_rules(config: &Config, overworld: &str) -> HashMap<String, String> {
    let mut rules = HashMap::new();
    let server = &config.server;
    for info in hybrid_config::ServerRules::RULES {
        if let Some(v) = server.get(info.key) {
            rules.insert(info.key.to_owned(), v.to_string());
        }
    }
    let world = config.world_rules(overworld);
    for info in hybrid_config::WorldRules::RULES {
        if let Some(v) = world.get(info.key) {
            rules.insert(info.key.to_owned(), v.to_string());
        }
    }
    rules
}

impl Services {
    /// The services of `frame`, with the server's rules (`overworld`: the dimension whose
    /// world rules plugins read).
    pub fn new(
        frame: &Arc<dyn PluginFrame>,
        spawn_background: SpawnBackground,
        config: &Config,
        overworld: &str,
        dir: &std::path::Path,
        player_store: &hybrid_storage::player_data::PlayerDataStore,
    ) -> Services {
        let rules = collect_rules(config, overworld);
        Services {
            frame: Arc::downgrade(frame),
            spawn_background,
            rules,
            dir: dir.to_owned(),
            level_name: config.properties.level_name.clone(),
            player_store: player_store.clone(),
            batches: chunk_batch::Queues::default(),
            stacks: Arc::clone(&frame.plugin().item_stacks),
        }
    }
}

impl Services {
    /// The connection of an online player.
    fn connection(&self, player: u128) -> Option<crate::player_list::Receiver> {
        self.frame
            .upgrade()?
            .parts()
            .roster
            .players
            .connection(Uuid(player))
    }
}

/// The reads the plugin world functions need: a world's entities and level (blocks), and its
/// index. [`PluginWorld`] lends its world; [`LevelView`] what a hook site can lend.
pub trait ReadWorld {
    /// The player whose own packet suspended its handler.
    fn lent_play(&self, _player: u128) -> Option<&dyn LentPlay> {
        None
    }

    /// The world's index.
    fn world_id(&self) -> u32;
    /// Its entities; `WRONG_OWNER` when they are not readable here.
    fn entities(&self) -> Result<&Entities, i32>;
    /// Its level; `WRONG_OWNER` when it is not readable here.
    fn level(&self) -> Result<&Level, i32>;
    /// The attributes of `player` when the hook site lends them (the acting player, whose data
    /// is out of the level while its packets are handled).
    fn lent_attributes(&self, _player: u128) -> Option<hybrid_game::hooks::LentAttributes<'_>> {
        None
    }
    /// The global state when this world reaches it (not during a hook of its level).
    fn global(&self) -> Option<&dyn PluginFrame> {
        None
    }
}

/// The writes of plugins to a world's level (blocks, block entities, block containers): one
/// implementation for [`PluginWorld`] (tasks, always) and [`LevelView`] (only while a hook site
/// lends its level writable, else `WRONG_OWNER`). Every write counts on
/// [`Level::plugin_writes`], so the lending site knows the world changed under its action.
pub trait LevelWrite: ReadWorld + blocks::HeldStacks {
    /// A synchronous break with exclusive access to both participants.
    fn break_as_player(&mut self, player: u128, pos: BlockPos) -> Result<bool, i32>;
    /// The level to change, counting a plugin write; `WRONG_OWNER` when it is not lent here.
    fn level_mut(&mut self) -> Result<&mut Level, i32>;
}

impl LevelWrite for PluginWorld<'_> {
    fn break_as_player(&mut self, player: u128, pos: BlockPos) -> Result<bool, i32> {
        Ok(self.0.break_as_player(player, pos))
    }

    fn level_mut(&mut self) -> Result<&mut Level, i32> {
        let level = self.0.level_mut();
        level.note_plugin_write();
        Ok(level)
    }
}

impl LevelWrite for LevelView<'_> {
    fn break_as_player(&mut self, player: u128, pos: BlockPos) -> Result<bool, i32> {
        let play = self
            .play
            .as_deref_mut()
            .filter(|p| p.world().player.is_some_and(|(id, _)| id == player))
            .ok_or(hybrid_abi::status::WRONG_OWNER)?;
        Ok(play.break_block(pos))
    }

    fn level_mut(&mut self) -> Result<&mut Level, i32> {
        if self.level_mut.is_some() && self.writes != LentWrites::World {
            return Err(hybrid_abi::status::WRONG_OWNER);
        }
        let level = self.plugin_data_level()?;
        level.note_plugin_write();
        Ok(level)
    }
}

/// The plugin data of loaded chunks ([`worlds::WorldsWrite::set_plugin_data`]), which the
/// game never reads: one implementation for [`PluginWorld`] (tasks, always) and
/// [`LevelView`] (whenever a hook site lends its level, at any [`LentWrites`]). Not counted
/// on [`Level::plugin_writes`]: no running action depends on it.
pub trait ChunkDataWrite: ReadWorld {
    /// The level whose chunk plugin data to change; `WRONG_OWNER` when it is not lent here.
    fn plugin_data_level(&mut self) -> Result<&mut Level, i32>;
}

impl ChunkDataWrite for PluginWorld<'_> {
    fn plugin_data_level(&mut self) -> Result<&mut Level, i32> {
        Ok(self.0.level_mut())
    }
}

impl ChunkDataWrite for LevelView<'_> {
    fn plugin_data_level(&mut self) -> Result<&mut Level, i32> {
        if let Some(play) = self.play.as_deref_mut() {
            return play.level_mut().ok_or(hybrid_abi::status::WRONG_OWNER);
        }
        if let Some(hybrid_game::hooks::DamageWorld::Level(level)) = &mut self.damage {
            return Ok(level);
        }
        match (&mut self.level_mut, &mut self.lent) {
            (Some(level), _) => Ok(&mut **level),
            (None, Some((_, lent))) => lent.level_mut().ok_or(hybrid_abi::status::WRONG_OWNER),
            (None, None) => Err(hybrid_abi::status::WRONG_OWNER),
        }
    }
}

impl Services {
    /// The server's current game data; `WRONG_PHASE` while the server is not running.
    pub(crate) fn game_data(
        &self,
    ) -> hybrid_plugin_host::api::Result<Arc<hybrid_gamedata::GameData>> {
        self.frame
            .upgrade()
            .map(|f| f.parts().world.game())
            .ok_or_else(|| {
                hybrid_plugin_host::api::Error::new(
                    hybrid_abi::status::WRONG_PHASE,
                    "no game data",
                )
            })
    }
}

/// The game data of the level `w` reads: a clone of the level's, so `w` stays free for
/// writes while it is in use.
pub(crate) fn game_data_of<W: ReadWorld + ?Sized>(
    w: &W,
) -> Option<Arc<hybrid_gamedata::GameData>> {
    w.level().ok().and_then(|l| l.game_data_arc().cloned())
}

/// The seeds of new entities of `w`'s level (fresh unique ones without a level).
pub(crate) fn seeds_of<W: ReadWorld + ?Sized>(w: &W) -> hybrid_game::seeds::Seeds {
    w.level().map(|l| l.seeds.clone()).unwrap_or_default()
}

impl ReadWorld for PluginWorld<'_> {
    fn world_id(&self) -> u32 {
        u32::from(self.0.id().0)
    }

    fn entities(&self) -> Result<&Entities, i32> {
        Ok(self.0.entities())
    }

    fn level(&self) -> Result<&Level, i32> {
        Ok(self.0.level())
    }

    fn global(&self) -> Option<&dyn PluginFrame> {
        Some(self.1)
    }
}

/// A world as plugins see it during a hook of its level (an event fired inside the tick):
/// only what the hook site lends ([`HookWorld`]). Writes are `WRONG_OWNER` (plugins write
/// through their tasks) except where the site lends its level writable ([`LentLevel`],
/// [`LentMenu::level_mut`]): block, block entity and block container writes then apply at once
/// ([`LevelWrite`], [`LentWrites::World`] only), and chunk plugin data writes at any
/// [`LentWrites`] ([`ChunkDataWrite`]). Only the server's weather flags, which no world owns, are set at once
/// always (as the global `set_weather`). A spawn or quit event also lends the subject's plugin data.
pub struct LevelView<'a> {
    world: HookWorld<'a>,
    id: u32,
    generation: u32,
    /// The item stacks plugins hold.
    stacks: &'a Stacks,
    /// The live entities lent separately or with the whole level.
    damage: Option<hybrid_game::hooks::DamageWorld<'a>>,
    peers: Option<&'a mut Level>,
    /// The entity's plugin data lent exclusively for its spawn or quit event.
    entity_data: Option<(u128, &'a mut hybrid_nbt::Compound)>,
    /// The death event permits removal without lending other damage-event writes.
    death_entities: Option<&'a mut Entities>,
    /// The mob whose plugin goal runs, lent to the goal's call: its world reads through it,
    /// and the AI functions on the mob itself write through it ([`goals::MobTick`]).
    tick: Option<&'a mut (dyn goals::MobTick + 'a)>,
    /// The player whose own click the event is, with its inventory and open menu: plugins
    /// read and change them at once ([`LentMenu`]).
    lent: Option<(u128, &'a mut (dyn LentMenu + 'a))>,
    packet_frame: Option<&'a dyn PluginFrame>,
    picker: Option<u128>,
    play: Option<&'a mut (dyn LentPlay + 'a)>,
    /// The level the hook site lends writable ([`LentLevel`]); [`HookWorld::level`] is then
    /// `None`, so it is the one source of the level.
    level_mut: Option<&'a mut Level>,
    /// What plugins may change through `level_mut`.
    writes: LentWrites,
    spawn: Option<&'a SpawnReader>,
    /// The server's weather, when the hook site has it.
    weather: Option<&'a std::sync::Mutex<hybrid_game::survival::WeatherData>>,
}

impl<'a> LevelView<'a> {
    pub fn new(world: HookWorld<'a>, id: u32, generation: u32, stacks: &'a Stacks) -> Self {
        LevelView {
            world,
            id,
            generation,
            stacks,
            damage: None,
            peers: None,
            entity_data: None,
            death_entities: None,
            tick: None,
            lent: None,
            picker: None,
            play: None,
            packet_frame: None,
            level_mut: None,
            writes: LentWrites::World,
            spawn: None,
            weather: None,
        }
    }

    fn acting_player(
        &mut self,
        uuid: u128,
    ) -> hybrid_plugin_host::api::Result<&mut (dyn LentPlay + 'a)> {
        self.play
            .as_deref_mut()
            .filter(|p| p.world().player.is_some_and(|(id, _)| id == uuid))
            .ok_or_else(hybrid_plugin_host::api::Error::wrong_owner)
    }

    fn packet_level(
        &mut self,
    ) -> hybrid_plugin_host::api::Result<(&mut Level, WorldId, &dyn PluginFrame)> {
        use hybrid_plugin_host::api::Error;
        let frame = self.packet_frame.ok_or_else(Error::wrong_owner)?;
        let world = WorldId(u16::try_from(self.id).map_err(|_| Error::wrong_owner())?);
        let level = self
            .play
            .as_deref_mut()
            .and_then(|p| p.level_mut())
            .ok_or_else(Error::wrong_owner)?;
        Ok((level, world, frame))
    }

    /// The server's weather, set through this view.
    pub fn weather(&self) -> Option<&'a std::sync::Mutex<hybrid_game::survival::WeatherData>> {
        self.weather
    }

    /// The view of a player's own click, with its inventory and open menu lent.
    #[must_use]
    pub fn with_lent(mut self, player: u128, lent: &'a mut (dyn LentMenu + 'a)) -> Self {
        self.lent = Some((player, lent));
        self
    }

    /// The inventory of `player` when the hook site lends it (the acting player's, whose
    /// inventory is out of the level while its packets are handled).
    pub fn player_inventory(
        &self,
        player: u128,
    ) -> Option<&hybrid_game::inventory::PlayerInventory> {
        match &self.lent {
            Some((uuid, lent)) if *uuid == player => Some(lent.inventory()),
            _ => self
                .play
                .as_ref()
                .map_or(self.world, |p| p.world())
                .player
                .filter(|(uuid, _)| *uuid == player)
                .map(|(_, inventory)| inventory),
        }
    }

    /// The lent open menu of `player` to read, when its own click lends it.
    pub fn lent_ref(&self, player: u128) -> Option<&(dyn LentMenu + 'a)> {
        match &self.lent {
            Some((uuid, lent)) if *uuid == player => Some(&**lent),
            _ => None,
        }
    }

    /// The lent open menu of `player`, when its own click lends it.
    pub fn lent_menu(&mut self, player: u128) -> Option<&mut (dyn LentMenu + 'a)> {
        match &mut self.lent {
            Some((uuid, lent)) if *uuid == player => Some(&mut **lent),
            _ => None,
        }
    }

    /// The level the hook site lends writable, or the one the lent menu holds (an open
    /// container's view of its world).
    fn lent_level(&self) -> Option<&Level> {
        self.level_mut
            .as_deref()
            .or(self.peers.as_deref())
            .or_else(|| self.damage.as_ref()?.read().level)
            .or_else(|| self.play.as_ref()?.world().level)
            .or_else(|| self.lent.as_ref().and_then(|(_, lent)| lent.level()))
    }

    /// The view of a plugin goal's call: the ticking mob's world, read through its tick.
    #[must_use]
    pub fn with_tick(mut self, tick: &'a mut (dyn goals::MobTick + 'a)) -> Self {
        self.tick = Some(tick);
        self
    }

    /// Lends the persistent data taken out of the world for this entity's event.
    #[must_use]
    pub fn with_entity_data(mut self, entity: u128, data: &'a mut hybrid_nbt::Compound) -> Self {
        self.entity_data = Some((entity, data));
        self
    }
}

/// A world lent to a plugin call by its owner, with the server's shared state.
///
/// It reaches the world through `dyn PluginPorts`, like command execution through its
/// `WorldPorts`: the bridge does not know the server's world type, and a generic world would
/// compile every world access once more inside the server. This lending serves plugin tasks,
/// plugin commands and chunk batches, where each call already crosses the C ABI and the host;
/// the one indirect call for the level adds about a nanosecond to that. Events inside the tick
/// lend the level directly ([`LevelView`], [`Hooks`]) and make no dynamic call.
pub struct PluginWorld<'a>(pub &'a mut dyn PluginPorts, pub &'a dyn PluginFrame);

/// An entity of a world by UUID: players by their index, other entities by a scan.
fn any_entity(
    entities: &hybrid_game::entities::Entities,
    uuid: u128,
) -> Option<hybrid_world::entity::EntityId> {
    entities.store.by_uuid(uuid)
}

/// The game hooks of one world, forwarding to the plugins.
pub struct Hooks<'a> {
    packet_frame: Option<&'a dyn PluginFrame>,
    pub host: &'a PluginHost,
    pub world: u32,
    /// The world's generation (plugins' world handles).
    pub generation: u32,
    /// The item stacks plugins hold.
    pub stacks: &'a Stacks,
    spawn: &'a SpawnReader,
    /// The server's weather.
    pub weather: &'a std::sync::Mutex<hybrid_game::survival::WeatherData>,
}

impl<'a> Hooks<'a> {
    /// A read-only view of this world for its plugin events.
    pub fn view<'v>(&'v self, world: HookWorld<'v>) -> LevelView<'v> {
        let mut view = LevelView::new(world, self.world, self.generation, self.stacks);
        view.spawn = Some(self.spawn);
        view.weather = Some(self.weather);
        view
    }

    /// Supply the server frame while the packet handler lends its level.
    #[must_use]
    pub fn with_frame(mut self, frame: &'a dyn PluginFrame) -> Self {
        self.packet_frame = Some(frame);
        self
    }

    /// Lends players without granting access to their menus or block writes.
    pub fn player_view<'v>(&'v self, level: &'v mut Level) -> LevelView<'v> {
        let mut view = self.view(HookWorld::default());
        view.peers = Some(level);
        view
    }

    fn play_view<'v>(&'v self, play: &'v mut dyn LentPlay) -> LevelView<'v> {
        let mut view = self.view(HookWorld::default());
        view.play = Some(play);
        view.packet_frame = self.packet_frame;
        view
    }

    /// A view of this world for an event whose hook site lends its level writable.
    pub fn lent_view<'v>(&'v self, lent: &'v mut LentLevel<'_>) -> LevelView<'v> {
        let world = HookWorld {
            level: None,
            entities: None,
            player: lent.player,
            attributes: lent.attributes,
        };
        let mut view = self.view(world);
        if lent.writes == LentWrites::WorldAndEntities {
            view.damage = Some(hybrid_game::hooks::DamageWorld::Level(lent.level));
        } else {
            view.level_mut = Some(&mut *lent.level);
            view.writes = lent.writes;
        }
        view
    }
}

impl Hooks<'_> {
    /// A player event about a block; `false` when a plugin cancelled it.
    fn player_block(&self, kind: u32, player: u128, pos: BlockPos, state: BlockState) -> bool {
        !self.host.wants(kind)
            || self.host.player_block(
                kind,
                self.world,
                player,
                [pos.x, pos.y, pos.z],
                &state_text(state),
            )
    }
}

/// The game hooks a level keeps ([`hybrid_game::level::Level::set_hooks`]): the hooks of
/// one world, owning a handle of the plugin host.
#[derive(Debug)]
pub struct WorldHooks {
    host: PluginHost,
    world: u32,
    generation: u32,
    stacks: Arc<Stacks>,
    spawn: SpawnReader,
    weather: Arc<std::sync::Mutex<hybrid_game::survival::WeatherData>>,
}

impl WorldHooks {
    /// The hooks of the world `world`.
    pub fn new(plugin: &PluginParts, state: &WorldState, world: WorldId) -> Self {
        WorldHooks {
            host: plugin.plugins.clone(),
            world: u32::from(world.0),
            generation: state.dimensions.generation(world).unwrap_or(0),
            stacks: Arc::clone(&plugin.item_stacks),
            spawn: state.level.spawn_reader().clone(),
            weather: Arc::clone(state.level.weather_cell()),
        }
    }

    fn hooks(&self) -> Hooks<'_> {
        Hooks {
            packet_frame: None,
            host: &self.host,
            world: self.world,
            generation: self.generation,
            stacks: &self.stacks,
            spawn: &self.spawn,
            weather: &self.weather,
        }
    }
}

impl GameHooks for WorldHooks {
    fn wants(&self, kind: hybrid_game::hooks::EventKind) -> bool {
        self.hooks().wants(kind)
    }

    fn event(&self, world: HookWorld<'_>, event: &mut hybrid_game::hooks::Event) {
        GameHooks::event(&self.hooks(), world, event);
    }

    fn event_entities(
        &self,
        level: Option<&Level>,
        entities: &mut Entities,
        event: &mut hybrid_game::hooks::Event,
    ) {
        self.hooks().event_entities(level, entities, event);
    }

    fn event_spawn(
        &self,
        world: HookWorld<'_>,
        event: &mut hybrid_game::hooks::Event,
        data: &mut hybrid_nbt::Compound,
    ) {
        self.hooks().event_spawn(world, event, data);
    }

    fn physics_batch(
        &self,
        world: HookWorld<'_>,
        source: BlockState,
        entries: &mut [hybrid_game::hooks::PhysicsEntry],
    ) -> bool {
        GameHooks::physics_batch(&self.hooks(), world, source, entries)
    }

    fn event_lent(
        &self,
        world: HookWorld<'_>,
        event: &mut hybrid_game::hooks::Event,
        player: u128,
        lent: &mut dyn LentMenu,
    ) {
        GameHooks::event_lent(&self.hooks(), world, event, player, lent);
    }

    fn event_level(&self, lent: &mut LentLevel<'_>, event: &mut hybrid_game::hooks::Event) {
        GameHooks::event_level(&self.hooks(), lent, event);
    }

    fn queue_menu_click(&self, player: u128) -> bool {
        self.stacks
            .containers
            .clicks
            .get()
            .is_some_and(|tx| tx.send((self.world, player)).is_ok())
    }

    fn deferred_writes(&self) -> u64 {
        self.host.same_tick_world_tasks()
    }

    fn entity_damage(
        &self,
        world: hybrid_game::hooks::DamageWorld<'_>,
        entity: u128,
        entity_type: &str,
        damage_type: &str,
        amount: f32,
        protection: f32,
        attacker: Option<u128>,
        direct: Option<u128>,
    ) -> Option<f32> {
        self.hooks().entity_damage(
            world,
            entity,
            entity_type,
            damage_type,
            amount,
            protection,
            attacker,
            direct,
        )
    }

    fn event_play(&self, lent: &mut dyn LentPlay, event: &mut hybrid_game::hooks::Event) {
        self.hooks().event_play(lent, event);
    }

    fn block_place(
        &self,
        play: &mut dyn LentPlay,
        player: u128,
        pos: BlockPos,
        state: BlockState,
        placed: &hybrid_game::hooks::BlockPlaced<'_>,
    ) -> bool {
        self.hooks().block_place(play, player, pos, state, placed)
    }

    fn bed_enter(&self, player: u128, pos: BlockPos, state: BlockState) -> bool {
        self.hooks().bed_enter(player, pos, state)
    }

    fn bed_leave(&self, player: u128, pos: BlockPos, state: BlockState) {
        self.hooks().bed_leave(player, pos, state);
    }

    fn spawn_change(&self, player: u128, pos: BlockPos, state: BlockState) -> bool {
        self.hooks().spawn_change(player, pos, state)
    }

    fn player_death(
        &self,
        world: HookWorld<'_>,
        player: u128,
        damage_type: &str,
        killer: Option<u128>,
        death: &mut hybrid_game::hooks::Death,
    ) {
        self.hooks()
            .player_death(world, player, damage_type, killer, death);
    }

    fn entity_death(
        &self,
        world: HookWorld<'_>,
        entity: u128,
        entity_type: &str,
        damage_type: &str,
        killer: Option<u128>,
    ) {
        self.hooks()
            .entity_death(world, entity, entity_type, damage_type, killer);
    }

    fn player_interact(
        &self,
        world: HookWorld<'_>,
        player: u128,
        action: u32,
        hand: u32,
        item: &hybrid_game::item::ItemStack,
        block: Option<hybrid_game::hooks::InteractBlock>,
    ) -> bool {
        self.hooks()
            .player_interact(world, player, action, hand, item, block)
    }

    fn player_interact_level(
        &self,
        lent: &mut dyn LentPlay,
        player: u128,
        action: u32,
        hand: u32,
        item: &hybrid_game::item::ItemStack,
        block: Option<hybrid_game::hooks::InteractBlock>,
    ) -> bool {
        self.hooks()
            .player_interact_level(lent, player, action, hand, item, block)
    }

    fn structures_locate(
        &self,
        world: HookWorld<'_>,
        locate: &mut hybrid_game::level::StructuresLocate,
    ) {
        self.hooks().structures_locate(world, locate);
    }
}

/// Fires a game event of `world` from outside its tick (commands, global state): handlers get
/// no access to the world. Without a listening plugin one check.
pub fn fire_detached(
    plugin: &PluginParts,
    state: &WorldState,
    world: WorldId,
    event: &mut hybrid_game::hooks::Event,
) {
    if plugin.plugins.wants(game_codes::abi_kind(event.kind)) {
        Hooks::of_world(plugin, state, world).event(event);
    }
}

fn place(world: u32, p: hybrid_game::hooks::Place) -> Location {
    Location {
        world: p.world.unwrap_or(world),
        pos: p.pos,
        yaw: p.yaw,
        pitch: p.pitch,
    }
}

impl Hooks<'_> {
    /// Fires an event of the generic kinds without world access; see
    /// [`Hooks::event_in`].
    pub fn event(&self, event: &mut hybrid_game::hooks::Event) {
        self.event_in(None, event);
    }

    /// Fires an event of the generic kinds; `world` is the event's world when the
    /// caller owns it whole (handlers may then touch it).
    pub fn event_in(
        &self,
        world: Option<&mut dyn hybrid_plugin_host::api::World>,
        event: &mut hybrid_game::hooks::Event,
    ) {
        if !self.host.wants(game_codes::abi_kind(event.kind)) {
            return;
        }
        let mut e = hybrid_plugin_host::GameEvent {
            kind: game_codes::abi_kind(event.kind),
            cancelled: event.cancelled,
            world: self.world,
            entity: event.entity,
            entity_type: &event.entity_type,
            other: event.other,
            other_type: &event.other_type,
            source: event.source,
            player: event.player,
            cause: event.cause,
            key: &event.key,
            key_state: event.key_state.map(|s| u32::from(s.0)),
            pos: [event.pos.x, event.pos.y, event.pos.z],
            state: "",
            block_state: event.state.map(|s| u32::from(s.0)),
            from: place(self.world, event.from),
            to: place(self.world, event.to),
            item: &event.item,
            other_item: &event.other_item,
            text: &event.text,
            amount: event.amount,
            value: event.value,
            extra: event.extra,
            flags: event.flags,
            item_out: None,
            text_out: None,
            entities: &event.entities,
        };
        self.host.game_event(world, &mut e);
        event.cancelled = e.cancelled;
        let back = |l: hybrid_plugin_host::Location| hybrid_game::hooks::Place {
            world: (l.world != self.world).then_some(l.world),
            pos: l.pos,
            yaw: l.yaw,
            pitch: l.pitch,
        };
        event.from = back(e.from);
        event.to = back(e.to);
        event.amount = e.amount;
        event.value = e.value;
        event.extra = e.extra;
        event.flags = e.flags;
        event.item_out = e.item_out;
        event.text_out = e.text_out.map(|t| match t {
            NewText::Plain(s) => hybrid_game::hooks::NewText::Plain(s),
            NewText::Json(s) => hybrid_game::hooks::NewText::Json(s),
        });
    }
}

impl GameHooks for Hooks<'_> {
    fn wants(&self, kind: hybrid_game::hooks::EventKind) -> bool {
        self.host.wants(game_codes::abi_kind(kind))
    }

    fn event(&self, world: HookWorld<'_>, event: &mut hybrid_game::hooks::Event) {
        if !self.host.wants(game_codes::abi_kind(event.kind)) {
            return;
        }
        let mut view = self.view(world);
        self.event_in(Some(&mut view), event);
    }

    fn event_entities(
        &self,
        level: Option<&Level>,
        entities: &mut Entities,
        event: &mut hybrid_game::hooks::Event,
    ) {
        let mut view = self.view(HookWorld {
            level,
            ..HookWorld::default()
        });
        if event.kind == hybrid_game::hooks::EventKind::PlayerPickEntity {
            view.picker = Some(event.player);
            view.damage = Some(hybrid_game::hooks::DamageWorld::Split(level, entities));
        } else {
            view.death_entities = Some(entities);
        }
        self.event_in(Some(&mut view), event);
    }

    fn event_spawn(
        &self,
        world: HookWorld<'_>,
        event: &mut hybrid_game::hooks::Event,
        data: &mut hybrid_nbt::Compound,
    ) {
        let mut view = self.view(world).with_entity_data(event.entity, data);
        self.event_in(Some(&mut view), event);
    }

    fn physics_batch(
        &self,
        world: HookWorld<'_>,
        source: BlockState,
        entries: &mut [hybrid_game::hooks::PhysicsEntry],
    ) -> bool {
        let mut batch = [hybrid_abi::events::PhysicsEntry {
            pos: hybrid_abi::BlockPos { x: 0, y: 0, z: 0 },
            state: 0,
            source: hybrid_abi::BlockPos { x: 0, y: 0, z: 0 },
            cancelled: 0,
        }; 6];
        let Some(batch) = batch.get_mut(..entries.len()) else {
            return false;
        };
        for (out, e) in batch.iter_mut().zip(entries.iter()) {
            let pos = hybrid_abi::BlockPos {
                x: e.pos.x,
                y: e.pos.y,
                z: e.pos.z,
            };
            // As the single event: the source position is not known.
            *out = hybrid_abi::events::PhysicsEntry {
                pos,
                state: u32::from(e.state.0),
                source: pos,
                cancelled: 0,
            };
        }
        let mut view = self.view(world);
        if !self
            .host
            .physics_batch(Some(&mut view), self.world, u32::from(source.0), batch)
        {
            return false;
        }
        for (e, out) in entries.iter_mut().zip(batch.iter()) {
            e.cancelled = out.cancelled != 0;
        }
        true
    }

    fn event_lent(
        &self,
        world: HookWorld<'_>,
        event: &mut hybrid_game::hooks::Event,
        player: u128,
        lent: &mut dyn LentMenu,
    ) {
        if !self.host.wants(game_codes::abi_kind(event.kind)) {
            return;
        }
        let mut view = self.view(world).with_lent(player, lent);
        self.event_in(Some(&mut view), event);
    }

    fn event_level(&self, lent: &mut LentLevel<'_>, event: &mut hybrid_game::hooks::Event) {
        if !self.host.wants(game_codes::abi_kind(event.kind)) {
            return;
        }
        let mut view = self.lent_view(lent);
        self.event_in(Some(&mut view), event);
    }

    fn queue_menu_click(&self, player: u128) -> bool {
        self.stacks
            .containers
            .clicks
            .get()
            .is_some_and(|tx| tx.send((self.world, player)).is_ok())
    }

    fn deferred_writes(&self) -> u64 {
        self.host.same_tick_world_tasks()
    }

    fn entity_damage(
        &self,
        world: hybrid_game::hooks::DamageWorld<'_>,
        entity: u128,
        entity_type: &str,
        damage_type: &str,
        amount: f32,
        protection: f32,
        attacker: Option<u128>,
        direct: Option<u128>,
    ) -> Option<f32> {
        if !self.host.wants(hybrid_abi::events::event::ENTITY_DAMAGE) {
            return Some(amount);
        }
        let mut view = self.view(HookWorld::default());
        view.damage = Some(world);
        self.host.entity_damage(
            Some(&mut view),
            self.world,
            entity,
            entity_type,
            damage_type,
            amount,
            protection,
            attacker,
            direct,
        )
    }

    fn event_play(&self, lent: &mut dyn LentPlay, event: &mut hybrid_game::hooks::Event) {
        let mut view = self.play_view(lent);
        if event.kind == hybrid_game::hooks::EventKind::PlayerPickBlock {
            view.picker = Some(event.player);
        }
        self.event_in(Some(&mut view), event);
    }

    fn block_place(
        &self,
        play: &mut dyn LentPlay,
        player: u128,
        pos: BlockPos,
        state: BlockState,
        placed: &hybrid_game::hooks::BlockPlaced<'_>,
    ) -> bool {
        use hybrid_abi::events::event;
        let a = placed.against;
        let facts = hybrid_plugin_host::PlaceFacts {
            against: [a.x, a.y, a.z],
            hand: placed.hand,
            item: &hybrid_game::hooks::item_snbt(placed.item),
        };
        !self.host.wants(event::BLOCK_PLACE)
            || self.host.block_change(
                Some(&mut self.play_view(play)),
                Some(&facts),
                self.world,
                player,
                [pos.x, pos.y, pos.z],
                &state_text(state),
            )
    }

    fn bed_enter(&self, player: u128, pos: BlockPos, state: BlockState) -> bool {
        self.player_block(
            hybrid_abi::events::event::PLAYER_BED_ENTER,
            player,
            pos,
            state,
        )
    }

    fn bed_leave(&self, player: u128, pos: BlockPos, state: BlockState) {
        self.player_block(
            hybrid_abi::events::event::PLAYER_BED_LEAVE,
            player,
            pos,
            state,
        );
    }

    fn spawn_change(&self, player: u128, pos: BlockPos, state: BlockState) -> bool {
        self.player_block(
            hybrid_abi::events::event::PLAYER_SPAWN_CHANGE,
            player,
            pos,
            state,
        )
    }

    fn player_death(
        &self,
        world: HookWorld<'_>,
        player: u128,
        damage_type: &str,
        killer: Option<u128>,
        death: &mut hybrid_game::hooks::Death,
    ) {
        if !self.host.wants(hybrid_abi::events::event::PLAYER_DEATH) {
            return;
        }
        let message = death
            .message
            .as_ref()
            .map(Component::to_json_string)
            .unwrap_or_default();
        let Some(outcome) = self.host.player_death(
            Some(&mut self.view(world)),
            self.world,
            player,
            damage_type,
            killer,
            &message,
            death.keep_inventory,
        ) else {
            return;
        };
        death.keep_inventory = outcome.keep_inventory;
        if let Some(text) = outcome.message {
            death.message = (!player_events::is_empty(&text)).then(|| new_component(&text));
        }
    }

    fn entity_death(
        &self,
        world: HookWorld<'_>,
        entity: u128,
        entity_type: &str,
        damage_type: &str,
        killer: Option<u128>,
    ) {
        if !self.host.wants(hybrid_abi::events::event::ENTITY_DEATH) {
            return;
        }
        self.host.entity_death(
            Some(&mut self.view(world)),
            self.world,
            entity,
            entity_type,
            damage_type,
            killer,
        );
    }

    fn player_interact(
        &self,
        world: HookWorld<'_>,
        player: u128,
        action: u32,
        hand: u32,
        stack: &hybrid_game::item::ItemStack,
        block: Option<hybrid_game::hooks::InteractBlock>,
    ) -> bool {
        self.interact(|| self.view(world), player, (action, hand), stack, block)
    }

    fn player_interact_level(
        &self,
        lent: &mut dyn LentPlay,
        player: u128,
        action: u32,
        hand: u32,
        stack: &hybrid_game::item::ItemStack,
        block: Option<hybrid_game::hooks::InteractBlock>,
    ) -> bool {
        self.interact(
            || self.play_view(lent),
            player,
            (action, hand),
            stack,
            block,
        )
    }

    fn structures_locate(
        &self,
        world: HookWorld<'_>,
        locate: &mut hybrid_game::level::StructuresLocate,
    ) {
        let mut ev = hybrid_game::hooks::Event {
            pos: locate.origin,
            text: locate.structures.join(" "),
            value: i64::from(locate.radius),
            flags: u32::from(locate.find_unexplored),
            ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::StructuresLocate)
        };
        GameHooks::event(self, world, &mut ev);
        locate.cancelled = ev.cancelled;
        if let Some(text) = ev.text_out {
            locate.structures = text
                .as_str()
                .split_ascii_whitespace()
                .map(str::to_owned)
                .collect();
        }
        locate.radius = i32::try_from(ev.value).unwrap_or(locate.radius);
        locate.find_unexplored = ev.flags & 1 != 0;
        let structure = u32::try_from(ev.extra)
            .ok()
            .and_then(hybrid_plugin_host::api::keys::name);
        locate.result = match structure {
            Some(name) if ev.flags & 2 != 0 => {
                let [x, y, z] = ev.to.pos;
                Some((
                    BlockPos::new(x.floor() as i32, y.floor() as i32, z.floor() as i32),
                    name.to_owned(),
                ))
            }
            _ => None,
        };
    }
}

impl Hooks<'_> {
    /// `PLAYER_INTERACT`: `false` when a plugin cancelled it; `view` makes the world view its
    /// handlers get (only when a plugin listens).
    fn interact<'v>(
        &'v self,
        view: impl FnOnce() -> LevelView<'v>,
        player: u128,
        (action, hand): (u32, u32),
        stack: &hybrid_game::item::ItemStack,
        block: Option<hybrid_game::hooks::InteractBlock>,
    ) -> bool {
        if !self
            .host
            .wants(hybrid_abi::events::event::PLAYER_INTERACT)
        {
            return true;
        }
        // Stepping on a block names no item.
        let item = if action == hybrid_abi::events::interact::PHYSICAL {
            ""
        } else {
            hybrid_game::item::item_id(stack).name()
        };
        let state = block.map(|(_, _, state, _)| state_text(state));
        let target = block.map(|(pos, face, _, cursor)| InteractTarget {
            pos: [pos.x, pos.y, pos.z],
            face,
            state: state.as_deref().unwrap_or(""),
            cursor: cursor.map(|c| [c.x, c.y, c.z]),
        });
        self.host.player_interact(
            Some(&mut view()),
            self.world,
            player,
            action,
            hand,
            item,
            &hybrid_game::hooks::item_snbt(stack),
            target,
        )
    }
}

impl std::fmt::Debug for Services {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Services")
            .field("dir", &self.dir)
            .field("level_name", &self.level_name)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for LevelView<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LevelView")
            .field("world", &self.id)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for PluginWorld<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginWorld")
            .field("world", &self.0.id())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Hooks<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hooks")
            .field("world", &self.world)
            .finish_non_exhaustive()
    }
}
