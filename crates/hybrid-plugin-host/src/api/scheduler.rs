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
        if (spec.size as usize) < size_of::<TaskSpec>() {
            Err(Error::invalid("the task spec is too small"))
        } else {
            Request::new(self.inner, spec).and_then(|request| {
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
}
