//! [`Listeners`]: a player's listening criteria of one trigger type as a shared list and the
//! player's differences to it.

use crate::state::advancements::progress::Listeners;
use std::sync::Arc;

type Entry = (u32, u16);

impl Listeners {
    /// The list of everyone without differences.
    pub(crate) fn shared(list: Arc<Vec<Entry>>) -> Listeners {
        Listeners {
            shared: list,
            removed: Vec::new(),
            added: Vec::new(),
        }
    }

    /// `own` (sorted) as differences to `base` while they are few, otherwise as a list of its
    /// own.
    pub(crate) fn rebased(mut own: Vec<Entry>, base: &Arc<Vec<Entry>>) -> Listeners {
        let (mut removed, mut added) = (Vec::new(), Vec::new());
        let (mut b, mut o) = (
            base.iter().copied().peekable(),
            own.iter().copied().peekable(),
        );
        loop {
            match (b.peek().copied(), o.peek().copied()) {
                (Some(x), Some(y)) if x == y => {
                    b.next();
                    o.next();
                }
                (Some(x), Some(y)) if x < y => {
                    removed.push(x);
                    b.next();
                }
                (Some(x), None) => {
                    removed.push(x);
                    b.next();
                }
                (_, Some(y)) => {
                    added.push(y);
                    o.next();
                }
                (None, None) => break,
            }
        }
        let mut me = Listeners {
            shared: Arc::clone(base),
            removed,
            added,
        };
        if me.too_different() {
            own.shrink_to_fit();
            me = Listeners::shared(Arc::new(own));
        }
        me
    }

    pub(crate) fn len(&self) -> usize {
        self.shared
            .len()
            .saturating_add(self.added.len())
            .saturating_sub(self.removed.len())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The entries in order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = Entry> + '_ {
        let mut removed = self.removed.iter().peekable();
        let kept = self.shared.iter().copied().filter(move |e| {
            while removed.next_if(|r| *r < e).is_some() {}
            removed.next_if(|r| *r == e).is_none()
        });
        Merged {
            a: kept.peekable(),
            b: self.added.iter().copied().peekable(),
        }
    }

    /// Adds `entry` if missing.
    pub(crate) fn insert(&mut self, entry: Entry) {
        if let Some(own) = self.own() {
            if let Err(at) = own.binary_search(&entry) {
                own.insert(at, entry);
            }
        } else if let Ok(at) = self.removed.binary_search(&entry) {
            self.removed.remove(at);
        } else if self.shared.binary_search(&entry).is_err()
            && let Err(at) = self.added.binary_search(&entry)
        {
            self.added.insert(at, entry);
            self.settle();
        }
    }

    /// Removes `entry` if present.
    pub(crate) fn remove(&mut self, entry: Entry) {
        if let Some(own) = self.own() {
            if let Ok(at) = own.binary_search(&entry) {
                own.remove(at);
            }
        } else if let Ok(at) = self.added.binary_search(&entry) {
            self.added.remove(at);
        } else if self.shared.binary_search(&entry).is_ok()
            && let Err(at) = self.removed.binary_search(&entry)
        {
            self.removed.insert(at, entry);
            self.settle();
        }
    }

    /// The list as the player's own when nobody shares it (the differences folded in).
    fn own(&mut self) -> Option<&mut Vec<Entry>> {
        Arc::get_mut(&mut self.shared)?;
        if !self.removed.is_empty() || !self.added.is_empty() {
            *self = Listeners::shared(Arc::new(self.iter().collect()));
        }
        Arc::get_mut(&mut self.shared)
    }

    /// Takes a list of its own once the differences cost about as much.
    fn settle(&mut self) {
        if self.too_different() {
            *self = Listeners::shared(Arc::new(self.iter().collect()));
        }
    }

    fn too_different(&self) -> bool {
        self.removed
            .len()
            .saturating_add(self.added.len())
            .saturating_mul(2)
            > self.shared.len()
    }
}

/// Two sorted, disjoint sequences in order.
struct Merged<A: Iterator<Item = Entry>, B: Iterator<Item = Entry>> {
    a: std::iter::Peekable<A>,
    b: std::iter::Peekable<B>,
}

impl<A: Iterator<Item = Entry>, B: Iterator<Item = Entry>> Iterator for Merged<A, B> {
    type Item = Entry;

    fn next(&mut self) -> Option<Entry> {
        match (self.a.peek(), self.b.peek()) {
            (Some(x), Some(y)) if y < x => self.b.next(),
            (Some(_), _) => self.a.next(),
            (None, _) => self.b.next(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(l: &Listeners) -> Vec<Entry> {
        l.iter().collect()
    }

    #[test]
    fn differences_follow_a_shared_list_like_a_list_of_its_own() {
        let base = Arc::new(vec![(1, 0), (2, 0), (2, 1), (5, 0), (7, 3), (9, 0)]);
        let mut shared = Listeners::shared(Arc::clone(&base));
        let mut own = (*base).clone();
        let steps: [(bool, Entry); 8] = [
            (false, (2, 1)),
            (true, (3, 0)),
            (false, (9, 0)),
            (true, (2, 1)),
            (true, (0, 0)),
            (false, (3, 0)),
            (true, (10, 0)),
            (false, (1, 0)),
        ];
        for (add, e) in steps {
            if add {
                shared.insert(e);
                if let Err(at) = own.binary_search(&e) {
                    own.insert(at, e);
                }
            } else {
                shared.remove(e);
                if let Ok(at) = own.binary_search(&e) {
                    own.remove(at);
                }
            }
            assert_eq!(list(&shared), own);
            assert_eq!(shared.len(), own.len());
        }
        // Many differences: the player takes a list of its own, the shared one is untouched.
        assert_eq!(shared.removed.len() + shared.added.len(), 0);
        assert_eq!(base.len(), 6);
        let rebased = Listeners::rebased(vec![(1, 0), (2, 0), (2, 1), (5, 0), (9, 0)], &base);
        assert!(Arc::ptr_eq(&rebased.shared, &base));
        assert_eq!(rebased.removed, vec![(7, 3)]);
        assert_eq!(list(&rebased), vec![(1, 0), (2, 0), (2, 1), (5, 0), (9, 0)]);
    }
}
