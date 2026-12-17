//! Typed handles of Vanilla's built-in tags of the registries code tests (`minecraft:item`,
//! `minecraft:block`, `minecraft:entity_type`), generated from the pinned version: a misspelt
//! tag does not compile. A handle is the tag's number among the built-in tags of its registry;
//! the game data resolves the loaded members of every tag once per (re)load, so testing a
//! handle needs no name lookup.

macro_rules! tag_type {
    ($(#[$doc:meta])* $ty:ident, $module:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $ty(pub(crate) u16);

        impl $ty {
            /// The number of built-in tags of the registry.
            pub const COUNT: usize = $module::NAMES.len();

            /// The tag's number (`0..COUNT`).
            #[inline]
            #[must_use]
            pub const fn index(self) -> usize {
                self.0 as usize
            }

            /// The tag of number `index`, if it is one.
            #[must_use]
            pub fn from_index(index: usize) -> Option<Self> {
                (index < Self::COUNT)
                    .then(|| u16::try_from(index).ok().map(Self))
                    .flatten()
            }

            /// The tag's qualified name (`minecraft:logs`, without `#`).
            #[must_use]
            pub fn name(self) -> &'static str {
                $module::NAMES.get(self.index()).copied().unwrap_or_default()
            }

            /// The built-in tag `name` (qualified, without `#`), if it is one.
            #[must_use]
            pub fn by_name(name: &str) -> Option<Self> {
                $module::NAMES
                    .binary_search(&name)
                    .ok()
                    .and_then(Self::from_index)
            }
        }
    };
}

tag_type!(
    /// A built-in `minecraft:item` tag.
    ItemTag,
    item
);
tag_type!(
    /// A built-in `minecraft:block` tag.
    BlockTag,
    block
);
tag_type!(
    /// A built-in `minecraft:entity_type` tag.
    EntityTypeTag,
    entity_type
);

/// The built-in `minecraft:item` tags (`item::LOGS`).
pub mod item {
    pub use crate::generated::tags::item::*;
}

/// The built-in `minecraft:block` tags (`block::LOGS`).
pub mod block {
    pub use crate::generated::tags::block::*;
}

/// The built-in `minecraft:entity_type` tags (`entity_type::UNDEAD`).
pub mod entity_type {
    pub use crate::generated::tags::entity_type::*;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        assert_eq!(item::LOGS.name(), "minecraft:logs");
        assert_eq!(ItemTag::by_name("minecraft:logs"), Some(item::LOGS));
        assert_eq!(BlockTag::by_name("minecraft:no_such_tag"), None);
        assert_eq!(
            EntityTypeTag::by_name(entity_type::UNDEAD.name()),
            Some(entity_type::UNDEAD)
        );
    }
}
