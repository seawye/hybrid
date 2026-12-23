//! The limit of the work one value may cost to decode. Texts hold items (`show_item` hovers) and
//! items hold texts, other items and predicates, so their decoders call each other: they share
//! one [`Work`] and pass on where they are ([`At`]), and nothing nested starts over.

use std::cell::Cell;

use hybrid_nbt::Budget;

use crate::codec::Error;
use crate::components::MAX_NESTING;
use crate::text::MAX_DEPTH;

/// Most nodes (texts, component values and the parts they are made of) of one item stack from a
/// client. Vanilla only bounds the bytes; [`crate::item::MAX_PATCH_BYTES`] of ordinary styled
/// text and items stay below.
pub const CLIENT_NODES: u32 = 16_384;

/// The nodes a decode may still visit.
#[derive(Debug)]
pub struct Work {
    left: Cell<u32>,
    /// Whether a client sent the data: its NBT keeps Vanilla's network quota.
    client: bool,
}

impl Work {
    /// Work of at most `nodes` nodes.
    pub const fn new(nodes: u32) -> Self {
        Self {
            left: Cell::new(nodes),
            client: false,
        }
    }

    /// The limit of one item stack from a client ([`CLIENT_NODES`]).
    pub const fn client() -> Self {
        Self {
            left: Cell::new(CLIENT_NODES),
            client: true,
        }
    }

    /// For data of the server itself (worlds, data packs, plugins), which must never be lost to
    /// a limit: the work is linear in its size, the nesting is bounded all the same.
    pub const fn stored() -> Self {
        Self::new(u32::MAX)
    }

    /// The budget of one NBT tag in a value of `len` bytes: 2 MiB from a client
    /// (`NbtAccounter.defaultQuota`), else as large as the value is. Vanilla reads its own data
    /// with the persistent codecs, which have no quota.
    pub(crate) fn nbt(&self, len: usize) -> Budget {
        if self.client {
            Budget::network()
        } else {
            Budget::input(len)
        }
    }

    /// Nodes left.
    pub fn left(&self) -> u32 {
        self.left.get()
    }

    /// Counts `nodes` more nodes.
    pub(crate) fn charge(&self, nodes: usize) -> Result<(), Error> {
        let left = u32::try_from(nodes)
            .ok()
            .and_then(|n| self.left.get().checked_sub(n));
        self.left.set(left.unwrap_or(0));
        left.map(drop)
            .ok_or(Error::Invalid("too many nested values"))
    }
}

/// A place in a value being decoded: its shared [`Work`] and how deep it is.
#[derive(Debug, Clone, Copy)]
pub(crate) struct At<'w> {
    pub work: &'w Work,
    /// Levels of text components around it, at most [`MAX_DEPTH`].
    pub text: usize,
    /// Levels of component values around it, at most [`MAX_NESTING`].
    pub nesting: u32,
    /// Whether the decoded value is only checked and then dropped, so nothing opaque has to be
    /// copied into it.
    pub check_only: bool,
}

impl<'w> At<'w> {
    /// The start of a value.
    pub(crate) const fn start(work: &'w Work) -> Self {
        Self {
            work,
            text: 0,
            nesting: 0,
            check_only: false,
        }
    }

    /// Counts one text component; the place of what it holds. `None` past a limit.
    pub(crate) fn text_node(self) -> Option<Self> {
        if self.text > MAX_DEPTH {
            return None;
        }
        self.work.charge(1).ok()?;
        Some(Self {
            text: self.text.saturating_add(1),
            ..self
        })
    }

    /// The place of component values one level deeper; fails past [`MAX_NESTING`].
    pub(crate) fn deeper(self) -> Result<Self, Error> {
        let nesting = self.nesting.saturating_add(1);
        if nesting > MAX_NESTING {
            return Err(Error::Invalid("component values nested too deeply"));
        }
        Ok(Self { nesting, ..self })
    }
}
