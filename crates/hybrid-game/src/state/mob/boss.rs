/// The kind specific state of a boss (`None` for other mobs).
#[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
pub enum Ext {
    #[default]
    None,
    Guardian(Box<guardian::State>),
    Wither(Box<wither::State>),
    Dragon(Box<dragon::State>),
    Warden(Box<warden::State>),
}
pub(crate) mod dragon;
pub(crate) mod guardian;
pub(crate) mod special;
pub(crate) mod warden;
pub(crate) mod wither;
