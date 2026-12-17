//! The server's data packs (`MinecraftServer.packRepository`): which packs are selected at
//! start (`configurePackRepository`), the repository and what a reload needs to load and swap
//! them in. The reload itself (`reloadResources`) is the server's.

use hybrid_plugin_host::lockcheck::{CheckedMutex, CheckedMutexGuard};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError};

use hybrid_datapack::repository::{self, DataPackConfig, Pack, PackRepository};
use hybrid_datapack::{LoadedPacks, OpenedPack};
use hybrid_storage::level_dat::LevelData;

use crate::systems::RegistryTags as TagMap;
use hybrid_server_state::parts::WorldState;

fn lock<T>(m: &CheckedMutex<T>) -> CheckedMutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The pack repository and what reloads need.
#[derive(Debug)]
pub struct DataPacks {
    repository: CheckedMutex<PackRepository>,
    /// `WorldData.enabledFeatures`: fixed when the server starts.
    pub features: Vec<String>,
    /// Where zip packs are extracted.
    cache: PathBuf,
    /// What was loaded at start; reloads keep its registries. `None` without the Vanilla pack.
    loaded: Option<Arc<LoadedPacks>>,
    /// Lets one reload load at a time, so they are applied in order.
    reloading: CheckedMutex<()>,
    /// Counts reloads, so a failed one restores the selection only if no other followed.
    generation: AtomicU64,
    /// Counts the reloads applied: the loaded packs changed (session recordings start anew).
    applied: AtomicU64,
    /// Reloads load on the calling thread (the parity harness, whose ticks must not depend on
    /// how fast a worker loads); they are still applied at the next global pre-phase.
    synchronous: bool,
    /// The recipes plugins added (`hybrid.recipes`), loaded with the packs' recipes.
    pub plugin_recipes: crate::plugin_recipes::PluginRecipes,
}

/// The packs selected at start.
#[derive(Debug)]
pub struct Selected {
    pub packs: DataPacks,
    /// `level.dat`'s new `DataPacks`.
    pub config: DataPackConfig,
    /// The selected packs, opened, in load order.
    pub opened: Vec<OpenedPack>,
}

/// Selects the packs at start (`Main.loadOrCreateConfig` and
/// `MinecraftServer.configurePackRepository`): `level.dat`'s `DataPacks` and
/// `enabled_features`, or `initial-enabled-packs`/`initial-disabled-packs` for a new world.
/// `plugin_packs` are the plugin packages that are data packs too
/// ([`hybrid_plugin_host::PluginHost::data_packs`]). `safe_mode` (`--safeMode`) selects
/// the Vanilla pack only.
pub fn select(
    vanilla: Option<PathBuf>,
    level_dir: &Path,
    cache: &Path,
    initial: (&str, &str),
    plugin_packs: Vec<(String, PathBuf)>,
    safe_mode: bool,
) -> Selected {
    let defaults = || -> Vec<String> {
        repository::DEFAULT_FEATURES
            .iter()
            .map(|f| (*f).to_owned())
            .collect()
    };
    let (config, features, init) = if let Some(level) = LevelData::read(level_dir).ok().flatten() {
        let config = level
            .data_packs()
            .map_or_else(DataPackConfig::vanilla, |(enabled, disabled)| {
                DataPackConfig { enabled, disabled }
            });
        let features = level.enabled_features().map_or_else(defaults, |f| {
            f.into_iter()
                .filter(|f| repository::FEATURE_FLAGS.contains(&f.as_str()))
                .collect()
        });
        (config, features, false)
    } else {
        // `Splitter.on(',').trimResults()`.
        let split = |s: &str| s.split(',').map(|p| p.trim().to_owned()).collect();
        let config = DataPackConfig {
            enabled: split(initial.0),
            disabled: split(initial.1),
        };
        (config, defaults(), true)
    };
    let mut repo = PackRepository::new(vanilla, level_dir.join("datapacks"));
    repo.set_plugin_packs(plugin_packs);
    let (config, features) = if safe_mode {
        log::warn!("Safe mode active, only vanilla datapack will be loaded");
        repository::configure_safe_mode(&mut repo, &features, init)
    } else {
        repository::configure(&mut repo, &config, &features, init)
    };
    let cache = cache.join("datapacks");
    let opened = open(&repo.packs(repo.selected()), &cache);
    Selected {
        packs: DataPacks {
            repository: CheckedMutex::new("packs.repository", repo),
            features,
            cache,
            loaded: None,
            reloading: CheckedMutex::new("packs.reloading", ()),
            generation: AtomicU64::new(0),
            applied: AtomicU64::new(0),
            synchronous: false,
            plugin_recipes: crate::plugin_recipes::PluginRecipes::default(),
        },
        config,
        opened,
    }
}

/// Opens `packs`; a pack that cannot be opened is left out (logged).
fn open(packs: &[Pack], cache: &Path) -> Vec<OpenedPack> {
    packs
        .iter()
        .filter_map(|pack| match pack.open(cache) {
            Ok(opened) => Some(opened),
            Err(e) => {
                log::error!("Failed to open data pack {}: {e}", pack.id);
                None
            }
        })
        .collect()
}

/// The tags of all registries of `packs` (`GameSystems::set_tags`), shared with `packs`.
pub fn registry_tags(packs: &LoadedPacks) -> Arc<TagMap> {
    packs.all_tags()
}

impl DataPacks {
    /// The packs as loaded at start; `synchronous` reloads load on the calling thread.
    #[must_use]
    pub fn with_loaded(self, loaded: Option<Arc<LoadedPacks>>, synchronous: bool) -> DataPacks {
        DataPacks {
            loaded,
            synchronous,
            ..self
        }
    }

    /// Held while a reload or a rebuild of the plugin recipes loads, so they apply in order.
    pub fn serial(&self) -> CheckedMutexGuard<'_, ()> {
        lock(&self.reloading)
    }

    /// Whether reloads load on the calling thread (tests).
    pub fn is_synchronous(&self) -> bool {
        self.synchronous
    }

    /// The folders of the selected packs, in load order.
    pub fn roots(&self) -> Vec<PathBuf> {
        let packs = {
            let repo = self.repository();
            repo.packs(repo.selected())
        };
        open(&packs, &self.cache)
            .into_iter()
            .flat_map(|p| p.layers)
            .collect()
    }

    /// How many reloads were applied since the start.
    pub fn applied(&self) -> u64 {
        self.applied.load(Ordering::Acquire)
    }

    /// The selected packs in load order: id and, for a pack of the world's `datapacks`
    /// folder, its folder or zip file.
    pub fn selected_sources(&self) -> Vec<(String, Option<PathBuf>)> {
        let repo = self.repository();
        repo.selected_packs()
            .into_iter()
            .map(|p| {
                let file = (p.source == repository::PackSource::World).then(|| p.path().to_owned());
                (p.id.clone(), file)
            })
            .collect()
    }

    /// The packs as loaded at start (`None` without the Vanilla pack).
    pub fn loaded(&self) -> Option<&Arc<LoadedPacks>> {
        self.loaded.as_ref()
    }

    /// The repository, locked for one command.
    pub fn repository(&self) -> CheckedMutexGuard<'_, PackRepository> {
        lock(&self.repository)
    }

    /// Sets the selection and `level.dat`'s `DataPacks`; returns the previous selection.
    pub fn select(&self, world: &WorldState, ids: &[String]) -> Vec<String> {
        let (previous, config) = {
            let mut repo = self.repository();
            let previous = repo.selected().to_vec();
            repo.set_selected(ids);
            (previous, repo.config(true))
        };
        world.level.set_data_configuration(&config, None);
        previous
    }

    /// Opens `packs` with this repository's zip cache.
    pub fn open(&self, packs: &[Pack]) -> Vec<OpenedPack> {
        open(packs, &self.cache)
    }

    /// Starts a reload: its generation number.
    pub fn next_generation(&self) -> u64 {
        self.generation
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1)
    }

    /// Whether no reload started after the one of `generation`.
    pub fn is_latest(&self, generation: u64) -> bool {
        self.generation.load(Ordering::Acquire) == generation
    }

    /// Counts a reload as applied.
    pub fn mark_applied(&self) {
        self.applied.fetch_add(1, Ordering::AcqRel);
    }
}
