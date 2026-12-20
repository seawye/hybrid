//! Typed handles of Vanilla's built-in tags of every registry with tags (`item::LOGS` is an
//! [`ItemTag`], `damage_type::IS_FIRE` a [`DamageTypeTag`], `biome::IS_OCEAN` a [`BiomeTag`]),
//! generated from the pinned version: a misspelt or removed tag does not compile. A handle is
//! the tag's number among the built-in tags of its registry. For items, blocks and entity types
//! the game data resolves the loaded members of every tag once per (re)load, so testing a
//! handle needs no name lookup; the other registries' handles name their tag ([`BiomeTag::name`])
//! for the lookups by name.

macro_rules! tag_type {
    ($ty:ident, $module:ident, $registry:literal) => {
        #[doc = concat!("A built-in `", $registry, "` tag.")]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $ty(pub(crate) u16);

        impl $ty {
            /// The registry of the tags.
            pub const REGISTRY: &'static str = $registry;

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
            pub const fn name(self) -> &'static str {
                // A handle is always one of the generated tags.
                $module::NAMES[self.index()]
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

        #[doc = concat!("The built-in `", $registry, "` tags.")]
        pub mod $module {
            pub use crate::generated::tags::$module::*;
        }
    };
}

crate::generated::tags::for_each_registry!(tag_type);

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
