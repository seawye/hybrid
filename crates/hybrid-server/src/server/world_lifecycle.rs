//! Opening, announcing and unloading worlds while the server runs.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// Where a player stands at a saved spawn (the middle of its block), and its yaw.
fn middle_of_spawn(spawn: &hybrid_storage::level_dat::Spawn) -> (hybrid_base::Vec3, f32) {
    let [x, y, z] = spawn.pos.map(f64::from);
    (hybrid_base::Vec3::new(x + 0.5, y, z + 0.5), spawn.yaw)
}

impl Server {
    /// Opens the extra worlds of `[extra-worlds]` (at the start).
    pub(super) fn open_extra_worlds(&mut self) {
        for world in &self.config.extra_worlds.clone() {
            let opened = crate::worlds::WorldSpec::from_config(world)
                .and_then(|spec| self.open_world(&spec, true).map_err(|e| e.to_string()));
            if let Err(e) = opened {
                log::error!("Cannot load the extra world {:?}: {e}", world.name);
            }
        }
    }

    /// Loads the extra world of `spec` from its folder; with `create` a missing world is created
    /// from `spec` (an existing one keeps its seed and generator). Blocks the calling thread
    /// while the world opens and prepares (before the server ticks: `[extra-worlds]`).
    pub(crate) fn open_world(
        &mut self,
        spec: &crate::worlds::WorldSpec,
        create: bool,
    ) -> Result<WorldId, StartError> {
        let key = crate::worlds::dimension_key(&spec.name).map_err(StartError::Io)?;
        if let Some(id) = self.global.world.dimensions.world(&key)
            && self.global.world.dimensions.is_loaded(id)
        {
            // Opened at once by a plugin in a global callback (`world_open`).
            return Ok(id);
        }
        let id = self.open_world_unannounced(spec, create)?;
        self.announce_world(id);
        Ok(id)
    }

    /// [`Server::open_world`] without its [`hybrid_abi::events::event::WORLD_LOAD`] (a loaded world
    /// is returned as it is).
    pub(crate) fn open_world_unannounced(
        &mut self,
        spec: &crate::worlds::WorldSpec,
        create: bool,
    ) -> Result<WorldId, StartError> {
        self.open_world_with(spec, create, false)
    }

    /// [`Server::open_world`] while the server runs (plugins' `world_create`/`world_load`): a
    /// world that still searches its spawn or loads the chunks of its saved tickets does that
    /// on its own thread and is attached (and announced) in a later global phase, so the server
    /// thread and the ticking worlds never wait for its chunks.
    pub(crate) fn open_world_in_background(
        &mut self,
        spec: &crate::worlds::WorldSpec,
        create: bool,
    ) -> Result<WorldId, StartError> {
        let key = crate::worlds::dimension_key(&spec.name).map_err(StartError::Io)?;
        if let Some(id) = self.global.world.dimensions.world(&key)
            && self.global.world.dimensions.is_loaded(id)
        {
            return Ok(id);
        }
        let id = self.open_world_with(spec, create, true)?;
        if self.global.world.dimensions.is_loaded(id) {
            self.announce_world(id);
        }
        Ok(id)
    }

    pub(super) fn open_world_with(
        &mut self,
        spec: &crate::worlds::WorldSpec,
        create: bool,
        background: bool,
    ) -> Result<WorldId, StartError> {
        let name = spec.name.as_str();
        let key = crate::worlds::dimension_key(name).map_err(StartError::Io)?;
        if let Some(&id) = self.preparing.get(&key) {
            return Ok(id);
        }
        let level_name = &self.config.properties.level_name;
        let dims = &self.global.world.dimensions;
        if let Some(id) = dims.world(&key)
            && dims.is_loaded(id)
        {
            return Ok(id);
        }
        let taken = dims
            .worlds()
            .filter(|&w| dims.folder(w).is_none())
            .filter_map(|w| dims.name(w))
            .map(|d| self.layout.world_dir(&self.dir, level_name, d))
            .chain(std::iter::once(self.dir.join(level_name)))
            .any(|d| {
                d.file_name()
                    .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(name))
            });
        if taken {
            return Err(StartError::Io(format!("{name} is a default world folder")));
        }
        crate::worlds::adopt_old_plugin_world(&self.dir, &self.dir.join(level_name), &key)
            .map_err(StartError::Io)?;
        let mut place = crate::worlds::world_folder(&self.dir, level_name, name, &key)?;
        let folder = place.path.clone();
        let packs = self.factory.packs.clone();
        let saved = crate::worlds::saved_world(&folder, &key, spec.environment)?;
        let new_world = saved.is_none();
        let (kind, world_gen, files) = match saved {
            Some(saved) => (saved.kind, saved.world_gen, saved.files),
            None if !create => {
                return Err(StartError::Io(format!("there is no world in {name}/")));
            }
            None => {
                place.begin(self.global.world.level.writer())?;
                self.create_world_files(spec, &place, &key)?
            }
        };
        let id = dims
            .register(&key, &kind, Some(name), packs.as_deref(), world_gen.seed)
            .map_err(StartError::Io)?;
        if self.extra_locks.contains_key(&id) {
            return Err(StartError::Io(format!(
                "world {name} has not finished closing"
            )));
        }
        let lock = lock_world(&folder)?;
        self.factory
            .extra_gens
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.clone(), world_gen.clone());
        if place.direct {
            log::info!(
                "World {name}: {} in place, in {}",
                if new_world { "created" } else { "opened" },
                place.relative(&self.dir)
            );
        } else {
            log::info!(
                "World {name}: loading {files} from {}",
                place.relative(&self.dir)
            );
        }
        let built = self.build_extra(
            id,
            (&key, &kind),
            place,
            &files,
            &world_gen,
            (&spec.generator, new_world),
        );
        let (mut world, mut prep) = match built {
            Ok(built) => built,
            Err(e) => return self.finish_open(id, &key, lock, Err(e)),
        };
        if let Some(new) = prep.spawn.as_mut() {
            new.fixed = spec.spawn;
        }
        self.announce_built(&mut world);
        if !background || !prep.has_work(&world) {
            let prepared = prep.run(&self.global, &mut world).map(|()| world);
            return self.finish_open(id, &key, lock, prepared);
        }
        world.set_off_tick(true);
        self.preparing.insert(key.clone(), id);
        let preparing = key.clone();
        let handle = self.handle();
        let global = Arc::clone(&self.global);
        let spawned =
            hybrid_platform::thread::named(format!("Prepare world {name}")).spawn(move || {
                let prepared = prep.run(&global, &mut world).map(|()| {
                    world.set_off_tick(false);
                    world
                });
                handle.run_global(move |server| {
                    match server.finish_open(id, &key, lock, prepared) {
                        Ok(id) => server.announce_world(id),
                        Err(e) => log::error!("Cannot load the world {key}: {e}"),
                    }
                });
            });
        if let Err(e) = spawned {
            self.preparing.remove(&preparing);
            self.factory
                .extra_gens
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&preparing);
            return Err(StartError::Io(format!("cannot prepare world {name}: {e}")));
        }
        Ok(id)
    }

    /// Creates the world settings of the new extra world of `spec` in `place` (key `key`);
    /// returns its dimension type, settings and chunk dimension.
    fn create_world_files(
        &self,
        spec: &crate::worlds::WorldSpec,
        place: &crate::worlds::WorldFolder,
        key: &str,
    ) -> Result<(String, crate::world_setup::WorldGen, String), StartError> {
        let name = spec.name.as_str();
        let folder = &place.path;
        let packs = self.factory.packs.clone();
        let used = fs::read_dir(folder).is_ok_and(|mut d| d.next().is_some());
        // A default-world dimension folder has no level.dat (a plugin may have put data).
        if used && !place.direct && !folder.join("level.dat").exists() {
            return Err(StartError::Io(format!("{name}/ exists and holds no world")));
        }
        fs::create_dir_all(folder).map_err(|e| StartError::io(folder, &e))?;
        let generator = spec
            .generator_json(packs.as_deref(), &self.world_gen)
            .map_err(StartError::Io)?;
        let seed = spec.seed.unwrap_or_else(crate::world_setup::random_seed);
        let kind = spec.kind(packs.as_deref()).map_err(StartError::Io)?;
        // In a dimension folder the settings hold the dimension under the Vanilla key
        // of its environment, as Paper 26 writes and reads them.
        let stem = if place.direct {
            spec.environment.kind()
        } else {
            key
        };
        let world_gen = place
            .write(|| {
                crate::world_setup::WorldGen::create_single(
                    folder,
                    (stem, kind),
                    generator.as_ref(),
                    seed,
                    spec.generate_structures,
                )
            })?
            .renamed(stem, key);
        log::info!(
            "New world {name}: {}, generator {}, seed {seed}",
            spec.type_name(),
            spec.generator
        );
        Ok((kind.to_owned(), world_gen, key.to_owned()))
    }

    /// Attaches the opened extra world `id` (`key`) once it is prepared, holding its folder's
    /// `lock`; a world that failed drops its generator choice.
    pub(super) fn finish_open(
        &mut self,
        id: WorldId,
        key: &str,
        lock: WorldLock,
        prepared: Result<ServerWorld, StartError>,
    ) -> Result<WorldId, StartError> {
        self.preparing.remove(key);
        self.global.world.dimensions.set_building_spawn(id, None);
        let world = match prepared {
            Ok(world) => world,
            Err(e) => {
                self.factory
                    .extra_gens
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(key);
                return Err(e);
            }
        };
        attach_world(
            &mut self.worlds,
            &self.routes,
            world,
            &self.compute,
            &self.budget,
            &self.global,
            &self.sender,
            &self.watch,
        )?;
        self.global.world.dimensions.set_loaded(id, true);
        self.extra_locks.insert(id, lock);
        let name = self
            .global
            .world
            .dimensions
            .folder(id)
            .unwrap_or(key)
            .to_owned();
        crate::startup::log_loaded_world(&name, key);
        Ok(id)
    }

    /// Tells plugins that an extra world is built, before its first chunk
    /// ([`hybrid_abi::events::event::WORLD_INIT`]). No thread has the world yet: this one
    /// holds it for the handlers' calls.
    fn announce_built(&self, world: &mut ServerWorld) {
        let id = world.id();
        let dims = &self.global.world.dimensions;
        let (Some(key), Some(name)) = (dims.name(id), dims.folder(id)) else {
            return;
        };
        let mut ev = hybrid_game::hooks::Event {
            key: key.to_owned(),
            text: name.to_owned(),
            ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::WorldInit)
        };
        crate::plugins::holding(&self.global, world, || {
            crate::plugins::hooks_of_world(&self.global, id).event(&mut ev);
        });
        // The distances go through the world's queue, which it has once it is attached.
        if let Some((view, simulation)) = dims.distances(id)
            && (view, simulation) != world.rule_distances()
        {
            world.set_rule_view_distance(view);
            world.set_rule_simulation_distance(simulation);
        }
    }

    /// Tells plugins that an extra world was loaded ([`hybrid_abi::events::event::WORLD_LOAD`]).
    pub(crate) fn announce_world(&mut self, id: WorldId) {
        let dims = &self.global.world.dimensions;
        let (Some(key), Some(name)) = (dims.name(id), dims.folder(id)) else {
            return;
        };
        let mut ev = hybrid_game::hooks::Event {
            key: key.to_owned(),
            text: name.to_owned(),
            ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::WorldLoad)
        };
        let global = Arc::clone(&self.global);
        // Its callbacks reach the new world at once: this thread holds it while they run (H).
        lent::LentWorlds::new(self).holding(id, &mut || {
            crate::plugins::hooks_of_world(&global, id).event(&mut ev);
        });
    }

    /// What Paper's level data of the new extra world `id` says beside its spawn.
    fn paper_defaults(&self, id: WorldId) -> hybrid_nbt::Compound {
        let world = &self.global.world;
        crate::worlds::level_overrides_defaults(&world.level, world.values(id))
    }

    /// Builds the extra world `id` stored in `place` (chunks in the folder of the dimension
    /// `files`) with its generator choice (`generator` of its spec, whether it is new), and
    /// what it still prepares before it ticks.
    pub(super) fn build_extra(
        &mut self,
        id: WorldId,
        (key, kind): (&str, &str),
        place: crate::worlds::WorldFolder,
        files: &str,
        world_gen: &crate::world_setup::WorldGen,
        (generator, new_world): (&str, bool),
    ) -> Result<(ServerWorld, WorldPrep), StartError> {
        let folder = place.path.as_path();
        let direct = place.direct;
        let name = folder
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        let relative = place.relative(&self.dir);
        let packs = self.factory.packs.clone();
        let dir = place.dimension_dir(files);
        let plan = place.write(|| {
            crate::world_format::plan_in(
                &self.config,
                &self.dir,
                &relative,
                std::slice::from_ref(&dir),
            )
        })?;
        let format = if plan.convert_to.is_some() {
            let info = crate::world_setup::world_info(
                packs.as_deref(),
                dir.clone(),
                key,
                kind,
                world_gen.seed,
            )?;
            crate::world_format::convert_on_start(
                plan,
                &self.config,
                &self.dir,
                &relative,
                &[info],
                self.compute.scheduler().workers(),
            )
        } else {
            plan.format
        };
        if new_world {
            // Written at once (after the format is chosen: a level.dat marks an Anvil world),
            // not initialized until its spawn is searched: a world whose creation stopped is
            // still a world (Multiverse checks the folder).
            let mut level = hybrid_storage::level_dat::LevelData::new(&name);
            level.initialized = false;
            place
                .write(|| level.write(folder))
                .map_err(|e| StartError::io(folder, &e))?;
        }
        let upgrades = match format {
            WorldFormat::Hybrid => hybrid_storage::upgrade::Upgrades::load(folder)
                .map_err(|e| StartError::Io(format!("world \"{name}\": {e}")))?,
            WorldFormat::Anvil => hybrid_storage::upgrade::Upgrades::none(),
        };
        let mut level_data =
            crate::worlds::read_level_data(&place).map_err(|e| StartError::io(folder, &e))?;
        let saved_spawn = level_data
            .as_ref()
            .filter(|l| l.initialized)
            .and_then(|l| l.spawn.clone());
        let generation = self.config.world_rules(key).generation;
        let (generator, store) = crate::generator_choice::resolve(
            &name,
            level_data.as_ref().and_then(|l| l.generator(key)),
            crate::generator_choice::configured(
                &generation,
                Some(generator),
                crate::generator_choice::bukkit_yml(&self.dir, &name).as_deref(),
            ),
            new_world,
            generation.switch,
        )
        .map_err(StartError::Io)?;
        let plugin_generator = crate::generator_choice::is_plugin(&generator);
        let spawn = saved_spawn
            .as_ref()
            .map_or((hybrid_base::Vec3::ZERO, 0.0), middle_of_spawn);
        let levels = self
            .global
            .world
            .dimensions
            .names()
            .chain(std::iter::once(key))
            .filter_map(|d| hybrid_protocol::types::Identifier::new(d).ok())
            .collect();
        let level = crate::net::level_info(
            &self.config,
            packs.as_deref(),
            levels,
            (key, kind),
            (
                world_gen.is_flat_of(key),
                world_gen.sea_level_of(packs.as_deref(), key),
            ),
            spawn,
        );
        let players = crate::players::WorldPlayers::new(level, self.player_store.clone());
        self.settle_uid(id, key, &place, &dir, new_world)?;
        let build = crate::worlds::WorldPlace {
            dir,
            seed: world_gen.seed,
            format,
            upgrades,
            world_gen,
            name: &name,
            generator,
            keep_without_generator: false,
        };
        // A plugin generator runs plugin code while the world is built (its `WorldInitEvent`):
        // reads of the spawn get the level data's until the world is attached (finish_open).
        let level_spawn = saved_spawn
            .as_ref()
            .map(hybrid_server_state::level::spawn_place);
        let building = Some(level_spawn.unwrap_or_default());
        self.global
            .world
            .dimensions
            .set_building_spawn(id, building);
        let world = self.factory.build(
            &self.global,
            &self.frame,
            &self.config,
            id,
            (key, kind),
            &build,
            players,
        )?;
        world.level().own_spawn.set(level_spawn);
        // Ahead of its first chunk record.
        place.settle(&world.data.writes, self.global.world.level.writer(), false);
        // Commit the choice only after the generator loaded. A new world saves it with spawn.
        if store {
            let data =
                level_data.get_or_insert_with(|| hybrid_storage::level_dat::LevelData::new(&name));
            data.set_generator(key, &build.generator);
            if saved_spawn.is_some() {
                data.write(folder).map_err(|e| StartError::io(folder, &e))?;
            }
        }
        let prep = WorldPrep {
            folder: place,
            saved_spawn: level_spawn,
            spawn: saved_spawn.is_none().then(|| NewSpawn {
                flat_height: world_gen.flat_spawn_height_of(key),
                plugin_generator,
                has_ceiling: crate::dimensions::facts_of(packs.as_deref(), kind).has_ceiling,
                key: key.to_owned(),
                level_data: level_data
                    .unwrap_or_else(|| hybrid_storage::level_dat::LevelData::new(&name)),
                fixed: None,
                paper_defaults: direct.then(|| self.paper_defaults(id)),
            }),
        };
        Ok((world, prep))
    }

    /// Gives the extra world `id` its UUID. Refuses one a loaded world has, as Paper does: a
    /// copied folder that kept the file. Plugins could not tell the two apart.
    fn settle_uid(
        &self,
        id: WorldId,
        key: &str,
        place: &crate::worlds::WorldFolder,
        dimension: &std::path::Path,
        new: bool,
    ) -> Result<(), StartError> {
        let dims = &self.global.world.dimensions;
        let level_dir = self.dir.join(&self.config.properties.level_name);
        let uid = crate::worlds::world_uid::of_extra_world(&level_dir, key, place, dimension, new)?;
        dims.set_uid(id, uid);
        let other = dims
            .worlds()
            .chain(self.preparing.values().copied())
            .find(|&w| w != id && dims.uid(w) == uid);
        match other {
            None => Ok(()),
            Some(other) => Err(StartError::Io(format!(
                "{key} is a copy of the world {} with the same UUID: remove \
                 data/paper/metadata.dat and uid.dat from the copy's folder to load it as a \
                 world of its own",
                dims.name_or_overworld(other)
            ))),
        }
    }

    /// Unloads the extra world `id`, its chunks saved first with `save` (Bukkit's
    /// `unloadWorld`). Fails for the default world's dimensions, a world with players in it
    /// and when a plugin cancels it.
    pub(crate) fn unload_world(&mut self, id: WorldId, save: bool) -> Result<(), String> {
        use hybrid_plugin_host::GlobalWorlds;
        let handle = hybrid_abi::WorldHandle {
            index: u32::from(id.0),
            generation: self
                .global
                .world
                .dimensions
                .generation(id)
                .ok_or("unknown world")?,
        };
        let mut worlds = lent::LentWorlds::new(self);
        worlds.lend();
        worlds
            .unload_now(handle, save)
            .map_err(|status| format!("cannot unload world {} (status {status})", id.0))
    }
}
