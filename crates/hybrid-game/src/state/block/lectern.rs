use crate::item::ItemStack;

/// The data of a `LecternBlockEntity`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lectern {
    /// The book.
    pub book: ItemStack,
    /// `page`.
    pub page: i32,
    /// `pageCount`.
    pub page_count: i32,
}
