//! The names of the entries of every registry as constants, generated from the pinned version:
//! the static registries (`sound_event::ENTITY_HORSE_AMBIENT`, `attribute::MAX_HEALTH`) and
//! the built-in entries of the data-driven ones (`damage_type::IN_FIRE`,
//! `worldgen::biome::LUSH_CAVES`), and the registry names (`registry::WORLDGEN_BIOME`). Code
//! names Vanilla's entries by these instead of string literals: a misspelt name, or one a new
//! version removes or renames, does not compile (`cargo xtask lints` rejects new literals).

pub use crate::generated::names::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(
            sound_event::ENTITY_HORSE_AMBIENT,
            "minecraft:entity.horse.ambient"
        );
        assert_eq!(worldgen::biome::LUSH_CAVES, "minecraft:lush_caves");
        assert_eq!(registry::WORLDGEN_BIOME, "minecraft:worldgen/biome");
        assert_eq!(damage_type::IN_FIRE, "minecraft:in_fire");
    }
}
