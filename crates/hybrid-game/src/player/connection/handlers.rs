//! Player actions, container clicks, trades, item renaming and chat sessions of a connection.

use super::super::chat::{ChatSession, is_chat_message_illegal};
use super::super::movement::Kick;
use super::super::play::PlayContext;
use super::{
    AdminRequest, ChatContext, ChatRequest, Connection, EntityAction, chat_validation_failed,
    clone_item, play_bundle_sounds,
};
use crate::block::technical;
use crate::inventory::ClickContext;
use hybrid_base::BlockPos;
use hybrid_protocol::chat::{ChatSessionData, LastSeenUpdate, MessageSignature};
use hybrid_protocol::packets::common::ChatVisibility;
use hybrid_protocol::packets::play::clientbound::SetHeldSlot;
use hybrid_protocol::packets::play::clientbound::SystemChat;
use hybrid_protocol::packets::play::serverbound::DigAction;
use hybrid_protocol::text::{Color, Component, NamedColor};

impl Connection {
    /// The edit packets of the technical blocks: run on the player's level with the player as
    /// the editor.
    pub(super) fn technical(
        &self,
        play: &mut PlayContext<'_>,
        f: impl FnOnce(&mut crate::state::Level, &technical::Editor<'_>),
    ) {
        let actor = &play.actor;
        let editor = technical::Editor {
            player: actor.entity,
            uuid: actor.uuid,
            allowed: technical::can_use_game_master_blocks(
                actor.game_mode == hybrid_config::GameMode::Creative,
                actor.permission_level,
            ),
            permission_level: actor.permission_level,
            sink: self.sink.as_ref(),
        };
        if let Some(level) = play.level.level_mut() {
            f(level, &editor);
        }
    }

    /// Queues an operator screen request. The queue is bounded like the other per-tick
    /// request lists; requests beyond the bound are dropped.
    pub(super) fn admin(&mut self, request: AdminRequest) {
        if self.chat.requests.len() < 64 {
            self.chat.requests.push(ChatRequest::Admin(request));
        }
    }

    /// `handlePlayerAction`.
    pub(super) fn handle_player_action(
        &mut self,
        p: &hybrid_protocol::packets::play::serverbound::PlayerActionPacket,
        play: &mut PlayContext<'_>,
    ) {
        let spectator = play.actor.game_mode == hybrid_config::GameMode::Spectator;
        match p.action {
            DigAction::SwapItemWithOffhand => {
                // Bukkit's `PlayerSwapHandItemsEvent`: cancelled, the hands stay.
                if !spectator
                    && !play
                        .player_event(crate::hooks::EventKind::PlayerSwapHands, |play, e| {
                            e.item = crate::hooks::item_snbt(play.inventory.selected_item());
                            e.other_item = crate::hooks::item_snbt(&play.inventory.offhand);
                        })
                        .is_some_and(|e| e.cancelled)
                {
                    let main = play.inventory.selected_item().clone();
                    let off = play.inventory.offhand.clone();
                    play.inventory.swap_hands();
                    // The item uses queued before see the hands unswapped.
                    let slot = play.inventory.selected;
                    for action in &mut self.entity_actions {
                        action.hands_swapped(slot);
                    }
                    // `setItemInHand` of the offhand, then of the main hand: each runs
                    // `onEquipItem` (a shield put into the offhand plays its equip sound,
                    // seeded by the player's random).
                    let on_equip = super::super::play::on_equip_item;
                    on_equip(play, crate::item::EquipmentSlot::OffHand, &off, &main);
                    on_equip(play, crate::item::EquipmentSlot::MainHand, &main, &off);
                    if self.entity_actions.len() < 16 {
                        self.entity_actions.push(EntityAction::StopUsing {
                            main_hand_only: false,
                        });
                    }
                }
            }
            DigAction::DropItem | DigAction::DropAllItems => {
                // `ServerPlayer.drop(all)`: the swing comes with a dropped stack
                // (`LivingEntity.drop`), then `resetAttackStrengthTicker`.
                let spectator = play.actor.game_mode == hybrid_config::GameMode::Spectator;
                self.play
                    .drop_selected(play, p.action == DigAction::DropAllItems);
                if !spectator && self.entity_actions.len() < 16 {
                    self.entity_actions.push(EntityAction::Punch);
                }
            }
            DigAction::ReleaseUseItem => {
                if self.entity_actions.len() < 16 {
                    let a = &play.actor;
                    self.entity_actions.push(EntityAction::ReleaseUseItem {
                        held: super::HeldAt::new(play.inventory.selected),
                        known_movement: self.movement.known_movement,
                        pos: a.pos,
                        rot: (a.y_rot, a.x_rot),
                        on_ground: a.on_ground,
                    });
                }
            }
            // `ServerPlayer.cancelUsingItem`: stops using without the release effect.
            DigAction::CancelUseItem => {
                if self.entity_actions.len() < 16 {
                    self.entity_actions.push(EntityAction::StopUsing {
                        main_hand_only: false,
                    });
                }
            }
            DigAction::Stab => {
                if self.entity_actions.len() < 16 {
                    self.entity_actions.push(EntityAction::Stab);
                }
            }
            DigAction::StartDestroyBlock
            | DigAction::ChangeDestroyDirection
            | DigAction::AbortDestroyBlock
            | DigAction::StopDestroyBlock => {
                let pos = p.pos;
                self.play.handle_action(
                    play,
                    p.action,
                    pos,
                    p.direction,
                    p.sequence,
                    self.sink.as_ref(),
                );
                if let Some((at, state)) = self.play.hit_block.take()
                    && self.entity_actions.len() < 16
                {
                    self.entity_actions.push(EntityAction::HitBlock(at, state));
                }
            }
        }
    }

    /// `handleContainerClick` for the open container menu, with the player's living data in
    /// its level for the plugins' handlers ([`PlayContext::acting`]).
    fn container_menu_click(
        &mut self,
        p: &hybrid_protocol::packets::play::serverbound::ContainerClick,
        play: &mut PlayContext<'_>,
    ) {
        let sink = self.sink.as_ref();
        let actor = play.actor;
        let PlayContext {
            level,
            inventory,
            drops,
            survival,
            hooks,
            ..
        } = play;
        let hooks = *hooks;
        let Some(level) = level.level_mut() else {
            return;
        };
        if actor.game_mode == hybrid_config::GameMode::Spectator || actor.dead {
            crate::menu::container::with_view(inventory, level, actor.pos, None, None, |view| {
                crate::menu::send_all(view, sink);
            });
            return;
        }
        let in_range = |pos| actor.within_block_range(pos, 4.0);
        if !crate::menu::container::still_valid(inventory, level, actor.entity, &in_range, &|b| {
            actor.within_entity_range(b, 4.0)
        }) {
            log::debug!("A player interacted with an invalid menu");
            return;
        }
        let acting = level.entities.acting.is_some();
        let (xp, random) = survival
            .as_deref_mut()
            .map(|s| (&mut s.xp, &mut s.random))
            .unzip();
        crate::menu::container::with_view(inventory, level, actor.pos, xp, random, |view| {
            view.acting = acting;
            if !crate::menu::is_valid_slot_index(view, p.slot) {
                log::debug!("A player clicked invalid slot index {}", p.slot);
                return;
            }
            if view.menu.shared.is_some()
                && crate::menu::shared_click::park(
                    view, hooks, actor.uuid, p.slot, p.button, p.input,
                )
            {
                return;
            }
            // Plugins may cancel the click: nothing changes, the client is corrected.
            let writes = view.level.plugin_writes();
            if !view.click_events(
                Some(play.data),
                hooks,
                actor.uuid,
                p.slot,
                p.button,
                p.input,
            ) {
                crate::menu::send_all(view, sink);
                return;
            }
            // Their handlers may have changed the world under the click (the menu's
            // block entity replaced or gone, its contents dropped): the click runs only on
            // a menu that is still valid, else it is skipped and the client corrected (the
            // menu closes with the next `stillValid`). The click itself reads the slots
            // live, never a copy from before the event.
            if !view.still_valid_after(writes, actor.entity, &in_range, &|b| {
                actor.within_entity_range(b, 4.0)
            }) {
                crate::menu::send_all(view, sink);
                return;
            }
            // `hasInfiniteMaterials` is read live: a handler may have changed the game mode.
            let mode = view.level.entities.acting.as_deref();
            let mode = mode.map_or(actor.game_mode, crate::player::Acting::game_mode);
            let ctx = ClickContext {
                infinite: mode == hybrid_config::GameMode::Creative,
            };
            let full_resync = p.state_id != view.menu.state.state_id();
            view.menu.state.suppress_remote = true;
            crate::menu::container::click(
                Some(play.data),
                view,
                p.slot,
                p.button,
                p.input,
                ctx,
                drops,
            );
            view.flush_result_updates(sink);
            crate::menu::receive_predictions(&mut view.menu.state, &p.changed, &p.carried);
            view.menu.state.suppress_remote = false;
            if full_resync {
                crate::menu::broadcast_full_state(view, sink);
            } else {
                crate::menu::broadcast_changes(view, sink);
            }
        });
    }

    /// `handleContainerButtonClick`.
    pub(super) fn container_button(
        &mut self,
        container_id: i32,
        button: i32,
        play: &mut PlayContext<'_>,
    ) {
        let sink = self.sink.as_ref();
        let actor = play.actor;
        if actor.game_mode == hybrid_config::GameMode::Spectator
            || play
                .inventory
                .container
                .as_ref()
                .is_none_or(|m| m.state.container_id != container_id)
        {
            return;
        }
        let PlayContext {
            level,
            inventory,
            survival,
            drops,
            ..
        } = play;
        let Some(level) = level.level_mut() else {
            return;
        };
        let in_range = |pos| actor.within_block_range(pos, 4.0);
        if !crate::menu::container::still_valid(inventory, level, actor.entity, &in_range, &|b| {
            actor.within_entity_range(b, 4.0)
        }) {
            log::debug!("A player interacted with an invalid menu");
            return;
        }
        let may_build = actor.game_mode != hybrid_config::GameMode::Adventure;
        let (xp, random) = survival
            .as_deref_mut()
            .map(|s| (&mut s.xp, &mut s.random))
            .unzip();
        let acting = level.entities.acting.is_some();
        crate::menu::container::with_view(inventory, level, actor.pos, xp, random, |view| {
            view.acting = acting;
            view.menu.may_build = may_build;
            // `player.hasInfiniteMaterials()` as of now, not of the last slot click.
            view.menu.state.creative = actor.game_mode == hybrid_config::GameMode::Creative;
            if view.button(Some(play.data), button, drops) {
                crate::menu::broadcast_changes(view, sink);
            }
        });
    }

    /// `handleContainerSlotStateChanged`: a crafter slot is enabled or disabled.
    #[allow(
        clippy::unused_self,
        reason = "Vanilla instance method, kept as a method of its type like in Java"
    )]
    pub(super) fn container_slot_state(
        &mut self,
        slot: i32,
        container_id: i32,
        enabled: bool,
        play: &mut PlayContext<'_>,
    ) {
        let actor = play.actor;
        if actor.game_mode == hybrid_config::GameMode::Spectator
            || play
                .inventory
                .container
                .as_ref()
                .is_none_or(|m| m.state.container_id != container_id)
        {
            return;
        }
        let PlayContext {
            level, inventory, ..
        } = play;
        let Some(level) = level.level_mut() else {
            return;
        };
        crate::menu::container::with_view(inventory, level, actor.pos, None, None, |view| {
            view.crafter_slot_state(slot, enabled);
        });
    }

    /// `handleSetBeaconPacket`: the powers of the open beacon menu; powers the beacon cannot
    /// give or a missing payment kick the player.
    #[allow(
        clippy::unused_self,
        reason = "Vanilla instance method, kept as a method of its type like in Java"
    )]
    pub(super) fn set_beacon(
        &mut self,
        primary: Option<i32>,
        secondary: Option<i32>,
        play: &mut PlayContext<'_>,
    ) -> Result<(), Kick> {
        let actor = play.actor;
        let PlayContext {
            level, inventory, ..
        } = play;
        let Some(level) = level.level_mut() else {
            return Ok(());
        };
        if inventory
            .container
            .as_ref()
            .is_none_or(|m| m.kind != crate::menu::container::MenuKind::Beacon)
        {
            return Ok(());
        }
        let in_range = |pos| actor.within_block_range(pos, 4.0);
        if !crate::menu::container::still_valid(inventory, level, actor.entity, &in_range, &|b| {
            actor.within_entity_range(b, 4.0)
        }) {
            log::debug!("A player interacted with an invalid menu");
            return Ok(());
        }
        let updated =
            crate::menu::container::with_view(inventory, level, actor.pos, None, None, |view| {
                view.update_beacon(primary, secondary)
            });
        if updated == Some(false) {
            log::warn!("A player tried to set invalid beacon effects");
            return Err(Kick(Box::new(Component::translatable(
                "multiplayer.disconnect.generic",
                vec![],
            ))));
        }
        Ok(())
    }

    /// `handleSelectTrade`: the offer picked in the open merchant menu.
    pub(super) fn select_trade(&mut self, item: i32, play: &mut PlayContext<'_>) {
        let sink = self.sink.as_ref();
        let actor = play.actor;
        let PlayContext {
            level, inventory, ..
        } = play;
        let Some(level) = level.level_mut() else {
            return;
        };
        if inventory
            .container
            .as_ref()
            .is_none_or(|m| m.kind != crate::menu::container::MenuKind::Merchant)
        {
            return;
        }
        let in_range = |pos| actor.within_block_range(pos, 4.0);
        if !crate::menu::container::still_valid(inventory, level, actor.entity, &in_range, &|b| {
            actor.within_entity_range(b, 4.0)
        }) {
            log::debug!("A player interacted with an invalid menu");
            return;
        }
        crate::menu::container::with_view(inventory, level, actor.pos, None, None, |view| {
            view.menu.state.creative = actor.game_mode == hybrid_config::GameMode::Creative;
            view.merchant_select(Some(play.data), item);
            view.flush_result_updates(sink);
            crate::menu::broadcast_changes(view, sink);
        });
    }

    /// `handleRenameItem`: the anvil's name field.
    #[allow(
        clippy::unused_self,
        reason = "Vanilla instance method, kept as a method of its type like in Java"
    )]
    pub(super) fn rename_item(&mut self, name: &str, play: &mut PlayContext<'_>) {
        let actor = play.actor;
        let PlayContext {
            level,
            inventory,
            survival,
            ..
        } = play;
        let Some(level) = level.level_mut() else {
            return;
        };
        if inventory
            .container
            .as_ref()
            .is_none_or(|m| m.kind != crate::menu::container::MenuKind::Anvil)
        {
            return;
        }
        let in_range = |pos| actor.within_block_range(pos, 4.0);
        if !crate::menu::container::still_valid(inventory, level, actor.entity, &in_range, &|b| {
            actor.within_entity_range(b, 4.0)
        }) {
            log::debug!("A player interacted with an invalid menu");
            return;
        }
        let (xp, random) = survival
            .as_deref_mut()
            .map(|s| (&mut s.xp, &mut s.random))
            .unzip();
        let acting = level.entities.acting.is_some();
        crate::menu::container::with_view(inventory, level, actor.pos, xp, random, |view| {
            view.acting = acting;
            view.menu.state.creative = actor.game_mode == hybrid_config::GameMode::Creative;
            view.rename(Some(play.data), name);
        });
    }

    /// `handleContainerClick`: clicks go to the open menu with that id.
    pub(super) fn container_click(
        &mut self,
        p: &hybrid_protocol::packets::play::serverbound::ContainerClick,
        play: &mut PlayContext<'_>,
    ) {
        if let Some(open) = &play.inventory.container {
            if p.container_id == open.state.container_id {
                play.acting(|play| self.container_menu_click(p, play));
                let sounds = play
                    .inventory
                    .container
                    .as_mut()
                    .map(|c| std::mem::take(&mut c.state.sounds))
                    .unwrap_or_default();
                play_bundle_sounds(play, sounds);
            }
            return;
        }
        if p.container_id != 0 {
            return;
        }
        let sink = self.sink.as_ref();
        if play.actor.game_mode == hybrid_config::GameMode::Spectator || play.actor.dead {
            play.inventory.send_all(sink);
            return;
        }
        // `isValidSlotIndex`: -1, -999 or a slot of the menu.
        let valid = p.slot == -1
            || p.slot == -999
            || usize::try_from(p.slot).is_ok_and(|s| s < crate::inventory::MENU_SLOTS);
        if !valid {
            log::debug!("A player clicked invalid slot index {}", p.slot);
            return;
        }
        // Plugins may cancel the click: nothing changes, the client is corrected.
        if !play.acting(|play| {
            let (data, hooks, player) = (Some(play.data), play.hooks, play.actor.uuid);
            let click = (p.slot, p.button, p.input);
            match play.level.level_mut() {
                Some(level) => {
                    let mut menu = crate::player::acting::OwnMenu {
                        inventory: &mut *play.inventory,
                        level,
                    };
                    crate::inventory::click_events(&mut menu, data, hooks, player, click)
                }
                None => crate::inventory::click_events(play.inventory, data, hooks, player, click),
            }
        }) {
            play.inventory.send_all(sink);
            return;
        }
        let full_resync = p.state_id != play.inventory.state_id();
        let ctx = ClickContext {
            infinite: play.actor.game_mode == hybrid_config::GameMode::Creative,
        };
        play.inventory.menu.suppress_remote = true;
        play.inventory
            .click(Some(play.data), p.slot, p.button, p.input, ctx, play.drops);
        super::super::play::flush_equips(play);
        let sounds = std::mem::take(&mut play.inventory.menu.sounds);
        play_bundle_sounds(play, sounds);
        play.craft_prepare_event();
        play.inventory.flush_result_updates(sink);
        play.inventory.receive_predictions(&p.changed, &p.carried);
        play.inventory.menu.suppress_remote = false;
        if full_resync {
            play.inventory.broadcast_full_state(sink);
        } else {
            play.inventory.broadcast_changes(sink);
        }
    }

    /// `handlePickItemFromBlock` (middle click).
    pub(in crate::player) fn pick_item_from_block(
        &mut self,
        pos: BlockPos,
        include_data: bool,
        play: &mut PlayContext<'_>,
    ) {
        if !play.actor.within_block_range(pos, 1.0) || !play.level.is_loaded(pos) {
            return;
        }
        if play.level.level().is_some_and(|l| l.hides_block(pos)) {
            return;
        }
        let state = play.level.block(pos);
        let item = clone_item(state.block());
        if item == u16::MAX || item == 0 {
            return;
        }
        let infinite = play.actor.game_mode == hybrid_config::GameMode::Creative;
        // `includeData` only for players with infinite materials.
        let stack = match play.level.level() {
            Some(level) => {
                crate::level::block_entity::pick_stack(level, pos, item, infinite && include_data)
            }
            None => crate::item::ItemStack::new(item, 1),
        };
        let slots = play.inventory.pick_slots(&stack);
        let Some((target, source)) = crate::player::pick_event(
            play.hooks,
            play.actor.uuid,
            crate::player::Picked::Block(pos),
            &stack,
            include_data,
            slots,
            |event| play.lend_event(event),
        ) else {
            return;
        };
        play.inventory.pick_item_at(stack, infinite, target, source);
        let slot = i32::try_from(play.inventory.selected).unwrap_or(0);
        self.sink.send(&SetHeldSlot { slot });
        play.inventory.broadcast_changes(self.sink.as_ref());
    }

    /// `unpackAndApplyLastSeen`: a broken acknowledgement kicks the player.
    pub(super) fn apply_last_seen(
        &self,
        update: LastSeenUpdate,
        chat: ChatContext<'_>,
    ) -> Result<Vec<MessageSignature>, Kick> {
        let applied = self.chat.inbox().last_seen.apply_update(&update);
        applied.map_err(|e| {
            log::error!(
                "Failed to validate message acknowledgements from {}: {e}",
                chat.name
            );
            chat_validation_failed()
        })
    }

    /// `tryHandleChat`: illegal characters kick; chat (not commands) is refused while the
    /// player hides chat. Returns whether the request goes on.
    pub(super) fn accept_chat(&self, message: &str, is_command: bool) -> Result<bool, Kick> {
        if is_chat_message_illegal(message) {
            return Err(Kick(Box::new(Component::translatable(
                "multiplayer.disconnect.illegal_characters",
                vec![],
            ))));
        }
        if !is_command && self.chat.inbox().visibility == ChatVisibility::Hidden {
            self.sink.send(&SystemChat {
                content: Component::translatable("chat.disabled.options", vec![])
                    .color(Color::Named(NamedColor::Red)),
                overlay: false,
            });
            return Ok(false);
        }
        Ok(true)
    }

    /// `handleChatSessionUpdate`.
    pub(super) fn update_chat_session(
        &mut self,
        data: ChatSessionData,
        chat: ChatContext<'_>,
    ) -> Result<(), Kick> {
        let old = self.chat.chain.session().map(|s| &s.data);
        let same_key = old.is_some_and(|o| {
            o.expires_at == data.expires_at
                && o.public_key == data.public_key
                && o.key_signature == data.key_signature
        });
        if same_key {
            return Ok(());
        }
        if old.is_some_and(|o| data.expires_at < o.expires_at) {
            return Err(Kick(Box::new(Component::translatable(
                "multiplayer.disconnect.expired_public_key",
                vec![],
            ))));
        }
        if chat.settings.keys.is_empty() {
            self.movement.warnings.warn(
                "Ignoring chat sessions due to missing Services public key",
                format_args!(
                    "Ignoring chat session from {} due to missing Services public key",
                    chat.name
                ),
            );
            return Ok(());
        }
        match ChatSession::validate(data, chat.uuid, &chat.settings.keys) {
            Ok(session) => {
                let data = session.data.clone();
                self.chat.chain.reset(session);
                self.chat.requests.push(ChatRequest::Session(data));
                Ok(())
            }
            Err(kick) => {
                log::error!("Failed to validate profile key of {}", chat.name);
                Err(kick)
            }
        }
    }
}
