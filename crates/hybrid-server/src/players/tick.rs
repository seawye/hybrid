//! The player tick, leaving and saving of player data.

use super::{LIVE_KEYS, SpawnProtection, WorldPlayers, actor_of, game_mode, menus, orbs, pearls};
use crate::blocks::WorldLevel;
use crate::global::Global;
use crate::player_list::Uuid;
use game_mode::game_mode_id;
use hybrid_base::hash::FxHashSet;
use hybrid_base::{Aabb, BlockPos};
use hybrid_config::GameMode;
use hybrid_data::names;
use hybrid_game::entities::{Entities, PERSISTENT_DATA};
use hybrid_game::gameplay_actions::remove_cause::PICKUP as PICKED_UP;
use hybrid_game::hooks::{GameHooks, StatEventsExt as _};
use hybrid_game::item::ItemStack;
use hybrid_game::item_obfuscation::ItemObfuscation;
use hybrid_game::level::Level;
use hybrid_game::player::{self, Actor, PlayContext, PlayerData};
use hybrid_game::stats::custom;
use hybrid_nbt::{List, Tag};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{
    BlockChangedAck, SetEquipment, TakeItemEntity, UpdateAttributes,
};
use hybrid_protocol::text::{Component, style};
use hybrid_storage::player_data::{JsonFile, MenuReturn, PlayerData as SavedPlayer};
use hybrid_world::entity::{Dense, EntityFlags, EntityId};
use menus::{close_menu_of_leaving, drop_menus_on_leave};
use orbs::touch_orb;
use pearls::PEARLS_TAG;

impl WorldPlayers {
    /// `ServerGamePacketListenerImpl.tick` and `ServerPlayer.doTick` for blocks and items: the
    /// block change acknowledgement, item pickup, the inventory menu's
    /// `broadcastChanges` and equipment changes for other players.
    pub(super) fn tick_players(
        &mut self,
        level: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        world: crate::world::WorldId,
    ) {
        let protection = self.spawn_protection(global, level);
        let dimension_name = self.level.dimension.clone();
        let dimension_name = dimension_name.as_str();
        // As in `handle_packets`: the players leave the level while it may change.
        let gear_hooks = level.hooks().cloned();
        let hide_items = level.entities.item_obfuscation;
        let mut players = level.entities.lend_players();
        let spectators: FxHashSet<EntityId> = players
            .iter()
            .filter(|(_, p)| p.unseen())
            .map(|(id, _)| id)
            .collect();
        let mut lists = TickLists::default();
        let ctx = TickShared {
            global,
            dimension_name,
            spectators: &spectators,
            gear_hooks: gear_hooks.as_deref(),
            protection,
            hide_items,
        };
        for index in 0..players.len() {
            let Ok(row) = u32::try_from(index) else {
                break;
            };
            let (ids, rows) = players.rows_mut();
            let (Some(&id), Some(player)) = (ids.get(index), rows.get_mut(index)) else {
                break;
            };
            // Its portal took it out of this tick: the rest runs where it lands.
            if player.survival.portal.departing {
                continue;
            }
            let sink = &player.connection.sink;
            // A player the server moves itself (a test player without a client) has no
            // connection tick that acknowledges.
            if let Some(sequence) = player.connection.play.take_ack()
                && !player.survival.simulate_movement
            {
                sink.send(&BlockChangedAck { sequence });
            }
            let Some(entity) = level.entities.store.get(id) else {
                continue;
            };
            let actor = actor_of(
                &entity,
                player.game_mode,
                &player.survival,
                &player.inventory,
                global,
            );
            let aabb = entity.aabb();
            let network_id = entity.network_id().0;
            let uuid = entity.uuid();
            let me = Ticking {
                id,
                aabb,
                uuid,
                actor,
            };
            let chunks = player.connection.chunks.take_reported();
            let hooks = crate::plugins::hooks(global, dimension_name);
            let mut gear = player::EquipmentEvents::default();
            equipment_updates(
                level.game_data(),
                &ctx,
                player,
                &me,
                network_id,
                &mut lists,
                &mut gear,
            );
            if let Some(update) = hybrid_game::effect::player_speed_instance(network_id, player) {
                lists.attributes.push((id, update));
            }
            player_events(level, (&mut players, row, id), &hooks, &chunks, &gear);
            touch(
                level,
                (&mut players, row),
                (id, uuid, aabb),
                global,
                ctx.gear_hooks,
                &mut lists,
            );
            // The pickup event put the players back into the level for its handlers.
            let Some(player) = players.get_mut(row) else {
                continue;
            };
            let drops = tick_inventory(&ctx, level, player, &me);
            if !drops.is_empty() {
                // The handlers of the drop event read and change the player in the level.
                level.entities.restore_players(std::mem::take(&mut players));
                for drop in drops {
                    player::drop_in_level(level, id, drop);
                }
                players = level.entities.lend_players();
            }
        }
        level.entities.restore_players(players);
        self.deliver_tick_lists(level, (global, world), frame, dimension_name, lists);
    }

    /// The portal removed this player before the source world's connection tick.
    /// Finish its pickups in the destination without ticking the other players again.
    pub(crate) fn touch_after_portal(
        &mut self,
        level: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        world: crate::world::WorldId,
        id: EntityId,
    ) {
        let Some(row) = level.entities.player_row(id) else {
            return;
        };
        let Some(entity) = level.entities.store.get(id) else {
            return;
        };
        let picker = (id, entity.uuid(), entity.aabb());
        let dimension = self.level.dimension.clone();
        let hooks = level.hooks().cloned();
        let mut lists = TickLists::default();
        let mut players = level.entities.lend_players();
        touch(
            level,
            (&mut players, row),
            picker,
            global,
            hooks.as_deref(),
            &mut lists,
        );
        level.entities.restore_players(players);
        if !lists.taken.is_empty()
            || !lists.taken_orbs.is_empty()
            || !lists.taken_projectiles.is_empty()
        {
            self.deliver_tick_lists(level, (global, world), frame, dimension.as_str(), lists);
        }
    }

    /// What `ServerPlayer.tick` of this tick's entity walk needs from the players
    /// ([`PlayerWalk::tick`]); `dimension_name` is this world's dimension key.
    pub(crate) fn walk<'a>(
        &self,
        global: &'a Global,
        dimension_name: &'a str,
        level: &Level,
    ) -> PlayerWalk<'a> {
        PlayerWalk {
            global,
            dimension_name,
            spectators: (level.entities.all_players())
                .filter(|(_, p)| p.unseen())
                .map(|(id, _)| id)
                .collect(),
            gear_hooks: level.hooks().cloned(),
            protection: self.spawn_protection(global, level),
            hide_items: level.entities.item_obfuscation,
        }
    }

    /// The end of [`WorldPlayers::tick_players`] once the players are back in the level: the
    /// thrown item pickups, the attribute and equipment updates, the taken orbs, projectiles
    /// and items and the pickup statistic events.
    fn deliver_tick_lists(
        &mut self,
        level: &mut Level,
        (global, world): (&Global, crate::world::WorldId),
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension_name: &str,
        lists: TickLists,
    ) {
        let level_data = level.game_data_arc().cloned();
        let TickLists {
            taken,
            equipment,
            attributes,
            taken_orbs,
            thrown,
            taken_projectiles,
        } = lists;
        // `ServerPlayer.take`: `broadcastChanges` right after the take packet.
        let mut takers: Vec<EntityId> = taken_orbs.iter().map(|&(_, p)| p).collect();
        takers.extend(taken_projectiles.iter().map(|&(_, p)| p));
        takers.extend(taken.iter().map(|take| take.picker));
        let entities = &mut level.entities;
        for (picker, thrower, stack) in thrown {
            hybrid_game::mob::item_picked_up(
                level_data.as_deref(),
                entities,
                picker,
                thrower,
                &stack,
            );
        }
        // `detectEquipmentUpdates` changed the attributes in the player's tick; the tracking
        // of the next tick sends them.
        self.dirty_attributes.extend(attributes);
        self.mark_dirty_attributes(entities);
        for (id, packet) in equipment {
            let packet = SharedPacket::of(&packet);
            for viewer in super::trackers_of(entities, id) {
                if let Some(p) = entities.player(*viewer) {
                    p.connection.sink.send_shared(&packet);
                }
            }
        }
        let mut orb_takers: Vec<EntityId> = taken_orbs.iter().map(|&(_, p)| p).collect();
        orb_takers.dedup();
        for (orb, taker) in taken_orbs {
            let entities = &mut level.entities;
            // `Player.take(orb, 1)`; the orb goes when its last merged orb was taken.
            let Some(orb_net) = entities.store.get(orb).map(|e| e.network_id().0) else {
                continue;
            };
            let Some(player_net) = entities.store.get(taker).map(|e| e.network_id().0) else {
                continue;
            };
            let packet = SharedPacket::of(&TakeItemEntity {
                item_id: orb_net,
                player_id: player_net,
                amount: 1,
            });
            for viewer in super::trackers_of(entities, orb) {
                if let Some(p) = entities.player(*viewer) {
                    p.connection.sink.send_shared(&packet);
                }
            }
            if entities.experience_orb(orb).is_some_and(|d| d.count <= 0) {
                level.despawn_for(orb, PICKED_UP);
            }
        }
        let parts = global.parts();
        crate::scoreboard::update_experience_criteria(&parts, &mut level.entities, &orb_takers);
        for (projectile, taker) in taken_projectiles {
            let entities = &mut level.entities;
            // `Player.take(arrow, 1)`, then the arrow is gone.
            let (Some(net), Some(player_net)) = (
                entities.store.get(projectile).map(|e| e.network_id().0),
                entities.store.get(taker).map(|e| e.network_id().0),
            ) else {
                continue;
            };
            let packet = SharedPacket::of(&TakeItemEntity {
                item_id: net,
                player_id: player_net,
                amount: 1,
            });
            for viewer in super::trackers_of(entities, projectile) {
                if let Some(p) = entities.player(*viewer) {
                    p.connection.sink.send_shared(&packet);
                }
            }
            level.despawn_for(projectile, PICKED_UP);
        }
        let mut pickers: Vec<EntityId> = taken.iter().map(|take| take.picker).collect();
        pickers.dedup();
        for take in taken {
            take.deliver(level);
        }
        // As Paper: the pickup statistic's event after the item is gone.
        if !pickers.is_empty()
            && global
                .plugin
                .plugins
                .wants(hybrid_abi::events::event::PLAYER_STATISTIC)
        {
            let hooks = crate::plugins::hooks(global, dimension_name);
            for picker in pickers {
                let Some(uuid) = level.entities.store.get(picker).map(|e| e.uuid()) else {
                    continue;
                };
                let Some(mut events) = level
                    .entities
                    .player_mut(picker)
                    .and_then(|p| p.stats.prepare_new(hybrid_game::hooks::listened(&hooks)))
                else {
                    continue;
                };
                events.fire(&hooks, hybrid_game::hooks::HookWorld::of(level), uuid);
                if let Some(p) = level.entities.player_mut(picker) {
                    p.stats.apply_new(events);
                }
            }
        }
        if !takers.is_empty() {
            let mut env = crate::commands::Env {
                frame: &**frame,
                level: &mut *level,
                global: &global.parts(),
                world,
                others: hybrid_command_exec::OtherLevels::none(),
            };
            crate::progress::inventory_listeners(global, &mut env, dimension_name, &takers);
            broadcast_inventories(level, Some(&takers));
        }
    }

    /// The player leaves: kicked with `reason`, or the connection is gone.
    pub(crate) fn leave(
        &mut self,
        level: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        id: EntityId,
        reason: Option<Box<Component>>,
    ) {
        let how = match reason {
            Some(reason) => Leave::Kick(reason),
            None => Leave::Disconnected,
        };
        self.leave_as(level, global, frame, id, how);
    }

    /// The player leaves its world and the player list (`removePlayerFromWorld`): saved and
    /// removed like Vanilla, `how` says what becomes of its connection. A player sent back to
    /// configuration leaves exactly like one that quits (its data is saved, its cursor item,
    /// open container and vehicle go the quit way) and joins again through the normal join,
    /// which reads the saved data only once the save is written and the player has left the
    /// player list: one owner of its items at any time.
    pub(crate) fn leave_as(
        &mut self,
        level: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        id: EntityId,
        how: Leave,
    ) {
        let Some(leaving) = self.leave_start(level, global, id, how) else {
            return;
        };
        let hooks = crate::plugins::hooks(global, self.level.dimension.as_str());
        let message = crate::plugins::player_message(&**frame, leaving.message.clone(), |json| {
            global.plugin.plugins.player_leave(
                hybrid_plugin_host::EventWorlds::Own(Some(&mut hooks.player_view(level))),
                leaving.uuid,
                &leaving.name,
                json,
            )
        });
        self.leave_end(level, global, frame, id, leaving, message);
    }

    /// [`WorldPlayers::leave_as`] up to the quit event: what it does before the plugins see
    /// the player leave. `None` for no such player.
    pub(crate) fn leave_start(
        &mut self,
        level: &mut Level,
        global: &Global,
        id: EntityId,
        how: Leave,
    ) -> Option<Leaving> {
        close_menu_of_leaving(level, id);
        // `ServerPlayer.disconnect`: its passengers get off, and it gets out of bed, before the
        // player is saved.
        level.disconnect_riders(id);
        let hooks = crate::plugins::hooks(global, self.level.dimension.as_str());
        hybrid_game::survival::stop_sleep_in_bed(level, id, true, false, &hooks);
        let uuid = level.entities.store.get(id).map(|e| e.uuid())?;
        let player = level.entities.player_mut(id)?;
        player.stats.award(custom::LEAVE_GAME, 1);
        let mut changes = player.stats.take_score_changes();
        if let Some(mut events) = player
            .stats
            .prepare_increases(&mut changes, hybrid_game::hooks::listened(&hooks))
        {
            events.fire(&hooks, hybrid_game::hooks::HookWorld::of(level), uuid);
            if let Some(player) = level.entities.player_mut(id) {
                changes.append(&mut player.stats.apply(events));
            }
        }
        let player = level.entities.player_mut(id)?;
        let sink = std::sync::Arc::clone(&player.connection.sink);
        let name = player.profile.name.clone();
        crate::progress::apply_scores(global, vec![(name.clone(), uuid, changes)]);
        let reconfigure = matches!(how, Leave::Reconfigure);
        match how {
            Leave::Kick(reason) => {
                let shown = style::console(style::NAME, &name);
                log::info!("{shown} lost connection: {}", reason.plain());
                player.connection.sink.kick(*reason);
            }
            Leave::Disconnected => log::info!(
                "{} lost connection: Disconnected",
                style::console(style::NAME, &name)
            ),
            Leave::Reconfigure => log::debug!("{name} goes back to configuration"),
        }
        // The player and its persistent data are still live until the save after the event.
        let message = player::left_message(crate::scoreboard::display_name(
            &global.parts(),
            &name,
            uuid,
        ));
        Some(Leaving {
            uuid,
            name,
            sink,
            reconfigure,
            message,
        })
    }

    /// [`WorldPlayers::leave_as`] after the quit event (`message`: the leave message the
    /// plugins left): the player `id` of this world is saved and removed.
    pub(crate) fn leave_end(
        &mut self,
        level: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        id: EntityId,
        leaving: Leaving,
        message: Option<Component>,
    ) {
        let Leaving {
            uuid,
            sink,
            reconfigure,
            ..
        } = leaving;
        // A menu a handler of `PlayerQuitEvent` opened, and the carried stack.
        drop_menus_on_leave(level, id);
        self.save_player(level, Some(global), id);
        level.remove_root_vehicle(id);
        self.store_pearls(level, global, frame, uuid);
        self.store.left(uuid);
        global.plugin.plugins.player_gone(uuid);
        if !reconfigure {
            global.plugin.plugins.drop_player_grants(uuid);
        }
        if let Some(p) = level.entities.player_mut(id) {
            let mut carried = std::mem::take(&mut p.survival.carried_maps);
            if let Some(maps) = level.maps() {
                for map in carried.drain(..) {
                    maps.with(map, |d| d.carrier_gone(uuid));
                }
            }
        }
        level.despawn(id);
        // Vanilla's order: the message, the entity removal (sent by the tracker this tick),
        // then the tab list entry.
        if let Some(message) = message {
            global
                .roster
                .players
                .broadcast_system(message, false, Some(Uuid(uuid)));
        }
        if reconfigure {
            // The last packet of the play session; the connection stays open.
            sink.start_configuration();
        }
        self.left.push((uuid, reconfigure));
    }

    /// Queues the write of a player's data file (`PlayerList.save`): what the server keeps of
    /// the player is written from its live state, the fields it does not handle stay as they
    /// are in the file. Without `global` (world saves) the waypoint icon stays as saved.
    pub(crate) fn save_player(&self, level: &Level, global: Option<&Global>, id: EntityId) {
        let entities = &level.entities;
        let (Some(entity), Some(player)) = (entities.store.get(id), entities.player(id)) else {
            return;
        };
        let uuid = entity.uuid();
        // `PlayerList.save`: the statistics and advancements files with the data.
        self.store
            .save_json(JsonFile::Stats, uuid, player.stats.to_json());
        self.store
            .save_json(JsonFile::Advancements, uuid, player.advancements.to_json());
        if let Some((uuid, change)) = self.data_change(level, global, id, None) {
            self.store.update(uuid, change);
        }
    }

    pub(crate) fn checkpoint(&self, level: &Level, global: &Global, id: EntityId) {
        if let Some((uuid, change)) = self.data_change(level, Some(global), id, None) {
            self.store.checkpoint(uuid, change);
        }
    }

    pub(crate) fn save_data_now(
        &self,
        level: &Level,
        global: &Global,
        id: EntityId,
    ) -> std::io::Result<bool> {
        let Some((uuid, change)) = self.data_change(level, Some(global), id, None) else {
            return Ok(false);
        };
        self.store.update_now(uuid, change)?;
        Ok(true)
    }

    /// [`Self::save_data_now`] deferred to the next joint world save: the data it will take
    /// now becomes the player's reload point (`loadData` reads it back), nothing is written.
    pub(crate) fn stage_reload(
        &self,
        level: &Level,
        global: &Global,
        id: EntityId,
    ) -> std::io::Result<()> {
        let Some((uuid, change)) = self.data_change(level, Some(global), id, None) else {
            return Ok(());
        };
        self.store.stage_reload(uuid, change)
    }

    /// Keep the inventory private until the writer confirms the snapshot and receipt.
    pub(crate) fn restore_saved(
        &self,
        level: &mut Level,
        global: &Global,
        player: u128,
        stack: ItemStack,
        receipt: u128,
    ) -> std::io::Result<bool> {
        let id = level
            .entities
            .player_by_uuid(player)
            .ok_or_else(|| std::io::Error::other("missing player"))?;
        let mut inventory = level
            .entities
            .player(id)
            .ok_or_else(|| std::io::Error::other("missing inventory"))?
            .inventory
            .clone();
        let mut before = hybrid_nbt::Compound::new();
        inventory.save(&mut before);
        hybrid_game::menu::save_menu_items(&inventory, &mut before);
        if let Some(vehicle) = level.save_root_vehicle(id) {
            before.insert("RootVehicle", Tag::Compound(vehicle));
        }
        let fits = inventory.restore_deposit(stack);
        let change = if fits {
            Some(
                self.data_change(level, Some(global), id, Some(&inventory))
                    .ok_or_else(|| std::io::Error::other("missing player snapshot"))?
                    .1,
            )
        } else {
            None
        };
        match self.store.return_to_live(player, receipt, change, before)? {
            MenuReturn::AlreadyCommitted => Ok(true),
            MenuReturn::NoRoom => Ok(false),
            MenuReturn::Committed => {
                let entities = &mut level.entities;
                let live = entities
                    .player_mut(id)
                    .ok_or_else(|| std::io::Error::other("missing inventory"))?;
                live.inventory.items = inventory.items;
                live.inventory.offhand = inventory.offhand;
                hybrid_game::player::send_inventory(entities, id);
                Ok(true)
            }
        }
    }

    fn data_change(
        &self,
        level: &Level,
        global: Option<&Global>,
        id: EntityId,
        inventory: Option<&hybrid_game::inventory::PlayerInventory>,
    ) -> Option<(u128, impl FnOnce(&mut SavedPlayer) + Send + use<>)> {
        let entities = &level.entities;
        let entity = entities.store.get(id)?;
        let player = entities.player(id)?;
        let pos = entity.pos();
        let pos = [pos.x, pos.y, pos.z];
        let rotation = [entity.rot().y_rot, entity.rot().x_rot];
        let flags = entity.flags();
        let on_ground = flags.contains(EntityFlags::ON_GROUND);
        let dimension = self.level.dimension.as_str().to_owned();
        let game_mode = game_mode_id(player.game_mode);
        let uuid = entity.uuid();
        let mut live = hybrid_nbt::Compound::new();
        live.insert("UUID", Tag::uuid(uuid));
        let motion = entity.velocity();
        live.insert(
            "Motion",
            Tag::List(List(vec![
                Tag::Double(motion.x),
                Tag::Double(motion.y),
                Tag::Double(motion.z),
            ])),
        );
        if let Some(tags) = entities.tags_nbt(id) {
            live.insert("Tags", tags);
        }
        if let Some(data) = entities.persistent_data(id) {
            live.insert(PERSISTENT_DATA, data.clone());
        }
        let inventory = inventory.unwrap_or(&player.inventory);
        inventory.save(&mut live);
        hybrid_game::menu::save_menu_items(inventory, &mut live);
        player.survival.save(&mut live);
        live.insert(
            "post_effects",
            Tag::List(List(
                player
                    .post_effects
                    .iter()
                    .map(|e| Tag::String(e.clone()))
                    .collect(),
            )),
        );
        live.insert("recipeBook", player.recipe_book.save());
        if let Some(previous) = player.previous_game_mode {
            live.insert("previousPlayerGameType", Tag::Int(game_mode_id(previous)));
        }
        // Players do not glide, freeze or keep explosion impulses here yet: those keys carry
        // the state of a player that does none of it.
        live.insert(
            "FallFlying",
            Tag::Byte(i8::from(flags.contains(EntityFlags::FALL_FLYING))),
        );
        live.insert("current_impulse_context_reset_grace_time", Tag::Int(0));
        live.insert("spawn_extra_particles_on_fall", Tag::Byte(0));
        if let Some((attacker, tick)) = player.survival.last_hurt_by_mob
            && let Some(uuid) = hybrid_game::mob::last_hurt_by_mob_uuid(player, entities, attacker)
        {
            live.insert("last_hurt_by_mob", Tag::uuid(uuid));
            live.insert(
                "ticks_since_last_hurt_by_mob",
                Tag::Int(player.survival.tick_count.wrapping_sub(tick)),
            );
        }
        if let Some(vehicle) = level.save_root_vehicle(id) {
            live.insert("RootVehicle", Tag::Compound(vehicle));
        }
        let icon = global.map(|global| {
            global
                .systems
                .game
                .waypoints()
                .get(&uuid)
                .and_then(crate::command_state::WaypointIcon::to_nbt)
        });
        if let Some(Some(icon)) = &icon {
            live.insert("locator_bar_icon", Tag::Compound(icon.clone()));
        }
        let (abilities, flying) = (player.survival.abilities, player.survival.flying);
        let icon_is_live = icon.is_some();
        let change = move |data: &mut SavedPlayer| {
            data.pos = pos;
            data.rotation = rotation;
            data.on_ground = on_ground;
            data.dimension = dimension;
            data.game_mode = game_mode;
            for key in LIVE_KEYS {
                data.other.remove(key);
            }
            if icon_is_live {
                data.other.remove("locator_bar_icon");
            }
            let saved = match data.other.remove("abilities") {
                Some(Tag::Compound(c)) => c,
                _ => hybrid_nbt::Compound::new(),
            };
            data.other
                .insert("abilities", Tag::Compound(abilities.save(flying, saved)));
            // `LivingEntity` writes the brain (a player's has no memories): a new player's file
            // has it from its first save, a loaded file keeps its own.
            if data.other.get("Brain").is_none() {
                let mut brain = hybrid_nbt::Compound::new();
                brain.insert("memories", hybrid_nbt::Compound::new());
                data.other.insert("Brain", Tag::Compound(brain));
            }
            // The pearls live in their worlds while the player is online.
            data.other.remove(PEARLS_TAG);
            for (key, tag) in live.iter() {
                data.other.insert(key, tag.clone());
            }
        };
        Some((uuid, change))
    }

    pub(crate) fn save_all_now(&self, level: &Level, global: &Global) -> bool {
        let mut ok = true;
        for (id, player) in level.entities.all_players() {
            let Some((uuid, change)) = self.data_change(level, Some(global), id, None) else {
                log::error!(
                    "Missing player snapshot during save, records may be partially written"
                );
                ok = false;
                continue;
            };
            for (file, result) in [
                ("data", self.store.update_now(uuid, change)),
                (
                    "stats",
                    self.store
                        .save_json_now(JsonFile::Stats, uuid, player.stats.to_json()),
                ),
                (
                    "advancements",
                    self.store.save_json_now(
                        JsonFile::Advancements,
                        uuid,
                        player.advancements.to_json(),
                    ),
                ),
            ] {
                if let Err(e) = result {
                    log::error!("Partial player save for {uuid:032x}, {file}: {e}");
                    ok = false;
                }
            }
        }
        ok
    }

    /// Saves all players of this world.
    pub(crate) fn save_all(&self, level: &Level) {
        for (id, _) in level.entities.all_players() {
            self.save_player(level, None, id);
        }
    }
}

/// A player between [`WorldPlayers::leave_start`] and [`WorldPlayers::leave_end`].
pub(crate) struct Leaving {
    pub(crate) uuid: u128,
    pub(crate) name: String,
    sink: std::sync::Arc<dyn hybrid_game::player::PacketSink>,
    reconfigure: bool,
    /// The leave message before the plugins.
    pub(crate) message: Component,
}

/// What becomes of a leaving player's connection ([`WorldPlayers::leave_as`]).
pub(crate) enum Leave {
    /// It is gone.
    Disconnected,
    /// Kicked with this reason.
    Kick(Box<Component>),
    /// It goes back to configuration (`switchToConfig`) and stays open.
    Reconfigure,
}

struct TakenItem {
    item: EntityId,
    picker: EntityId,
    amount: i32,
    // A later player can take the remainder before either packet goes out.
    emptied: bool,
}

impl TakenItem {
    fn deliver(self, level: &mut Level) {
        let entities = &mut level.entities;
        if let (Some(item), Some(player)) = (
            entities.store.get(self.item),
            entities.store.get(self.picker),
        ) {
            let packet = SharedPacket::of(&TakeItemEntity {
                item_id: item.network_id().0,
                player_id: player.network_id().0,
                amount: self.amount,
            });
            for viewer in super::trackers_of(entities, self.item) {
                if let Some(p) = entities.player(*viewer) {
                    p.connection.sink.send_shared(&packet);
                }
            }
        }
        if self.emptied {
            level.despawn_for(self.item, PICKED_UP);
        } else if let Some(mut e) = entities.store.get_mut(self.item) {
            e.mark_data_dirty();
        }
    }
}

/// What [`WorldPlayers::tick_players`] collects in the players' loop for after it.
#[derive(Default)]
struct TickLists {
    taken: Vec<TakenItem>,
    equipment: Vec<(EntityId, SetEquipment)>,
    attributes: Vec<(EntityId, UpdateAttributes)>,
    taken_orbs: Vec<(EntityId, EntityId)>,
    /// Picked up stacks with a thrower: the picker, the thrower's UUID and `getItem()`.
    thrown: Vec<(EntityId, u128, ItemStack)>,
    taken_projectiles: Vec<(EntityId, EntityId)>,
}

/// `ServerPlayer.tick` of the players at their places in one tick's entity walk
/// ([`WorldPlayers::walk`]).
pub(crate) struct PlayerWalk<'a> {
    global: &'a Global,
    dimension_name: &'a str,
    spectators: FxHashSet<EntityId>,
    gear_hooks: Option<std::sync::Arc<dyn GameHooks + Send>>,
    protection: SpawnProtection,
    hide_items: ItemObfuscation,
}

impl PlayerWalk<'_> {
    /// `ServerPlayer.tick` of player `id` at its place in the entity walk: the client load
    /// timeout, `ServerPlayerGameMode.tick` (dig progress, delayed and plugin breaks), the
    /// warden spawn tracker, the damage cooldown, the open container's `broadcastChanges` and
    /// the camera. `ents` are the world's entities, taken out of `level`; they go back into
    /// it only for the parts that need the whole level.
    pub(crate) fn tick(&self, level: &mut Level, ents: &mut Entities, id: EntityId) {
        let Some(player) = ents.player_mut(id) else {
            return;
        };
        // `ServerLevel` ticks no removed entity: a player 20 ticks after its death (`tickDeath`)
        // or in the end credits (`removePlayerImmediately`) stops its dig and delayed break.
        if player.survival.removed || player.survival.portal.won_game {
            return;
        }
        player.connection.movement.tick_client_load_timeout();
        let digging =
            player.connection.play.is_digging() || !player.connection.paper.breaks.is_empty();
        if digging {
            std::mem::swap(&mut *level.entities, ents);
            self.dig(level, id, None);
            std::mem::swap(&mut *level.entities, ents);
        } else {
            player.connection.play.tick_counters();
        }
        let Some(player) = ents.player_mut(id) else {
            return;
        };
        hybrid_game::block::tick_player_tracker(player);
        hybrid_game::survival::tick_entity(player);
        if player.inventory.container.is_some() {
            std::mem::swap(&mut *level.entities, ents);
            hybrid_game::menu::broadcast_container_slots(level, id);
            std::mem::swap(&mut *level.entities, ents);
        }
        hybrid_game::player::spectator_tick(ents, id);
    }

    /// `ServerPlayerGameMode.tick` of a digging player: the dig progress and delayed breaks,
    /// before the connection tick acknowledges the block changes
    /// ([`WorldPlayers::tick_players`]), so their level events reach the client first.
    pub(crate) fn dig(&self, level: &mut Level, id: EntityId, target: Option<BlockPos>) -> bool {
        let Some(row) = level.entities.player_row(id) else {
            return false;
        };
        let mut removed = false;
        let mut players = level.entities.lend_players();
        // The break makes mobs recompute their paths, which depend on whether they have a target.
        let may_break = players
            .get(row)
            .is_some_and(|p| p.connection.play.may_break());
        if may_break {
            level.lend_path_targets(&players);
        }
        // Listeners of the break read the other players: they stay in the level.
        let peers = players.len() > 1 && self.gear_hooks.is_some();
        super::joining::with_packet_player(level, &mut players, row, id, peers, |player, level| {
            let Some(entity) = level.entities.store.get(id) else {
                return;
            };
            let actor = actor_of(
                &entity,
                player.game_mode,
                &player.survival,
                &player.inventory,
                self.global,
            );
            let me = Ticking {
                id,
                aabb: entity.aabb(),
                uuid: entity.uuid(),
                actor,
            };
            let ctx = TickShared {
                global: self.global,
                dimension_name: self.dimension_name,
                spectators: &self.spectators,
                gear_hooks: self.gear_hooks.as_deref(),
                protection: self.protection,
                hide_items: self.hide_items,
            };
            removed = tick_play(&ctx, level, player, &me, target);
        });
        level.entities.restore_players(players);
        if may_break {
            level.end_path_target_loan();
        }
        if target.is_some() {
            broadcast_inventories(level, Some(&[id]));
        }
        removed
    }
}

/// What [`WorldPlayers::tick_players`] has for all players of one tick.
struct TickShared<'a> {
    global: &'a Global,
    dimension_name: &'a str,
    spectators: &'a FxHashSet<EntityId>,
    gear_hooks: Option<&'a (dyn GameHooks + Send)>,
    protection: SpawnProtection,
    hide_items: ItemObfuscation,
}

/// The ticking player of [`WorldPlayers::tick_players`].
struct Ticking {
    id: EntityId,
    aabb: Aabb,
    uuid: u128,
    actor: Actor,
}

/// The play handlers' tick and the block breaks of Paper's API.
#[inline]
fn tick_play(
    ctx: &TickShared<'_>,
    level: &mut Level,
    player: &mut PlayerData,
    me: &Ticking,
    target: Option<BlockPos>,
) -> bool {
    let Ticking {
        id,
        aabb,
        uuid: _,
        actor,
    } = *me;
    let sink = &player.connection.sink;
    let op = actor.permission_level > 0;
    let protection = ctx.protection;
    let protected = |pos: BlockPos| protection.protects(pos, op);
    let mut level = WorldLevel {
        level: &mut *level,
        spectators: ctx.spectators,
        actor: Some((id, aabb)),
        dimension: ctx.dimension_name,
    };
    let mut drops = Vec::new();
    let mut hands = Vec::new();
    let hooks = crate::plugins::hooks(ctx.global, ctx.dimension_name);
    let mut play = PlayContext {
        level: &mut level,
        inventory: &mut player.inventory,
        connection: Some(hybrid_game::hooks::LentConnection::new(
            &player.connection,
            player.survival.flying,
        )),
        moved: Vec::new(),
        survival: Some(&mut player.survival),
        recipe_book: Some(&mut player.recipe_book),
        actor,
        data: &ctx.global.world.game(),
        spawn_protected: &protected,
        drops: &mut drops,
        swings: &mut hands,
        hooks: &hooks,
        stats: Some(std::cell::RefCell::new(&mut player.stats)),
        advancements: Some(&mut player.advancements),
    };
    if let Some(pos) = target {
        return play.destroy_block(pos, None);
    }
    player.connection.play.tick(&mut play, sink.as_ref());
    for pos in std::mem::take(&mut player.connection.paper.breaks) {
        play.destroy_block(pos, Some(sink.as_ref()));
    }
    false
}

/// `LivingEntity.tick`: `detectEquipmentUpdates` (with Paper's armour and equipment change
/// events) before `aiStep`, so what the player picks up after it counts next tick.
#[inline]
fn equipment_updates(
    data: Option<&hybrid_gamedata::GameData>,
    ctx: &TickShared<'_>,
    player: &mut PlayerData,
    me: &Ticking,
    network_id: i32,
    lists: &mut TickLists,
    events: &mut player::EquipmentEvents,
) {
    let id = me.id;
    let changed = player.equipment_changes(ctx.gear_hooks.map(|h| (h as &dyn GameHooks, events)));
    let slots: Vec<u8> = changed.iter().map(|(slot, _)| *slot).collect();
    // `collectEquipmentChanges`: the attribute modifiers of the new equipment (and of
    // Frost Walker / Soul Speed) to the client and its trackers.
    if (!changed.is_empty() || player.survival.equipment_dirty)
        && let Some(update) =
            hybrid_game::effect::player_equipment_update(data, network_id, player, false, &slots)
    {
        lists.attributes.push((id, update));
    }
    if !changed.is_empty() {
        let hide_items = ctx.hide_items;
        lists.equipment.push((
            id,
            SetEquipment {
                entity_id: network_id,
                slots: if hide_items.is_off() {
                    changed
                } else {
                    changed
                        .iter()
                        .map(|(slot, stack)| (*slot, hide_items.apply(stack).into_owned()))
                        .collect()
                },
            },
        ));
    }
}

/// The events of the player `id`'s tick so far, with the players back in `level` for their
/// handlers: Paper's `PlayerChunkLoadEvent` and `PlayerChunkUnloadEvent` of the chunks sent and
/// forgotten since the last tick, Bukkit's `PrepareItemCraftEvent` of a 2 × 2 grid a plugin
/// changed, then the equipment events.
fn player_events(
    level: &mut Level,
    (players, row, id): (&mut Dense<PlayerData>, u32, EntityId),
    hooks: &hybrid_plugin_bridge::Hooks<'_>,
    chunks: &[(hybrid_base::ChunkPos, bool)],
    gear: &player::EquipmentEvents,
) {
    use hybrid_game::hooks::{EventKind, HookWorld};
    let chunks = if hooks.wants(EventKind::PlayerChunkSend) {
        chunks
    } else {
        &[]
    };
    let crafted = hooks.wants(EventKind::CraftPrepare)
        && players
            .get(row)
            .is_some_and(|p| p.inventory.craft_prepare_due());
    if chunks.is_empty() && gear.is_empty() && !crafted {
        return;
    }
    level.entities.restore_players(std::mem::take(players));
    let Some(uuid) = level.entities.store.get(id).map(|e| e.uuid()) else {
        *players = level.entities.lend_players();
        return;
    };
    hybrid_game::gameplay_actions::player_chunks(hooks, HookWorld::of(level), uuid, chunks);
    let prepared = level.entities.player(id).and_then(|p| {
        p.inventory
            .craft_prepared(level.game_data(), hooks, HookWorld::of(level), uuid)
    });
    if let Some(new) = prepared
        && let Some(p) = level.entities.player_mut(id)
    {
        p.inventory.set_craft_prepared(new);
    }
    gear.fire(hooks, HookWorld::of(level), uuid);
    *players = level.entities.lend_players();
}

/// `Player.aiStep` touches items, projectiles and one random orb after travel.
#[inline]
fn touch(
    level: &mut Level,
    (players, row): (&mut Dense<PlayerData>, u32),
    (id, uuid, aabb): (EntityId, u128, Aabb),
    global: &Global,
    gear_hooks: Option<&(dyn GameHooks + Send)>,
    lists: &mut TickLists,
) {
    let Some(player) = players.get_mut(row) else {
        return;
    };
    if player.unseen() || player.survival.is_dead_or_dying() {
        return;
    }
    let own = player.survival.touch_box(aabb);
    let reach = hybrid_game::mob::player_touch_area(&level.entities, id, own);
    pick_up_items(gear_hooks, level, (players, row), (id, uuid), &reach, lists);
    let Some(player) = players.get_mut(row) else {
        return;
    };
    touch_orb(level, id, player, &reach, global, &mut lists.taken_orbs);
    // An item picked up into the main hand resets the attack strength in this tick.
    hybrid_game::survival::main_hand_changed(player);
}

/// The item entities part of `Player.touch` (and `AbstractArrow.playerTouch`) for a living,
/// seen player.
#[inline]
fn pick_up_items(
    gear_hooks: Option<&(dyn GameHooks + Send)>,
    level: &mut Level,
    (players, row): (&mut Dense<PlayerData>, u32),
    (id, uuid): (EntityId, u128),
    reach: &Aabb,
    lists: &mut TickLists,
) {
    let store = &level.entities.store;
    let mut near = Vec::new();
    store.for_each_non_player_in(reach, |e| {
        if crate::blocks::is_item(store, e) {
            near.push(e);
        }
    });
    let slot_hooks = gear_hooks
        .map(|h| h as &dyn GameHooks)
        .filter(|h| h.wants(hybrid_game::hooks::EventKind::InventorySlotChange));
    let pickup_hooks =
        gear_hooks.filter(|h| h.wants(hybrid_game::hooks::EventKind::EntityPickupItem));
    if let Some(player) = players.get_mut(row) {
        // `AbstractArrow.playerTouch`: arrows and tridents in the ground.
        let taken_arrows = &mut lists.taken_projectiles;
        hybrid_game::mob::arrow_pickup_take(level, reach, player, id, taken_arrows);
    }
    for item_id in near {
        // Bukkit's `EntityPickupItemEvent` with what fits: cancelled, the item stays.
        let mut removed = None;
        if let Some(hooks) = pickup_hooks {
            match pickup_event(hooks, level, (players, row), uuid, item_id) {
                PickupEvent::Cancelled => continue,
                PickupEvent::Removed(data, uuid) => removed = Some((data, uuid)),
                PickupEvent::Taken => {}
            }
        }
        // Its handlers may have changed the player and the item: both are read again.
        let Some(player) = players.get_mut(row) else {
            return;
        };
        if player.unseen() || player.survival.is_dead_or_dying() {
            return;
        }
        let detached = removed.as_ref().map(|(_, uuid)| *uuid);
        let item = match removed.as_mut() {
            // A handler removed the item: Paper's `playerTouch` takes its stack all the same.
            Some((data, _)) => data,
            None => match level
                .entities
                .item_mut(item_id)
                .filter(|item| pickable(item, uuid))
            {
                Some(item) => item,
                None => continue,
            },
        };
        let count = item.stack.count;
        if let Some(pickup) = item.pick_up(player, level.settings.report_partial_pickups, None) {
            // A removed item has no entity left to take or remove.
            lists.taken.extend(detached.is_none().then_some(TakenItem {
                item: item_id,
                picker: id,
                amount: pickup.amount,
                emptied: item.stack.is_empty(),
            }));
            if let Some((thrower, stack)) = pickup.thrown {
                lists.thrown.push((id, thrower, stack));
            }
        }
        let added = item.stack.count != count;
        let emptied = item.stack.is_empty();
        // The inventory listener notices the stack at once (Paper's
        // `PlayerInventorySlotChangeEvent`, its handlers reading the players in the level).
        if added && slot_hooks.is_some() {
            level.entities.restore_players(std::mem::take(players));
            hybrid_game::player::check_inventory_in(level, id);
            *players = level.entities.lend_players();
        }
        // Paper's `playerTouch` discards the emptied item again: one more `EntityRemoveEvent`.
        if let Some(uuid) = detached.filter(|_| emptied) {
            hybrid_game::gameplay_actions::removed_again(
                &level.entities,
                uuid,
                names::entity_type::ITEM,
                PICKED_UP,
            );
        }
    }
}

/// Whether the player `uuid` may take `item` now (`ItemEntity.playerTouch`).
fn pickable(item: &hybrid_game::item_entity::ItemData, uuid: u128) -> bool {
    item.pickup_delay == 0 && !item.stack.is_empty() && item.target.is_none_or(|t| t == uuid)
}

/// How Bukkit's `EntityPickupItemEvent` of an item ended ([`pickup_event`]).
enum PickupEvent {
    /// A handler cancelled it: the item stays.
    Cancelled,
    /// The pickup goes on with the item as it is now (also when none fired).
    Taken,
    /// A handler removed the item (its UUID): the pickup goes on with the item's data as the
    /// handlers left it, as Paper's `playerTouch` keeps the removed entity's stack.
    Removed(Box<hybrid_game::item_entity::ItemData>, u128),
}

/// Bukkit's `EntityPickupItemEvent` of the player at `row` and `item`, when the item is
/// pickable and some of it fits. The players go back into the level and its entities are lent
/// to the handlers, so they change the item, the player and its inventory at once, as on
/// Paper; the caller reads both again afterwards.
fn pickup_event(
    hooks: &(dyn GameHooks + Send),
    level: &mut Level,
    (players, row): (&mut Dense<PlayerData>, u32),
    uuid: u128,
    item: EntityId,
) -> PickupEvent {
    let (Some(player), Some(data), Some(entity)) = (
        players.get(row),
        level.entities.item(item),
        level.entities.store.get(item),
    ) else {
        return PickupEvent::Taken;
    };
    if !pickable(data, uuid) {
        return PickupEvent::Taken;
    }
    let room = if player.game_mode == GameMode::Creative {
        data.stack.count
    } else {
        player.inventory.room_for(&data.stack)
    };
    if room <= 0 {
        return PickupEvent::Taken;
    }
    let item_uuid = entity.uuid();
    let mut event = hybrid_game::hooks::Event {
        entity: uuid,
        entity_type: names::entity_type::PLAYER.to_owned(),
        other: item_uuid,
        other_type: names::entity_type::ITEM.to_owned(),
        item: hybrid_game::hooks::item_snbt(&data.stack),
        value: i64::from(room),
        ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::EntityPickupItem)
    };
    level.entities.restore_players(std::mem::take(players));
    let mut entities = level.lend_entities();
    entities.hold(item);
    hooks.event_entities(Some(level), &mut entities, &mut event);
    // A handler that removed the item leaves it with what it set before: Paper's pickup reads
    // the removed entity's stack again (`ItemEntity.playerTouch`).
    let last = (entities.store.detached(item))
        .then(|| entities.item(item).map(|data| Box::new(data.clone())))
        .flatten();
    let removed = entities.release_held(item);
    level.return_entities(entities);
    *players = level.entities.lend_players();
    match (event.cancelled, last.filter(|_| removed)) {
        (true, _) => PickupEvent::Cancelled,
        (false, Some(last)) => PickupEvent::Removed(last, item_uuid),
        (false, None) => PickupEvent::Taken,
    }
}

/// `Inventory.tick` of maps and lodestone compasses and the map updates, then the open
/// container's `broadcastChanges` and `stillValid` (or the inventory menu's changes). What a
/// menu that closes gives back and does not fit, for the player to drop.
#[inline]
fn tick_inventory(
    ctx: &TickShared<'_>,
    level: &mut Level,
    player: &mut PlayerData,
    me: &Ticking,
) -> Vec<hybrid_game::inventory::Drop> {
    let Ticking {
        id, uuid, actor, ..
    } = *me;
    let (global, dimension_name) = (ctx.global, ctx.dimension_name);
    let mut drops = Vec::new();
    // `Inventory.tick` of maps and lodestone compasses, and the map updates.
    {
        let owner = hybrid_game::carried::Owner {
            uuid,
            pos: actor.pos,
            y_rot: actor.y_rot,
            dimension: dimension_name,
            has_ceiling: global
                .world
                .dimensions
                .world(dimension_name)
                .and_then(|w| global.world.dimensions.facts(w))
                .is_some_and(|t| t.has_ceiling),
        };
        hybrid_game::carried::tick(level, owner, player);
    }
    let sink = &player.connection.sink;
    if player.inventory.container.is_some() {
        // `doTick`'s `stillValid` (`broadcastChanges` runs in `ServerPlayer.tick`,
        // [`broadcast_inventories`]).
        use hybrid_game::menu;
        let in_range = |pos| actor.within_block_range(pos, 4.0);
        let in_entity_range = |b: &hybrid_base::Aabb| actor.within_entity_range(b, 4.0);
        // Bukkit's plugins hear of a dead player's menu now, Vanilla closes it when it respawns.
        let dead = player.survival.is_dead_or_dying()
            && level
                .hooks_for(hybrid_game::hooks::EventKind::InventoryClose)
                .is_some();
        if dead
            || !menu::still_valid(
                &player.inventory,
                level,
                actor.entity,
                &in_range,
                &in_entity_range,
            )
        {
            let who = menu::Opener {
                spectator: player.game_mode == GameMode::Spectator,
                infinite: player.game_mode == GameMode::Creative,
                // What a dead player's menu holds drops, as when it respawns.
                disconnected: dead,
            };
            let sink = std::sync::Arc::clone(sink);
            // The handlers of its events read the player.
            player.acting(level, id, |player, level| {
                menu::close_as(
                    &mut player.inventory,
                    level,
                    who,
                    &mut drops,
                    Some(sink.as_ref()),
                    hybrid_game::hooks::codes::menu_flag::UNUSABLE,
                );
            });
        }
    }
    drops
}

/// `containerMenu.broadcastChanges` of the players in `only` (all without): what changed of
/// the open container (or the inventory menu) since it last ran, when a player takes an item.
pub(crate) fn broadcast_inventories(level: &mut Level, only: Option<&[EntityId]>) {
    broadcast_menus(level, only, |view, sink| {
        view.flush_result_updates(sink);
        hybrid_game::menu::broadcast_changes(view, sink);
    });
}

/// The rest of `containerMenu.broadcastChanges` of every player in `ServerPlayer.tick`, after
/// the inventory triggers: the open container's slots went out at the player's place in the
/// entity walk ([`hybrid_game::menu::broadcast_container_slots`]), its other
/// slots, the carried stack and the data slots (or the inventory menu) go out here.
pub(crate) fn broadcast_inventories_rest(level: &mut Level) {
    broadcast_menus(level, None, |view, sink| {
        view.flush_result_updates(sink);
        hybrid_game::menu::broadcast_rest(view, sink);
    });
}

/// Resolve targeted updates in dense player order. Single-player updates need just one
/// lookup. For a batch of pickups mark each row once, even when a player took many items.
/// The locator can refer to a player on loan, so also verify the id in the dense store.
fn menu_rows(
    players: &[EntityId],
    only: Option<&[EntityId]>,
    lookup: &dyn Fn(EntityId) -> Option<u32>,
) -> impl Iterator<Item = usize> + use<> {
    let row_of = |id| {
        let row = lookup(id)? as usize;
        (players.get(row) == Some(&id)).then_some(row)
    };
    let mut marked = Vec::new();
    let rows = match (only, players) {
        (None, _) => 0..players.len(),
        (Some([]), _) | (_, []) => 0..0,
        (Some(ids), [player]) => 0..usize::from(ids.contains(player)),
        (Some([id]), _) => row_of(*id).map_or(0..0, |row| row..row + 1),
        (Some(ids), _) => {
            marked.resize(players.len(), false);
            for row in ids.iter().copied().filter_map(row_of) {
                marked[row] = true;
            }
            0..players.len()
        }
    };
    rows.filter(move |&row| marked.is_empty() || marked[row])
}

/// Runs `container` on the open container menu of the players in `only` (all without), the
/// inventory menu's `broadcastChanges` for those without one.
fn broadcast_menus(
    level: &mut Level,
    only: Option<&[EntityId]>,
    container: impl Fn(&mut hybrid_game::menu::ContainerView<'_>, &dyn hybrid_game::player::PacketSink),
) {
    let mut players = level.entities.lend_players();
    let rows = menu_rows(players.rows().0, only, &|id| level.entities.player_row(id));
    for row in rows {
        let Some(&id) = players.rows().0.get(row) else {
            continue;
        };
        let Ok(index) = u32::try_from(row) else {
            continue;
        };
        let Some(pos) = level.entities.store.get(id).map(|e| e.pos()) else {
            continue;
        };
        hybrid_game::menu::with_menu_owner(level, &mut players, index, |player, level| {
            let sink = &player.connection.sink;
            if player.inventory.container.is_some() {
                hybrid_game::menu::with_view(
                    &mut player.inventory,
                    level,
                    pos,
                    Some(&mut player.survival.xp),
                    Some(&mut player.survival.random),
                    |view| container(view, sink.as_ref()),
                );
            } else {
                player.inventory.broadcast_changes(sink.as_ref());
            }
        });
    }
    level.entities.restore_players(players);
}

#[cfg(test)]
mod pickup_tests;

#[test]
fn menu_rows_match_dense_scan_for_targeted_and_full_updates() {
    use hybrid_base::slot_map::{RawKey, SlotKey};
    let [a, b, c, missing, lent] = [1, 2, 3, 4, 5]
        .map(|i| EntityId::from_raw(RawKey::from_bits(1 << 32 | i).expect("live key")));
    let players = [c, a, b];
    let no_lookup = |_| panic!("no locator needed for a single player");
    assert!(menu_rows(&[a], Some(&[a, a]), &no_lookup).eq([0]));
    assert!(menu_rows(&[a], Some(&[b]), &no_lookup).next().is_none());
    let lookup = |id| match id {
        id if id == c => Some(0),
        id if id == a => Some(1),
        id if id == b || id == lent => Some(2),
        _ => None,
    };
    for only in [
        None,
        Some(&[][..]),
        Some(&[a]),
        Some(&[missing]),
        Some(&[lent]),
        Some(&[b, missing, c, b, c]),
        Some(&[a, a, lent]),
    ] {
        let expected = (0..players.len())
            .filter(|&row| only.is_none_or(|ids| ids.contains(&players[row])))
            .collect::<Vec<_>>();
        assert_eq!(
            menu_rows(&players, only, &lookup).collect::<Vec<_>>(),
            expected
        );
    }
}
