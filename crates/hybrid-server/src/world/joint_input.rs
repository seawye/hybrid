//! A world's side of the server's part of the joint input phase (`server/joint_input.rs`):
//! the steps of a player's input before and after its plugin event, on the world the player
//! is in at that moment.

use std::sync::Arc;

use hybrid_protocol::text::Component;

use super::ServerWorld;
use crate::global::Global;
use crate::players::{JointInput, Leave, Leaving};

impl ServerWorld {
    /// Only the chat portion of `handle_packets_between_ticks`. Running a full input
    /// phase per command would also advance movement and action budgets.
    pub(crate) fn command_input(&mut self, global: &Global, uuid: u128) {
        let Some(id) = self.level.entities.player_by_uuid(uuid) else {
            return;
        };
        let Some(player) = self.level.entities.player_mut(id) else {
            return;
        };
        player.connection.chat_between_ticks(
            crate::players::PACKETS_PER_TICK,
            hybrid_game::player::ChatContext {
                uuid,
                name: &player.profile.name,
                settings: &global.roster.chat,
            },
        );
    }

    /// The next input the world queued for the server's part of the joint input phase.
    pub(crate) fn take_joint(&mut self) -> Option<JointInput> {
        self.players.take_joint()
    }

    /// Whether the player `uuid` is in this world.
    pub(crate) fn holds_player(&self, uuid: u128) -> bool {
        self.level.entities.player_by_uuid(uuid).is_some()
    }

    /// The next chat request of the player `uuid` ([`crate::chat::next_joint_request`]).
    pub(crate) fn joint_request(
        &mut self,
        global: &Global,
        uuid: u128,
    ) -> Option<crate::chat::JointRequest> {
        let id = self.level.entities.player_by_uuid(uuid)?;
        let frame = Arc::clone(&self.frame);
        crate::chat::next_joint_request(&mut self.level, global, &frame, (id, self.id))
    }

    /// A chat message of the player `uuid` was delivered: its spam limit.
    pub(crate) fn chat_spam(&mut self, global: &Global, uuid: u128) -> Option<Component> {
        let id = self.level.entities.player_by_uuid(uuid)?;
        crate::chat::chat_spam(&mut self.level, global, id, uuid)
    }

    /// A command after its event, run by its player here.
    pub(crate) fn finish_command(
        &mut self,
        global: &Global,
        ready: hybrid_command_exec::ReadyCommand,
        decision: hybrid_plugin_host::TextDecision,
    ) -> Option<Component> {
        let id = self.level.entities.player_by_uuid(ready.uuid)?;
        let frame = Arc::clone(&self.frame);
        hybrid_command_exec::finish_player_command(
            &mut self.level,
            &global.parts(),
            &*frame,
            id,
            self.id,
            ready,
            decision,
        )
    }

    /// The player `uuid` leaves: up to its quit event.
    pub(crate) fn leave_start(
        &mut self,
        global: &Global,
        uuid: u128,
        how: Leave,
    ) -> Option<Leaving> {
        let id = self.level.entities.player_by_uuid(uuid)?;
        self.players.leave_start(&mut self.level, global, id, how)
    }

    /// The player leaves after its quit event: saved and removed here.
    pub(crate) fn leave_end(
        &mut self,
        global: &Global,
        leaving: Leaving,
        message: Option<Component>,
    ) {
        let Some(id) = self.level.entities.player_by_uuid(leaving.uuid) else {
            return;
        };
        let frame = Arc::clone(&self.frame);
        self.players
            .leave_end(&mut self.level, global, &frame, id, leaving, message);
    }
}

/// Whether this tick handles the players' input in the joint input phase (`server/input.rs`):
/// while plugins listen to the input's events, and for chat messages, commands and plugin
/// messages only while one waits for it. Decided once per tick by the server thread before the
/// worlds tick.
pub(crate) fn decide_shared_input(global: &Global) -> bool {
    use hybrid_abi::events::event;
    use std::sync::atomic::Ordering;
    let plugins = &global.plugin.plugins;
    let joint = listens_to_input(global)
        || ([
            event::PLAYER_CHAT,
            event::PLAYER_COMMAND,
            event::PLAYER_PLUGIN_MESSAGE,
        ]
        .into_iter()
        .any(|kind| plugins.wants(kind))
            && global.plugin.input_waiting.swap(false, Ordering::AcqRel));
    global.plugin.joint_input.store(joint, Ordering::Release);
    joint
}

/// A tick without input (held, or a plugin reload began): no joint input phase this tick. A
/// waiting chat, command or plugin message keeps waiting for the next tick with input.
pub(crate) fn clear_shared_input(global: &Global) {
    global
        .plugin
        .joint_input
        .store(false, std::sync::atomic::Ordering::Release);
}

/// Whether the players' input of this tick runs in the joint input phase.
pub(crate) fn shared_input(global: &Global) -> bool {
    global
        .plugin
        .joint_input
        .load(std::sync::atomic::Ordering::Acquire)
}

/// Whether plugins listen to input events that always use the joint input phase.
fn listens_to_input(global: &Global) -> bool {
    use hybrid_abi::events::event;
    [
        event::PLAYER_JOIN,
        event::PLAYER_LEAVE,
        event::PLAYER_INTERACT,
        event::PLAYER_INTERACT_ENTITY,
        event::PLAYER_ATTACK_ENTITY,
        event::BLOCK_BREAK,
        event::PLAYER_TOGGLE_SNEAK,
        event::PLAYER_TOGGLE_SPRINT,
        event::PLAYER_TOGGLE_FLIGHT,
        event::PLAYER_ITEM_HELD,
        event::PLAYER_SWAP_HANDS,
        event::PLAYER_DROP_ITEM,
        event::ENTITY_DAMAGE,
    ]
    .into_iter()
    .any(|kind| global.plugin.plugins.wants(kind))
}
