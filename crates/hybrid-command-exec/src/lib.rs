//! Commands of players and the console: parsing through the command tree with the source's
//! permission (SEC-11), signed message arguments, execution with Vanilla's feedback, tab
//! completion and the command tree packet. Permissions are checked centrally here: the tree
//! only offers and parses nodes the source may use, and every command node carries its
//! required level (SEC-12).

pub mod advancement_cmd;
pub mod answers;
pub mod bans;
pub mod block_runner;
pub mod blocked;
pub mod blocks_cmd;
pub mod border_cmd;
pub mod bossbar_cmd;
pub mod chat_cmd;
pub mod compute_cmd;
pub mod data;
pub mod data_cmd;
pub mod dispatch;
pub mod engine;
pub mod entities_cmd;
pub mod exec;
pub mod execute;
pub mod functions;
pub mod game_mode;
pub mod gametest;
pub mod items;
pub mod locate;
pub mod loot_cmd;
pub mod nbt_json;
pub mod nbt_ops;
mod others;
pub mod pack_cmd;
pub mod particle;
pub mod player_data;
pub mod prepared;
pub mod schedule;
pub mod scores;
pub mod select;
pub mod slot_source;
pub mod suggest;
pub use suggest::answer_suggestions;
pub mod hybrid_help;
pub mod sound;
pub mod source;
pub mod survival;
pub mod syntax;
pub mod system_cmd;
pub mod teams;
pub mod text;
pub mod tracker;
pub mod world_cmd;

pub mod bossbars;
pub mod command_state;
pub mod packs;
pub mod plugin_recipes;
pub mod scoreboard;
pub mod systems;
pub mod world_sync;

use std::collections::HashMap;
use std::sync::Arc;

use crate::syntax::CommandId;
use hybrid_command::error::CommandError;
use hybrid_game::entities::Entities;
use hybrid_game::player::{ChainError, ChatMessage, MessageBody, PacketSink, SignedCommand};
use hybrid_protocol::packets::play::clientbound::{Commands, SystemChat};
use hybrid_protocol::text::{Arg, ClickEvent, Color, Component, NamedColor};
use hybrid_world::entity::EntityId;

pub use advancement_cmd::perform_on as perform_advancement;
pub use bans::ban_reason;
pub use block_runner::BlockCommands;
pub use blocked::{BLOCKED_LEVEL, blocked_by};
pub use blocks_cmd::{fill_biome_box, resend_biomes};
pub use data::{apply_entity_nbt, entity_nbt};
pub use entities_cmd::{dismount, hurt_any, kill_any, mount, mount_refusal};
pub use exec::permission_event;
pub use execute::{spawn_prepared, summon_for};
pub use locate::{plugin_locate, plugin_locate_biome_in};
pub use others::{LevelGuard, LevelRead, LevelSlots, OtherLevels};
pub use particle::particle;
pub use player_data::add_experience;
pub use select::{find_uuid, local as local_target};
pub use sound::{send_post_effects, sound_source};
pub use source::RconOutput;
pub use source::{CommandSource, RconReply, SourceKind};
pub use survival::{Weather, clock_changed, on_game_rule_changed, set_weather};
pub use world_cmd::sprint_finished;

mod frame;

pub use frame::{
    CommandFrame, Parts, SurvivalAction, UnknownCommand, WorldPorts, WorldTask, loot_world,
};
pub use hybrid_server_state::WorldId;
use hybrid_server_state::{access, player_list, tick_rate};

/// The data-driven game systems and the command tree. Owner: command execution
/// (this crate); data pack reloads swap its contents through its methods.
#[derive(Debug)]
pub struct Systems {
    /// Scoreboard, command storage, functions and tags.
    pub game: crate::systems::GameSystems,
    /// The data pack repository.
    pub packs: crate::packs::DataPacks,
    /// The command tree; replaced (append-only) when plugins add commands after the start.
    pub commands: std::sync::RwLock<Arc<crate::CommandDispatcher>>,
    /// The answers of the remote commands that run now.
    pub answers: Arc<answers::Answers>,
}

impl Systems {
    /// The current command tree.
    pub fn commands(&self) -> Arc<crate::CommandDispatcher> {
        Arc::clone(
            &self
                .commands
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }
}

/// The command tree of the server: built once, shared by all worlds.
pub type CommandDispatcher = hybrid_command::Dispatcher<CommandId>;

/// Builds the dispatcher with the configured limits, commands and `commands.blocked`.
pub fn build_dispatcher(
    limits: hybrid_command::limits::Limits,
    config: &hybrid_config::Config,
) -> CommandDispatcher {
    let mut dispatcher = CommandDispatcher::new();
    dispatcher.set_limits(limits);
    let server = &config.server;
    let options = crate::syntax::ServerCommands {
        bukkit: server.commands.bukkit_commands,
        session: server.debug.session_recording,
    };
    crate::syntax::register_server(&mut dispatcher, options);
    blocked::block(&mut dispatcher, &server.commands.blocked);
    dispatcher
}

/// What a command execution may touch: the world it runs on and the server.
#[derive(Debug)]
pub struct Env<'a> {
    pub level: &'a mut hybrid_game::level::Level,
    pub global: &'a Parts<'a>,
    /// The server's handle and operator tools.
    pub frame: &'a dyn crate::CommandFrame,
    /// The world of `level`.
    pub world: WorldId,
    /// The levels of the other worlds, when the execution has them at hand.
    pub others: OtherLevels<'a>,
}

impl Env<'_> {
    /// Whether `world` is this execution's world or one at hand.
    pub fn has(&self, world: WorldId) -> bool {
        world == self.world || self.others.has(world.index())
    }

    /// The level of `world`, when it is this one or at hand and not in use.
    pub fn level_of(&mut self, world: WorldId) -> Option<LevelGuard<'_>> {
        if world == self.world {
            return Some(LevelGuard::Own(&mut *self.level));
        }
        self.others.level(world.index()).map(LevelGuard::Other)
    }

    /// A target's level and entity, when its world is this one or at hand (`clear`, `give` and
    /// the other player commands reach every dimension at once, like Vanilla).
    pub fn target_level(
        &mut self,
        target: &select::Target,
    ) -> Option<(LevelGuard<'_>, hybrid_world::entity::EntityId)> {
        if let Some(id) = target.entity {
            return Some((LevelGuard::Own(&mut *self.level), id));
        }
        let level = self.others.level(target.world.index())?;
        let id = select::find_uuid(&level.entities, target.uuid)?;
        Some((LevelGuard::Other(level), id))
    }

    /// Runs `f` on `target` as seen from its own world: there with its `entity` set when that
    /// is another world at hand, else here.
    pub fn at_target<R>(
        &mut self,
        target: &select::Target,
        f: impl FnOnce(&mut Env<'_>, &select::Target) -> R,
    ) -> R {
        if target.entity.is_none()
            && target.world != self.world
            && let Some(id) = self
                .level_ref(target.world)
                .and_then(|level| select::find_uuid(&level.entities, target.uuid))
        {
            let mut local = target.clone();
            local.entity = Some(id);
            return self.at(target.world, |env| f(env, &local));
        }
        f(self, target)
    }

    /// [`Self::level_of`] for reading.
    pub fn level_ref(&self, world: WorldId) -> Option<LevelRead<'_>> {
        if world == self.world {
            return Some(LevelRead::Own(&*self.level));
        }
        self.others.level(world.index()).map(LevelRead::Other)
    }

    /// The other levels at hand and not in use, with their worlds; each is borrowed until the
    /// next one is taken.
    pub fn other_levels(&self) -> impl Iterator<Item = (WorldId, LevelRead<'_>)> {
        let others = self.others;
        (0..others.world_count()).filter_map(move |index| {
            let world = WorldId(u16::try_from(index).ok()?);
            if world == self.world {
                return None;
            }
            Some((world, LevelRead::Other(others.level(index)?)))
        })
    }

    /// Runs `f` as an execution on `world` with this world among its others (a source that
    /// left its world, `execute in`), or here when `world` is not at hand or in use. The level
    /// of `world` is borrowed until `f` returns; this world's level is lent like the others
    /// meanwhile.
    pub fn at<R>(&mut self, world: WorldId, f: impl FnOnce(&mut Env<'_>) -> R) -> R {
        if world == self.world {
            return f(self);
        }
        let Some(mut level) = self.others.level(world.index()) else {
            return f(self);
        };
        let left = others::LeftLevels {
            left: self.world,
            level: std::cell::RefCell::new(&mut *self.level),
            rest: self.others,
        };
        let mut env = Env {
            level: &mut level,
            global: self.global,
            frame: self.frame,
            world,
            others: OtherLevels::new(&left),
        };
        // The plugin calls of the events `f` fires reach the level left as its commands do.
        let mut f = Some(f);
        let mut result = None;
        self.frame
            .lend_left_level(self.world, &left.level, &mut || {
                if let Some(f) = f.take() {
                    result = Some(f(&mut env));
                }
            });
        match (result, f) {
            (Some(result), _) => result,
            (None, Some(f)) => f(&mut env),
            (None, None) => unreachable!("lend_left_level ran f without a result"),
        }
    }
}

/// The other worlds' levels lent to a world's command blocks while a phase of its tick runs:
/// the blocks run inside the level, which cannot carry the borrows itself.
///
/// The slot holds the lender ([`LevelSource`]) only inside [`LentLevels::with`]; a command
/// takes the levels from it under the lock, for the command alone, and the lender takes the
/// lock again before it returns.
#[derive(Default)]
pub struct LentLevels(std::sync::Mutex<Option<SourcePtr>>);

/// What lends the other worlds' levels to one command at a time ([`LentLevels`]).
pub trait LevelSource {
    /// Runs `f` with the other worlds' levels ([`OtherLevels`]), each lent for one access
    /// at a time.
    fn with_levels(&self, f: &mut dyn FnMut(OtherLevels<'_>));
}

/// A [`LevelSource`] without other worlds at hand.
#[derive(Debug)]
pub struct NoOtherLevels;

impl LevelSource for NoOtherLevels {
    fn with_levels(&self, f: &mut dyn FnMut(OtherLevels<'_>)) {
        f(OtherLevels::none());
    }
}

struct SourcePtr(std::ptr::NonNull<dyn LevelSource + 'static>);

// SAFETY: a `SourcePtr` stands for a `&dyn LevelSource` that only the lending thread's
// commands use (see `LentLevels::with`).
unsafe impl Send for SourcePtr {}

impl LentLevels {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<SourcePtr>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Lends the levels `source` hands out (as [`OtherLevels`]) to the command blocks that run
    /// inside `f`.
    pub fn with<R>(&self, source: &dyn LevelSource, f: impl FnOnce() -> R) -> R {
        struct TakeBack<'s>(&'s LentLevels);
        impl Drop for TakeBack<'_> {
            fn drop(&mut self) {
                // Waits for a command that still runs on the levels.
                *self.0.lock() = None;
            }
        }
        let take_back = TakeBack(self);
        // SAFETY: only the lifetime is erased; the slot is emptied under the lock before this
        // function returns, while `source` is still borrowed.
        let source: &(dyn LevelSource + 'static) = unsafe { std::mem::transmute(source) };
        *self.lock() = Some(SourcePtr(std::ptr::NonNull::from(source)));
        let result = f();
        drop(take_back);
        result
    }

    /// Runs `f` with the lent levels for one command; with none while another command has
    /// them (a command block run from inside a command sees no other worlds) or outside
    /// [`LentLevels::with`].
    fn with_others<R>(&self, f: impl FnOnce(OtherLevels<'_>) -> R) -> R {
        let slot = match self.0.try_lock() {
            Ok(slot) => Some(slot),
            Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        };
        let mut f = Some(f);
        let mut result = None;
        if let Some(source) = slot.as_ref().and_then(|s| s.as_ref()) {
            // SAFETY: the slot holds a source only inside `LentLevels::with`, which empties
            // it under the lock before the source's borrow ends; the lock is held here.
            let source = unsafe { source.0.as_ref() };
            source.with_levels(&mut |levels| {
                if let Some(f) = f.take() {
                    result = Some(f(levels));
                }
            });
        }
        let result = match (result, f) {
            (Some(result), _) => result,
            (None, Some(f)) => f(OtherLevels::none()),
            (None, None) => unreachable!("the source ran the command"),
        };
        drop(slot);
        result
    }
}

/// Loads the functions and advancements of the selected data packs once the server exists
/// (`ServerFunctionLibrary.reload`, `ServerAdvancementManager`).
pub fn load_game_systems(
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    packs: &[hybrid_datapack::OpenedPack],
) {
    // Read when the first player logs in, or when a function names one: `advancement`
    // arguments parse against the packs' advancements (a reloadable registry, loaded before
    // the functions).
    global
        .systems
        .game
        .set_advancement_roots(packs.iter().flat_map(|p| p.layers.clone()).collect());
    global
        .systems
        .game
        .set_functions(functions::load(global, frame, packs, None, None, None));
    global.systems.game.load(&global.world.level);
}

/// The advancements of the packs (`ServerAdvancementManager.apply`).
pub fn load_advancements(
    packs: &[hybrid_datapack::OpenedPack],
    plugin: &std::collections::BTreeMap<String, String>,
) -> hybrid_game::advancements::Advancements {
    let roots: Vec<std::path::PathBuf> = packs.iter().flat_map(|p| p.layers.clone()).collect();
    load_advancements_from(&roots, plugin)
}

/// The advancements of the pack directories `roots`, in load order, and those of plugins
/// (`plugin`, id → JSON; a pack's file of the same id wins).
pub fn load_advancements_from(
    roots: &[std::path::PathBuf],
    plugin: &std::collections::BTreeMap<String, String>,
) -> hybrid_game::advancements::Advancements {
    let mut files = functions::list(roots, "advancement", ".json")
        .into_iter()
        .filter_map(
            |(id, file)| match hybrid_datapack::resource::read_text(&file) {
                Ok(text) => Some((id, text)),
                Err(e) => {
                    log::error!("Couldn't read advancement {id}: {e}");
                    None
                }
            },
        )
        .collect::<std::collections::BTreeMap<_, _>>();
    for (id, json) in plugin {
        files.entry(id.clone()).or_insert_with(|| json.clone());
    }
    hybrid_game::advancements::Advancements::load(&files)
}

/// `ServerFunctionManager.tick` on the overworld.
pub fn tick_functions<'a>(
    level: &'a mut hybrid_game::level::Level,
    global: &'a Parts<'a>,
    frame: &'a dyn crate::CommandFrame,
    world: WorldId,
    others: OtherLevels<'a>,
) {
    let mut env = Env {
        level,
        global,
        frame,
        world,
        others,
    };
    functions::tick(&mut env);
}

/// The scheduled functions due now (`TimerQueue.tick` in the overworld's `tickTime`).
pub fn tick_scheduled<'a>(
    level: &'a mut hybrid_game::level::Level,
    global: &'a Parts<'a>,
    frame: &'a dyn crate::CommandFrame,
    world: WorldId,
    others: OtherLevels<'a>,
) {
    let mut env = Env {
        level,
        global,
        frame,
        world,
        others,
    };
    schedule::tick(&mut env);
}

/// Runs a parsed line for a source in a new execution (`Commands.executeCommandInContext`).
fn run_line(env: &mut Env<'_>, line: engine::Line, source: CommandSource) {
    let mut engine = functions::new_engine(env.global, source.world);
    engine.queue_command(line, source, engine::Callback::Empty);
    engine.run(env);
    // `ServerScoreboard.onScoreChanged` and its kin send at once: the changes go out before
    // what the tick does next.
    crate::scoreboard::flush(env.global);
}

/// Installs the structure search of exploration maps with the current registry tags.
pub fn install_map_explorer(global: &Parts<'_>) {
    hybrid_game::map::install_explorer(Box::new(locate::MapExplorer {
        tags: global.systems.game.tags(),
    }));
}

/// The local time zone's offset from UTC at the Unix time `secs` (the system's time zone, as
/// read once), for the command block output stamps; 0 outside the supported range.
#[cfg(unix)]
pub fn local_offset(secs: i64) -> i64 {
    i64::from(hybrid_platform::time::local_offset(secs))
}

/// Installs the local time zone of the command block output stamps.
pub fn install_local_time() {
    #[cfg(unix)]
    hybrid_game::block::install_local_offset(local_offset);
}

/// Where a written book to resolve is.
#[derive(Clone, Copy, Debug)]
pub enum BookAt {
    /// In a hand of the player; it opens afterwards (`openItemGui`).
    Hand(hybrid_protocol::packets::play::serverbound::Hand),
    /// On the lectern at the position (`LecternBlockEntity.resolveBook`).
    Lectern(hybrid_base::BlockPos),
    /// On the lectern at the position, loaded from its block entity data: resolved by the
    /// lectern itself (`Lectern` at its centre, game master permissions, no entity).
    PlacedLectern(hybrid_base::BlockPos),
}

/// `WrittenBookContent.resolveForItem` of a stack outside the world (`Player.openBook`), with
/// the player's command source.
pub fn resolve_book_stack(
    level: &mut hybrid_game::level::Level,
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    id: EntityId,
    world: WorldId,
    stack: &mut hybrid_game::item::ItemStack,
) {
    if !hybrid_game::book::needs_resolving(stack) {
        return;
    }
    let Some(source) = player_source(&level.entities, global, frame, id, world) else {
        return;
    };
    let env = Env {
        frame,
        level,
        global,
        world,
        others: OtherLevels::none(),
    };
    hybrid_game::book::resolve_for_item(stack, &mut |c| text::resolve(&env, &source, c, None).ok());
}

/// `WrittenBookContent.resolveForItem` with the player's command source.
pub fn resolve_book(
    level: &mut hybrid_game::level::Level,
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    id: EntityId,
    world: WorldId,
    at: BookAt,
) {
    use hybrid_protocol::packets::play::serverbound::Hand;
    let source = match at {
        BookAt::PlacedLectern(pos) => {
            let name = hybrid_protocol::text::Component::text("Lectern");
            CommandSource::new(
                frame.arc(),
                SourceKind::CommandBlock(Arc::new(source::BlockOutput::new(false, name))),
                2,
                world,
                hybrid_base::Vec3::new(
                    f64::from(pos.x) + 0.5,
                    f64::from(pos.y) + 0.5,
                    f64::from(pos.z) + 0.5,
                ),
                (0.0, 0.0),
                None,
            )
        }
        _ => match player_source(&level.entities, global, frame, id, world) {
            Some(source) => source,
            None => return,
        },
    };
    let slot = |level: &hybrid_game::level::Level, hand: Hand| match hand {
        Hand::MainHand => level
            .entities
            .player(id)
            .map_or(0, |p| p.inventory.selected),
        Hand::OffHand => hybrid_game::inventory::OFFHAND,
    };
    let mut stack = match at {
        BookAt::Hand(hand) => {
            let i = slot(level, hand);
            match level.entities.player(id) {
                Some(p) => p.inventory.get(i).clone(),
                None => return,
            }
        }
        BookAt::Lectern(pos) | BookAt::PlacedLectern(pos) => match level.block_entity(pos) {
            Some(hybrid_game::level::BlockEntity::Lectern(l)) => l.book.clone(),
            _ => return,
        },
    };
    // `commands.book-resolution-for-everyone` off: only for the books game masters open or
    // place.
    let may_resolve = global.roster.chat.book_resolution_for_everyone
        || permission_level(global, level.entities.store.get(id).map_or(0, |e| e.uuid())) >= 2;
    if may_resolve && hybrid_game::book::needs_resolving(&stack) {
        let env = Env {
            frame,
            level: &mut *level,
            global,
            world,
            others: OtherLevels::none(),
        };
        hybrid_game::book::resolve_for_item(&mut stack, &mut |c| {
            text::resolve(&env, &source, c, None).ok()
        });
        match at {
            BookAt::Hand(hand) => {
                let i = slot(level, hand);
                if let Some(p) = level.entities.player_mut(id) {
                    p.inventory.set(i, stack);
                }
            }
            BookAt::Lectern(pos) | BookAt::PlacedLectern(pos) => {
                if let Some(hybrid_game::level::BlockEntity::Lectern(l)) =
                    level.block_entity_mut(pos)
                {
                    l.book = stack;
                }
                level.block_entity_changed(pos);
            }
        }
    }
    if let BookAt::Hand(hand) = at
        && let Some(p) = level.entities.player_mut(id)
    {
        // `containerMenu.broadcastChanges()` first: the client opens the resolved book.
        let sink = Arc::clone(&p.connection.sink);
        if p.inventory.container.is_none() {
            p.inventory.broadcast_changes(sink.as_ref());
        }
        sink.send(&hybrid_protocol::packets::play::clientbound::OpenBook { hand });
    }
}

/// The permission level of a player: its operator level or 0.
pub fn permission_level(global: &Parts<'_>, uuid: u128) -> u8 {
    global.roster.access.op_level(uuid).unwrap_or(0)
}

/// The source of a player of this world.
pub fn player_source(
    entities: &Entities,
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    id: EntityId,
    world: WorldId,
) -> Option<CommandSource> {
    let entity = entities.store.get(id)?;
    let player = entities.player(id)?;
    let uuid = entity.uuid();
    let name = player.profile.name.clone();
    let target = select::local(entities, world, id)?;
    Some(CommandSource::new(
        frame.arc(),
        SourceKind::Player {
            uuid,
            name,
            sink: Arc::clone(&player.connection.sink),
        },
        permission_level(global, uuid),
        world,
        entity.pos(),
        (entity.rot().y_rot, entity.rot().x_rot),
        Some(target.source_entity()),
    ))
}

/// The tree packet for a source (`Commands.sendCommands`).
pub fn tree_packet(global: &Parts<'_>, source: &CommandSource) -> Commands {
    Commands(global.systems.commands().to_tree(source))
}

/// Sends a joining player its permission level and command tree.
pub fn send_permissions(
    global: &Parts<'_>,
    sink: &dyn PacketSink,
    entity_id: i32,
    source: &CommandSource,
) {
    sink.send(&permission_event(entity_id, source.level));
    sink.send(&tree_packet(global, source));
}

/// `sendPlayerPermissionLevel` of a player on its way into `world`, before it is in the
/// world's entities (`ServerPlayer.teleport` sends it before the player moves); without
/// `tree` only the operator level (the command tree goes out later).
#[allow(
    clippy::too_many_arguments,
    reason = "the player's parts while it travels"
)]
pub fn send_traveller_permissions(
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    sink: &Arc<dyn hybrid_game::player::PacketSink>,
    entity_id: i32,
    uuid: u128,
    name: String,
    world: WorldId,
    pos: hybrid_base::Vec3,
    rot: (f32, f32),
    tree: bool,
) {
    let source = CommandSource::new(
        frame.arc(),
        SourceKind::Player {
            uuid,
            name,
            sink: Arc::clone(sink),
        },
        permission_level(global, uuid),
        world,
        pos,
        rot,
        None,
    );
    if tree {
        send_permissions(global, sink.as_ref(), entity_id, &source);
    } else {
        sink.send(&permission_event(entity_id, source.level));
    }
}

/// `PlayerList.sendPlayerPermissionLevel` after `op`/`deop`: on the player's world.
pub fn permissions_changed(global: &Parts<'_>, frame: &dyn crate::CommandFrame, uuid: u128) {
    let Some(entry) = global
        .roster
        .players
        .snapshot()
        .into_iter()
        .find(|p| p.uuid.0 == uuid)
    else {
        return;
    };
    sync_rate_exempt(global, uuid, entry.details.as_deref());
    let world = entry.world;
    frame.run_in_world(world, move |w| {
        let frame = w.frame().arc();
        let entities = w.entities();
        let Some(id) = exec::find_player(entities, uuid) else {
            return;
        };
        let (Some(source), Some(entity)) = (
            player_source(entities, &frame.parts(), &*frame, id, w.id()),
            entities.store.get(id),
        ) else {
            return;
        };
        if let SourceKind::Player { sink, .. } = &source.kind {
            send_permissions(
                &frame.parts(),
                sink.as_ref(),
                entity.network_id().0,
                &source,
            );
        }
    });
}

/// Tells the player's connection whether it is exempt from the chat and command volume
/// limits: like Vanilla's spam throttle (`detectRateSpam`), operators are.
pub fn sync_rate_exempt(
    global: &Parts<'_>,
    uuid: u128,
    details: Option<&hybrid_net::ClientDetails>,
) {
    if let Some(details) = details {
        details.set_rate_exempt(global.roster.access.op_level(uuid).is_some());
    }
}

/// Vanilla's two error lines: the message and, for syntax errors, the context with a click
/// that suggests the command again (`Commands.performCommand`). With
/// `commands.joined-parse-error` both go out as one message.
pub fn send_error(source: &CommandSource, global: &Parts<'_>, error: &CommandError, command: &str) {
    send_vanilla_error(source, global, error, command);
    hybrid_help::send_usage_hint(source, global, command);
}

fn send_vanilla_error(
    source: &CommandSource,
    global: &Parts<'_>,
    error: &CommandError,
    command: &str,
) {
    let Some(context) = error.context() else {
        source.send_failure(global, error_message(error));
        return;
    };
    let mut line = Component::empty()
        .color(Color::Named(NamedColor::Gray))
        .click(ClickEvent::SuggestCommand(format!("/{command}")));
    if context.ellipsis {
        line = line.append(Component::text("..."));
    }
    // `MutableComponent.append(String)` leaves out an empty text.
    if !context.before.is_empty() {
        line = line.append(Component::text(context.before));
    }
    if !context.after.is_empty() {
        line = line.append(
            Component::text(context.after)
                .color(Color::Named(NamedColor::Red))
                .underlined(true),
        );
    }
    line = line.append(
        Component::translatable("command.context.here", vec![])
            .color(Color::Named(NamedColor::Red))
            .italic(true),
    );
    if global.roster.chat.joined_parse_error {
        let joined = Component::empty()
            .color(Color::Named(NamedColor::Red))
            .append(error_message(error))
            .append(Component::text("\n"))
            .append(line);
        source.send_failure(global, joined);
    } else {
        source.send_failure(global, error_message(error));
        source.send_failure(global, line);
    }
}

/// A command line that did not parse: Bukkit's `UnknownCommandEvent` first when no command of
/// the tree matched (`unknown`, asked only while a plugin listens), whose message replaces
/// Vanilla's error lines.
fn command_failed(
    source: &CommandSource,
    at: Option<(&hybrid_game::level::Level, WorldId)>,
    global: &Parts<'_>,
    error: &CommandError,
    command: &str,
    unknown: impl FnOnce() -> bool,
) {
    use crate::UnknownCommand as Message;
    let kind = hybrid_abi::events::event::UNKNOWN_COMMAND;
    if !source.frame.wants_event(kind) || !unknown() {
        send_error(source, global, error, command);
        return;
    }
    match source
        .frame
        .unknown_command(at, source.uuid(), command, &error_message(error))
    {
        Message::Vanilla => send_error(source, global, error, command),
        Message::Hidden => {}
        Message::Plugin(message) => source.send_failure(global, *message),
    }
}

/// Bukkit's `ServerCommandEvent` and `RemoteServerCommandEvent` for a command of the console
/// or RCON: the command line that runs, `None` when a plugin cancelled it.
fn server_command_event<'a>(
    frame: &dyn crate::CommandFrame,
    kind: &SourceKind,
    command: &'a str,
) -> Option<std::borrow::Cow<'a, str>> {
    use hybrid_abi::events::command_sender;
    let (sender, address, answer) = match kind {
        SourceKind::Console => (command_sender::CONSOLE, "", 0),
        SourceKind::Rcon(out) => (command_sender::RCON, out.address(), out.id()),
        _ => return Some(std::borrow::Cow::Borrowed(command)),
    };
    frame.server_command(sender, (address, answer), command)
}

/// `handleMessageDecodeFailure`: logged and shown to the sender in red.
pub fn decode_failure(sink: &dyn PacketSink, name: &str, error: ChainError) {
    log::warn!(
        "Failed to update secure chat state for {name}: '{}'",
        error.key()
    );
    sink.send(&SystemChat {
        content: Component::translatable(error.key(), vec![]).color(Color::Named(NamedColor::Red)),
        overlay: false,
    });
}

/// The error message with Vanilla's primitive translation arguments.
pub fn error_message(error: &CommandError) -> Component {
    use hybrid_command::error::Arg as E;
    let args = error
        .args
        .iter()
        .map(|a| match a {
            E::Str(s) => Arg::String(s.clone()),
            E::Int(v) => Arg::Int(*v),
            E::Long(v) => Arg::Long(*v),
            E::Float(v) => Arg::Float(*v),
            E::Double(v) => Arg::Double(*v),
            E::Component(c) => Arg::from((**c).clone()),
        })
        .collect();
    Component::translatable_args(error.key, args)
}

/// Signed arguments of a command, by name (`CommandSigningContext.SignedArguments`).
pub type SignedArguments = HashMap<String, ChatMessage>;

/// A player runs a command line (without the slash): `performUnsignedChatCommand` or
/// `performSignedChatCommand`, then the spam check. Returns a kick reason.
pub fn run_player_command(
    level: &mut hybrid_game::level::Level,
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    id: EntityId,
    world: WorldId,
    command: &str,
    signed: Option<&SignedCommand>,
) -> Option<Component> {
    let ready = match prepare_player_command(level, global, frame, id, world, command, signed) {
        Ok(ready) => ready,
        Err(kick) => return kick.map(|k| *k),
    };
    // The handlers of the command event read the player's world like Paper's (read-only).
    let decision = frame.player_command(level, world, ready.uuid, &ready.name, &ready.command);
    finish_player_command(level, global, frame, id, world, ready, decision)
}

/// A player's command whose signed arguments were checked, before its command event.
#[derive(Debug)]
pub struct ReadyCommand {
    /// The player.
    pub uuid: u128,
    /// Its name.
    pub name: String,
    /// The command line (without the slash).
    pub command: String,
    signed: SignedArguments,
}

/// [`run_player_command`] up to the command event: the signed arguments are checked. `Err`
/// with a kick reason (or none) when the command is refused.
pub fn prepare_player_command(
    level: &mut hybrid_game::level::Level,
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    id: EntityId,
    world: WorldId,
    command: &str,
    signed: Option<&SignedCommand>,
) -> Result<ReadyCommand, Option<Box<Component>>> {
    let entities = &mut level.entities;
    let source = player_source(entities, global, frame, id, world).ok_or(None)?;
    let uuid = source.uuid().ok_or(None)?;
    let name = source.text_name().to_owned();
    let commands = global.systems.commands();
    let parse = commands.parse(command, &source);
    let signable = parse.signable_arguments(&commands);
    let player = entities.player_mut(id).ok_or(None)?;
    let sink = Arc::clone(&player.connection.sink);
    let chain = &mut player.connection.chat.chain;
    let enforce = global.roster.chat.enforce_secure;
    let result = match signed {
        None if enforce && !signable.is_empty() => {
            log::error!(
                "Received unsigned command packet from {name}, but the command requires signable arguments: {command}"
            );
            Err(ChainError::InvalidCommandSignature)
        }
        None => Ok(SignedArguments::new()),
        Some(signed) => collect_signed_arguments(chain, uuid, signed, &signable, enforce, command),
    };
    match result {
        Ok(signed) => Ok(ReadyCommand {
            uuid,
            name,
            command: command.to_owned(),
            signed,
        }),
        Err(e) => {
            if e == ChainError::InvalidCommandSignature {
                sink.send(&SystemChat {
                    content: Component::translatable(e.key(), vec![])
                        .color(Color::Named(NamedColor::Red)),
                    overlay: false,
                });
            } else {
                decode_failure(sink.as_ref(), &name, e);
            }
            Err((global.roster.chat.count_refused_commands)
                .then(|| command_spam(player, global, uuid))
                .flatten()
                .map(Box::new))
        }
    }
}

/// [`run_player_command`] after the command event (`decision`): the player `id` of `world`
/// (where it is now) runs the command or a plugin's replacement. Returns a kick reason.
pub fn finish_player_command(
    level: &mut hybrid_game::level::Level,
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    id: EntityId,
    world: WorldId,
    ready: ReadyCommand,
    decision: hybrid_plugin_host::TextDecision,
) -> Option<Component> {
    let uuid = ready.uuid;
    if decision.cancelled {
        // A cancelled command still counts towards the spam limit.
        return level
            .entities
            .player_mut(id)
            .and_then(|player| command_spam(player, global, uuid));
    }
    let source = player_source(&level.entities, global, frame, id, world)?;
    let commands = global.systems.commands();
    let replaced = decision.text.map(|t| match t {
        hybrid_plugin_host::NewText::Plain(s) | hybrid_plugin_host::NewText::Json(s) => s,
    });
    // A plugin's replacement runs instead of the original (parsed anew, without the
    // original's signatures), so what is logged is what runs.
    let (command, signed_arguments) = match replaced {
        Some(text) if text != ready.command => (text, SignedArguments::new()),
        _ => (ready.command, ready.signed),
    };
    let parse = commands.parse(&command, &source);
    log::info!(
        "{} issued server command: /{}",
        ready.name,
        logged_command(&command)
    );
    let mut env = Env {
        frame,
        level,
        global,
        world,
        others: OtherLevels::none(),
    };
    let unknown = parse.nodes().next().is_none();
    match parse.finish(&commands) {
        Ok(parsed) => {
            let line = engine::Line {
                parsed: Arc::new(parsed),
                signed: Some(Arc::new(signed_arguments)),
                prepared: None,
            };
            run_line(&mut env, line, source);
        }
        Err(e) => {
            let at = Some((&*env.level, world));
            command_failed(&source, at, global, &e, &command, || unknown);
        }
    }
    command_spam(env.level.entities.player_mut(id)?, global, uuid)
}

/// Characters of a command line the log shows.
const LOGGED_COMMAND_CHARS: usize = 1024;

/// A command line as the log shows it: long ones cut, with how much is left out.
fn logged_command(command: &str) -> std::borrow::Cow<'_, str> {
    match command.char_indices().nth(LOGGED_COMMAND_CHARS) {
        None => std::borrow::Cow::Borrowed(command),
        Some((cut, _)) => {
            let rest = command[cut..].chars().count();
            std::borrow::Cow::Owned(format!("{}... ({rest} more characters)", &command[..cut]))
        }
    }
}

/// `detectCommandRateSpam`: the kick reason once a player who is no operator sent commands
/// above `command-spam-threshold-seconds`.
fn command_spam(
    player: &mut hybrid_game::player::PlayerData,
    global: &Parts<'_>,
    uuid: u128,
) -> Option<Component> {
    let spam = &mut player.connection.chat.command_spam;
    spam.increment();
    (!spam.is_under_threshold() && global.roster.access.op_level(uuid).is_none())
        .then(|| Component::translatable("disconnect.spam", vec![]))
}

/// `collectSignedArguments`: every signed argument must be one the command has, and every
/// signable argument must be signed.
fn collect_signed_arguments(
    chain: &mut hybrid_game::player::MessageChain,
    uuid: u128,
    signed: &SignedCommand,
    signable: &[(String, String)],
    enforce: bool,
    command: &str,
) -> Result<SignedArguments, ChainError> {
    let mut out = SignedArguments::new();
    if signed.signatures.is_empty() {
        for (name, value) in signable {
            let message =
                chain.unpack(uuid, None, MessageBody::unsigned(value.clone()), enforce)?;
            out.insert(name.clone(), message);
        }
        return Ok(out);
    }
    let mismatch = || {
        log::error!("Signed command mismatch between server and client ('{command}')");
        ChainError::InvalidCommandSignature
    };
    for argument in &signed.signatures {
        let Some((name, value)) = signable.iter().find(|(n, _)| *n == argument.name) else {
            chain.set_broken();
            return Err(mismatch());
        };
        let body = MessageBody {
            content: value.clone(),
            timestamp: signed.timestamp,
            salt: signed.salt,
            last_seen: signed.last_seen.clone(),
        };
        let message = chain.unpack(uuid, Some(argument.signature.clone()), body, enforce)?;
        out.insert(name.clone(), message);
    }
    if signable.iter().any(|(n, _)| !out.contains_key(n)) {
        return Err(mismatch());
    }
    Ok(out)
}

/// The command of a line as Vanilla's `Commands.performPrefixedCommand` takes it: without one
/// leading `/` and the line break it was read with. Other whitespace stays, so a trailing space
/// is the parse error it is in Vanilla (only function lines are trimmed, by their loader).
pub fn command_text(line: &str) -> &str {
    let line = line.trim_end_matches(['\n', '\r']);
    line.strip_prefix('/').unwrap_or(line)
}

/// A console command, run on the overworld.
/// Runs a command line as the server (permission level 4) at `pos` in the overworld on
/// `level`, outside a running server (parity scenarios): the execution is the console's;
/// a line that does not parse is an error (with `errors_as_feedback` its messages, like on
/// the console). Returns what the console got: `msg <network JSON>` per message and
/// `result <success> <value>` per result, in order.
pub fn run_command_on_level(
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    level: &mut hybrid_game::level::Level,
    pos: hybrid_base::Vec3,
    line: &str,
    errors_as_feedback: bool,
) -> Result<Vec<String>, String> {
    let world = WorldId(0);
    let mut source = CommandSource::new(
        frame.arc(),
        SourceKind::Console,
        4,
        world,
        pos,
        (0.0, 0.0),
        None,
    );
    let feedback = Arc::new(std::sync::Mutex::new(Vec::new()));
    source.feedback = Some(Arc::clone(&feedback));
    source.callback = engine::Callback::Record(Arc::clone(&feedback));
    let command = command_text(line);
    let parsed = match global.systems.commands().parse_command(command, &source) {
        Ok(parsed) => parsed,
        Err(e) if errors_as_feedback => {
            send_error(&source, global, &e, command);
            return Ok(std::mem::take(
                &mut feedback
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            ));
        }
        Err(e) => return Err(format!("`{line}`: {}", error_message(&e).plain())),
    };
    let mut env = Env {
        frame,
        level,
        global,
        world,
        others: OtherLevels::none(),
    };
    run_line(
        &mut env,
        engine::Line {
            parsed: Arc::new(parsed),
            signed: None,
            prepared: None,
        },
        source,
    );
    Ok(std::mem::take(
        &mut feedback
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    ))
}

/// Installs the overworld's command block dispatcher on `level`, outside a running server
/// (parity scenarios).
pub fn install_command_runner(
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    level: &mut hybrid_game::level::Level,
) {
    let _ = global;
    level.set_command_runner(Arc::new(BlockCommands::new(frame, WorldId(0))));
    level.set_loot_access(frame.loot_access());
}

/// A console command on the overworld; `execute in` continues at once in the levels `others`
/// lends (`MinecraftServer.handleConsoleInputs` runs between the ticks with every level).
/// They are taken only while the command runs: its events before (`ServerCommandEvent`,
/// `UnknownCommandEvent`) find the other worlds free.
pub fn run_console_command(
    world: &mut dyn WorldPorts,
    others: &dyn LevelSource,
    global: &Parts<'_>,
    line: &str,
) {
    world.frame().record_command("console", line);
    let pos = global.systems.game.spawn();
    run_server_command_at(world, others, global, line, SourceKind::Console, pos, None);
}

/// An RCON command (`DedicatedServer.runCommand`), run on the overworld with the levels
/// `others` lends ([`run_console_command`]): its feedback goes to `reply`. A command that answers later (`/hybrid` between
/// the ticks or from a thread of its own) still holds its source, as a plugin can
/// ([`answers::Answers::hold`]): `reply` waits for it up to
/// [`RCON_WAIT`] on a thread; what comes after that goes to the log.
pub fn run_rcon_command(
    world: &mut dyn WorldPorts,
    others: &dyn LevelSource,
    global: &Parts<'_>,
    line: &str,
    out: source::RconOutput,
    reply: Box<dyn FnOnce(String) + Send>,
) {
    world.frame().record_command("rcon", line);
    let out = Arc::new(out);
    let pos = global.systems.game.spawn();
    let kind = SourceKind::Rcon(Arc::clone(&out));
    let answers = Arc::clone(&global.systems.answers);
    answers.start(&out);
    run_server_command_at(world, others, global, line, kind, pos, None);
    if Arc::strong_count(&out) == 1 {
        answers.finish(&out);
        reply(out.answer());
        return;
    }
    // Shared with the thread, so that the answer also goes out when it cannot start.
    let slot = Arc::new(std::sync::Mutex::new(Some((out, reply))));
    let in_thread = Arc::clone(&slot);
    let take = |slot: &std::sync::Mutex<Option<_>>| {
        slot.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    };
    let spawned = hybrid_platform::thread::named("RCON answer".to_owned()).spawn(move || {
        let Some((out, reply)) = take(&in_thread) else {
            return;
        };
        let deadline = hybrid_platform::time::now() + RCON_WAIT;
        while Arc::strong_count(&out) > 1 && hybrid_platform::time::now() < deadline {
            hybrid_platform::thread::sleep(std::time::Duration::from_millis(10));
        }
        let unfinished = Arc::strong_count(&out) > 1;
        answers.finish(&out);
        let mut text = out.answer();
        if unfinished {
            text.push_str("\n(continues in the background; the rest goes to the server log)");
        }
        reply(text);
    });
    if let Err(e) = spawned {
        log::warn!("Cannot start the thread of an RCON answer: {e}");
        if let Some((out, reply)) = take(&slot) {
            reply(out.answer());
        }
    }
}

/// How long an RCON answer waits for feedback that comes after the command.
const RCON_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// A command of the console or RCON with the owner permission level whose feedback goes to
/// `buffer`, also when it arrives after the command (`/hybrid` answers between the ticks).
#[cfg(feature = "test-support")]
pub fn run_collected(
    world: &mut dyn WorldPorts,
    global: &Parts<'_>,
    line: &str,
    buffer: &Arc<source::RconOutput>,
) {
    run_server_command(world, global, line, SourceKind::Rcon(Arc::clone(buffer)));
}

#[cfg(feature = "test-support")]
fn run_server_command(
    world: &mut dyn WorldPorts,
    global: &Parts<'_>,
    line: &str,
    kind: SourceKind,
) {
    let pos = global.systems.game.spawn();
    run_server_command_at(world, &NoOtherLevels, global, line, kind, pos, None);
}

/// A server command as the console at `pos` of the world (parity scenarios run theirs at the
/// origin, like the Vanilla recorder).
#[cfg(feature = "test-support")]
pub fn run_console_command_at(
    world: &mut dyn WorldPorts,
    others: &dyn LevelSource,
    global: &Parts<'_>,
    line: &str,
    pos: hybrid_base::Vec3,
    feedback: Arc<std::sync::Mutex<Vec<String>>>,
) {
    run_server_command_at(
        world,
        others,
        global,
        line,
        SourceKind::Console,
        pos,
        Some(feedback),
    );
}

fn run_server_command_at(
    world: &mut dyn WorldPorts,
    others: &dyn LevelSource,
    global: &Parts<'_>,
    line: &str,
    kind: SourceKind,
    pos: hybrid_base::Vec3,
    feedback: Option<Arc<std::sync::Mutex<Vec<String>>>>,
) {
    let command = command_text(line);
    if command.is_empty() {
        return;
    }
    let mut fired = None;
    world.idle(&mut |frame| fired = Some(server_command_event(frame, &kind, command)));
    let Some(command) = fired.flatten() else {
        return;
    };
    let command = command.as_ref();
    let level = match &kind {
        SourceKind::Rcon(out) => out.level(),
        _ => 4,
    };
    let mut source = CommandSource::new(
        world.frame().arc(),
        kind,
        level,
        world.id(),
        pos,
        (0.0, 0.0),
        None,
    );
    source.feedback = feedback;
    if let Some(out) = &source.feedback {
        source.callback = engine::Callback::Record(Arc::clone(out));
    }
    match global.systems.commands().parse_command(command, &source) {
        Ok(parsed) => {
            let line = engine::Line {
                parsed: Arc::new(parsed),
                signed: None,
                prepared: None,
            };
            let id = world.id();
            let mut run = Some((line, source));
            others.with_levels(&mut |others| {
                let Some((line, source)) = run.take() else {
                    return;
                };
                let (level, frame) = world.level_and_frame();
                let mut env = Env {
                    frame,
                    level,
                    global,
                    world: id,
                    others,
                };
                run_line(&mut env, line, source);
            });
            world.pair_added();
        }
        Err(e) => {
            if matches!(source.kind, SourceKind::Console | SourceKind::Rcon(_)) {
                // `Commands.performCommand`: both lines as failures of the source (the console
                // logs them translated, like `MinecraftServer.sendSystemMessage`).
                let unknown = || {
                    global
                        .systems
                        .commands()
                        .parse(command, &source)
                        .nodes()
                        .next()
                        .is_none()
                };
                let at = Some((world.level(), world.id()));
                command_failed(&source, at, global, &e, command, unknown);
                return;
            }
            log::warn!("{}", world.frame().console_text(&error_message(&e)));
            if let Some(context) = e.context() {
                log::warn!(
                    "{}{}{}<--[HERE]",
                    if context.ellipsis { "..." } else { "" },
                    context.before,
                    context.after
                );
            }
        }
    }
}

/// Tab completion of the server console: the start (byte offset in `input`, the command without
/// a slash) of the range the suggestions replace, and their texts. The same tree and providers
/// as for players (native plugins and the Open Bukkit Layer included), from the console's level 4.
pub fn console_suggestions(
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    input: &str,
) -> (usize, Vec<String>) {
    suggestions_at(global, frame, input, 4)
}

/// [`console_suggestions`] at the permission `level` (the control socket's `admin` source sees
/// the blocked commands).
pub fn suggestions_at(
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    input: &str,
    level: u8,
) -> (usize, Vec<String>) {
    let pos = global.systems.game.spawn();
    let source = CommandSource::new(
        frame.arc(),
        SourceKind::Console,
        level,
        WorldId(0),
        pos,
        (0.0, 0.0),
        None,
    );
    let commands = global.systems.commands();
    let max = commands.limits().max_suggestions;
    let suggestions = commands.suggest(input, &source);
    let texts = suggestions.list.into_iter().take(max).map(|s| s.text);
    (suggestions.start, texts.collect())
}

impl std::fmt::Debug for LentLevels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LentLevels").finish_non_exhaustive()
    }
}
