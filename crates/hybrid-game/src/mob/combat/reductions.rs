//! What reduces a mob's damage after the plugins' damage event, for its modifiers.

use super::{DamageSource, Entities, EntityId, mob_armor_values, protection_with, tag};

/// What reduces a mob's damage after the plugins' damage event ([`super::actually_hurt`] and the
/// helmet of `apply_hit`), as it is now; none for other entities.
pub(super) fn of(
    data: Option<&hybrid_gamedata::GameData>,
    level: Option<&crate::state::Level>,
    ents: &Entities,
    types: &crate::state::damage::DamageTypes,
    target: EntityId,
    source: &DamageSource,
) -> crate::hooks::DamageReductions {
    let Some(m) = ents.mob(target) else {
        return crate::hooks::DamageReductions::default();
    };
    // `getDamageAfterMagicAbsorb`'s protection
    let bypasses = types.is(source.kind, tag::BYPASSES_EFFECTS)
        || types.is(source.kind, tag::BYPASSES_ENCHANTMENTS);
    let protection = if bypasses {
        0.0
    } else {
        protection_with(
            data,
            level,
            ents,
            types,
            target,
            source,
            &mut hybrid_gamedata::enchant::MetChances,
        )
    };
    let (armor, toughness) = mob_armor_values(data, m);
    crate::hooks::DamageReductions {
        protection,
        armor,
        toughness,
        resistance: m
            .effects
            .amplifier(crate::effect::MobEffect::RESISTANCE)
            .unwrap_or(-1),
        absorption: m.absorption,
        helmet: !m.equipment.get(crate::item::EquipmentSlot::Head).is_empty(),
    }
}
