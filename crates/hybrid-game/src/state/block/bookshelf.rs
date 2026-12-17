use crate::item::ItemStack;

/// The data of a `ChiseledBookShelfBlockEntity`.
#[derive(Clone, Debug, PartialEq)]
pub struct Bookshelf {
    /// The six slots (one book each).
    pub items: Box<[ItemStack]>,
    /// `last_interacted_slot` (-1: none).
    pub last_interacted_slot: i32,
}
