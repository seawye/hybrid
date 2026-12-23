//! Plugin chunk populators in the world generation: the `chunk-generator` slot's generators are
//! wrapped so that after the terrain step (noise, surface and carvers) the populators of
//! [`gen_stage::AFTER_SURFACE`] and after the features step those of
//! [`gen_stage::AFTER_FEATURES`] change the generated chunks' blocks, in registration order.
//! Without populators nothing is wrapped. They run on the generation threads.

use std::sync::Arc;

use hybrid_abi::slots::gen_stage;
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::slots::{
    BuiltInChanges, ChunkGenerator, ChunkGeneratorProvider, ChunkStatus, Neighbours, ProtoChunk,
    WorldInfo,
};
use hybrid_data::block::BlockState;
use hybrid_plugin_host::PluginPopulator;

/// `provider`, its generators running `populators` after their stages; `provider` itself when
/// there are none.
pub fn with_populators(
    provider: Box<dyn ChunkGeneratorProvider>,
    populators: Vec<PluginPopulator>,
) -> Box<dyn ChunkGeneratorProvider> {
    if populators.is_empty() {
        return provider;
    }
    for p in &populators {
        log::info!("Chunk populator of {} (stage {})", p.plugin(), p.stage());
    }
    Box::new(PopulatingProvider {
        inner: provider,
        populators: populators.into(),
    })
}

struct PopulatingProvider {
    inner: Box<dyn ChunkGeneratorProvider>,
    populators: Arc<[PluginPopulator]>,
}

impl ChunkGeneratorProvider for PopulatingProvider {
    fn create(&self, world: &WorldInfo) -> Result<Arc<dyn ChunkGenerator>, String> {
        self.create_with(world, &BuiltInChanges::default())
    }

    fn create_with(
        &self,
        world: &WorldInfo,
        changes: &BuiltInChanges,
    ) -> Result<Arc<dyn ChunkGenerator>, String> {
        Ok(Arc::new(Populating {
            inner: self.inner.create_with(world, changes)?,
            populators: Arc::clone(&self.populators),
            world: world.clone(),
        }))
    }
}

/// A world's generator with the populators after its steps.
struct Populating {
    inner: Arc<dyn ChunkGenerator>,
    populators: Arc<[PluginPopulator]>,
    world: WorldInfo,
}

impl ChunkGenerator for Populating {
    fn new_chunk(&self, pos: ChunkPos) -> ProtoChunk {
        self.inner.new_chunk(pos)
    }

    fn generate(
        &self,
        status: ChunkStatus,
        targets: &mut [ProtoChunk],
        neighbours: &mut Neighbours<'_>,
    ) {
        self.inner.generate(status, targets, neighbours);
        let stage = match status {
            ChunkStatus::Terrain => gen_stage::AFTER_SURFACE,
            ChunkStatus::Features => gen_stage::AFTER_FEATURES,
            _ => return,
        };
        if self.populators.iter().any(|p| p.stage() == stage) {
            self.populate(stage, targets);
        }
    }

    fn prepare(&self) {
        self.inner.prepare();
    }

    fn stop(&self) {
        self.inner.stop();
    }

    fn release_memory(&self) {
        self.inner.release_memory();
    }

    fn trim_idle(&self) {
        self.inner.trim_idle();
    }

    fn tables_in_memory(&self) -> bool {
        self.inner.tables_in_memory()
    }

    fn jobs_in_flight(&self) -> (usize, usize) {
        self.inner.jobs_in_flight()
    }

    fn spawns_original_mobs(&self) -> bool {
        self.inner.spawns_original_mobs()
    }

    fn spawn_origin(&self) -> Option<BlockPos> {
        self.inner.spawn_origin()
    }

    /// The inner generator's: populators are filled in for every world (Vanilla's too), whose
    /// work keeps the workers' priority.
    fn runs_plugin_code(&self) -> bool {
        self.inner.runs_plugin_code()
    }

    fn plugins_write_blocks(&self) -> bool {
        true
    }

    fn failed(&self) -> bool {
        self.inner.failed()
    }

    fn set_structure_hook(&self, hook: Arc<dyn hybrid_chunk::slots::StructureHook>) {
        self.inner.set_structure_hook(hook);
    }
}

impl Populating {
    /// Copies the chunks' block state ids out (`((y - min_y) * 16 + z) * 16 + x`), runs the
    /// populators of `stage` on them in order and writes the changed ids back; invalid ids are
    /// ignored.
    fn populate(&self, stage: u32, targets: &mut [ProtoChunk]) {
        let height = usize::try_from(self.world.height).unwrap_or(0);
        let min_y = self.world.min_y;
        let mut chunks: Vec<([i32; 2], Vec<u32>)> = targets
            .iter()
            .map(|t| {
                let mut blocks = Vec::with_capacity(256 * height);
                for y in (min_y..).take(height) {
                    for z in 0..16 {
                        for x in 0..16 {
                            let state = t.chunk.block(x, y, z).unwrap_or(self.world.air);
                            blocks.push(u32::from(state));
                        }
                    }
                }
                ([t.pos.x, t.pos.z], blocks)
            })
            .collect();
        let world = super::chunk_generator::generator_world(&self.world, ("", 0), "");
        for populator in self.populators.iter().filter(|p| p.stage() == stage) {
            populator.populate(&world, &mut chunks);
        }
        // `Chunk::set_block` leaves unchanged blocks alone.
        for (target, (_, after)) in targets.iter_mut().zip(&chunks) {
            let mut changed = false;
            for (y, layer) in (min_y..).zip(after.chunks(256)) {
                for (z, row) in (0u32..).zip(layer.chunks(16)) {
                    for (x, &state) in (0u32..).zip(row) {
                        if let Ok(id) = u16::try_from(state)
                            && BlockState(id).is_valid()
                        {
                            changed |= target.chunk.set_block(x, y, z, id).is_some();
                        }
                    }
                }
            }
            if changed {
                target.note_plugin_blocks();
            }
        }
    }
}
