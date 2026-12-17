//! The player tick, leaving and saving of player data.

use super::{
    LIVE_KEYS, SpawnProtection, WorldBlocks, WorldPlayers, actor_of, game_mode, menus, orbs, pearls,
};
use crate::blocks::WorldLevel;
use crate::global::Global;
use crate::player_list::Uuid;
use game_mode::game_mode_id;
use menus::drop_menus_on_leave;
use orbs::touch_orb;
use pearls::PEARLS_TAG;
use hybrid_base::hash::FxHashSet;
use hybrid_base::{Aabb, BlockPos};
use hybrid_config::GameMode;
use hybrid_game::entities::{Entities, PERSISTENT_DATA};
use hybrid_game::gameplay_actions::remove_cause::PICKUP as PICKED_UP;
use hybrid_game::hooks::{GameHooks, StatEventsExt as _};
use hybrid_game::item::ItemStack;
use hybrid_game::item_obfuscation::ItemObfuscation;
use hybrid_game::level::Level;
use hybrid_game::player::{self, Actor, PlayContext, PlayerData, throw_item};
use hybrid_game::stats::{Stat, StatType, custom};
use hybrid_nbt::{List, Tag};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{
    BlockChangedAck, SetEquipment, TakeItemEntity, UpdateAttributes,
};
use hybrid_protocol::text::{Component, style};
use hybrid_storage::player_data::{JsonFile, MenuReturn, PlayerData as SavedPlayer};
use hybrid_world::entity::{EntityFlags, EntityId};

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
        blocks: &mut WorldBlocks<'_>,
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
        let mut lists = TickLists {
            taken: Vec::new(),
            equipment: Vec::new(),
            attributes: Vec::new(),
            taken_orbs: Vec::new(),
            thrown: Vec::new(),
            taken_projectiles: Vec::new(),
        };
        let ctx = TickShared {
            global,
            dimension_name,
            spectators: &spectators,
            gear_hooks: gear_hooks.as_deref(),
            protection,
            hide_items,
        };
        for (id, player) in players.iter_mut() {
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
                &level.chunks,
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
            // Paper's `PlayerChunkLoadEvent` and `PlayerChunkUnloadEvent` of the chunks sent
            // and forgotten since the last tick.
            let chunks = player.connection.chunks.take_reported();
            let hooks = crate::plugins::hooks(global, dimension_name);
            if !chunks.is_empty() {
                hybrid_game::gameplay_actions::player_chunks(
                    &hooks,
                    hybrid_game::hooks::HookWorld::of(level),
                    uuid,
                    &chunks,
                );
            }
            // Bukkit's `PrepareItemCraftEvent` of a 2 × 2 grid a plugin changed.
            player
                .inventory
                .craft_prepare_event(level.game_data(), &hooks, uuid);
            equipment_updates(level.game_data(), &ctx, player, &me, network_id, &mut lists);
            if let Some(update) = hybrid_game::effect::player_speed_instance(network_id, player)
            {
                lists.attributes.push((id, update));
            }
            // `Player.aiStep` → `touch`: item entities in the box grown by (1, 0.5, 1), where
            // the player's server-side travel took it (as its push and the cubes' touch,
            // `player_ai_step_end`).
            // A passenger touches the box spanning it and its vehicle, grown by (1, 0, 1); a
            // dead player touches nothing.
            let own = player.survival.touch_box(aabb);
            let reach = hybrid_game::mob::player_touch_area(&level.entities, id, own);
            if !player.unseen() && player.survival.health > 0.0 {
                pick_up_items(&ctx, level, player, &me, &reach, &mut lists);
            }
            // The rest of `touch`: one random experience orb of those the box touches.
            if !player.unseen() && player.survival.health > 0.0 {
                touch_orb(
                    level,
                    id,
                    &mut player.survival,
                    &mut player.inventory,
                    &reach,
                    global,
                    &mut lists.taken_orbs,
                );
            }
            tick_inventory(&ctx, level, player, &me);
        }
        level.entities.restore_players(players);
        self.deliver_tick_lists(level, (global, world), frame, dimension_name, blocks, lists);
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
        blocks: &WorldBlocks<'_>,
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
        takers.extend(taken.iter().map(|&(_, p, _)| p));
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
            for viewer in super::trackers_of(blocks.tracker, entities, id) {
                if let Some(p) = entities.player(*viewer) {
                    p.connection.sink.send_shared(&packet);
                }
            }
        }
        let mut orb_takers: Vec<EntityId> = taken_orbs.iter().map(|&(_, p)| p).collect();
        orb_takers.dedup();
        for (orb, taker) in taken_orbs {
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
            for viewer in super::trackers_of(blocks.tracker, entities, orb) {
                if let Some(p) = entities.player(*viewer) {
                    p.connection.sink.send_shared(&packet);
                }
            }
            if entities.experience_orb(orb).is_some_and(|d| d.count <= 0) {
                entities.despawn_for(orb, PICKED_UP);
            }
        }
        crate::scoreboard::update_experience_criteria(&global.parts(), entities, &orb_takers);
        for (projectile, taker) in taken_projectiles {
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
            for viewer in super::trackers_of(blocks.tracker, entities, projectile) {
                if let Some(p) = entities.player(*viewer) {
                    p.connection.sink.send_shared(&packet);
                }
            }
            entities.despawn_for(projectile, PICKED_UP);
        }
        let mut pickers: Vec<EntityId> = taken.iter().map(|&(_, p, _)| p).collect();
        pickers.dedup();
        for (item_id, player_id, count) in taken {
            let (Some(item_net), Some(player_net)) = (
                entities.store.get(item_id).map(|e| e.network_id().0),
                entities.store.get(player_id).map(|e| e.network_id().0),
            ) else {
                continue;
            };
            let packet = SharedPacket::of(&TakeItemEntity {
                item_id: item_net,
                player_id: player_net,
                amount: count,
            });
            for viewer in super::trackers_of(blocks.tracker, entities, item_id) {
                if let Some(p) = entities.player(*viewer) {
                    p.connection.sink.send_shared(&packet);
                }
            }
            let empty = entities.item(item_id).is_none_or(|i| i.stack.is_empty());
            if empty {
                entities.despawn_for(item_id, PICKED_UP);
            } else if let Some(mut e) = entities.store.get_mut(item_id) {
                e.mark_data_dirty();
            }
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
                others: Vec::new(),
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
        // `ServerPlayer.disconnect`: out of bed before the player is saved.
        let hooks = crate::plugins::hooks(global, self.level.dimension.as_str());
        hybrid_game::survival::stop_sleep_in_bed(level, id, true, false, &hooks);
        let Some(uuid) = level.entities.store.get(id).map(|e| e.uuid()) else {
            return;
        };
        let Some(player) = level.entities.player_mut(id) else {
            return;
        };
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
        let Some(player) = level.entities.player_mut(id) else {
            return;
        };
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
        drop_menus_on_leave(level, id);
        // The player and its persistent data are still live until the save below.
        let message = player::left_message(crate::scoreboard::display_name(
            &global.parts(),
            &name,
            uuid,
        ));
        let message = crate::plugins::player_message(&**frame, message, |json| {
            global
                .plugin
                .plugins
                .player_leave(&mut hooks.player_view(level), uuid, &name, json)
        });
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
        let entities = &mut level.entities;
        entities.despawn(id);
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
        self.save_data(level, global, id);
    }

    /// Queues the write of a player's data file alone.
    /// [`save_player`](Self::save_player) also writes its statistics and
    /// advancements. A later [`PlayerDataStore::load`] of the player reads what it wrote.
    ///
    /// [`PlayerDataStore::load`]: hybrid_storage::player_data::PlayerDataStore::load
    pub(crate) fn save_data(&self, level: &Level, global: Option<&Global>, id: EntityId) {
        if let Some((uuid, change)) = self.data_change(level, global, id, None) {
            self.store.update(uuid, change);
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
        match self.store.commit_menu_return(player, receipt, change)? {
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
        inventory.unwrap_or(&player.inventory).save(&mut live);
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
            && let Some(uuid) =
                hybrid_game::mob::last_hurt_by_mob_uuid(player, entities, attacker)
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
            // `LivingEntity` writes the brain (a player's has no memories) and `Entity` its
            // permanent invulnerability: a new player's file has them from its first save, a
            // loaded file keeps its own.
            if data.other.get("Brain").is_none() {
                let mut brain = hybrid_nbt::Compound::new();
                brain.insert("memories", hybrid_nbt::Compound::new());
                data.other.insert("Brain", Tag::Compound(brain));
            }
            if data.other.get("Invulnerable").is_none() {
                data.other.insert("Invulnerable", Tag::Byte(0));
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

/// What becomes of a leaving player's connection ([`WorldPlayers::leave_as`]).
pub(crate) enum Leave {
    /// It is gone.
    Disconnected,
    /// Kicked with this reason.
    Kick(Box<Component>),
    /// It goes back to configuration (`switchToConfig`) and stays open.
    Reconfigure,
}

/// What [`WorldPlayers::tick_players`] collects in the players' loop for after it.
struct TickLists {
    /// The picked up items: the item, the picker and the count.
    taken: Vec<(EntityId, EntityId, i32)>,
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
        player.connection.movement.tick_client_load_timeout();
        let digging =
            player.connection.play.is_digging() || !player.connection.paper.breaks.is_empty();
        if digging {
            std::mem::swap(&mut level.entities, ents);
            self.dig(level, id, None);
            std::mem::swap(&mut level.entities, ents);
        } else {
            player.connection.play.tick_counters();
        }
        let Some(player) = ents.player_mut(id) else {
            return;
        };
        hybrid_game::block::tick_player_tracker(player);
        hybrid_game::survival::tick_entity(player);
        if player.inventory.container.is_some() {
            std::mem::swap(&mut level.entities, ents);
            hybrid_game::menu::broadcast_container_slots(level, id);
            std::mem::swap(&mut level.entities, ents);
        }
        hybrid_game::player::spectator_tick(ents, id);
    }

    /// `ServerPlayerGameMode.tick` of a digging player: the dig progress and delayed breaks,
    /// before the connection tick acknowledges the block changes
    /// ([`WorldPlayers::tick_players`]), so their level events reach the client first.
    pub(crate) fn dig(&self, level: &mut Level, id: EntityId, target: Option<BlockPos>) -> bool {
        let mut removed = false;
        let mut players = level.entities.lend_players();
        let player = (level.entities.player_row(id)).and_then(|row| players.get_mut(row));
        if let (Some(player), Some(entity)) = (player, level.entities.store.get(id)) {
            let actor = actor_of(
                &entity,
                player.game_mode,
                &player.survival,
                &player.inventory,
                self.global,
                &level.chunks,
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
        }
        level.entities.restore_players(players);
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
) {
    let Ticking { id, uuid, .. } = *me;
    let events = ctx.gear_hooks.map(|h| (h as &dyn GameHooks, uuid));
    let changed = player.equipment_changes(events);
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

/// The item entities part of `Player.touch` (and `AbstractArrow.playerTouch`) for a living,
/// seen player.
#[inline]
fn pick_up_items(
    ctx: &TickShared<'_>,
    level: &mut Level,
    player: &mut PlayerData,
    me: &Ticking,
    reach: &Aabb,
    lists: &mut TickLists,
) {
    let Ticking { id, uuid, .. } = *me;
    let (global, dimension_name) = (ctx.global, ctx.dimension_name);
    let store = &level.entities.store;
    let mut near = Vec::new();
    store.for_each_non_player_in(reach, |e| {
        if crate::blocks::is_item(store, e) {
            near.push(e);
        }
    });
    let infinite = player.game_mode == GameMode::Creative;
    let slot_hooks = ctx
        .gear_hooks
        .map(|h| h as &dyn GameHooks)
        .filter(|h| h.wants(hybrid_game::hooks::EventKind::InventorySlotChange));
    // `AbstractArrow.playerTouch`: arrows and tridents in the ground.
    let taken_arrows = &mut lists.taken_projectiles;
    hybrid_game::mob::arrow_pickup_take(level, reach, player, id, taken_arrows);
    for item_id in near {
        let Some(item) = level.entities.item(item_id) else {
            continue;
        };
        let target_ok = item.target.is_none_or(|t| t == uuid);
        if item.pickup_delay != 0 || !target_ok || item.stack.is_empty() {
            continue;
        }
        // Bukkit's `EntityPickupItemEvent` with what fits: cancelled, the item
        // stays. The handlers read the world (the item entity) and the player's
        // inventory.
        let hooks = crate::plugins::hooks(global, dimension_name);
        if hybrid_game::hooks::GameHooks::wants(
            &hooks,
            hybrid_game::hooks::EventKind::EntityPickupItem,
        ) {
            let room = if infinite {
                item.stack.count
            } else {
                player.inventory.room_for(&item.stack)
            };
            let snbt = hybrid_game::hooks::item_snbt(&item.stack);
            let world = hybrid_game::hooks::HookWorld {
                player: Some((uuid, &player.inventory)),
                attributes: None,
                ..hybrid_game::hooks::HookWorld::of(level)
            };
            if room > 0
                && let Some(item_uuid) = level.entities.store.get(item_id).map(|e| e.uuid())
                && hybrid_game::player::player_event(
                    &hooks,
                    world,
                    hybrid_game::hooks::EventKind::EntityPickupItem,
                    uuid,
                    |e| {
                        e.other = item_uuid;
                        "minecraft:item".clone_into(&mut e.other_type);
                        e.item = snbt;
                        e.value = i64::from(room);
                    },
                )
                .is_some_and(|e| e.cancelled)
            {
                continue;
            }
        }
        let Some(item) = level.entities.item_mut(item_id) else {
            continue;
        };
        let count = item.stack.count;
        let kind = item.stack.item;
        let before = item.thrower.map(|t| (t, item.stack.clone()));
        if player.inventory.add(None, &mut item.stack, infinite) {
            lists.taken.push((item_id, id, count));
            // Paper's `PlayerInventorySlotChangeEvent` of the pickup at once.
            if let Some(h) = slot_hooks {
                player
                    .advancements
                    .check_inventory(&player.inventory, Some((h, uuid)));
            }
            if let Some((thrower, mut stack)) = before {
                // `getItem()` after `take`: the rest, or the whole stack again.
                if !item.stack.is_empty() {
                    stack = item.stack.clone();
                }
                lists.thrown.push((id, thrower, stack));
            }
            player
                .stats
                .award(Stat::of(StatType::PickedUp, kind), count);
        }
    }
}

/// `Inventory.tick` of maps and lodestone compasses and the map updates, then the open
/// container's `broadcastChanges` and `stillValid` (or the inventory menu's changes).
#[inline]
fn tick_inventory(ctx: &TickShared<'_>, level: &mut Level, player: &mut PlayerData, me: &Ticking) {
    let Ticking {
        id,
        aabb,
        uuid,
        actor,
    } = *me;
    let (global, dimension_name) = (ctx.global, ctx.dimension_name);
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
        if !menu::still_valid(
            &player.inventory,
            level,
            actor.entity,
            &in_range,
            &in_entity_range,
        ) {
            let who = menu::Opener {
                spectator: player.game_mode == GameMode::Spectator,
                infinite: player.game_mode == GameMode::Creative,
                disconnected: false,
            };
            let mut drops = Vec::new();
            menu::close(
                &mut player.inventory,
                level,
                who,
                &mut drops,
                Some(sink.as_ref()),
            );
            let mut world = WorldLevel {
                level: &mut *level,
                spectators: ctx.spectators,
                actor: Some((id, aabb)),
                dimension: dimension_name,
            };
            for drop in drops {
                throw_item(&mut world, &actor, drop, &mut player.survival.random);
            }
        }
    }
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

/// Runs `container` on the open container menu of the players in `only` (all without), the
/// inventory menu's `broadcastChanges` for those without one.
fn broadcast_menus(
    level: &mut Level,
    only: Option<&[EntityId]>,
    container: impl Fn(
        &mut hybrid_game::menu::ContainerView<'_>,
        &dyn hybrid_game::player::PacketSink,
    ),
) {
    let mut players = level.entities.lend_players();
    for row in 0..players.len() {
        let Some(&id) = players.rows().0.get(row) else {
            continue;
        };
        let Ok(index) = u32::try_from(row) else {
            continue;
        };
        if only.is_some_and(|ids| !ids.contains(&id)) {
            continue;
        }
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
