//! Block arrays of earlier plugin calls, kept per thread for the next: a populate area is a few
//! megabytes, which a fresh allocation would zero (or fault in) for every chunk only to have
//! them overwritten by the chunks' blocks.

use std::cell::RefCell;

/// At most this many arrays are kept per thread: one populate call's worth.
const KEPT: usize = super::POPULATE_BATCH;

thread_local! {
    static SPARE: RefCell<Vec<Vec<u32>>> = const { RefCell::new(Vec::new()) };
}

/// An array of `len` entries whose contents are unspecified: the caller writes every entry
/// before it reads one.
pub(super) fn take(len: usize) -> Vec<u32> {
    let mut blocks = SPARE
        .with(|spare| {
            let mut spare = spare.borrow_mut();
            // One of the same length if there is one, else one large enough (populate areas
            // and single chunks alternate): growing an array fills the new part.
            let fit = spare
                .iter()
                .position(|b| b.len() == len)
                .or_else(|| spare.iter().position(|b| b.capacity() >= len));
            fit.or(spare.len().checked_sub(1))
                .map(|i| spare.swap_remove(i))
        })
        .unwrap_or_default();
    blocks.resize(len, 0);
    blocks.truncate(len);
    blocks
}

/// Gives arrays of [`take`] back for reuse.
pub(super) fn give(arrays: impl IntoIterator<Item = Vec<u32>>) {
    SPARE.with(|spare| {
        let mut spare = spare.borrow_mut();
        for blocks in arrays {
            if spare.len() < KEPT {
                spare.push(blocks);
            }
        }
    });
}
