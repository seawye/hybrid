//! The effect side of consuming an item (`Consumable.onConsume`): the consumable listeners of
//! the stack (`PotionContents`, `SuspiciousStewEffects`, `OminousBottleAmplifier`), then the
//! status effects of the stack's `on_consume_effects` ([`hybrid_item::consumable`]).

use hybrid_base::random::RandomSource;
use hybrid_data::entity::EntityTypeId;

use super::potion::{self, PotionContents};
use super::{EffectHost, EffectInstance, HurtKind, MobEffect, active};
use crate::item::ItemStack;

pub use hybrid_item::consumable::ConsumeEffect;

/// The draws of `Consumable.emitParticlesAndSounds`: four per particle (`spawnItemParticles`),
/// then the volume and pitch of `sound` (none without a sound).
pub fn emit_draws(
    r: &mut impl RandomSource,
    c: &hybrid_item::consumable::Consumable,
    sound: &str,
    particles: i32,
) -> Option<(f32, f32)> {
    if c.has_consume_particles {
        for _ in 0..particles.saturating_mul(4) {
            r.next_float();
        }
    }
    if sound.is_empty() {
        None
    } else if c.drink {
        Some((0.5, r.next_float() * (1.0 - 0.9) + 0.9))
    } else {
        let volume = if r.next_boolean() { 0.5 } else { 1.0 };
        Some((volume, 1.0 + 0.2 * (r.next_float() - r.next_float())))
    }
}

/// `addEffect` with `canBeAffected` for the entity type `kind`.
pub fn add_effect(
    data: Option<&hybrid_gamedata::GameData>,
    kind: EntityTypeId,
    new: EffectInstance,
    host: &mut dyn EffectHost,
) -> bool {
    add_effect_by(data, kind, new, host, active::effect_cause::UNKNOWN)
}

/// [`add_effect`] for a plugin `cause` (`effect_cause`).
pub fn add_effect_by(
    data: Option<&hybrid_gamedata::GameData>,
    kind: EntityTypeId,
    new: EffectInstance,
    host: &mut dyn EffectHost,
    cause: u32,
) -> bool {
    if !super::can_be_affected(data, kind, new.effect) {
        return false;
    }
    if host.wants_effect_changes() {
        host.effects().set_cause(cause);
    }
    active::add(host, new)
}

/// `PotionContents.applyToLivingEntity(entity, durationScale)`: instant effects act at once
/// (with the drinker as source), the others are added.
pub fn apply_potion(
    data: Option<&hybrid_gamedata::GameData>,
    kind: EntityTypeId,
    contents: &PotionContents,
    scale: f32,
    host: &mut dyn EffectHost,
    source: HurtKind,
) {
    for e in contents.scaled_effects(scale) {
        if e.effect.is_instantaneous() {
            active::apply_instantaneous(data, e.effect, host, e.amplifier(), 1.0, source);
        } else {
            add_effect_by(data, kind, e, host, active::effect_cause::POTION_DRINK);
        }
    }
}

/// The `ConsumableListener`s of `stack` that touch the effects, for an entity of type `kind`:
/// potion contents, stew effects and the ominous bottle amplifier. `drinker` is the source of
/// instant potion damage. As on Paper only the potion's effects name their cause.
pub fn listeners(
    data: Option<&hybrid_gamedata::GameData>,
    stack: &ItemStack,
    kind: EntityTypeId,
    host: &mut dyn EffectHost,
    drinker: Option<hybrid_world::entity::EntityId>,
) {
    use hybrid_protocol::components::ids;
    let contents = PotionContents::of_stack(stack);
    let source = HurtKind::IndirectMagic {
        direct: drinker,
        owner: drinker,
    };
    apply_potion(
        data,
        kind,
        &contents,
        potion::duration_scale(stack),
        host,
        source,
    );
    for e in potion::stew_effects(stack) {
        add_effect(data, kind, e, host);
    }
    // `OminousBottleAmplifier`: the stack's component, else the item's default.
    let amplifier =
        hybrid_item::item_nbt::effective_component(stack, ids::OMINOUS_BOTTLE_AMPLIFIER)
            .and_then(|b| hybrid_protocol::codec::Reader::new(&b).varint().ok());
    if let Some(amplifier) = amplifier {
        add_effect(
            data,
            kind,
            EffectInstance::with_flags(MobEffect::BAD_OMEN, 120_000, amplifier, false, false, true),
            host,
        );
    }
}

/// `ConsumeEffect.apply` of the effects that touch the status effects (`apply_effects`,
/// `remove_effects`, `clear_all_effects`); the others need the world and do nothing here.
/// `random` is the entity's `nextFloat` for the probability.
pub fn apply_status(
    data: Option<&hybrid_gamedata::GameData>,
    effect: &ConsumeEffect,
    kind: EntityTypeId,
    host: &mut dyn EffectHost,
    random: &mut dyn FnMut() -> f32,
) {
    apply_status_by(data, effect, kind, host, random, None);
}

/// [`apply_status`] for a plugin `cause` (`effect_cause`; `None`: food, milk for clearing).
pub fn apply_status_by(
    data: Option<&hybrid_gamedata::GameData>,
    effect: &ConsumeEffect,
    kind: EntityTypeId,
    host: &mut dyn EffectHost,
    random: &mut dyn FnMut() -> f32,
    cause: Option<u32>,
) {
    let food = cause.unwrap_or(active::effect_cause::FOOD);
    match effect {
        // `ApplyStatusEffectsConsumeEffect.apply`: one roll for the whole list.
        ConsumeEffect::Apply(list, probability) => {
            if random() >= *probability {
                return;
            }
            for e in list {
                add_effect_by(data, kind, e.clone(), host, food);
            }
        }
        ConsumeEffect::Remove(list) => {
            for &e in list {
                active::remove_by(host, e, food);
            }
        }
        ConsumeEffect::ClearAll => {
            active::clear_by(host, cause.unwrap_or(active::effect_cause::MILK));
        }
        ConsumeEffect::Teleport(..) | ConsumeEffect::PlaySound(_) => {}
    }
}

/// The effect side of `Consumable.onConsume` for `stack` eaten or drunk by an entity of type
/// `kind`: the stack's listeners, then the status effects of its `on_consume_effects`.
/// `random` is the entity's `nextFloat` for the probabilities; `drinker` is the source of
/// instant potion damage.
#[cfg(test)]
pub fn on_consume(
    data: Option<&hybrid_gamedata::GameData>,
    stack: &ItemStack,
    kind: EntityTypeId,
    host: &mut dyn EffectHost,
    random: &mut dyn FnMut() -> f32,
    drinker: Option<hybrid_world::entity::EntityId>,
) {
    listeners(data, stack, kind, host, drinker);
    for effect in
        hybrid_item::consumable::consumable(data, stack).map_or_else(Vec::new, |c| c.effects)
    {
        apply_status(data, &effect, kind, host, random);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Host {
        fx: super::super::ActiveEffects,
        absorption: f32,
    }

    impl EffectHost for Host {
        fn effects(&mut self) -> &mut super::super::ActiveEffects {
            &mut self.fx
        }
        fn health(&self) -> f32 {
            20.0
        }
        fn max_health(&self) -> f32 {
            20.0
        }
        fn heal(&mut self, _amount: f32, _reason: u32) {}
        fn hurt(&mut self, _kind: HurtKind, _amount: f32) -> bool {
            false
        }
        fn absorption(&self) -> f32 {
            self.absorption
        }
        fn set_absorption(&mut self, amount: f32) {
            self.absorption = amount;
        }
        fn inverted_heal_and_harm(&self, _data: Option<&hybrid_gamedata::GameData>) -> bool {
            false
        }
        fn tick_count(&self) -> i32 {
            0
        }
    }

    fn stack(name: &str) -> ItemStack {
        ItemStack::new(hybrid_data::registry::ITEM.id(name).unwrap_or(0), 1)
    }

    #[test]
    fn golden_apple_then_milk() {
        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let player = hybrid_data::entity::ids::PLAYER;
        let mut host = Host::default();
        let mut never = || 0.99_f32;
        on_consume(
            game_data,
            &stack("minecraft:golden_apple"),
            player,
            &mut host,
            &mut never,
            None,
        );
        assert_eq!(host.fx.amplifier(MobEffect::REGENERATION), Some(1));
        assert_eq!(host.absorption, 4.0);
        // Rotten flesh: 80 % chance, the roll 0.99 misses.
        on_consume(
            game_data,
            &stack("minecraft:rotten_flesh"),
            player,
            &mut host,
            &mut never,
            None,
        );
        assert!(!host.fx.has(MobEffect::HUNGER));
        on_consume(
            game_data,
            &stack("minecraft:milk_bucket"),
            player,
            &mut host,
            &mut never,
            None,
        );
        assert!(host.fx.is_empty());
    }

    #[test]
    fn potion_effects_are_added() {
        let data: Option<&hybrid_gamedata::GameData> = None;
        let player = hybrid_data::entity::ids::PLAYER;
        let mut host = Host::default();
        let mut potion = stack("minecraft:potion");
        let swiftness = hybrid_data::registry::POTION
            .id("minecraft:strong_swiftness")
            .unwrap_or(0);
        potion.set_component(
            hybrid_protocol::components::ids::POTION_CONTENTS,
            PotionContents::of(swiftness).encode(),
        );
        let mut roll = || 0.0_f32;
        on_consume(data, &potion, player, &mut host, &mut roll, None);
        let speed = host.fx.get(MobEffect::SPEED).cloned();
        assert_eq!(speed.map(|s| (s.duration, s.amplifier)), Some((1800, 1)));
    }
}
