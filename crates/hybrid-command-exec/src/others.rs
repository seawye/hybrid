//! The other worlds' levels a command execution reaches ([`OtherLevels`]), each borrowed for
//! one access at a time.

use crate::{NoOtherLevels, WorldId};

/// The levels of the other worlds by world index: what a world's tick sees of the others when
/// the dimensions tick one after another (Vanilla's order). None at hand in parallel mode and
/// in work between the ticks: what leaves the world then runs there later.
///
/// Each access borrows its level only while it lasts ([`LevelSlots`]): a plugin call from an
/// event the execution fires reaches the levels it does not use at that moment through their
/// slots, and gets the refusal of a world in use for the one it does.
#[derive(Clone, Copy)]
pub struct OtherLevels<'a>(&'a dyn LevelSlots);

impl std::fmt::Debug for OtherLevels<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OtherLevels").finish_non_exhaustive()
    }
}

impl<'a> OtherLevels<'a> {
    /// The levels `slots` lends.
    pub fn new(slots: &'a dyn LevelSlots) -> Self {
        OtherLevels(slots)
    }

    /// No other levels at hand.
    pub fn none() -> Self {
        OtherLevels(&NoOtherLevels)
    }

    /// Whether the level of world `index` is at hand (used or not).
    pub fn has(&self, index: usize) -> bool {
        self.0.has(index)
    }

    /// The level of world `index` for one access, when it is at hand and not in use.
    pub fn level(&self, index: usize) -> Option<std::cell::RefMut<'a, hybrid_game::level::Level>> {
        self.0.level(index)
    }

    /// The number of world indices.
    pub fn world_count(&self) -> usize {
        self.0.world_count()
    }
}

/// The other worlds' levels by world index, each lent for one access at a time: the borrow of
/// a level ends with its guard, and while a level is borrowed it is not lent again
/// ([`std::cell::RefCell`] semantics). Plugin calls of the same thread reach the levels not in
/// use through the same cells (the server's idle worlds).
pub trait LevelSlots {
    /// Whether the level of world `index` is at hand (used or not).
    fn has(&self, index: usize) -> bool;
    /// The level of world `index` for one access, when it is at hand and not in use.
    fn level(&self, index: usize) -> Option<std::cell::RefMut<'_, hybrid_game::level::Level>>;
    /// The number of world indices.
    fn world_count(&self) -> usize;
}

/// A level an [`Env`] uses: its own (borrowed with the execution) or another world's (borrowed
/// for this access).
#[derive(Debug)]
pub enum LevelGuard<'e> {
    Own(&'e mut hybrid_game::level::Level),
    Other(std::cell::RefMut<'e, hybrid_game::level::Level>),
}

impl std::ops::Deref for LevelGuard<'_> {
    type Target = hybrid_game::level::Level;
    fn deref(&self) -> &Self::Target {
        match self {
            LevelGuard::Own(level) => level,
            LevelGuard::Other(level) => level,
        }
    }
}

impl std::ops::DerefMut for LevelGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            LevelGuard::Own(level) => level,
            LevelGuard::Other(level) => level,
        }
    }
}

/// A level an [`Env`] reads: its own or another world's (borrowed for this access).
#[derive(Debug)]
pub enum LevelRead<'e> {
    Own(&'e hybrid_game::level::Level),
    Other(std::cell::RefMut<'e, hybrid_game::level::Level>),
}

impl std::ops::Deref for LevelRead<'_> {
    type Target = hybrid_game::level::Level;
    fn deref(&self) -> &Self::Target {
        match self {
            LevelRead::Own(level) => level,
            LevelRead::Other(level) => level,
        }
    }
}

/// The other levels of an execution moved to another world ([`Env::at`]): the level it left,
/// lent like the others, and the rest as before.
pub(crate) struct LeftLevels<'e> {
    pub(crate) left: WorldId,
    pub(crate) level: std::cell::RefCell<&'e mut hybrid_game::level::Level>,
    pub(crate) rest: OtherLevels<'e>,
}

impl LevelSlots for LeftLevels<'_> {
    fn has(&self, index: usize) -> bool {
        index == self.left.index() || self.rest.has(index)
    }

    fn level(&self, index: usize) -> Option<std::cell::RefMut<'_, hybrid_game::level::Level>> {
        if index == self.left.index() {
            let level = self.level.try_borrow_mut().ok()?;
            return Some(std::cell::RefMut::map(level, |level| &mut **level));
        }
        self.rest.level(index)
    }

    fn world_count(&self) -> usize {
        self.rest.world_count().max(self.left.index() + 1)
    }
}

impl LevelSlots for NoOtherLevels {
    fn has(&self, _index: usize) -> bool {
        false
    }

    fn level(&self, _index: usize) -> Option<std::cell::RefMut<'_, hybrid_game::level::Level>> {
        None
    }

    fn world_count(&self) -> usize {
        0
    }
}
