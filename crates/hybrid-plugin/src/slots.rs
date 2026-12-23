//! Providers for replaceable systems: chunk generators, populators, the permission provider
//! and the player data store. Register them in `load`; at most one plugin provides each slot.

use std::ffi::c_void;

use hybrid_abi::slots::{
    DensityFunctionSpec, DensityInstance, GenBlockEntity, GenCarverRule, GenChunk, GenDensity,
    GenFeatureRule, GenStepMask, GenWorld, GeneratorSpec, PlayerDataSpec, PlayerDataWorld,
    PopulatorSpec, density_axis, density_flag, generator_flag, player_record,
};
use hybrid_abi::{self as abi, BlockPos, Status, Uuid, status};

use crate::entry::guard;
use crate::error::Result;
use crate::raw;
use crate::text::str;

/// The world a generator or populator works for.
#[derive(Debug)]
pub struct GenWorldView<'a> {
    raw: &'a GenWorld,
}

impl<'a> GenWorldView<'a> {
    /// The dimension type (`minecraft:overworld`).
    pub fn dimension(&self) -> &'a str {
        // SAFETY: the host's string is valid during the call.
        unsafe { str(self.raw.dimension) }
    }

    /// The world's name.
    pub fn name(&self) -> &'a str {
        // SAFETY: as above.
        unsafe { str(self.raw.name) }
    }

    /// The id the world passes to the generator (`plugin:<name>:<id>`), e.g. a preset name;
    /// empty without one.
    pub fn generator_id(&self) -> &'a str {
        // SAFETY: as above.
        unsafe { str(self.raw.generator_id) }
    }

    /// The world seed.
    pub fn seed(&self) -> i64 {
        self.raw.seed
    }

    /// Lowest block Y.
    pub fn min_y(&self) -> i32 {
        self.raw.min_y
    }

    /// Height in blocks.
    pub fn height(&self) -> u32 {
        self.raw.height
    }

    /// The biomes by their numeric id (the index).
    pub fn biomes(&self) -> Vec<&'a str> {
        // SAFETY: the host's list is valid during the call.
        unsafe { crate::event::strs(self.raw.biomes) }
    }
}

/// A chunk (or a 3×3 area in the populate step) being generated.
#[derive(Debug)]
pub struct GenChunkView<'a> {
    raw: &'a GenChunk,
}

impl<'a> GenChunkView<'a> {
    /// Chunk X (the centre of an area).
    pub fn x(&self) -> i32 {
        self.raw.x
    }

    /// Chunk Z.
    pub fn z(&self) -> i32 {
        self.raw.z
    }

    /// Chunks around the centre the arrays cover.
    pub fn radius(&self) -> u32 {
        self.raw.radius
    }

    /// Lowest block Y.
    pub fn min_y(&self) -> i32 {
        self.raw.min_y
    }

    /// Height in blocks.
    pub fn height(&self) -> u32 {
        self.raw.height
    }

    /// The numeric block state ids (index `((y - min_y) * w + z) * w + x`, `w = 16 * (2r + 1)`).
    pub fn blocks(&mut self) -> &mut [u32] {
        self.parts().0
    }

    /// The numeric biome ids of the 4×4×4 cells.
    pub fn biomes(&mut self) -> &mut [u32] {
        self.parts().1
    }

    /// The block and biome arrays at once ([`Self::blocks`], [`Self::biomes`]).
    pub fn parts(&mut self) -> (&mut [u32], &mut [u32]) {
        // SAFETY: two distinct host arrays, valid and exclusive during the call.
        unsafe {
            (
                self.raw.blocks.as_mut_slice(),
                self.raw.biomes.as_mut_slice(),
            )
        }
    }

    /// The width of the arrays in blocks.
    pub fn width(&self) -> usize {
        16 * (2 * self.raw.radius as usize + 1)
    }

    /// The boxes of the structure pieces that reach the area in the populate step, also in
    /// chunks whose structures are placed later, and (`hybrid.slots` 1.13) the chunk in the
    /// terrain steps: blocks written there end up inside or under a structure. Empty in the
    /// biome step, without built-in structures and on hosts before `hybrid.slots` 1.12.
    pub fn structures(&self) -> &'a [abi::BlockBox] {
        if (self.raw.size as usize) < size_of::<GenChunk>() {
            return &[];
        }
        // SAFETY: the host's array is valid during the call.
        unsafe { self.raw.structures.as_slice() }
    }

    /// Marks blocks for post-processing when their chunk becomes full, as Vanilla's
    /// generation marks fluids and connecting blocks: a marked water or lava source flows, a
    /// marked fence, wall or vine takes its shape from its neighbours. `positions` are absolute;
    /// those outside the area and marks of a failed call are dropped. Not in the biome step.
    pub fn mark_post_processing(&self, positions: &[abi::BlockPos]) -> Result<()> {
        raw::slots::mark_post_processing(self.raw, positions)
    }

    /// Sets a block (coordinates relative to the area's lowest corner, `y` absolute).
    pub fn set(&mut self, x: usize, y: i32, z: usize, state: u32) {
        let w = self.width();
        let Ok(dy) = usize::try_from(y - self.raw.min_y) else {
            return;
        };
        if let Some(b) = self.blocks().get_mut((dy * w + z) * w + x) {
            *b = state;
        }
    }
}

/// An existing block entity of a populate area, read-only during the call.
#[derive(Debug)]
pub struct GenBlockEntityView<'a> {
    raw: &'a GenBlockEntity,
}

impl<'a> GenBlockEntityView<'a> {
    /// The index of its area in the call's chunks.
    pub fn area(&self) -> usize {
        self.raw.area as usize
    }

    /// Its absolute position.
    pub fn pos(&self) -> BlockPos {
        self.raw.pos
    }

    /// The block entity type key (`minecraft:chest`).
    pub fn kind(&self) -> &'a str {
        // SAFETY: the host's string is valid during the call.
        unsafe { str(self.raw.kind) }
    }

    /// Its data: uncompressed network NBT (a compound without a root name).
    pub fn nbt(&self) -> &'a [u8] {
        // SAFETY: the host's bytes are valid during the call.
        unsafe { self.raw.nbt.as_slice() }
    }
}

/// What a generator's populate step adds besides blocks: entities and block entities, and the
/// block entities its areas already hold. Valid only during the call.
#[derive(Debug)]
pub struct Population<'a> {
    existing: &'a [GenBlockEntity],
    sink: Option<&'a abi::ByteSink>,
    block_entities: bool,
}

impl<'a> Population<'a> {
    /// The block entities the areas hold; empty unless registered with
    /// [`Generator::existing_block_entities`].
    pub fn existing(&self) -> impl ExactSizeIterator<Item = GenBlockEntityView<'a>> + use<'a> {
        self.existing.iter().map(|raw| GenBlockEntityView { raw })
    }

    /// Adds an entity: SNBT with its `id` and an absolute `Pos` inside an area of the call
    /// (`{id:"minecraft:cow",Pos:[1.5d,64.0d,2.5d]}`). A record the server cannot place fails
    /// the world's generation. [`crate::ErrorCode::Unsupported`] unless registered with
    /// [`Generator::population`] on a server that has it.
    pub fn entity(&mut self, snbt: &str) -> Result<()> {
        self.write(snbt.as_bytes())
    }

    /// Adds a block entity to the area centred on chunk `cx`, `cz`: SNBT with its `id` and
    /// absolute integer `x`, `y`, `z` inside that area; the block there must have that block
    /// entity type when the step ends. [`crate::ErrorCode::Unsupported`] unless registered
    /// with [`Generator::block_entities`].
    pub fn block_entity(&mut self, cx: i32, cz: i32, snbt: &str) -> Result<()> {
        if !self.block_entities {
            return Err(crate::ErrorCode::Unsupported.into());
        }
        self.write(format!("{{cx:{cx},cz:{cz},block_entity:{snbt}}}").as_bytes())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        let Some(sink) = self.sink else {
            return Err(crate::ErrorCode::Unsupported.into());
        };
        // SAFETY: the host's sink is valid during the call and copies the bytes.
        unsafe { (sink.write)(sink.state, abi::Bytes::new(bytes)) };
        Ok(())
    }
}

/// A chunk generator instance for one world. The optional calls are made only for a generator
/// registered with their [`Generator`] option.
pub trait ChunkGenerator: Send + Sync + 'static {
    /// Which built-in steps run ([`abi::slots::gen_step`]) and which this generator does.
    fn steps(&self) -> GenStepMask;
    /// Runs one of its steps for chunks.
    fn step(&self, step: u32, chunks: &mut [GenChunkView<'_>]) -> Result<()>;
    /// Writes the biome ids ([`GenWorldView::biomes`]) its biome step gives at `cells` (the
    /// lowest corners of 4×4×4 cells) to `out`, which holds the world's default biome. The
    /// built-in structures, carvers and `/locate biome` of a generator with its own
    /// [`gen_step::BIOMES`](abi::slots::gen_step::BIOMES) ask it instead of the built-in
    /// biome source (Bukkit's custom biome source). Called from many threads at once; an error
    /// stops the world's generation. Needs [`Generator::biomes_at`].
    fn biomes_at(&self, cells: &[BlockPos], out: &mut [u32]) -> Result<()> {
        let _ = (cells, out);
        Ok(())
    }
    /// Its populate step on 3×3 areas: blocks through `chunks` as in [`Self::step`], entities
    /// and block entities through `population`. Without [`Generator::population`] (or on a
    /// server without it) `population` adds nothing. By default it runs
    /// `step(gen_step::POPULATE, chunks)`.
    fn populate(
        &self,
        chunks: &mut [GenChunkView<'_>],
        population: &mut Population<'_>,
    ) -> Result<()> {
        let _ = population;
        self.step(abi::slots::gen_step::POPULATE, chunks)
    }
    /// The named density functions of the built-in generator that density function types
    /// ([`density_function`]) replace in its built-in parts, as (target, type) pairs: the
    /// target a noise router field (`final_density`, `depth`, ...) or a
    /// `worldgen/density_function` key (`minecraft:overworld/offset`), the type
    /// `<plugin>:<name>`. Asked once after [`Self::steps`]; needs [`Generator::densities`] and
    /// built-in parts.
    fn densities(&self) -> Vec<(String, String)> {
        Vec::new()
    }
    /// How often the built-in features step places placed features compared to Vanilla, as
    /// (feature, scale) rules in order, a later rule overriding an earlier one: the feature a
    /// `worldgen/placed_feature` key (`minecraft:ore_diamond`) or `#` and a tag of them, the
    /// scale 0 (skip) to 64 (1 keeps Vanilla's, 0.5 places each with probability one half). An
    /// unknown key or tag or another scale stops the world from starting. Asked once after
    /// [`Self::steps`]; needs [`Generator::feature_rules`] and built-in `DECORATIONS`.
    fn feature_rules(&self) -> Vec<(String, f32)> {
        Vec::new()
    }
    /// The column a new world's spawn search starts at (only `x` and `z` count): the server
    /// searches its chunk first, then the chunks around it, for a column a player can spawn
    /// on. `None` (the default) searches from chunk 0, 0. Asked once, before the spawn of a
    /// new world is searched. Needs [`Generator::spawn`].
    fn spawn(&self) -> Option<BlockPos> {
        None
    }
    /// Feature rules whose scale changes from chunk to chunk, applied after
    /// [`Self::feature_rules`] in order: (feature, scale, factor) with the scale multiplied in
    /// each decorated chunk by the factor at that index (below 64) of
    /// [`Self::feature_factors`]. Asked once after [`Self::steps`]; needs
    /// [`Generator::feature_rules`] and built-in `DECORATIONS`.
    fn regional_feature_rules(&self) -> Vec<(String, f32, u32)> {
        Vec::new()
    }
    /// How often the built-in carvers step starts carvers compared to Vanilla, as (carver,
    /// scale, factor) rules in order, a later rule overriding an earlier one: the carver a
    /// `worldgen/carver` key (`minecraft:cave`, `minecraft:canyon`) or `#` and a tag of them,
    /// the scale 0 (never) to 64 times Vanilla's start probability (1 keeps Vanilla's carving
    /// block for block), and with a factor index (below 64) the scale multiplied by that factor
    /// of [`Self::feature_factors`] for the chunk a carver starts in, so its whole tunnel
    /// follows it. An unknown key or tag or another scale stops the world from starting. Asked
    /// once after [`Self::steps`]; needs [`Generator::carver_rules`] and built-in `CAVES`.
    fn carver_rules(&self) -> Vec<(String, f32, Option<u32>)> {
        Vec::new()
    }
    /// Writes the factors of [`Self::regional_feature_rules`] for decorating the chunk at
    /// (`chunk_x`, `chunk_z`) to `out` (one per factor index, prefilled with 1), and those of
    /// [`Self::carver_rules`] for the chunk carvers start in. Each factor must be a pure function
    /// of the chunk. Called from many world generation threads at once; an error stops the
    /// world's generation.
    fn feature_factors(&self, chunk_x: i32, chunk_z: i32, out: &mut [f32]) -> Result<()> {
        let _ = (chunk_x, chunk_z, out);
        Ok(())
    }
}

type Create = dyn Fn(&GenWorldView<'_>) -> Result<Box<dyn ChunkGenerator>> + Send + Sync;

/// The `user` of a registered generator.
struct Factory {
    create: Box<Create>,
    block_entities: bool,
}

/// A generator instance as the host holds it.
struct Instance {
    generator: Box<dyn ChunkGenerator>,
    block_entities: bool,
}

/// Provides a named chunk generator (worlds choose it by name); `replace` also makes it the
/// generator of worlds without one. `create` makes one instance per world. Short for
/// [`Generator::named`] with [`Generator::replace`].
pub fn generator(
    name: &str,
    replace: bool,
    create: impl Fn(&GenWorldView<'_>) -> Result<Box<dyn ChunkGenerator>> + Send + Sync + 'static,
) -> Result<()> {
    let generator = Generator::named(name);
    if replace {
        generator.replace()
    } else {
        generator
    }
    .register(create)
}

/// The registration of a chunk generator: its name and the optional calls its
/// [`ChunkGenerator`] answers.
///
/// ```ignore
/// slots::Generator::named("lands").biomes_at().population().register(|world| make(world))?;
/// ```
#[derive(Clone, Copy, Debug)]
#[must_use]
pub struct Generator<'a> {
    name: &'a str,
    flags: u32,
    biomes: bool,
    population: bool,
    existing: bool,
    densities: bool,
    feature_rules: bool,
    spawn: bool,
    carver_rules: bool,
}

impl<'a> Generator<'a> {
    /// A generator worlds choose with `generator = "plugin:<name>[:<id>]"`.
    pub fn named(name: &'a str) -> Self {
        Generator {
            name,
            flags: 0,
            biomes: false,
            population: false,
            existing: false,
            densities: false,
            feature_rules: false,
            spawn: false,
            carver_rules: false,
        }
    }

    /// Also the generator of worlds that choose none (declare
    /// `provides = ["chunk-generator"]`).
    pub fn replace(mut self) -> Self {
        self.flags |= generator_flag::REPLACE;
        self
    }

    /// The built-in parts ask [`ChunkGenerator::biomes_at`] for its biomes.
    pub fn biomes_at(mut self) -> Self {
        self.biomes = true;
        self
    }

    /// [`ChunkGenerator::populate`] adds entities ([`Population::entity`]).
    pub fn population(mut self) -> Self {
        self.population = true;
        self
    }

    /// [`ChunkGenerator::populate`] also adds block entities ([`Population::block_entity`]).
    pub fn block_entities(mut self) -> Self {
        self.flags |= generator_flag::BLOCK_ENTITIES;
        self.population()
    }

    /// [`ChunkGenerator::populate`] also reads the block entities its areas hold
    /// ([`Population::existing`]); the server then copies them out for every call.
    pub fn existing_block_entities(mut self) -> Self {
        self.existing = true;
        self.population()
    }

    /// The built-in parts sample the density functions [`ChunkGenerator::densities`] names.
    pub fn densities(mut self) -> Self {
        self.densities = true;
        self
    }

    /// The built-in features step places features by [`ChunkGenerator::feature_rules`] and
    /// [`ChunkGenerator::regional_feature_rules`].
    pub fn feature_rules(mut self) -> Self {
        self.feature_rules = true;
        self
    }

    /// The built-in carvers step starts carvers by [`ChunkGenerator::carver_rules`].
    pub fn carver_rules(mut self) -> Self {
        self.carver_rules = true;
        self
    }

    /// The spawn search of a new world starts where [`ChunkGenerator::spawn`] says.
    pub fn spawn(mut self) -> Self {
        self.spawn = true;
        self
    }

    /// Registers it (`load` only); `create` makes one instance per world.
    pub fn register(
        self,
        create: impl Fn(&GenWorldView<'_>) -> Result<Box<dyn ChunkGenerator>> + Send + Sync + 'static,
    ) -> Result<()> {
        let user = Box::into_raw(Box::new(Factory {
            create: Box::new(create),
            block_entities: self.flags & generator_flag::BLOCK_ENTITIES != 0,
        }));
        raw::slots::generator(&self.spec(user.cast()))
    }

    /// The ABI record with the trampolines into a [`Factory`] at `user`.
    fn spec(&self, user: *mut c_void) -> GeneratorSpec {
        GeneratorSpec {
            size: hybrid_abi::size_of::<GeneratorSpec>(),
            name: abi::Str::new(self.name),
            flags: self.flags,
            user,
            create: create_fn,
            destroy,
            steps,
            run_step,
            biomes: self
                .biomes
                .then_some(biomes as abi::slots::GeneratorBiomesFn),
            populate: (self.population && !self.existing)
                .then_some(populate as abi::slots::GeneratorPopulateFn),
            populate_with_data: self
                .existing
                .then_some(populate_with_data as abi::slots::GeneratorPopulateDataFn),
            densities: self
                .densities
                .then_some(densities as abi::slots::GeneratorDensitiesFn),
            features: self
                .feature_rules
                .then_some(feature_rules as abi::slots::GeneratorFeaturesFn),
            spawn: self
                .spawn
                .then_some(spawn_origin as abi::slots::GeneratorSpawnFn),
            feature_factors: (self.feature_rules || self.carver_rules)
                .then_some(feature_factors as abi::slots::GeneratorFeatureFactorsFn),
            carvers: self
                .carver_rules
                .then_some(carver_rules as abi::slots::GeneratorCarversFn),
        }
    }
}

unsafe extern "C" fn create_fn(
    user: *mut c_void,
    world: *const GenWorld,
    instance: *mut *mut c_void,
) -> Status {
    guard(|| {
        // SAFETY: `user` is the factory; the records are valid for the call.
        let (f, world, instance) =
            unsafe { (&*user.cast::<Factory>(), world.as_ref(), instance.as_mut()) };
        let (Some(world), Some(instance)) = (world, instance) else {
            return status::INVALID_ARGUMENT;
        };
        match (f.create)(&GenWorldView { raw: world }) {
            Ok(generator) => {
                *instance = Box::into_raw(Box::new(Instance {
                    generator,
                    block_entities: f.block_entities,
                }))
                .cast();
                status::OK
            }
            Err(e) => {
                raw::log(
                    abi::log_level::ERROR,
                    &format!("creating a generator failed: {e}"),
                );
                e.status()
            }
        }
    })
}

unsafe extern "C" fn destroy(instance: *mut c_void) {
    if !instance.is_null() {
        // SAFETY: `instance` is a boxed instance made by `create_fn`.
        drop(unsafe { Box::from_raw(instance.cast::<Instance>()) });
    }
}

unsafe extern "C" fn steps(instance: *mut c_void, out: *mut GenStepMask) -> Status {
    guard(|| {
        // SAFETY: `instance` is a boxed instance; `out` is valid for the call.
        let (i, out) = unsafe { (&*instance.cast::<Instance>(), out.as_mut()) };
        let Some(out) = out else {
            return status::INVALID_ARGUMENT;
        };
        *out = i.generator.steps();
        status::OK
    })
}

/// Hosts before 1.3 and generators without population populate through here.
unsafe extern "C" fn run_step(
    instance: *mut c_void,
    step: u32,
    chunks: abi::Items<GenChunk>,
) -> Status {
    guard(|| {
        // SAFETY: `instance` is a boxed instance; the chunks are valid for the call.
        let (i, chunks) = unsafe { (&*instance.cast::<Instance>(), chunks.as_slice()) };
        let mut views: Vec<GenChunkView<'_>> =
            chunks.iter().map(|raw| GenChunkView { raw }).collect();
        let result = if step == abi::slots::gen_step::POPULATE {
            i.populate(&mut views, &[], None)
        } else {
            i.generator.step(step, &mut views)
        };
        match result {
            Ok(()) => status::OK,
            Err(e) => e.status(),
        }
    })
}

unsafe extern "C" fn biomes(
    instance: *mut c_void,
    positions: abi::Items<BlockPos>,
    out: abi::ItemsMut<u32>,
) -> Status {
    guard(|| {
        // SAFETY: `instance` is a boxed instance; the arrays are valid for the call.
        let (i, positions, out) = unsafe {
            (
                &*instance.cast::<Instance>(),
                positions.as_slice(),
                out.as_mut_slice(),
            )
        };
        let len = positions.len().min(out.len());
        match i.generator.biomes_at(&positions[..len], &mut out[..len]) {
            Ok(()) => status::OK,
            Err(e) => e.status(),
        }
    })
}

unsafe extern "C" fn densities(
    instance: *mut c_void,
    out: *const abi::ListSink<GenDensity>,
) -> Status {
    guard(|| {
        // SAFETY: `instance` is a boxed instance; the sink is valid for the call.
        let (i, out) = unsafe { (&*instance.cast::<Instance>(), out.as_ref()) };
        let Some(out) = out else {
            return status::INVALID_ARGUMENT;
        };
        for (target, function) in i.generator.densities() {
            let record = GenDensity {
                size: abi::size_of::<GenDensity>(),
                target: abi::Str::new(&target),
                function: abi::Str::new(&function),
            };
            // SAFETY: the host's sink is valid for the call and copies the record.
            unsafe { (out.push)(out.state, &raw const record) };
        }
        status::OK
    })
}

unsafe extern "C" fn feature_rules(
    instance: *mut c_void,
    out: *const abi::ListSink<GenFeatureRule>,
) -> Status {
    guard(|| {
        // SAFETY: `instance` is a boxed instance; the sink is valid for the call.
        let (i, out) = unsafe { (&*instance.cast::<Instance>(), out.as_ref()) };
        let Some(out) = out else {
            return status::INVALID_ARGUMENT;
        };
        let fixed = i.generator.feature_rules().into_iter();
        let regional = i.generator.regional_feature_rules().into_iter();
        let rules = fixed
            .map(|(feature, scale)| (feature, scale, 0))
            .chain(regional.map(|(feature, scale, i)| (feature, scale, i.saturating_add(1))));
        for (feature, scale, factor) in rules {
            let record = GenFeatureRule {
                size: abi::size_of::<GenFeatureRule>(),
                feature: abi::Str::new(&feature),
                scale,
                factor,
            };
            // SAFETY: the host's sink is valid for the call and copies the record.
            unsafe { (out.push)(out.state, &raw const record) };
        }
        status::OK
    })
}

unsafe extern "C" fn carver_rules(
    instance: *mut c_void,
    out: *const abi::ListSink<GenCarverRule>,
) -> Status {
    guard(|| {
        // SAFETY: `instance` is a boxed instance; the sink is valid for the call.
        let (i, out) = unsafe { (&*instance.cast::<Instance>(), out.as_ref()) };
        let Some(out) = out else {
            return status::INVALID_ARGUMENT;
        };
        for (carver, scale, factor) in i.generator.carver_rules() {
            let record = GenCarverRule {
                size: abi::size_of::<GenCarverRule>(),
                carver: abi::Str::new(&carver),
                scale,
                factor: factor.map_or(0, |i| i.saturating_add(1)),
            };
            // SAFETY: the host's sink is valid for the call and copies the record.
            unsafe { (out.push)(out.state, &raw const record) };
        }
        status::OK
    })
}

unsafe extern "C" fn spawn_origin(instance: *mut c_void, out: *mut BlockPos) -> Status {
    guard(|| {
        // SAFETY: `instance` is a boxed instance; `out` is valid for the call.
        let (i, out) = unsafe { (&*instance.cast::<Instance>(), out.as_mut()) };
        let Some(out) = out else {
            return status::INVALID_ARGUMENT;
        };
        match i.generator.spawn() {
            Some(pos) => {
                *out = pos;
                status::OK
            }
            None => status::NOT_FOUND,
        }
    })
}

unsafe extern "C" fn feature_factors(
    instance: *mut c_void,
    chunk_x: i32,
    chunk_z: i32,
    out: abi::ItemsMut<f32>,
) -> Status {
    guard(|| {
        // SAFETY: `instance` is a boxed instance; the array is valid for the call.
        let (i, out) = unsafe { (&*instance.cast::<Instance>(), out.as_mut_slice()) };
        match i.generator.feature_factors(chunk_x, chunk_z, out) {
            Ok(()) => status::OK,
            Err(e) => e.status(),
        }
    })
}

unsafe extern "C" fn populate(
    instance: *mut c_void,
    chunks: abi::Items<GenChunk>,
    entities: *const abi::ByteSink,
) -> Status {
    // SAFETY: the host's arguments, passed on unchanged.
    unsafe { populate_with_data(instance, chunks, abi::Items::EMPTY, entities) }
}

unsafe extern "C" fn populate_with_data(
    instance: *mut c_void,
    chunks: abi::Items<GenChunk>,
    blocks: abi::Items<GenBlockEntity>,
    entities: *const abi::ByteSink,
) -> Status {
    guard(|| {
        // SAFETY: `instance` is a boxed instance; the records and the sink are valid for the
        // call.
        let (i, chunks, blocks, sink) = unsafe {
            (
                &*instance.cast::<Instance>(),
                chunks.as_slice(),
                blocks.as_slice(),
                entities.as_ref(),
            )
        };
        let mut views: Vec<GenChunkView<'_>> =
            chunks.iter().map(|raw| GenChunkView { raw }).collect();
        match i.populate(&mut views, blocks, sink) {
            Ok(()) => status::OK,
            Err(e) => e.status(),
        }
    })
}

impl Instance {
    fn populate(
        &self,
        chunks: &mut [GenChunkView<'_>],
        existing: &[GenBlockEntity],
        sink: Option<&abi::ByteSink>,
    ) -> Result<()> {
        let mut population = Population {
            existing,
            sink,
            block_entities: self.block_entities && sink.is_some(),
        };
        self.generator.populate(chunks, &mut population)
    }
}

/// The points a density function is sampled at: `count` points per axis (X, Y, Z) from the
/// block `min` in steps of `step` blocks. Values are in the order Y fastest, then X, then Z
/// ([`Self::index`], [`Self::positions`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DensityGrid {
    /// The first point.
    pub min: [i32; 3],
    /// Blocks between points per axis (positive).
    pub step: [i32; 3],
    /// Points per axis (positive).
    pub count: [u32; 3],
}

impl DensityGrid {
    /// The number of points.
    pub fn len(&self) -> usize {
        self.count.iter().map(|&c| c as usize).product()
    }

    /// Whether it has no points.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The index of point (`x`, `y`, `z`) (counted from the first) in the values.
    pub fn index(&self, x: u32, y: u32, z: u32) -> usize {
        let [cx, cy, _] = self.count.map(|c| c as usize);
        (z as usize * cx + x as usize) * cy + y as usize
    }

    /// The block positions of the points, in the order of the values.
    pub fn positions(&self) -> impl Iterator<Item = BlockPos> + use<> {
        let grid = *self;
        let [cx, cy, cz] = grid.count;
        (0..cz).flat_map(move |z| {
            (0..cx).flat_map(move |x| {
                (0..cy).map(move |y| BlockPos {
                    x: grid.coordinate(0, x),
                    y: grid.coordinate(1, y),
                    z: grid.coordinate(2, z),
                })
            })
        })
    }

    #[allow(
        clippy::cast_possible_wrap,
        reason = "the host's grids lie inside the world, whose coordinates fit an i32"
    )]
    fn coordinate(&self, axis: usize, i: u32) -> i32 {
        self.min[axis].wrapping_add(self.step[axis].wrapping_mul(i as i32))
    }
}

/// The instance of a density function type for one world ([`density_function`]).
pub trait DensityFunction: Send + Sync + 'static {
    /// Writes its values at the points of `grid` to `out` (`grid.len()` entries, in the grid's
    /// order). Each value must be a pure function of the position and lie within the bounds
    /// of its [`Density`]. A density that wraps ([`Density::wrapping`]) finds the values of
    /// the function it replaces in `out` and writes its own in their place. Called from many
    /// world generation threads at once; an error stops the world's generation.
    fn sample(&self, grid: &DensityGrid, out: &mut [f32]) -> Result<()>;
}

/// A density function instance with what the built-in generator needs to know of it.
pub struct Density {
    /// Computes the values.
    pub function: Box<dyn DensityFunction>,
    /// The least value it can have (finite).
    pub min: f32,
    /// The greatest value it can have (finite). The built-in generator skips sampling where
    /// the bounds show a result cannot change: tight bounds make generation faster.
    pub max: f32,
    /// The axes its value depends on ([`density_axis`] bits): along the others it is sampled
    /// once per column or plane.
    pub axes: u32,
    /// Whether it wraps the function it replaces ([`Self::wrapping`]).
    pub wraps: bool,
    /// Identifies the settings its values depend on ([`Self::keyed`]); 0: not told.
    pub key: u64,
}

impl std::fmt::Debug for Density {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Density")
            .field("min", &self.min)
            .field("max", &self.max)
            .field("axes", &self.axes)
            .field("wraps", &self.wraps)
            .finish_non_exhaustive()
    }
}

impl Density {
    /// `function` with values in [`min`, `max`] that depend on every axis.
    pub fn new(function: impl DensityFunction, min: f32, max: f32) -> Self {
        Density {
            function: Box::new(function),
            min,
            max,
            axes: density_axis::X | density_axis::Y | density_axis::Z,
            wraps: false,
            key: 0,
        }
    }

    /// Its value does not depend on Y (a height or a climate value): sampled once per column.
    #[must_use]
    pub fn columns(mut self) -> Self {
        self.axes &= !density_axis::Y;
        self
    }

    /// Names everything its values depend on besides the plugin's own library and the world
    /// (seed, name, generator id, height, biomes): the text of the configuration in effect, of
    /// other files it reads; empty when there is nothing else. The server then keeps what it
    /// searches with the density functions of a world (the stronghold positions) for the next
    /// start, if each of them is keyed; a change of the library or of `settings` searches again.
    /// Leaving something out keeps wrong positions.
    #[must_use]
    pub fn keyed(mut self, settings: impl AsRef<[u8]>) -> Self {
        // FNV-1a: stable across versions of the SDK and Rust. 0 would mean no key.
        self.key = settings
            .as_ref()
            .iter()
            .fold(0xcbf2_9ce4_8422_2325, |hash: u64, &byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            })
            .max(1);
        self
    }

    /// It wraps the named density function it replaces ([`density_flag::WRAP`]): `sample` finds
    /// that function's values in `out` and writes its own in their place, for example the
    /// minimum of the value and its own to carve. `min` and `max` then bound only the values
    /// it writes in place of its input: the built-in generator widens them by the replaced
    /// function's bounds, and adds that function's axes to [`Self::axes`].
    #[must_use]
    pub fn wrapping(mut self) -> Self {
        self.wraps = true;
        self
    }
}

type CreateDensity = dyn Fn(&GenWorldView<'_>) -> Result<Density> + Send + Sync;

/// Registers the density function type `<plugin>:<name>` (`load` only; `name` lowercase
/// letters, digits, `_`, `-`, `.`, `/`), which generators name in
/// [`ChunkGenerator::densities`]. `create` makes one instance per world that uses it.
pub fn density_function(
    name: &str,
    create: impl Fn(&GenWorldView<'_>) -> Result<Density> + Send + Sync + 'static,
) -> Result<()> {
    unsafe extern "C" fn create_density(
        user: *mut c_void,
        world: *const GenWorld,
        out: *mut DensityInstance,
    ) -> Status {
        guard(|| {
            // SAFETY: `user` is the factory; the records are valid for the call.
            let (f, world, out) = unsafe {
                (
                    &*user.cast::<Box<CreateDensity>>(),
                    world.as_ref(),
                    out.as_mut(),
                )
            };
            let (Some(world), Some(out)) = (world, out) else {
                return status::INVALID_ARGUMENT;
            };
            match f(&GenWorldView { raw: world }) {
                // Hosts before `hybrid.slots` 1.13 cannot wrap.
                Ok(density)
                    if density.wraps
                        && (out.size as usize) < std::mem::offset_of!(DensityInstance, key) =>
                {
                    raw::log(
                        abi::log_level::ERROR,
                        "the server cannot wrap density functions (hybrid.slots 1.13)",
                    );
                    status::UNSUPPORTED
                }
                Ok(density) => {
                    out.min = density.min;
                    out.max = density.max;
                    out.axes = density.axes;
                    if density.wraps {
                        out.flags |= density_flag::WRAP;
                    }
                    // Hosts before `hybrid.slots` 1.14 keep nothing.
                    if out.size as usize >= size_of::<DensityInstance>() {
                        out.key = density.key;
                    }
                    out.instance = Box::into_raw(Box::new(density.function)).cast();
                    status::OK
                }
                Err(e) => {
                    raw::log(
                        abi::log_level::ERROR,
                        &format!("creating a density function failed: {e}"),
                    );
                    e.status()
                }
            }
        })
    }
    unsafe extern "C" fn destroy_density(instance: *mut c_void) {
        if !instance.is_null() {
            // SAFETY: `instance` is a boxed function made by `create_density`.
            drop(unsafe { Box::from_raw(instance.cast::<Box<dyn DensityFunction>>()) });
        }
    }
    unsafe extern "C" fn sample_density(
        instance: *mut c_void,
        grid: *const abi::slots::DensityGrid,
        out: abi::ItemsMut<f32>,
    ) -> Status {
        guard(|| {
            // SAFETY: `instance` is a boxed function; the grid and the array are valid for the
            // call.
            let (f, grid, out) = unsafe {
                (
                    &*instance.cast::<Box<dyn DensityFunction>>(),
                    grid.as_ref(),
                    out.as_mut_slice(),
                )
            };
            let Some(grid) =
                grid.filter(|g| g.size as usize >= size_of::<abi::slots::DensityGrid>())
            else {
                return status::INVALID_ARGUMENT;
            };
            let grid = DensityGrid {
                min: [grid.min_x, grid.min_y, grid.min_z],
                step: [grid.step_x, grid.step_y, grid.step_z],
                count: [grid.count_x, grid.count_y, grid.count_z],
            };
            if grid.len() != out.len() {
                return status::INVALID_ARGUMENT;
            }
            match f.sample(&grid, out) {
                Ok(()) => status::OK,
                Err(e) => e.status(),
            }
        })
    }
    let user: *mut Box<CreateDensity> = Box::into_raw(Box::new(Box::new(create)));
    let spec = DensityFunctionSpec {
        size: hybrid_abi::size_of::<DensityFunctionSpec>(),
        name: abi::Str::new(name),
        user: user.cast(),
        create: create_density,
        destroy: destroy_density,
        sample: sample_density,
    };
    raw::slots::density_function(&spec)
}

type Populate = dyn Fn(&GenWorldView<'_>, &mut [GenChunkView<'_>]) -> Result<()> + Send + Sync;

/// Provides a populator that runs after a stage of every world's generation
/// ([`abi::slots::gen_stage`]).
pub fn populator(
    stage: u32,
    f: impl Fn(&GenWorldView<'_>, &mut [GenChunkView<'_>]) -> Result<()> + Send + Sync + 'static,
) -> Result<()> {
    unsafe extern "C" fn populate(
        user: *mut c_void,
        world: *const GenWorld,
        chunks: abi::Items<GenChunk>,
    ) -> Status {
        guard(|| {
            // SAFETY: `user` is the populator; the records are valid for the call.
            let (f, world, chunks) = unsafe {
                (
                    &*user.cast::<Box<Populate>>(),
                    world.as_ref(),
                    chunks.as_slice(),
                )
            };
            let Some(world) = world else {
                return status::INVALID_ARGUMENT;
            };
            let mut views: Vec<GenChunkView<'_>> =
                chunks.iter().map(|raw| GenChunkView { raw }).collect();
            match f(&GenWorldView { raw: world }, &mut views) {
                Ok(()) => status::OK,
                Err(e) => e.status(),
            }
        })
    }
    let user: *mut Box<Populate> = Box::into_raw(Box::new(Box::new(f)));
    let spec = PopulatorSpec {
        size: hybrid_abi::size_of::<PopulatorSpec>(),
        stage,
        user: user.cast(),
        populate,
    };
    raw::slots::populator(&spec)
}

/// A permission provider's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    /// Granted.
    Allow,
    /// Refused.
    Deny,
    /// The node's default decides.
    Undefined,
}

type Provider = dyn Fn(Uuid, &str) -> Permission + Send + Sync;

/// Becomes the server's permission provider.
pub fn permission_provider(
    f: impl Fn(Uuid, &str) -> Permission + Send + Sync + 'static,
) -> Result<()> {
    unsafe extern "C" fn provide(
        user: *mut c_void,
        player: Uuid,
        node: abi::Str,
        out: *mut u32,
    ) -> Status {
        guard(|| {
            // SAFETY: `user` is the provider; the node and `out` are valid for the call.
            let (f, node, out) =
                unsafe { (&*user.cast::<Box<Provider>>(), str(node), out.as_mut()) };
            let Some(out) = out else {
                return status::INVALID_ARGUMENT;
            };
            *out = match f(player, node) {
                Permission::Allow => abi::commands::permission::ALLOW,
                Permission::Deny => abi::commands::permission::DENY,
                Permission::Undefined => abi::commands::permission::UNDEFINED,
            };
            status::OK
        })
    }
    let user: *mut Box<Provider> = Box::into_raw(Box::new(Box::new(f)));
    // SAFETY: the provider box is never freed: providers live as long as the process.
    let user = unsafe { raw::RawPtr::new(user.cast_const().cast()) };
    raw::slots::permissions(provide, user)
}

/// The records of a player in a player data store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerRecord {
    /// Its data: named NBT (uncompressed) in Vanilla's player file layout.
    Data,
    /// Its statistics: UTF-8 JSON.
    Stats,
    /// Its advancements: UTF-8 JSON.
    Advancements,
}

/// The world whose players a [`PlayerDataStore`] keeps.
#[derive(Debug)]
pub struct PlayerDataWorldView<'a> {
    raw: &'a PlayerDataWorld,
}

impl<'a> PlayerDataWorldView<'a> {
    /// `level-name`.
    pub fn name(&self) -> &'a str {
        // SAFETY: the host's string is valid during the call.
        unsafe { str(self.raw.name) }
    }

    /// The world's folder.
    pub fn dir(&self) -> &'a str {
        // SAFETY: as above.
        unsafe { str(self.raw.dir) }
    }
}

/// Where the server keeps its players' records instead of the world's files. Reads come from
/// any thread, also while a write runs; writes come one after another in the server's order
/// from one thread that is never a tick's. `Ok(None)` is "no such record"; every failure is an
/// `Err` (the player's join is then refused and nothing is written over the record). Joins
/// wait for `read`: answer fast or from a cache.
pub trait PlayerDataStore: Send + Sync + 'static {
    /// Opens the store, once at startup before any other call.
    fn open(&self, world: &PlayerDataWorldView<'_>) -> Result<()>;
    /// A record of `player`.
    fn read(&self, player: Uuid, record: PlayerRecord) -> Result<Option<Vec<u8>>>;
    /// Replaces a record of `player`.
    fn write(&self, player: Uuid, record: PlayerRecord, data: &[u8]) -> Result<()>;
    /// The players with a [`PlayerRecord::Data`] record.
    fn known(&self) -> Result<Vec<Uuid>>;
    /// The server stops: after the last write (and after the plugin's `disable`).
    fn close(&self) {}
}

fn player_record(record: u32) -> Option<PlayerRecord> {
    match record {
        player_record::DATA => Some(PlayerRecord::Data),
        player_record::STATS => Some(PlayerRecord::Stats),
        player_record::ADVANCEMENTS => Some(PlayerRecord::Advancements),
        _ => None,
    }
}

/// Becomes the server's player data store (declare `provides = ["player-data"]`).
pub fn player_data(store: impl PlayerDataStore) -> Result<()> {
    type Store = Box<dyn PlayerDataStore>;
    unsafe extern "C" fn open(user: *mut c_void, world: *const PlayerDataWorld) -> Status {
        guard(|| {
            // SAFETY: `user` is the store; the record is valid for the call.
            let (store, world) = unsafe { (&*user.cast::<Store>(), world.as_ref()) };
            let Some(raw) = world else {
                return status::INVALID_ARGUMENT;
            };
            match store.open(&PlayerDataWorldView { raw }) {
                Ok(()) => status::OK,
                Err(e) => {
                    raw::log(
                        abi::log_level::ERROR,
                        &format!("opening the player data store failed: {e}"),
                    );
                    e.status()
                }
            }
        })
    }
    unsafe extern "C" fn read(
        user: *mut c_void,
        player: Uuid,
        record: u32,
        out: *const abi::ByteSink,
    ) -> Status {
        guard(|| {
            // SAFETY: `user` is the store; the sink is valid for the call.
            let (store, out) = unsafe { (&*user.cast::<Store>(), out.as_ref()) };
            let (Some(out), Some(record)) = (out, player_record(record)) else {
                return status::UNSUPPORTED;
            };
            match store.read(player, record) {
                Ok(Some(bytes)) => {
                    // SAFETY: the sink's function takes its own state and the bytes for the
                    // call.
                    unsafe { (out.write)(out.state, abi::Bytes::new(&bytes)) };
                    status::OK
                }
                Ok(None) => status::OK,
                Err(e) => e.status(),
            }
        })
    }
    unsafe extern "C" fn write(
        user: *mut c_void,
        player: Uuid,
        record: u32,
        data: abi::Bytes,
    ) -> Status {
        guard(|| {
            // SAFETY: `user` is the store; the bytes are valid for the call.
            let (store, data) = unsafe { (&*user.cast::<Store>(), data.as_slice()) };
            let Some(record) = player_record(record) else {
                return status::UNSUPPORTED;
            };
            match store.write(player, record, data) {
                Ok(()) => status::OK,
                Err(e) => e.status(),
            }
        })
    }
    unsafe extern "C" fn known(user: *mut c_void, out: *const abi::ListSink<Uuid>) -> Status {
        guard(|| {
            // SAFETY: `user` is the store; the sink is valid for the call.
            let (store, out) = unsafe { (&*user.cast::<Store>(), out.as_ref()) };
            let Some(out) = out else {
                return status::INVALID_ARGUMENT;
            };
            match store.known() {
                Ok(players) => {
                    for player in players {
                        // SAFETY: the host's sink is valid for the call and copies the record.
                        unsafe { (out.push)(out.state, &raw const player) };
                    }
                    status::OK
                }
                Err(e) => e.status(),
            }
        })
    }
    unsafe extern "C" fn close(user: *mut c_void) {
        let _ = guard(|| {
            // SAFETY: `user` is the store.
            unsafe { &*user.cast::<Store>() }.close();
            status::OK
        });
    }
    let user: *mut Store = Box::into_raw(Box::new(Box::new(store)));
    let spec = PlayerDataSpec {
        size: hybrid_abi::size_of::<PlayerDataSpec>(),
        user: user.cast(),
        open,
        read,
        write,
        known,
        close: Some(close),
    };
    raw::slots::player_data(&spec)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test: a failed step fails it")]

    use abi::slots::{GeneratorPopulateDataFn, gen_step};
    use abi::{Bytes, Items, ItemsMut, Str};

    use super::*;

    /// Biome 1 below Y 0, 0 above; populates one block, a cow and a chest.
    struct Lands;

    impl ChunkGenerator for Lands {
        fn steps(&self) -> GenStepMask {
            GenStepMask {
                size: hybrid_abi::size_of::<GenStepMask>(),
                built_in: gen_step::STRUCTURES,
                plugin: gen_step::BIOMES,
            }
        }

        fn step(&self, _step: u32, _chunks: &mut [GenChunkView<'_>]) -> Result<()> {
            Ok(())
        }

        fn biomes_at(&self, cells: &[BlockPos], out: &mut [u32]) -> Result<()> {
            for (cell, biome) in cells.iter().zip(out) {
                *biome = u32::from(cell.y < 0);
            }
            Ok(())
        }

        fn populate(
            &self,
            chunks: &mut [GenChunkView<'_>],
            population: &mut Population<'_>,
        ) -> Result<()> {
            let kinds: Vec<&str> = population.existing().map(|b| b.kind()).collect();
            assert_eq!(kinds, ["minecraft:furnace"]);
            let (blocks, biomes) = chunks[0].parts();
            blocks[0] = biomes[0] + 7;
            population.entity("{id:\"minecraft:cow\"}")?;
            population.block_entity(chunks[0].x(), chunks[0].z(), "{id:\"minecraft:chest\"}")
        }

        fn spawn(&self) -> Option<BlockPos> {
            Some(BlockPos {
                x: 900,
                y: 70,
                z: -40,
            })
        }
    }

    /// The optional calls are offered only when chosen, and reach the trait's methods.
    #[test]
    fn options_offer_the_biome_lookup_and_population() {
        let plain = Generator::named("lands").spec(std::ptr::null_mut());
        assert!(plain.biomes.is_none() && plain.populate.is_none());
        assert!(plain.populate_with_data.is_none() && plain.spawn.is_none() && plain.flags == 0);
        let entities = Generator::named("lands")
            .population()
            .spec(std::ptr::null_mut());
        assert!(entities.populate.is_some() && entities.populate_with_data.is_none());

        let factory = Box::into_raw(Box::new(Factory {
            create: Box::new(|world| {
                assert_eq!((world.name(), world.generator_id()), ("world", "calm"));
                Ok(Box::new(Lands) as Box<dyn ChunkGenerator>)
            }),
            block_entities: true,
        }));
        let spec = Generator::named("lands")
            .replace()
            .biomes_at()
            .block_entities()
            .existing_block_entities()
            .spawn()
            .spec(factory.cast());
        assert_eq!(
            spec.flags,
            generator_flag::REPLACE | generator_flag::BLOCK_ENTITIES
        );
        assert!(spec.populate.is_none());
        let world = GenWorld {
            size: hybrid_abi::size_of::<GenWorld>(),
            dimension: Str::new("minecraft:overworld"),
            min_y: -64,
            height: 384,
            seed: 1,
            name: Str::new("world"),
            generator_id: Str::new("calm"),
            biomes: Items::EMPTY,
            uid: Uuid::NIL,
        };
        let mut instance = std::ptr::null_mut();
        // SAFETY: the records live for the calls; `instance` is destroyed at the end.
        unsafe {
            assert_eq!(
                (spec.create)(spec.user, &raw const world, &raw mut instance),
                status::OK
            );
            let cells = [
                BlockPos { x: 0, y: -8, z: 0 },
                BlockPos { x: 4, y: 8, z: 0 },
            ];
            let mut out = [9_u32; 2];
            let out_view = ItemsMut {
                ptr: out.as_mut_ptr(),
                len: out.len(),
            };
            let s = spec.biomes.unwrap()(instance, Items::new(&cells), out_view);
            assert_eq!((s, out), (status::OK, [1, 0]));

            let mut origin = BlockPos { x: 0, y: 0, z: 0 };
            let s = spec.spawn.unwrap()(instance, &raw mut origin);
            assert_eq!((s, origin.x, origin.z), (status::OK, 900, -40));

            let (mut blocks, mut biomes) = (vec![0_u32; 16 * 16], vec![2_u32; 16]);
            let chunk = GenChunk {
                size: hybrid_abi::size_of::<GenChunk>(),
                x: 3,
                z: -2,
                radius: 0,
                min_y: 0,
                height: 1,
                blocks: ItemsMut {
                    ptr: blocks.as_mut_ptr(),
                    len: blocks.len(),
                },
                biomes: ItemsMut {
                    ptr: biomes.as_mut_ptr(),
                    len: biomes.len(),
                },
                structures: Items::EMPTY,
            };
            let furnace = GenBlockEntity {
                size: hybrid_abi::size_of::<GenBlockEntity>(),
                area: 0,
                pos: BlockPos {
                    x: 48,
                    y: 0,
                    z: -32,
                },
                kind: Str::new("minecraft:furnace"),
                nbt: Bytes::new(&[]),
            };
            let populate: GeneratorPopulateDataFn = spec.populate_with_data.unwrap();
            let chunks = Items::new(std::slice::from_ref(&chunk));
            let added =
                raw::read_bytes(|sink| populate(instance, chunks, Items::new(&[furnace]), sink))
                    .unwrap();
            assert_eq!(blocks[0], 9);
            assert_eq!(
                String::from_utf8(added).unwrap(),
                "{id:\"minecraft:cow\"}{cx:3,cz:-2,block_entity:{id:\"minecraft:chest\"}}"
            );
            (spec.destroy)(instance);
            drop(Box::from_raw(factory));
        }
    }
}
