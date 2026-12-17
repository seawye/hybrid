//! `/world` and `/lobby` of a session and an admin's `/world follow`.

use std::sync::Arc;

use hybrid_protocol::packets::play;
use hybrid_protocol::text::NamedColor;

use super::{Kind, Phase, Session};
use crate::client::End;
use crate::worlds;

impl Session {
    /// `/world` and `/lobby` (`world` false).
    pub(super) fn world_command(&mut self, world: bool, args: &[&str]) -> Result<(), End> {
        let Some(worlds) = self.shared.worlds.clone() else {
            return Ok(());
        };
        if self.shared.handover.busy() {
            // The new proxy process owns the worlds now.
            return self.message(
                "The server is being updated: reconnect to use this command.".to_owned(),
                NamedColor::Gray,
            );
        }
        let player = Arc::clone(&self.player);
        let server = self.backend.as_ref().map(|b| Arc::clone(&b.name));
        let me = worlds::Me {
            id: player.profile.id,
            name: &player.profile.name,
            server: server.as_deref(),
            admin: self
                .shared
                .is_admin(player.profile.id, &player.profile.name),
        };
        let (target, notice, follow) = match worlds::command(&self.shared, &worlds, me, world, args)
        {
            worlds::Outcome::Reply(line) => return self.chat(*line),
            worlds::Outcome::Go(target, notice) => (target, notice, None),
            worlds::Outcome::Follow(target, who) if server.as_ref() == Some(&target) => {
                return self.follow_now(&who);
            }
            worlds::Outcome::Follow(target, who) => (target, None, Some(who)),
        };
        if self.pending.is_some() || self.phase != Phase::Play {
            return self.message(
                "You are already connecting to a server.".to_owned(),
                NamedColor::Red,
            );
        }
        let going = match &follow {
            Some(who) => format!("Following {who}..."),
            None => "Taking you to the world...".to_owned(),
        };
        if world {
            self.message(going, NamedColor::Gray)?;
        }
        if let Some(notice) = notice {
            self.chat(*notice)?;
        }
        self.follow = follow.map(|who| (Arc::clone(&target), who));
        if !self.start(target, Kind::Switch) {
            self.follow = None;
            return self.message(
                "That world cannot be reached right now.".to_owned(),
                NamedColor::Red,
            );
        }
        Ok(())
    }

    /// An admin's `/world follow` on the server the player is on: watches as a spectator from
    /// the player's place (the server's own commands, which an admin may use).
    pub(super) fn follow_now(&mut self, who: &str) -> Result<(), End> {
        if let Some(b) = self.backend.as_mut() {
            for command in ["gamemode spectator".to_owned(), format!("tp {who}")] {
                b.tx.send(&play::serverbound::ChatCommand { command })?;
            }
        }
        Ok(())
    }
}
