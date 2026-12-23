//! `ItemStack.finishUsingItem` of a mob that eats or drinks the item in its main hand (the
//! food in a fox's mouth, a wandering trader's drink): `Consumable.onConsume` and the stack's
//! `use_remainder`.

use hybrid_base::random::RandomSource;
use hybrid_item::consumable::{self, Consumable, ConsumeEffect};

use super::{MobData, Tick};
use crate::item::{EquipmentSlot, ItemStack};
use crate::status::active::effect_cause;
use crate::status::consume;

/// `Consumable.emitParticlesAndSounds` with the mob's random and `sound`
/// (`getConsumingSound`); the particles are the client's, only their draws happen here.
pub fn emit_particles_and_sounds(t: &mut Tick<'_, '_>, c: &Consumable, sound: &str, count: i32) {
    if let Some((volume, pitch)) = consume::emit_draws(&mut t.mob().random, c, sound, count) {
        super::kinds::play_sound(t, sound, volume, pitch);
    }
}

/// `finishUsingItem` of the main hand's stack, `sound` replacing its consume sound
/// (`getConsumeSoundOverride`): the effects, then one item used up. The stack shrinks in
/// place; a used up one leaves its remainder through `setItemSlot`. Further remainders are
/// lost (`handleExtraItemsCreatedOnUse` does nothing for mobs).
pub fn finish_using_item(t: &mut Tick<'_, '_>, sound: Option<&str>) {
    const HAND: EquipmentSlot = EquipmentSlot::MainHand;
    let used = t.mob_ref().equipment.get(HAND).clone();
    let Some(c) = consumable::consumable(t.level.game_data(), &used) else {
        return;
    };
    on_consume(t, &used, &c, sound.unwrap_or(&c.sound));
    // A plugin removed the mob in one of the effects' events.
    if !t.exists() || t.mob_ref().removed {
        return;
    }
    let m = t.mob();
    let held = m.equipment.get(HAND);
    let in_place = held.same_item_same_components(&used);
    // Dying of the effects dropped the stack (or emptied the hand): nothing is left to use.
    if !in_place && !m.is_alive() {
        return;
    }
    let mut rest = if in_place { held.clone() } else { used.clone() };
    rest.shrink(1);
    let used_up = rest.is_empty();
    if in_place {
        m.equipment.set(HAND, rest);
        if used_up && let Some(remainder) = consumable::use_remainder(&used) {
            crate::equip::tick_set_item_slot(t, HAND, remainder);
        }
    } else {
        // Replaced meanwhile by a plugin: what is left of the used stack takes the slot again.
        let result = if used_up {
            consumable::use_remainder(&used)
        } else {
            Some(rest)
        };
        if let Some(result) = result {
            crate::equip::tick_set_item_slot(t, HAND, result);
        }
    }
    super::equipment::broadcast(t);
}

/// `Consumable.onConsume` without using up the stack: particles and sound, the listeners
/// (`FoodProperties` only sounds for a mob), the `on_consume_effects` in order, then `eat` or
/// `drink` where the mob is now.
fn on_consume(t: &mut Tick<'_, '_>, stack: &ItemStack, c: &Consumable, sound: &str) {
    emit_particles_and_sounds(t, c, sound, 16);
    if consumable::food(stack).is_some() && !c.sound.is_empty() {
        let r = &mut t.mob().random;
        let pitch = 1.0 + 0.4 * (r.next_float() - r.next_float());
        super::kinds::play_sound(t, &c.sound, 1.0, pitch);
    }
    let (data, id, kind) = (t.level.game_data(), t.id, t.mob_ref().kind.type_id());
    crate::effect::living::with_host(t.level, t.ents, t.env, t.cx, id, |host| {
        consume::listeners(data, stack, kind, host, Some(id));
    });
    // As CraftBukkit: the item decides the cause of the effects' events.
    let cause = if stack.item == hybrid_data::item::ids::MILK_BUCKET.0 {
        effect_cause::MILK
    } else if stack.item == hybrid_data::item::ids::POTION.0 {
        effect_cause::POTION_DRINK
    } else {
        effect_cause::FOOD
    };
    for effect in &c.effects {
        match effect {
            &ConsumeEffect::Teleport(diameter, particles) => {
                super::teleport::consume_teleport(
                    t.level,
                    t.ents,
                    t.env,
                    t.cx,
                    id,
                    f64::from(diameter),
                    particles,
                );
            }
            ConsumeEffect::PlaySound(sound) => {
                let (at, source) = (t.pos(), MobData::sound_source(t.mob_ref()));
                crate::totem::play_consume_sound(&t.level.seeds, t.env.out, at, sound, source);
            }
            status => {
                // `apply_effects` rolls its probability with the mob's random.
                let roll = if matches!(status, ConsumeEffect::Apply(..)) {
                    t.mob().random.next_float()
                } else {
                    0.0
                };
                crate::effect::living::with_host(t.level, t.ents, t.env, t.cx, id, |host| {
                    consume::apply_status_by(data, status, kind, host, &mut || roll, Some(cause));
                });
            }
        }
    }
    let events = crate::game_events::events();
    let event = if c.drink { events.drink } else { events.eat };
    let at = t.pos();
    crate::output::game_event(t.env.out, event, at, Some(id));
}
