//! `hybrid.maps`: the host side of [`hybrid_abi::maps`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::maps::*;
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

hybrid_abi::hybrid_maps!(crate::api::generate::host_interface {
    global MapsGlobal, read MapsRead, write MapsWrite, host MapsHost;
});
