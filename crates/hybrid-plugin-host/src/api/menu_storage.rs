//! `hybrid.menu_storage`: the host side of [`hybrid_abi::menu_storage`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::menu_storage::*;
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

hybrid_abi::hybrid_menu_storage!(crate::api::generate::host_interface {
    global MenuStorageGlobal, read MenuStorageRead, write MenuStorageWrite, host MenuStorageHost;
});
