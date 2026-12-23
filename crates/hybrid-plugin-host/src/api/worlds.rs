//! `hybrid.worlds`: the host side of [`hybrid_abi::worlds`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the types of the definition"
)]
use hybrid_abi::worlds::*;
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

hybrid_abi::hybrid_worlds!(crate::api::generate::host_interface {
    global WorldsGlobal, read WorldsRead, write WorldsWrite, host WorldsHost;
});

use crate::api::{Error, HostCall, Result, world_handle};
use crate::context::CallCtx;

impl WorldsHost for HostCall<'_> {
    fn save_now(&self, ctx: &mut CallCtx<'_, '_>, world: WorldHandle, flush: bool) -> Result<()> {
        ctx.exclusive()?.save_now(world, flush).map_err(Error::from)
    }

    fn unload_now(&self, ctx: &mut CallCtx<'_, '_>, world: WorldHandle, save: bool) -> Result<()> {
        ctx.exclusive()?
            .unload_now(world, save)
            .map_err(Error::from)
    }

    fn open(&self, ctx: &mut CallCtx<'_, '_>, spec: &WorldCreate) -> Result<WorldHandle> {
        if (spec.size as usize) < std::mem::offset_of!(WorldCreate, dimension_type)
            || spec.environment > environment::THE_END
        {
            return Err(Error::invalid("invalid world spec"));
        }
        // SAFETY: the plugin's strings are valid for the call.
        let (name, generator) = unsafe {
            (
                crate::api::record_str(spec.name)?,
                crate::api::record_str(spec.generator)?,
            )
        };
        let mut creator = crate::WorldCreator {
            name,
            environment: spec.environment,
            generator,
            seed: (spec.flags & world_create_flag::SEED != 0).then_some(spec.seed),
            structures: spec.flags & world_create_flag::NO_STRUCTURES == 0,
            dimension_type: "",
            spawn: None,
            base: crate::WorldCreator::base_of(spec.flags),
        };
        if spec.size as usize >= std::mem::offset_of!(WorldCreate, spawn) {
            // SAFETY: the plugin's string is valid for the call.
            creator.dimension_type = unsafe { crate::api::record_str(spec.dimension_type) }?;
        }
        if spec.size as usize >= size_of::<WorldCreate>()
            && spec.flags & world_create_flag::SPAWN != 0
        {
            creator.spawn = Some(([spec.spawn.x, spec.spawn.y, spec.spawn.z], spec.spawn_yaw));
        }
        let create = spec.flags & world_create_flag::EXISTING == 0;
        let server = self.inner.server().ok_or_else(Error::wrong_phase)?;
        if let Some(worlds) = ctx.worlds.as_deref_mut() {
            return worlds
                .open_world(&creator, create)
                .map(|index| world_handle(server.api(), index))
                .map_err(Error::from);
        }
        // A world callback has no exclusive access: as `create`, the world is created now and
        // opens in the next global phase (Paper's createWorld returns the world there too).
        <dyn crate::api::Server as WorldsGlobal>::create(
            server.api(),
            &crate::api::Caller::new(self.plugin),
            spec,
        )
    }
}

impl crate::WorldCreator<'_> {
    /// The [`WorldCreator::base`] of a record's flags.
    pub fn base_of(flags: u32) -> &'static str {
        use hybrid_abi::worlds::world_create_flag as f;
        if flags & f::FLAT_BASE != 0 {
            "flat"
        } else if flags & f::AMPLIFIED_BASE != 0 {
            "amplified"
        } else if flags & f::LARGE_BIOMES_BASE != 0 {
            "large_biomes"
        } else {
            ""
        }
    }
}

/// `worlds.strike_lightning`, queued as [`super::entities::spawn_or_draft`]: the bolt's UUID is
/// one the world draws now, which the bolt gets when the strike applies.
pub(crate) fn strike_lightning_or_draft(
    raw: Ctx,
    world: WorldHandle,
    pos: Vec3,
    flags: u32,
) -> super::Result<Uuid> {
    super::write_behind::draft_or_queue(
        raw,
        super::Subject::World(world),
        |w| WorldsWrite::strike_lightning(w, world, pos, flags),
        |_, w| {
            if flags & !lightning_flag::VISUAL_ONLY != 0
                || ![pos.x, pos.y, pos.z].iter().all(|c| c.is_finite())
            {
                return Err(super::Error::invalid("invalid lightning strike"));
            }
            let bolt = w.new_uuid().ok_or_else(super::Error::wrong_owner)?;
            let write: super::write_behind::QueuedWrite =
                Box::new(move |w: &mut dyn super::World| {
                    w.strike_lightning_as(pos, flags, bolt).map(drop)
                });
            Ok((bolt, None, write))
        },
    )
}
