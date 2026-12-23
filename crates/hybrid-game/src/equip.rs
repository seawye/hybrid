//! `LivingEntity.onEquipItem` after `setItemSlot` (commands, loot, plugins, armour put on by
//! use, a dispenser or a menu click): the equip sound of an item made for the slot, seeded by
//! the entity's own random, and the `equip` / `unequip` game event. Players run
//! [`player_on_equip`], mobs and armor stands [`mob_on_equip`] (or set the slot with
//! [`mob_set_item_slot`]).

use hybrid_base::Vec3;
use hybrid_base::random::RandomSource;
use hybrid_data::names;
use hybrid_protocol::packets::play::clientbound::{SoundEvent, SoundSource};
use hybrid_world::entity::EntityId;

use crate::game_events::events;
use crate::item::{self, EquipmentSlot, Equippable, ItemStack};
use crate::mob_kind::Kind;
use crate::output::GameEventContext;
use crate::state::Level;
use crate::state::MobData;
use hybrid_item::consumable::Sound;

#[cfg(test)]
mod tests;

/// `onEquipItem` of a player in the level after `setItemSlot` (commands, loot): nothing for
/// a spectator or in the player's first tick (`firstTick`).
pub fn player_on_equip(
    level: &mut Level,
    id: EntityId,
    slot: EquipmentSlot,
    old: &ItemStack,
    new: &ItemStack,
) {
    if old.same_item_same_components(new) {
        return;
    }
    let Some(at) = level.entities.store.get(id).map(|e| e.pos()) else {
        return;
    };
    let Some(p) = level.entities.player_mut(id) else {
        return;
    };
    if p.game_mode == hybrid_config::GameMode::Spectator || p.survival.first_tick() {
        return;
    }
    let seed = equip_sound(slot, new).map(|_| p.survival.random.next_long());
    player_equip_effects(level, Some(id), at, slot, new, seed);
}

/// The equip sound of `new` put into `slot`: an item made for the slot that has one.
pub(crate) fn equip_sound(slot: EquipmentSlot, new: &ItemStack) -> Option<u16> {
    let equippable = item::equippable(new)?;
    if equippable.slot != slot {
        return None;
    }
    let sound = equippable.equip_sound.as_deref()?;
    Some(hybrid_data::registry::SOUND_EVENT.id(sound).unwrap_or(0))
}

/// The effects of a player's `onEquipItem` once the checks passed: the equip sound (`seed`
/// from the player's random, drawn only when there is a sound; `None` in tests without one
/// plays it with the level's seed) and, for the armour slots (`Player.doesEmitEquipEvent`),
/// `equip` or `unequip`.
pub(crate) fn player_equip_effects(
    level: &mut Level,
    player: Option<EntityId>,
    at: Vec3,
    slot: EquipmentSlot,
    new: &ItemStack,
    seed: Option<i64>,
) {
    if let Some(sound) = equip_sound(slot, new) {
        let players = crate::output::SOUND_PLAYERS;
        match seed {
            Some(seed) => {
                level.play_seeded_sound(None, at.x, at.y, at.z, sound, players, 1.0, 1.0, seed);
            }
            None => level.play_sound(None, at.x, at.y, at.z, sound, players, 1.0, 1.0),
        }
    }
    if matches!(
        slot,
        EquipmentSlot::Feet | EquipmentSlot::Legs | EquipmentSlot::Chest | EquipmentSlot::Head
    ) {
        let event = if item::equippable(new).is_some() {
            events().equip
        } else {
            events().unequip
        };
        level.game_event(event, at, GameEventContext::of(player));
    }
}

/// What `onEquipItem` makes the world hear: the equip sound with its seed, and the game event.
#[derive(Debug, Default)]
#[must_use = "an equip change is heard only once it is emitted"]
pub struct MobEquipped {
    pub sound: Option<(Sound, SoundSource, i64)>,
    pub event: Option<u16>,
}

/// `LivingEntity.onEquipItem(slot, old, new)` of a mob, after the slot changed: draws the
/// sound's seed from the mob's random when it plays one. Nothing happens for the same stack
/// or before the mob's first tick (`firstTick`: spawn equipment is silent).
pub fn mob_on_equip(
    m: &mut MobData,
    slot: EquipmentSlot,
    old: &ItemStack,
    new: &ItemStack,
) -> MobEquipped {
    crate::state::mob::fam::undead::on_equip(m);
    if old.same_item_same_components(new) || m.tick_count == 0 {
        return MobEquipped::default();
    }
    let equippable = item::equippable(new);
    let sound = equippable
        .as_ref()
        .filter(|e| !m.silent && e.slot == slot)
        .and_then(|e| mob_equip_sound(m, slot, e))
        .map(|sound| (sound, m.sound_source(), m.random.next_long()));
    let event = does_emit_equip_event(slot).then(|| {
        let events = events();
        if equippable.is_some() {
            events.equip
        } else {
            events.unequip
        }
    });
    MobEquipped { sound, event }
}

/// `doesEmitEquipEvent` of a mob: every slot (players: the armour slots).
fn does_emit_equip_event(_slot: EquipmentSlot) -> bool {
    true
}

/// `getEquipSound(slot, equippable)`: the item's sound; on the saddle slot of a `Saddleable`
/// the default saddle sound becomes the mob's own.
fn mob_equip_sound(m: &MobData, slot: EquipmentSlot, e: &Equippable) -> Option<Sound> {
    let own = e.equip_sound.as_ref()?;
    if slot == EquipmentSlot::Saddle
        && own.strip_prefix("minecraft:").unwrap_or(own) == "entity.horse.saddle"
        && let Some(saddle) = saddle_equip_sound(m)
    {
        return Some(std::borrow::Cow::Borrowed(saddle));
    }
    Some(own.clone())
}

/// `Saddleable.getSaddleEquipSound`, `None` for mobs that are not `Saddleable`.
fn saddle_equip_sound(m: &MobData) -> Option<&'static str> {
    Some(match m.kind {
        Kind::Pig => names::sound_event::ENTITY_PIG_SADDLE,
        Kind::Strider => names::sound_event::ENTITY_STRIDER_SADDLE,
        Kind::Camel => names::sound_event::ENTITY_CAMEL_SADDLE,
        Kind::CamelHusk => names::sound_event::ENTITY_CAMEL_HUSK_SADDLE,
        Kind::Nautilus | Kind::ZombieNautilus if m.fluids.eye_in_water => {
            names::sound_event::ITEM_NAUTILUS_SADDLE_UNDERWATER_EQUIP
        }
        Kind::Nautilus | Kind::ZombieNautilus => names::sound_event::ITEM_NAUTILUS_SADDLE_EQUIP,
        Kind::Horse
        | Kind::Donkey
        | Kind::Mule
        | Kind::Llama
        | Kind::TraderLlama
        | Kind::SkeletonHorse
        | Kind::ZombieHorse => names::sound_event::ENTITY_HORSE_SADDLE,
        _ => return None,
    })
}

impl MobEquipped {
    /// Plays the sound and posts the game event at the mob, into the level.
    pub fn emit(self, level: &mut Level, id: EntityId) {
        if self.sound.is_none() && self.event.is_none() {
            return;
        }
        let Some(pos) = level.entities.store.get(id).map(|e| e.pos()) else {
            return;
        };
        if let Some((sound, source, seed)) = self.sound {
            let sound = crate::output::sound_id(&sound);
            level.play_seeded_sound(
                None,
                pos.x,
                pos.y,
                pos.z,
                sound,
                source as u8,
                1.0,
                1.0,
                seed,
            );
        }
        if let Some(event) = self.event {
            level.game_event(event, pos, GameEventContext::of(Some(id)));
        }
    }

    /// Plays the sound and posts the game event at the mob, into a tick's effects.
    pub fn emit_to(
        self,
        ents: &crate::state::Entities,
        out: &mut Vec<crate::output::Effect>,
        id: EntityId,
    ) {
        let Some(pos) = ents.store.get(id).map(|e| e.pos()) else {
            return;
        };
        if let Some((sound, source, seed)) = self.sound {
            let sound = SoundEvent(i32::from(crate::output::sound_id(&sound)));
            crate::output::play_sound_event(out, None, pos, sound, source, 1.0, 1.0, seed);
        }
        if let Some(event) = self.event {
            crate::output::game_event(out, event, pos, Some(id));
        }
    }
}

/// `setItemSlot(slot, stack)` of a mob: the new stack and [`mob_on_equip`], whose effects the
/// caller emits ([`MobEquipped::emit`], [`MobEquipped::emit_to`]).
pub fn mob_set_slot(m: &mut MobData, slot: EquipmentSlot, stack: ItemStack) -> MobEquipped {
    mob_swap_slot(m, slot, stack).1
}

/// [`mob_set_slot`] that also hands out the stack the slot held: a stack the mob drops or
/// gives away is moved out of the slot, never copied.
pub fn mob_swap_slot(
    m: &mut MobData,
    slot: EquipmentSlot,
    stack: ItemStack,
) -> (ItemStack, MobEquipped) {
    let old = std::mem::take(&mut m.equipment.items[usize::from(slot.ordinal())]);
    let equipped = mob_on_equip(m, slot, &old, &stack);
    m.equipment.set(slot, stack);
    (old, equipped)
}

/// `setItemSlot(slot, stack)` of a mob in a level: the new stack, the equipment packet and
/// [`mob_on_equip`], whose effects the caller emits (once it holds no lock plugins could
/// meet). `None` when `id` is no mob.
pub fn mob_set_item_slot(
    level: &mut Level,
    id: EntityId,
    slot: EquipmentSlot,
    stack: ItemStack,
) -> Option<MobEquipped> {
    let equipped = mob_set_slot(level.entities.mob_mut(id)?, slot, stack);
    level.entities.equipment_updates.push(id);
    Some(equipped)
}

/// `setItemSlot(slot, stack)` of the mob a tick runs: [`mob_on_equip`] into the tick's
/// effects.
pub fn tick_set_item_slot(
    t: &mut crate::state::callback::Tick<'_, '_>,
    slot: EquipmentSlot,
    stack: ItemStack,
) {
    let equipped = mob_set_slot(t.mob(), slot, stack);
    equipped.emit_to(t.ents, t.env.out, t.id);
}

/// The slots in `EquipmentSlot` order.
pub const SLOTS: [EquipmentSlot; 8] = EquipmentSlot::ALL;
