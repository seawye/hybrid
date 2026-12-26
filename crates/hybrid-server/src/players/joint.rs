//! The players' input whose plugin events get every world (joins, chat messages, commands,
//! plugin messages, quits): a world queues it during the joint input phase and the server
//! runs it once the world's part of the phase returned, with every world lent
//! (`server/joint_input.rs`). Outside that phase it runs in the world as before.

use std::collections::VecDeque;

use hybrid_abi::events::event;
use hybrid_game::level::Level;
use hybrid_game::player::{AdminRequest, ChatRequest};
use hybrid_world::entity::EntityId;

use super::WorldPlayers;
use super::tick::Leave;
use crate::global::Global;

/// A player's input for the server's part of the joint input phase, in the order it came.
pub(crate) enum JointInput {
    /// A player was placed in the world: its join event, the join message and its first
    /// chunks follow.
    Join {
        uuid: u128,
        name: String,
        /// It came back from configuration (no join message).
        back: bool,
    },
    /// A player's chat requests (chat messages, commands, plugin messages) in order.
    Requests(u128),
    /// A player leaves: its quit event, then its save and removal.
    Leave(u128, Leave),
}

/// The joint input of a world: queued while the world handles its part of the phase.
#[derive(Default)]
pub(crate) struct JointQueue {
    /// The world handles its part of the joint input phase.
    active: bool,
    queue: VecDeque<JointInput>,
}

/// Whether a plugin listens to the event of a chat request.
fn listened(global: &Global, request: &ChatRequest) -> bool {
    let plugins = &global.plugin.plugins;
    match request {
        ChatRequest::Chat { .. } => plugins.wants(event::PLAYER_CHAT),
        ChatRequest::Command { .. } => plugins.wants(event::PLAYER_COMMAND),
        ChatRequest::Admin(AdminRequest::PluginMessage { channel, .. }) => {
            plugins.wants_channel(channel)
        }
        _ => false,
    }
}

impl WorldPlayers {
    /// Starts or ends the world's part of the joint input phase.
    pub(crate) fn set_joint(&mut self, active: bool) {
        self.joint.active = active;
    }

    /// Whether the world handles its part of the joint input phase.
    pub(crate) fn in_joint(&self) -> bool {
        self.joint.active
    }

    /// The next input for the server's part of the joint input phase.
    pub(crate) fn take_joint(&mut self) -> Option<JointInput> {
        self.joint.queue.pop_front()
    }

    /// Queues input for the server's part of the joint input phase.
    pub(crate) fn queue_joint(&mut self, input: JointInput) {
        self.joint.queue.push_back(input);
    }

    /// The chat requests of player `id`: run now; queued for the joint input phase where a
    /// plugin listens to the event of one of them, or the player's join event waits there and
    /// comes first; outside that phase left in place for the next tick's joint input phase.
    pub(super) fn chat_requests(
        &mut self,
        level: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        id: EntityId,
        world: crate::world::WorldId,
    ) {
        let Some(uuid) = level.entities.store.get(id).map(|e| e.uuid()) else {
            return;
        };
        let joins = (self.joint.queue.iter())
            .any(|q| matches!(q, JointInput::Join { uuid: u, .. } if *u == uuid));
        let joint = joins
            || level.entities.player(id).is_some_and(|p| {
                p.connection
                    .chat
                    .requests
                    .iter()
                    .any(|r| listened(global, r))
            });
        if !joint {
            crate::chat::handle_requests(level, global, frame, id, world, &mut self.leaving);
            return;
        }
        if !self.joint.active {
            crate::world::wait_for_joint_input(global);
            return;
        }
        let queued = self
            .joint
            .queue
            .iter()
            .any(|q| matches!(q, JointInput::Requests(u) if *u == uuid));
        if !queued {
            self.queue_joint(JointInput::Requests(uuid));
        }
    }

    /// The player `id` leaves. Where a plugin listens to its quit event, that event runs in the
    /// joint input phase with every world lent, then the player is saved and removed; outside
    /// that phase it stays for the next tick's.
    pub(super) fn leave_now_or_joint(
        &mut self,
        level: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        id: EntityId,
        how: Leave,
    ) {
        if global.plugin.plugins.wants(event::PLAYER_LEAVE) {
            if self.joint.active {
                if let Some(uuid) = level.entities.store.get(id).map(|e| e.uuid()) {
                    self.queue_joint(JointInput::Leave(uuid, how));
                }
                return;
            }
            // A closed connection and one that goes back to configuration are seen again.
            if let Leave::Kick(reason) = how
                && let Some(player) = level.entities.player_mut(id)
            {
                player.connection.kick_next_tick(reason);
            }
            crate::world::wait_for_joint_input(global);
            return;
        }
        self.leave_as(level, global, frame, id, how);
    }
}
