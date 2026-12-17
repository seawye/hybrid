//! `portals.proxy-command`: portals that ask the proxy in front of the server to run one of its
//! commands for the player instead of taking it to another world.

use hybrid_base::BlockPos;
use hybrid_game::portal::PortalKind;
use hybrid_protocol::packets::play::clientbound::CustomPayload;
use hybrid_protocol::types::{Identifier, RawBytes};
use hybrid_world::entity::EntityId;

use super::{ServerWorld, TickContext};

impl ServerWorld {
    /// `handlePortal`'s teleport of the player `id` through `kind` at `entry`, or with
    /// `portals.proxy-command` the request to the proxy. The portal cooldown Vanilla set before
    /// keeps the player from asking again while it stays inside the portal.
    pub(super) fn go_through_portal(
        &mut self,
        ctx: &mut TickContext<'_>,
        id: EntityId,
        kind: PortalKind,
        entry: BlockPos,
    ) {
        let command = &self.rules.portals.proxy_command;
        if command.is_empty() {
            self.enter_portal(ctx, id, kind, entry);
            return;
        }
        let (Some(player), Ok(channel)) = (
            self.level.entities.player(id),
            Identifier::new(hybrid_net::PROXY_COMMAND_CHANNEL),
        ) else {
            return;
        };
        player.connection.sink.send(&CustomPayload {
            channel,
            data: RawBytes(command.as_bytes().to_vec()),
        });
    }
}
