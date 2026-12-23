//! Real client connections of scenarios.

use super::{GameWorld, NoSink};
use hybrid_base::BlockPos;
use hybrid_data::entity::ids;
use hybrid_game::entities::Entities;
use hybrid_game::mob;
use hybrid_game::player::{Body, ChatSettings, PlayerData, PlayerState};
use hybrid_game::survival;
use hybrid_world::entity::{EntityFlags, EntityId, EntityMut, EntityRef, Rotation};
use std::sync::Arc;

/// The packet-level players: their packets go through the real handlers
/// (`Connection::handle_packets`), then the moves and entity actions run like in the server
/// world's tick (`WorldPlayers::handle_packets`, `WorldSurvival::moves`,
/// `WorldMobs::player_actions`); keep them in step.
impl GameWorld {
    /// The network id and UUID of a packet target: a scenario entity, `uuid:<hex>` or `none`
    /// (-1 and the nil UUID when there is no such entity).
    pub(super) fn target(&self, name: &str) -> Result<(i32, u128), String> {
        let core = self.level.entities.store.columns();
        let by_uuid = |uuid: u128| {
            core.uuid
                .iter()
                .position(|u| *u == uuid)
                .map_or((-1, uuid), |row| (core.network_id[row].0, uuid))
        };
        if name == "none" {
            return Ok((-1, 0));
        }
        if let Some(hex) = name.strip_prefix("uuid:") {
            let uuid = u128::from_str_radix(hex, 16).map_err(|_| format!("bad target `{name}`"))?;
            return Ok(by_uuid(uuid));
        }
        let network_id = self
            .network_names
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, id)| *id)
            .ok_or_else(|| format!("no scenario entity `{name}`"))?;
        let uuid = core
            .network_id
            .iter()
            .position(|n| n.0 == network_id)
            .map_or(0, |row| core.uuid[row]);
        Ok((network_id, uuid))
    }

    /// Queues a packet of the client player `id`.
    pub(super) fn send(
        &mut self,
        id: EntityId,
        packet: hybrid_protocol::sets::ServerboundPlay,
    ) -> Result<(), String> {
        let client = self
            .clients
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or("packets need a client player (`\"client\": true`)")?;
        client.seq += 1;
        let inbound = hybrid_protocol::Inbound {
            seq: client.seq,
            packet,
        };
        if client.tx.try_send(inbound) {
            self.queued = true;
            Ok(())
        } else {
            Err("the client's packet queue is full".to_owned())
        }
    }

    /// The join of a client player: the server teleports it to where it stands
    /// (`placeNewPlayer`); the client accepts and reports the world loaded at the start of its
    /// first tick ([`ScenarioWorld::client_begin`]).
    pub(super) fn join_client(&mut self, id: EntityId) -> Result<(), String> {
        let (entity, player) = self
            .level
            .entities
            .player_entity_mut(id)
            .ok_or("no player data")?;
        let entity = entity.as_ref();
        let rot = entity.rot();
        let mut body = hybrid_game::player::Body {
            pos: entity.pos(),
            velocity: entity.velocity(),
            y_rot: rot.y_rot,
            x_rot: rot.x_rot,
            on_ground: false,
            horizontal_collision: false,
            fall_flying: false,
        };
        let pos = body.pos;
        player
            .connection
            .movement
            .teleport(&mut body, pos, rot.y_rot, rot.x_rot, &NoSink);
        Ok(())
    }

    /// Handles the queued packets of the client players, then their moves and entity actions;
    /// packets that waited for the entity actions follow, like `ServerWorld::apply_player_actions`.
    pub(super) fn handle_clients(&mut self) -> Result<(), String> {
        self.queued = false;
        if self.clients.is_empty() {
            return Ok(());
        }
        self.client_round(false)?;
        for _ in 0..hybrid_game::player::RESUME_ROUNDS {
            let waiting = self.clients.iter().any(|c| {
                self.level
                    .entities
                    .player(c.id)
                    .is_some_and(|p| p.connection.waiting())
            });
            if !waiting {
                break;
            }
            self.client_round(true)?;
        }
        Ok(())
    }

    /// The client players of a [`Self::client_round`].
    fn round_clients(&self, resume: bool) -> Vec<EntityId> {
        self.clients
            .iter()
            .map(|c| c.id)
            .filter(|&id| {
                !resume
                    || self
                        .level
                        .entities
                        .player(id)
                        .is_some_and(|p| p.connection.waiting())
            })
            .collect()
    }

    /// One round of [`GameWorld::handle_clients`]; `resume`: only the packets that waited.
    #[allow(
        clippy::too_many_lines,
        reason = "scenario client round handles all packet types"
    )]
    fn client_round(&mut self, resume: bool) -> Result<(), String> {
        use hybrid_config::{GameMode, Profile, RuleSet, WorldRules};
        use hybrid_game::player::{ChatContext, Handled, MoveContext, PlayContext, Swing};
        use hybrid_game::survival::Rule;
        let data = self.level.game_data_arc().cloned().ok_or("no game data")?;
        // The scenario world runs the `vanilla` profile.
        let ctx = MoveContext {
            runs_normally: true,
            rules: &WorldRules::for_profile(Profile::Vanilla).movement,
            no_wrong_move_check: false,
            no_physics: false,
            dims: hybrid_world::entity::Dimensions::of(ids::PLAYER),
            blocks: None,
            movement_check: self.rules.bool(Rule::PLAYER_MOVEMENT_CHECK),
            too_fast_exempt: false,
            fall_distance: 0.0,
            fly_speed: 0.05,
            staying_on_surface: false,
            elytra_movement_check: self.rules.bool(Rule::ELYTRA_MOVEMENT_CHECK),
            ahead: None,
            // The parity server's `allowFlight()` default unless a recorded server set it.
            allow_flight: self.spec.server.allow_flight.unwrap_or(true),
            may_fly: false,
            chunks: None,
            sleeping: false,
            fail_move: None,
            solids: None,
            resend_block: None,
        };
        let ids = self.round_clients(resume);
        let mut players = self.level.entities.lend_players();
        self.level.lend_path_targets(&players);
        let spectators = hybrid_base::hash::FxHashSet::default();
        let mut kicked = None;
        for &id in &ids {
            let Some(entity) = self.level.entities.store.get(id) else {
                continue;
            };
            let Some(player) = self
                .level
                .entities
                .player_row(id)
                .and_then(|slot| players.get_mut(slot))
            else {
                continue;
            };
            let before = client_state(&entity, player);
            let mut state = before.clone();
            let actor = hybrid_server::player_actor(
                self.level.game_data(),
                &entity,
                player.game_mode,
                &player.survival,
                &player.inventory,
                0,
            );
            let (aabb, uuid, dims) = (entity.aabb(), entity.uuid(), entity.dims());
            let mut drops = Vec::new();
            let mut swings = Vec::new();
            // `isUnderSpawnProtection` of the recorded server, as on the server.
            let protection = self.level.settings.spawn_protection.clone();
            let protected = |pos: BlockPos| protection.protects(id, pos);
            let hooks = hybrid_game::hooks::NoHooks;
            let handled = {
                let mut world = hybrid_server::WorldLevel {
                    level: &mut self.level,
                    spectators: &spectators,
                    actor: Some((id, aabb)),
                    dimension: "minecraft:overworld",
                };
                let ctx = MoveContext {
                    no_wrong_move_check: matches!(
                        player.game_mode,
                        GameMode::Spectator | GameMode::Creative
                    ),
                    no_physics: player.game_mode == GameMode::Spectator,
                    dims,
                    sleeping: player.survival.sleeping_pos.is_some(),
                    fall_distance: player.survival.fall_distance,
                    ..ctx
                };
                let mut play = PlayContext {
                    level: &mut world,
                    inventory: &mut player.inventory,
                    survival: Some(&mut player.survival),
                    recipe_book: Some(&mut player.recipe_book),
                    actor,
                    data: &data,
                    spawn_protected: &protected,
                    drops: &mut drops,
                    swings: &mut swings,
                    hooks: &hooks,
                    stats: Some(std::cell::RefCell::new(&mut player.stats)),
                    advancements: Some(&mut player.advancements),
                    connection: None,
                    moved: Vec::new(),
                };
                let chat = ChatContext {
                    uuid,
                    name: &player.profile.name,
                    settings: &ChatSettings::default(),
                };
                let handled = if resume {
                    player
                        .connection
                        .resume_packets(&mut state, ctx, chat, &mut play)
                } else {
                    player
                        .connection
                        .handle_packets(&mut state, ctx, chat, &mut play, usize::MAX)
                };
                let actor = play.actor;
                for (_, swing) in swings {
                    let _ = swing.start(player);
                }
                for (i, drop) in drops.into_iter().enumerate() {
                    if !drop.stack.is_empty() {
                        let _ = Swing::Drop.start(player);
                    }
                    hybrid_game::player::throw_item(
                        &mut world,
                        &player.connection.drop_actor(&actor, i),
                        drop,
                        &mut player.survival.random,
                    );
                }
                handled
            };
            match handled {
                Handled::Ok => {}
                Handled::Disconnected => kicked = Some(format!("{id:?} disconnected")),
                Handled::Kick(reason) => kicked = Some(format!("{id:?} kicked: {reason:?}")),
                Handled::Reconfigure => kicked = Some(format!("{id:?} reconfigures")),
            }
            let Some(mut entity) = self.level.entities.store.get_mut(id) else {
                continue;
            };
            apply_client_state(&mut entity, player, &state, &before);
            self.level.update_lent_path_target(id, player);
        }
        self.level.entities.restore_players(players);
        self.level.end_path_target_loan();
        if let Some(reason) = kicked {
            return Err(format!("a client player left: {reason}"));
        }
        self.after_client_packets(&ids);
        Ok(())
    }

    /// After the client packets: the moves' fall damage and exhaustion, then the players'
    /// entity actions and vehicle inputs.
    fn after_client_packets(&mut self, ids: &[EntityId]) {
        // `WorldSurvival::moves`: fall damage and exhaustion of the accepted moves.
        self.with_env(|_, ents, env, _| {
            for &id in ids {
                let Some((mut entity, data)) = ents.player_entity_mut(id) else {
                    continue;
                };
                survival::apply_moves(&mut entity, data, env);
            }
        });
        self.post_player_game_events();
        // `WorldMobs::player_actions`.
        let mut pending = Vec::new();
        let mut inputs = Vec::new();
        let riding = !self.level.entities.riding_is_empty();
        for &id in ids {
            let Some(p) = self.level.entities.player_mut(id) else {
                continue;
            };
            pending.extend(p.connection.entity_actions.drain(..).map(|a| (id, a)));
            let v = &mut p.connection.vehicle;
            if riding || v.moved.is_some() {
                inputs.push((id, *v));
                v.moved = None;
                v.jump = None;
            }
        }
        let network_ids = Arc::clone(&self.network_ids);
        self.with_env(|level, ents, env, cx| {
            for (player, action) in pending {
                hybrid_server::player_entity_action(
                    level,
                    ents,
                    env,
                    cx,
                    &network_ids,
                    player,
                    action,
                );
            }
            for (player, input) in inputs {
                hybrid_server::player_vehicle_input(level, ents, env, cx, player, input);
            }
        });
        self.apply_actions();
        hybrid_game::menu::open_requests(&mut self.level, std::mem::take(&mut self.mobs.menus));
        self.finish_removals();
        self.spawn_drops();
    }

    /// The game events of the players (steps, item use) at the level.
    fn post_player_game_events(&mut self) {
        let mut pending = Vec::new();
        let mut actions = Vec::new();
        for (id, p) in self.level.entities.all_players_mut() {
            pending.extend(
                p.survival
                    .game_events
                    .drain(..)
                    .map(|(event, pos, affected)| (id, event, pos, affected)),
            );
            actions.extend(p.take_world_actions().map(|a| (id, a)));
        }
        // The players' contact with blocks of the accepted moves (trampled farmland and the
        // drops of its crop) right after the moves, as the server does: in Vanilla they happen
        // while the move packet is handled, before the entities tick.
        for (id, action) in actions {
            match action {
                hybrid_game::mob::WorldAction::DestroyBlock(pos, _)
                    if !self.level.may_interact(id, pos) => {}
                hybrid_game::mob::WorldAction::Level(action) => action.apply(&mut self.level),
                other => {
                    other.apply_to_level(&mut self.level);
                }
            }
        }
        for (id, event, pos, affected) in pending {
            let context = hybrid_game::level::GameEventContext {
                source: Some(id),
                affected,
                owner: None,
            };
            self.level.game_event(event, pos, context);
        }
    }

    /// `ServerPlayerGameMode.tick` of client player `id` (`PlayerWalk::tick` of the server):
    /// the dig progress and delayed breaks at the player's place in the entity walk
    /// (`ServerPlayer.tick`), so they see the player as its packets left it, before its own
    /// tick moves it (`ServerPlayer.doTick` in the connection tick).
    pub(super) fn tick_client_dig(&mut self, id: EntityId) {
        if !self.clients.iter().any(|c| c.id == id) {
            return;
        }
        let Some(data) = self.level.game_data_arc().cloned() else {
            return;
        };
        let mut players = self.level.entities.lend_players();
        self.level.lend_path_targets(&players);
        let spectators = hybrid_base::hash::FxHashSet::default();
        if let Some(entity) = self.level.entities.store.get(id)
            && let Some(player) = self
                .level
                .entities
                .player_row(id)
                .and_then(|slot| players.get_mut(slot))
        {
            let actor = hybrid_server::player_actor(
                self.level.game_data(),
                &entity,
                player.game_mode,
                &player.survival,
                &player.inventory,
                0,
            );
            let aabb = entity.aabb();
            {
                // `isUnderSpawnProtection` of the recorded server, as on the server.
                let protection = self.level.settings.spawn_protection.clone();
                let mut world = hybrid_server::WorldLevel {
                    level: &mut self.level,
                    spectators: &spectators,
                    actor: Some((id, aabb)),
                    dimension: "minecraft:overworld",
                };
                let mut drops = Vec::new();
                let mut swings = Vec::new();
                let protected = |pos: BlockPos| protection.protects(id, pos);
                let hooks = hybrid_game::hooks::NoHooks;
                let mut play = hybrid_game::player::PlayContext {
                    level: &mut world,
                    inventory: &mut player.inventory,
                    survival: Some(&mut player.survival),
                    recipe_book: Some(&mut player.recipe_book),
                    actor,
                    data: &data,
                    spawn_protected: &protected,
                    drops: &mut drops,
                    swings: &mut swings,
                    hooks: &hooks,
                    stats: Some(std::cell::RefCell::new(&mut player.stats)),
                    advancements: Some(&mut player.advancements),
                    connection: None,
                    moved: Vec::new(),
                };
                player.connection.play.tick(&mut play, &NoSink);
            }
        }
        self.level.entities.restore_players(players);
        self.level.end_path_target_loan();
    }

    /// The connection tick of the client players (`WorldPlayers::tick_connections`): item
    /// pickup, then the movement checks start from where the player is.
    pub(super) fn tick_client_connections(&mut self) {
        let level_data = self.level.game_data_arc().cloned();
        if self.clients.is_empty() {
            return;
        }
        let ids: Vec<EntityId> = self.clients.iter().map(|c| c.id).collect();
        let mut players = self.level.entities.lend_players();
        let mut taken = Vec::new();
        let mut thrown = Vec::new();
        for &id in &ids {
            let Some(entity) = self.level.entities.store.get(id) else {
                continue;
            };
            let Some(player) = self
                .level
                .entities
                .player_row(id)
                .and_then(|slot| players.get_mut(slot))
            else {
                continue;
            };
            let (aabb, uuid) = (entity.aabb(), entity.uuid());
            // `Player.aiStep` → `touch`: item entities in the touch area (a passenger's spans
            // its vehicle), where the player's server-side travel took it (like
            // `WorldPlayers::tick_connections`); a dead player touches nothing.
            if player.game_mode != hybrid_config::GameMode::Spectator
                && player.survival.health > 0.0
            {
                let entities = &mut self.level.entities;
                let own = player.survival.touch_box(aabb);
                let reach = hybrid_game::mob::player_touch_area(entities, id, own);
                let mut near = Vec::new();
                entities
                    .store
                    .for_each_non_player_in(&reach, |e| near.push(e));
                for item_id in near {
                    let Some(item) = entities.item_mut(item_id) else {
                        continue;
                    };
                    let target_ok = item.target.is_none_or(|t| t == uuid);
                    if item.pickup_delay != 0 || !target_ok || item.stack.is_empty() {
                        continue;
                    }
                    if let Some(pickup) =
                        item.pick_up(player, self.level.settings.report_partial_pickups, None)
                    {
                        if item.stack.is_empty() {
                            taken.push(item_id);
                        } else if let Some(mut e) = entities.store.get_mut(item_id) {
                            e.mark_data_dirty();
                        }
                        if let Some((thrower, stack)) = pickup.thrown {
                            thrown.push((id, thrower, stack));
                        }
                    }
                }
            }
        }
        self.level.entities.restore_players(players);
        let entities = &mut self.level.entities;
        for (picker, thrower, stack) in thrown {
            mob::item_picked_up(level_data.as_deref(), entities, picker, thrower, &stack);
        }
        for item_id in taken {
            entities.despawn(item_id);
        }
        // `resetPosition` for the moves of the next tick.
        for &id in &ids {
            let Some((entity, player)) = self.level.entities.player_entity_mut(id) else {
                continue;
            };
            let entity = entity.as_ref();
            let rot = entity.rot();
            let body = hybrid_game::player::Body {
                pos: entity.pos(),
                velocity: entity.velocity(),
                y_rot: rot.y_rot,
                x_rot: rot.x_rot,
                on_ground: entity
                    .flags()
                    .contains(hybrid_world::entity::EntityFlags::ON_GROUND),
                horizontal_collision: false,
                fall_flying: false,
            };
            player.connection.movement.tick(&body);
        }
    }
}

/// `ExperienceOrb.playerTouch` of the orb `Util.getRandom` picks among those `reach` touches
/// (as the server's player tick does it).
pub(super) fn touch_orb(
    game_data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    player: &mut hybrid_game::player::PlayerData,
    reach: &hybrid_base::Aabb,
) {
    use hybrid_base::random::RandomSource;
    use hybrid_game::experience_orb as orbs;
    let mut near = Vec::new();
    orbs::touching(ents, reach, &mut near);
    if near.is_empty() {
        return;
    }
    let n = i32::try_from(near.len()).unwrap_or(i32::MAX);
    let pick = player.survival.random.next_int_bounded(n);
    let Some(&orb) = usize::try_from(pick).ok().and_then(|i| near.get(i)) else {
        return;
    };
    if player.survival.take_xp_delay != 0 {
        return;
    }
    player.survival.take_xp_delay = orbs::TAKE_XP_DELAY;
    let Some(data) = game_data else {
        return;
    };
    let random = &mut player.survival.random;
    let Some(points) = orbs::take_one(
        ents,
        orb,
        &mut player.inventory,
        &data.enchanting,
        &mut |n| random.next_int_bounded(n),
        &mut |_, _, _, repair, _| Some(repair),
    ) else {
        return;
    };
    if points > 0 {
        let _ = player.survival.give_experience_points(points);
    }
    // The orb goes when its last merged orb was taken.
    if ents.experience_orb(orb).is_some_and(|d| d.count <= 0) {
        ents.despawn(orb);
    }
}

/// The movement state of the client player `entity` before its packets.
fn client_state(entity: &EntityRef<'_>, player: &PlayerData) -> PlayerState {
    let flags = entity.flags();
    let rot = entity.rot();
    PlayerState {
        body: Body {
            pos: entity.pos(),
            velocity: entity.velocity(),
            y_rot: rot.y_rot,
            x_rot: rot.x_rot,
            on_ground: flags.contains(EntityFlags::ON_GROUND),
            horizontal_collision: false,
            fall_flying: flags.contains(EntityFlags::FALL_FLYING),
        },
        shift_key_down: flags.contains(EntityFlags::CROUCHING),
        sprinting: flags.contains(EntityFlags::SPRINTING),
        client: None,
        respawn: false,
        flying: player.survival.flying,
    }
}

/// `WorldPlayers::handle_packets`: the state the packets changed into the entity.
fn apply_client_state(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    state: &PlayerState,
    before: &PlayerState,
) {
    let body = state.body;
    if body.pos != before.body.pos {
        entity.set_pos(body.pos);
    }
    if body.velocity != before.body.velocity {
        entity.set_velocity(body.velocity);
    }
    // By bits: a teleport turns -0.0 into 0.0, which `!=` would not see.
    if body.y_rot.to_bits() != before.body.y_rot.to_bits()
        || body.x_rot.to_bits() != before.body.x_rot.to_bits()
    {
        entity.set_rot(Rotation {
            y_rot: body.y_rot,
            x_rot: body.x_rot,
            y_head_rot: entity.as_ref().rot().y_head_rot,
        });
    }
    entity.set_flags(EntityFlags::ON_GROUND, body.on_ground);
    entity.set_flags(EntityFlags::SPRINTING, state.sprinting);
    player.survival.flying = state.flying;
    if state.shift_key_down != before.shift_key_down {
        // `setShiftKeyDown`; the pose follows in the player's tick (`updatePlayerPose`).
        entity.set_flags(EntityFlags::CROUCHING, state.shift_key_down);
    }
}
