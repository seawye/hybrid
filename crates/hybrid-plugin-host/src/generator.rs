//! Plugin generators: the `chunk-generator` slot filled by a plugin, the named generators
//! worlds choose (`plugin:<name>[:<id>]`) and chunk populators, as safe calls into the
//! plugins' providers ([`slots::GeneratorSpec`], [`slots::PopulatorSpec`]) on
//! [`GenChunk`] records. The server adapts them to its chunk pipeline: it fills the records'
//! arrays from its chunks and writes them back.
//!
//! A generator that fails is not called again ([`GeneratorInstance::failed`]); its world
//! generates no new chunks while the server keeps running, and it is listed in
//! [`PluginHost::generator_failures`].

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};

use hybrid_abi::slots::{self, GenChunk, GenWorld, GeneratorSpec, PopulatorSpec, gen_step};
use hybrid_abi::{self as abi, Items, ItemsMut, status};

use crate::{Inner, Plugin, PluginHost, Shared};

type Population<'a> = (&'a [slots::GenBlockEntity], &'a mut dyn FnMut(&[u8]));

/// The world a generator or populator works for.
#[derive(Clone, Copy, Debug)]
pub struct GeneratorWorld<'a> {
    /// The dimension, e.g. `minecraft:overworld`.
    pub dimension: &'a str,
    /// The lowest block Y.
    pub min_y: i32,
    /// The height in blocks.
    pub height: u32,
    /// The seed.
    pub seed: i64,
    /// The biome names by the numeric ids the arrays hold.
    pub biomes: &'a [String],
    /// The world's name (the folder).
    pub name: &'a str,
    /// The id the world chose the generator with (`<generator>:<id>`), empty for the slot's.
    pub id: &'a str,
}

/// The record of a world for a plugin: `biomes` the names it indexes.
fn gen_world(world: &GeneratorWorld<'_>, biomes: &[abi::Str]) -> GenWorld {
    GenWorld {
        size: abi::size_of::<GenWorld>(),
        dimension: abi::Str::new(world.dimension),
        min_y: world.min_y,
        height: world.height,
        seed: world.seed,
        name: abi::Str::new(world.name),
        generator_id: abi::Str::new(world.id),
        biomes: Items::new(biomes),
    }
}

/// A generator a plugin provides: the `chunk-generator` slot's or a named one
/// (`register_generator`), which worlds choose with `generator = "plugin:<name>[:<id>]"`.
pub struct GeneratorProvider {
    host: Arc<Inner>,
    plugin: Arc<Plugin>,
    spec: Shared<GeneratorSpec>,
}

impl std::fmt::Debug for GeneratorProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeneratorProvider")
            .field("plugin", &self.plugin.id())
            .finish_non_exhaustive()
    }
}

impl PluginHost {
    /// The generator of the plugin that fills the `chunk-generator` slot, if any (once).
    pub fn take_chunk_generator(&self) -> Option<GeneratorProvider> {
        let (local, spec) = self
            .inner
            .generator
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        Some(GeneratorProvider {
            host: Arc::clone(&self.inner),
            plugin: self.inner.plugin(local)?,
            spec,
        })
    }

    /// The generator a plugin registered as `name`, if any.
    pub fn named_generator(&self, name: &str) -> Option<GeneratorProvider> {
        let named = self
            .inner
            .named_generators
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (_, local, spec) = named.iter().find(|(n, _, _)| n == name)?;
        Some(GeneratorProvider {
            host: Arc::clone(&self.inner),
            plugin: self.inner.plugin(*local)?,
            spec: *spec,
        })
    }

    /// The names of the registered generators, in registration order.
    pub fn generator_names(&self) -> Vec<String> {
        self.inner
            .named_generators
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(n, _, _)| n.clone())
            .collect()
    }
}

impl GeneratorProvider {
    /// The id of the plugin that provides it.
    pub fn plugin(&self) -> &str {
        self.plugin.id()
    }

    /// The generator of a world: `None` when the plugin has none for it (the world keeps its
    /// built-in one, or does not start with a named generator); an error when the plugin
    /// fails.
    pub fn create(&self, world: &GeneratorWorld<'_>) -> Result<Option<GeneratorInstance>, String> {
        let biomes: Vec<abi::Str> = world.biomes.iter().map(|b| abi::Str::new(b)).collect();
        let info = gen_world(world, &biomes);
        let spec = self.spec;
        let mut instance = std::ptr::null_mut();
        let s = self.plugin.call_provider(|| {
            // SAFETY: the plugin's function and user data live as long as its library; the
            // record and output are valid for the call.
            unsafe { (spec.create)(spec.user, &raw const info, &raw mut instance) }
        });
        if s != status::OK {
            return Err(format!(
                "plugin {} could not create a generator (status {s})",
                self.plugin.id()
            ));
        }
        if instance.is_null() {
            return Ok(None);
        }
        let mut mask = slots::GenStepMask {
            size: abi::size_of::<slots::GenStepMask>(),
            built_in: 0,
            plugin: 0,
        };
        let s = self.plugin.call_provider(|| {
            // SAFETY: the instance comes from `create`; the record is valid for the call.
            unsafe { (spec.steps)(instance, &raw mut mask) }
        });
        // Made before the check: dropping it destroys the instance.
        let generator = GeneratorInstance {
            host: Arc::clone(&self.host),
            generator_id: world.id.to_owned(),
            plugin: Arc::clone(&self.plugin),
            spec,
            instance: crate::Shared(instance),
            dimension: world.dimension.to_owned(),
            built_in: mask.built_in,
            plugin_steps: mask.plugin,
            broken: AtomicBool::new(false),
        };
        if s != status::OK {
            return Err(format!(
                "plugin {} could not report its generator's steps (status {s})",
                self.plugin.id()
            ));
        }
        Ok(Some(generator))
    }
}

/// A plugin world generator that failed (#710): its world generates no new chunks until the
/// next start (or until the world is loaded anew); saved chunks still load.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratorFailure {
    /// The plugin as `/plugins` lists it: the hosted plugin the generator id names
    /// (`Iris` of `bukkit:Iris:...`), else the native plugin's name.
    pub plugin: String,
    /// The id of the native plugin that registered the generator.
    pub host: String,
    /// The world's dimension (`minecraft:overworld`).
    pub world: String,
    /// What failed and how (`a terrain step: it panicked`).
    pub what: String,
}

impl GeneratorFailure {
    /// The reason `/plugins` shows in the plugin's hover.
    pub fn reason(&self) -> String {
        format!(
            "its world generator failed in {} ({}); that world generates no new chunks until \
             the next start",
            self.world, self.what
        )
    }
}

/// The generator of one world, created by a plugin: its steps ([`slots::GenStepMask`]) and
/// [`GeneratorInstance::run`]. Dropping it destroys the plugin's instance.
pub struct GeneratorInstance {
    host: Arc<Inner>,
    /// The id the world chose it with (`<generator>:<id>`), empty for a plugin's default
    /// provider: a hosting plugin's generator names the hosted plugin first (`Iris:...`).
    generator_id: String,
    plugin: Arc<Plugin>,
    spec: Shared<GeneratorSpec>,
    instance: crate::SendPtr,
    dimension: String,
    built_in: u32,
    plugin_steps: u32,
    /// The plugin failed: it is not called again and the world generates nothing more.
    broken: AtomicBool,
}

impl std::fmt::Debug for GeneratorInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeneratorInstance")
            .field("plugin", &self.plugin.id())
            .field("world", &self.dimension)
            .finish_non_exhaustive()
    }
}

impl GeneratorInstance {
    /// The id of the plugin.
    pub fn plugin(&self) -> &str {
        self.plugin.id()
    }

    /// The built-in parts the server runs ([`gen_step`] bits).
    pub fn built_in_steps(&self) -> u32 {
        self.built_in
    }

    /// The plugin's own parts ([`gen_step`] bits).
    pub fn plugin_steps(&self) -> u32 {
        self.plugin_steps
    }

    /// Whether the generator failed (its world generates no new chunks).
    pub fn failed(&self) -> bool {
        self.broken.load(Ordering::Acquire)
    }

    /// The generator failed: the world cannot be generated further without it, so it stops
    /// generating (the chunks of the failed steps are dropped, nothing incomplete is saved)
    /// while the server and the other worlds go on; the next start tries again.
    fn fail(&self, what: &str, s: abi::Status) {
        if self.broken.swap(true, Ordering::AcqRel) {
            return;
        }
        let how = if s == status::PANICKED {
            "it panicked"
        } else {
            "it returned an error"
        };
        log::error!(
            "The chunk generator of plugin {} failed in world {} ({what}: {how}): the world \
             generates no new chunks until the next start (the plugin's log above says why); \
             saved chunks still load and the other worlds go on",
            self.plugin.id(),
            self.dimension,
        );
        let failure = GeneratorFailure {
            plugin: self.blamed(),
            host: self.plugin.id().to_owned(),
            world: self.dimension.clone(),
            what: format!("{what}: {how}"),
        };
        self.host
            .generator_failures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(failure);
    }

    /// The plugin `/plugins` shows for this generator: the hosted plugin of the native one
    /// whose name starts the generator id, else the native plugin.
    fn blamed(&self) -> String {
        let first = self.generator_id.split(':').next().unwrap_or("");
        if !first.is_empty() {
            let hosted = self
                .host
                .hosted
                .read()
                .unwrap_or_else(PoisonError::into_inner);
            let named = hosted
                .iter()
                .filter(|(h, _)| *h == self.plugin.local)
                .flat_map(|(_, entries)| entries)
                .find(|e| e.name.eq_ignore_ascii_case(first));
            if let Some(entry) = named {
                return entry.name.clone();
            }
        }
        self.plugin.manifest.name.clone()
    }

    /// Calls the plugin's `run_step` on `records`; `false` when it fails or failed before (the
    /// world then generates nothing more).
    pub fn run(&self, step: u32, records: &[GenChunk]) -> bool {
        self.step(step, records, None)
    }

    fn step(&self, step: u32, records: &[GenChunk], population: Option<Population<'_>>) -> bool {
        if self.failed() {
            return false;
        }
        // What it generates is not Vanilla's: a change for session recordings.
        self.plugin.writes.fetch_add(1, Ordering::Relaxed);
        let s = self.plugin.call_provider(|| {
            let records = Items::new(records);
            // SAFETY: the instance comes from `create`, the arrays and the optional
            // synchronous sink stay valid until the callback returns.
            unsafe {
                match (population, self.spec.populate_with_data, self.spec.populate) {
                    (Some((tiles, add)), Some(populate), _) => {
                        crate::sink::with_byte_sink(add, |sink| {
                            populate(self.instance.0, records, Items::new(tiles), sink)
                        })
                    }
                    (Some((_, add)), None, Some(populate)) => {
                        crate::sink::with_byte_sink(add, |sink| {
                            populate(self.instance.0, records, sink)
                        })
                    }
                    _ => (self.spec.run_step)(self.instance.0, step, records),
                }
            }
        });
        if s != status::OK {
            let what = match step {
                gen_step::BIOMES => "biomes",
                gen_step::POPULATE => "populators",
                _ => "a terrain step",
            };
            self.fail(what, s);
            return false;
        }
        true
    }

    /// Whether this generator opted into tagged block entity records in its population sink.
    pub fn population_blocks(&self) -> bool {
        self.spec.flags & slots::generator_flag::BLOCK_ENTITIES != 0
    }

    /// Only the extended callback consumes block entity inputs.
    pub fn reads_population_blocks(&self) -> bool {
        self.spec.populate_with_data.is_some()
    }

    /// Runs population once, forwarding generated entities to the batch's owner. An
    /// invalid entity fails generation just like a failed block callback.
    pub fn populate(
        &self,
        records: &[GenChunk],
        tiles: &[slots::GenBlockEntity],
        mut add: impl FnMut(&[u8]) -> bool,
    ) -> bool {
        if self.spec.populate.is_none() && !self.reads_population_blocks() {
            return self.run(gen_step::POPULATE, records);
        }
        let mut valid = true;
        let ok = self.step(
            gen_step::POPULATE,
            records,
            Some((tiles, &mut |bytes| valid &= add(bytes))),
        );
        if ok && !valid {
            self.fail_population();
        }
        ok && valid
    }

    /// Refuse a batch whose entities could not be stored with their chunks.
    pub fn fail_population(&self) {
        self.fail(
            "invalid population entity or destination",
            status::INVALID_ARGUMENT,
        );
    }

    /// Whether the plugin answers biomes at single cells ([`Self::biomes_at`]).
    pub fn has_biomes_at(&self) -> bool {
        self.spec.biomes.is_some()
    }

    /// The plugin's biomes at the block positions `positions` (lowest corners of 4×4×4
    /// cells) into `out`, which the caller pre-fills; `false` when it has none, fails or
    /// failed before.
    pub fn biomes_at(&self, positions: &[abi::BlockPos], out: &mut [u32]) -> bool {
        let Some(biomes) = self.spec.biomes else {
            return false;
        };
        if self.broken.load(Ordering::Acquire) {
            return false;
        }
        let len = positions.len().min(out.len());
        let s = self.plugin.call_provider(|| {
            // SAFETY: the instance comes from `create`; the arrays are valid for the call.
            unsafe {
                biomes(
                    self.instance.0,
                    Items::new(&positions[..len]),
                    ItemsMut {
                        ptr: out.as_mut_ptr(),
                        len,
                    },
                )
            }
        });
        if s != status::OK {
            self.fail("biomes", s);
            return false;
        }
        true
    }
}

impl Drop for GeneratorInstance {
    fn drop(&mut self) {
        if *self.broken.get_mut() {
            // The world is gone: a new generator of it starts without the failure.
            let world = &self.dimension;
            self.host
                .generator_failures
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|f| f.world != *world);
        }
        let destroy = self.spec.destroy;
        self.plugin.call_provider(|| {
            // SAFETY: the instance comes from `create` and is destroyed once.
            unsafe { destroy(self.instance.0) };
            status::OK
        });
    }
}

/// The failure of a missing generator ([`PluginHost::missing_generator`]), listed until this
/// is dropped (its world is gone).
#[derive(Debug)]
pub struct MissingGeneratorGuard {
    host: Arc<Inner>,
    world: String,
}

impl Drop for MissingGeneratorGuard {
    fn drop(&mut self) {
        let world = &self.world;
        self.host
            .generator_failures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|f| f.world != *world);
    }
}

impl PluginHost {
    /// Lists the plugin generator `generator` (`<name>:<id>`) of the existing world
    /// `dimension` as failed because it is not there (its plugin did not load, or created
    /// none): the server loads the world's saved chunks but generates none. `what` says why it
    /// is missing; the failure is listed until the guard is dropped.
    pub fn missing_generator(
        &self,
        dimension: &str,
        generator: &str,
        what: String,
    ) -> MissingGeneratorGuard {
        let mut parts = generator.split(':');
        let host = parts.next().unwrap_or_default().to_owned();
        let plugin = parts
            .next()
            .filter(|p| !p.is_empty())
            .map_or_else(|| host.clone(), str::to_owned);
        self.inner
            .generator_failures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(GeneratorFailure {
                plugin,
                host,
                world: dimension.to_owned(),
                what,
            });
        MissingGeneratorGuard {
            host: Arc::clone(&self.inner),
            world: dimension.to_owned(),
        }
    }

    /// The plugin world generators that failed and whose worlds are still loaded, in the
    /// order they failed.
    pub fn generator_failures(&self) -> Vec<GeneratorFailure> {
        self.inner
            .generator_failures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// A chunk populator of a plugin ([`PopulatorSpec`]): runs on generated chunks
/// after a stage of the built-in generation. Thread-safe by the provider's contract.
pub struct PluginPopulator {
    plugin: Arc<Plugin>,
    spec: Shared<PopulatorSpec>,
}

impl std::fmt::Debug for PluginPopulator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginPopulator")
            .field("plugin", &self.plugin.id())
            .field("stage", &self.spec.stage)
            .finish_non_exhaustive()
    }
}

impl PluginHost {
    /// The chunk populators in registration order (call once at startup).
    pub fn chunk_populators(&self) -> Vec<PluginPopulator> {
        self.inner
            .populators
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter_map(|&(local, spec)| {
                Some(PluginPopulator {
                    plugin: self.inner.plugin(local)?,
                    spec,
                })
            })
            .collect()
    }
}

impl PluginPopulator {
    /// The stage it runs after ([`slots::gen_stage`]).
    pub fn stage(&self) -> u32 {
        self.spec.stage
    }

    /// The plugin's id.
    pub fn plugin(&self) -> &str {
        self.plugin.id()
    }

    /// Populates chunks: `chunks` holds per chunk its position (x, z) and its block state ids
    /// (`((y - min_y) * 16 + z) * 16 + x`), changed in place. Returns `false` when the plugin
    /// failed or is disabled (the chunks keep what it wrote before).
    pub fn populate(
        &self,
        world: &GeneratorWorld<'_>,
        chunks: &mut [([i32; 2], Vec<u32>)],
    ) -> bool {
        if chunks.is_empty() {
            return true;
        }
        // What it writes is not Vanilla's: a change for session recordings.
        self.plugin.writes.fetch_add(1, Ordering::Relaxed);
        let info = gen_world(world, &[]);
        let records: Vec<GenChunk> = chunks
            .iter_mut()
            .map(|([x, z], blocks)| GenChunk {
                size: abi::size_of::<GenChunk>(),
                x: *x,
                z: *z,
                radius: 0,
                min_y: world.min_y,
                height: world.height,
                blocks: ItemsMut {
                    ptr: blocks.as_mut_ptr(),
                    len: blocks.len(),
                },
                biomes: ItemsMut {
                    ptr: std::ptr::null_mut(),
                    len: 0,
                },
            })
            .collect();
        let spec = &self.spec;
        let s = self.plugin.call("a chunk populator", || {
            // SAFETY: the plugin's function and user data live as long as its library; the
            // records and arrays are valid for the call.
            unsafe { (spec.populate)(spec.user, &raw const info, Items::new(&records)) }
        });
        s == status::OK
    }
}

/// Whether `name` can name a generator: 1 to 64 letters, digits, `_`, `-` and `.`.
pub(crate) fn valid_generator_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}
