use crate::item::ItemStack;

/// The data of a `DecoratedPotBlockEntity`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DecoratedPot {
    /// `sherds` (a `minecraft:pot_decorations` value; `None` for no decorations).
    pub sherds: Option<Box<[u8]>>,
    /// The stack inside.
    pub item: ItemStack,
    /// `LootTable` not rolled yet.
    pub loot_table: Option<String>,
    /// `LootTableSeed`.
    pub loot_seed: i64,
}
