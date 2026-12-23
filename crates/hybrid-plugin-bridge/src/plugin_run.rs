//! A command line a plugin runs now in its context (`hybrid.commands.run`, Paper's
//! `dispatchCommand`): the source of its sender, the result through the source's callback.

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};

use hybrid_protocol::text::Component;

use hybrid_command_exec::engine::{self, Accumulator, Callback};
use hybrid_command_exec::{CommandSource, Env, SourceKind, select, send_error};

use crate::{PluginFrame, PluginPorts};

/// How deep commands a plugin runs from inside a running command nest.
const MAX_DEPTH: u32 = 16;

thread_local! {
    /// The plugin command runs this thread is inside of.
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// Who runs the line.
#[derive(Clone, Copy, Debug)]
pub enum Sender {
    /// The console: level 4 at the world spawn.
    Console,
    /// The remote console with this answer ([`hybrid_command_exec::answers`]): as the
    /// console, its feedback joins the answer (lost when no command runs there any more).
    Remote(u64),
    /// A player of the world, with its own level.
    Player(u128),
    /// Another entity of the world: level 0, no feedback.
    Entity(u128),
    /// A command block at a position: level 2.
    Block(hybrid_base::Vec3),
}

/// How a line ended.
#[derive(Clone, Copy, Debug, Default)]
pub struct Outcome {
    /// The first word names a command the sender may use.
    pub known: bool,
    /// The line parsed (and ran).
    pub parsed: bool,
    /// The successful results.
    pub successes: i32,
    /// The sum of the result values.
    pub result: i32,
}

/// Why a line did not run.
#[derive(Debug)]
pub enum Refused {
    /// The sender is not in the world.
    NoSender,
    /// Nested deeper than [`MAX_DEPTH`].
    TooDeep,
}

/// Runs `line` now on `world` as `sender`, with no other world at hand: what `execute in`
/// sends elsewhere continues on that world later.
pub fn run(
    world: &mut dyn PluginPorts,
    global: &dyn PluginFrame,
    sender: Sender,
    line: &str,
) -> Result<Outcome, Refused> {
    let depth = DEPTH.get();
    if depth >= MAX_DEPTH {
        return Err(Refused::TooDeep);
    }
    // Paper's commands exist as soon as a plugin registers them: trees added since the tick
    // began join the tree now.
    add_late_plugin_commands(global);
    let source = source(&*world, global, sender).ok_or(Refused::NoSender)?;
    DEPTH.set(depth + 1);
    let outcome = run_as(world, global, &source, line);
    DEPTH.set(depth);
    Ok(outcome)
}

/// Adds the command trees plugins registered since the last call and sends every player its
/// tree again; under the tree's lock, so concurrent callers add each tree once.
pub fn add_late_plugin_commands(global: &dyn PluginFrame) {
    if !global.plugin().plugins.late_commands_pending() {
        return;
    }
    {
        let mut tree = global
            .parts()
            .systems
            .commands
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(late) = global.plugin().plugins.late_command_trees() else {
            return;
        };
        let mut next = (**tree).clone();
        crate::command_tree::register(
            &mut next,
            &late,
            hybrid_command_exec::syntax::CommandId::Plugin,
        );
        *tree = Arc::new(next);
    }
    for player in global.parts().roster.players.snapshot() {
        hybrid_command_exec::permissions_changed(&global.parts(), global, player.uuid.0);
    }
}

fn source(
    world: &dyn PluginPorts,
    global: &dyn PluginFrame,
    sender: Sender,
) -> Option<CommandSource> {
    let id = world.id();
    let entities = world.entities();
    let at_entity = |uuid: u128| {
        let entity = entities.store.by_uuid(uuid)?;
        let e = entities.store.get(entity)?;
        let target = select::local(entities, id, entity)?;
        Some((
            e.pos(),
            (e.rot().y_rot, e.rot().x_rot),
            target.source_entity(),
        ))
    };
    match sender {
        Sender::Console | Sender::Remote(_) => {
            let (kind, level) = match sender {
                Sender::Remote(answer) => {
                    let out = global.parts().systems.answers.running(answer);
                    let out = out.unwrap_or_default();
                    let level = out.level();
                    (SourceKind::Rcon(out), level)
                }
                _ => (SourceKind::Console, 4),
            };
            Some(CommandSource::new(
                global.plugin_arc(),
                kind,
                level,
                id,
                global.parts().systems.game.spawn(),
                (0.0, 0.0),
                None,
            ))
        }
        Sender::Player(uuid) => hybrid_command_exec::player_source(
            entities,
            &global.parts(),
            global,
            entities.store.by_uuid(uuid)?,
            id,
        ),
        Sender::Entity(uuid) => {
            let (pos, rot, entity) = at_entity(uuid)?;
            Some(CommandSource::new(
                global.plugin_arc(),
                SourceKind::Server,
                0,
                id,
                pos,
                rot,
                Some(entity),
            ))
        }
        Sender::Block(pos) => Some(CommandSource::new(
            global.plugin_arc(),
            SourceKind::CommandBlock(Arc::new(hybrid_command_exec::source::BlockOutput::new(
                false,
                Component::text("@"),
            ))),
            hybrid_command_exec::syntax::level::GAMEMASTERS,
            id,
            pos,
            (0.0, 0.0),
            None,
        )),
    }
}

fn run_as(
    world: &mut dyn PluginPorts,
    global: &dyn PluginFrame,
    source: &CommandSource,
    line: &str,
) -> Outcome {
    let command = line.trim();
    let command = command.strip_prefix('/').unwrap_or(command);
    let mut outcome = Outcome::default();
    if command.is_empty() {
        return outcome;
    }
    let commands = global.parts().systems.commands();
    let parsed = match commands.parse_command(command, source) {
        Ok(parsed) => parsed,
        Err(e) => {
            outcome.known = commands.parse(command, source).nodes().next().is_some();
            send_error(source, &global.parts(), &e, command);
            return outcome;
        }
    };
    outcome.known = true;
    outcome.parsed = true;
    let successes = Arc::new(AtomicI32::new(0));
    let sum = Arc::new(Accumulator::default());
    let callback = Callback::chain(
        &Callback::Count(Arc::clone(&successes)),
        &Callback::Accumulate(Arc::clone(&sum)),
    );
    let source = source.with_callback(Callback::chain(&source.callback, &callback));
    let id = world.id();
    let (level, frame) = world.level_and_frame();
    let mut env = Env {
        frame,
        level,
        global: &global.parts(),
        world: id,
        others: hybrid_command_exec::OtherLevels::none(),
    };
    let mut engine = hybrid_command_exec::functions::new_engine(&global.parts(), source.world);
    let line = engine::Line {
        parsed: Arc::new(parsed),
        signed: None,
        prepared: None,
    };
    engine.queue_command(line, source, Callback::Empty);
    engine.run(&mut env);
    outcome.successes = successes.load(Ordering::Relaxed);
    outcome.result = sum.sum();
    outcome
}
