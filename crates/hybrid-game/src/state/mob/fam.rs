/// The kind state of a family mob.
#[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
pub enum Ext {
    #[default]
    None,
    /// A classic kind with state of its own (creeper, sheep, chicken, enderman).
    Classic(classic::State),
    Undead(undead::State),
    Brainy(brainy::State),
    Mount(mount::State),
    /// Boxed: the records are large and most mobs are of other families.
    Illager(Box<illager::State>),
    Companion(Box<companion::State>),
    Wildlife(Box<wildlife::State>),
    /// Armor stands and mannequins.
    Decor(Box<crate::state::decoration::stand::State>),
    Village(Box<village::State>),
}

/// A goal of a family.
#[derive(Clone, Copy, Debug)]
pub enum FamGoal {
    Undead(undead::Goal),
    Illager(illager::Goal),
    Brainy(brainy::Goal),
    Mount(mount::Goal),
    Companion(companion::Goal),
    Wildlife(wildlife::Goal),
    Village(village::Goal),
}
pub(crate) mod brainy;
pub(crate) mod classic;
pub(crate) mod companion;
pub(crate) mod illager;
pub(crate) mod mount;
pub(crate) mod undead;
pub(crate) mod village;
pub(crate) mod wildlife;
