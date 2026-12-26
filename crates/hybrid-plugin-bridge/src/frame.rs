//! What the plugin bridge reaches of the server: its own state ([`PluginParts`]), the server
//! behind [`PluginFrame`] and a world's owner behind [`PluginPorts`], both grouped by purpose
//! and implemented by the server. Plugin calls through them are no hot path (one call per
//! plugin request), so both are trait objects; the game hooks ([`crate::Hooks`],
//! [`crate::WorldHooks`]) take the parts they need directly and dispatch statically.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use hybrid_command_exec::{CommandFrame, WorldPorts};
use hybrid_game::level::Level;
use hybrid_protocol::packets::play::clientbound::{GameEvent, SetTime};
use hybrid_protocol::text::Component;
use hybrid_server_state::WorldId;
use hybrid_server_state::parts::WorldState;
use hybrid_storage::saved_data::SavedDataStore;
use hybrid_world::entity::EntityId;

/// The plugins and what they hold. Owner: the plugin bridge.
#[derive(Debug)]
pub struct PluginParts {
    /// True between entering the empty-server pause and resuming world ticks.
    pub paused: std::sync::atomic::AtomicBool,
    /// Forwarded player logins are configured.
    pub proxy_enabled: bool,
    /// The world's configured features, shared with generator callbacks after setup.
    pub trees: std::sync::OnceLock<Arc<hybrid_game::block::TreeFeatures>>,
    /// The plugins.
    pub plugins: hybrid_plugin_host::PluginHost,
    /// The packet tap the network layer asks about every packet (the plugins' packet
    /// listeners).
    pub packet_tap: Arc<hybrid_protocol::tap::PacketTap>,
    /// The plugins' HTTP handlers of the game port.
    pub http: Arc<hybrid_net::http::HttpPlugins>,
    /// The item stacks plugins hold (`hybrid.items`).
    pub item_stacks: Arc<crate::Stacks>,
    /// What only some clients see (`hybrid.client`), per viewer.
    pub client_views: crate::client_views::ClientViews,
    /// A plugin asked for chunks since the last tick (a chunk ticket or request): an empty
    /// server does not pause while plugins pregenerate, and a paused one resumes.
    pub plugin_chunk_work: std::sync::atomic::AtomicBool,
    /// The packet classes (`hybrid_game::player::input_class::InputClass`) that only the
    /// joint input phase handles this tick: every world is lent to their plugin callbacks,
    /// before the worlds tick in parallel.
    pub joint_input: std::sync::atomic::AtomicU16,
    /// Input waits for the next tick's joint input phase (a join, a quit, a chat message,
    /// command, plugin message or a packet that arrived after this tick's phase was decided).
    pub input_waiting: std::sync::atomic::AtomicBool,
    /// The slots of the loaded worlds (their queued plugin writes), by world id.
    pub worlds: crate::world_slots::WorldSlots,
    /// The registry tags as `/reload` replaces them: hook views read them (a structure search).
    pub tags: hybrid_command_exec::systems::SharedTags,
    /// The memory and CPU use of the process, read once a plugin asks.
    pub(crate) resources: crate::resources::ResourceUse,
}

impl PluginParts {
    /// Initializes plugin state before the world factory supplies its configured features.
    pub fn new(
        proxy_enabled: bool,
        plugins: hybrid_plugin_host::PluginHost,
        hooks: crate::NetHooks,
        journal: Option<Arc<hybrid_storage::journal::Journal>>,
        tags: hybrid_command_exec::systems::SharedTags,
    ) -> Self {
        Self {
            paused: std::sync::atomic::AtomicBool::new(false),
            proxy_enabled,
            trees: std::sync::OnceLock::new(),
            plugins,
            packet_tap: hooks.tap,
            http: hooks.http,
            item_stacks: Arc::new(crate::Stacks::new(journal)),
            client_views: crate::client_views::ClientViews::default(),
            plugin_chunk_work: std::sync::atomic::AtomicBool::new(false),
            joint_input: std::sync::atomic::AtomicU16::new(0),
            input_waiting: std::sync::atomic::AtomicBool::new(false),
            worlds: crate::world_slots::WorldSlots::default(),
            tags,
            resources: crate::resources::ResourceUse::default(),
        }
    }
}

impl<'a> crate::Hooks<'a> {
    /// The hooks of a world by its id.
    pub fn of_world(plugin: &'a PluginParts, state: &'a WorldState, world: WorldId) -> Self {
        Self::for_id(plugin, state, Some(world))
    }

    /// The hooks of the world with this dimension key.
    pub fn of(plugin: &'a PluginParts, state: &'a WorldState, dimension: &str) -> Self {
        Self::for_id(plugin, state, state.dimensions.world(dimension))
    }

    fn for_id(plugin: &'a PluginParts, state: &'a WorldState, world: Option<WorldId>) -> Self {
        let generation = world
            .and_then(|w| state.dimensions.generation(w))
            .unwrap_or(0);
        Self {
            packet_frame: None,
            host: &plugin.plugins,
            world: world.map_or(0, |w| u32::from(w.0)),
            generation,
            stacks: &plugin.item_stacks,
            spawn: state.level.spawn_reader(),
            own_spawn: None,
            values: world.map_or_else(|| state.level.values(), |w| state.values(w)),
            slot: crate::world_slots::SlotRef::Found(
                world.and_then(|w| plugin.worlds.get(w, generation)),
            ),
            tags: &plugin.tags,
        }
    }
}

/// Work for a world's owner, with the world's ports.
pub type PluginTask = Box<dyn FnOnce(&mut dyn PluginPorts) + Send + 'static>;

/// Work for the server thread between ticks (the global phase).
pub type GlobalTask = Box<dyn FnOnce(&dyn PluginFrame) + Send + 'static>;

/// The server as the plugin bridge sees it, implemented by the server: command execution's
/// frame ([`CommandFrame`]) plus what only plugins need, grouped by purpose. It hands out no
/// server internals as a whole.
pub trait PluginFrame: CommandFrame {
    // --- State and lifecycle ---

    /// The plugins and what they hold.
    fn plugin(&self) -> &PluginParts;

    /// This frame, shared: for work that runs later or on another thread.
    fn plugin_arc(&self) -> Arc<dyn PluginFrame>;

    /// Queues `task` on the owner of `world`; false when the server or the world is gone.
    fn queue_plugin_task(&self, world: WorldId, task: PluginTask) -> bool;

    /// Queues `task` on the server thread for its next global phase; false when the server
    /// does not run.
    fn queue_global(&self, task: GlobalTask) -> bool;

    // --- The network edge ---

    /// The open connections by number, once the network runs.
    fn connections(&self) -> Option<&hybrid_net::Connections>;

    /// The Bedrock frontend's forms and players, once it runs.
    fn bedrock(&self) -> Option<&hybrid_bedrock::Forms>;

    /// Runs `line` as the console's command with the server's next tick; false when the
    /// server does not run.
    fn console(&self, line: String) -> bool;

    /// The message of the day as it is now, as a JSON text component.
    fn motd(&self) -> Arc<String>;

    /// Sets the message of the day the server list shows (a plugin's).
    fn set_motd(&self, motd: Component);

    /// A plugin's chat message of `uuid` (`name`) as the player's own: the chat event with
    /// `world` readable, then the broadcast.
    fn plugin_chat(
        &self,
        world: &mut dyn hybrid_plugin_host::api::World,
        name: &str,
        uuid: u128,
        text: &str,
    );

    // --- Worlds ---

    /// Unloads the extra world `world` (`save`: saved first) in the next global phase; false
    /// when the server does not run.
    fn unload_world(&self, world: WorldId, save: bool) -> bool;

    /// Opens the extra world `creator` (creating it when `create`) in the server folder
    /// `dir` with the default world `level_name`: its index, reserved now and loaded in the
    /// next global phase; a loaded world of that name is returned as it is.
    fn open_world(
        &self,
        creator: &hybrid_plugin_host::WorldCreator<'_>,
        create: bool,
        dir: &Path,
        level_name: &str,
    ) -> Result<u32, hybrid_abi::Status>;

    /// The folder of a plugin's dimension `key` in the default world `level_dir` (Paper's
    /// `World.getWorldFolder`), `None` for Vanilla's dimensions.
    fn plugin_key_dir(&self, level_dir: &Path, key: &str) -> Option<PathBuf>;

    /// Runs `f` on `world` at once when this thread ticks another world and `world` waits for
    /// its turn (sequential dimensions), loaded and not in use; false otherwise, when only the
    /// world's owner can lend it (H).
    fn with_idle_world(&self, world: WorldId, f: &mut dyn FnMut(&mut dyn PluginPorts)) -> bool;

    /// Runs `f` on the level of `world` when a command execution of this thread left it for
    /// another world (`execute in`) and no command uses it now; false otherwise.
    fn with_left_level(&self, world: WorldId, f: &mut dyn FnMut(&mut Level)) -> bool;

    /// Runs `f` while this thread holds the worlds that wait for their turn while it ticks
    /// another one (sequential dimensions) whole, so that the waits inside `f` lend them to
    /// the threads that wait for them (H), with `generators` only to generator code; just runs
    /// `f` otherwise.
    fn hold_idle_worlds(&self, generators: bool, f: &mut dyn FnMut());

    /// Runs `f`, a plugin callback at a safe point, with the worlds that wait for their turn
    /// while this thread ticks another one open ([`hybrid_handover::Slot::open`]); just
    /// runs `f` otherwise.
    fn open_idle_worlds(&self, f: &mut dyn FnMut());

    // --- Game services ---

    /// A player's `die(generic)` at once without a hurt (a plugin's `setHealth(0)`); false
    /// when it was dead already.
    fn player_die(&self, level: &mut Level, dimension: &str, id: EntityId) -> bool;

    /// The time packet `uuid` gets in `world` (its own time or the world's).
    fn time_for(&self, uuid: u128, world: WorldId) -> SetTime;

    /// The weather packets of a player's own weather (`downfall`: rain).
    fn own_weather(&self, downfall: bool) -> Vec<GameEvent>;

    /// The plugins' advancements changed: every player gets the advancements again.
    fn reload_advancements(&self);

    /// The plugins' recipes changed: they are rebuilt off the tick and swapped in.
    fn recipes_changed(&self);

    // --- Operator tools (`/hybrid`) ---

    /// Schedules a restart in `seconds`; false when the server does not run.
    fn schedule_restart(&self, seconds: u64, reason: String) -> bool;

    /// Whether a restart is scheduled.
    fn restart_scheduled(&self) -> bool;

    /// Cancels a scheduled restart; false when the server does not run.
    fn cancel_restart(&self) -> bool;

    /// Starts a backup; false when the server does not run.
    fn start_backup(&self) -> bool;

    /// Starts pregenerating a square of `radius` chunks around `center` in `world`.
    fn start_pregen(
        &self,
        world: WorldId,
        center: (i32, i32),
        radius: i32,
    ) -> hybrid_plugin_host::api::Result<()>;

    /// Cancels the pregeneration of `world`; whether one ran.
    fn cancel_pregen(&self, world: WorldId) -> bool;

    /// Sets `pause-when-empty-seconds`; false when the server does not run.
    fn set_pause_when_empty(&self, seconds: i32) -> bool;

    /// The world storage of trims (`hybrid.trim`).
    fn trim(&self) -> &dyn crate::TrimPorts;
}

impl std::fmt::Debug for dyn PluginFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PluginFrame")
    }
}

impl dyn PluginFrame {
    /// Runs `task` on the owner of `world` between its ticks; false when the server or the
    /// world is gone (the task is dropped).
    pub fn run_in_world(
        &self,
        world: WorldId,
        task: impl FnOnce(&mut dyn PluginPorts) + Send + 'static,
    ) -> bool {
        self.queue_plugin_task(world, Box::new(task))
    }

    /// This frame as command execution's.
    pub fn commands(&self) -> &dyn CommandFrame {
        self
    }

    /// The game hooks of the world with this dimension key.
    pub fn hooks(&self, dimension: &str) -> crate::Hooks<'_> {
        crate::Hooks::of(self.plugin(), self.parts().world, dimension)
    }
}

/// A world as its owner lends it to a plugin call, implemented by the server's world: the
/// world's game state ([`WorldPorts`]) plus what only plugins need.
pub trait PluginPorts: WorldPorts {
    /// Break a loaded block with this world's player, returning the removal result.
    fn break_as_player(&mut self, player: u128, pos: hybrid_base::BlockPos) -> bool;
    /// The server's frame.
    fn plugin_frame(&self) -> Arc<dyn PluginFrame>;

    /// The chunk tickets plugins hold in this world.
    fn plugin_tickets(&mut self) -> &mut crate::PluginTickets;

    /// Places a player a plugin made without a client in this world now
    /// ([`hybrid_plugin_host::api::FakePlayersWorld::place_fake`]).
    fn place_fake(
        &mut self,
        player: &hybrid_plugin_host::FakePlayer,
        here: bool,
    ) -> Result<Option<hybrid_abi::WorldHandle>, hybrid_abi::Status>;

    /// Lets a player of this world a plugin placed quit now
    /// ([`hybrid_plugin_host::api::FakePlayersWorld::remove_fake`]).
    fn remove_fake(&mut self, player: u128) -> Result<(), hybrid_abi::Status>;

    /// The dimension's saved data (`<dimension>/data/`).
    fn saved_data(&self) -> &SavedDataStore;

    /// Whether the world is hardcore.
    fn hardcore(&self) -> bool;

    /// Sets whether the world is hardcore.
    fn set_hardcore(&mut self, on: bool);

    /// The world's view distance.
    fn view_distance(&self) -> i32;

    /// Sets the view distance of the world's rules (`World.setViewDistance`).
    fn set_rule_view_distance(&mut self, distance: u8);

    /// Sets the simulation distance of the world's rules (`World.setSimulationDistance`).
    fn set_rule_simulation_distance(&mut self, distance: u8);

    /// The players that see `entity` (the tracker's `seenBy` of the last update).
    fn seen_by(&self, entity: EntityId) -> &[EntityId];

    /// The players that see `entity` now: [`PluginPorts::seen_by`], or as the tracker
    /// pairs an entity added since its last update.
    fn viewers_now(&self, entity: EntityId) -> Vec<EntityId>;

    /// Bukkit's `hideEntity`: `viewer` stops seeing `entity` now.
    fn stop_showing(&mut self, viewer: EntityId, entity: EntityId);

    /// The weather packets a player joining the world gets.
    fn join_weather(&self) -> Vec<GameEvent>;

    /// Sets the void damage of the players' survival (with the level's).
    fn set_void_damage(&mut self, damage: hybrid_game::level::VoidDamage);

    /// The world's mob spawning and bosses.
    fn mobs(&self) -> &dyn MobPorts;

    /// The world's mob spawning and bosses, to change.
    fn mobs_mut(&mut self) -> &mut dyn MobPorts;

    /// The boss bar of the boss `id` (`uuid`, made from `seed` for a wither without one yet)
    /// to change, with the effects the world sends out with its next tick.
    fn boss_bar_mut(
        &mut self,
        id: EntityId,
        uuid: u128,
        seed: Option<(u128, i32)>,
    ) -> Option<(
        &mut hybrid_game::boss_bar::BossBar,
        &mut Vec<hybrid_game::survival::Effect>,
    )>;

    /// A plugin's action on the dragon fight; `None` when the world has none.
    fn dragon_fight_act(&mut self, act: hybrid_game::mob::PluginAct) -> Option<bool>;

    /// The hurts and effects of an explosion a plugin made in the level, as after one of the
    /// tick.
    fn after_explosion(&mut self);

    /// Queues a respawn request for a dead player in this world.
    fn request_respawn(&mut self, player: u128) -> bool;

    /// Sends `player` its world again (`respawn`: as after a respawn); false when it is not
    /// in this world.
    fn refresh_player(&mut self, player: u128, respawn: bool) -> bool;

    /// Loads `player`'s saved data into the online player; false when it is not in this
    /// world.
    fn reload_player(&mut self, player: u128) -> std::io::Result<bool>;

    /// Saves `player`'s data now; false when it is not in this world.
    fn save_player_data(&mut self, player: u128) -> std::io::Result<bool>;

    /// Commit a complete saved deposit or acknowledge its last receipt. False means no room.
    fn restore_saved(
        &mut self,
        player: u128,
        stack: hybrid_game::item::ItemStack,
        receipt: u128,
    ) -> std::io::Result<bool>;

    /// Saves the data of every player of the world.
    fn save_players(&mut self);
}

/// A world's mob spawning settings and bosses as plugins change them.
pub trait MobPorts {
    /// The spawn limit of `category`, `None` for an unknown one.
    fn spawn_limit(&self, category: usize) -> Option<i32>;
    /// Sets the spawn limit of `category` (`None`: the configured one).
    fn set_spawn_limit(&mut self, category: usize, limit: Option<i32>) -> bool;
    /// The ticks between spawn rounds of `category`, `None` for an unknown one.
    fn ticks_per_spawn(&self, category: usize) -> Option<u32>;
    /// Sets the ticks between spawn rounds of `category` (`None`: the configured ones).
    fn set_ticks_per_spawn(&mut self, category: usize, ticks: Option<u32>) -> bool;
    /// Which kinds of mobs spawn (`hybrid_abi::worlds::spawn_flag`).
    fn spawn_flags(&self) -> u32;
    /// Sets which kinds of mobs spawn.
    fn set_spawn_flags(&mut self, flags: u32);
    /// `world_gen_settings.dat`'s `bonus_chest`.
    fn bonus_chest(&self) -> bool;
    /// The dragon fight of the End.
    fn fight(&self) -> Option<&hybrid_game::mob::DragonFight>;
    /// The boss bar of the boss `id` (`uuid`).
    fn boss_bar(&self, id: EntityId, uuid: u128) -> Option<&hybrid_game::boss_bar::BossBar>;
    /// The TNT limit per tick.
    fn max_tnt_per_tick(&self) -> Option<u32>;
    /// Sets the TNT limit per tick.
    fn set_max_tnt_per_tick(&mut self, limit: Option<u32>);
}
