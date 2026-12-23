//! `hybrid.commands` for plugins: console commands and command trees of players.

use hybrid_abi::commands::{CommandResult, Sender, ServerCommand, sender};
use hybrid_abi::{Str, Uuid, WorldHandle};
use hybrid_plugin_host::api::{Caller, CommandsGlobal, CommandsWrite, Error, Result};

use hybrid_command_exec::source::AnswerError;

use super::{LevelView, PluginWorld, Services};
use crate::plugin_run::{self, Refused};

impl CommandsGlobal for Services {
    fn run_console(&self, caller: &Caller<'_>, line: &str) -> Result<()> {
        let frame = self.live()?;
        log::debug!("[{}] runs the console command: {line}", caller.id());
        if frame.console(line.to_owned()) {
            Ok(())
        } else {
            Err(Error::wrong_phase())
        }
    }

    fn update(&self, _caller: &Caller<'_>, player: Uuid) -> Result<()> {
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        let player = player.to_u128();
        if global
            .parts()
            .roster
            .players
            .connection(crate::player_list::Uuid(player))
            .is_none()
        {
            return Err(Error::not_found("the player is offline"));
        }
        hybrid_command_exec::permissions_changed(&global.parts(), &*self.live()?, player);
        Ok(())
    }

    fn grant(
        &self,
        caller: &Caller<'_>,
        player: Uuid,
        node: &str,
        value: bool,
        ticks: u32,
    ) -> Result<u64> {
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        global
            .plugin()
            .plugins
            .check_permission_node(caller, node)?;
        global.plugin().plugins.check_grants(caller)?;
        super::permission_grants::grant(&*global, caller.id(), player, node, value, ticks)
    }

    fn revoke(&self, caller: &Caller<'_>, grant: u64) -> Result<()> {
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        super::permission_grants::revoke(&*global, caller.id(), grant)
    }

    fn server_commands(
        &self,
        _caller: &Caller<'_>,
        out: &mut dyn FnMut(&ServerCommand),
    ) -> Result<()> {
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        let commands = global.parts().systems.commands();
        let root = commands
            .node(hybrid_command_exec::CommandDispatcher::ROOT)
            .ok_or_else(Error::wrong_phase)?;
        for node in root.children.iter().filter_map(|id| commands.node(*id)) {
            out(&ServerCommand {
                size: hybrid_abi::size_of::<ServerCommand>(),
                name: Str::new(node.name()),
                permission: Str::new(node.requirement.permission.unwrap_or("")),
                level: u32::from(node.requirement.level),
                alias: u32::from(node.redirect.is_some()),
            });
        }
        Ok(())
    }

    fn storage(&self, _caller: &Caller<'_>, id: &str) -> Result<Vec<u8>> {
        let id = storage_id(id)?;
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        let data = global.parts().systems.game.storage().get(&id).cloned();
        let mut out = Vec::new();
        hybrid_nbt::write::write_named("", &data.unwrap_or_default(), &mut out)
            .map_err(|_| Error::code(hybrid_abi::status::ERROR))?;
        Ok(out)
    }

    fn set_storage(&self, caller: &Caller<'_>, id: &str, mut nbt: &[u8]) -> Result<()> {
        let id = storage_id(id)?;
        let mut data =
            hybrid_nbt::read::read_named(&mut nbt, &mut hybrid_nbt::read::Budget::file())
                .map_err(|_| Error::invalid("the data is no NBT compound"))?;
        // A command storage never holds a `-0.0` (see `hybrid_command_exec::data::take`).
        data.positive_zeros();
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        log::debug!("[{}] sets the command storage {id}", caller.id());
        global.parts().systems.game.storage().set(&id, data);
        Ok(())
    }

    fn storage_keys(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&Str)) -> Result<()> {
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        // Copied before the plugin's sink runs: it may call back into the storage.
        let ids: Vec<String> = global
            .parts()
            .systems
            .game
            .storage()
            .keys()
            .cloned()
            .collect();
        for id in &ids {
            out(&Str::new(id));
        }
        Ok(())
    }

    fn answer(&self, _caller: &Caller<'_>, answer: u64, text: &str) -> Result<()> {
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        let answers = &global.parts().systems.answers;
        answers.append(answer, text).map_err(answer_error)
    }

    fn hold_answer(&self, caller: &Caller<'_>, answer: u64) -> Result<u64> {
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        let answers = &global.parts().systems.answers;
        answers.hold(answer, caller.id()).map_err(answer_error)
    }

    fn release_answer(&self, caller: &Caller<'_>, hold: u64) -> Result<()> {
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        if global.parts().systems.answers.release(hold, caller.id()) {
            Ok(())
        } else {
            Err(Error::not_found("no such hold of the plugin"))
        }
    }
}

fn answer_error(e: AnswerError) -> Error {
    match e {
        AnswerError::Gone => Error::not_found("no remote command runs there"),
        AnswerError::Limit => Error::code(hybrid_abi::status::LIMIT),
    }
}

/// The part of a [`Sender`] every plugin sends: before 1.9 the record ends before `answer`.
const SENDER_SIZE: usize = std::mem::offset_of!(Sender, answer);

/// The remote console `from` names.
fn sender_answer(from: &Sender) -> Option<u64> {
    if (from.size as usize) < SENDER_SIZE.saturating_add(size_of::<u64>()) {
        return None;
    }
    Some(from.answer).filter(|answer| *answer != 0)
}

/// A command storage id in its full form (`minecraft:` when it has no namespace).
fn storage_id(id: &str) -> Result<String> {
    hybrid_command::values::normalize_identifier(id)
        .ok_or_else(|| Error::invalid("the id is no resource location"))
}

impl CommandsWrite for PluginWorld<'_> {
    fn run(&mut self, _world: WorldHandle, from: &Sender, line: &str) -> Result<CommandResult> {
        if (from.size as usize) < SENDER_SIZE {
            return Err(Error::invalid("the sender record is too short"));
        }
        let who = match from.kind {
            sender::CONSOLE => match sender_answer(from) {
                Some(answer) => plugin_run::Sender::Remote(answer),
                None => plugin_run::Sender::Console,
            },
            sender::PLAYER => plugin_run::Sender::Player(from.entity.to_u128()),
            sender::ENTITY => plugin_run::Sender::Entity(from.entity.to_u128()),
            sender::COMMAND_BLOCK => plugin_run::Sender::Block(hybrid_base::Vec3::new(
                from.pos.x, from.pos.y, from.pos.z,
            )),
            _ => return Err(Error::invalid("unknown sender kind")),
        };
        match plugin_run::run(self.0, self.1, who, line) {
            Ok(o) => Ok(CommandResult {
                known: u32::from(o.known),
                parsed: u32::from(o.parsed),
                successes: o.successes,
                result: o.result,
            }),
            Err(Refused::NoSender) => Err(Error::not_found("the sender is not in the world")),
            Err(Refused::TooDeep) => Err(Error::new(
                hybrid_abi::status::ERROR,
                "commands run from commands nest too deep",
            )),
        }
    }
}

impl CommandsWrite for LevelView<'_> {
    fn run(&mut self, _world: WorldHandle, from: &Sender, line: &str) -> Result<CommandResult> {
        use hybrid_command_exec::{
            CommandSource, Env, SourceKind, dispatch, permission_level, select, syntax::CommandId,
        };
        if (from.size as usize) < SENDER_SIZE || from.kind != sender::PLAYER {
            return Err(Error::wrong_owner());
        }
        let uuid = from.entity.to_u128();
        let mode = super::ReadWorld::lent_attributes(self, uuid)
            .ok_or_else(Error::wrong_owner)?
            .game_mode;
        let (level, world, frame) = self.packet_level()?;
        let parts = frame.parts();
        let (name, sink) = parts
            .roster
            .players
            .with(crate::player_list::Uuid(uuid), |entry| {
                (entry.name.clone(), entry.sink.clone())
            })
            .ok_or_else(Error::wrong_owner)?;
        let id = level
            .entities
            .player_by_uuid(uuid)
            .ok_or_else(Error::wrong_owner)?;
        let mut target =
            select::local(&level.entities, world, id).ok_or_else(Error::wrong_owner)?;
        target.name.clone_from(&name);
        target.game_mode = mode;
        let (pos, yaw, pitch) = target.place.ok_or_else(Error::wrong_owner)?;
        let source = CommandSource::new(
            frame.plugin_arc(),
            SourceKind::Player { uuid, name, sink },
            permission_level(&parts, uuid),
            world,
            pos,
            (yaw, pitch),
            Some(target.source_entity()),
        );
        let command = line.trim();
        let command = command.strip_prefix('/').unwrap_or(command);
        let parsed = parts
            .systems
            .commands()
            .parse_command(command, &source)
            .map_err(|_| Error::invalid("invalid player command"))?;
        // A namespaced alias redirects without changing the source. Reject
        // execution modifiers and selectors that need the borrowed player store.
        if parsed
            .stages
            .iter()
            .any(|stage| stage.modifier.is_some() || stage.forks)
            || !matches!(parsed.command, CommandId::Tag(_))
            || !parsed
                .args
                .selector("targets")
                .is_some_and(|s| s.current_entity && s.level.is_none() && s.filters.is_empty())
        {
            return Err(Error::wrong_owner());
        }
        let mut env = Env {
            level,
            world,
            frame,
            global: &parts,
            others: hybrid_command_exec::OtherLevels::none(),
        };
        match dispatch::execute(
            &source,
            &mut env,
            &parsed,
            &hybrid_command_exec::SignedArguments::new(),
        ) {
            Ok(result) => Ok(CommandResult {
                known: 1,
                parsed: 1,
                successes: 1,
                result,
            }),
            Err(e) => {
                hybrid_command_exec::send_error(&source, &parts, &e, command);
                Ok(CommandResult {
                    known: 1,
                    parsed: 1,
                    successes: 0,
                    result: 0,
                })
            }
        }
    }
}
