//! Plugin events of the play packets that report what the client does: moves (Bukkit's
//! `PlayerMoveEvent`), and the events for the client's options, its loaded world,
//! its keys, arm swings and recipe book settings. Each asks the hooks first, so nothing is
//! built while no plugin listens.

use crate::hooks::EventKind;
use hybrid_data::names;
use hybrid_protocol::packets::play::serverbound::Input;

use super::{Connection, PlayerState};
use crate::player::play::PlayContext;
use crate::player::{ClientInformation, MainHand};

impl Connection {
    /// Bukkit's `PlayerMoveEvent` after a movement packet that moved or turned the player
    /// (not while a teleport waits for its confirmation, nor for passengers): cancelled, the
    /// player goes back to the event's `from` (where it was unless a handler moved it there;
    /// the move counts for nothing, as on Paper also not for `clientIsFloating`: `floating`
    /// is the state before the packet); a changed destination teleports it there.
    #[allow(
        clippy::float_cmp,
        reason = "any change of the client's exact angles is a turn"
    )]
    pub(super) fn player_move(
        &mut self,
        before: super::super::movement::Body,
        moves: usize,
        floating: super::super::floating::Floating,
        body: &mut super::super::movement::Body,
        play: &mut PlayContext<'_>,
    ) {
        use crate::hooks::codes::move_flag as event_move;
        if !play.hooks.wants(EventKind::PlayerMove)
            || self.movement.passenger
            || self.movement.awaiting_teleport()
            || (body.pos == before.pos && body.y_rot == before.y_rot && body.x_rot == before.x_rot)
        {
            return;
        }
        let from = crate::hooks::Place::looking(before.pos, before.y_rot, before.x_rot);
        let to = crate::hooks::Place::looking(body.pos, body.y_rot, body.x_rot);
        let mut ev = crate::hooks::Event {
            entity: play.actor.uuid,
            entity_type: names::entity_type::PLAYER.to_owned(),
            from,
            to,
            ..crate::hooks::Event::new(EventKind::PlayerMove)
        };
        if body.on_ground {
            ev.flags |= event_move::ON_GROUND;
        }
        if body.horizontal_collision {
            ev.flags |= event_move::HORIZONTAL_COLLISION;
        }
        if let Some(connection) = &mut play.connection {
            connection.teleport = self.movement.pending_teleport().map(|(id, _)| id);
        }
        play.event_play(
            &mut ev,
            crate::player::play::PacketMotion {
                movement: &mut self.movement,
                body,
                sink: self.sink.as_ref(),
            },
        );
        if self.movement.awaiting_teleport() {
            self.movement.moves.truncate(moves);
            return;
        }
        let sink = self.sink.as_ref();
        if ev.cancelled {
            self.movement.moves.truncate(moves);
            self.movement.floating = floating;
            let (pos, y_rot, x_rot) = (ev.from != from && ev.from.world.is_none())
                .then(|| super::super::movement::checked_place(&ev.from))
                .flatten()
                .unwrap_or((before.pos, before.y_rot, before.x_rot));
            self.movement.teleport(body, pos, y_rot, x_rot, sink);
        } else if ev.to != to
            && ev.to.world.is_none()
            && let Some((pos, y_rot, x_rot)) = super::super::movement::checked_place(&ev.to)
        {
            self.movement.teleport(body, pos, y_rot, x_rot, sink);
        }
    }

    /// Paper's `PlayerClientLoadedWorldEvent`: once per `player_loaded` (or the end of the
    /// wait for it) after joining or respawning (`PLAYER_CLIENT_LOADED`).
    pub(super) fn client_loaded_event(&mut self, play: &mut PlayContext<'_>) {
        let Some(timed_out) = self.movement.take_loaded_event() else {
            return;
        };
        if play.hooks.wants(EventKind::PlayerClientLoaded) {
            let kind = EventKind::PlayerClientLoaded;
            play.player_event(kind, |_, e| {
                e.flags = u32::from(timed_out);
            });
        }
    }

    /// Bukkit's `PlayerInputEvent` for a `player_input` of a loaded client (`PLAYER_INPUT`).
    pub(super) fn input_event(play: &mut PlayContext<'_>, input: Input) {
        use crate::hooks::codes::input_key as key;
        if !play.hooks.wants(EventKind::PlayerInput) {
            return;
        }
        let keys = [
            (input.forward, key::FORWARD),
            (input.backward, key::BACKWARD),
            (input.left, key::LEFT),
            (input.right, key::RIGHT),
            (input.jump, key::JUMP),
            (input.shift, key::SNEAK),
            (input.sprint, key::SPRINT),
        ]
        .into_iter()
        .filter(|&(held, _)| held)
        .fold(0, |keys, (_, bit)| keys | bit);
        play.player_event(EventKind::PlayerInput, |_, e| {
            e.flags = keys;
        });
    }

    /// Paper's `PlayerArmSwingEvent` for the main hand's swing of a `swing` packet
    /// (`PLAYER_ARM_SWING`): whether the swing is shown (not cancelled).
    pub(super) fn arm_swing_event(
        play: &mut PlayContext<'_>,
        motion: crate::player::play::PacketMotion<'_>,
    ) -> bool {
        let kind = EventKind::PlayerArmSwing;
        !play.hooks.wants(kind)
            || play
                .player_event_in_packet(kind, Some(motion), |_, e| {
                    e.cause = crate::hooks::codes::hand::MAIN;
                })
                .is_none_or(|e| !e.cancelled)
    }

    /// Bukkit's `PlayerRecipeBookSettingsChangeEvent` (`PLAYER_RECIPE_BOOK_SETTINGS`).
    pub(super) fn recipe_book_settings_event(
        play: &mut PlayContext<'_>,
        book: i32,
        open: bool,
        filtering: bool,
    ) {
        let kind = EventKind::PlayerRecipeBookSettings;
        if !play.hooks.wants(kind) {
            return;
        }
        play.player_event(kind, |_, e| {
            e.cause = u32::try_from(book).unwrap_or(0);
            e.flags = u32::from(open) | u32::from(filtering) << 1;
        });
    }
}

/// Paper's `PlayerClientOptionsChangeEvent` and `PlayerLocaleChangeEvent`
/// (`ServerPlayer.updateOptions`) for the `client_information` a player sent this tick
/// (`PLAYER_CLIENT_OPTIONS`, `PLAYER_LOCALE_CHANGE`).
pub fn client_options(
    level: &crate::state::Level,
    player: u128,
    before: &ClientInformation,
    state: &PlayerState,
) {
    super::super::locale_change(level, player, before, state);
    let kind = EventKind::PlayerClientOptions;
    let (Some(client), Some(hooks)) = (&state.client, level.hooks_for(kind)) else {
        return;
    };
    let mut ev = client_options_event(player, client);
    hooks.event(crate::hooks::HookWorld::of(level), &mut ev);
}

/// The `PLAYER_CLIENT_OPTIONS` event of a player's options (the server also fires one with
/// the options of the configuration when the player joins).
pub fn client_options_event(player: u128, client: &ClientInformation) -> crate::hooks::Event {
    crate::hooks::Event {
        entity: player,
        entity_type: names::entity_type::PLAYER.to_owned(),
        key: client.language.clone(),
        value: i64::from(client.view_distance),
        cause: u32::try_from(client.chat_visibility.id()).unwrap_or(0),
        extra: i64::from(client.model_customisation),
        pos: hybrid_base::BlockPos::new(
            i32::from(client.main_hand == MainHand::Right),
            client.particle_status.id(),
            0,
        ),
        flags: u32::from(client.chat_colors)
            | u32::from(client.text_filtering) << 1
            | u32::from(client.allows_listing) << 2,
        ..crate::hooks::Event::new(EventKind::PlayerClientOptions)
    }
}
