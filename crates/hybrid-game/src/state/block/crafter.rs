use crate::item::ItemStack;

/// The data of a `CrafterBlockEntity`.
#[derive(Clone, Debug, PartialEq)]
pub struct Crafter {
    /// The grid.
    pub items: Box<[ItemStack]>,
    /// `containerData` slots 0–8: 1 for a disabled slot.
    pub disabled: [bool; 9],
    /// `containerData` slot 9.
    pub triggered: bool,
    /// `craftingTicksRemaining`.
    pub crafting_ticks: i32,
    /// `CustomName`.
    pub custom_name: Option<hybrid_protocol::text::Component>,
    /// `LootTable` not rolled yet.
    pub loot_table: Option<String>,
    /// `LootTableSeed`.
    pub loot_seed: i64,
    /// `lock` (`LockCode`).
    pub lock: Option<hybrid_nbt::Tag>,
}
