use crate::state::MobData;
use hybrid_base::Vec3;
use hybrid_item::effect::attribute::{Attribute, Modifier};
use hybrid_world::entity::Rotation;

/// The `attributes` a mob was given (by NBT or a base value change), which its save keeps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NbtAttributes(pub Vec<NbtAttribute>);

/// One `AttributeInstance.Packed`: the base value and the permanent modifiers.
#[derive(Clone, Debug, PartialEq)]
pub struct NbtAttribute {
    pub attribute: Attribute,
    pub base: f64,
    pub modifiers: Vec<Modifier>,
}

/// The common part of an entity loaded from NBT.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoadedEntity {
    pub pos: Vec3,
    pub velocity: Vec3,
    pub rot: Rotation,
    pub uuid: u128,
    pub on_ground: bool,
}

/// A mob loaded from entity NBT: what its entity starts with and its kind data.
#[derive(Debug)]
pub struct LoadedMob {
    pub pos: Vec3,
    pub velocity: Vec3,
    pub rot: Rotation,
    pub uuid: u128,
    pub on_ground: bool,
    pub data: MobData,
}
