use crate::item::ItemStack;
use hybrid_base::Direction;

/// The data of a `BrushableBlockEntity`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brushable {
    /// `brushCount`.
    pub brush_count: i32,
    /// `brushCountResetsAtTick`.
    pub resets_at: i64,
    /// `coolDownEndsAtTick`.
    pub cooldown_ends_at: i64,
    /// The uncovered item.
    pub item: ItemStack,
    /// `hit_direction`.
    pub hit_direction: Option<Direction>,
    /// `LootTable` not rolled yet.
    pub loot_table: Option<String>,
    /// `LootTableSeed`.
    pub loot_seed: i64,
}
