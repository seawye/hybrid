//! The blocks of a frame, shared page by page with the frame before (#675).

use std::sync::Arc;

/// Blocks per page.
const PAGE: usize = 4096;

/// The palette index of every block of a region, y, z, x order, in pages shared between
/// frames: a frame shares each page in which no block changed (and the whole list when none
/// did) with the frame before. A long replay of a large region keeps one copy of the region
/// plus the changed pages; a full copy per changed frame ran the session replay out of memory
/// (#675).
#[derive(Clone, Debug, Default)]
pub struct Blocks {
    len: usize,
    pages: Arc<Vec<Arc<Vec<u32>>>>,
}

impl Blocks {
    /// The blocks `all`, sharing the pages that equal those of `like` (and `like` itself when
    /// every page does).
    pub fn new(all: &[u32], like: &Self) -> Self {
        let same_len = all.len() == like.len;
        let mut shared = same_len;
        let pages: Vec<Arc<Vec<u32>>> = all
            .chunks(PAGE)
            .enumerate()
            .map(|(i, page)| match like.pages.get(i) {
                Some(old) if same_len && old.as_slice() == page => Arc::clone(old),
                _ => {
                    shared = false;
                    Arc::new(page.to_vec())
                }
            })
            .collect();
        if shared {
            return like.clone();
        }
        Self {
            len: all.len(),
            pages: Arc::new(pages),
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn get(&self, i: usize) -> Option<u32> {
        self.pages.get(i / PAGE)?.get(i % PAGE).copied()
    }

    /// Sets block `i` (copies only its page when that is shared); `None` outside the list.
    pub fn set(&mut self, i: usize, value: u32) -> Option<()> {
        if i >= self.len {
            return None;
        }
        let page = Arc::make_mut(&mut self.pages).get_mut(i / PAGE)?;
        *Arc::make_mut(page).get_mut(i % PAGE)? = value;
        Some(())
    }

    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        self.pages.iter().flat_map(|p| p.iter().copied())
    }
}

impl PartialEq for Blocks {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len
            && (Arc::ptr_eq(&self.pages, &other.pages)
                || self
                    .pages
                    .iter()
                    .zip(other.pages.iter())
                    .all(|(a, b)| Arc::ptr_eq(a, b) || a == b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_share_the_unchanged_pages() {
        let all: Vec<u32> = (0..10_000).map(|i| i % 7).collect();
        let first = Blocks::new(&all, &Blocks::default());
        let same = Blocks::new(&all, &first);
        assert!(Arc::ptr_eq(&first.pages, &same.pages));
        let mut changed = all.clone();
        changed[5000] = 99;
        let second = Blocks::new(&changed, &first);
        assert!(Arc::ptr_eq(&first.pages[0], &second.pages[0]));
        assert!(!Arc::ptr_eq(&first.pages[1], &second.pages[1]));
        let mut set = first.clone();
        set.set(5000, 99).unwrap();
        assert_eq!(set, second);
        assert_eq!(first.iter().collect::<Vec<_>>(), all);
        assert_eq!(second.get(5000), Some(99));
        assert!(set.set(10_000, 1).is_none());
    }
}
