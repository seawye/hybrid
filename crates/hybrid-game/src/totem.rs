//! Totems of undying (`death_protection`, `LivingEntity.checkTotemDeathProtection`): a living
//! entity about to die from damage that does not bypass invulnerability uses up the first
//! death protection item in its hands, keeps one health point, gets the item's death effects
//! (the totem: no effects, then Regeneration II, Absorption II and Fire Resistance; from the
//! stack's patch or the item's default component) and shows
//! the totem animation (entity event 35).

use hybrid_data::names;
use hybrid_protocol::codec::Reader;
use hybrid_protocol::packets::play::clientbound::EntityEvent;
use hybrid_world::entity::EntityId;

use crate::item::{self, EquipmentSlot, ItemStack};
use crate::output::Effect;
use crate::status::EffectHost;
use crate::status::consume::ConsumeEffect;
use hybrid_item::damage::{DamageKind, DamageTypes, tag};

/// The death effects of a stack's `death_protection` component, `None` without one.
pub fn death_protection(
    data: Option<&hybrid_gamedata::GameData>,
    stack: &ItemStack,
) -> Option<Vec<ConsumeEffect>> {
    if stack.is_empty() {
        return None;
    }
    let id = hybrid_data::registry::DATA_COMPONENT_TYPE
        .id(names::data_component_type::DEATH_PROTECTION)?;
    if let Some(p) = stack.patch() {
        if let Some(v) = p.get(id) {
            return Some(decode_effects(data, v));
        }
        if p.is_removed(id) {
            return None;
        }
    }
    item::item_id(stack)
        .info()
        .death_protection
        .map(hybrid_item::consumable::default_effects)
}

/// `DeathProtection.STREAM_CODEC`: the list of consume effects.
fn decode_effects(data: Option<&hybrid_gamedata::GameData>, bytes: &[u8]) -> Vec<ConsumeEffect> {
    hybrid_item::consumable::read_effects(data, &mut Reader::new(bytes)).unwrap_or_default()
}

/// Whether damage of `kind` may be survived with a totem.
pub fn can_protect(types: &DamageTypes, kind: DamageKind) -> bool {
    !types.is(kind, tag::BYPASSES_INVULNERABILITY)
}

/// The first hand (main, then off hand) that holds a death protection item, with its effects.
pub fn protecting_hand(
    data: Option<&hybrid_gamedata::GameData>,
    main: &ItemStack,
    off: &ItemStack,
) -> Option<(EquipmentSlot, Vec<ConsumeEffect>)> {
    death_protection(data, main)
        .map(|e| (EquipmentSlot::MainHand, e))
        .or_else(|| death_protection(data, off).map(|e| (EquipmentSlot::OffHand, e)))
}

/// `DeathProtection.applyEffects` on an effect host (`random` rolls the probabilities): the
/// effects that touch the status effects, `play_sound` through `sound`
/// (`PlaySoundConsumeEffect`) and `teleport_randomly` (diameter, directional particles)
/// through `teleport`.
pub fn apply_effects(
    data: Option<&hybrid_gamedata::GameData>,
    effects: &[ConsumeEffect],
    kind: hybrid_data::entity::EntityTypeId,
    host: &mut dyn EffectHost,
    random: &mut dyn FnMut() -> f32,
    sound: &mut dyn FnMut(&str),
    teleport: &mut dyn FnMut(f32, bool),
) {
    for effect in effects {
        match effect {
            ConsumeEffect::PlaySound(name) => sound(name),
            &ConsumeEffect::Teleport(diameter, particles) => teleport(diameter, particles),
            _ => crate::status::consume::apply_status_by(
                data,
                effect,
                kind,
                host,
                random,
                Some(crate::status::active::effect_cause::TOTEM),
            ),
        }
    }
}

/// `PlaySoundConsumeEffect.apply`: `playSound(null, entity.blockPosition(), sound,
/// entity.getSoundSource(), 1, 1)`.
pub fn play_consume_sound(
    seeds: &crate::seeds::Seeds,
    out: &mut Vec<Effect>,
    pos: hybrid_base::Vec3,
    sound: &str,
    source: hybrid_protocol::packets::play::clientbound::SoundSource,
) {
    crate::output::play_sound(
        out,
        None,
        hybrid_base::Vec3::new(
            pos.x.floor() + 0.5,
            pos.y.floor() + 0.5,
            pos.z.floor() + 0.5,
        ),
        sound,
        source,
        1.0,
        1.0,
        crate::output::sound_seed(seeds),
    );
}

/// The totem animation (entity event 35) for the entity and the players tracking it.
pub fn animation(out: &mut Vec<Effect>, entity: EntityId, network_id: i32) {
    out.push(Effect::Tracking {
        entity,
        with_self: true,
        packet: hybrid_protocol::SharedPacket::of(&EntityEvent {
            entity_id: network_id,
            event: 35,
        }),
    });
}
