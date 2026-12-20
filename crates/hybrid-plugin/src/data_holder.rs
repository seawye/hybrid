//! [`DataHolder`]: persistent data of plugins (Bukkit's `PersistentDataContainer`) on
//! entities, item stacks, block entities, worlds and chunks, with typed values
//! ([`DataType`]).

use std::sync::OnceLock;

use hybrid_abi::{self as abi, BlockPos, WorldHandle, data_type as t};

use crate::ctx::Ctx;
use crate::data_nbt as nbt;
use crate::entity::EntityMut;
use crate::error::{Error, ErrorCode, Result};
use crate::item::ItemStack;
use crate::raw;

/// A type persistent data stores: its [`abi::data_type`] and bytes (little-endian numbers,
/// UTF-8 strings). `bool` is a byte 0 or 1 as Paper's `BOOLEAN`.
pub trait DataType: Sized {
    /// Its kind ([`abi::data_type`]).
    const KIND: u32;
    /// Its bytes.
    fn to_bytes(&self) -> Vec<u8>;
    /// The value of bytes of [`Self::KIND`]; `None` when they do not fit.
    fn from_bytes(bytes: &[u8]) -> Option<Self>;
}

macro_rules! numbers {
    ($($ty:ty = $kind:ident;)*) => {
        $(
            impl DataType for $ty {
                const KIND: u32 = t::$kind;
                fn to_bytes(&self) -> Vec<u8> {
                    self.to_le_bytes().to_vec()
                }
                fn from_bytes(bytes: &[u8]) -> Option<$ty> {
                    Some(<$ty>::from_le_bytes(bytes.try_into().ok()?))
                }
            }
        )*
    };
}

numbers! {
    i8 = BYTE;
    i16 = SHORT;
    i32 = INT;
    i64 = LONG;
    f32 = FLOAT;
    f64 = DOUBLE;
}

macro_rules! arrays {
    ($($ty:ty = $kind:ident, $n:literal;)*) => {
        $(
            impl DataType for Vec<$ty> {
                const KIND: u32 = t::$kind;
                fn to_bytes(&self) -> Vec<u8> {
                    self.iter().flat_map(|v| v.to_le_bytes()).collect()
                }
                fn from_bytes(bytes: &[u8]) -> Option<Vec<$ty>> {
                    let (chunks, rest) = bytes.as_chunks::<$n>();
                    rest.is_empty().then(|| chunks.iter().map(|c| <$ty>::from_le_bytes(*c)).collect())
                }
            }
        )*
    };
}

arrays! {
    u8 = BYTE_ARRAY, 1;
    i32 = INT_ARRAY, 4;
    i64 = LONG_ARRAY, 8;
}

impl DataType for bool {
    const KIND: u32 = t::BYTE;
    fn to_bytes(&self) -> Vec<u8> {
        vec![u8::from(*self)]
    }
    fn from_bytes(bytes: &[u8]) -> Option<bool> {
        i8::from_bytes(bytes).map(|b| b != 0)
    }
}

impl DataType for String {
    const KIND: u32 = t::STRING;
    fn to_bytes(&self) -> Vec<u8> {
        self.as_bytes().to_vec()
    }
    fn from_bytes(bytes: &[u8]) -> Option<String> {
        String::from_utf8(bytes.to_vec()).ok()
    }
}

/// Persistent data of a holder: values under `namespace:path` keys (without a namespace the
/// plugin's id), saved with the holder as Bukkit servers save them. Bring it into scope
/// (`use hybrid_plugin::DataHolder`, also in the prelude) for the typed methods.
///
/// ```no_run
/// # use hybrid_plugin::prelude::*;
/// # fn f(ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
/// let entity = ctx.entity(player);
/// let kills = entity.get_data::<i32>("kills")?.unwrap_or(0);
/// entity.put_data("kills", kills + 1)?;
/// # Ok(()) }
/// ```
pub trait DataHolder {
    /// A value: its kind ([`abi::data_type`]) and bytes; `None` without one.
    fn data(&self, key: &str) -> Result<Option<(u32, Vec<u8>)>>;

    /// Sets a value of a kind ([`abi::data_type`]) from its bytes.
    fn set_data(&self, key: &str, kind: u32, bytes: &[u8]) -> Result<()>;

    /// Removes a value; OK without one.
    fn remove_data(&self, key: &str) -> Result<()>;

    /// The keys, with their namespaces.
    fn data_keys(&self) -> Result<Vec<String>>;

    /// A typed value; `None` without one, `InvalidArgument` when the value has another type
    /// (as Paper's `get` throws).
    fn get_data<T: DataType>(&self, key: &str) -> Result<Option<T>> {
        match self.data(key)? {
            None => Ok(None),
            Some((kind, bytes)) if kind == T::KIND => T::from_bytes(&bytes)
                .map(Some)
                .ok_or_else(|| other_type(key)),
            Some(_) => Err(other_type(key)),
        }
    }

    /// Sets a typed value.
    fn put_data<T: DataType>(&self, key: &str, value: T) -> Result<()> {
        self.set_data(key, T::KIND, &value.to_bytes())
    }

    /// Whether there is a value.
    fn has_data(&self, key: &str) -> Result<bool> {
        Ok(self.data(key)?.is_some())
    }
}

fn other_type(key: &str) -> Error {
    Error::new(
        ErrorCode::InvalidArgument,
        format!("the persistent data value {key:?} has another type"),
    )
}

/// A value an `Each<DataValue>` function hands over; `None` for `NOT_FOUND`.
pub(crate) fn found(
    call: impl FnOnce(&mut dyn FnMut(&abi::DataValue)) -> Result<()>,
) -> Result<Option<(u32, Vec<u8>)>> {
    let mut found = None;
    let result = call(&mut |v: &abi::DataValue| {
        // SAFETY: the host's bytes are valid during the push.
        found = Some((v.kind, unsafe { v.bytes.as_slice() }.to_vec()));
    });
    match result {
        Err(e) if e.code() == ErrorCode::NotFound && found.is_none() => Ok(None),
        Err(e) => Err(e),
        Ok(()) => Ok(found),
    }
}

impl DataHolder for EntityMut<'_> {
    fn data(&self, key: &str) -> Result<Option<(u32, Vec<u8>)>> {
        EntityMut::data(self, key)
    }

    fn set_data(&self, key: &str, kind: u32, bytes: &[u8]) -> Result<()> {
        EntityMut::set_data(self, key, kind, bytes)
    }

    fn remove_data(&self, key: &str) -> Result<()> {
        EntityMut::remove_data(self, key)
    }

    fn data_keys(&self) -> Result<Vec<String>> {
        raw::strings(|out| raw::entities::data_keys(self.ctx(), self.uuid(), out))
    }
}

impl DataHolder for ItemStack {
    fn data(&self, key: &str) -> Result<Option<(u32, Vec<u8>)>> {
        ItemStack::data(self, key)
    }

    fn set_data(&self, key: &str, kind: u32, bytes: &[u8]) -> Result<()> {
        let value = abi::DataValue {
            kind,
            bytes: abi::Bytes::new(bytes),
        };
        raw::items::set_data(self.handle(), key, &value)
    }

    fn remove_data(&self, key: &str) -> Result<()> {
        raw::items::remove_data(self.handle(), key)
    }

    fn data_keys(&self) -> Result<Vec<String>> {
        raw::strings(|out| raw::items::data_keys(self.handle(), out))
    }
}

/// A block entity on the owner of the context
/// ([`WorldMut::block_entity_at`](crate::WorldMut::block_entity_at)).
#[derive(Clone, Copy, Debug)]
pub struct BlockEntityMut<'c> {
    pub(crate) ctx: &'c Ctx<'c>,
    pub(crate) world: WorldHandle,
    pub(crate) pos: BlockPos,
}

impl<'c> BlockEntityMut<'c> {
    pub(crate) fn new(ctx: &'c Ctx<'c>, world: WorldHandle, pos: BlockPos) -> Self {
        BlockEntityMut { ctx, world, pos }
    }

    /// Its world.
    pub fn world(&self) -> WorldHandle {
        self.world
    }

    /// Its position.
    pub fn pos(&self) -> BlockPos {
        self.pos
    }

    /// Its data as SNBT (`/data get block`).
    pub fn nbt(&self) -> Result<String> {
        raw::blocks::entity_nbt(self.ctx, self.world, self.pos)
    }

    /// Merges SNBT into its data (`/data merge block`).
    pub fn merge_nbt(&self, snbt: &str) -> Result<()> {
        raw::blocks::merge_entity_nbt(self.ctx, self.world, self.pos, snbt)
    }
}

impl DataHolder for BlockEntityMut<'_> {
    fn data(&self, key: &str) -> Result<Option<(u32, Vec<u8>)>> {
        found(|out| raw::blocks::data(self.ctx, self.world, self.pos, key, out))
    }

    fn set_data(&self, key: &str, kind: u32, bytes: &[u8]) -> Result<()> {
        let value = abi::DataValue {
            kind,
            bytes: abi::Bytes::new(bytes),
        };
        raw::blocks::set_data(self.ctx, self.world, self.pos, key, &value)
    }

    fn remove_data(&self, key: &str) -> Result<()> {
        raw::blocks::remove_data(self.ctx, self.world, self.pos, key)
    }

    fn data_keys(&self) -> Result<Vec<String>> {
        raw::strings(|out| raw::blocks::data_keys(self.ctx, self.world, self.pos, out))
    }
}

/// The plugin data of a world or a loaded chunk
/// ([`WorldMut::world_data`](crate::WorldMut::world_data),
/// [`WorldMut::chunk_data`](crate::WorldMut::chunk_data)):
/// Paper's `BukkitValues` of the world and `ChunkBukkitValues` of the chunk, which every
/// plugin shares. Lists and compounds are kept but only reached through
/// [`raw::worlds::plugin_data`].
#[derive(Clone, Copy, Debug)]
pub struct PluginData<'c> {
    ctx: &'c Ctx<'c>,
    world: WorldHandle,
    scope: u32,
    x: i32,
    z: i32,
}

impl<'c> PluginData<'c> {
    pub(crate) fn new(ctx: &'c Ctx<'c>, world: WorldHandle, scope: u32, x: i32, z: i32) -> Self {
        PluginData {
            ctx,
            world,
            scope,
            x,
            z,
        }
    }

    fn entries(&self) -> Result<Vec<nbt::Entry>> {
        let bytes = raw::worlds::plugin_data(self.ctx, self.world, self.scope, self.x, self.z)?;
        nbt::read_compound(&bytes)
    }

    fn store(&self, entries: &[nbt::Entry]) -> Result<()> {
        let bytes = nbt::write_compound(entries)?;
        raw::worlds::set_plugin_data(self.ctx, self.world, self.scope, self.x, self.z, &bytes)
    }
}

impl DataHolder for PluginData<'_> {
    fn data(&self, key: &str) -> Result<Option<(u32, Vec<u8>)>> {
        let key = full_key(key)?;
        let entries = self.entries()?;
        let Some(e) = entries.iter().find(|e| e.name == key) else {
            return Ok(None);
        };
        nbt::to_value(e.id, &e.payload).map(Some).ok_or_else(|| {
            Error::new(
                ErrorCode::Unsupported,
                "a list or compound of world or chunk data: raw::worlds::plugin_data",
            )
        })
    }

    fn set_data(&self, key: &str, kind: u32, bytes: &[u8]) -> Result<()> {
        let key = full_key(key)?;
        if bytes.len() > abi::data_limits::MAX_VALUE as usize {
            return Err(Error::new(ErrorCode::Limit, "the value is too long"));
        }
        let (id, payload) = nbt::from_value(kind, bytes)?;
        let mut entries = self.entries()?;
        match entries.iter_mut().find(|e| e.name == key) {
            Some(e) => {
                e.id = id;
                e.payload = payload;
            }
            None => entries.push(nbt::Entry {
                name: key,
                id,
                payload,
            }),
        }
        self.store(&entries)
    }

    fn remove_data(&self, key: &str) -> Result<()> {
        let key = full_key(key)?;
        let mut entries = self.entries()?;
        let before = entries.len();
        entries.retain(|e| e.name != key);
        if entries.len() == before {
            return Ok(());
        }
        self.store(&entries)
    }

    fn data_keys(&self) -> Result<Vec<String>> {
        Ok(self.entries()?.into_iter().map(|e| e.name).collect())
    }
}

/// A key with a namespace: without one, this plugin's id as the host adds it to the keys of
/// entities and items.
fn full_key(key: &str) -> Result<String> {
    if key.contains(':') {
        return Ok(key.to_owned());
    }
    Ok(format!("{}:{key}", plugin_namespace()?))
}

/// This plugin's id as the host qualifies its keys, learnt once from a key of a scratch item
/// stack.
fn plugin_namespace() -> Result<&'static str> {
    static ID: OnceLock<String> = OnceLock::new();
    if let Some(id) = ID.get() {
        return Ok(id);
    }
    let stack = ItemStack::of("minecraft:stone", 1)?;
    stack.put_data("namespace", true)?;
    let keys = stack.data_keys()?;
    let id = keys
        .iter()
        .find_map(|k| k.strip_suffix(":namespace"))
        .ok_or_else(|| Error::new(ErrorCode::Other, "the host named no plugin namespace"))?;
    Ok(ID.get_or_init(|| id.to_owned()))
}
