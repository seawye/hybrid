//! The plugins' structure hook ([`hybrid_plugin_host::api::StructureHook`]) as the hook of a
//! world's generator.

use hybrid_abi::BlockPos;
use hybrid_chunk::slots::{StructureDecision, StructureHook, StructurePart, StructureTransform};
use hybrid_data::block::BlockState;
use hybrid_plugin_host::api;

/// A world's structure hook for its generator.
#[derive(Debug)]
pub struct Hook(pub api::StructureHook);

impl StructureHook for Hook {
    fn wants(&self) -> bool {
        self.0.wants()
    }

    fn placing(&self, part: &StructurePart<'_>) -> StructureDecision {
        let (min, max) = part.bounds;
        let pos = |p: hybrid_base::BlockPos| BlockPos {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        let part = api::StructurePart {
            structure: part.structure,
            chunk: [part.chunk.x, part.chunk.z],
            bounds: (pos(min), pos(max)),
        };
        match self.0.placing(&part) {
            api::StructureDecision::Place => StructureDecision::Place,
            api::StructureDecision::Skip => StructureDecision::Skip,
            api::StructureDecision::Transform(t) => {
                StructureDecision::Transform(Box::new(Transformers(t)))
            }
        }
    }
}

/// The plugins' transformers of one structure part.
struct Transformers(api::StructureTransformers);

impl StructureTransform for Transformers {
    fn block(
        &mut self,
        pos: hybrid_base::BlockPos,
        state: BlockState,
        world: BlockState,
    ) -> BlockState {
        let at = BlockPos {
            x: pos.x,
            y: pos.y,
            z: pos.z,
        };
        let out = self.0.block(at, u32::from(state.0), u32::from(world.0));
        u16::try_from(out)
            .ok()
            .map(BlockState)
            .filter(|s| s.is_valid())
            .unwrap_or(state)
    }

    fn entity(&mut self, data: &mut String) -> bool {
        self.0.entity(data)
    }
}
