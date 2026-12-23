//! `hybrid.worlds` for plugins: the worlds (listing, creating, loading, unloading),
//! their time, weather and game rules (as `/time`, `/weather` and `/gamerule` change them),
//! spawn, border, explosions, ray traces and the physics queries of the movement checks.

use hybrid_data::names;
use std::path::Path;
use std::sync::Arc;

use hybrid_abi::worlds::{
    BiomeHit, BiomeSearch, BorderInfo, ClockInfo, DragonFightInfo, ExplosionSpec, FeatureBlock,
    FeatureSpec, MoveQuery, MoveResult, PoiHit, RayHit, RaySpec, StructureHit, WeatherInfo,
    WorldCreate, WorldInfo, collide_flag, distance_limits, environment, explode_flag, feature_flag,
    lightning_flag, move_flag, query_limits, raytrace_flag, weather, world_create_flag, world_flag,
    world_prop,
};
use hybrid_abi::{
    Aabb, BlockPos as AbiPos, Key, Location, Str, Uuid, Value, Vec3, WorldHandle, status,
};
use hybrid_data::registry::qualify;
use hybrid_game::survival::{Rule, RuleType};
use hybrid_plugin_host::WorldCreator;
use hybrid_plugin_host::api::{
    Caller, Error, Owned, Result, WorldsGlobal, WorldsRead, WorldsWrite, keys,
};

use super::owners::{handle_of, world_of};
use super::{
    LevelView, PluginWorld, ReadWorld, Services, block_spawn, physics, world_effects, world_extras,
};
use crate::PluginFrame;
use hybrid_server_state::WorldId;

/// The server's shared state while it runs; `NOT_FOUND` while it starts or stops, when no
/// world is loaded (Paper answers `null` there).
fn global(services: &Services) -> Result<Arc<dyn PluginFrame>> {
    services
        .frame
        .upgrade()
        .ok_or_else(|| Error::not_found("no world is loaded"))
}

/// The world of a current handle; [`status::NOT_FOUND`] for a stale or unknown one.
fn current(global: &dyn PluginFrame, world: WorldHandle) -> Result<WorldId> {
    world_of(global, world)
        .filter(|&id| global.parts().world.dimensions.name(id).is_some())
        .ok_or_else(|| Error::not_found("no such world (or it was unloaded since)"))
}

/// Whether a position is finite and inside the world's coordinate limits.
fn valid_pos(v: Vec3) -> bool {
    [v.x, v.y, v.z]
        .iter()
        .all(|c| c.is_finite() && c.abs() < 3.0e7)
}

/// The world a plugin's record describes, checked.
fn creator(spec: &WorldCreate) -> Result<(WorldCreator<'_>, bool)> {
    if (spec.size as usize) < std::mem::offset_of!(WorldCreate, dimension_type)
        || spec.environment > environment::THE_END
    {
        return Err(Error::invalid("invalid world record"));
    }
    // SAFETY: the plugin's strings are valid for the call; the dimension type only when the
    // record (since 1.7) has it.
    let (name, generator, dimension_type) = unsafe {
        (
            str_of(spec.name),
            str_of(spec.generator),
            if (spec.size as usize) < std::mem::offset_of!(WorldCreate, spawn) {
                Some("")
            } else {
                str_of(spec.dimension_type)
            },
        )
    };
    let (Some(name), Some(generator), Some(dimension_type)) = (name, generator, dimension_type)
    else {
        return Err(Error::invalid("a world name is not UTF-8"));
    };
    let creator = WorldCreator {
        name,
        environment: spec.environment,
        generator,
        seed: (spec.flags & world_create_flag::SEED != 0).then_some(spec.seed),
        structures: spec.flags & world_create_flag::NO_STRUCTURES == 0,
        dimension_type,
        // since 1.9
        spawn: (spec.size as usize >= size_of::<WorldCreate>()
            && spec.flags & world_create_flag::SPAWN != 0)
            .then_some(([spec.spawn.x, spec.spawn.y, spec.spawn.z], spec.spawn_yaw)),
        base: WorldCreator::base_of(spec.flags),
    };
    Ok((creator, spec.flags & world_create_flag::EXISTING == 0))
}

/// A string of a plugin's record.
///
/// # Safety
/// `s` points to `len` readable bytes or `len` is 0.
pub(super) unsafe fn str_of<'a>(s: Str) -> Option<&'a str> {
    // SAFETY: guaranteed by the caller.
    unsafe { s.to_str() }
}

/// The lowest Y and the height of a dimension type (`min_y`, `height`), Vanilla's without the
/// registry.
fn bounds(global: &dyn PluginFrame, kind: &str) -> (i32, u32) {
    let json: Option<serde_json::Value> = global
        .parts()
        .systems
        .packs
        .loaded()
        .and_then(|p| p.registry(names::registry::DIMENSION_TYPE))
        .and_then(|r| r.get(kind))
        .and_then(|e| serde_json::from_str(e.json.get()).ok());
    let field = |key: &str| json.as_ref()?.get(key)?.as_i64();
    let vanilla = match kind {
        names::dimension_type::THE_NETHER | names::dimension_type::THE_END => (0, 256),
        _ => (-64, 384),
    };
    (
        field("min_y")
            .and_then(|v| i32::try_from(v).ok())
            .unwrap_or(vanilla.0),
        field("height")
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(vanilla.1),
    )
}

fn feature_blocks(
    placed: Vec<(hybrid_base::BlockPos, hybrid_data::block::BlockState)>,
    out: &mut dyn FnMut(&FeatureBlock),
) {
    for (pos, state) in placed {
        out(&FeatureBlock {
            size: hybrid_abi::size_of::<FeatureBlock>(),
            pos: hybrid_abi::BlockPos {
                x: pos.x,
                y: pos.y,
                z: pos.z,
            },
            state: u32::from(state.0),
        });
    }
}

impl WorldsGlobal for Services {
    fn plan_feature(
        &self,
        _caller: &Caller<'_>,
        spec: &FeatureSpec,
        min: AbiPos,
        states: &[u32],
        out: &mut dyn FnMut(&FeatureBlock),
    ) -> Result<()> {
        if (spec.size as usize) < size_of::<FeatureSpec>()
            || spec.flags != feature_flag::SEEDED | feature_flag::CAPTURE
        {
            return Err(Error::invalid("expected a seeded feature capture"));
        }
        let name = crate::field_str(spec, spec.feature)?;
        let global = global(self)?;
        let trees = global
            .plugin()
            .trees
            .get()
            .ok_or_else(|| Error::not_found("no configured features"))?;
        let pos = |p: AbiPos| hybrid_base::BlockPos::new(p.x, p.y, p.z);
        let placed = trees
            .plan_feature(name, pos(spec.origin), spec.seed, pos(min), states)
            .ok_or_else(|| Error::not_found("unknown feature or invalid population area"))?;
        feature_blocks(placed, out);
        Ok(())
    }

    fn list(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&WorldHandle)) -> Result<()> {
        // No world while the server starts or stops: an empty list, as on Paper.
        let Some(global) = self.frame.upgrade() else {
            return Ok(());
        };
        for index in 0..global.parts().world.dimensions.len() {
            if let Some(handle) = u32::try_from(index)
                .ok()
                .and_then(|i| handle_of(&*global, i))
            {
                out(&handle);
            }
        }
        Ok(())
    }

    fn info(
        &self,
        _caller: &Caller<'_>,
        world: WorldHandle,
        out: &mut dyn FnMut(&WorldInfo),
    ) -> Result<()> {
        let global = global(self)?;
        let id = current(&*global, world)?;
        let dims = &global.parts().world.dimensions;
        let kind = dims
            .kind(id)
            .ok_or_else(|| Error::not_found("no such world"))?;
        let environment = match crate::dimensions::Environment::of_kind(kind) {
            Some(crate::dimensions::Environment::Normal) => environment::NORMAL,
            Some(crate::dimensions::Environment::Nether) => environment::NETHER,
            Some(crate::dimensions::Environment::TheEnd) => environment::THE_END,
            None => environment::CUSTOM,
        };
        let folder = dims.folder(id);
        let mut flags = 0;
        if dims.is_loaded(id) {
            flags |= world_flag::LOADED;
        }
        if folder.is_some() {
            flags |= world_flag::EXTRA;
        }
        if dims.is_flat(id) {
            flags |= world_flag::FLAT;
        }
        let (min_y, height) = bounds(&*global, kind);
        // A plugin's dimension (not `minecraft:`) lives in the default world's dimension folder,
        // also when it belongs to the default world: Paper's World.getWorldFolder (#763).
        let key_dir = dims
            .name(id)
            .and_then(|key| global.plugin_key_dir(Path::new(&self.level_name), key))
            .map(|dir| dir.to_string_lossy().into_owned());
        let dimension_dir = dims
            .dir(id)
            .map(|dir| {
                dir.strip_prefix(&self.dir)
                    .unwrap_or(dir)
                    .to_string_lossy()
                    .into_owned()
            })
            .unwrap_or_default();
        // An extra world in a dimension folder of the default world (Paper 26's place) is that
        // folder, as Paper's World.getWorldFolder (Multiverse deletes it).
        let key_dir = key_dir.or_else(|| {
            (folder.is_some()
                && Path::new(&dimension_dir)
                    .starts_with(Path::new(&self.level_name).join("dimensions")))
            .then(|| {
                hybrid_storage::dimension_dir(
                    Path::new(&self.level_name),
                    dims.name_or_overworld(id),
                )
                .to_string_lossy()
                .into_owned()
            })
        });
        out(&WorldInfo {
            size: hybrid_abi::size_of::<WorldInfo>(),
            world,
            environment,
            flags,
            seed: dims.seed(id).unwrap_or(0),
            dimension: Str::new(dims.name(id).unwrap_or_default()),
            folder: Str::new(key_dir.as_deref().or(folder).unwrap_or(&self.level_name)),
            min_y,
            height,
            dimension_type: Str::new(kind),
            dimension_dir: Str::new(&dimension_dir),
            uid: Uuid::from_u128(dims.uid(id)),
        });
        Ok(())
    }

    fn find(&self, _caller: &Caller<'_>, name: &str) -> Result<WorldHandle> {
        let global = global(self)?;
        let dims = &global.parts().world.dimensions;
        let qualified = qualify(name);
        let id = (0..dims.len())
            .filter_map(|i| u16::try_from(i).ok().map(WorldId))
            .find(|&id| {
                dims.name(id) == Some(&*qualified)
                    || dims.folder(id).is_some_and(|f| f == name)
                    || (dims.folder(id).is_none()
                        && name == self.level_name
                        && dims.name(id) == Some(names::dimension::OVERWORLD))
            })
            .ok_or_else(|| Error::not_found(format!("no world {name}")))?;
        handle_of(&*global, u32::from(id.0)).ok_or_else(|| Error::not_found("no such world"))
    }

    fn create(&self, _caller: &Caller<'_>, spec: &WorldCreate) -> Result<WorldHandle> {
        let (creator, create) = creator(spec)?;
        let index = global(self)?.open_world(&creator, create, &self.dir, &self.level_name)?;
        handle_of(&*global(self)?, index).ok_or_else(|| Error::not_found("no such world"))
    }

    fn unload(&self, _caller: &Caller<'_>, world: WorldHandle, save: bool) -> Result<()> {
        let global = global(self)?;
        let id = current(&*global, world)?;
        if global.parts().world.dimensions.folder(id).is_none() {
            return Err(Error::new(
                status::DENIED,
                "the default world's dimensions stay loaded",
            ));
        }
        if global
            .parts()
            .roster
            .players
            .snapshot()
            .iter()
            .any(|p| p.world == id)
        {
            return Err(Error::invalid("players are in the world"));
        }
        if self.live()?.unload_world(id, save) {
            Ok(())
        } else {
            Err(Error::wrong_phase())
        }
    }

    fn time(&self, _caller: &Caller<'_>, world: WorldHandle) -> Result<i64> {
        let global = global(self)?;
        let id = current(&*global, world)?;
        world_time(&*global, u32::from(id.0)).ok_or_else(|| Error::not_found("no such world"))
    }

    fn set_time(&self, _caller: &Caller<'_>, world: WorldHandle, time: i64) -> Result<()> {
        let global = global(self)?;
        let id = current(&*global, world)?;
        Ok(set_world_time(&*global, u32::from(id.0), time)?)
    }

    fn weather(&self, _caller: &Caller<'_>, world: WorldHandle) -> Result<WeatherInfo> {
        let global = global(self)?;
        let id = current(&*global, world)?;
        let data = global.parts().world.values(id).weather().clone();
        let kind = match (data.raining, data.thundering) {
            (true, true) => weather::THUNDER,
            (true, false) => weather::RAIN,
            _ => weather::CLEAR,
        };
        Ok(WeatherInfo {
            size: hybrid_abi::size_of::<WeatherInfo>(),
            weather: kind,
            rain_time: data.rain_time,
            thunder_time: data.thunder_time,
            clear_time: data.clear_weather_time,
            raining: u32::from(data.raining),
            thundering: u32::from(data.thundering),
        })
    }

    fn set_weather(
        &self,
        _caller: &Caller<'_>,
        world: WorldHandle,
        kind: u32,
        duration_ticks: i32,
    ) -> Result<()> {
        if kind > weather::THUNDER || duration_ticks < -1 {
            return Err(Error::invalid("unknown weather or negative duration"));
        }
        let global = global(self)?;
        let id = current(&*global, world)?;
        Ok(set_weather(&*global, id, kind, duration_ticks)?)
    }

    fn game_rule(&self, _caller: &Caller<'_>, world: WorldHandle, rule: &str) -> Result<String> {
        let global = global(self)?;
        let id = current(&*global, world)?;
        game_rule(&*global, id, rule)
            .ok_or_else(|| Error::not_found(format!("no game rule {rule}")))
    }

    fn set_game_rule(
        &self,
        _caller: &Caller<'_>,
        world: WorldHandle,
        rule: &str,
        value: &str,
    ) -> Result<()> {
        let global = global(self)?;
        let id = current(&*global, world)?;
        Ok(set_game_rule(&*global, &self.live()?, id, rule, value)?)
    }

    fn view_distance(&self, _caller: &Caller<'_>, world: WorldHandle) -> Result<i32> {
        let global = global(self)?;
        let id = current(&*global, world)?;
        distances(&*global, id).map(|(view, _)| i32::from(view))
    }

    fn set_view_distance(
        &self,
        _caller: &Caller<'_>,
        world: WorldHandle,
        distance: i32,
    ) -> Result<()> {
        let global = global(self)?;
        let id = current(&*global, world)?;
        let distance = distance_of(distance)?;
        distances(&*global, id)?;
        if !building(&*global, id)
            && !global.run_in_world(id, move |w| w.set_rule_view_distance(distance))
        {
            return Err(Error::wrong_phase());
        }
        global
            .parts()
            .world
            .dimensions
            .set_view_distance(id, distance);
        Ok(())
    }

    fn simulation_distance(&self, _caller: &Caller<'_>, world: WorldHandle) -> Result<i32> {
        let global = global(self)?;
        let id = current(&*global, world)?;
        distances(&*global, id).map(|(_, simulation)| i32::from(simulation))
    }

    fn set_simulation_distance(
        &self,
        _caller: &Caller<'_>,
        world: WorldHandle,
        distance: i32,
    ) -> Result<()> {
        let global = global(self)?;
        let id = current(&*global, world)?;
        let distance = distance_of(distance)?;
        distances(&*global, id)?;
        if !building(&*global, id)
            && !global.run_in_world(id, move |w| w.set_rule_simulation_distance(distance))
        {
            return Err(Error::wrong_phase());
        }
        global
            .parts()
            .world
            .dimensions
            .set_simulation_distance(id, distance);
        Ok(())
    }

    fn particles(
        &self,
        _caller: &Caller<'_>,
        world: WorldHandle,
        particles: &hybrid_abi::players::ParticleSpec,
        to: &hybrid_abi::worlds::Broadcast,
    ) -> Result<()> {
        let global = global(self)?;
        let id = current(&*global, world)?;
        super::world_broadcast::particles(&*global, id, particles, to)
    }

    fn play_sound(
        &self,
        _caller: &Caller<'_>,
        world: WorldHandle,
        sound: &hybrid_abi::players::SoundSpec,
        to: &hybrid_abi::worlds::Broadcast,
    ) -> Result<()> {
        let global = global(self)?;
        let id = current(&*global, world)?;
        super::world_broadcast::play_sound(&*global, id, sound, to)
    }
}

/// Whether the server still builds world `id` (`WORLD_INIT`): it takes the distances published
/// for it when the handlers are done.
fn building(global: &dyn PluginFrame, id: WorldId) -> bool {
    let dimensions = &global.parts().world.dimensions;
    dimensions.building_spawn(id).is_some() && !dimensions.is_loaded(id)
}

/// The view and simulation distance of a world that is loaded or built.
fn distances(global: &dyn PluginFrame, id: WorldId) -> Result<(u8, u8)> {
    global
        .parts()
        .world
        .dimensions
        .distances(id)
        .filter(|_| global.parts().world.dimensions.is_loaded(id) || building(global, id))
        .ok_or_else(|| Error::not_found("the world is not loaded"))
}

/// A view or simulation distance a plugin sets, checked against [`distance_limits`].
fn distance_of(distance: i32) -> Result<u8> {
    u8::try_from(distance)
        .ok()
        .filter(|_| (distance_limits::MIN..=distance_limits::MAX).contains(&distance))
        .ok_or_else(|| Error::invalid("the distance is not between 2 and 32"))
}

/// A box of a query, checked: finite, ordered and at most [`query_limits::MAX_EXTENT`] long on
/// every side.
fn area(b: Aabb) -> Result<[f64; 6]> {
    let a = [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z];
    let max = f64::from(query_limits::MAX_EXTENT);
    let valid = a.iter().all(|v| v.is_finite() && v.abs() < 3.0e7)
        && (0..3).all(|i| a[i] <= a[i + 3] && a[i + 3] - a[i] <= max);
    valid
        .then_some(a)
        .ok_or_else(|| Error::invalid("the box is not finite, ordered or small enough"))
}

fn aabb(b: [f64; 6]) -> Aabb {
    Aabb {
        min: Vec3 {
            x: b[0],
            y: b[1],
            z: b[2],
        },
        max: Vec3 {
            x: b[3],
            y: b[4],
            z: b[5],
        },
    }
}

/// Whether the border counts, from the query flags.
fn border_flag(flags: u32) -> Result<bool> {
    if flags & !collide_flag::BORDER != 0 {
        return Err(Error::invalid("unknown flags"));
    }
    Ok(flags & collide_flag::BORDER != 0)
}

fn border(w: &impl ReadWorld) -> Result<BorderInfo> {
    Ok(world_effects::border(w)?)
}

fn raytrace(w: &impl ReadWorld, ray: &RaySpec) -> Result<RayHit> {
    let (from, to) = (ray.from, ray.to);
    let distance =
        ((from.x - to.x).powi(2) + (from.y - to.y).powi(2) + (from.z - to.z).powi(2)).sqrt();
    let known = raytrace_flag::BLOCKS
        | raytrace_flag::FLUIDS
        | raytrace_flag::ENTITIES
        | raytrace_flag::OUTLINE
        | raytrace_flag::SOURCE_FLUIDS;
    // SEC: a ray crosses at most 1024 blocks.
    if (ray.size as usize) < size_of::<RaySpec>()
        || !valid_pos(from)
        || !valid_pos(to)
        || distance > 1024.0
        || ray.flags & !known != 0
    {
        return Err(Error::invalid("invalid ray"));
    }
    let ignore = (!ray.ignore.is_nil()).then(|| ray.ignore.to_u128());
    Ok(world_effects::raytrace(
        w,
        [from.x, from.y, from.z],
        [to.x, to.y, to.z],
        ray.flags,
        ignore,
    )?)
}

fn collision_boxes(
    w: &impl ReadWorld,
    query: Aabb,
    flags: u32,
    out: &mut dyn FnMut(&Aabb),
) -> Result<()> {
    let (query, border) = (area(query)?, border_flag(flags)?);
    let mut boxes = Vec::new();
    physics::collision_boxes(w, query, border, &mut boxes)?;
    for b in boxes {
        out(&aabb(b));
    }
    Ok(())
}

fn box_check(w: &impl ReadWorld, query: Aabb, flags: u32) -> Result<u32> {
    Ok(physics::box_check(w, area(query)?, border_flag(flags)?)?)
}

fn collide_move(w: &impl ReadWorld, q: &MoveQuery) -> Result<MoveResult> {
    let max = f64::from(query_limits::MAX_EXTENT);
    let movement = [q.movement.x, q.movement.y, q.movement.z];
    if (q.size as usize) < size_of::<MoveQuery>()
        || q.flags & !move_flag::ON_GROUND != 0
        || !movement.iter().all(|v| v.is_finite() && v.abs() <= max)
        || !(q.step_height.is_finite() && (0.0..=10.0).contains(&q.step_height))
    {
        return Err(Error::invalid("invalid move query"));
    }
    let bounds = area(q.bounds)?;
    let on_ground = q.flags & move_flag::ON_GROUND != 0;
    let (moved, flags) = physics::collide_move(w, bounds, movement, q.step_height, on_ground)?;
    Ok(MoveResult {
        size: hybrid_abi::size_of::<MoveResult>(),
        flags,
        movement: Vec3 {
            x: moved[0],
            y: moved[1],
            z: moved[2],
        },
    })
}

fn spawn(
    w: &(impl ReadWorld + Owned),
    server: Option<&hybrid_server_state::level::SpawnReader>,
    own: Option<&hybrid_game::level::OwnSpawn>,
) -> Result<Location> {
    let spawn = match (w.level(), own) {
        (Ok(level), _) => block_spawn::spawn(level, server),
        // A view without the level (an entity's event) reads the spawn the level shares.
        (Err(_), Some(own)) => own.get().or_else(|| server?.read()),
        (Err(e), None) => return Err(e.into()),
    }
    .ok_or_else(Error::wrong_owner)?;
    let [x, y, z] = spawn.pos;
    Ok(Location {
        world: w.handle(),
        pos: Vec3 { x, y, z },
        yaw: spawn.yaw,
        pitch: spawn.pitch,
    })
}

impl WorldsRead for PluginWorld<'_> {
    fn spawn(&self, _world: WorldHandle) -> Result<Location> {
        spawn(self, Some(self.1.parts().world.level.spawn_reader()), None)
    }

    fn border(&self, _world: WorldHandle) -> Result<BorderInfo> {
        border(self)
    }

    fn raytrace(&self, _world: WorldHandle, ray: &RaySpec) -> Result<RayHit> {
        raytrace(self, ray)
    }

    fn collision_boxes(
        &self,
        _world: WorldHandle,
        area: Aabb,
        flags: u32,
        out: &mut dyn FnMut(&Aabb),
    ) -> Result<()> {
        collision_boxes(self, area, flags, out)
    }

    fn box_check(&self, _world: WorldHandle, area: Aabb, flags: u32) -> Result<u32> {
        box_check(self, area, flags)
    }

    fn collide_move(&self, _world: WorldHandle, query: &MoveQuery) -> Result<MoveResult> {
        collide_move(self, query)
    }

    fn game_time(&self, _world: WorldHandle) -> Result<i64> {
        Ok(self.level()?.game_time())
    }

    fn sky_darken(&self, _world: WorldHandle) -> Result<i32> {
        Ok(self.level()?.spawner_env.env.sky_darken)
    }

    fn spawn_limit(&self, _world: WorldHandle, category: u32) -> Result<i32> {
        world_extras::spawn_limit(self, category)
    }

    fn ticks_per_spawn(&self, _world: WorldHandle, category: u32) -> Result<i32> {
        world_extras::ticks_per_spawn(self, category)
    }

    fn spawn_flags(&self, _world: WorldHandle) -> Result<u32> {
        Ok(self.0.mobs().spawn_flags())
    }

    fn bonus_chest(&self, _world: WorldHandle) -> Result<bool> {
        Ok(self.0.mobs().bonus_chest())
    }

    fn dragon_fight(&self, _world: WorldHandle) -> Result<DragonFightInfo> {
        world_extras::dragon_fight(self)
    }

    fn locate_biome(&self, _world: WorldHandle, search: &BiomeSearch) -> Result<BiomeHit> {
        world_extras::locate_biome(self, search)
    }

    fn prop(&self, _world: WorldHandle, prop: u32) -> Result<Value> {
        if prop == world_prop::HARDCORE {
            return Ok(super::world_queries::hardcore(self));
        }
        if prop == world_prop::DIFFICULTY {
            return Ok(super::entity_gaps::int(i64::from(
                self.0.level().values.difficulty().id(),
            )));
        }
        if let Some(flag) = super::world_props::weather_flag(&self.0.level().values.weather(), prop)
        {
            return Ok(flag);
        }
        if prop == world_prop::MAX_TNT_PER_TICK {
            return Ok(super::world_props::tnt_limit(
                self.0.mobs().max_tnt_per_tick(),
            ));
        }
        super::world_props::get(self, prop)
    }

    fn plugin_data(&self, _world: WorldHandle, scope: u32, x: i32, z: i32) -> Result<Vec<u8>> {
        super::world_props::plugin_data(self.0.level(), Some(self.1), scope, x, z)
    }

    fn poi(
        &self,
        _world: WorldHandle,
        center: AbiPos,
        radius: i32,
        occupancy: u32,
        out: &mut dyn FnMut(&PoiHit),
    ) -> Result<()> {
        super::world_queries::poi(self.0.level(), center, radius, occupancy, out)
    }

    fn clock(&self, _world: WorldHandle, clock: Key) -> Result<ClockInfo> {
        super::world_queries::clock(&self.0.level().values, clock)
    }
}

impl WorldsRead for LevelView<'_> {
    fn spawn(&self, _world: WorldHandle) -> Result<Location> {
        spawn(self, self.spawn, self.own_spawn)
    }

    fn border(&self, _world: WorldHandle) -> Result<BorderInfo> {
        border(self)
    }

    fn raytrace(&self, _world: WorldHandle, ray: &RaySpec) -> Result<RayHit> {
        raytrace(self, ray)
    }

    fn collision_boxes(
        &self,
        _world: WorldHandle,
        area: Aabb,
        flags: u32,
        out: &mut dyn FnMut(&Aabb),
    ) -> Result<()> {
        collision_boxes(self, area, flags, out)
    }

    fn box_check(&self, _world: WorldHandle, area: Aabb, flags: u32) -> Result<u32> {
        box_check(self, area, flags)
    }

    fn collide_move(&self, _world: WorldHandle, query: &MoveQuery) -> Result<MoveResult> {
        collide_move(self, query)
    }

    fn game_time(&self, _world: WorldHandle) -> Result<i64> {
        Ok(self.level()?.game_time())
    }

    fn sky_darken(&self, _world: WorldHandle) -> Result<i32> {
        Ok(self.level()?.spawner_env.env.sky_darken)
    }

    // The spawning, the generation settings and the dragon fight are kept beside the level,
    // which a view while the world ticks does not reach.
    fn spawn_limit(&self, _world: WorldHandle, _category: u32) -> Result<i32> {
        Err(Error::wrong_owner())
    }

    fn ticks_per_spawn(&self, _world: WorldHandle, _category: u32) -> Result<i32> {
        Err(Error::wrong_owner())
    }

    fn spawn_flags(&self, _world: WorldHandle) -> Result<u32> {
        Err(Error::wrong_owner())
    }

    fn bonus_chest(&self, _world: WorldHandle) -> Result<bool> {
        Err(Error::wrong_owner())
    }

    fn dragon_fight(&self, _world: WorldHandle) -> Result<DragonFightInfo> {
        Err(Error::wrong_owner())
    }

    /// The registry tags are kept beside the level, which a view while the world ticks does
    /// not reach.
    fn locate_biome(&self, _world: WorldHandle, _search: &BiomeSearch) -> Result<BiomeHit> {
        Err(Error::wrong_owner())
    }

    fn prop(&self, _world: WorldHandle, prop: u32) -> Result<Value> {
        super::world_props::get(self, prop)
    }

    fn poi(
        &self,
        _world: WorldHandle,
        center: AbiPos,
        radius: i32,
        occupancy: u32,
        out: &mut dyn FnMut(&PoiHit),
    ) -> Result<()> {
        super::world_queries::poi(self.level()?, center, radius, occupancy, out)
    }

    /// The clocks are the server's, which a view while the world ticks does not reach.
    fn clock(&self, _world: WorldHandle, _clock: Key) -> Result<ClockInfo> {
        Err(Error::wrong_owner())
    }

    /// The world's data is kept beside the level, which a view while the world ticks does not
    /// reach; a chunk's is there.
    fn plugin_data(&self, _world: WorldHandle, scope: u32, x: i32, z: i32) -> Result<Vec<u8>> {
        super::world_props::plugin_data(self.level()?, None, scope, x, z)
    }
}

impl WorldsWrite for PluginWorld<'_> {
    fn set_prop(&mut self, _world: WorldHandle, prop: u32, value: &Value) -> Result<()> {
        super::world_props::set(self, prop, value)
    }

    fn lightning_target(
        &mut self,
        _world: WorldHandle,
        pos: AbiPos,
        rod_only: bool,
    ) -> Result<Value> {
        Ok(super::world_props::lightning_target(self, pos, rod_only))
    }

    fn set_plugin_data(
        &mut self,
        _world: WorldHandle,
        scope: u32,
        x: i32,
        z: i32,
        nbt: &[u8],
    ) -> Result<()> {
        super::world_props::set_plugin_data(self, scope, x, z, nbt)
    }

    fn respawn_position(
        &mut self,
        world: WorldHandle,
        at: &Location,
        forced: bool,
    ) -> Result<Location> {
        super::world_props::respawn_position(self.0.level_mut(), world, at, forced)
    }

    fn set_spawn(&mut self, _world: WorldHandle, to: &Location) -> Result<()> {
        // Any block position, as Paper's `setSpawnLocation` takes it (`BlockPos` of ints).
        let block = [to.pos.x, to.pos.y, to.pos.z].iter().all(|c| {
            c.is_finite() && c.floor() >= f64::from(i32::MIN) && c.floor() <= f64::from(i32::MAX)
        });
        if !block || !to.yaw.is_finite() || !to.pitch.is_finite() {
            return Err(Error::invalid(
                "the spawn is not finite or outside the world",
            ));
        }
        block_spawn::set_spawn(self, [to.pos.x, to.pos.y, to.pos.z], to.yaw, to.pitch);
        Ok(())
    }

    fn set_border(&mut self, _world: WorldHandle, b: &BorderInfo) -> Result<()> {
        let finite = [
            b.center_x,
            b.center_z,
            b.diameter,
            b.target,
            b.damage_per_block,
            b.safe_zone,
        ]
        .iter()
        .all(|v| v.is_finite());
        if (b.size as usize) < size_of::<BorderInfo>() || !finite || b.lerp_ticks < 0 {
            return Err(Error::invalid("invalid border record"));
        }
        Ok(world_effects::set_border(self, b)?)
    }

    fn explode(&mut self, _world: WorldHandle, spec: &ExplosionSpec) -> Result<()> {
        let known = explode_flag::BREAK_BLOCKS | explode_flag::FIRE;
        if (spec.size as usize) < size_of::<ExplosionSpec>()
            || !valid_pos(spec.center)
            || !(0.0..=128.0).contains(&spec.radius)
            || spec.flags & !known != 0
        {
            return Err(Error::invalid("invalid explosion"));
        }
        let source = (!spec.source.is_nil()).then(|| spec.source.to_u128());
        let c = spec.center;
        Ok(world_effects::explode(
            self,
            [c.x, c.y, c.z],
            spec.radius,
            spec.flags,
            source,
        )?)
    }

    fn strike_lightning(&mut self, _world: WorldHandle, pos: Vec3, flags: u32) -> Result<Uuid> {
        strike_lightning(self.0.level_mut(), pos, flags, None)
    }

    fn place_feature(
        &mut self,
        _world: WorldHandle,
        spec: &FeatureSpec,
        out: &mut dyn FnMut(&FeatureBlock),
    ) -> Result<()> {
        let known = feature_flag::SEEDED | feature_flag::CAPTURE;
        let o = spec.origin;
        let level = self.0.level_mut();
        if (spec.size as usize) < size_of::<FeatureSpec>()
            || spec.flags & !known != 0
            || o.x.unsigned_abs() >= 30_000_000
            || o.z.unsigned_abs() >= 30_000_000
            || o.y < level.min_y()
            || o.y > level.max_y()
        {
            return Err(Error::invalid("invalid feature placement"));
        }
        // SAFETY: the record comes from the plugin's call, its string valid for it.
        let name = unsafe { str_of(spec.feature) }
            .ok_or_else(|| Error::invalid("the feature key is not UTF-8"))?;
        let seed = (spec.flags & feature_flag::SEEDED != 0).then_some(spec.seed);
        let capture = spec.flags & feature_flag::CAPTURE != 0;
        let origin = hybrid_base::BlockPos::new(o.x, o.y, o.z);
        let placed = hybrid_game::block::place_feature(level, name, origin, seed, capture)
            .ok_or_else(|| Error::not_found("no such tree-like feature"))?;
        feature_blocks(placed, out);
        Ok(())
    }

    fn set_spawn_limit(&mut self, _world: WorldHandle, category: u32, limit: i32) -> Result<()> {
        world_extras::set_spawn_limit(self, category, limit)
    }

    fn set_ticks_per_spawn(
        &mut self,
        _world: WorldHandle,
        category: u32,
        ticks: i32,
    ) -> Result<()> {
        world_extras::set_ticks_per_spawn(self, category, ticks)
    }

    fn set_spawn_flags(&mut self, _world: WorldHandle, flags: u32) -> Result<()> {
        world_extras::set_spawn_flags(self, flags)
    }

    fn game_event(
        &mut self,
        _world: WorldHandle,
        event: Key,
        pos: Vec3,
        source: Uuid,
    ) -> Result<()> {
        world_extras::game_event(self, keys::require(event)?, pos, source)
    }

    fn locate_structure(
        &mut self,
        _world: WorldHandle,
        from: AbiPos,
        structure: &str,
        radius: i32,
        skip_known: bool,
    ) -> Result<StructureHit> {
        world_extras::locate_structure(self, from, structure, radius, skip_known)
    }

    fn dragon_fight_act(&mut self, _world: WorldHandle, action: u32, arg: i64) -> Result<bool> {
        world_extras::dragon_fight_act(self, action, arg)
    }

    fn set_clock(&mut self, _world: WorldHandle, clock: Key, info: &ClockInfo) -> Result<()> {
        super::world_queries::set_clock(self.1, self.0.id(), clock, info)
    }

    fn structure_at(&mut self, _world: WorldHandle, pos: AbiPos, structure: &str) -> Result<bool> {
        super::world_queries::structure_at(self.0.level(), pos, structure)
    }
}

impl WorldsWrite for LevelView<'_> {
    fn respawn_position(
        &mut self,
        world: WorldHandle,
        at: &Location,
        forced: bool,
    ) -> Result<Location> {
        // Validation can load chunks, but is not a block write by the plugin.
        if let Some(level) = self.play_mut().and_then(|play| play.level_mut()) {
            return super::world_props::respawn_position(level, world, at, forced);
        }
        let level = self.level().map_err(Error::code)?;
        super::world_props::respawn_position_loaded(level, world, at, forced)
    }

    /// The rod search reads the level; the search around (without `rod_only`) may draw from
    /// the level's random, which needs the world.
    fn lightning_target(
        &mut self,
        _world: WorldHandle,
        pos: AbiPos,
        rod_only: bool,
    ) -> Result<Value> {
        if !rod_only {
            return Err(Error::wrong_owner());
        }
        let level = self.level().map_err(Error::code)?;
        Ok(super::world_props::lightning_rod(level, pos))
    }

    fn structure_at(&mut self, _world: WorldHandle, pos: AbiPos, structure: &str) -> Result<bool> {
        super::world_queries::structure_at(self.level().map_err(Error::code)?, pos, structure)
    }

    fn locate_structure(
        &mut self,
        _world: WorldHandle,
        from: AbiPos,
        structure: &str,
        radius: i32,
        skip_known: bool,
    ) -> Result<StructureHit> {
        let tags = self.tags.ok_or_else(Error::wrong_owner)?.current();
        let level = self.level().map_err(Error::code)?;
        world_extras::locate_structure_in(level, &tags, from, structure, radius, skip_known)
    }

    fn set_prop(&mut self, _world: WorldHandle, prop: u32, value: &Value) -> Result<()> {
        match self.values() {
            Some(values) if matches!(prop, world_prop::RAINING | world_prop::THUNDERING) => {
                super::world_props::set_weather_flag(&mut values.weather(), prop, value)
            }
            _ => Err(Error::wrong_owner()),
        }
    }

    /// A loaded chunk's data wherever the hook site lends its level ([`super::ChunkDataWrite`]);
    /// the world's is kept beside the level, which a view while the world ticks does not reach.
    fn set_plugin_data(
        &mut self,
        _world: WorldHandle,
        scope: u32,
        x: i32,
        z: i32,
        nbt: &[u8],
    ) -> Result<()> {
        super::world_props::set_plugin_data(self, scope, x, z, nbt)
    }
}

// --- Time, weather and game rules of a world -----------------------------------------------

/// The default clock of a world (`getDefaultClock`).
fn world_clock(global: &dyn PluginFrame, world: u32) -> Option<usize> {
    global
        .parts()
        .world
        .dimensions
        .default_clock(WorldId(u16::try_from(world).ok()?))
}

/// The total ticks of a world's default clock; 0 for a world whose dimension type has none
/// (`Level.getDefaultClockTime`: the Nether, the End).
pub(super) fn world_time(global: &dyn PluginFrame, world: u32) -> Option<i64> {
    let parts = global.parts();
    let id = WorldId(u16::try_from(world).ok()?);
    parts.world.dimensions.name(id)?;
    let Some(clock) = world_clock(global, world) else {
        return Some(0);
    };
    Some(parts.world.values(id).clocks().total_ticks(clock))
}

/// `/time set` on a world's default clock.
pub(super) fn set_world_time(
    global: &dyn PluginFrame,
    world: u32,
    time: i64,
) -> std::result::Result<(), i32> {
    let clock = world_clock(global, world).ok_or(status::NOT_FOUND)?;
    let world = WorldId(u16::try_from(world).map_err(|_| status::NOT_FOUND)?);
    let parts = global.parts();
    parts
        .world
        .values(world)
        .clocks()
        .set_total_ticks(clock, time);
    hybrid_command_exec::clock_changed(&parts, world, clock);
    Ok(())
}

/// `/weather`.
pub(super) fn set_weather(
    global: &dyn PluginFrame,
    world: WorldId,
    kind: u32,
    duration: i32,
) -> std::result::Result<(), i32> {
    use hybrid_command_exec::Weather;
    let kind = match kind {
        weather::CLEAR => Weather::Clear,
        weather::RAIN => Weather::Rain,
        weather::THUNDER => Weather::Thunder,
        _ => return Err(status::INVALID_ARGUMENT),
    };
    hybrid_command_exec::set_weather(
        &global.parts(),
        world,
        kind,
        (duration >= 0).then_some(duration),
    );
    Ok(())
}

/// A game rule by its name, with or without the `minecraft:` namespace.
fn rule(name: &str) -> Option<Rule> {
    Rule::by_name(name.strip_prefix("minecraft:").unwrap_or(name))
}

/// `/gamerule <rule>`.
pub(super) fn game_rule(global: &dyn PluginFrame, world: WorldId, name: &str) -> Option<String> {
    let rule = rule(name)?;
    Some(rule.serialize(global.parts().world.values(world).rules.get(rule)))
}

/// `/gamerule <rule> <value>`.
pub(super) fn set_game_rule(
    global: &dyn PluginFrame,
    frame: &std::sync::Arc<dyn crate::PluginFrame>,
    world: WorldId,
    name: &str,
    value: &str,
) -> std::result::Result<(), i32> {
    let rule = rule(name).ok_or(status::NOT_FOUND)?;
    let value = match rule.info().kind {
        RuleType::Bool => match value {
            "true" => 1,
            "false" => 0,
            _ => return Err(status::INVALID_ARGUMENT),
        },
        RuleType::Int { min, max } => value
            .parse::<i32>()
            .ok()
            .filter(|v| (min..=max).contains(v))
            .ok_or(status::INVALID_ARGUMENT)?,
    };
    global.parts().world.values(world).rules.set(rule, value);
    hybrid_command_exec::on_game_rule_changed(&global.parts(), &**frame, world, rule, value);
    Ok(())
}

/// `World.strikeLightning` (`strikeLightningEffect` with [`lightning_flag::VISUAL_ONLY`]): the
/// bolt's UUID, `uuid` when a queued strike gave it out already. A strike a plugin cancels
/// adds no bolt but answers one, as Paper returns the bolt it did not add.
pub(super) fn strike_lightning(
    level: &mut hybrid_game::level::Level,
    pos: Vec3,
    flags: u32,
    uuid: Option<u128>,
) -> Result<Uuid> {
    if !valid_pos(pos) || flags & !lightning_flag::VISUAL_ONLY != 0 {
        return Err(Error::invalid("invalid lightning strike"));
    }
    let at = hybrid_base::Vec3::new(pos.x, pos.y, pos.z);
    let visual = flags & lightning_flag::VISUAL_ONLY != 0;
    if !hybrid_game::lightning::may_strike_as(
        level,
        at,
        visual,
        hybrid_abi::events::lightning_cause::CUSTOM,
        uuid.unwrap_or(0),
    ) {
        let uuid = uuid.unwrap_or_else(|| hybrid_game::seeds::new_uuid(&level.seeds));
        return Ok(Uuid::from_u128(uuid));
    }
    let bolt = match uuid {
        Some(uuid) => hybrid_game::lightning::spawn_as(level, at, visual, uuid),
        None => hybrid_game::lightning::spawn(level, at, visual),
    };
    level
        .entities
        .store
        .get(bolt)
        .map(|e| Uuid::from_u128(e.uuid()))
        .ok_or_else(|| Error::new(status::ERROR, "the bolt was not spawned"))
}
