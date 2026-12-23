//! The arguments of a `[write]` call that waits for its world's apply point: what the plugin
//! lent for the call (strings, bytes, records with pointers, item stack handles) is copied into
//! owned values when the call is queued, and lent back to the world's write function when it
//! is applied.
//!
//! [`keep!`] copies one parameter by its type in the definition, [`lend!`] lends the copy back
//! as the parameter type of the trait method. A record type gets its copy from [`Keep`]; a
//! parameter that cannot be kept (an `InOut` record the call fills in) makes the call one that
//! is not queued ([`not_kept`]).

use std::sync::Arc;

use hybrid_abi::{self as abi, DataValue, Location, Value, inventories};

use super::super::{Caller, Error, ItemsGlobal, Result};
use crate::server::ServerHost;

/// The arguments of the running host call, for the copies of a queued write. A plugin's
/// pointers (in records, strings, lists) are valid until the call returns, which is the contract
/// of the ABI: the gate makes one inside the call ([`crate::api::on_owner_or_queue`]), and it
/// reads them through the generated conversions ([`crate::api::generate`]).
pub struct CallArgs {
    server: Arc<dyn ServerHost>,
}

impl CallArgs {
    /// The arguments of the running call; only while it runs.
    pub(crate) fn new(server: Arc<dyn ServerHost>) -> CallArgs {
        CallArgs { server }
    }

    /// A copy of a string field of a record of the running call.
    #[allow(
        clippy::unused_self,
        reason = "only the running call reads its arguments"
    )]
    pub(crate) fn str(&self, s: abi::Str) -> Result<String> {
        crate::api::generate::conv!(Str, s).map(str::to_owned)
    }

    /// A copy of a bytes field of a record of the running call.
    #[allow(
        clippy::unused_self,
        reason = "only the running call reads its arguments"
    )]
    pub(crate) fn byte_field(&self, b: abi::Bytes) -> Result<Vec<u8>> {
        crate::api::generate::conv!(Bytes, b).map(<[u8]>::to_vec)
    }

    /// An own copy of an item stack, released when the write is done.
    pub fn stack(&self, handle: abi::ItemStack) -> Result<KeptStack> {
        let handle = if handle == abi::item_stack::EMPTY {
            handle
        } else {
            ItemsGlobal::copy(self.server.api(), &Caller::server(), handle)?
        };
        Ok(KeptStack {
            handle,
            server: Arc::clone(&self.server),
        })
    }
}

/// A write's own item stack handle, released with the write.
pub struct KeptStack {
    handle: abi::ItemStack,
    server: Arc<dyn ServerHost>,
}

impl std::fmt::Debug for KeptStack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("KeptStack").field(&self.handle).finish()
    }
}

impl std::fmt::Debug for CallArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CallArgs").finish_non_exhaustive()
    }
}

impl KeptStack {
    /// The handle the write passes on.
    pub fn handle(&self) -> abi::ItemStack {
        self.handle
    }

    /// A copy for a reader, who releases it.
    pub fn copy_for_reader(&self) -> Result<abi::ItemStack> {
        if self.handle == abi::item_stack::EMPTY {
            return Ok(self.handle);
        }
        ItemsGlobal::copy(self.server.api(), &Caller::server(), self.handle)
    }

    /// Puts a copy for a reader into `slot` in place of the handle the world gave the reader
    /// there, which is released.
    pub fn replace_reader(&self, slot: &mut abi::ItemStack) -> Result<()> {
        let copy = self.copy_for_reader()?;
        if *slot != abi::item_stack::EMPTY {
            let _ = ItemsGlobal::release(self.server.api(), &Caller::server(), *slot);
        }
        *slot = copy;
        Ok(())
    }
}

impl Drop for KeptStack {
    fn drop(&mut self) {
        if self.handle != abi::item_stack::EMPTY {
            // Nothing else holds the handle; a release cannot fail.
            let _ = ItemsGlobal::release(self.server.api(), &Caller::server(), self.handle);
        }
    }
}

/// A parameter that cannot wait for the apply point (a record the call fills in): the call is
/// not queued and fails as before.
pub fn not_kept<T>() -> Result<T> {
    Err(Error::new(
        abi::status::WRONG_OWNER,
        "not allowed from this thread or task",
    ))
}

/// An owned copy of a text.
#[derive(Debug)]
pub enum KeptText {
    /// Plain text.
    Plain(String),
    /// A JSON text component.
    Json(String),
}

impl KeptText {
    /// The copy of `text`.
    pub fn of(text: &crate::Text<'_>) -> KeptText {
        match *text {
            crate::Text::Plain(s) => KeptText::Plain(s.to_owned()),
            crate::Text::Json(s) => KeptText::Json(s.to_owned()),
        }
    }

    /// The text lent back.
    pub fn text(&self) -> crate::Text<'_> {
        match self {
            KeptText::Plain(s) => crate::Text::Plain(s),
            KeptText::Json(s) => crate::Text::Json(s),
        }
    }
}

/// A record a queued write keeps: an owned copy, and the record again with its pointers into
/// the copy.
pub trait Keep: Sized {
    /// The owned copy.
    type Kept: Send + 'static;
    /// Copies the record a plugin passed for the running call.
    fn keep(&self, args: &CallArgs) -> Result<Self::Kept>;
    /// The record, its pointers into `kept`.
    fn lend(kept: &Self::Kept) -> Self;
}

/// Records without pointers: the copy is the record.
macro_rules! plain {
    ($($t:ty),* $(,)?) => {$(
        impl Keep for $t {
            type Kept = $t;
            fn keep(&self, _: &CallArgs) -> Result<$t> {
                Ok(*self)
            }
            fn lend(kept: &$t) -> $t {
                *kept
            }
        }
    )*};
}

plain!(
    inventories::Holder,
    inventories::AnvilState,
    Location,
    abi::worlds::ExplosionSpec,
    abi::worlds::ClockInfo,
    abi::worlds::BorderInfo,
    abi::bossbars::EntityBarState,
    abi::entities::EffectSpec,
    abi::entities::DamageSpec,
);

/// A [`Value`] with its text.
#[derive(Debug)]
pub struct KeptValue {
    tag: u32,
    i: i64,
    f: f64,
    v: abi::Vec3,
    uuid: abi::Uuid,
    key: abi::Key,
    text: String,
}

impl KeptValue {
    /// The copy of a value that is not a text (which needs its call to copy); `None` for a text.
    pub fn plain(value: &Value) -> Option<KeptValue> {
        (value.tag != abi::value_tag::TEXT).then(|| KeptValue {
            tag: value.tag,
            i: value.i,
            f: value.f,
            v: value.v,
            uuid: value.uuid,
            key: value.key,
            text: String::new(),
        })
    }
}

impl Keep for Value {
    type Kept = KeptValue;

    fn keep(&self, args: &CallArgs) -> Result<KeptValue> {
        if let Some(plain) = KeptValue::plain(self) {
            return Ok(plain);
        }
        let text = args.str(self.text)?;
        Ok(KeptValue {
            tag: self.tag,
            i: self.i,
            f: self.f,
            v: self.v,
            uuid: self.uuid,
            key: self.key,
            text,
        })
    }

    fn lend(kept: &KeptValue) -> Value {
        Value {
            tag: kept.tag,
            i: kept.i,
            f: kept.f,
            v: kept.v,
            uuid: kept.uuid,
            key: kept.key,
            text: abi::Str::new(&kept.text),
        }
    }
}

/// A [`DataValue`] with its bytes.
#[derive(Debug)]
pub struct KeptData(u32, Vec<u8>);

impl Keep for DataValue {
    type Kept = KeptData;

    fn keep(&self, args: &CallArgs) -> Result<KeptData> {
        Ok(KeptData(self.kind, args.byte_field(self.bytes)?))
    }

    fn lend(kept: &KeptData) -> DataValue {
        DataValue {
            kind: kept.0,
            bytes: abi::Bytes::new(&kept.1),
        }
    }
}

/// An [`abi::entities::AttributeModifier`] with its id.
#[derive(Debug)]
pub struct KeptModifier(String, f64, u32);

impl Keep for abi::entities::AttributeModifier {
    type Kept = KeptModifier;

    fn keep(&self, args: &CallArgs) -> Result<KeptModifier> {
        Ok(KeptModifier(
            args.str(self.id)?,
            self.amount,
            self.operation,
        ))
    }

    fn lend(kept: &KeptModifier) -> Self {
        abi::entities::AttributeModifier {
            id: abi::Str::new(&kept.0),
            amount: kept.1,
            operation: kept.2,
        }
    }
}

/// An [`inventories::SlotContent`] with its own stack.
#[derive(Debug)]
pub struct KeptSlot(u32, i32, KeptStack);

impl Keep for inventories::SlotContent {
    type Kept = KeptSlot;

    fn keep(&self, args: &CallArgs) -> Result<KeptSlot> {
        Ok(KeptSlot(self.item, self.count, args.stack(self.stack)?))
    }

    fn lend(kept: &KeptSlot) -> Self {
        inventories::SlotContent {
            item: kept.0,
            count: kept.1,
            stack: kept.2.handle(),
        }
    }
}

/// An [`inventories::MerchantOffer`] with its own stacks.
#[derive(Debug)]
pub struct KeptOffer(inventories::MerchantOffer, [KeptStack; 3]);

impl Keep for inventories::MerchantOffer {
    type Kept = KeptOffer;

    fn keep(&self, args: &CallArgs) -> Result<KeptOffer> {
        let stacks = [
            args.stack(self.buy)?,
            args.stack(self.buy_b)?,
            args.stack(self.sell)?,
        ];
        Ok(KeptOffer(*self, stacks))
    }

    fn lend(kept: &KeptOffer) -> Self {
        let [buy, buy_b, sell] = &kept.1;
        inventories::MerchantOffer {
            buy: buy.handle(),
            buy_b: buy_b.handle(),
            sell: sell.handle(),
            ..kept.0
        }
    }
}

/// The owned copy of a spawn: the record's values and its data.
#[derive(Debug)]
pub struct KeptSpawn {
    kind: abi::Key,
    pos: abi::Vec3,
    yaw: f32,
    pitch: f32,
    /// The summon data (SNBT).
    pub(crate) nbt: String,
}

impl Keep for abi::entities::SpawnSpec {
    type Kept = KeptSpawn;

    fn keep(&self, args: &CallArgs) -> Result<KeptSpawn> {
        Ok(KeptSpawn {
            kind: self.kind,
            pos: self.pos,
            yaw: self.yaw,
            pitch: self.pitch,
            nbt: args.str(self.nbt)?,
        })
    }

    fn lend(kept: &KeptSpawn) -> Self {
        abi::entities::SpawnSpec {
            size: u32::try_from(size_of::<Self>()).unwrap_or(u32::MAX),
            kind: kept.kind,
            pos: kept.pos,
            yaw: kept.yaw,
            pitch: kept.pitch,
            nbt: abi::Str::new(&kept.nbt),
        }
    }
}

/// The owned copy of an NPC spawn: the record's values and its strings.
#[derive(Debug)]
pub struct KeptNpc {
    kind: abi::Key,
    pos: abi::Vec3,
    yaw: f32,
    pitch: f32,
    /// The NPC's UUID; nil for one the world draws.
    pub(crate) uuid: abi::Uuid,
    name: String,
    properties: String,
    flags: u32,
}

impl Keep for abi::ai::NpcSpec {
    type Kept = KeptNpc;

    fn keep(&self, args: &CallArgs) -> Result<KeptNpc> {
        Ok(KeptNpc {
            kind: self.kind,
            pos: self.pos,
            yaw: self.yaw,
            pitch: self.pitch,
            uuid: self.uuid,
            name: args.str(self.name)?,
            properties: args.str(self.properties)?,
            flags: self.flags,
        })
    }

    fn lend(kept: &KeptNpc) -> Self {
        abi::ai::NpcSpec {
            size: u32::try_from(size_of::<Self>()).unwrap_or(u32::MAX),
            kind: kept.kind,
            pos: kept.pos,
            yaw: kept.yaw,
            pitch: kept.pitch,
            uuid: kept.uuid,
            name: abi::Str::new(&kept.name),
            properties: abi::Str::new(&kept.properties),
            flags: kept.flags,
        }
    }
}

/// Copies parameter `$p` of definition type `[$ty]` for a queued write (a `Result`).
macro_rules! keep {
    ($args:ident, [Str], $p:ident) => {
        Ok::<_, $crate::api::Error>($p.to_owned())
    };
    ($args:ident, [Bytes], $p:ident) => {
        Ok::<_, $crate::api::Error>($p.to_vec())
    };
    ($args:ident, [Text], $p:ident) => {
        Ok::<_, $crate::api::Error>($crate::api::write_behind::keep::KeptText::of(&$p))
    };
    ($args:ident, [ItemStack], $p:ident) => {
        $args.stack($p)
    };
    ($args:ident, [In<$t:ident>], $p:ident) => {
        $crate::api::write_behind::keep::Keep::keep($p, &$args)
    };
    ($args:ident, [Items<ItemStack>], $p:ident) => {
        $p.iter()
            .map(|s| $args.stack(*s))
            .collect::<$crate::api::Result<Vec<_>>>()
    };
    ($args:ident, [Items<$t:ident>], $p:ident) => {
        $p.iter()
            .map(|r| $crate::api::write_behind::keep::Keep::keep(r, &$args))
            .collect::<$crate::api::Result<Vec<_>>>()
    };
    ($args:ident, [InOut<$t:ident>], $p:ident) => {
        $crate::api::write_behind::keep::not_kept::<::std::convert::Infallible>()
    };
    ($args:ident, [$($t:tt)+], $p:ident) => {
        Ok::<_, $crate::api::Error>($p)
    };
}

/// Lends the copy `$p` of a parameter of definition type `[$ty]` back to the write.
macro_rules! lend {
    ([Str], $p:ident) => {
        $p.as_str()
    };
    ([Bytes], $p:ident) => {
        &$p[..]
    };
    ([Text], $p:ident) => {
        $p.text()
    };
    ([ItemStack], $p:ident) => {
        $p.handle()
    };
    ([In<$t:ident>], $p:ident) => {
        &$crate::api::write_behind::keep::Keep::lend(&$p)
    };
    ([Items<ItemStack>], $p:ident) => {
        &$p.iter().map(|s| s.handle()).collect::<Vec<_>>()[..]
    };
    ([Items<$t:ident>], $p:ident) => {
        &$p.iter()
            .map($crate::api::write_behind::keep::Keep::lend)
            .collect::<Vec<_>>()[..]
    };
    ([InOut<$t:ident>], $p:ident) => {
        match $p {}
    };
    ([$($t:tt)+], $p:ident) => {
        $p
    };
}

pub(crate) use {keep, lend};
