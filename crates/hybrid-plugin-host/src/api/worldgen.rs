//! `hybrid.worldgen`: the host side of [`hybrid_abi::worldgen`], and the plugins'
//! structure hook of a world: `STRUCTURE_GENERATE` before a structure places its part in a
//! generating chunk, with the transformers its handlers add.
//!
//! The event runs on the world generation thread that places the part, with no world in the
//! handlers' context, so their world, chunk, block and entity calls are refused instead of
//! waiting for generation. The transformers are kept per thread for the dispatch running on
//! it ([`ADDED`]).

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the types of the definition"
)]
use hybrid_abi::worldgen::*;
#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::{
    Aabb, BlockBox, BlockPos, BlockState, Bool, Bytes, Ctx, DataValue, Each, In, InOut, ItemStack,
    Items, ItemsMut, Key, Location, Opt, Owner, PluginId, Ptr, Str, Text, Uuid, Value, Vec3,
    WorldHandle,
};

hybrid_abi::hybrid_worldgen!(crate::api::generate::host_interface {
    global WorldgenGlobal, read WorldgenRead, write WorldgenWrite, host WorldgenHost;
});

use std::cell::RefCell;
use std::sync::Arc;

use hybrid_abi::events as ev;
use hybrid_abi::status;

use crate::api::events::convert::Conv;
use crate::api::{Error, HostCall, Result};
use crate::events::bus::{self, record};
use crate::user::UserData;
use crate::{Inner, Plugin};

thread_local! {
    /// The transformers the handlers of the `STRUCTURE_GENERATE` dispatch running on this
    /// thread added; `None` outside one.
    static ADDED: RefCell<Option<Vec<Added>>> = const { RefCell::new(None) };
}

/// Transformers one plugin added.
struct Added {
    /// First, so it is freed while `plugin` is still held.
    user: UserData,
    plugin: Arc<Plugin>,
    spec: StructureTransformer,
}

impl WorldgenHost for HostCall<'_> {
    fn transform(&self, spec: &StructureTransformer) -> Result<()> {
        if (spec.size as usize) < size_of::<StructureTransformer>() {
            return Err(Error::invalid("the spec is too small"));
        }
        ADDED.with(|added| match added.borrow_mut().as_mut() {
            Some(list) => {
                list.push(Added {
                    user: UserData::contained(self.plugin, spec.user, spec.drop),
                    plugin: Arc::clone(self.plugin),
                    spec: *spec,
                });
                Ok(())
            }
            None => Err(Error::new(
                status::WRONG_PHASE,
                "transformers are added by a STRUCTURE_GENERATE handler",
            )),
        })
    }
}

/// A structure's part about to be placed in a generating chunk.
#[derive(Clone, Copy, Debug)]
pub struct StructurePart<'a> {
    /// The structure's key, e.g. `minecraft:village_plains`.
    pub structure: &'a str,
    /// The chunk being generated (x, z).
    pub chunk: [i32; 2],
    /// The box of the whole structure: its lowest and highest block.
    pub bounds: (BlockPos, BlockPos),
}

/// What plugins decided about a structure's part ([`StructureHook::placing`]).
#[derive(Debug)]
pub enum StructureDecision {
    /// Placed as always.
    Place,
    /// Left out of the chunk.
    Skip,
    /// Placed through these transformers.
    Transform(StructureTransformers),
}

/// The plugins' structure hook of one world (`STRUCTURE_GENERATE`, Paper's
/// `AsyncStructureSpawnEvent`): the server's generator asks it before a structure places a
/// part.
#[derive(Debug)]
pub struct StructureHook {
    inner: Arc<Inner>,
    world: u32,
}

impl StructureHook {
    /// Whether a plugin listens now; without one every part is placed as always.
    pub fn wants(&self) -> bool {
        self.inner
            .events
            .wants(hybrid_abi::events::event::STRUCTURE_GENERATE)
    }

    /// Before a structure places its part in a chunk: what to do with it.
    pub fn placing(&self, part: &StructurePart<'_>) -> StructureDecision {
        let outer = ADDED.with(|added| added.borrow_mut().replace(Vec::new()));
        let (min, max) = part.bounds;
        let world = self.world;
        // A generation job runs it, which a synchronous chunk load of the world's owner may
        // wait for: its listeners' calls on that world are generator calls.
        let cancelled = hybrid_handover::as_generator(|| {
            self.inner.fire_kind(
                hybrid_abi::events::event::STRUCTURE_GENERATE,
                None,
                false,
                &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                    record!(
                        h,
                        c,
                        ev::event::STRUCTURE_GENERATE,
                        ev::StructureGenerateEvent {
                            world: conv.world(world),
                            structure: Conv::key(part.structure),
                            chunk_x: part.chunk[0],
                            chunk_z: part.chunk[1],
                            bounds: BlockBox { min, max }
                        }
                    );
                },
            )
        });
        let added = ADDED
            .with(|a| std::mem::replace(&mut *a.borrow_mut(), outer))
            .unwrap_or_default();
        if cancelled {
            // Dropping releases the transformers: the part is left out.
            drop(added);
            StructureDecision::Skip
        } else if added.is_empty() {
            StructureDecision::Place
        } else {
            StructureDecision::Transform(StructureTransformers(added))
        }
    }
}

/// The transformers of one structure part, in the order they were added.
pub struct StructureTransformers(Vec<Added>);

impl std::fmt::Debug for StructureTransformers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StructureTransformers")
            .field("count", &self.0.len())
            .finish()
    }
}

impl StructureTransformers {
    /// The block state id to place at `at` instead of `state`; `world` is the block there now.
    /// The server checks the id and keeps `state` for one it does not know.
    pub fn block(&mut self, at: BlockPos, state: u32, world: u32) -> u32 {
        let mut current = state;
        for added in &self.0 {
            let Some(f) = added.spec.block else {
                continue;
            };
            let (user, mut out) = (added.user.ptr(), current);
            let s = crate::generator::generating(&added.plugin, || {
                // SAFETY: the plugin's transformer and its data, valid until `drop`; `out`
                // lives through the call.
                unsafe { f(user, at, current, world, &raw mut out) }
            });
            if s == status::OK {
                current = out;
            }
        }
        current
    }

    /// Whether the entity the part is about to add (`data`: its SNBT with `id` and `Pos`) is
    /// added; may change `data`.
    pub fn entity(&mut self, data: &mut String) -> bool {
        for added in &self.0 {
            let Some(f) = added.spec.entity else {
                continue;
            };
            let user = added.user.ptr();
            let mut keep: Bool = 1;
            let slot = crate::events::TextSlot::new();
            let s = crate::generator::generating(&added.plugin, || {
                // SAFETY: the plugin's transformer and its data, valid until `drop`; the text
                // and the out records live through the call.
                unsafe { f(user, Str::new(data.as_str()), slot.out(), &raw mut keep) }
            });
            let replaced = match slot.take() {
                Some(crate::events::NewText::Plain(t) | crate::events::NewText::Json(t)) => Some(t),
                None => None,
            };
            if s != status::OK {
                continue;
            }
            if keep == 0 {
                return false;
            }
            if let Some(new) = replaced {
                *data = new;
            }
        }
        true
    }
}

impl crate::PluginHost {
    /// The plugins' structure hook of the world with index `world` (`STRUCTURE_GENERATE`), to
    /// give its generator when it starts.
    pub fn structure_hook(&self, world: u32) -> StructureHook {
        StructureHook {
            inner: Arc::clone(&self.inner),
            world,
        }
    }
}
