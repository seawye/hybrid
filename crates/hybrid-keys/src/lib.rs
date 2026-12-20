//! Vanilla's names as typed constants: the entries of every registry (`block::STONE`,
//! `worldgen::biome::LUSH_CAVES`, `sound_event::ENTITY_HORSE_AMBIENT`) and the built-in tags
//! (`tag::block::LOGS`), for the Minecraft version the server runs.
//!
//! A constant is a [`Name`] of its registry ([`registry`]): a misspelt name does not compile,
//! and a function that wants a block name does not take an item's. Names are resolved by the
//! server at run time like any other name (`hybrid_plugin::Key::named`); this crate has no
//! numbers and no dependencies, so native and WebAssembly plugins use it alike.
//!
//! The list (`names.txt`) is written by `cargo xtask keys` from the pinned Vanilla data. A name
//! a later Minecraft version removes or renames stays, `#[deprecated]`, until the next major
//! version of the plugin ABI: resolving it then fails at run time like any unknown name.

#![no_std]

use core::fmt;
use core::marker::PhantomData;

/// A name in the registry `R` ([`registry`]), or of a tag of it (`Name<Tag<R>>`).
pub struct Name<R> {
    name: &'static str,
    registry: PhantomData<fn() -> R>,
}

/// The tags of the registry `R`: `Name<Tag<registry::Block>>` names a block tag.
#[derive(Debug)]
pub struct Tag<R>(PhantomData<fn() -> R>);

impl<R> Name<R> {
    /// A name (`minecraft:stone`; a tag's without `#`).
    #[must_use]
    pub const fn new(name: &'static str) -> Name<R> {
        Name {
            name,
            registry: PhantomData,
        }
    }

    /// The qualified name (`minecraft:stone`; a tag's without `#`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.name
    }
}

impl<R> Clone for Name<R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R> Copy for Name<R> {}

impl<R> PartialEq for Name<R> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl<R> Eq for Name<R> {}

impl<R> core::hash::Hash for Name<R> {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

impl<R> AsRef<str> for Name<R> {
    fn as_ref(&self) -> &str {
        self.name
    }
}

impl<R> fmt::Debug for Name<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Name({})", self.name)
    }
}

impl<R> fmt::Display for Name<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

#[allow(missing_docs, clippy::all, reason = "generated from names.txt")]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/keys.rs"));
}

pub use generated::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_typed_by_registry() {
        assert_eq!(block::STONE.as_str(), "minecraft:stone");
        assert_eq!(worldgen::biome::LUSH_CAVES.as_str(), "minecraft:lush_caves");
        assert_eq!(tag::block::LOGS.as_str(), "minecraft:logs");
        let item: Name<registry::Item> = item::STONE;
        assert_eq!(item.as_str(), block::STONE.as_str());
    }
}
