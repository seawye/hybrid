//! Named, typed properties and actions: one method per property of
//! [`abi::entities::prop`] (on [`EntityMut`](crate::EntityMut) and, for the `PLAYER_*` ones,
//! [`PlayerMut`](crate::PlayerMut)) and of [`abi::worlds::world_prop`] (on
//! [`WorldMut`](crate::WorldMut)) and of [`abi::blocks::block_prop`] (on
//! [`BlockEntityMut`](crate::BlockEntityMut)), one [`Action`] per entity action
//! ([`abi::entities::entity_action`]) and one [`BlockAction`] per block action
//! ([`abi::blocks::block_action`]).
//!
//! The methods are generated from the ABI's definition by `tests/generated.rs`; each carries
//! the definition's documentation. A property's type is its value's: `bool` for flags, `i64`
//! for counts, ticks and ids, `f64` for the others, `Option<Uuid>` for an entity (nil: none)
//! and `Option<Vec3>` for a position (none: unset).

use hybrid_abi::{self as abi, BlockPos, Uuid, Vec3};

use crate::error::{Error, ErrorCode, Result};
use crate::value::Value;

#[rustfmt::skip]
mod actions;
#[rustfmt::skip]
mod block;
#[rustfmt::skip]
mod block_actions;
#[rustfmt::skip]
mod entity;
#[rustfmt::skip]
mod player;
#[rustfmt::skip]
mod world;

/// The Rust type of a property's value.
pub trait PropValue: Sized {
    /// The value the host answered, converted; `InvalidArgument` for a value of another kind.
    fn from_value(value: Value) -> Result<Self>;
    /// The value to set.
    fn into_value(self) -> Value;
}

fn mismatch(value: &Value) -> Error {
    Error::new(
        ErrorCode::InvalidArgument,
        format!("the property's value has another type: {value:?}"),
    )
}

impl PropValue for bool {
    fn from_value(value: Value) -> Result<bool> {
        match value {
            Value::Bool(v) => Ok(v),
            Value::Int(v) => Ok(v != 0),
            Value::Float(v) => Ok(v != 0.0),
            other => Err(mismatch(&other)),
        }
    }

    fn into_value(self) -> Value {
        Value::Bool(self)
    }
}

impl PropValue for i64 {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a whole number the host sent as a float"
    )]
    fn from_value(value: Value) -> Result<i64> {
        match value {
            Value::Int(v) => Ok(v),
            Value::Bool(v) => Ok(i64::from(v)),
            Value::Float(v) if v.is_finite() => Ok(v as i64),
            other => Err(mismatch(&other)),
        }
    }

    fn into_value(self) -> Value {
        Value::Int(self)
    }
}

impl PropValue for f64 {
    fn from_value(value: Value) -> Result<f64> {
        value.as_f64().ok_or_else(|| mismatch(&value))
    }

    fn into_value(self) -> Value {
        Value::Float(self)
    }
}

impl PropValue for Option<Uuid> {
    fn from_value(value: Value) -> Result<Option<Uuid>> {
        match value {
            Value::Uuid(v) => Ok((v.to_u128() != 0).then_some(v)),
            Value::None => Ok(None),
            other => Err(mismatch(&other)),
        }
    }

    fn into_value(self) -> Value {
        Value::Uuid(self.unwrap_or(Uuid::NIL))
    }
}

impl PropValue for Option<Vec3> {
    fn from_value(value: Value) -> Result<Option<Vec3>> {
        match value {
            Value::Vec3(v) => Ok(Some(v)),
            Value::None => Ok(None),
            other => Err(mismatch(&other)),
        }
    }

    fn into_value(self) -> Value {
        self.map_or(Value::None, Value::Vec3)
    }
}

/// Something with properties: reads and writes one by its code.
pub(crate) trait Props {
    /// The property's value.
    fn prop(&self, prop: u32) -> Result<Value>;
    /// Sets the property.
    fn set_prop(&self, prop: u32, value: &Value) -> Result<()>;
}

/// Reads a typed property.
pub(crate) fn get<T: PropValue>(on: &impl Props, prop: u32) -> Result<T> {
    T::from_value(on.prop(prop)?)
}

/// Writes a typed property.
pub(crate) fn set<T: PropValue>(on: &impl Props, prop: u32, value: T) -> Result<()> {
    on.set_prop(prop, &value.into_value())
}

/// The methods of generated properties: `get name: T = CODE;` a getter, `set name: T = CODE;`
/// a setter.
macro_rules! prop_methods {
    (impl $ty:ident; $( $(#[doc = $doc:literal])* $kind:ident $name:ident : $t:ty = $code:expr; )*) => {
        impl $ty<'_> {
            $( $crate::props::prop_method! { [$(#[doc = $doc])*] $kind $name : $t = $code } )*
        }
    };
}

macro_rules! prop_method {
    ([$($m:tt)*] get $name:ident : $t:ty = $code:expr) => {
        $($m)*
        pub fn $name(&self) -> $crate::Result<$t> {
            $crate::props::get(self, $code)
        }
    };
    ([$($m:tt)*] set $name:ident : $t:ty = $code:expr) => {
        $($m)*
        pub fn $name(&self, value: $t) -> $crate::Result<()> {
            $crate::props::set(self, $code, value)
        }
    };
}

/// The constructors of generated actions: `impl Type;` then `name = CODE;`.
macro_rules! action_constructors {
    (impl $ty:ident; $( $(#[doc = $doc:literal])* $name:ident = $code:expr; )*) => {
        impl $crate::props::$ty {
            $(
                $(#[doc = $doc])*
                pub fn $name() -> $crate::props::$ty {
                    $crate::props::$ty::new($code)
                }
            )*
        }
    };
}

pub(crate) use {action_constructors, prop_method, prop_methods};

/// An action of an entity ([`EntityMut::act`](crate::EntityMut::act)): one of the named
/// constructors with what it takes (its documentation says which of `arg`, `target`, `pos`
/// and `data`).
#[derive(Clone, Debug)]
pub struct Action {
    code: u32,
    arg: i64,
    target: Uuid,
    pos: BlockPos,
    data: String,
}

impl Action {
    /// The action of a code ([`abi::entities::entity_action`]).
    pub fn new(code: u32) -> Action {
        Action {
            code,
            arg: 0,
            target: Uuid::NIL,
            pos: BlockPos { x: 0, y: 0, z: 0 },
            data: String::new(),
        }
    }

    /// The number the action takes.
    #[must_use]
    pub fn arg(mut self, arg: i64) -> Action {
        self.arg = arg;
        self
    }

    /// The entity the action is aimed at.
    #[must_use]
    pub fn target(mut self, target: Uuid) -> Action {
        self.target = target;
        self
    }

    /// The block the action is aimed at.
    #[must_use]
    pub fn pos(mut self, pos: BlockPos) -> Action {
        self.pos = pos;
        self
    }

    /// The text (SNBT) the action takes.
    #[must_use]
    pub fn data(mut self, data: impl Into<String>) -> Action {
        self.data = data.into();
        self
    }

    /// The record as the ABI passes it, borrowed from `self`.
    pub(crate) fn to_raw(&self) -> abi::entities::ActionSpec {
        abi::entities::ActionSpec {
            size: abi::size_of::<abi::entities::ActionSpec>(),
            action: self.code,
            arg: self.arg,
            target: self.target,
            pos: self.pos,
            data: abi::Str::new(&self.data),
        }
    }
}

/// An action of a block ([`BlockEntityMut::act`](crate::BlockEntityMut::act)): one of the
/// named constructors with what it takes (its documentation says which of `arg`, `target`,
/// `at` and `data`).
#[derive(Clone, Debug)]
pub struct BlockAction {
    code: u32,
    arg: i64,
    target: Uuid,
    at: BlockPos,
    data: String,
}

impl BlockAction {
    /// The action of a code ([`abi::blocks::block_action`]).
    pub fn new(code: u32) -> BlockAction {
        BlockAction {
            code,
            arg: 0,
            target: Uuid::NIL,
            at: BlockPos { x: 0, y: 0, z: 0 },
            data: String::new(),
        }
    }

    /// The number the action takes.
    #[must_use]
    pub fn arg(mut self, arg: i64) -> BlockAction {
        self.arg = arg;
        self
    }

    /// The entity the action is aimed at.
    #[must_use]
    pub fn target(mut self, target: Uuid) -> BlockAction {
        self.target = target;
        self
    }

    /// The second position the action takes.
    #[must_use]
    pub fn at(mut self, at: BlockPos) -> BlockAction {
        self.at = at;
        self
    }

    /// The text the action takes.
    #[must_use]
    pub fn data(mut self, data: impl Into<String>) -> BlockAction {
        self.data = data.into();
        self
    }

    /// The record as the ABI passes it, borrowed from `self`.
    pub(crate) fn to_raw(&self) -> abi::blocks::BlockActionSpec {
        abi::blocks::BlockActionSpec {
            size: abi::size_of::<abi::blocks::BlockActionSpec>(),
            action: self.code,
            arg: self.arg,
            target: self.target,
            at: self.at,
            data: abi::Str::new(&self.data),
        }
    }
}
