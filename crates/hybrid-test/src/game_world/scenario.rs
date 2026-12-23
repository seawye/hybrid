//! The `ScenarioWorld` implementation and its observations.

use super::{
    GameWorld, HEIGHT, SETTLE_LIMIT, command_server, environment, light, open_level, weather_data,
};
use crate::scenario::{EntitySpec, Hurt};
use crate::trace::{EntityObs, TickObs};
use crate::world::{ScenarioWorld, SectionRead};
use hybrid_base::random::LegacyRandom;
use hybrid_base::{BlockPos, ChunkPos, Vec3};
use hybrid_data::block::{BlockId, BlockState};
use hybrid_data::entity::ids;
use hybrid_game::level::{Level, LevelOutput, SavedTickets, update};
use hybrid_game::lightning;
use hybrid_game::mob::{self, MobContext};
use hybrid_game::survival::{DamageSource, Rule};
use hybrid_world::entity::EntityId;
use hybrid_world::ticks::LevelTicks;
use light::{storing_sections, visible_light};
use std::sync::Arc;

impl ScenarioWorld for GameWorld {
    /// Like the recorder's `getChunkNow`, which puts the chunk into the chunk cache.
    fn is_loaded(&self, pos: BlockPos) -> bool {
        self.level.is_loaded(pos) && self.level.chunks.chunk_now(pos.chunk())
    }

    fn section_blocks(&self, chunk: ChunkPos, section_y: i32) -> SectionRead<'_> {
        if !self.is_loaded(BlockPos::new(chunk.x << 4, 0, chunk.z << 4)) {
            return SectionRead::Unloaded;
        }
        // `block` reads through the same view: `None` outside the build height.
        match self.level.view().chunks().section_blocks(chunk, section_y) {
            Some(blocks) => SectionRead::Blocks(blocks),
            None => SectionRead::Unknown,
        }
    }

    fn set_forced(&mut self, chunks: &[ChunkPos], forced: bool) -> Result<(), String> {
        self.force(chunks, forced, Vec::new())
    }

    /// `MinecraftServer.stopServer` (every chunk saved with its entities, block entities and
    /// scheduled ticks, the chunk tickets and the random sequences), then a new level on the saved chunks: the saved
    /// tickets come back and `prepareLevels` runs the chunk system until their chunks are full.
    /// The game time is kept like `level.dat` keeps it.
    fn restart(&mut self) -> Result<(), String> {
        if !self.names.is_empty() || !self.level.entities.no_players() {
            return Err("scenarios with entities cannot restart".to_owned());
        }
        self.level.save(true);
        let tickets = self.level.forced.save_tickets(&SavedTickets::default());
        // Through the saved file's bytes, like the saved data store.
        let mut bytes = Vec::new();
        hybrid_nbt::write::write_named("", &tickets, &mut bytes).map_err(|e| e.to_string())?;
        let budget =
            &mut hybrid_nbt::Budget::new(hybrid_nbt::read::FILE_QUOTA, hybrid_nbt::read::MAX_DEPTH);
        let tickets = hybrid_nbt::read::read_named(&mut bytes.as_slice(), budget)
            .map_err(|e| e.to_string())?;
        // The server's random sequences (`random_sequences.dat`) the same way.
        let sequences = hybrid_game::random_sequences::SAVED_DATA;
        let saved = self
            .level
            .random_sequences()
            .lock()
            .map_err(|e| e.to_string())?
            .to_nbt();
        let mut bytes = Vec::new();
        hybrid_nbt::write::write_named(sequences, &saved, &mut bytes).map_err(|e| e.to_string())?;
        let budget =
            &mut hybrid_nbt::Budget::new(hybrid_nbt::read::FILE_QUOTA, hybrid_nbt::read::MAX_DEPTH);
        let saved = hybrid_nbt::read::read_named(&mut bytes.as_slice(), budget)
            .map_err(|e| e.to_string())?;
        let game_time = self.level.game_time();
        let (mut level, network_ids) = open_level(&self.spec, Arc::clone(&self.store))?;
        level.spawner_env.env = self.env;
        // The recorder's seed streams belong to the process and go on across the restart.
        level.seeds = self.level.seeds.clone();
        level.set_random_sequences(Arc::new(std::sync::Mutex::new(
            hybrid_game::random_sequences::RandomSequences::load(self.spec.seed, &saved),
        )));
        level.set_game_time(game_time);
        let Level { chunks, forced, .. } = &mut level;
        forced.load_tickets(chunks, &tickets);
        self.level = level;
        self.weather = weather_data(&self.spec);
        self.network_ids = network_ids;
        self.mobs = MobContext::default();
        self.effects.clear();
        for _ in 0..SETTLE_LIMIT {
            self.level.tick_chunk_runtime();
            self.level.post_process();
            if self.level.chunks.pending_full() == 0 {
                return Ok(());
            }
        }
        Err("the saved forced chunks do not load".to_owned())
    }

    fn bonemeal(&mut self, pos: BlockPos) -> Result<(), String> {
        let bone_meal =
            hybrid_data::item::ItemId::by_name("minecraft:bone_meal").ok_or("no bone meal item")?;
        let mut stack = hybrid_game::item::ItemStack::new(bone_meal.0, 1);
        hybrid_game::block::grow_crop(&mut self.level, pos, &mut stack);
        Ok(())
    }

    fn set_block_raw(&mut self, pos: BlockPos, state: BlockState) {
        self.level
            .set_block(pos, state, update::CLIENTS | update::KNOWN_SHAPE);
    }

    fn place_block(&mut self, pos: BlockPos, state: BlockState) {
        self.level.set_block(pos, state, update::ALL);
    }

    fn block(&self, pos: BlockPos) -> BlockState {
        self.level.view().block(pos)
    }

    /// The simulation phases of `ServerLevel.tick`: game time, scheduled block then fluid
    /// ticks, the chunk source (post-processing, random ticks), block events, entities, block
    /// entities, entity management (pending entity loads).
    fn step(&mut self) {
        // Command blocks run commands during the tick: on the scenario's scoreboard.
        if self.level.command_runner().is_some() && !self.board_lent {
            self.with_board(Self::step);
            return;
        }
        // `MinecraftServer.tickChildren`: the clocks advance before the levels tick.
        if self.rules.bool(Rule::ADVANCE_TIME) {
            self.clock_time += 1;
        }
        // `ServerLevel.tick`: `advanceWeatherCycle` with the level random.
        let advance_weather = self.rules.bool(Rule::ADVANCE_WEATHER);
        let mut weather = self.level.weather();
        weather.advance(
            Some(&mut self.weather),
            advance_weather,
            self.level.random(),
            &mut Vec::new(),
        );
        self.level.set_weather(weather);
        // The night skip; rain stops with `advance_weather` (`resetWeatherCycle`).
        if hybrid_game::survival::skip_night(&mut self.level, &hybrid_game::hooks::NoHooks)
            && advance_weather
            && weather.is_raining()
        {
            self.weather.reset_cycle();
        }
        // `updateSkyBrightness`: what this tick's block ticks read of the sky.
        if self.env.day_time != self.clock_time || advance_weather {
            self.env = environment(&self.spec, self.clock_time, weather, &mut self.level);
            self.level.spawner_env.env = self.env;
            self.level.entities.day_time = self.env.day_time;
        }
        let level = &mut self.level;
        level.tick_time();
        level.run_scheduled_ticks();
        level.chunks.purge_stale_tickets();
        level.tick_chunk_runtime();
        level.post_process();
        let mut scratch = Vec::new();
        level.tick_chunks(&mut scratch, &hybrid_game::level::Phases::INLINE);
        level.run_block_events();
        self.tick_entities();
        let level = &mut self.level;
        level.tick_block_entities();
        level.tick_entity_manager();
        // Nobody watches: drop what would go to clients, and the destroyed entities (the
        // scenario scoreboard keeps their scores).
        *level.output() = LevelOutput::default();
        let _ = level.entities.take_destroyed();
        let mut changes = Vec::new();
        level.chunks.take_block_changes(&mut changes);
        // The light of this tick's changes is there when the next tick starts.
        level.chunks.flush_light();
        let mut light = Vec::new();
        level.chunks.take_light_changes(&mut light);
        self.tick_players();
        // `BrushItem.onUseTick` in the players' `updateUsingItem` (as the server's world tick).
        hybrid_game::player::using::tick_brushes(&mut self.level);
        self.tick_client_connections();
        // The world tick ends (`Chunks::end_tick` of the server's).
        self.level.chunks.set_sync_loads_in_tick(true);
    }

    fn settle_light(&mut self) {
        self.level.chunks.flush_light();
    }

    fn block_ticks(&self, min: BlockPos, max: BlockPos, out: &mut Vec<TickObs>) {
        observe_ticks(
            &self.level,
            self.level.chunks.block_ticks(),
            min,
            max,
            out,
            |kind| BlockId(kind).name().to_owned(),
        );
    }

    fn fluid_ticks(&self, min: BlockPos, max: BlockPos, out: &mut Vec<TickObs>) {
        observe_ticks(
            &self.level,
            self.level.chunks.fluid_ticks(),
            min,
            max,
            out,
            |kind| {
                hybrid_data::registry::FLUID
                    .name(kind)
                    .unwrap_or("?")
                    .to_owned()
            },
        );
    }

    fn block_entities(&self, min: BlockPos, max: BlockPos, out: &mut Vec<String>) {
        observe_block_entities(&self.level, |p| self.is_loaded(p), min, max, out);
    }

    fn light(&mut self, min: BlockPos, max: BlockPos, out: &mut Vec<u8>) {
        if !self.light {
            return;
        }
        let chunks = &mut self.level.chunks;
        chunks.flush_light();
        let layers = HEIGHT as usize / 16 + 2;
        let mut storing = std::collections::HashMap::new();
        for y in min.y..=max.y {
            for z in min.z..=max.z {
                for x in min.x..=max.x {
                    let pos = BlockPos::new(x, y, z);
                    let storing = storing
                        .entry(pos.chunk())
                        .or_insert_with(|| storing_sections(chunks, pos.chunk(), layers));
                    out.push(visible_light(chunks, storing, pos));
                }
            }
        }
    }

    fn entities(&self, min: BlockPos, max: BlockPos, out: &mut Vec<EntityObs>) {
        let store = &self.level.entities.store;
        for id in store.ids() {
            let Some(e) = store.get(id) else {
                continue;
            };
            let pos = e.pos();
            let block = BlockPos::new(
                pos.x.floor() as i32,
                pos.y.floor() as i32,
                pos.z.floor() as i32,
            );
            if !inside(block, min, max) {
                continue;
            }
            // `tickDeath` removed a dead player from the level (its connection still ticks it).
            if self
                .level
                .entities
                .player(id)
                .is_some_and(|p| p.survival.removed)
            {
                continue;
            }
            // A player moves by its client: its server-side motion is not part of the trace.
            let v = if e.kind() == ids::PLAYER {
                Vec3::ZERO
            } else {
                e.velocity()
            };
            out.push(EntityObs {
                kind: e.kind().name().to_owned(),
                pos: [pos.x, pos.y, pos.z],
                motion: [v.x, v.y, v.z],
                detail: self.detail(id),
            });
        }
    }

    /// Players, the level random reseeded with the world seed, then the other entities.
    fn add_entities(&mut self, entities: &[EntitySpec], entity_seed: i64) -> Result<(), String> {
        self.level.seeds.parity_mut().set_entity_stream(None);
        for (i, spec) in entities.iter().enumerate() {
            if spec.is_player() && spec.join.is_none() {
                self.add_player(spec, i)?;
            }
        }
        *self.level.random() = self
            .spec
            .overworld_random_state
            .map_or_else(|| LegacyRandom::new(self.seed), LegacyRandom::from_state);
        self.level.set_rand_value(self.seed as i32);
        for (i, spec) in entities.iter().enumerate() {
            if !spec.is_player() {
                self.add_mob(spec, i)?;
            }
        }
        self.level.set_entity_seed(entity_seed);
        for (uuid, name) in &self.names {
            if let Some(e) = self
                .by_uuid(*uuid)
                .and_then(|id| self.level.entities.store.get(id))
            {
                self.network_names.push((name.clone(), e.network_id().0));
            }
        }
        self.level
            .seeds
            .parity_mut()
            .seed_entity_random(entity_seed);
        Ok(())
    }

    fn join(&mut self, spec: &EntitySpec, index: usize) -> Result<(), String> {
        self.add_player(spec, index)?;
        let id = self.named(&spec.name)?;
        if let Some(e) = self.level.entities.store.get(id) {
            self.network_names
                .push((spec.name.clone(), e.network_id().0));
        }
        Ok(())
    }

    fn lightning(&mut self, column: BlockPos) -> Result<(), String> {
        let input = lightning::StrikeInput {
            spawn_mobs: self.rules.bool(Rule::SPAWN_MOBS),
            clock_time: self.clock_time,
        };
        lightning::strike(&mut self.level, column, input);
        Ok(())
    }

    fn level_rng(&mut self) -> Option<i64> {
        (self.level_rng || !self.names.is_empty()).then(|| self.level.random().state())
    }

    fn hurt(&mut self, hurt: &Hurt) -> Result<(), String> {
        let target = self.named(&hurt.entity)?;
        let by = hurt.by.as_deref().map(|b| self.named(b)).transpose()?;
        let is_player = by.is_some_and(|b| self.level.entities.player(b).is_some());
        self.with_env(|level, ents, env, cx| {
            let source = match by {
                Some(b) if is_player => mob::entity_source(ents, env.types.player_attack, b, b),
                Some(b) => mob::entity_source(ents, env.types.mob_attack, b, b),
                None => DamageSource::of(env.types.generic),
            };
            mob::combat_hurt(level, ents, env, cx, target, source, hurt.amount);
        });
        // What the hurt queued (the death's game event reaches a sculk catalyst at once, like
        // Vanilla's `gameEvent`).
        self.apply_actions();
        self.finish_removals();
        self.spawn_drops();
        Ok(())
    }

    fn handle_pending_packets(&mut self) -> Result<(), String> {
        if self.queued {
            self.handle_clients()?;
        }
        Ok(())
    }

    fn command(&mut self, line: &str) -> Result<Vec<String>, String> {
        // Command blocks run on the same server's dispatcher.
        if self.level.command_runner().is_none() {
            let (global, frame) = command_server();
            hybrid_server::install_command_runner(&global.parts(), &**frame, &mut self.level);
        }
        let feedback = self.with_board(|w| {
            let (global, frame) = command_server();
            hybrid_server::run_command_on_level(
                &global.parts(),
                &**frame,
                &mut w.level,
                Vec3::ZERO,
                line,
                w.spec.feedback,
            )
        })?;
        self.finish_removals();
        self.spawn_drops();
        Ok(feedback)
    }

    fn use_item(&mut self, op: &crate::scenario::UseItemOp) -> Result<(), String> {
        use crate::scenario::UseMode;
        use hybrid_protocol::packets::play::serverbound::Hand;
        let player = self.named(&op.entity)?;
        let stack_of = |item: &str, count: i32, components: Option<&str>| {
            let mut c = hybrid_nbt::Compound::new();
            c.insert("id", hybrid_nbt::Tag::String(item.to_owned()));
            c.insert("count", hybrid_nbt::Tag::Int(count));
            if let Some(snbt) = components {
                let components =
                    hybrid_nbt::snbt::parse_compound(snbt).map_err(|e| e.to_string())?;
                c.insert("components", hybrid_nbt::Tag::Compound(components));
            }
            let stack = hybrid_item::item_nbt::stack_from_nbt(&c);
            if stack.is_empty() {
                return Err(format!("unknown item {item}"));
            }
            Ok(stack)
        };
        if let Some(item) = &op.item {
            let stack = stack_of(item, op.count, op.components.as_deref())?;
            if let Some(p) = self.level.entities.player_mut(player) {
                let slot = p.inventory.selected;
                p.inventory.set(slot, stack);
            }
        }
        for entry in &op.inventory {
            let stack = stack_of(&entry.item, entry.count, entry.components.as_deref())?;
            if let Some(p) = self.level.entities.player_mut(player) {
                p.inventory.set(entry.slot, stack);
            }
        }
        if let Some(food) = op.food
            && let Some(p) = self.level.entities.player_mut(player)
        {
            p.survival.food.food_level = food;
        }
        if let Some(target) = &op.target {
            // `Player.interactOn` with the stack in the main hand.
            let target = self.named(target)?;
            self.with_env(|level, ents, env, cx| {
                mob::interact_on(level, ents, env, cx, player, target, Hand::MainHand, false);
            });
            self.spawn_drops();
            return Ok(());
        }
        if op.mode == UseMode::Use {
            // The `use_item` packet handler first (buckets, bottles, books, ...); what it
            // leaves to the entities follows (`EntityAction::UseItem`).
            let handled = self.click(&crate::scenario::PlayerUse {
                entity: op.entity.clone(),
                attack: false,
                air: true,
                pos: BlockPos::new(0, 0, 0),
                face: "up".to_owned(),
                hit: None,
                item: None,
                count: op.count,
                components: None,
                offhand: false,
                sneak: false,
                food: None,
            })?;
            if handled {
                return Ok(());
            }
        }
        if let Some(distance) = op.fall_distance
            && let Some(p) = self.level.entities.player_mut(player)
        {
            p.survival.fall_distance = distance;
        }
        let target = match &op.mode {
            UseMode::Attack(name) => Some(self.named(name)?),
            _ => None,
        };
        let network_ids = Arc::clone(&self.network_ids);
        self.with_env(|level, ents, env, cx| match (&op.mode, target) {
            (UseMode::Use, _) => hybrid_game::player::use_item(
                level,
                ents,
                env,
                cx,
                &network_ids,
                player,
                Hand::MainHand,
            ),
            (UseMode::Release, _) => {
                hybrid_game::player::using::release(ents, env, &network_ids, player);
            }
            (UseMode::Attack(_), Some(target)) => {
                hybrid_game::player::attack_entity(level, ents, env, cx, player, target);
            }
            (UseMode::Attack(_), None) => {}
            (UseMode::Stab, _) => {
                hybrid_game::spear::player_stab(level, ents, env, cx, player);
            }
        });
        self.apply_actions();
        self.finish_removals();
        self.spawn_drops();
        Ok(())
    }

    /// `ServerPlayerGameMode.useItemOn` (through `handleUseItemOn`) or `START_DESTROY_BLOCK`
    /// of a scenario player, on the real packet handlers.
    fn player_use(&mut self, click: &crate::scenario::PlayerUse) -> Result<(), String> {
        self.click(click).map(drop)
    }

    fn packet(&mut self, op: &crate::scenario::PacketOp) -> Result<(), String> {
        let id = self.named(&op.entity)?;
        let target = match &op.target {
            Some(t) => Some(self.target(t)?),
            None => None,
        };
        let packet_id = hybrid_protocol::ids::play::serverbound::NAMES
            .iter()
            .position(|n| n.strip_prefix("minecraft:").unwrap_or(n) == op.packet)
            .ok_or_else(|| format!("unknown serverbound play packet `{}`", op.packet))?;
        let mut bytes = Vec::new();
        hybrid_protocol::codec::write_varint(
            &mut bytes,
            i32::try_from(packet_id).map_err(|e| e.to_string())?,
        );
        bytes.extend(op.body(target)?);
        let packet = hybrid_protocol::sets::ServerboundPlay::decode(&bytes)
            .map_err(|e| format!("`{}` does not decode: {e}", op.packet))?;
        self.send(id, packet)
    }

    fn client_begin(&mut self) -> Result<(), String> {
        use hybrid_protocol::packets::play::serverbound::{AcceptTeleportation, PlayerLoaded};
        use hybrid_protocol::sets::ServerboundPlay;
        let ids: Vec<EntityId> = self.clients.iter().map(|c| c.id).collect();
        let joining: Vec<EntityId> = self
            .clients
            .iter_mut()
            .filter_map(|c| (!std::mem::replace(&mut c.joined, true)).then_some(c.id))
            .collect();
        for id in ids {
            let Some(p) = self.level.entities.player(id) else {
                continue;
            };
            let Some((teleport, to)) = p.connection.movement.pending_teleport() else {
                continue;
            };
            let rot = self
                .level
                .entities
                .store
                .get(id)
                .map(|e| e.rot())
                .ok_or("the player is gone")?;
            self.send(
                id,
                ServerboundPlay::AcceptTeleportation(AcceptTeleportation {
                    id: teleport,
                    x: to.x,
                    y: to.y,
                    z: to.z,
                    y_rot: rot.y_rot,
                    x_rot: rot.x_rot,
                }),
            )?;
        }
        for id in joining {
            self.send(id, ServerboundPlay::PlayerLoaded(PlayerLoaded))?;
        }
        Ok(())
    }

    fn client_end(&mut self) -> Result<(), String> {
        use hybrid_protocol::packets::play::serverbound::ClientTickEnd;
        use hybrid_protocol::sets::ServerboundPlay;
        let ids: Vec<EntityId> = self.clients.iter().map(|c| c.id).collect();
        if self.spec.client_tick_end {
            for id in ids {
                self.send(id, ServerboundPlay::ClientTickEnd(ClientTickEnd))?;
            }
        }
        self.handle_clients()
    }

    fn throw_potion(&mut self, op: &crate::scenario::ThrowPotionOp) -> Result<(), String> {
        use hybrid_game::effect::{self, ThrownPotion, potion::PotionContents};
        let by = op.by.as_deref().map(|b| self.named(b)).transpose()?;
        let item = hybrid_data::registry::ITEM
            .id(&op.item)
            .ok_or_else(|| format!("unknown item {}", op.item))?;
        let potion = hybrid_data::registry::POTION
            .id(&op.potion)
            .ok_or_else(|| format!("unknown potion {}", op.potion))?;
        let mut stack = hybrid_game::item::ItemStack::new(item, 1);
        stack.set_component(
            hybrid_protocol::components::ids::POTION_CONTENTS,
            PotionContents::of(potion).encode(),
        );
        let kind = effect::thrown_kind_of(&stack).ok_or("throw_potion needs a throwable potion")?;
        let ents = &mut self.level.entities;
        let owner_uuid = by.and_then(|b| ents.store.get(b)).map(|e| e.uuid());
        let uuid = 0x7072_6f6a_0000_0000_0000_0000_0000_0000_u128 | u128::from(potion);
        let [x, y, z] = op.pos;
        let [dx, dy, dz] = op.motion;
        let mut new = hybrid_world::entity::NewEntity::new(
            kind,
            self.network_ids.next(),
            uuid,
            Vec3::new(x, y, z),
        );
        new.velocity = Vec3::new(dx, dy, dz);
        self.level.entities.spawn_special(
            new,
            hybrid_game::mob::SpecialData::ThrownPotion(Box::new(ThrownPotion {
                owner: by,
                owner_uuid,
                stack: stack.into(),
                left_owner: false,
                tick_count: 0,
                has_been_shot: false,
                fall_distance: 0.0,
                fluids: hybrid_game::mob::FluidTracking::default(),
                random_state: 0,
            })),
        );
        Ok(())
    }

    fn effect(&mut self, effect: &crate::scenario::EffectOp) -> Result<(), String> {
        let target = self.named(&effect.entity)?;
        let kind = hybrid_game::effect::MobEffect::by_name(&effect.effect)
            .ok_or_else(|| format!("unknown effect {}", effect.effect))?;
        let instance =
            hybrid_game::effect::EffectInstance::new(kind, effect.duration, effect.amplifier);
        self.with_env(|level, ents, env, cx| {
            hybrid_game::effect::add_to_entity(level, ents, env, cx, target, instance);
        });
        self.finish_removals();
        self.spawn_drops();
        Ok(())
    }
}

pub(crate) fn inside(p: BlockPos, min: BlockPos, max: BlockPos) -> bool {
    p.x >= min.x && p.y >= min.y && p.z >= min.z && p.x <= max.x && p.y <= max.y && p.z <= max.z
}

/// Pending ticks inside `min..=max` in drain order, delays relative to the game time.
/// The block entities of the loaded positions inside `min..=max` as `x,y,z <canonical nbt>`
/// ([`crate::world::ScenarioWorld::block_entities`]).
pub(crate) fn observe_block_entities(
    level: &Level,
    is_loaded: impl Fn(BlockPos) -> bool,
    min: BlockPos,
    max: BlockPos,
    out: &mut Vec<String>,
) {
    for y in min.y..=max.y {
        for z in min.z..=max.z {
            for x in min.x..=max.x {
                let pos = BlockPos::new(x, y, z);
                if !is_loaded(pos) || level.block(pos).block().info().block_entity == u16::MAX {
                    continue;
                }
                if let Some(nbt) = level.block_entity_nbt(pos) {
                    let mut s = format!("{x},{y},{z} ");
                    crate::trace::canonical_nbt(&mut s, &hybrid_nbt::Tag::Compound(nbt));
                    out.push(without_entity_uuids(without_output_time(s)));
                }
            }
        }
    }
}

/// A command block's last output starts with the wall clock time (`[HH:mm:ss] `): the trace
/// writes `[time] ` instead (`ScenarioRecorder.LAST_OUTPUT_TIME`, #352).
fn without_output_time(s: String) -> String {
    const START: &str = "\"text\":\"[";
    if !s.contains(START) {
        return s;
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(i) = rest.find(START) {
        let after = &rest.as_bytes()[i + START.len()..];
        let is_time = after.len() >= 10
            && after[..8].iter().enumerate().all(|(j, b)| {
                if j % 3 == 2 {
                    *b == b':'
                } else {
                    b.is_ascii_digit()
                }
            })
            && &after[8..10] == b"] "
            && after.get(10) == Some(&b'"');
        if is_time {
            out.push_str(&rest[..i]);
            out.push_str("\"text\":\"[time] ");
            rest = &rest[i + START.len() + 10..];
        } else {
            out.push_str(&rest[..i + START.len()]);
            rest = &rest[i + START.len()..];
        }
    }
    out.push_str(rest);
    out
}

/// A command block's last output names entities with their UUID (`show_entity` hover `uuid`
/// and `insertion`, e.g. after `/summon`), which is random in Vanilla too: the trace writes
/// `"<uuid>"` instead (`ScenarioRecorder.ENTITY_UUID`, #397).
fn without_entity_uuids(s: String) -> String {
    const UUID: &str = "\"uuid\":[I;";
    const INSERTION: &str = "\"insertion\":\"";
    if !s.contains(UUID) && !s.contains(INSERTION) {
        return s;
    }
    let is_ints = |t: &str| {
        let mut n = 0;
        for part in t.split(',') {
            let digits = part.strip_prefix('-').unwrap_or(part);
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return false;
            }
            n += 1;
        }
        n == 4
    };
    let is_uuid = |t: &[u8]| {
        t.len() == 36
            && t.iter().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    *b == b'-'
                } else {
                    b.is_ascii_digit() || (b'a'..=b'f').contains(b)
                }
            })
    };
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    loop {
        let next = [UUID, INSERTION]
            .into_iter()
            .filter_map(|k| rest.find(k).map(|i| (i, k)))
            .min();
        let Some((i, key)) = next else { break };
        let after = &rest[i + key.len()..];
        let end = if key == UUID {
            after
                .find(']')
                .filter(|&e| is_ints(&after[..e]))
                .map(|e| e + 1)
        } else {
            (after.as_bytes().get(36) == Some(&b'"') && is_uuid(&after.as_bytes()[..36]))
                .then_some(37)
        };
        out.push_str(&rest[..i]);
        if let Some(end) = end {
            out.push_str(&key[..key.len() - if key == UUID { 3 } else { 1 }]);
            out.push_str("\"<uuid>\"");
            rest = &after[end..];
        } else {
            out.push_str(key);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

pub(crate) fn observe_ticks(
    level: &Level,
    ticks: &LevelTicks,
    min: BlockPos,
    max: BlockPos,
    out: &mut Vec<TickObs>,
    name: impl Fn(u16) -> String,
) {
    let mut all = Vec::new();
    for cx in min.x >> 4..=max.x >> 4 {
        for cz in min.z >> 4..=max.z >> 4 {
            all.extend(
                ticks
                    .ticks_in(ChunkPos::new(cx, cz))
                    .filter(|t| inside(t.pos, min, max)),
            );
        }
    }
    all.sort_by_key(LevelTicks::drain_order);
    let now = level.game_time();
    out.extend(all.into_iter().map(|t| TickObs {
        pos: t.pos,
        kind: name(t.kind),
        delay: t.trigger - now,
        priority: i32::from(t.priority.0),
    }));
}

impl GameWorld {
    /// [`ScenarioWorld::set_forced`]; the tickets `expire` go before the chunk system runs
    /// (the recorder's decoration tickets, which its settle's first purge removes).
    pub(crate) fn force(
        &mut self,
        chunks: &[ChunkPos],
        forced: bool,
        expire: Vec<hybrid_world::chunks::TicketId>,
    ) -> Result<(), String> {
        for &pos in chunks {
            let Level {
                chunks: runtime,
                forced: set,
                ..
            } = &mut self.level;
            set.set(runtime, pos, forced);
        }
        for ticket in expire {
            self.level.chunks.remove_ticket(ticket);
        }
        // In a snapshot the recorder starts the chunks ticking once everything is loaded, by
        // x, then z (`ScenarioRecorder.settle`).
        let ordered = self.spec.snapshot.is_some();
        self.level.set_defer_ticking(ordered);
        let mut settled = false;
        for round in 0..SETTLE_LIMIT {
            // The chunk system and the entity manager only: no game tick. The recorder's
            // `drainEveryTask` runs `prepareTickingChunk` too: chunks that became ticking
            // post-process their generation before the next tick (#396). Its rounds run
            // `ServerChunkCache.tick`, which purges the `unknown` tickets each time, and it
            // needs at least two (the unloads or loads finish after the first), so the tickets
            // of the reads before are gone afterwards (#432).
            self.level.chunks.purge_stale_tickets();
            self.level.tick_chunk_runtime();
            self.level.load_pending_entities();
            self.level.post_process();
            if round > 0 && self.settled() {
                settled = true;
                break;
            }
        }
        if ordered {
            self.level.chunks.set_defer_ticking(false);
            self.level.start_ticking_in_order();
        }
        if settled {
            Ok(())
        } else {
            Err("the chunk system does not settle".to_owned())
        }
    }
}
