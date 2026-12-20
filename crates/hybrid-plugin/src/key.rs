//! [`Key`]: types of blocks, items, entities, effects, attributes, biomes ... as numbers.

use std::fmt;

use hybrid_abi as abi;

use crate::error::Result;
use crate::raw;

/// A namespaced name (`minecraft:stone`) as a number of this server run: resolve it once (in
/// `load`) and compare keys as numbers. Never store the number: names stay, numbers do not.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(abi::Key);

impl Key {
    /// No key.
    pub const NONE: Key = Key(abi::key::NONE);

    /// The key of a name; `stone` is `minecraft:stone`.
    pub fn of(name: &str) -> Result<Key> {
        raw::data::key(name).map(Key)
    }

    /// The key of a Vanilla name ([`crate::keys`]): `Key::named(keys::block::STONE)`.
    pub fn named<R>(name: crate::keys::Name<R>) -> Result<Key> {
        Key::of(name.as_str())
    }

    /// The key of an ABI value.
    pub const fn from_raw(raw: abi::Key) -> Key {
        Key(raw)
    }

    /// The ABI value.
    pub const fn raw(self) -> abi::Key {
        self.0
    }

    /// Its name.
    pub fn name(self) -> Result<String> {
        raw::data::key_name(self.0)
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.name() {
            Ok(name) => write!(f, "Key({name})"),
            Err(_) => write!(f, "Key({})", self.0),
        }
    }
}
