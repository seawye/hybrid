//! Entity type facts and attributes.

pub use crate::generated::entities::{ATTRIBUTES, ENTITY_TYPES, ids};

/// An entity type (registry id of `minecraft:entity_type`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct EntityTypeId(pub u16);

/// Static facts of an entity type.
#[derive(Debug)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the independent flags of Vanilla's `EntityType` builder"
)]
pub struct EntityTypeInfo {
    pub name: &'static str,
    /// Mob category (`monster`, `creature`, `misc`, …).
    pub category: &'static str,
    pub width: f32,
    pub height: f32,
    pub eye_height: f32,
    pub fixed_size: bool,
    pub fire_immune: bool,
    pub summonable: bool,
    pub can_spawn_far_from_player: bool,
    /// Client tracking range in chunks.
    pub tracking_range: u32,
    /// Ticks between movement updates (`i32::MAX` = never).
    pub update_interval: i32,
    pub track_deltas: bool,
    /// Default attribute base values: (attribute id, base value).
    pub attributes: &'static [(u16, f64)],
    /// The passenger points of the type's dimensions (`EntityAttachment.PASSENGER`; the
    /// fallback is the top of the box).
    pub passenger_attachments: &'static [[f64; 3]],
    /// The vehicle point (`EntityAttachment.VEHICLE`, the feet unless set).
    pub vehicle_attachment: [f64; 3],
    /// `BABY_DIMENSIONS` of the type's class, when it has its own (else a baby is the type's
    /// dimensions at the age scale).
    pub baby: Option<BabyDimensions>,
}

/// Own dimensions of a baby (`BABY_DIMENSIONS`) with their attachment points.
#[derive(Debug)]
pub struct BabyDimensions {
    pub width: f32,
    pub height: f32,
    pub eye_height: f32,
    pub passenger_attachments: &'static [[f64; 3]],
    pub vehicle_attachment: [f64; 3],
}

/// An attribute (registry id of `minecraft:attribute`) with its default.
#[derive(Debug)]
pub struct AttributeInfo {
    pub name: &'static str,
    pub default: f64,
    pub syncable: bool,
    /// `Attribute.Sentiment` in lower case: `positive`, `neutral` or `negative`.
    pub sentiment: &'static str,
}

impl EntityTypeId {
    #[inline]
    pub fn info(self) -> &'static EntityTypeInfo {
        &ENTITY_TYPES[usize::from(self.0)]
    }

    #[inline]
    pub fn name(self) -> &'static str {
        self.info().name
    }

    /// `entity instanceof LivingEntity` by type: exactly the types with attributes (players,
    /// armor stands, mannequins, every mob, also the `misc` ones like villagers and golems).
    #[inline]
    pub fn is_living(self) -> bool {
        !self.info().attributes.is_empty()
    }

    /// Looks an entity type up by its registry name.
    pub fn by_name(name: &str) -> Option<Self> {
        crate::registry::ENTITY_TYPE.id(name).map(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(entity: &str, attribute: &str) -> f64 {
        let id = ATTRIBUTES
            .iter()
            .position(|a| a.name == attribute)
            .and_then(|i| u16::try_from(i).ok())
            .expect("attribute");
        let info = EntityTypeId::by_name(entity).expect("entity").info();
        info.attributes
            .iter()
            .find(|(a, _)| *a == id)
            .map(|&(_, v)| v)
            .expect("base value")
    }

    /// Float attribute values Vanilla widens to double (`0.23F`, `0.42F`) reach the tables
    /// bit-exactly: the data pipeline parses the extractor's 17 digits correctly rounded.
    #[test]
    fn float_attributes_are_bit_exact() {
        assert_eq!(
            base("minecraft:sheep", "minecraft:movement_speed").to_bits(),
            f64::from(0.23_f32).to_bits()
        );
        assert_eq!(
            base("minecraft:sheep", "minecraft:jump_strength").to_bits(),
            f64::from(0.42_f32).to_bits()
        );
    }
}
