//! Packet order around the queued entity actions: the world runs attacks, interactions and
//! item uses after the tick's packets, while drops, menu clicks and other inventory packets
//! change the stacks at once. Such a packet after a queued action waits until the world ran
//! it, then the rest of the tick's packets are handled, as Vanilla handles each in order.

use hybrid_protocol::packets::common::ChatVisibility;
use hybrid_protocol::packets::play::serverbound::DigAction;
use hybrid_protocol::sets::ServerboundPlay;

use hybrid_protocol::Inbound;

use super::{ChatContext, Connection, EntityAction, Handled, PlayerState};
use crate::player::movement::Kick;
use crate::player::movement::MoveContext;
use crate::player::play::PlayContext;

/// How often the world runs the queued actions and the packets that waited for them in one
/// tick; what still waits then goes to the next tick (one player cannot make the world run
/// all players' actions without bound).
pub const RESUME_ROUNDS: usize = 4;

/// Packets of one tick the buffer of a player's taken packets keeps after a burst.
const TAKEN_KEEP: usize = 16;

impl Connection {
    /// Handles the packets of `taken` in order ([`Connection::handle_packets`]).
    pub(super) fn handle_taken(
        &mut self,
        mut taken: Vec<Inbound>,
        disconnected: bool,
        state: &mut PlayerState,
        ctx: MoveContext<'_>,
        chat: ChatContext<'_>,
        play: &mut PlayContext<'_>,
    ) -> Handled {
        self.drop_poses.clear();
        if let Some(Kick(reason)) = self.kick_ahead.take() {
            self.taken = taken;
            return Handled::Kick(reason);
        }
        let mut rest = None;
        let mut writes_wait = false;
        let mut packets = taken.drain(..);
        while let Some(inbound) = packets.next() {
            // A plugin closed the menu or changed the stacks in an earlier packet's events, and
            // that applies after the packets: what would act on the old ones comes after it, in
            // the next tick (on Paper the plugin's change was made at once).
            if writes_wait && !disconnected && changes_inventory(&inbound.packet) {
                self.inbound
                    .put_back(std::iter::once(inbound).chain(packets.by_ref()));
                break;
            }
            if !disconnected
                && (self.waits_for_actions(&inbound.packet)
                    || self.movement.needs_move_effects(
                        &inbound.packet,
                        ctx,
                        state.body.fall_flying,
                    ))
            {
                rest = Some(
                    std::iter::once(inbound)
                        .chain(packets.by_ref())
                        .collect::<Vec<_>>(),
                );
                break;
            }
            if let Some(recorded) = &mut self.recorded {
                recorded.packets.push(inbound.packet.clone());
            }
            play.actor.pos = state.body.pos;
            play.level.actor_moved(state.body.pos);
            play.actor.y_rot = state.body.y_rot;
            play.actor.x_rot = state.body.x_rot;
            play.actor.on_ground = state.body.on_ground;
            play.actor.sneaking = state.shift_key_down;
            let deferred = play.hooks.deferred_writes();
            let mode = play.actor.game_mode;
            let mayfly = play.actor.abilities.mayfly;
            let dropped = play.drops.len();
            #[cfg(feature = "test-support")]
            let block_use = matches!(inbound.packet, ServerboundPlay::UseItemOn(_));
            if let Err(Kick(reason)) = self.handle(inbound.packet, state, ctx, chat, play) {
                return Handled::Kick(reason);
            }
            let mode_changed = play.actor.game_mode != mode;
            // Flight can change independently or via two mode changes in one event.
            if let Some(connection) = &play.connection {
                state.flying = connection.flying;
            }
            if !play.moved.is_empty() {
                super::super::acting::apply_moves(
                    std::mem::take(&mut play.moved),
                    &mut self.movement,
                    &mut state.body,
                    self.sink.as_ref(),
                );
            }
            // The apply point after the packet: what plugins wrote in its events; writes to
            // this player wait, its data is out of the level while its packets are handled.
            let held = play.actor.uuid;
            if let Some(level) = play.level.level_mut() {
                level.plugin_safe_point_holding(Some(held));
            }
            writes_wait |= play.hooks.writes_wait(held);
            #[cfg(feature = "test-support")]
            if block_use {
                self.play.direct_block_use = false;
            }
            if play.drops.len() > dropped {
                let a = &play.actor;
                self.drop_poses.push((dropped, a.pos, a.y_rot, a.x_rot));
            }
            // A plugin deferred a change in this packet's events (it could not write while
            // the packets are handled): the next packets wait for it until the next tick, so
            // they do not act on what it changed (a cancelled click paid twice).
            // The movement checks in `ctx` use the old game mode and flight permission.
            if !disconnected
                && (mode_changed
                    || mayfly != play.actor.abilities.mayfly
                    || play.hooks.deferred_writes() != deferred
                    || play.inventory.container.as_ref().is_some_and(|m| {
                        m.pending_action.is_some()
                            || m.remote.as_ref().is_some_and(|q| !q.is_empty())
                    }))
            {
                self.inbound.put_back(packets.by_ref());
                break;
            }
        }
        drop(packets);
        if let Some(rest) = rest {
            taken.extend(rest);
            self.waiting = true;
        }
        self.taken = taken;
        self.client_loaded_event(play);
        if let Some(connection) = &play.connection {
            state.flying = connection.flying;
        }
        if disconnected {
            return Handled::Disconnected;
        }
        if self.sink.is_closed() {
            Handled::Disconnected
        } else if self.sink.reconfigure_requested() {
            Handled::Reconfigure
        } else {
            Handled::Ok
        }
    }

    /// Takes this tick's packets (at most `budget`) into `taken` unless they are taken already.
    pub(super) fn take_tick(&mut self, budget: usize) {
        if self.taken_ahead.is_none() {
            self.put_back_waiting();
            self.taken.clear();
            let result = self.inbound.take_with_drops(budget, &mut self.taken);
            // A burst (a lag spike's backlog) left a large buffer: a quiet tick releases it,
            // so idle players do not keep a full tick budget each and a busy one keeps it.
            if self.taken.len() <= TAKEN_KEEP && self.taken.capacity() > 2 * TAKEN_KEEP {
                self.taken.shrink_to(TAKEN_KEEP);
            }
            self.taken_ahead = Some(result.is_err());
            let ticks = &mut self.movement.dropped_position_ticks;
            *ticks = if result == Ok(true) {
                ticks.saturating_add(1)
            } else {
                0
            };
        }
    }

    /// Takes this tick's packets and handles their chat messages, commands and chat acks
    /// first, so the world runs the queued requests before the tick's other packets: Vanilla
    /// runs these through `MinecraftServer.execute` between ticks, while the game packets of
    /// the same time wait for the next tick's `processQueuedPackets` (a command sent right
    /// after a block use sees the world before it).
    pub fn handle_chat_ahead(&mut self, budget: usize, chat: ChatContext<'_>) {
        self.take_tick(budget);
        if !self.taken.iter().any(|i| is_chat(&i.packet)) {
            return;
        }
        let taken = std::mem::take(&mut self.taken);
        let mut rest = Vec::with_capacity(taken.len());
        for inbound in taken {
            if self.kick_ahead.is_some() || !is_chat(&inbound.packet) {
                rest.push(inbound);
                continue;
            }
            if let Some(recorded) = &mut self.recorded {
                recorded.packets.push(inbound.packet.clone());
            }
            // `resetLastActionTime` of `tryHandleChat`, as in [`Connection::handle`].
            let acts = match inbound.packet {
                ServerboundPlay::ChatAck(_) => false,
                ServerboundPlay::Chat(_) => self.chat.inbox().visibility != ChatVisibility::Hidden,
                _ => true,
            };
            if acts {
                self.last_action = hybrid_platform::time::now();
            }
            if let Err(kick) = self.handle_chat(inbound.packet, chat) {
                self.kick_ahead = Some(kick);
            }
        }
        self.taken = rest;
    }

    /// The packets of this tick that waited for the queued entity actions, once the world ran
    /// them (Vanilla handles each packet in order: a bow released before a drop shoots first).
    /// Nothing waits: nothing happens.
    pub fn resume_packets(
        &mut self,
        state: &mut PlayerState,
        ctx: MoveContext<'_>,
        chat: ChatContext<'_>,
        play: &mut PlayContext<'_>,
    ) -> Handled {
        if !std::mem::take(&mut self.waiting) {
            return Handled::Ok;
        }
        let taken = std::mem::take(&mut self.taken);
        self.handle_taken(taken, false, state, ctx, chat, play)
    }

    /// Packets of this tick wait for the queued entity actions
    /// ([`Connection::resume_packets`]).
    pub fn waiting(&self) -> bool {
        self.waiting
    }

    /// Whether `packet` needs the result of a queued action or would change its inputs.
    pub(super) fn waits_for_actions(&self, packet: &ServerboundPlay) -> bool {
        if self.entity_actions.is_empty() {
            return false;
        }
        // A hit can stop sprinting before the move charges exhaustion. A later position
        // must also not change the reach of an earlier interaction.
        if matches!(
            packet,
            ServerboundPlay::MovePlayerPos(_) | ServerboundPlay::MovePlayerPosRot(_)
        ) {
            return self.entity_actions.iter().any(|a| {
                matches!(
                    a,
                    EntityAction::Attack { .. } | EntityAction::Interact { .. }
                )
            });
        }
        changes_inventory(packet) && self.entity_actions.iter().any(EntityAction::uses_inventory)
    }

    /// Packets that waited and were not handled in their tick (the world's rounds ran out)
    /// go back in front of the queue for the next tick.
    pub(super) fn put_back_waiting(&mut self) {
        if std::mem::take(&mut self.waiting) {
            self.inbound.put_back(self.taken.drain(..));
        }
    }
}

impl EntityAction {
    /// Whether the action reads or changes the player's stacks when the world runs it: a later
    /// packet of the tick that changes them at once waits for it
    /// ([`Connection::resume_packets`]).
    pub fn uses_inventory(&self) -> bool {
        !matches!(
            self,
            EntityAction::Punch
                | EntityAction::Spectate(_)
                | EntityAction::OpenVehicleInventory
                | EntityAction::BindToFence(_)
                | EntityAction::StopUsing { .. }
        )
    }
}

/// The packets Vanilla handles off the tick's packet queue ([`Connection::handle_chat_ahead`]).
fn is_chat(packet: &ServerboundPlay) -> bool {
    matches!(
        packet,
        ServerboundPlay::Chat(_)
            | ServerboundPlay::ChatCommand(_)
            | ServerboundPlay::ChatCommandSigned(_)
            | ServerboundPlay::ChatAck(_)
    )
}

/// The packets whose handlers change the player's stacks at once: drops, the menus (clicks,
/// closing, recipes, trades, buttons, renames), creative slots, picks, books, bundles and
/// item uses (`SWAP_ITEM_WITH_OFFHAND` and `set_carried_item` are undone around the queued
/// actions instead, see [`super::HeldAt`]).
fn changes_inventory(packet: &ServerboundPlay) -> bool {
    match packet {
        ServerboundPlay::PlayerAction(p) => !matches!(
            p.action,
            DigAction::SwapItemWithOffhand | DigAction::ReleaseUseItem
        ),
        ServerboundPlay::ContainerClick(_)
        | ServerboundPlay::ContainerClose(_)
        | ServerboundPlay::ContainerButtonClick(_)
        | ServerboundPlay::ContainerSlotStateChanged(_)
        | ServerboundPlay::PlaceRecipe(_)
        | ServerboundPlay::SelectTrade(_)
        | ServerboundPlay::RenameItem(_)
        | ServerboundPlay::SetBeacon(_)
        | ServerboundPlay::SetCreativeModeSlot(_)
        | ServerboundPlay::PickItemFromBlock(_)
        | ServerboundPlay::EditBook(_)
        | ServerboundPlay::SelectBundleItem(_)
        | ServerboundPlay::UseItem(_)
        | ServerboundPlay::UseItemOn(_) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use hybrid_protocol::packets::play::serverbound::{ChatCommand, Hand, UseItemOn};
    use hybrid_protocol::sets::ServerboundPlay;
    use hybrid_protocol::{Inbound, inbound_queue};

    use super::super::{ChatContext, Connection};
    use crate::player::ChatRequest;
    use crate::player::chat::ChatSettings;

    /// The stacks a queued use sees are those of its packet, whatever hotbar slots were swapped
    /// with the offhand since, and none is lost or doubled on the way back.
    #[test]
    fn a_queued_use_sees_the_hands_of_its_packet_after_any_swaps() {
        use crate::inventory::PlayerInventory;
        use crate::item::ItemStack;
        use crate::player::{EntityAction, HeldAt};
        let stack = |count| ItemStack {
            item: 1,
            count,
            patch: None,
        };
        let mut inventory = PlayerInventory::default();
        for (slot, count) in inventory.items.iter_mut().take(9).zip(1..) {
            *slot = stack(count);
        }
        inventory.offhand = stack(10);
        let at_packet = (inventory.items.clone(), inventory.offhand.clone());
        let mut action = EntityAction::StartUsing(Hand::MainHand, HeldAt::new(0));
        for slot in [0, 1, 0, 5, 5, 8, 1] {
            inventory.selected = slot;
            inventory.swap_hands();
            action.hands_swapped(slot);
        }
        let now = (inventory.items.clone(), inventory.offhand.clone());
        let held = action.held().expect("a use");
        held.undo_swaps(&mut inventory);
        assert_eq!(
            (&inventory.items, &inventory.offhand),
            (&at_packet.0, &at_packet.1)
        );
        // The use takes one item of the main hand.
        inventory.items[0].count = 0;
        held.redo_swaps(&mut inventory);
        let mut expected = now;
        for s in expected.0.iter_mut().chain([&mut expected.1]) {
            if s.count == 1 {
                s.count = 0;
            }
        }
        assert_eq!(
            (&inventory.items, &inventory.offhand),
            (&expected.0, &expected.1)
        );
    }

    #[test]
    fn filtered_spectator_positions_resync_only_after_repeated_drops() {
        use hybrid_base::Vec3;
        use hybrid_protocol::packets::play::serverbound::{MoveFlags, MovePlayerPos};
        let (tx, inbound) = inbound_queue(8);
        let pos = Vec3::new(9219.5, 102.0, -4377.5);
        let mut conn = Connection::new(
            std::sync::Arc::new(crate::player::NoSink),
            inbound,
            pos,
            false,
            false,
            &ChatSettings::default(),
            std::sync::Arc::default(),
        );
        conn.movement.mark_client_loaded();
        let mut body = crate::player::Body {
            pos,
            velocity: Vec3::ZERO,
            y_rot: 90.0,
            x_rot: 0.0,
            on_ground: false,
            horizontal_collision: false,
            fall_flying: false,
        };
        let mut tick = |free_flight| {
            conn.movement.tick(&body);
            conn.take_tick(8);
            conn.taken_ahead = None;
            conn.movement
                .sync_filtered_flight(free_flight, &mut body, conn.sink.as_ref());
            conn.movement.pending_teleport()
        };
        for _ in 0..4 {
            tx.position_dropped();
            assert_eq!(tick(false), None);
        }
        for _ in 0..8 {
            tx.position_dropped();
        }
        assert_eq!(tick(true), None);
        tx.position_dropped();
        assert!(tx.try_send(Inbound {
            seq: 1,
            packet: ServerboundPlay::MovePlayerPos(MovePlayerPos {
                x: pos.x,
                y: pos.y,
                z: pos.z,
                flags: MoveFlags::default(),
            }),
        }));
        assert_eq!(tick(true), None);
        for _ in 0..2 {
            tx.position_dropped();
            assert_eq!(tick(true), None);
        }
        tx.position_dropped();
        let correction = tick(true);
        assert_eq!(correction.map(|(_, target)| target), Some(pos));
        for _ in 0..4 {
            tx.position_dropped();
            assert_eq!(tick(true), correction);
        }
    }

    /// A command sent right after a block use in the same tick runs first, as Vanilla runs
    /// commands between ticks and block uses at the next tick's start (a probe of the flint
    /// and steel's damage sees it before the use).
    #[test]
    fn commands_run_before_the_ticks_other_packets() {
        let (tx, inbound) = inbound_queue(16);
        let settings = ChatSettings::default();
        let mut conn = Connection::new(
            std::sync::Arc::new(crate::player::NoSink),
            inbound,
            hybrid_base::Vec3::ZERO,
            true,
            true,
            &settings,
            std::sync::Arc::default(),
        );
        let use_on = ServerboundPlay::UseItemOn(UseItemOn {
            hand: Hand::MainHand,
            pos: hybrid_protocol::types::BlockPos { x: 0, y: 0, z: 0 },
            face: 1,
            cursor_x: 0.5,
            cursor_y: 1.0,
            cursor_z: 0.5,
            inside: false,
            world_border_hit: false,
            sequence: 1,
        });
        let command = ServerboundPlay::ChatCommand(ChatCommand {
            command: "data get entity @s SelectedItem.components".to_owned(),
        });
        for (seq, packet) in (0u64..).zip([use_on, command]) {
            assert!(tx.try_send(Inbound { seq, packet }));
        }
        let chat = ChatContext {
            uuid: 1,
            name: "Lighter",
            settings: &settings,
        };
        conn.handle_chat_ahead(16, chat);
        assert!(matches!(
            conn.chat.requests.as_slice(),
            [ChatRequest::Command { command, signed: None }] if command.starts_with("data get")
        ));
        assert!(matches!(
            conn.taken.as_slice(),
            [Inbound {
                packet: ServerboundPlay::UseItemOn(_),
                ..
            }]
        ));
        assert_eq!(conn.taken_ahead, Some(false));
    }

    /// Packets that came after the server decided the tick's joint input phase: the first that
    /// needs the phase and all after it wait for the next tick in their order.
    #[test]
    fn held_packets_keep_their_order_for_the_next_tick() {
        use crate::player::input_class::{ACT, MOVE};
        use hybrid_protocol::packets::play::serverbound::{ClientTickEnd, ContainerClose};
        let (tx, inbound) = inbound_queue(8);
        let mut conn = Connection::new(
            std::sync::Arc::new(crate::player::NoSink),
            inbound,
            hybrid_base::Vec3::ZERO,
            true,
            true,
            &ChatSettings::default(),
            std::sync::Arc::default(),
        );
        let close = ServerboundPlay::ContainerClose(ContainerClose { container_id: 1 });
        let end = ServerboundPlay::ClientTickEnd(ClientTickEnd);
        for (seq, packet) in (0u64..).zip([end.clone(), close, end]) {
            assert!(tx.try_send(Inbound { seq, packet }));
        }
        let seqs = |conn: &Connection| conn.taken.iter().map(|i| i.seq).collect::<Vec<_>>();
        conn.take_tick(8);
        assert!(conn.hold_input(ACT));
        assert_eq!(seqs(&conn), [0]);
        assert!(tx.try_send(Inbound {
            seq: 3,
            packet: ServerboundPlay::ClientTickEnd(ClientTickEnd),
        }));
        conn.taken_ahead = None;
        conn.take_tick(8);
        assert_eq!(seqs(&conn), [1, 2, 3]);
        assert!(conn.hold_input(MOVE));
        assert_eq!(seqs(&conn), [1]);
    }
}
