//! What the plugin bridge reaches of the server ([`PluginFrame`] of the [`Frame`]) and of a
//! world on its owner ([`PluginPorts`] of the [`ServerWorld`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use hybrid_abi::{Status, status};
use hybrid_game::boss_bar::BossBar;
use hybrid_game::level::{Level, VoidDamage};
use hybrid_game::mob::{DragonFight, PluginAct};
use hybrid_plugin_bridge::{
    GlobalTask, MobPorts, PluginFrame, PluginParts, PluginPorts, PluginTask, PluginTickets,
};
use hybrid_plugin_host::api::{Error, Result as ApiResult};
use hybrid_protocol::packets::play::clientbound::{GameEvent, SetTime};
use hybrid_protocol::text::Component;
use hybrid_storage::saved_data::SavedDataStore;
use hybrid_world::entity::EntityId;

use super::Frame;
use crate::mobs::WorldMobs;
use crate::server::Server;
use crate::survival::WorldSurvival;
use crate::world::{ServerWorld, WorldId};

impl Frame {
    /// Runs `task` on the server thread with the next tick; false when the server does not
    /// run.
    fn on_server(&self, task: impl FnOnce(&mut Server) + Send + 'static) -> bool {
        let Some(handle) = self.handle.get() else {
            return false;
        };
        handle.run_global(task);
        true
    }
}

impl PluginFrame for Frame {
    fn plugin(&self) -> &PluginParts {
        &self.global.plugin
    }

    fn plugin_arc(&self) -> Arc<dyn PluginFrame> {
        self.shared()
    }

    fn queue_plugin_task(&self, world: WorldId, task: PluginTask) -> bool {
        self.run_in_world(world, move |w: &mut ServerWorld| task(w))
    }

    fn queue_global(&self, task: GlobalTask) -> bool {
        self.on_server(move |server| task(&**server.frame()))
    }

    fn connections(&self) -> Option<&hybrid_net::Connections> {
        self.global.edge.connections.get()
    }

    fn bedrock(&self) -> Option<&hybrid_bedrock::Forms> {
        self.global.edge.bedrock.get()
    }

    fn console(&self, line: String) -> bool {
        let Some(handle) = self.handle.get() else {
            return false;
        };
        handle.console(line);
        true
    }

    fn motd(&self) -> Arc<String> {
        self.global.edge.motd.json()
    }

    fn set_motd(&self, motd: Component) {
        self.global.edge.motd.set(motd);
    }

    fn plugin_chat(
        &self,
        world: &mut dyn hybrid_plugin_host::api::World,
        name: &str,
        uuid: u128,
        text: &str,
    ) {
        crate::chat::plugin_chat(&self.global, world, name, uuid, text);
    }

    fn unload_world(&self, world: WorldId, save: bool) -> bool {
        let generation = self.global.world.dimensions.generation(world);
        self.on_server(move |server| {
            if server.global().world.dimensions.generation(world) != generation {
                return;
            }
            if let Err(e) = server.unload_world(world, save) {
                log::warn!("Cannot unload a world: {e}");
            }
        })
    }

    fn open_world(
        &self,
        creator: &hybrid_plugin_host::WorldCreator<'_>,
        create: bool,
        dir: &Path,
        level_name: &str,
    ) -> Result<u32, Status> {
        let spec = crate::worlds::WorldSpec::from_creator(creator)?;
        let global = &self.global;
        let key = crate::worlds::dimension_key(&spec.name).map_err(|_| status::INVALID_ARGUMENT)?;
        if let Some(world) = global.world.dimensions.world(&key) {
            return Ok(u32::from(world.0));
        }
        crate::worlds::adopt_old_plugin_world(dir, &dir.join(level_name), &key).map_err(|e| {
            log::warn!("Cannot load the world {}: {e}", spec.name);
            status::INVALID_ARGUMENT
        })?;
        let refused = |e| {
            log::warn!("Cannot load the world {}: {e}", spec.name);
            status::INVALID_ARGUMENT
        };
        let mut folder =
            crate::worlds::world_folder(dir, level_name, &spec.name, &key).map_err(refused)?;
        let saved =
            crate::worlds::saved_world(&folder.path, &key, spec.environment).map_err(refused)?;
        let kind = match &saved {
            Some(saved) => saved.kind.clone(),
            None if !create => return Err(status::NOT_FOUND),
            None => spec
                .kind(global.systems.packs.loaded().map(|p| &**p))
                .map_err(|e| {
                    log::warn!("Cannot create world {}: {e}", spec.name);
                    status::INVALID_ARGUMENT
                })?
                .to_owned(),
        };
        let seed = saved.as_ref().map_or(0, |s| s.world_gen.seed);
        let world = global
            .world
            .dimensions
            .register(
                &key,
                &kind,
                Some(spec.name.as_str()),
                global.systems.packs.loaded().map(|p| &**p),
                seed,
            )
            .map_err(|e| {
                log::warn!("Cannot load world {}: {e}", spec.name);
                status::INVALID_ARGUMENT
            })?;
        let handle = self.handle.get().ok_or(status::WRONG_PHASE)?;
        if saved.is_none() {
            folder.begin(global.world.level.writer()).map_err(refused)?;
        }
        // Plugins ask for it before the world is built.
        let files = saved.as_ref().map_or(key.as_str(), |s| s.files.as_str());
        let uid = crate::worlds::world_uid::of_extra_world(
            &dir.join(level_name),
            &key,
            &folder,
            &folder.dimension_dir(files),
            saved.is_none(),
        )
        .map_err(refused)?;
        global.world.dimensions.set_uid(world, uid);
        handle.run_global(move |server| {
            if let Err(e) = server.open_world_in_background(&spec, create) {
                log::error!("Cannot load the world {}: {e}", spec.name);
            }
        });
        Ok(u32::from(world.0))
    }

    fn plugin_key_dir(&self, level_dir: &Path, key: &str) -> Option<PathBuf> {
        crate::worlds::plugin_key_dir(level_dir, key)
    }

    fn with_idle_world(&self, world: WorldId, f: &mut dyn FnMut(&mut dyn PluginPorts)) -> bool {
        let time = self.global.world.level.game_time();
        crate::world::idle::with_idle_world(world.index(), |w| {
            // All worlds read the overworld's time (`DerivedLevelData`), as in `in_world`.
            w.level_mut().set_game_time(time);
            f(w);
        })
        .is_some()
    }

    fn with_left_level(&self, world: WorldId, f: &mut dyn FnMut(&mut Level)) -> bool {
        let time = self.global.world.level.game_time();
        crate::world::idle::left_level(world.index(), |level| {
            level.set_game_time(time);
            f(level);
        })
        .is_some()
    }

    fn hold_idle_worlds(&self, generators: bool, f: &mut dyn FnMut()) {
        let time = self.global.world.level.game_time();
        let held = crate::world::idle::with_idle_worlds(|mut worlds| {
            for w in &mut worlds {
                w.level_mut().set_game_time(time);
            }
            crate::plugins::hold_worlds(&self.global, &mut worlds, generators, f);
        });
        if held.is_none() {
            f();
        }
    }

    fn open_idle_worlds(&self, f: &mut dyn FnMut()) {
        let time = self.global.world.level.game_time();
        let opened = crate::world::idle::with_idle_worlds(|mut worlds| {
            for w in &mut worlds {
                w.level_mut().set_game_time(time);
            }
            crate::plugins::open_worlds(&self.global, &mut worlds, f);
        });
        if opened.is_none() {
            f();
        }
    }

    fn player_die(&self, level: &mut Level, dimension: &str, id: EntityId) -> bool {
        WorldSurvival::die(level, &self.global, &self.shared(), dimension, id)
    }

    fn time_for(&self, uuid: u128, world: WorldId) -> SetTime {
        crate::survival::time_for(&self.global, uuid, world)
    }

    fn own_weather(&self, downfall: bool) -> Vec<GameEvent> {
        crate::survival::own_weather_packets(downfall)
    }

    fn reload_advancements(&self) {
        crate::progress::reload_advancements(&self.global, &self.shared());
    }

    fn recipes_changed(&self) {
        crate::plugin_recipes::changed(&self.global, &self.shared());
    }

    fn schedule_restart(&self, seconds: u64, reason: String) -> bool {
        self.on_server(move |server| {
            crate::operator::restart::schedule(server.global(), server.frame(), seconds, &reason);
        })
    }

    fn restart_scheduled(&self) -> bool {
        self.operator.restart.plan().is_some()
    }

    fn cancel_restart(&self) -> bool {
        self.on_server(|server| {
            crate::operator::restart::cancel(server.global(), server.frame());
        })
    }

    fn start_backup(&self) -> bool {
        self.on_server(|server| {
            server.start_backup(None);
        })
    }

    fn start_pregen(&self, world: WorldId, center: (i32, i32), radius: i32) -> ApiResult<()> {
        use crate::operator::pregen;
        if !(1..=pregen::MAX_RADIUS).contains(&radius) {
            return Err(Error::invalid("the radius is out of range"));
        }
        if self.operator.pregen.of(world).is_some() {
            return Err(Error::new(
                status::LIMIT,
                "the world is being pregenerated already",
            ));
        }
        let spec = pregen::Spec::new(
            world,
            pregen::Area {
                center,
                radius,
                shape: pregen::Shape::Square,
            },
        );
        let generation = self.global.world.dimensions.generation(world);
        if self.on_server(move |server| {
            if server.global().world.dimensions.generation(world) != generation {
                return;
            }
            let _ = pregen::start(server, spec, None);
        }) {
            Ok(())
        } else {
            Err(Error::new(status::WRONG_PHASE, "the server is not running"))
        }
    }

    fn cancel_pregen(&self, world: WorldId) -> bool {
        self.operator.pregen.cancel(Some(world)) > 0
    }

    fn set_pause_when_empty(&self, seconds: i32) -> bool {
        self.on_server(move |server| server.set_pause_when_empty(seconds))
    }
    fn trim(&self) -> &dyn hybrid_plugin_bridge::TrimPorts {
        self
    }
}

impl PluginPorts for ServerWorld {
    fn break_as_player(&mut self, player: u128, pos: hybrid_base::BlockPos) -> bool {
        let Some(id) = self.level().entities.player_by_uuid(player) else {
            return false;
        };
        if self.level().entities.player(id).is_none() {
            return false;
        }
        let frame = Arc::clone(ServerWorld::frame(self));
        let dimension = self.dimension().to_owned();
        let walk = self.players.walk(&frame.global, &dimension, self.level());
        walk.dig(self.level_mut(), id, Some(pos))
    }

    fn plugin_frame(&self) -> Arc<dyn PluginFrame> {
        Arc::clone(ServerWorld::frame(self)) as Arc<dyn PluginFrame>
    }

    fn plugin_tickets(&mut self) -> &mut PluginTickets {
        &mut self.plugin_tickets
    }

    fn place_fake(
        &mut self,
        player: &hybrid_plugin_host::FakePlayer,
        here: bool,
    ) -> Result<Option<hybrid_abi::WorldHandle>, hybrid_abi::Status> {
        ServerWorld::place_fake(self, player, here)
    }

    fn remove_fake(&mut self, player: u128) -> Result<(), hybrid_abi::Status> {
        ServerWorld::remove_fake(self, player)
    }

    fn saved_data(&self) -> &SavedDataStore {
        &self.data
    }

    fn hardcore(&self) -> bool {
        self.players.level.hardcore
    }

    fn set_hardcore(&mut self, on: bool) {
        self.players.level.hardcore = on;
    }

    fn view_distance(&self) -> i32 {
        self.players.view_distance()
    }

    fn set_rule_view_distance(&mut self, distance: u8) {
        ServerWorld::set_rule_view_distance(self, distance);
    }

    fn set_rule_simulation_distance(&mut self, distance: u8) {
        ServerWorld::set_rule_simulation_distance(self, distance);
    }

    fn seen_by(&self, entity: EntityId) -> &[EntityId] {
        ServerWorld::seen_by(self, entity)
    }

    fn viewers_now(&self, entity: EntityId) -> Vec<EntityId> {
        ServerWorld::viewers_now(self, entity)
    }

    fn stop_showing(&mut self, viewer: EntityId, entity: EntityId) {
        ServerWorld::stop_showing(self, viewer, entity);
    }

    fn join_weather(&self) -> Vec<GameEvent> {
        self.survival.join_weather()
    }

    fn set_void_damage(&mut self, damage: VoidDamage) {
        self.survival.void_damage = damage;
    }

    fn mobs(&self) -> &dyn MobPorts {
        &self.mobs
    }

    fn mobs_mut(&mut self) -> &mut dyn MobPorts {
        &mut self.mobs
    }

    fn boss_bar_mut(
        &mut self,
        id: EntityId,
        uuid: u128,
        seed: Option<(u128, i32)>,
    ) -> Option<(&mut BossBar, &mut Vec<hybrid_game::survival::Effect>)> {
        let bar = self.mobs.boss_bar_mut(id, uuid, seed)?;
        Some((bar, &mut self.survival.effects))
    }

    fn dragon_fight_act(&mut self, act: PluginAct) -> Option<bool> {
        WorldMobs::with_fight(self, |fight, level| fight.plugin_act(level, act))
    }

    fn after_explosion(&mut self) {
        let frame = Arc::clone(ServerWorld::frame(self));
        let dimension = ServerWorld::dimension(self).to_owned();
        let (level, survival, mobs) = self.level_systems();
        mobs.after_explosion(level, survival, &frame.global, &frame, &dimension);
    }

    fn request_respawn(&mut self, player: u128) -> bool {
        let entities = &ServerWorld::level(self).entities;
        let Some(id) = entities.player_by_uuid(player) else {
            return false;
        };
        let Some(data) = entities.player(id) else {
            return false;
        };
        if data.survival.is_dead_or_dying() {
            self.players.request_respawn(id, true);
        }
        true
    }

    fn refresh_player(&mut self, player: u128, respawn: bool) -> bool {
        let frame = Arc::clone(ServerWorld::frame(self));
        ServerWorld::refresh_player(self, &frame.global, &frame, player, respawn)
    }

    fn reload_player(&mut self, player: u128) -> std::io::Result<bool> {
        let frame = Arc::clone(ServerWorld::frame(self));
        ServerWorld::reload_player(self, &frame.global, player)
    }

    fn save_player_data(&mut self, player: u128) -> std::io::Result<bool> {
        let frame = Arc::clone(ServerWorld::frame(self));
        ServerWorld::save_player_data(self, &frame.global, player)
    }

    fn restore_saved(
        &mut self,
        player: u128,
        stack: hybrid_game::item::ItemStack,
        receipt: u128,
    ) -> std::io::Result<bool> {
        let frame = Arc::clone(ServerWorld::frame(self));
        ServerWorld::restore_saved(self, &frame.global, player, stack, receipt)
    }

    fn save_players(&mut self) {
        self.players.save_all(ServerWorld::level(self));
    }
}

impl MobPorts for WorldMobs {
    fn spawn_limit(&self, category: usize) -> Option<i32> {
        WorldMobs::spawn_limit(self, category)
    }

    fn set_spawn_limit(&mut self, category: usize, limit: Option<i32>) -> bool {
        WorldMobs::set_spawn_limit(self, category, limit)
    }

    fn ticks_per_spawn(&self, category: usize) -> Option<u32> {
        WorldMobs::ticks_per_spawn(self, category)
    }

    fn set_ticks_per_spawn(&mut self, category: usize, ticks: Option<u32>) -> bool {
        WorldMobs::set_ticks_per_spawn(self, category, ticks)
    }

    fn spawn_flags(&self) -> u32 {
        WorldMobs::spawn_flags(self)
    }

    fn set_spawn_flags(&mut self, flags: u32) {
        WorldMobs::set_spawn_flags(self, flags);
    }

    fn bonus_chest(&self) -> bool {
        self.plugin.bonus_chest
    }

    fn fight(&self) -> Option<&DragonFight> {
        WorldMobs::fight(self)
    }

    fn boss_bar(&self, id: EntityId, uuid: u128) -> Option<&BossBar> {
        WorldMobs::boss_bar(self, id, uuid)
    }

    fn max_tnt_per_tick(&self) -> Option<u32> {
        WorldMobs::max_tnt_per_tick(self)
    }

    fn set_max_tnt_per_tick(&mut self, limit: Option<u32>) {
        WorldMobs::set_max_tnt_per_tick(self, limit);
    }
}
