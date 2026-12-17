//! What crafting leaves in the grid: the crafting remainders of items.

use super::CraftingInput;
use hybrid_item::item::ItemStack;

/// Items whose crafting leaves something behind (`Item.Properties.craftRemainder`).
pub fn crafting_remainder(item: u16) -> Option<u16> {
    use hybrid_data::item::ids;
    let i = hybrid_data::item::ItemId(item);
    if i == ids::WATER_BUCKET || i == ids::LAVA_BUCKET || i == ids::MILK_BUCKET {
        Some(ids::BUCKET.0)
    } else if i == ids::DRAGON_BREATH || i == ids::HONEY_BOTTLE {
        Some(ids::GLASS_BOTTLE.0)
    } else {
        None
    }
}

/// `CraftingRecipe.defaultCraftingReminder`: the crafting remainder of every input stack.
pub fn default_remainders(input: &CraftingInput) -> Vec<ItemStack> {
    input
        .items
        .iter()
        .map(|s| {
            if s.is_empty() {
                return ItemStack::EMPTY;
            }
            crafting_remainder(s.item).map_or(ItemStack::EMPTY, |r| ItemStack::new(r, 1))
        })
        .collect()
}
