use crate::state::mob::boss::{dragon, wither};

/// The kind data of a special entity.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub enum SpecialData {
    WitherSkull(Box<wither::Skull>),
    EndCrystal(Box<dragon::Crystal>),
    DragonFireball(Box<dragon::Fireball>),
    ThrownPotion(Box<crate::state::effect::thrown::ThrownPotion>),
    OminousItemSpawner(Box<crate::state::block::trial_spawner::ominous::OminousItemSpawner>),
}
