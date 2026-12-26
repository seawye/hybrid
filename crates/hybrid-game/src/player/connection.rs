//! A player's connection as the world sees it, and the play packet handlers of milestone 1
//! (Vanilla's `ServerGamePacketListenerImpl`).

use hybrid_data::names;
use std::sync::{Arc, Mutex};

use hybrid_base::Vec3;

use hybrid_protocol::InboundReceiver;
use hybrid_protocol::packets::common::ChatVisibility;
use hybrid_protocol::packets::common::{ClientInfo, MainHand as WireMainHand};
use hybrid_protocol::packets::play::clientbound::debug_subscription;

use crate::block::technical;

mod client_events;
mod inventory;
mod place_recipe;
pub use client_events::{client_options, client_options_event};
use hybrid_protocol::packets::play::serverbound::{
    ClientCommandAction, MoveFlags, PlayerAction, SeenAdvancementsAction,
};
use hybrid_protocol::sets::ServerboundPlay;
use hybrid_protocol::text::Component;

use super::chat::{ChatInbox, ChatSettings};
use super::chunks::PlayerChunks;
use super::movement::{Body, Kick, MoveContext, MoveRequest, Movement};
use super::play::{Digging, PlayContext};
use super::sink::PacketSink;
use super::{ClientInformation, MainHand};
use crate::inventory::PlayerInventory;
use crate::item::ItemStack;
use hybrid_base::BlockPos;
use hybrid_protocol::packets::play::clientbound::SetHeldSlot;
use hybrid_protocol::packets::play::serverbound::Hand;

mod chat_state;
mod guard;
mod handlers;
pub mod input_class;
mod order;

pub use chat_state::{AdminRequest, ChatContext, ChatRequest, PlayerChatState, SignedCommand};
pub use guard::InteractionGuard;
pub use order::RESUME_ROUNDS;

/// The state of a player that its packets change. The caller copies it from the entity store
/// and player data before handling packets and writes changed values back.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerState {
    /// Position, rotation and movement flags.
    pub body: Body,
    /// The sneak key is held (`setShiftKeyDown`).
    pub shift_key_down: bool,
    /// Sprinting.
    pub sprinting: bool,
    /// New client settings, when the client sent them.
    pub client: Option<ClientInformation>,
    /// The client asked to respawn (`client_command` `PERFORM_RESPAWN`).
    pub respawn: bool,
    /// `Abilities.flying`.
    pub flying: bool,
}

pub use crate::state::player::connection::{
    AttackPose, Connection, EntityAction, HeldAt, RecordedPlay, VehicleInput,
};

impl HeldAt {
    /// The hands with `slot` selected and nothing swapped since.
    pub fn new(slot: usize) -> Self {
        let mut now = [0; 10];
        for (at, i) in now.iter_mut().zip(0..) {
            *at = i;
        }
        Self { slot, now }
    }

    /// Moves the stacks back to where they were when the use was sent; [`Self::redo_swaps`]
    /// moves them on again.
    pub fn undo_swaps(&self, inventory: &mut PlayerInventory) {
        self.move_stacks(inventory, |then, now| (now, then));
    }

    /// The swaps [`Self::undo_swaps`] took back, on whatever the slots hold now.
    pub fn redo_swaps(&self, inventory: &mut PlayerInventory) {
        self.move_stacks(inventory, |then, now| (then, now));
    }

    fn move_stacks(
        &self,
        inventory: &mut PlayerInventory,
        way: fn(usize, usize) -> (usize, usize),
    ) {
        let places = || self.now.iter().map(|&now| usize::from(now)).enumerate();
        if places().all(|(then, now)| then == now) {
            return;
        }
        let hotbar = usize::from(Self::OFFHAND);
        let mut stacks = [const { ItemStack::EMPTY }; 10];
        let mut hands = inventory.items.iter_mut().take(hotbar).collect::<Vec<_>>();
        hands.push(&mut inventory.offhand);
        for (stack, hand) in stacks.iter_mut().zip(&mut hands) {
            std::mem::swap(stack, *hand);
        }
        // `now` holds every place once, so each stack goes to a place of its own.
        for (then, now) in places() {
            let (from, to) = way(then, now);
            if let (Some(stack), Some(hand)) = (stacks.get_mut(from), hands.get_mut(to)) {
                std::mem::swap(stack, *hand);
            }
        }
    }

    /// The hotbar slot `slot` was swapped with the offhand.
    fn swapped(&mut self, slot: usize) {
        for at in &mut self.now {
            if usize::from(*at) == slot {
                *at = Self::OFFHAND;
            } else if *at == Self::OFFHAND {
                *at = u8::try_from(slot).unwrap_or(Self::OFFHAND);
            }
        }
    }
}

impl EntityAction {
    /// The hands when a queued item use was sent.
    pub fn held(&self) -> Option<HeldAt> {
        match *self {
            EntityAction::UseItem { held, .. }
            | EntityAction::UseItemOn { held, .. }
            | EntityAction::StartUsing(_, held)
            | EntityAction::ReleaseUseItem { held, .. } => Some(held),
            _ => None,
        }
    }

    /// The hotbar slot `slot` was swapped with the offhand after this action was queued.
    pub fn hands_swapped(&mut self, slot: usize) {
        if let EntityAction::UseItem { held, .. }
        | EntityAction::UseItemOn { held, .. }
        | EntityAction::StartUsing(_, held)
        | EntityAction::ReleaseUseItem { held, .. } = self
        {
            held.swapped(slot);
        }
    }
}

/// How handling a player's packets ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Handled {
    /// All queued packets (up to the budget) were handled.
    Ok,
    /// The connection is gone; the player leaves.
    Disconnected,
    /// The player must be kicked with this reason; the player leaves.
    Kick(Box<Component>),
    /// A plugin sends the player back to configuration ([`PacketSink::reconfigure_requested`]);
    /// the player leaves, its connection stays.
    ///
    /// [`PacketSink::reconfigure_requested`]: super::PacketSink::reconfigure_requested
    Reconfigure,
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connection")
            .field("movement", &self.movement)
            .field("chunks", &self.chunks)
            .field("chat", &self.chat)
            .finish_non_exhaustive()
    }
}

/// `ChunkMap.getPlayerViewDistance`: the client's view distance clamped to 2 and the
/// server's view distance (SEC-19).
pub fn effective_view_distance(client: &ClientInformation, server_view_distance: i32) -> i32 {
    i32::from(client.view_distance).clamp(2, server_view_distance.max(2))
}

impl From<&ClientInfo> for ClientInformation {
    /// Takes over what the server uses; a negative view distance counts as 0 (it is clamped
    /// to at least 2 where it is used).
    fn from(info: &ClientInfo) -> ClientInformation {
        ClientInformation {
            language: info.language.clone(),
            view_distance: u8::try_from(info.view_distance).unwrap_or(0),
            model_customisation: info.model_customisation,
            main_hand: match info.main_hand {
                WireMainHand::Left => MainHand::Left,
                WireMainHand::Right => MainHand::Right,
            },
            chat_visibility: info.chat_visibility,
            allows_listing: info.allows_listing,
            chat_colors: info.chat_colors,
            text_filtering: info.text_filtering,
            particle_status: info.particle_status,
        }
    }
}

impl crate::hooks::LentConnection {
    /// Current values for a synchronous play callback.
    pub fn new(connection: &Connection, flying: bool) -> Self {
        Self {
            input: connection.vehicle.input,
            flying,
            teleport: connection.movement.pending_teleport().map(|(id, _)| id),
            next_teleport: connection.movement.last_teleport(),
            loaded: connection.movement.has_client_loaded(),
            view_distance: connection.paper.view_distance,
            simulation_distance: connection.paper.simulation_distance,
        }
    }
}

impl Connection {
    /// Whether this is a Bedrock player (a remote virtual connection of the Bedrock frontend).
    pub fn is_bedrock(&self) -> bool {
        self.is_virtual && !self.chunks.is_memory_connection()
    }

    /// A connection for a player that joins at `pos`.
    pub fn new(
        sink: Arc<dyn PacketSink>,
        inbound: InboundReceiver,
        pos: Vec3,
        memory_connection: bool,
        is_virtual: bool,
        chat: &ChatSettings,
        inbox: Arc<Mutex<ChatInbox>>,
    ) -> Connection {
        Connection {
            sink,
            inbound,
            taken: Vec::new(),
            taken_ahead: None,
            kick_ahead: None,
            waiting: false,
            movement: Movement::new(pos),
            chunks: PlayerChunks::new(memory_connection),
            chat: PlayerChatState::new(chat, inbox),
            entity_actions: Vec::new(),
            sprint_changes: 0,
            leave_bed: false,
            camera: None,
            vehicle: VehicleInput::default(),
            play: Digging::new(),
            guard: InteractionGuard::default(),
            last_action: hybrid_platform::time::now(),
            is_virtual,
            recorded: None,
            presence: Arc::default(),
            paper: crate::state::plugin_state::extra::PaperPlayer::default(),
            drop_poses: Vec::new(),
        }
    }

    /// Handles at most `budget` queued packets in arrival order (SEC-16/17: the rest waits for
    /// the next tick; the network layer bounds the queue). It stops before a packet that has
    /// to wait for the queued entity actions ([`Connection::waits_for_actions`]): the world
    /// runs them, then [`Connection::resume_packets`].
    pub fn handle_packets(
        &mut self,
        state: &mut PlayerState,
        ctx: MoveContext<'_>,
        chat: ChatContext<'_>,
        play: &mut PlayContext<'_>,
        budget: usize,
    ) -> Handled {
        self.take_tick(budget);
        let taken = std::mem::take(&mut self.taken);
        let disconnected = self.taken_ahead.take() == Some(true);
        self.guard.tick();
        let handled = self.handle_taken(taken, disconnected, state, ctx, chat, play);
        if self.movement.dropped_position_ticks > 0 {
            let free_flight = matches!(handled, Handled::Ok)
                && !self.waiting
                && self.camera.is_none()
                && !play.actor.dead
                && play.actor.game_mode == hybrid_config::GameMode::Spectator;
            self.movement
                .sync_filtered_flight(free_flight, &mut state.body, self.sink.as_ref());
        }
        handled
    }

    /// `actor` as it stood and looked when the packet that dropped the stack `index` of this
    /// tick's drops was handled ([`Connection::handle_packets`]).
    pub fn drop_actor(&self, actor: &super::play::Actor, index: usize) -> super::play::Actor {
        let mut at = *actor;
        if let Some(&(_, pos, y_rot, x_rot)) = self
            .drop_poses
            .iter()
            .rev()
            .find(|(first, ..)| *first <= index)
        {
            at.pos = pos;
            at.y_rot = y_rot;
            at.x_rot = x_rot;
        }
        at
    }

    /// Takes this tick's packets (at most `budget`) before [`Connection::handle_packets`]
    /// and works out the collisions of their moves into `out`
    /// ([`super::Movement::collide_ahead`]), read-only towards the world and on any thread.
    /// `ctx` and `body` are those the handling starts with.
    pub fn take_ahead(
        &mut self,
        budget: usize,
        body: &super::movement::Body,
        ctx: MoveContext<'_>,
        out: &mut super::movement::MovesAhead,
    ) {
        self.take_tick(budget);
        let ctx = MoveContext {
            chunks: Some(&self.chunks),
            ..ctx
        };
        self.movement
            .collide_ahead(self.taken.iter().map(|i| &i.packet), body, ctx, out);
    }

    fn handle(
        &mut self,
        packet: ServerboundPlay,
        state: &mut PlayerState,
        ctx: MoveContext<'_>,
        chat: ChatContext<'_>,
        play: &mut PlayContext<'_>,
    ) -> Result<(), Kick> {
        // `resetLastActionTime`: the packets that count as an action of the player.
        match self.guard.check(&packet, play.actor.dead || ctx.sleeping) {
            guard::Verdict::Handle => {}
            guard::Verdict::Ignore => {
                if let Some(sequence) = guard::sequence(&packet) {
                    self.play.ack_up_to = self.play.ack_up_to.max(sequence);
                }
                return Ok(());
            }
            guard::Verdict::Kick => {
                return Err(Kick(Box::new(Component::text(
                    "You dropped your items too quickly (Hacking?)",
                ))));
            }
        }
        let loaded = self.movement.has_client_loaded();
        let acts = match &packet {
            ServerboundPlay::PlayerInput(_)
            | ServerboundPlay::PlayerAction(_)
            | ServerboundPlay::UseItemOn(_)
            | ServerboundPlay::UseItem(_) => loaded,
            ServerboundPlay::SetCarriedItem(p) => {
                usize::try_from(p.slot).is_ok_and(|s| s < crate::inventory::HOTBAR)
            }
            ServerboundPlay::Chat(_) => self.chat.inbox().visibility != ChatVisibility::Hidden,
            ServerboundPlay::ChatCommand(_)
            | ServerboundPlay::ChatCommandSigned(_)
            | ServerboundPlay::Punch(_)
            | ServerboundPlay::PlayerCommand(_)
            | ServerboundPlay::Attack(_)
            | ServerboundPlay::ClientCommand(_)
            | ServerboundPlay::ContainerClick(_)
            | ServerboundPlay::PlaceRecipe(_)
            | ServerboundPlay::ContainerButtonClick(_)
            | ServerboundPlay::SignUpdate(_) => true,
            ServerboundPlay::SpectatorAction(_) => {
                loaded && play.actor.game_mode == hybrid_config::GameMode::Spectator
            }
            _ => false,
        };
        let pos_before = state.body.pos;
        self.handle_packet(packet, state, ctx, chat, play)?;
        // `handlePlayerKnownMovement`: a move of more than `sqrt(1e-5)` blocks.
        if acts || state.body.pos.distance_to_sqr(pos_before) > 1.0e-5 {
            self.last_action = hybrid_platform::time::now();
        }
        Ok(())
    }

    fn handle_packet(
        &mut self,
        packet: ServerboundPlay,
        state: &mut PlayerState,
        ctx: MoveContext<'_>,
        chat: ChatContext<'_>,
        play: &mut PlayContext<'_>,
    ) -> Result<(), Kick> {
        if let Some(connection) = &mut play.connection {
            *connection = crate::hooks::LentConnection::new(self, state.flying);
        }
        // Bukkit's `PlayerMoveEvent`: where the player was before a movement packet, or before
        // an accepted teleport whose reported rotation turns the player (as on Paper).
        let move_before = matches!(
            packet,
            ServerboundPlay::MovePlayerPos(_)
                | ServerboundPlay::MovePlayerPosRot(_)
                | ServerboundPlay::MovePlayerRot(_)
                | ServerboundPlay::MovePlayerStatusOnly(_)
                | ServerboundPlay::AcceptTeleportation(_)
        )
        .then(|| {
            (
                state.body,
                self.movement.moves.len(),
                self.movement.floating,
            )
        });
        self.handle_packet_inner(packet, state, ctx, chat, play)?;
        if let Some((before, moves, floating)) = move_before {
            // The world applies the moves after all of the tick's packets: each keeps the
            // sprint state of its own packet.
            for mv in self.movement.moves.iter_mut().skip(moves) {
                mv.sprinting = state.sprinting;
            }
            self.player_move(before, moves, floating, &mut state.body, play);
        }
        Ok(())
    }

    fn handle_packet_inner(
        &mut self,
        packet: ServerboundPlay,
        state: &mut PlayerState,
        ctx: MoveContext<'_>,
        chat: ChatContext<'_>,
        play: &mut PlayContext<'_>,
    ) -> Result<(), Kick> {
        let sink = self.sink.as_ref();
        let (hooks, uuid) = (play.hooks, play.actor.uuid);
        let world: &PlayContext<'_> = play;
        let fail_move = move |failed: super::movement::FailedMove| {
            failed.ask(hooks, || world.hook_world(), uuid)
        };
        let (level, me) = (play.level.level(), play.actor.entity);
        let solids = move |area: &hybrid_base::Aabb, out: &mut Vec<hybrid_base::Aabb>| {
            if let (Some(level), Some(me)) = (level, me) {
                crate::block::piston::solid_entity_boxes(&level.entities, me, *area, out);
            }
        };
        let resend_block = move |pos: hybrid_base::BlockPos, sink: &dyn PacketSink| {
            if let Some(level) = level.filter(|l| !l.hides_block(pos)) {
                sink.send(&hybrid_protocol::packets::play::clientbound::BlockUpdate {
                    pos,
                    state: i32::from(level.block(pos).0),
                });
                if let Some(packet) = crate::level::block_entity::update_packet(level, pos) {
                    sink.send(&packet);
                }
            }
        };
        let ctx = MoveContext {
            fail_move: Some(&fail_move),
            solids: Some(&solids),
            resend_block: Some(&resend_block),
            blocks: play
                .level
                .level()
                .map(|l| -> &dyn crate::mob::physics::Blocks { l }),
            chunks: Some(&self.chunks),
            staying_on_surface: state.shift_key_down && !state.flying,
            ..ctx
        };
        let mv = |pos: Option<(f64, f64, f64)>, rot, flags: MoveFlags| MoveRequest {
            pos: pos.map(|(x, y, z)| Vec3::new(x, y, z)),
            rot,
            on_ground: flags.on_ground,
            horizontal_collision: flags.horizontal_collision,
        };
        match packet {
            ServerboundPlay::MovePlayerPos(p) => self.movement.handle_move(
                mv(Some((p.x, p.y, p.z)), None, p.flags),
                &mut state.body,
                ctx,
                sink,
            )?,
            ServerboundPlay::MovePlayerPosRot(p) => self.movement.handle_move(
                mv(Some((p.x, p.y, p.z)), Some((p.y_rot, p.x_rot)), p.flags),
                &mut state.body,
                ctx,
                sink,
            )?,
            ServerboundPlay::MovePlayerRot(p) => self.movement.handle_move(
                mv(None, Some((p.y_rot, p.x_rot)), p.flags),
                &mut state.body,
                ctx,
                sink,
            )?,
            ServerboundPlay::MovePlayerStatusOnly(p) => {
                self.movement
                    .handle_move(mv(None, None, p.flags), &mut state.body, ctx, sink)?;
            }
            ServerboundPlay::AcceptTeleportation(p) => {
                self.movement
                    .accept_teleport(&p, &mut state.body, ctx, sink)?;
            }
            ServerboundPlay::ClientTickEnd(_) => {
                self.movement.client_tick_end();
                crate::gameplay_actions::client_tick_end(
                    play.hooks,
                    play.hook_world(),
                    play.actor.uuid,
                );
            }
            ServerboundPlay::ClientCommand(p) => match p.action {
                ClientCommandAction::PerformRespawn => state.respawn = true,
                // `sendStats`.
                ClientCommandAction::RequestStats => {
                    if let Some(stats) = play.stats.as_mut().map(|s| &mut **s.get_mut()) {
                        sink.send(&stats.award_packet());
                    }
                }
                ClientCommandAction::RequestGameRuleValues => {
                    self.admin(AdminRequest::RequestGameRuleValues);
                }
            },
            ServerboundPlay::SeenAdvancements(p) => {
                // `handleSeenAdvancements`: an opened tab of a known advancement.
                if p.0.action == SeenAdvancementsAction::OpenedTab
                    && let Some(tab) = &p.0.tab
                    && let Some(advancements) = play.advancements.as_deref_mut()
                    && advancements.advancements().index(tab.as_str()).is_some()
                    && let Some(packet) = advancements.select_tab(Some(tab.as_str()))
                {
                    sink.send(&packet);
                }
            }
            ServerboundPlay::PlayerLoaded(_) => self.movement.mark_client_loaded(),
            ServerboundPlay::ChunkBatchReceived(p) => {
                self.chunks.batch_received(p.desired_chunks_per_tick);
            }
            ServerboundPlay::ClientInformation(p) => {
                let info = ClientInformation::from(&p.0);
                self.chat.inbox().visibility = info.chat_visibility;
                state.client = Some(info);
            }
            ServerboundPlay::MoveVehicle(p) => {
                let target = self.movement.vehicle_target(&p, ctx)?;
                if !self
                    .movement
                    .update_awaiting_teleport(&mut state.body, sink)
                    && self.movement.has_client_loaded()
                {
                    self.vehicle.moved = Some((target.0, target.1, target.2, p.on_ground));
                    self.vehicle.held =
                        super::Movement::lacks_terrain(ctx, state.body.pos, target.0);
                    self.vehicle.too_fast_exempt = ctx.too_fast_exempt;
                }
            }
            ServerboundPlay::PaddleBoat(p) => self.vehicle.paddles = (p.left, p.right),
            other => self.handle_chat_entity_packet(other, state, chat, play)?,
        }
        Ok(())
    }

    /// `handleChat`, `handleChatCommand`, `handleSignedChatCommand` and `handleChatAck`: the
    /// requests they queue run before the tick's other packets ([`Connection::handle_chat_ahead`]).
    fn handle_chat(&mut self, packet: ServerboundPlay, chat: ChatContext<'_>) -> Result<(), Kick> {
        match packet {
            ServerboundPlay::Chat(p) => {
                let last_seen = self.apply_last_seen(p.last_seen, chat)?;
                if self.accept_chat(&p.message, false)? {
                    self.chat.requests.push(ChatRequest::Chat {
                        message: p.message,
                        timestamp: p.timestamp,
                        salt: p.salt,
                        signature: p.signature,
                        last_seen,
                    });
                }
            }
            ServerboundPlay::ChatCommand(p) => {
                if self.accept_chat(&p.command, true)? {
                    self.chat.requests.push(ChatRequest::Command {
                        command: p.command,
                        signed: None,
                    });
                }
            }
            ServerboundPlay::ChatCommandSigned(p) => {
                let last_seen = self.apply_last_seen(p.last_seen, chat)?;
                if self.accept_chat(&p.command, true)? {
                    self.chat.requests.push(ChatRequest::Command {
                        command: p.command,
                        signed: Some(SignedCommand {
                            timestamp: p.timestamp,
                            salt: p.salt,
                            signatures: p.argument_signatures,
                            last_seen,
                        }),
                    });
                }
            }
            ServerboundPlay::ChatAck(p) => {
                let applied = self.chat.inbox().last_seen.apply_offset(p.offset);
                if let Err(e) = applied {
                    log::error!(
                        "Failed to validate message acknowledgement offset from {}: {e}",
                        chat.name
                    );
                    return Err(chat_validation_failed());
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The chat, input and entity interaction packets.
    fn handle_chat_entity_packet(
        &mut self,
        packet: ServerboundPlay,
        state: &mut PlayerState,
        chat: ChatContext<'_>,
        play: &mut PlayContext<'_>,
    ) -> Result<(), Kick> {
        match packet {
            p @ (ServerboundPlay::Chat(_)
            | ServerboundPlay::ChatCommand(_)
            | ServerboundPlay::ChatCommandSigned(_)
            | ServerboundPlay::ChatAck(_)) => self.handle_chat(p, chat)?,
            ServerboundPlay::ChatSessionUpdate(p) => self.update_chat_session(p.0, chat)?,
            ServerboundPlay::CommandSuggestion(p) => {
                self.chat.suggestion = Some((p.id, p.command));
            }
            ServerboundPlay::PlayerInput(p) => {
                if self.movement.has_client_loaded() {
                    // Paper: `PlayerInputEvent` first, then the sneak it toggles.
                    Self::input_event(play, p.0);
                    // Against the last input; a cancelled toggle leaves the shift key as it was.
                    let cancelled = p.0.shift != self.vehicle.input.shift
                        && play
                            .player_event(crate::hooks::EventKind::PlayerToggleSneak, |_, e| {
                                e.flags = u32::from(p.0.shift);
                            })
                            .is_some_and(|e| e.cancelled);
                    if !cancelled {
                        state.shift_key_down = p.0.shift;
                    }
                    self.vehicle.input = p.0;
                    if let Some(lent) = play.connection.as_mut() {
                        lent.input = p.0;
                    }
                }
            }
            ServerboundPlay::SpectatorAction(p) => {
                // `handleSpectatorAction`: only loaded spectators, bounded like attacks.
                let spectator = play.actor.game_mode == hybrid_config::GameMode::Spectator;
                if let Some(id) = p.spectate_entity_id
                    && spectator
                    && self.movement.has_client_loaded()
                    && self.entity_actions.len() < 16
                {
                    self.entity_actions.push(EntityAction::Spectate(id));
                }
            }
            ServerboundPlay::Attack(p) => {
                // `handleAttack`: bounded like the other per-tick packet budgets.
                if self.movement.has_client_loaded() && self.entity_actions.len() < 16 {
                    let body = &state.body;
                    let pose = AttackPose {
                        pos: body.pos,
                        y_rot: body.y_rot,
                        x_rot: body.x_rot,
                        on_ground: body.on_ground,
                        sprinting: state.sprinting,
                        fall_flying: body.fall_flying,
                        selected: play.inventory.selected,
                        known_movement: self.movement.known_movement,
                        moves: self.movement.moves.len(),
                        sprint_changes: self.sprint_changes,
                        fall_distance: None,
                    };
                    self.entity_actions.push(EntityAction::Attack {
                        entity: p.entity_id,
                        pose,
                    });
                }
            }
            ServerboundPlay::Interact(p) => {
                // `handleInteract`: sets the sneak state, then interacts.
                if self.movement.has_client_loaded() {
                    state.shift_key_down = p.using_secondary_action;
                    let l = p.location.0;
                    if self.entity_actions.len() < 16
                        && l.x.is_finite()
                        && l.y.is_finite()
                        && l.z.is_finite()
                    {
                        self.entity_actions.push(EntityAction::Interact {
                            entity: p.entity_id,
                            hand: p.hand,
                            location: Vec3::new(l.x, l.y, l.z),
                            sneaking: p.using_secondary_action,
                        });
                    }
                }
            }
            other => self.handle_use_packet(other, state, chat, play)?,
        }
        Ok(())
    }

    /// The player command, block action, item use, punch and held slot packets.
    fn handle_use_packet(
        &mut self,
        packet: ServerboundPlay,
        state: &mut PlayerState,
        chat: ChatContext<'_>,
        play: &mut PlayContext<'_>,
    ) -> Result<(), Kick> {
        match packet {
            ServerboundPlay::PlayerCommand(p) => {
                if self.movement.has_client_loaded() {
                    match p.action {
                        PlayerAction::StartSprinting | PlayerAction::StopSprinting => {
                            let sprinting = p.action == PlayerAction::StartSprinting;
                            if sprinting != state.sprinting {
                                play.player_event(
                                    crate::hooks::EventKind::PlayerToggleSprint,
                                    |_, e| e.flags = u32::from(sprinting),
                                );
                                self.sprint_changes = self.sprint_changes.wrapping_add(1);
                            }
                            state.sprinting = sprinting;
                        }
                        // Riding jumps' end comes later.
                        PlayerAction::StartRidingJump => {
                            self.vehicle.jump = Some(p.data);
                        }
                        PlayerAction::OpenInventory => {
                            if self.entity_actions.len() < 16 {
                                self.entity_actions.push(EntityAction::OpenVehicleInventory);
                            }
                        }
                        PlayerAction::StartFallFlying => {
                            if self.entity_actions.len() < 16 {
                                self.entity_actions.push(EntityAction::StartFallFlying);
                            }
                        }
                        // `if (player.isSleeping()) player.stopSleepInBed(false, true)`.
                        PlayerAction::StopSleeping => self.leave_bed = true,
                        PlayerAction::StopRidingJump => {}
                    }
                }
            }
            ServerboundPlay::PlayerAction(p) => {
                if self.movement.has_client_loaded() {
                    self.handle_player_action(&p, play);
                }
            }
            ServerboundPlay::UseItemOn(p) => self.use_item_on_packet(&p, play, &mut state.body),
            ServerboundPlay::UseItem(p) => {
                if self.movement.has_client_loaded() {
                    // `handleUseItem`: a held item turns the player to the packet's rotation
                    // first.
                    let stack = match p.hand {
                        Hand::MainHand => play.inventory.selected_item(),
                        Hand::OffHand => &play.inventory.offhand,
                    };
                    if !stack.is_empty() {
                        let y_rot = crate::player::movement::wrap_degrees(p.y_rot);
                        let x_rot = crate::player::movement::wrap_degrees(p.x_rot);
                        if x_rot != state.body.x_rot || y_rot != state.body.y_rot {
                            crate::player::movement::snap_rotation(&mut state.body, y_rot, x_rot);
                        }
                    }
                    let before = stack.clone();
                    let handled = self
                        .play
                        .use_item(play, p.hand, p.sequence, p.y_rot, p.x_rot);
                    // `ServerPlayerGameMode.useItem`: a use that changed the held stack sends
                    // the whole inventory menu (`sendAllDataToRemote`); so does a use a plugin
                    // cancelled after the client predicted it.
                    let denied = self.play.take_plugin_denied();
                    let after = match p.hand {
                        Hand::MainHand => play.inventory.selected_item(),
                        Hand::OffHand => &play.inventory.offhand,
                    };
                    if handled && (denied || !crate::item::matches(&before, after)) {
                        play.inventory.send_all(self.sink.as_ref());
                    }
                    if !handled && self.entity_actions.len() < 16 {
                        self.entity_actions.push(EntityAction::UseItem {
                            hand: p.hand,
                            known_movement: self.movement.known_movement,
                            held: HeldAt::new(play.inventory.selected),
                            pos: state.body.pos,
                            rot: (state.body.y_rot, state.body.x_rot),
                            on_ground: state.body.on_ground,
                        });
                    }
                }
            }
            ServerboundPlay::Punch(_) => {
                // Bukkit's `PlayerInteractEvent` `LEFT_CLICK_AIR`: cancelled, nobody sees the
                // swing.
                let swing = !play.hooks.wants(crate::hooks::EventKind::PlayerInteract)
                    || play.interact_in_packet(
                        crate::hooks::codes::interact::LEFT_CLICK_AIR,
                        Hand::MainHand,
                        None,
                        Some(super::play::PacketMotion {
                            movement: &mut self.movement,
                            body: &mut state.body,
                            sink: self.sink.as_ref(),
                        }),
                    );
                let motion = super::play::PacketMotion {
                    movement: &mut self.movement,
                    body: &mut state.body,
                    sink: self.sink.as_ref(),
                };
                if swing && Self::arm_swing_event(play, motion) {
                    // `handlePunch`: the main hand's `attack_animation`.
                    play.swings
                        .push((Hand::MainHand, crate::player::play::Swing::Attack));
                }
                if self.entity_actions.len() < 16 {
                    self.entity_actions.push(EntityAction::Punch);
                }
            }
            ServerboundPlay::SetCarriedItem(p) => self.set_carried_item(&p, chat, play),
            other => self.handle_container_packet(other, state, chat, play)?,
        }
        Ok(())
    }

    /// The inventory, container, recipe book and book packets.
    fn handle_container_packet(
        &mut self,
        packet: ServerboundPlay,
        state: &mut PlayerState,
        chat: ChatContext<'_>,
        play: &mut PlayContext<'_>,
    ) -> Result<(), Kick> {
        if let Some(queue) = play
            .inventory
            .container
            .as_mut()
            .and_then(|m| m.remote.as_mut())
            && matches!(
                packet,
                ServerboundPlay::ContainerClick(_)
                    | ServerboundPlay::ContainerClose(_)
                    | ServerboundPlay::ContainerButtonClick(_)
                    | ServerboundPlay::SelectTrade(_)
                    | ServerboundPlay::SetBeacon(_)
                    | ServerboundPlay::ContainerSlotStateChanged(_)
                    | ServerboundPlay::PlaceRecipe(_)
                    | ServerboundPlay::RenameItem(_)
                    | ServerboundPlay::SelectBundleItem(_)
            )
        {
            if queue.len() < 128 {
                queue.push(packet);
            }
            return Ok(());
        }
        match packet {
            ServerboundPlay::SetCreativeModeSlot(p) => self.creative_slot(p.slot, p.item, play),
            ServerboundPlay::ContainerClick(p) => self.container_click(&p, play),
            ServerboundPlay::PlaceRecipe(p) => self.place_recipe(&p, play),
            ServerboundPlay::RecipeBookSeenRecipe(p) => {
                if let Some(book) = play.recipe_book.as_deref_mut() {
                    book.remove_highlight(&play.data.recipes.book, p.recipe);
                }
            }
            ServerboundPlay::RecipeBookChangeSettings(p) => {
                if let Some(book) = play.recipe_book.as_deref_mut() {
                    book.set_settings(p.book_type, p.open, p.filtering);
                }
                Self::recipe_book_settings_event(play, p.book_type, p.open, p.filtering);
            }
            ServerboundPlay::ContainerClose(_) => close_container(play),
            ServerboundPlay::PickItemFromBlock(p) => {
                self.pick_item_from_block(p.pos, p.include_data, play);
            }
            ServerboundPlay::PickItemFromEntity(p) => {
                if self.entity_actions.len() < 16 {
                    self.entity_actions.push(EntityAction::PickItem {
                        entity: p.id,
                        include_data: p.include_data,
                    });
                }
            }
            ServerboundPlay::EditBook(p) => {
                if play
                    .level
                    .level()
                    .is_some_and(|l| !l.settings.writing.book_fits(&p.pages))
                {
                    return Err(Kick(Box::new(Component::text("Book too large!"))));
                }
                // `handleEditBook`: a hotbar slot or the off hand.
                let slot = usize::try_from(p.slot)
                    .ok()
                    .filter(|&s| s < crate::inventory::HOTBAR || s == crate::inventory::OFFHAND);
                if let Some(slot) = slot
                    && let Some(book) = crate::book::edit(
                        play.hooks,
                        play.hook_world(),
                        play.actor.uuid,
                        slot,
                        play.inventory.get(slot),
                        p.title.as_deref(),
                        chat.name,
                        &p.pages,
                    )
                    && let Some(stack) = play.inventory.get_mut(slot)
                {
                    *stack = book;
                }
            }
            ServerboundPlay::SelectBundleItem(p) => {
                inventory::select_bundle_item(p.slot_id, p.selected_item_index, play);
            }
            ServerboundPlay::ContainerButtonClick(p) => {
                play.acting(|play| self.container_button(p.container_id, p.button_id, play));
            }
            ServerboundPlay::RenameItem(p) => {
                play.acting(|play| self.rename_item(&p.name, play));
            }
            ServerboundPlay::SelectTrade(p) => {
                play.acting(|play| self.select_trade(p.item, play));
            }
            ServerboundPlay::SetBeacon(p) => {
                play.acting(|play| self.set_beacon(p.primary, p.secondary, play))?;
            }
            ServerboundPlay::ContainerSlotStateChanged(p) => {
                self.container_slot_state(p.slot_id, p.container_id, p.new_state, play);
            }
            other => self.handle_technical_packet(other, state, play)?,
        }
        Ok(())
    }

    /// The sign, game master block, abilities and admin packets.
    fn handle_technical_packet(
        &mut self,
        packet: ServerboundPlay,
        state: &mut PlayerState,
        play: &mut PlayContext<'_>,
    ) -> Result<(), Kick> {
        let sink = self.sink.as_ref();
        match packet {
            ServerboundPlay::SignUpdate(p) => {
                // `handleSignUpdate`: the editing player sets one side of a loaded sign.
                let pos = p.pos;
                let uuid = play.actor.uuid;
                if let Some(level) = play.level.level_mut()
                    && level.is_loaded(pos)
                    && !crate::block::sign::update_text(level, pos, uuid, p.front, &p.lines)
                {
                    let what = "A player just tried to change a non-editable sign";
                    self.movement.warnings.warn(what, format_args!("{what}"));
                }
            }
            ServerboundPlay::SetCommandBlock(p) => {
                self.technical(play, |l, e| technical::command_block::handle(l, p, e));
            }
            ServerboundPlay::SetCommandMinecart(p) => {
                self.technical(play, |l, e| {
                    technical::command_block::handle_minecart(l, &p, e);
                });
            }
            ServerboundPlay::SetStructureBlock(p) => {
                self.technical(play, |l, e| technical::structure_block::handle(l, *p, e));
            }
            ServerboundPlay::SetJigsawBlock(p) => {
                self.technical(play, |l, e| technical::jigsaw::handle(l, *p, e));
            }
            ServerboundPlay::JigsawGenerate(p) => {
                self.technical(play, |l, e| technical::jigsaw::handle_generate(l, &p, e));
            }
            ServerboundPlay::SetTestBlock(p) => {
                self.technical(play, |l, e| technical::test_block::handle(l, p, e));
            }
            ServerboundPlay::TestInstanceBlockAction(p) => {
                self.technical(play, |l, e| technical::test_instance::handle(l, *p, e));
            }
            // `handlePlayerAbilities`.
            ServerboundPlay::PlayerAbilities(p) => {
                if play.actor.abilities.mayfly && p.is_flying() != state.flying {
                    let cancelled = play
                        .player_event(crate::hooks::EventKind::PlayerToggleFlight, |_, e| {
                            e.flags = u32::from(p.is_flying());
                        })
                        .is_some_and(|e| e.cancelled);
                    // A listener can revoke flight or change it itself before cancelling.
                    if cancelled || !play.actor.abilities.mayfly {
                        let flying = play.connection.map_or(state.flying, |c| c.flying);
                        sink.send(&super::join::abilities_packet(
                            &play.actor.abilities,
                            flying,
                        ));
                    } else {
                        state.flying = p.is_flying();
                        if let Some(connection) = &mut play.connection {
                            connection.flying = state.flying;
                        }
                        if let Some(survival) = &mut play.survival {
                            survival.flying = state.flying;
                        }
                    }
                }
            }
            ServerboundPlay::ChangeDifficulty(p) => {
                self.admin(AdminRequest::ChangeDifficulty(p.difficulty));
            }
            ServerboundPlay::LockDifficulty(p) => {
                self.admin(AdminRequest::LockDifficulty(p.locked));
            }
            ServerboundPlay::ChangeGameMode(p) => self.admin(AdminRequest::ChangeGameMode(p.mode)),
            ServerboundPlay::SetGameRule(p) => {
                let entries = p
                    .entries
                    .into_iter()
                    .map(|e| (e.rule.to_string(), e.value))
                    .collect();
                self.admin(AdminRequest::SetGameRules(entries));
            }
            ServerboundPlay::BlockEntityTagQuery(p) => {
                self.admin(AdminRequest::BlockEntityTagQuery {
                    transaction_id: p.transaction_id,
                    pos: p.pos,
                });
            }
            ServerboundPlay::EntityTagQuery(p) => self.admin(AdminRequest::EntityTagQuery {
                transaction_id: p.transaction_id,
                entity_id: p.entity_id,
            }),
            ServerboundPlay::TeleportToEntity(p) => {
                self.admin(AdminRequest::TeleportToEntity(p.uuid.0));
            }
            other => self.handle_other_packet(other, play)?,
        }
        Ok(())
    }

    /// The debug, configuration, resource pack, payload, cookie and click packets.
    fn handle_other_packet(
        &mut self,
        packet: ServerboundPlay,
        play: &mut PlayContext<'_>,
    ) -> Result<(), Kick> {
        match packet {
            // `handleDebugSubscriptionRequest`: unknown ids are a decode error in Vanilla.
            ServerboundPlay::DebugSubscriptionRequest(p) => {
                let mut mask = 0u32;
                for id in p.subscriptions.0 {
                    if !(0..debug_subscription::COUNT).contains(&id) {
                        return Err(Kick(Box::new(Component::translatable(
                            "multiplayer.disconnect.invalid_packet",
                            vec![],
                        ))));
                    }
                    mask |= 1u32.checked_shl(id.unsigned_abs()).unwrap_or(0);
                }
                self.admin(AdminRequest::DebugSubscriptions(mask));
            }
            // The server never asks the client to reconfigure yet.
            ServerboundPlay::ConfigurationAcknowledged(_) => {
                return Err(Kick(Box::new(Component::translatable(
                    "multiplayer.disconnect.invalid_packet",
                    vec![],
                ))));
            }
            // Payloads of other namespaces may be plugin messages; Vanilla ignores them.
            // Bukkit's `PlayerResourcePackStatusEvent` (the network task answered the status).
            ServerboundPlay::ResourcePack(p) => {
                play.player_event(crate::hooks::EventKind::PlayerResourcePack, |_, e| {
                    e.key = p.id.to_string();
                    e.cause = resource_pack_status(p.action);
                });
            }
            ServerboundPlay::CustomPayload(p) if p.channel.is_plugin_channel() => {
                self.admin(AdminRequest::PluginMessage {
                    channel: p.channel.as_str().to_owned(),
                    data: p.data.0,
                });
            }
            // `handleCookieResponse`: answers plugins asked for; the server kicks for any other.
            ServerboundPlay::CookieResponse(p) => {
                self.admin(AdminRequest::CookieResponse {
                    key: p.key.to_string(),
                    value: p.payload.map(|v| v.0),
                });
            }
            // `handleCustomClickAction` only logs in Vanilla; plugins get it (Paper's
            // `PlayerCustomClickEvent`).
            ServerboundPlay::CustomClickAction(p) => {
                self.admin(AdminRequest::CustomClick {
                    id: p.id.to_string(),
                    payload: p.payload.0,
                });
            }
            // Keep-alives and ping requests are answered by the network task; custom payloads
            // and pongs are no-ops in Vanilla.
            ServerboundPlay::AcceptTeleportation(_) | ServerboundPlay::Attack(_) => {}
            ServerboundPlay::Interact(_) | ServerboundPlay::MoveVehicle(_) => {}
            ServerboundPlay::PaddleBoat(_) | ServerboundPlay::SpectatorAction(_) => {}
            ServerboundPlay::ContainerClick(_) | ServerboundPlay::ContainerClose(_) => {}
            ServerboundPlay::ContainerButtonClick(_) => {}
            ServerboundPlay::ContainerSlotStateChanged(_) | ServerboundPlay::RenameItem(_) => {}
            ServerboundPlay::SelectTrade(_) | ServerboundPlay::SetBeacon(_) => {}
            ServerboundPlay::SignUpdate(_) | ServerboundPlay::PlaceRecipe(_) => {}
            ServerboundPlay::RecipeBookSeenRecipe(_) => {}
            ServerboundPlay::RecipeBookChangeSettings(_) => {}
            ServerboundPlay::PickItemFromBlock(_) | ServerboundPlay::PlayerAction(_) => {}
            ServerboundPlay::Punch(_) | ServerboundPlay::SetCarriedItem(_) => {}
            ServerboundPlay::SetCreativeModeSlot(_) | ServerboundPlay::UseItem(_) => {}
            ServerboundPlay::UseItemOn(_) | ServerboundPlay::Chat(_) => {}
            ServerboundPlay::ChatAck(_) | ServerboundPlay::ChatCommand(_) => {}
            ServerboundPlay::ChatCommandSigned(_) | ServerboundPlay::ChatSessionUpdate(_) => {}
            ServerboundPlay::CommandSuggestion(_) | ServerboundPlay::ClientCommand(_) => {}
            ServerboundPlay::ChunkBatchReceived(_) | ServerboundPlay::ClientInformation(_) => {}
            ServerboundPlay::ClientTickEnd(_) | ServerboundPlay::CustomPayload(_) => {}
            ServerboundPlay::KeepAlive(_) | ServerboundPlay::MovePlayerPos(_) => {}
            ServerboundPlay::MovePlayerPosRot(_) | ServerboundPlay::MovePlayerRot(_) => {}
            ServerboundPlay::MovePlayerStatusOnly(_) | ServerboundPlay::PlayerCommand(_) => {}
            ServerboundPlay::PlayerInput(_) | ServerboundPlay::PingRequest(_) => {}
            ServerboundPlay::PlayerLoaded(_) | ServerboundPlay::Pong(_) => {}
            ServerboundPlay::SeenAdvancements(_) | ServerboundPlay::SetCommandBlock(_) => {}
            ServerboundPlay::SetCommandMinecart(_) | ServerboundPlay::SetStructureBlock(_) => {}
            ServerboundPlay::SetJigsawBlock(_) | ServerboundPlay::JigsawGenerate(_) => {}
            ServerboundPlay::SetTestBlock(_) | ServerboundPlay::TestInstanceBlockAction(_) => {}
            ServerboundPlay::EditBook(_) | ServerboundPlay::SelectBundleItem(_) => {}
            ServerboundPlay::PickItemFromEntity(_) | ServerboundPlay::PlayerAbilities(_) => {}
            ServerboundPlay::ChangeDifficulty(_) | ServerboundPlay::LockDifficulty(_) => {}
            ServerboundPlay::ChangeGameMode(_) | ServerboundPlay::SetGameRule(_) => {}
            ServerboundPlay::BlockEntityTagQuery(_) | ServerboundPlay::EntityTagQuery(_) => {}
            ServerboundPlay::TeleportToEntity(_) | ServerboundPlay::Unhandled { .. } => {}
        }
        Ok(())
    }

    /// `handleUseItemOn`: the use, then the lecterns' books and the entity actions it leaves.
    fn use_item_on_packet(
        &mut self,
        p: &hybrid_protocol::packets::play::serverbound::UseItemOn,
        play: &mut PlayContext<'_>,
        body: &mut super::Body,
    ) {
        if self.movement.has_client_loaded() {
            let stack = match p.hand {
                Hand::MainHand => play.inventory.selected_item(),
                Hand::OffHand => play
                    .inventory
                    .equipment(crate::item::EquipmentSlot::OffHand),
            };
            let name = crate::item::item_id(stack).name();
            let entity_item = crate::player::item_use::uses_entities_on_block(stack);
            let at = p.pos;
            let placed = at.relative(crate::player::play::direction_wrapped(p.face));
            // Lecterns that held a book before the use: their book is not one the use
            // put there, so it is not resolved for this player.
            let mut had_book = |pos: BlockPos| {
                play.level.level_mut().is_some_and(|level| {
                    matches!(level.block_entity(pos),
                        Some(crate::level::BlockEntity::Lectern(l)) if !l.book.is_empty())
                })
            };
            let before = match name {
                names::item::WRITTEN_BOOK | names::block_entity_type::LECTERN => {
                    [had_book(at), had_book(placed)]
                }
                _ => [false; 2],
            };
            self.play.handle_use_item_on(
                play,
                p,
                self.sink.as_ref(),
                self.movement.awaiting_teleport(),
                Some(super::play::PacketMotion {
                    movement: &mut self.movement,
                    body,
                    sink: self.sink.as_ref(),
                }),
            );
            // `LecternBlockEntity.setBook` resolves a written book for the player.
            if name == names::item::WRITTEN_BOOK
                && !before[0]
                && let Some(level) = play.level.level_mut()
                && let Some(crate::level::BlockEntity::Lectern(l)) = level.block_entity(at)
                && crate::book::needs_resolving(&l.book)
            {
                self.chat.requests.push(ChatRequest::ResolveLecternBook(at));
            }
            if name == names::block_entity_type::LECTERN
                && let Some(level) = play.level.level_mut()
            {
                for (pos, had) in [(at, before[0]), (placed, before[1])] {
                    if !had
                        && let Some(crate::level::BlockEntity::Lectern(l)) = level.block_entity(pos)
                        && crate::book::needs_resolving(&l.book)
                    {
                        self.chat
                            .requests
                            .push(ChatRequest::ResolvePlacedLecternBook(pos));
                        break;
                    }
                }
            }
            if let Some(fence) = self.play.bind_fence.take()
                && self.entity_actions.len() < 16
            {
                self.entity_actions.push(EntityAction::BindToFence(fence));
            }
            if let Some(hand) = self.play.start_using.take()
                && self.entity_actions.len() < 16
            {
                self.entity_actions.push(EntityAction::StartUsing(
                    hand,
                    HeldAt::new(play.inventory.selected),
                ));
            }
            if entity_item && self.play.entity_item_use && self.entity_actions.len() < 16 {
                let pos = p.pos;
                self.entity_actions.push(EntityAction::UseItemOn {
                    hand: p.hand,
                    pos,
                    face: crate::player::play::direction_wrapped(p.face),
                    location: Vec3::new(
                        f64::from(pos.x) + f64::from(p.cursor_x),
                        f64::from(pos.y) + f64::from(p.cursor_y),
                        f64::from(pos.z) + f64::from(p.cursor_z),
                    ),
                    op: play.actor.permission_level > 0,
                    held: HeldAt::new(play.inventory.selected),
                });
            }
        }
    }

    /// `handleSetCarriedItem`.
    fn set_carried_item(
        &mut self,
        p: &hybrid_protocol::packets::play::serverbound::SetCarriedItem,
        chat: ChatContext<'_>,
        play: &mut PlayContext<'_>,
    ) {
        let sink = self.sink.as_ref();
        match usize::try_from(p.slot) {
            Ok(slot) if slot < crate::inventory::HOTBAR => {
                // Bukkit's `PlayerItemHeldEvent` (as Paper, not for the same slot):
                // cancelled, the client goes back.
                let old = play.inventory.selected;
                let cancelled = slot != old
                    && play
                        .player_event(crate::hooks::EventKind::PlayerItemHeld, |_, e| {
                            e.value = i64::try_from(slot).unwrap_or(0);
                            e.extra = i64::try_from(old).unwrap_or(0);
                        })
                        .is_some_and(|e| e.cancelled);
                if cancelled {
                    sink.send(&SetHeldSlot {
                        slot: i32::try_from(old).unwrap_or(0),
                    });
                } else {
                    // `handleSetCarriedItem`: another slot stops a main hand use; the stop
                    // is never dropped (at most one past the bound).
                    if slot != old
                        && (self.entity_actions.len() < 16
                            || !matches!(
                                self.entity_actions.last(),
                                Some(EntityAction::StopUsing { .. })
                            ))
                    {
                        self.entity_actions.push(EntityAction::StopUsing {
                            main_hand_only: true,
                        });
                    }
                    play.inventory.selected = slot;
                }
            }
            _ => self.movement.warnings.warn(
                "A player tried to set an invalid carried item",
                format_args!("{} tried to set an invalid carried item", chat.name),
            ),
        }
    }
}

/// `handleContainerClose`.
fn close_container(play: &mut PlayContext<'_>) {
    // `doCloseContainer`: whatever menu is open (Vanilla does not check the id).
    let infinite = play.actor.game_mode == hybrid_config::GameMode::Creative;
    if let Some(menu) = play.inventory.container.as_mut() {
        if menu.shared.is_some()
            && crate::menu::shared_click::park_close(menu, play.hooks, play.actor.uuid)
        {
            return;
        }
        let who = crate::menu::container::Opener {
            spectator: play.actor.game_mode == hybrid_config::GameMode::Spectator,
            infinite,
            disconnected: false,
        };
        play.acting(|play| {
            if let Some(level) = play.level.level_mut() {
                crate::menu::container::close(play.inventory, level, who, play.drops, None);
            }
        });
    } else {
        // Bukkit's `InventoryCloseEvent` of the player's own inventory.
        play.acting(|play| {
            let Some(level) = play.level.level_mut() else {
                return;
            };
            let Some(hooks) = level.hooks_for(crate::hooks::EventKind::InventoryClose) else {
                return;
            };
            let uuid = play.actor.uuid;
            let mut ev = crate::hooks::Event {
                entity: uuid,
                key: names::creative_mode_tab::INVENTORY.to_owned(),
                flags: crate::hooks::codes::menu_flag::CLIENT,
                ..crate::hooks::Event::new(crate::hooks::EventKind::InventoryClose)
            };
            let mut menu = crate::player::acting::OwnMenu {
                inventory: &mut *play.inventory,
                level,
            };
            hooks.event_lent(crate::hooks::HookWorld::NONE, &mut ev, uuid, &mut menu);
        });
        // Read live: a handler may have changed the game mode.
        let infinite = play.actor.game_mode == hybrid_config::GameMode::Creative;
        play.inventory.close(infinite, play.drops);
    }
    play.slot_changes();
}

/// `multiplayer.disconnect.chat_validation_failed`.
/// A resource pack status as plugins number it (`crate::hooks::codes::resource_pack_status`).
fn resource_pack_status(action: hybrid_protocol::packets::common::ResourcePackAction) -> u32 {
    use crate::hooks::codes::resource_pack_status as status;
    use hybrid_protocol::packets::common::ResourcePackAction as A;
    match action {
        A::SuccessfullyLoaded => status::SUCCESSFULLY_LOADED,
        A::Declined => status::DECLINED,
        A::FailedDownload => status::FAILED_DOWNLOAD,
        A::Accepted => status::ACCEPTED,
        A::Downloaded => status::DOWNLOADED,
        A::InvalidUrl => status::INVALID_URL,
        A::FailedReload => status::FAILED_RELOAD,
        A::Discarded => status::DISCARDED,
    }
}

fn chat_validation_failed() -> Kick {
    Kick(Box::new(Component::translatable(
        "multiplayer.disconnect.chat_validation_failed",
        vec![],
    )))
}

/// The bundle sounds of a click (`Entity.playSound` of the player: everyone around but the
/// player, who predicted them).
fn play_bundle_sounds(play: &mut PlayContext<'_>, sounds: Vec<hybrid_item::bundle::Sound>) {
    for sound in sounds {
        let (name, volume, random_pitch) = sound.params();
        let pitch = if random_pitch {
            0.8 + play.level.random_float() * 0.4
        } else {
            1.0
        };
        let id = u16::try_from(crate::output::sound_event(name).0).unwrap_or(0);
        play.level.play_sound(
            Some(play.actor.network_id),
            play.actor.pos,
            id,
            crate::player::world::SoundSource::Players,
            volume,
            pitch,
        );
    }
}

/// `Block.getCloneItemStack` of blocks without an item of their own: stems give their seeds,
/// bamboo shoots bamboo, plant bodies their head's item, cave vines glow berries, tall
/// seagrass seagrass and potted plants the plant.
fn clone_item(block: hybrid_data::block::BlockId) -> u16 {
    let own = block.info().item;
    if own != u16::MAX && own != 0 {
        return own;
    }
    let name = block.name();
    let mapped = match name {
        names::block::ATTACHED_PUMPKIN_STEM | names::block::PUMPKIN_STEM => {
            names::item::PUMPKIN_SEEDS
        }
        names::block::ATTACHED_MELON_STEM | names::block::MELON_STEM => names::item::MELON_SEEDS,
        names::block::BAMBOO_SAPLING => names::item::BAMBOO,
        names::block::KELP_PLANT => names::item::KELP,
        names::block::WEEPING_VINES_PLANT => names::item::WEEPING_VINES,
        names::block::TWISTING_VINES_PLANT => names::item::TWISTING_VINES,
        names::block::CAVE_VINES | names::block::CAVE_VINES_PLANT => names::item::GLOW_BERRIES,
        names::block::TALL_SEAGRASS => names::item::SEAGRASS,
        names::block::POTTED_AZALEA_BUSH => names::item::AZALEA,
        names::block::POTTED_FLOWERING_AZALEA_BUSH => names::item::FLOWERING_AZALEA,
        _ => match name.strip_prefix("minecraft:potted_") {
            Some(plant) => {
                return hybrid_data::block::BlockId::by_name(plant)
                    .map_or(u16::MAX, |b| b.info().item);
            }
            None => return own,
        },
    };
    hybrid_data::item::ItemId::by_name(mapped).map_or(u16::MAX, |i| i.0)
}
