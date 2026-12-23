//! `hybrid.scheduler`: the host side of [`hybrid_abi::scheduler`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the types of the definition"
)]
use hybrid_abi::scheduler::*;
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

hybrid_abi::hybrid_scheduler!(crate::api::generate::host_interface {
    global SchedulerGlobal, read SchedulerRead, write SchedulerWrite, host SchedulerHost;
});

use crate::api::{Error, HostCall, Result};
use crate::context::CallCtx;
use crate::scheduler::Request;

impl SchedulerHost for HostCall<'_> {
    fn schedule(&self, spec: &TaskSpec) -> Result<u64> {
        // Before 1.1 the record ends before `flags`.
        if (spec.size as usize) < std::mem::offset_of!(TaskSpec, flags) {
            Err(Error::invalid("the task spec is too small"))
        } else {
            let flags = if (spec.size as usize) >= size_of::<TaskSpec>() {
                spec.flags
            } else {
                0
            };
            Request::new(self.inner, spec, flags).and_then(|request| {
                self.inner
                    .tasks
                    .schedule(self.inner, self.plugin, &request)
                    .map_err(Error::from)
            })
        }
    }

    fn cancel(&self, task: u64) -> Result<()> {
        self.inner.tasks.cancel(self.inner, self.plugin.local, task);
        Ok(())
    }

    fn current(&self, ctx: &mut CallCtx<'_, '_>) -> Result<Owner> {
        Ok(crate::scheduler::current(ctx))
    }

    fn thread_ctx(&self) -> Result<Ctx> {
        Ok(crate::context::thread_ctx(self.plugin))
    }
}
