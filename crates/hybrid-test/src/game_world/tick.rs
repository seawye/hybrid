//! The tick of entities and players, portals, explosions, removals and drops.

use super::clients::touch_orb;
use super::{COMMAND_SERVER, ChunkBlocks, GameWorld, ITEM_LIFETIME, MIN_Y, PACK};
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::entity::{EntityTypeId, ids};
use hybrid_game::block;
use hybrid_game::entities::is_mob_kind;
use hybrid_game::item_entity::ItemData;
use hybrid_game::lightning;
use hybrid_game::minecart::{self, MinecartKind};
use hybrid_game::mob::{self, MobSettings, WorldAction};
use hybrid_game::survival::{self, DamageSource, Effect, Rule};
use hybrid_world::entity::EntityId;

impl GameWorld {
    /// `entityTickList.forEach(tickNonPassenger)`: falling blocks, TNT, players
    /// (`ServerPlayer.tick`), mobs, arrows and orbs.
    pub(super) fn tick_entities(&mut self) {
        let level_data = self.level.game_data_arc().cloned();
        let has_players = !self.level.entities.no_players();
        self.mobs
            .begin_tick(self.env, MobSettings::default(), has_players);
        self.mobs.team_push = if self.board_lent {
            COMMAND_SERVER
                .get()
                .and_then(|g| hybrid_server::team_push(&g.0.parts()))
        } else {
            self.scoreboard.team_push()
        };
        // `PiglinAi.angerNearbyPiglins` of the block uses and breaks before.
        let anger = std::mem::take(&mut self.level.output().piglin_anger);
        if !anger.is_empty() {
            self.with_env(|level, ents, env, cx| {
                for (player, only_if_seen) in anger {
                    hybrid_game::mob::anger_nearby_piglins(
                        level,
                        ents,
                        env,
                        cx,
                        player,
                        only_if_seen,
                    );
                }
            });
        }
        // What block entities (beehives) read of the world after the entities.
        self.level.spawner_env.env = self.env;
        self.level.entities.day_time = self.env.day_time;
        let mut cursor = self.level.entities.store.tick_cursor();
        // Passengers tick right after their vehicle ([`hybrid_game::riding::TickWalk`]).
        let mut walk = std::mem::take(&mut self.ride_walk);
        while let Some(step) =
            walk.next(level_data.as_deref(), &mut self.level.entities, &mut cursor)
        {
            let id = match step {
                hybrid_game::riding::Walk::Tick { id, .. } => id,
                hybrid_game::riding::Walk::StopRiding(id)
                | hybrid_game::riding::Walk::SneakOff(id) => {
                    self.with_env(|_, ents, env, _| {
                        hybrid_game::riding::stop_riding(ents, env, id);
                    });
                    continue;
                }
                hybrid_game::riding::Walk::UnitEnd => continue,
            };
            if !hybrid_game::entities::in_ticking_range(&self.level, id) {
                continue;
            }
            let Some(mut entity) = self.level.entities.store.get_mut(id) else {
                continue;
            };
            entity.set_old_pos();
            let kind = entity.as_ref().kind();
            let pos = entity.as_ref().pos();
            if kind == ids::LIGHTNING_BOLT {
                let mut hits = std::mem::take(&mut self.bolt_hits);
                lightning::tick(&mut self.level, id, &mut hits);
                if !hits.is_empty() {
                    self.with_env(|level, ents, env, cx| {
                        for &target in &hits {
                            lightning::thunder_hit(level, ents, env, cx, target, id);
                        }
                    });
                    self.finish_removals();
                    // What the hits queued (a conversion's level event and team), as the
                    // server does.
                    self.apply_actions();
                }
                self.bolt_hits = hits;
                continue;
            }
            if kind == ids::OMINOUS_ITEM_SPAWNER {
                hybrid_game::block::tick_item_spawner(&mut self.level, id);
                self.spawn_drops();
                continue;
            }
            if kind == ids::FALLING_BLOCK {
                // The entities a landing block hurts take the damage (and drop their loot)
                // before it lands.
                let (level, mobs) = (&mut self.level, &mut self.mobs);
                if let Some(resume) = block::tick_until_hurt(level, id, false, mobs) {
                    self.explosion_hurts();
                    self.spawn_drops();
                    block::resume_tick(&mut self.level, id, resume, false, &mut self.mobs);
                }
                self.portal_travel_now();
                continue;
            }
            if kind == ids::TNT {
                hybrid_game::entities::tick_entity(&mut self.level, id, kind);
                self.explosion_hurts();
                continue;
            }
            if kind == ids::PLAYER {
                // `ServerLevel` ticks no removed player (dead for 20 ticks, in the credits).
                if self
                    .level
                    .entities
                    .player(id)
                    .is_some_and(|p| p.survival.removed || p.survival.portal.won_game)
                {
                    continue;
                }
                if let Some(p) = self.level.entities.player_mut(id) {
                    p.connection.movement.tick_client_load_timeout();
                }
                self.tick_client_dig(id);
                if let Some(p) = self.level.entities.player_mut(id) {
                    hybrid_game::block::tick_player_tracker(p);
                    survival::tick_entity(p);
                }
                continue;
            }
            if kind == ids::ITEM {
                self.tick_item_entity(id);
                continue;
            }
            self.tick_other_entity(id, kind, pos);
        }
        self.ride_walk = walk;
        // Leads after the entities (`WorldMobs` of the server): orphaned leads, gone knots.
        let discarded = self.with_env(|level, ents, env, _| {
            let mut discarded = Vec::new();
            hybrid_game::mob::tick_leashes(level, ents, env, &mut discarded);
            discarded
        });
        for d in discarded {
            self.level.entities.despawn(d);
        }
        // No chunk tickets or other worlds here: every chunk of the scenario is forced.
        for request in std::mem::take(&mut self.mobs.travel) {
            if let hybrid_game::portal::TravelRequest::Portal { entity, .. } = request {
                self.leave_through_portal(entity);
            }
        }
        self.mobs.gateways.clear();
        self.spawn_drops();
    }

    /// [`Self::tick_entities`] of an item entity: its portal, then its tick (merging, fire,
    /// despawn).
    #[inline]
    fn tick_item_entity(&mut self, id: EntityId) {
        let level = &mut self.level;
        let (types, facts) = PACK.get().expect("installed");
        let mut ents = std::mem::take(&mut level.entities);
        // `baseTick` handles the portal before the item moves (as the server's
        // `WorldMobs`; the scenario level is the overworld).
        if hybrid_game::portal::tick_portal(level, &mut ents, id, false, &mut self.mobs.travel) {
            level.entities = ents;
            self.portal_travel_now();
            return;
        }
        let settings = hybrid_server::ItemSettings {
            lifetime: ITEM_LIFETIME,
            merge_radius: 0.5,
            idle_interval: 1,
        };
        let burn = {
            let raining = |pos| level.is_raining_at(pos);
            hybrid_server::tick_item(
                &mut ents,
                level,
                id,
                MIN_Y,
                settings,
                &mut self.item_scratch,
                &hybrid_game::item_entity::FireWorld {
                    blocks: &ChunkBlocks(&level.chunks, &level.block_entities),
                    facts,
                    types,
                    raining_at: &raining,
                    reacts: &|s| level.has_entity_inside(s),
                    veto: None,
                },
            )
        };
        level.entities = ents;
        if !burn.is_none() {
            hybrid_game::item_entity::burn_effects(level, id, &burn);
            let mut ents = level.lend_entities();
            hybrid_server::finish_item(&mut ents, level, settings, &mut self.item_scratch);
            level.return_entities(ents);
            level.post_dismounts();
        }
        self.enter_portals(id);
    }

    /// [`Self::tick_entities`] of the other ticking kinds at `pos`: mobs, bosses, minecarts,
    /// boats, arrows, missiles, decorations, orbs and clouds.
    #[inline]
    fn tick_other_entity(&mut self, id: EntityId, kind: EntityTypeId, pos: Vec3) {
        let is_mob = is_mob_kind(kind);
        let is_special = mob::is_special_kind(kind);
        let is_minecart = MinecartKind::of(kind).is_some();
        let is_boat = hybrid_game::vehicle::BoatKind::of(kind).is_some();
        let is_missile = hybrid_game::mob::is_missile_kind(kind);
        let is_decor = hybrid_game::decoration::ticks(kind);
        if !is_mob
            && !is_special
            && !is_minecart
            && !is_boat
            && !is_missile
            && !is_decor
            && !mob::is_arrow_kind(kind)
            && kind != ids::EXPERIENCE_ORB
            && kind != ids::AREA_EFFECT_CLOUD
        {
            return;
        }
        let chunk = BlockPos::containing(pos.x, pos.y, pos.z).chunk();
        if !self.level.chunks.in_entity_ticking_range(chunk) || !self.level.is_block_ticking(chunk)
        {
            return;
        }
        // `baseTick` handles the portal first (as the server's `WorldMobs`; throwables
        // inside their own tick).
        let throwable = is_missile
            && self
                .level
                .entities
                .missile(id)
                .is_some_and(|d| d.kind.is_throwable());
        if !throwable {
            let mut ents = std::mem::take(&mut self.level.entities);
            let leaves = hybrid_game::portal::tick_portal(
                &self.level,
                &mut ents,
                id,
                false,
                &mut self.mobs.travel,
            );
            self.level.entities = ents;
            if leaves {
                self.portal_travel_now();
                return;
            }
        }
        if kind == ids::EXPERIENCE_ORB {
            hybrid_game::entities::tick_entity(&mut self.level, id, kind);
            self.enter_portals(id);
            return;
        }
        self.with_env(|level, ents, env, cx| {
            if is_mob {
                mob::tick(level, ents, env, cx, id);
            } else if is_special {
                mob::special_tick(level, ents, env, cx, id);
            } else if is_minecart {
                minecart::tick(level, ents, env, cx, id);
            } else if is_boat {
                hybrid_game::vehicle::tick_boat(level, ents, env, cx, id);
            } else if mob::is_arrow_kind(kind) {
                mob::tick_arrow(level, ents, env, cx, id);
            } else if is_missile {
                hybrid_game::mob::missile_tick(level, ents, env, cx, id);
            } else if is_decor {
                hybrid_game::decoration::tick(level, ents, env, cx, id);
            } else {
                hybrid_game::effect::cloud_tick(level, ents, env, cx, id);
            }
        });
        if !self.mobs.actions.is_empty() {
            self.apply_actions();
        }
        if !throwable {
            self.enter_portals(id);
        }
        let ents = &mut self.level.entities;
        if ents.mob(id).is_some_and(|m| m.removed) {
            ents.despawn(id);
        }
        self.finish_removals();
    }

    /// The nether and end portal travels queued by the entity that just ticked: Vanilla moves
    /// it inside `handlePortal`, before the next entity ticks.
    fn portal_travel_now(&mut self) {
        for request in std::mem::take(&mut self.mobs.travel) {
            if let hybrid_game::portal::TravelRequest::Portal { entity, .. } = request {
                self.leave_through_portal(entity);
            } else {
                self.mobs.travel.push(request);
            }
        }
    }

    /// `entityInside` of the portals on the entity's way this tick.
    fn enter_portals(&mut self, id: EntityId) {
        let mut ents = std::mem::take(&mut self.level.entities);
        hybrid_game::portal::enter_portals(&self.level, &mut ents, id, &mut self.mobs.gateways);
        self.level.entities = ents;
    }

    /// An entity through a nether or end portal leaves the level with its passengers
    /// (`teleportCrossDimension`). The other dimension is not observed, but the copies made
    /// there take an entity id and a seed each, the vehicle's first.
    fn leave_through_portal(&mut self, entity: EntityId) {
        let ents = &mut self.level.entities;
        let passengers: Vec<EntityId> = ents
            .passengers_of(entity)
            .iter()
            .copied()
            .filter(|&p| ents.player(p).is_none())
            .collect();
        for _ in 0..=passengers.len() {
            self.network_ids.next();
            hybrid_game::seeds::new_entity_seed(&self.level.seeds);
        }
        for p in passengers {
            ents.despawn(p);
        }
        ents.despawn(entity);
    }

    /// What the last mob tick queued (`WorldMobs::apply_actions` of the server).
    pub(super) fn apply_actions(&mut self) {
        for action in std::mem::take(&mut self.mobs.actions) {
            match action {
                WorldAction::Explode(_) | WorldAction::ExplodeWith { .. } => {
                    action.explode(&mut self.level, &self.rules);
                    self.explosion_hurts();
                }
                WorldAction::Level(action) => action.apply(&mut self.level),
                // The team moves on the scoreboard the commands use now.
                WorldAction::ConvertTeam { from, to, leave } => {
                    if self.board_lent {
                        if let Some(g) = COMMAND_SERVER.get() {
                            hybrid_server::convert_team(&g.0.parts(), from, to, leave);
                        }
                    } else {
                        let from = hybrid_protocol::types::Uuid(from).to_string();
                        if let Some(team) = self.scoreboard.team_of(&from).map(|t| t.name.clone()) {
                            let to = hybrid_protocol::types::Uuid(to).to_string();
                            self.scoreboard.join_team(&to, &team);
                            if leave {
                                self.scoreboard.leave_team(&from);
                            }
                        }
                    }
                }
                WorldAction::PearlLanding(pearl) => {
                    self.with_env(|level, ents, env, cx| {
                        hybrid_game::mob::land_after(level, ents, env, cx, pearl);
                    });
                }
                other => {
                    other.apply_to_level(&mut self.level);
                }
            }
        }
        self.finish_removals();
    }

    /// The explosion damage of the living entities the last explosions hit
    /// (`WorldMobs::apply_explosion_hurts` of the server).
    pub(super) fn explosion_hurts(&mut self) {
        if self.level.output().explosion_hurts.is_empty()
            && self.level.output().falling_hurts.is_empty()
        {
            self.level.finish_explosion();
            return;
        }
        let mut hurts = std::mem::take(&mut self.level.output().explosion_hurts).into_iter();
        let mut falling = std::mem::take(&mut self.level.output().falling_hurts);
        loop {
            self.with_env(|level, ents, env, cx| {
                hybrid_game::block::apply_falling_hurts(
                    level,
                    ents,
                    env,
                    cx,
                    std::mem::take(&mut falling),
                );
                for hurt in hurts.by_ref() {
                    hurt.aim(ents);
                    let mut source = match (hurt.source, hurt.indirect) {
                        _ if hurt.bad_respawn_point => {
                            DamageSource::of(env.types.bad_respawn_point)
                        }
                        // An enchantment's `explode` with a damage type: from the user or the centre.
                        _ if hurt.damage.is_some() => {
                            let (kind, by_user) =
                                hurt.damage.unwrap_or((env.types.explosion, false));
                            match hurt.source.filter(|_| by_user) {
                                Some(user) => mob::entity_source(ents, kind, user, user),
                                None => DamageSource::of(kind),
                            }
                        }
                        (Some(direct), Some(cause)) => {
                            mob::entity_source(ents, env.types.player_explosion, cause, direct)
                        }
                        (direct, _) => {
                            let mut source = DamageSource::of(env.types.explosion);
                            source.direct = direct;
                            source.position = Some(
                                direct
                                    .and_then(|d| ents.store.get(d))
                                    .map_or(hurt.center, |e| e.pos()),
                            );
                            source
                        }
                    };
                    source.position.get_or_insert(hurt.center);
                    if ents.minecart(hurt.target).is_some() {
                        minecart::hurt(ents, env, cx, hurt.target, source, hurt.amount);
                        continue;
                    }
                    let first = env.out.len();
                    mob::combat_hurt(level, ents, env, cx, hurt.target, source, hurt.amount);
                    // Award the orbs before the next victim draws entity seeds for its drops.
                    if env
                        .out
                        .get(first..)
                        .unwrap_or_default()
                        .iter()
                        .any(|e| matches!(e, hybrid_game::survival::Effect::Experience { .. }))
                    {
                        break;
                    }
                }
            });
            // What the victims dropped (`dropAllDeathLoot`: items and experience orbs) comes
            // before the blocks' drops of `interactWithBlocks`, as the server settles it.
            self.settle_drops();
            if hurts.len() == 0 {
                break;
            }
        }
        // `interactWithBlocks` after `hurtEntities`.
        self.level.finish_explosion();
        self.finish_removals();
    }

    pub(super) fn finish_removals(&mut self) {
        for d in std::mem::take(&mut self.mobs.discarded) {
            self.level.entities.despawn(d);
        }
    }

    /// The item entities of the drops since the last call (`spawn_drops` of the server), then
    /// the game events of the effects (as the server posts them after delivering); the other
    /// effects go to clients nobody has.
    pub(super) fn spawn_drops(&mut self) {
        self.settle_drops();
        for effect in std::mem::take(&mut self.effects) {
            if let Effect::GameEvent {
                event,
                pos,
                context,
            } = effect
            {
                self.level.game_event(event, pos, context);
            }
        }
    }

    /// The item entities and experience orbs of the effects since the last call, as the
    /// server's `settle` spawns them; the game events stay queued for [`Self::spawn_drops`].
    fn settle_drops(&mut self) {
        let mut events = Vec::new();
        for effect in std::mem::take(&mut self.effects) {
            if matches!(effect, Effect::GameEvent { .. }) {
                events.push(effect);
                continue;
            }
            // `ServerPlayer.die`: `tellNeutralMobsThatIDied` (as the server does on this effect).
            if let Effect::Died { victim, .. } = effect
                && self.level.entities.player(victim).is_some()
                && self.rules.bool(Rule::FORGIVE_DEAD_PLAYERS)
            {
                hybrid_game::mob::tell_neutral_mobs_player_died(&mut self.level.entities, victim);
            }
            if let Effect::Experience { pos, amount, cause } = effect {
                // The merge group comes from the level random (`tryMergeToExisting`).
                self.level.award_experience_by(pos, amount, cause);
            }
            if let Effect::DropItem {
                dropper: _,
                uuid,
                random: item_random,
                pos,
                velocity,
                y_rot,
                pickup_delay,
                stack,
            } = effect
            {
                self.level.entities.spawn_item(
                    self.network_ids.next(),
                    uuid,
                    pos,
                    velocity,
                    y_rot,
                    ItemData::new(stack, pickup_delay, None, item_random),
                );
            }
        }
        // Effects queued while spawning come after the earlier game events.
        events.append(&mut self.effects);
        self.effects = events;
    }

    /// `ServerPlayer.doTick` of every player (the connection tick).
    pub(super) fn tick_players(&mut self) {
        let players: Vec<EntityId> = self
            .level
            .entities
            .all_players()
            .map(|(id, _)| id)
            .collect();
        if players.is_empty() {
            return;
        }
        // `Player.tick`'s sleep part.
        hybrid_game::survival::update_sleeping_player_list(&mut self.level);
        hybrid_game::survival::tick_players(&mut self.level, &hybrid_game::hooks::NoHooks);
        self.with_env(|level, ents, env, cx| {
            let mut solids = Vec::new();
            for &id in &players {
                survival::forget_last_hurt_by_mob(ents, id, true);
                let result = {
                    let Some((mut entity, data)) = ents.player_entity_mut(id) else {
                        continue;
                    };
                    let std::ops::ControlFlow::Continue(result) =
                        survival::do_tick_base(&mut entity, data, env)
                    else {
                        continue;
                    };
                    result
                };
                // `LivingEntity.tick`: `updatingUsingItem` after the base tick, before
                // `aiStep`.
                hybrid_game::player::using::tick(ents, env, id);
                // `detectEquipmentUpdates` before `aiStep`: the attribute modifiers of the
                // equipment change only here, as on the server.
                if let Some((entity, data)) = ents.player_entity_mut(id) {
                    let network_id = entity.as_ref().network_id().0;
                    let changed = data.equipment_changes(None);
                    if !changed.is_empty() || data.survival.equipment_dirty {
                        let slots: Vec<u8> = changed.iter().map(|(slot, _)| *slot).collect();
                        let _ = hybrid_game::effect::player_equipment_update(
                            level.game_data(),
                            network_id,
                            data,
                            false,
                            &slots,
                        );
                    }
                }
                survival::server_step_solids(ents, id, &mut solids);
                survival::note_vehicle_movement(ents, id);
                let result = {
                    let Some((mut entity, data)) = ents.player_entity_mut(id) else {
                        continue;
                    };
                    survival::do_tick_ai(&mut entity, data, env, result, &solids)
                };
                // `pushEntities` and `touch` at the end of the player's `aiStep`.
                hybrid_game::mob::player_ai_step_end(level, ents, env, cx, id, |ents, reach| {
                    // `touch` → `AbstractArrow.playerTouch`: arrows and tridents it picks
                    // up.
                    let mut near = Vec::new();
                    ents.store.for_each_non_player_in(reach, |e| near.push(e));
                    let mut players = ents.lend_players();
                    let row = ents.player_row(id);
                    let uuid = ents.store.get(id).map(|e| e.uuid());
                    let mut thrown = Vec::new();
                    for p in near {
                        let Some(data) = row.and_then(|r| players.get_mut(r)) else {
                            continue;
                        };
                        // `ItemEntity.playerTouch`, as for the client players.
                        if let Some(item) = ents.item_mut(p) {
                            let target_ok = item.target.is_none_or(|t| Some(t) == uuid);
                            if item.pickup_delay != 0 || !target_ok || item.stack.is_empty() {
                                continue;
                            }
                            if let Some(pickup) =
                                item.pick_up(data, level.settings.report_partial_pickups, None)
                            {
                                thrown.extend(pickup.thrown);
                                if item.stack.is_empty() {
                                    ents.despawn(p);
                                } else if let Some(mut e) = ents.store.get_mut(p) {
                                    e.mark_data_dirty();
                                }
                            }
                            continue;
                        }
                        if hybrid_game::mob::try_pickup(ents, p, data, id) {
                            ents.despawn(p);
                        }
                    }
                    // Then one of the touched orbs (`Util.getRandom`):
                    // `ExperienceOrb.playerTouch`.
                    if let Some(data) = row.and_then(|r| players.get_mut(r)) {
                        touch_orb(level.game_data(), ents, data, reach);
                    }
                    ents.restore_players(players);
                    for (thrower, stack) in thrown {
                        mob::item_picked_up(level.game_data(), ents, id, thrower, &stack);
                    }
                });
                let riptide = ents.plugin_riptide(id);
                let Some((mut entity, data)) = ents.player_entity_mut(id) else {
                    continue;
                };
                survival::do_tick_end(&mut entity, data, env, result, riptide);
                hybrid_game::player::apply_pending_teleports(ents, env, id);
            }
            hybrid_game::spear::tick_players(level, ents, env, cx);
        });
        // The players' contact with blocks (`post_player_game_events` of the server).
        let mut actions = Vec::new();
        for (_, p) in self.level.entities.all_players_mut() {
            actions.append(&mut p.survival.world_actions);
        }
        for action in actions {
            match action {
                hybrid_game::mob::WorldAction::Level(action) => action.apply(&mut self.level),
                other => {
                    other.apply_to_level(&mut self.level);
                }
            }
        }
        self.spawn_drops();
    }
}
