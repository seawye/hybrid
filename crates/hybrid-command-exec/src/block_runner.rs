//! Command blocks and command block minecarts: the game crate's command runner of one world
//! (`BaseCommandBlock.performCommand`).

use std::sync::Arc;

use super::{
    CommandSource, Env, LentLevels, SourceKind, engine, functions, run_line, select, send_error,
    source, text,
};
use crate::WorldId;

/// The dispatcher of one world's command blocks and command block minecarts
/// (`BaseCommandBlock.performCommand`).
#[derive(Debug)]
pub struct BlockCommands {
    frame: std::sync::Weak<dyn crate::CommandFrame>,
    world: WorldId,
    lent: Arc<LentLevels>,
}

impl BlockCommands {
    pub fn new(frame: &dyn crate::CommandFrame, world: WorldId) -> Self {
        Self {
            frame: Arc::downgrade(&frame.arc()),
            world,
            lent: Arc::default(),
        }
    }

    /// Where the world lends the other worlds' levels to its command blocks.
    pub fn lent(&self) -> Arc<LentLevels> {
        Arc::clone(&self.lent)
    }
}

impl BlockCommands {
    /// Runs `f` with a sign's command source at `pos` (`createCommandSourceStack(null, level,
    /// pos)`: "Sign", game master permissions, no entity); `None` once the server is gone.
    fn as_sign<R>(
        &self,
        level: &mut hybrid_game::level::Level,
        pos: hybrid_base::Vec3,
        f: impl FnOnce(&Env<'_>, &CommandSource) -> R,
    ) -> Option<R> {
        let frame = self.frame.upgrade()?;
        let global = frame.parts();
        let name = hybrid_protocol::text::Component::text("Sign");
        let source = CommandSource::new(
            Arc::clone(&frame),
            SourceKind::CommandBlock(Arc::new(source::BlockOutput::new(false, name))),
            crate::syntax::level::GAMEMASTERS,
            self.world,
            pos,
            (0.0, 0.0),
            None,
        );
        let lent = self.lent.hold();
        let env = Env {
            frame: &*frame,
            level,
            global: &global,
            world: self.world,
            others: lent
                .iter()
                .flat_map(|slot| slot.iter())
                .map(|l| {
                    // SAFETY: as in `run`: the slot holds a level only inside
                    // `LentLevels::with`, which has the exclusive borrow of it and empties the
                    // slot under the lock before it returns; `env` is dropped before `lent`.
                    l.as_ref().map(|l| unsafe { &mut *l.0.as_ptr() })
                })
                .collect(),
        };
        let result = f(&env, &source);
        drop(env);
        drop(lent);
        Some(result)
    }
}

impl hybrid_game::block::CommandRunner for BlockCommands {
    fn run(
        &self,
        level: &mut hybrid_game::level::Level,
        run: &hybrid_game::block::CommandRun<'_>,
    ) -> hybrid_game::block::CommandOutcome {
        let Some(frame) = self.frame.upgrade() else {
            return hybrid_game::block::CommandOutcome::default();
        };
        let global = frame.parts();
        let output = Arc::new(source::BlockOutput::new(run.track_output, run.name.clone()));
        let entity = run
            .entity
            .and_then(|id| select::local(&level.entities, self.world, id))
            .map(|t| t.source_entity());
        let successes = Arc::new(std::sync::atomic::AtomicI32::new(0));
        let source = CommandSource::new(
            Arc::clone(&frame),
            SourceKind::CommandBlock(Arc::clone(&output)),
            2,
            self.world,
            run.pos,
            run.rot,
            entity,
        )
        .with_callback(engine::Callback::Count(Arc::clone(&successes)));
        // `performPrefixedCommand`: one leading `/` is optional.
        let command = run.command.strip_prefix('/').unwrap_or(run.command);
        // Held while the command runs: nothing else reaches the levels meanwhile, and the
        // lender waits for the command before it takes them back.
        let lent = self.lent.hold();
        let mut env = Env {
            frame: &*frame,
            level,
            global: &global,
            world: self.world,
            others: lent
                .iter()
                .flat_map(|slot| slot.iter())
                .map(|l| {
                    // SAFETY: the slot holds a level only inside `LentLevels::with`, which
                    // has the exclusive borrow of it and empties the slot under the lock
                    // before it returns, so the pointer is valid while `lent` is held; `env`
                    // is dropped before `lent`, and holding the lock makes this the only
                    // reference made of it.
                    l.as_ref().map(|l| unsafe { &mut *l.0.as_ptr() })
                })
                .collect(),
        };
        match global.systems.commands().parse_command(command, &source) {
            Ok(parsed) => run_line(
                &mut env,
                engine::Line {
                    parsed: Arc::new(parsed),
                    signed: None,
                    prepared: None,
                },
                source,
            ),
            Err(e) => send_error(&source, &global, &e, command),
        }
        drop(env);
        drop(lent);
        hybrid_game::block::CommandOutcome {
            successes: successes.load(std::sync::atomic::Ordering::Relaxed),
            last_message: output.take(),
        }
    }

    fn resolve(
        &self,
        level: &mut hybrid_game::level::Level,
        component: &hybrid_protocol::text::Component,
        pos: hybrid_base::Vec3,
    ) -> Option<hybrid_protocol::text::Component> {
        self.as_sign(level, pos, |env, source| {
            text::resolve(env, source, component, None).ok()
        })
        .flatten()
    }

    fn resolve_twice(
        &self,
        level: &mut hybrid_game::level::Level,
        component: &hybrid_protocol::text::Component,
        pos: hybrid_base::Vec3,
    ) -> (
        Option<hybrid_protocol::text::Component>,
        Option<hybrid_protocol::text::Component>,
    ) {
        if text::is_static(component) {
            // Resolving gives it back as it is.
            return (Some(component.clone()), Some(component.clone()));
        }
        self.as_sign(level, pos, |env, source| {
            let (first, varies) = text::resolve_once(env, source, component, None);
            let first = first.ok();
            // Nothing changes between the two: the same pure resolution gives the same.
            let second = match &first {
                Some(c) if !varies => Some(c.clone()),
                _ => text::resolve(env, source, component, None).ok(),
            };
            (first, second)
        })
        .unwrap_or((None, None))
    }

    fn run_function(
        &self,
        level: &mut hybrid_game::level::Level,
        id: &str,
        entity: hybrid_world::entity::EntityId,
        pos: hybrid_base::Vec3,
        rot: (f32, f32),
    ) -> bool {
        let Some(frame) = self.frame.upgrade() else {
            return false;
        };
        let global = frame.parts();
        let Some(function) = global.systems.game.functions().get(id).cloned() else {
            log::error!("Enchantment run_function effect failed for non-existent function {id}");
            return false;
        };
        // `createCommandSourceStack().withPermission(GAMEMASTER).withSuppressedOutput()
        // .withEntity(entity).withLevel(level).withPosition(pos).withRotation(rot)`.
        let entity = select::local(&level.entities, self.world, entity).map(|t| t.source_entity());
        let mut source = CommandSource::new(
            Arc::clone(&frame),
            SourceKind::Server,
            crate::syntax::level::GAMEMASTERS,
            self.world,
            pos,
            rot,
            entity,
        );
        source.silent = true;
        let lent = self.lent.hold();
        let mut env = Env {
            frame: &*frame,
            level,
            global: &global,
            world: self.world,
            others: lent
                .iter()
                .flat_map(|slot| slot.iter())
                .map(|l| {
                    // SAFETY: as in `run`: the slot holds a level only inside
                    // `LentLevels::with`, which has the exclusive borrow of it and empties the
                    // slot under the lock before it returns; `env` is dropped before `lent`.
                    l.as_ref().map(|l| unsafe { &mut *l.0.as_ptr() })
                })
                .collect(),
        };
        functions::run_function(&function, &source, &mut env);
        drop(env);
        drop(lent);
        true
    }
}
