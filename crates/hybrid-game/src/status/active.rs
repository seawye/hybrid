//! The active effects of one living entity (`LivingEntity.activeEffects` and the methods around
//! it: `addEffect`, `forceAddEffect`, `removeEffect`, `removeAllEffects`, `tickEffects`,
//! `onEffectAdded` / `onEffectUpdated` / `onEffectsRemoved`, `updateDirtyEffects`).
//!
//! The entity itself is reached through an [`EffectHost`] (health, damage, food, sounds), so
//! players and mobs share the logic. What the entity's own client must hear is queued as
//! [`EffectEvent`]s; attribute changes go to [`Modifiers`] and are marked dirty.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_data::names;
use hybrid_nbt::{Compound, Tag};
use hybrid_world::entity::EntityId;

use super::attribute::Attribute;
use super::instance::{self, EffectInstance};
use super::{MobEffect, Particle};
pub use crate::gameplay_actions::{EffectChange, EffectVerdict, effect_action, effect_cause};
use crate::state::mob::entity_nbt::NbtAttributes;

/// The damage an effect deals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HurtKind {
    /// `damageSources().magic()` (poison, instant damage without a source).
    Magic,
    /// `damageSources().wither()`.
    Wither,
    /// `damageSources().indirectMagic(source, owner)` (splash and lingering potions,
    /// tipped arrows): the network ids of the direct entity and its owner.
    IndirectMagic {
        direct: Option<hybrid_world::entity::EntityId>,
        owner: Option<hybrid_world::entity::EntityId>,
    },
}

/// The living entity effects act on. Its [`ActiveEffects`] stay in place while the effects
/// tick, so damage an effect deals sees the entity's other effects (Resistance).
pub trait EffectHost {
    /// The entity's active effects.
    fn effects(&mut self) -> &mut ActiveEffects;
    /// `getHealth`.
    fn health(&self) -> f32;
    /// `getMaxHealth`.
    fn max_health(&self) -> f32;
    /// `heal` for a Bukkit `RegainReason` (`crate::hook_events::regain_reason`).
    fn heal(&mut self, amount: f32, reason: u32);
    /// `hurtServer` with the effect's damage source; returns whether damage was taken.
    fn hurt(&mut self, kind: HurtKind, amount: f32) -> bool;
    /// `getAbsorptionAmount`.
    fn absorption(&self) -> f32;
    /// `setAbsorptionAmount` (clamped to `[0, max_absorption]` by the host).
    fn set_absorption(&mut self, amount: f32);
    /// `isInvertedHealAndHarm` (`#minecraft:inverted_healing_and_harm`: the undead).
    fn inverted_heal_and_harm(&self, data: Option<&hybrid_gamedata::GameData>) -> bool;
    /// `tickCount` (infinite effects tick on it).
    fn tick_count(&self) -> i32;
    /// `Player.causeFoodExhaustion`; nothing for mobs.
    fn exhaust(&mut self, _amount: f32) {}
    /// `FoodData.eat(food, saturation)`; nothing for mobs.
    fn eat(&mut self, _food: i32, _saturation: f32) {}
    /// `Entity.freezeForTicks` (`FreezingMobEffect.applyEffectTick`).
    fn freeze_for_ticks(&mut self, _data: Option<&hybrid_gamedata::GameData>, _ticks: i32) {}
    /// Plays `sound` at the entity for everyone near (`MobEffect.onEffectAdded`'s sound).
    fn play_sound(&mut self, _sound: &str) {}
    /// `BadOmenMobEffect.applyEffectTick`: whether the effect stays (a player in a village
    /// turns it into Raid Omen).
    fn bad_omen_tick(&mut self, _amplifier: i32) -> bool {
        true
    }
    /// `RaidOmenMobEffect.applyEffectTick` on the last tick: whether the effect stays (a
    /// player with a raid omen position starts the raid).
    fn raid_omen_tick(&mut self, _amplifier: i32) -> bool {
        true
    }
    /// Whether [`Self::effect_change`] can fire (a plugin listens): spares the copies
    /// otherwise.
    fn wants_effect_changes(&self) -> bool {
        false
    }
    /// Paper's `EntityEffectTickEvent` before `effect` with `amplifier` applies its tick:
    /// whether it applies.
    fn effect_tick(&mut self, _effect: MobEffect, _amplifier: i32) -> bool {
        true
    }
    /// Bukkit's `EntityPotionEffectEvent` before a change, with the entity that applies it.
    fn effect_change(
        &mut self,
        _change: EffectChange<'_>,
        _source: Option<EntityId>,
    ) -> EffectVerdict {
        EffectVerdict::Go { replace: true }
    }
}

pub use crate::state::effect::active::{ActiveEffects, EffectEvent};
use crate::state::effect::active::{ModCount, SyncedDigest};

impl PartialEq for SyncedDigest {
    fn eq(&self, _: &SyncedDigest) -> bool {
        true
    }
}

impl PartialEq for ModCount {
    fn eq(&self, _: &ModCount) -> bool {
        true
    }
}

impl ModCount {
    fn bump(&mut self) {
        self.0 = self.0.wrapping_add(1);
    }
}

impl ActiveEffects {
    /// Whether no effect is active.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The active effects in id order.
    pub fn iter(&self) -> impl Iterator<Item = &EffectInstance> {
        self.list.iter()
    }

    /// `hasEffect`.
    #[inline]
    pub fn has(&self, effect: MobEffect) -> bool {
        self.get(effect).is_some()
    }

    /// `getEffect`.
    #[inline]
    pub fn get(&self, effect: MobEffect) -> Option<&EffectInstance> {
        self.list
            .binary_search_by_key(&effect, |e| e.effect)
            .ok()
            .and_then(|i| self.list.get(i))
    }

    /// The amplifier of an active effect.
    pub fn amplifier(&self, effect: MobEffect) -> Option<i32> {
        self.get(effect).map(EffectInstance::amplifier)
    }

    /// Takes the queued client events.
    pub fn take_events(&mut self) -> Vec<EffectEvent> {
        std::mem::take(&mut self.events)
    }

    /// Whether events wait.
    pub fn has_events(&self) -> bool {
        !self.events.is_empty()
    }

    /// `updateDirtyEffects`: whether the synched effect data (particles, ambience,
    /// invisibility, glowing) must be refreshed; clears the flag.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// Whether [`Self::take_dirty`] would report a change.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// `updateEffectVisibility`: the synched effect data is refreshed with the next sync.
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// `entityData.set(DATA_EFFECT_PARTICLES / DATA_EFFECT_AMBIENCE_ID, ...)` in
    /// `updateDirtyEffects`: whether the values differ from those set last time (the data is
    /// only dirty then, as `SynchedEntityData.set` compares them).
    pub fn take_data_change(&mut self) -> bool {
        let digest = self.data_digest();
        std::mem::replace(&mut self.synced.0, digest) != digest
    }

    /// A digest of the particles of the visible effects and whether all are ambient; 0 for
    /// the defaults (no particles, not ambient).
    fn data_digest(&self) -> u64 {
        use std::hash::Hasher as _;
        let ambient = !self.is_empty() && self.all_ambient();
        if !ambient && !self.list.iter().any(|e| e.visible) {
            return 0;
        }
        let mut bytes = Vec::new();
        self.encode_particles(&mut bytes);
        bytes.push(u8::from(ambient));
        let mut hasher = std::hash::DefaultHasher::new();
        hasher.write(&bytes);
        hasher.finish() | 1
    }

    fn add_modifiers(&mut self, instance: &EffectInstance) {
        let factor = f64::from(instance.amplifier()) + 1.0;
        for t in instance.effect.info().modifiers {
            self.modifiers
                .set(t.attribute, t.id, t.amount * factor, t.operation);
        }
    }

    fn remove_modifiers(&mut self, effect: MobEffect) {
        for t in effect.info().modifiers {
            self.modifiers.remove(t.attribute, t.id);
        }
    }

    /// `onEffectAdded`.
    fn on_added(&mut self, instance: &EffectInstance, source: Option<EntityId>) {
        self.dirty = true;
        self.add_modifiers(instance);
        self.events.push(EffectEvent::Update {
            instance: instance.clone(),
            blend: true,
            source,
        });
    }

    /// `onEffectUpdated`.
    fn on_updated(
        &mut self,
        instance: &EffectInstance,
        refresh_attributes: bool,
        source: Option<EntityId>,
    ) {
        self.dirty = true;
        if refresh_attributes {
            self.remove_modifiers(instance.effect);
            self.add_modifiers(instance);
        }
        self.events.push(EffectEvent::Update {
            instance: instance.clone(),
            blend: false,
            source,
        });
    }

    /// `onEffectsRemoved` for one effect.
    fn on_removed(&mut self, effect: MobEffect) {
        self.dirty = true;
        self.remove_modifiers(effect);
        self.events.push(EffectEvent::Remove(effect));
    }

    /// The merge part of `addEffect`: inserts or updates; returns whether anything changed and
    /// whether the effect is new.
    fn merge(&mut self, new: EffectInstance, source: Option<EntityId>) -> (bool, bool) {
        match self.list.binary_search_by_key(&new.effect, |e| e.effect) {
            Err(i) => {
                self.on_added(&new, source);
                self.list.insert(i, new);
                self.mods.bump();
                (true, true)
            }
            Ok(i) => {
                let Some(current) = self.list.get_mut(i) else {
                    return (false, false);
                };
                if current.update(&new) {
                    let updated = current.clone();
                    self.on_updated(&updated, true, source);
                    (true, false)
                } else {
                    (false, false)
                }
            }
        }
    }

    /// The plugin cause (`effect_cause`) of the next added or removed effect; it is reset by
    /// that change.
    pub fn set_cause(&mut self, cause: u32) {
        self.cause = ModCount(cause);
    }

    fn take_cause(&mut self) -> u32 {
        std::mem::take(&mut self.cause).0
    }

    /// Queues the sound of an effect added outside the entity's tick ([`EffectEvent::Sound`]).
    pub fn push_sound(&mut self, sound: &str) {
        self.events.push(EffectEvent::Sound(sound.into()));
    }

    /// `addEffect` while the effects tick: an update of an active effect applies right after
    /// the current effect's tick, a new effect after the whole tick.
    pub fn add_deferred(&mut self, new: EffectInstance) {
        self.deferred.push(new);
    }

    /// `forceAddEffect`: replaces an active instance of the effect.
    pub fn force_add(&mut self, new: EffectInstance) {
        match self.list.binary_search_by_key(&new.effect, |e| e.effect) {
            Err(i) => {
                self.on_added(&new, None);
                self.list.insert(i, new);
                self.mods.bump();
            }
            Ok(i) => {
                self.on_updated(&new, true, None);
                if let Some(slot) = self.list.get_mut(i) {
                    *slot = new;
                }
            }
        }
    }

    /// `removeEffect`; returns whether it was active.
    pub fn remove(&mut self, effect: MobEffect) -> bool {
        match self.list.binary_search_by_key(&effect, |e| e.effect) {
            Ok(i) => {
                self.list.remove(i);
                self.on_removed(effect);
                self.mods.bump();
                true
            }
            Err(_) => false,
        }
    }

    /// `removeAllEffects`; returns whether any was active.
    pub fn clear(&mut self) -> bool {
        if self.list.is_empty() {
            return false;
        }
        for e in std::mem::take(&mut self.list) {
            self.on_removed(e.effect);
        }
        self.mods.bump();
        true
    }

    /// Drops all effects without events (`triggerOnDeathMobEffects` clears the map after the
    /// death hooks ran); returns them.
    pub fn take_all(&mut self) -> Vec<EffectInstance> {
        for e in &self.list {
            for t in e.effect.info().modifiers {
                self.modifiers.remove(t.attribute, t.id);
            }
        }
        self.dirty = true;
        if !self.list.is_empty() {
            self.mods.bump();
        }
        std::mem::take(&mut self.list)
    }

    /// Restores a player's saved effects without events and adds their modifiers: Vanilla saved
    /// them with the player's attributes, older player files of this server lack them.
    pub fn load(&mut self, tag: Option<&Tag>) {
        self.load_list(tag);
        let list = std::mem::take(&mut self.list);
        for e in &list {
            self.add_modifiers(e);
        }
        self.list = list;
    }

    /// Restores saved effects in place of the active ones (`readAdditionalSaveData`): no events,
    /// and the modifiers stay as they are.
    pub fn load_list(&mut self, tag: Option<&Tag>) {
        if !self.list.is_empty() {
            self.list.clear();
            self.mods.bump();
        }
        for e in instance::list_from_nbt(tag) {
            match self.list.binary_search_by_key(&e.effect, |x| x.effect) {
                Ok(i) => {
                    if let Some(slot) = self.list.get_mut(i) {
                        *slot = e;
                    }
                }
                Err(i) => self.list.insert(i, e),
            }
        }
        self.dirty = true;
    }

    /// The `active_effects` tag, `None` without effects.
    pub fn save(&self) -> Option<Tag> {
        (!self.list.is_empty()).then(|| instance::list_to_nbt(self.list.iter()))
    }

    /// Adds the modifiers the entity has from effects to the `attributes` list of `out`: Vanilla's
    /// are permanent, and it does not add them again for the effects it loads. An effect that NBT
    /// took away left its modifiers.
    /// `base` is the entity's base value, `None` for an attribute it does not have.
    pub fn save_modifiers(&self, out: &mut Compound, base: impl Fn(Attribute) -> Option<f64>) {
        if self.modifiers.is_empty() {
            return;
        }
        let mut given = NbtAttributes::default();
        for e in hybrid_item::effect::all() {
            for t in e.info().modifiers {
                let mut own = self.modifiers.of(t.attribute);
                if let Some(x) = own.find(|x| &*x.id == t.id)
                    && let Some(base) = base(t.attribute)
                {
                    given.entry(t.attribute, base).modifiers.push(x.clone());
                }
            }
        }
        given.save(out);
    }

    /// `update_mob_effect` events for every active effect (joining, respawning in another
    /// dimension, a rider mounting).
    pub fn resend_all(&mut self) {
        for e in &self.list {
            self.events.push(EffectEvent::Resend(e.clone()));
        }
    }

    /// `areAllEffectsAmbient`.
    pub fn all_ambient(&self) -> bool {
        self.list.iter().all(|e| !e.visible || e.ambient)
    }

    /// `DATA_EFFECT_PARTICLES`: the encoded particle options of the visible effects, in the
    /// entity data `PARTICLES` format (count, then per particle type id and options).
    pub fn encode_particles(&self, out: &mut Vec<u8>) {
        use hybrid_protocol::codec::write_varint;
        let visible = self.list.iter().filter(|e| e.visible);
        write_varint(out, i32::try_from(visible.clone().count()).unwrap_or(0));
        for e in visible {
            let info = e.effect.info();
            match info.particle {
                Particle::EntityEffect => {
                    write_varint(out, particle_id(names::particle_type::ENTITY_EFFECT));
                    // `ColorParticleOption`: ARGB with alpha 38 when ambient.
                    let alpha: u32 = if e.ambient { 38 } else { 255 };
                    let rgb = u32::from_ne_bytes(info.color.to_ne_bytes()) & 0x00FF_FFFF;
                    out.extend_from_slice(&((alpha << 24) | rgb).to_be_bytes());
                }
                Particle::Simple(name) => write_varint(out, particle_id(name)),
            }
        }
    }

    /// The value of an attribute with the effect modifiers on `base`.
    pub fn attribute(&self, attribute: Attribute, base: f64) -> f64 {
        self.modifiers.value(attribute, base)
    }

    /// `MobEffectUtil.hasDigSpeed`.
    pub fn has_dig_speed(&self) -> bool {
        self.has(MobEffect::HASTE) || self.has(MobEffect::CONDUIT_POWER)
    }

    /// `MobEffectUtil.getDigSpeedAmplification`.
    pub fn dig_speed_amplification(&self) -> i32 {
        let haste = self.amplifier(MobEffect::HASTE).unwrap_or(0);
        let conduit = self.amplifier(MobEffect::CONDUIT_POWER).unwrap_or(0);
        haste.max(conduit)
    }

    /// `MobEffectUtil.hasWaterBreathing`.
    pub fn has_water_breathing(&self) -> bool {
        self.has(MobEffect::WATER_BREATHING)
            || self.has(MobEffect::CONDUIT_POWER)
            || self.has(MobEffect::BREATH_OF_THE_NAUTILUS)
    }

    /// `MobEffectUtil.shouldEffectsRefillAirsupply`: Breath of the Nautilus keeps the air from
    /// refilling on land.
    pub fn refills_air(&self) -> bool {
        !self.has(MobEffect::BREATH_OF_THE_NAUTILUS)
            || self.has(MobEffect::WATER_BREATHING)
            || self.has(MobEffect::CONDUIT_POWER)
    }

    /// `getJumpBoostPower`.
    pub fn jump_boost_power(&self) -> f32 {
        self.amplifier(MobEffect::JUMP_BOOST)
            .map_or(0.0, |a| 0.1 * (a as f32 + 1.0))
    }

    /// `getEffectiveGravity`: Slow Falling caps the gravity while falling.
    pub fn effective_gravity(&self, gravity: f64, falling: bool) -> f64 {
        if falling && self.has(MobEffect::SLOW_FALLING) {
            gravity.min(0.01)
        } else {
            gravity
        }
    }

    /// `getDamageAfterMagicAbsorb`'s Resistance part: the damage left after Resistance
    /// (the caller checks `#bypasses_resistance` and `#bypasses_effects`).
    pub fn resistance_damage(&self, damage: f32) -> f32 {
        match self.amplifier(MobEffect::RESISTANCE) {
            Some(a) => {
                let absorb = (a + 1) * 5;
                let resisted = 25 - absorb;
                let result = damage * resisted as f32;
                (result / 25.0).max(0.0)
            }
            None => damage,
        }
    }

    /// `getVisibilityPercent`'s invisibility factor (armour cover from the caller).
    pub fn invisible(&self) -> bool {
        self.has(MobEffect::INVISIBILITY)
    }
}

/// `ParticleTypes` registry id.
fn particle_id(name: &str) -> i32 {
    hybrid_data::registry::PARTICLE_TYPE
        .id(name)
        .map_or(0, i32::from)
}

/// `addEffect(newEffect, source)` after `canBeAffected` passed: merges with an active
/// instance of the effect; returns whether anything changed. Runs `onEffectAdded` (the sound)
/// and `onEffectStarted` (absorption).
pub fn add(host: &mut dyn EffectHost, new: EffectInstance) -> bool {
    add_from(host, new, None)
}

/// [`add`] with the entity that applies the effect (`addEffect(newEffect, source)`).
pub fn add_from(host: &mut dyn EffectHost, new: EffectInstance, source: Option<EntityId>) -> bool {
    let cause = host.effects().take_cause();
    if host.wants_effect_changes() {
        let old = host.effects().get(new.effect).cloned();
        let action = if old.is_some() {
            effect_action::CHANGED
        } else {
            effect_action::ADDED
        };
        let change = EffectChange {
            old: old.as_ref(),
            new: Some(&new),
            action,
            cause,
            source: 0,
        };
        match host.effect_change(change, source) {
            EffectVerdict::Cancelled => return false,
            EffectVerdict::Go { replace: false } if old.is_some() => return false,
            EffectVerdict::Go { .. } => {}
        }
    }
    let effect = new.effect;
    let amplifier = new.amplifier();
    let (changed, added) = host.effects().merge(new, source);
    if added && let Some(sound) = effect.info().sound_on_added {
        host.play_sound(sound);
    }
    // `onEffectStarted` runs with the new instance's amplifier, changed or not.
    if effect == MobEffect::ABSORPTION {
        let amount = host.absorption().max(4.0 * (1.0 + amplifier as f32));
        host.set_absorption(amount);
    }
    changed
}

/// `tickEffects` on the server: every effect's `tickServer`; run-out effects are removed,
/// every 600 ticks an effect is resent. An effect tick updating an active effect applies at
/// once, an effect it adds anew after the whole tick.
pub fn tick(data: Option<&hybrid_gamedata::GameData>, host: &mut dyn EffectHost) {
    let mut next = 0usize;
    loop {
        let fx = host.effects();
        let Some(e) = fx.list.get(next) else {
            break;
        };
        let effect = e.effect;
        // `tickServer`.
        if !e.has_remaining_duration() {
            if expiry_cancelled(host, next) {
                next += 1;
                continue;
            }
            let fx = host.effects();
            fx.list.remove(next);
            fx.on_removed(effect);
            continue;
        }
        let tick_count = if e.is_infinite() {
            None
        } else {
            Some(e.duration)
        };
        let amplifier = e.amplifier();
        let tick_count = match tick_count {
            Some(d) => d,
            None => host.tick_count(),
        };
        let fx = host.effects();
        let (mods, deferred) = (fx.mods.0, fx.deferred.len());
        let keep = !effect.should_apply_tick(tick_count, amplifier)
            || !host.effect_tick(effect, amplifier)
            || apply_tick(data, effect, host, amplifier);
        // `addEffect` of an active effect from inside the tick updates its instance at once
        // (no new key): an effect later in the order ticks with the update (Bad Omen setting
        // Raid Omen back to 600 before Raid Omen ticks down to 599).
        let mut d = deferred;
        loop {
            let fx = host.effects();
            let Some(new) = fx.deferred.get(d) else {
                break;
            };
            if fx
                .list
                .binary_search_by_key(&new.effect, |e| e.effect)
                .is_ok()
            {
                let new = fx.deferred.remove(d);
                add(host, new);
            } else {
                d += 1;
            }
        }
        // A new key or a removal from inside the tick (Bad Omen adding Raid Omen, a totem
        // clearing the effects) makes the iterator throw at its next step: the current effect
        // is not removed and the remaining effects skip this tick.
        let fx = host.effects();
        let modified = fx.mods.0 != mods
            || fx.deferred.get(deferred..).is_some_and(|added| {
                added.iter().any(|d| {
                    fx.list
                        .binary_search_by_key(&d.effect, |e| e.effect)
                        .is_err()
                })
            });
        // The effect tick may have changed the list (death hooks): find the effect again.
        let Ok(i) = fx.list.binary_search_by_key(&effect, |e| e.effect) else {
            if modified {
                break;
            }
            continue;
        };
        next = i;
        let Some(e) = fx.list.get_mut(i) else {
            break;
        };
        if !keep {
            if modified {
                break;
            }
            fx.list.remove(i);
            fx.on_removed(effect);
            continue;
        }
        e.tick_down();
        let downgraded = e.downgrade_to_hidden();
        if !e.has_remaining_duration() {
            if modified {
                break;
            }
            if expiry_cancelled(host, i) {
                next = i + 1;
                continue;
            }
            let fx = host.effects();
            fx.list.remove(i);
            fx.on_removed(effect);
            continue;
        }
        let updated = e.clone();
        if downgraded {
            fx.on_updated(&updated, true, None);
        } else if updated.duration % 600 == 0 {
            fx.on_updated(&updated, false, None);
        }
        if modified {
            break;
        }
        next = i + 1;
    }
    for new in std::mem::take(&mut host.effects().deferred) {
        add(host, new);
    }
}

/// Bukkit's `EntityPotionEffectEvent` of the effect at `index` running out: whether a plugin
/// keeps it.
fn expiry_cancelled(host: &mut dyn EffectHost, index: usize) -> bool {
    if !host.wants_effect_changes() {
        return false;
    }
    let Some(old) = host.effects().list.get(index).cloned() else {
        return false;
    };
    let change = EffectChange {
        old: Some(&old),
        new: None,
        action: effect_action::REMOVED,
        cause: effect_cause::EXPIRATION,
        source: 0,
    };
    host.effect_change(change, None) == EffectVerdict::Cancelled
}

/// `removeEffect` for a plugin `cause` (`effect_cause`): fires `EntityPotionEffectEvent`
/// first; returns whether it was active and removed.
pub fn remove_by(host: &mut dyn EffectHost, effect: MobEffect, cause: u32) -> bool {
    if host.wants_effect_changes()
        && let Some(old) = host.effects().get(effect).cloned()
    {
        let change = EffectChange {
            old: Some(&old),
            new: None,
            action: effect_action::REMOVED,
            cause,
            source: 0,
        };
        if host.effect_change(change, None) == EffectVerdict::Cancelled {
            return false;
        }
    }
    host.effects().remove(effect)
}

/// `removeAllEffects` for a plugin `cause` (`effect_cause`): fires `EntityPotionEffectEvent`
/// per effect first, cancelled effects stay; returns whether any was removed.
pub fn clear_by(host: &mut dyn EffectHost, cause: u32) -> bool {
    if !host.wants_effect_changes() {
        return host.effects().clear();
    }
    let all: Vec<EffectInstance> = host.effects().iter().cloned().collect();
    let mut removed = false;
    for old in all {
        let change = EffectChange {
            old: Some(&old),
            new: None,
            action: effect_action::CLEARED,
            cause,
            source: 0,
        };
        if host.effect_change(change, None) != EffectVerdict::Cancelled {
            removed |= host.effects().remove(old.effect);
        }
    }
    removed
}

/// `MobEffect.applyEffectTick`: whether the effect stays.
pub fn apply_tick(
    data: Option<&hybrid_gamedata::GameData>,
    effect: MobEffect,
    host: &mut dyn EffectHost,
    amplifier: i32,
) -> bool {
    match effect {
        MobEffect::REGENERATION => {
            if host.health() < host.max_health() {
                host.heal(1.0, crate::hook_events::regain_reason::MAGIC_REGEN);
            }
            true
        }
        MobEffect::POISON => {
            if host.health() > 1.0 {
                host.hurt(HurtKind::Magic, 1.0);
            }
            true
        }
        MobEffect::WITHER => {
            host.hurt(HurtKind::Wither, 1.0);
            true
        }
        MobEffect::HUNGER => {
            host.exhaust(0.005 * (amplifier as f32 + 1.0));
            true
        }
        MobEffect::FREEZING => {
            host.freeze_for_ticks(data, 1);
            true
        }
        MobEffect::ABSORPTION => host.absorption() > 0.0,
        MobEffect::SATURATION => {
            host.eat(amplifier.wrapping_add(1), 1.0);
            true
        }
        MobEffect::INSTANT_HEALTH | MobEffect::INSTANT_DAMAGE => {
            heal_or_harm(data, effect, host, amplifier, None, HurtKind::Magic);
            true
        }
        MobEffect::BAD_OMEN => host.bad_omen_tick(amplifier),
        MobEffect::RAID_OMEN => host.raid_omen_tick(amplifier),
        _ => true,
    }
}

/// `HealOrHarmMobEffect.applyEffectTick` (`scale` `None`) and `applyInstantaneousEffect`.
fn heal_or_harm(
    data: Option<&hybrid_gamedata::GameData>,
    effect: MobEffect,
    host: &mut dyn EffectHost,
    amplifier: i32,
    scale: Option<f64>,
    source: HurtKind,
) {
    let harm = effect == MobEffect::INSTANT_DAMAGE;
    let shift = u32::try_from(amplifier).unwrap_or(0);
    let heal_base = 4_i32.wrapping_shl(shift);
    let harm_base = 6_i32.wrapping_shl(shift);
    if harm == host.inverted_heal_and_harm(data) {
        let amount = match scale {
            None => heal_base.max(0) as f32,
            Some(s) => (s * f64::from(heal_base) + 0.5) as i32 as f32,
        };
        host.heal(amount, crate::hook_events::regain_reason::MAGIC);
    } else {
        let amount = match scale {
            None => harm_base as f32,
            Some(s) => (s * f64::from(harm_base) + 0.5) as i32 as f32,
        };
        host.hurt(source, amount);
    }
}

/// `MobEffect.applyInstantaneousEffect(level, source, owner, mob, amplifier, scale)`: instant
/// health and damage scale with the distance; other effects tick once.
pub fn apply_instantaneous(
    data: Option<&hybrid_gamedata::GameData>,
    effect: MobEffect,
    host: &mut dyn EffectHost,
    amplifier: i32,
    scale: f64,
    source: HurtKind,
) {
    match effect {
        MobEffect::INSTANT_HEALTH | MobEffect::INSTANT_DAMAGE => {
            // A missing source deals plain magic damage.
            let source = match source {
                HurtKind::IndirectMagic {
                    direct: None,
                    owner: None,
                } => HurtKind::Magic,
                other => other,
            };
            heal_or_harm(data, effect, host, amplifier, Some(scale), source);
        }
        _ => {
            apply_tick(data, effect, host, amplifier);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Host {
        fx: ActiveEffects,
        health: f32,
        absorption: f32,
        hurt: Vec<(HurtKind, f32)>,
        undead: bool,
        ticks: i32,
        exhaustion: f32,
        village: bool,
    }

    impl EffectHost for Host {
        fn effects(&mut self) -> &mut ActiveEffects {
            &mut self.fx
        }
        fn bad_omen_tick(&mut self, amplifier: i32) -> bool {
            if self.village {
                self.fx
                    .add_deferred(EffectInstance::new(MobEffect::RAID_OMEN, 600, amplifier));
            }
            !self.village
        }
        fn health(&self) -> f32 {
            self.health
        }
        fn max_health(&self) -> f32 {
            20.0
        }
        fn heal(&mut self, amount: f32, _reason: u32) {
            self.health = (self.health + amount).min(20.0);
        }
        fn hurt(&mut self, kind: HurtKind, amount: f32) -> bool {
            self.hurt.push((kind, amount));
            self.health -= amount;
            true
        }
        fn absorption(&self) -> f32 {
            self.absorption
        }
        fn set_absorption(&mut self, amount: f32) {
            self.absorption = amount;
        }
        fn inverted_heal_and_harm(&self, _data: Option<&hybrid_gamedata::GameData>) -> bool {
            self.undead
        }
        fn tick_count(&self) -> i32 {
            self.ticks
        }
        fn exhaust(&mut self, amount: f32) {
            self.exhaustion += amount;
        }
    }

    #[test]
    fn poison_hits_every_25_ticks_and_never_kills() {
        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let mut host = Host {
            health: 3.0,
            ..Host::default()
        };
        add(&mut host, EffectInstance::new(MobEffect::POISON, 100, 0));
        for _ in 0..100 {
            tick(game_data, &mut host);
        }
        // Damage at remaining durations 100, 75 (then health is 1 and stays).
        assert_eq!(host.hurt.len(), 2);
        assert_eq!(host.health, 1.0);
        assert!(host.fx.is_empty());
        let events = host.fx.take_events();
        assert!(matches!(
            events.first(),
            Some(EffectEvent::Update { blend: true, .. })
        ));
        assert_eq!(events.last(), Some(&EffectEvent::Remove(MobEffect::POISON)));
    }

    #[test]
    fn instant_health_harms_the_undead() {
        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let mut host = Host {
            health: 20.0,
            undead: true,
            ..Host::default()
        };
        add(
            &mut host,
            EffectInstance::new(MobEffect::INSTANT_HEALTH, 1, 1),
        );
        tick(game_data, &mut host);
        assert_eq!(host.hurt, vec![(HurtKind::Magic, 12.0)]);
        assert!(host.fx.is_empty());
    }

    #[test]
    fn absorption_and_health_boost_modifiers() {
        let mut host = Host::default();
        add(
            &mut host,
            EffectInstance::new(MobEffect::ABSORPTION, 2400, 3),
        );
        assert_eq!(host.absorption, 16.0);
        assert_eq!(host.fx.attribute(Attribute::MAX_ABSORPTION, 0.0), 16.0);
        add(
            &mut host,
            EffectInstance::new(MobEffect::HEALTH_BOOST, 100, 1),
        );
        assert_eq!(host.fx.attribute(Attribute::MAX_HEALTH, 20.0), 28.0);
        host.fx.clear();
        assert_eq!(host.fx.attribute(Attribute::MAX_HEALTH, 20.0), 20.0);
    }

    #[test]
    fn resistance_reduces_damage() {
        let mut host = Host::default();
        add(
            &mut host,
            EffectInstance::new(MobEffect::RESISTANCE, 100, 1),
        );
        assert_eq!(host.fx.resistance_damage(10.0), 6.0);
        add(
            &mut host,
            EffectInstance::new(MobEffect::RESISTANCE, 100, 4),
        );
        assert_eq!(host.fx.resistance_damage(10.0), 0.0);
    }

    #[test]
    fn hunger_exhausts_every_tick() {
        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let mut host = Host::default();
        add(&mut host, EffectInstance::new(MobEffect::HUNGER, 20, 2));
        for _ in 0..20 {
            tick(game_data, &mut host);
        }
        assert!((host.exhaustion - 0.3).abs() < 1e-5);
    }

    /// `MobEffectUtil.shouldEffectsRefillAirsupply`: Breath of the Nautilus stops the refill
    /// unless Water Breathing or Conduit Power is active too (S-11 of #272).
    #[test]
    fn breath_of_the_nautilus_refill() {
        let mut host = Host {
            health: 20.0,
            ..Host::default()
        };
        assert!(host.fx.refills_air());
        add(
            &mut host,
            EffectInstance::new(MobEffect::BREATH_OF_THE_NAUTILUS, 100, 0),
        );
        assert!(!host.fx.refills_air());
        add(
            &mut host,
            EffectInstance::new(MobEffect::CONDUIT_POWER, 100, 0),
        );
        assert!(host.fx.refills_air());
    }

    /// `tickEffects` and its `ConcurrentModificationException` (S-13 of #272): Bad Omen adding
    /// Raid Omen stops the tick, so Bad Omen stays a tick longer and the later effects skip
    /// it; the next tick removes Bad Omen and sets Raid Omen back to 600 before Raid Omen
    /// (later in the order) ticks down to 599.
    #[test]
    fn effect_added_by_a_tick_stops_the_tick() {
        let data: Option<&hybrid_gamedata::GameData> = None;
        let mut host = Host {
            health: 20.0,
            village: true,
            ..Host::default()
        };
        add(&mut host, EffectInstance::new(MobEffect::BAD_OMEN, 100, 0));
        add(&mut host, EffectInstance::new(MobEffect::INFESTED, 100, 0));
        let duration = |h: &Host, e| h.fx.get(e).map(|i| i.duration);
        tick(data, &mut host);
        assert_eq!(duration(&host, MobEffect::BAD_OMEN), Some(100));
        assert_eq!(duration(&host, MobEffect::INFESTED), Some(100));
        assert_eq!(duration(&host, MobEffect::RAID_OMEN), Some(600));
        tick(data, &mut host);
        assert_eq!(duration(&host, MobEffect::BAD_OMEN), None);
        assert_eq!(duration(&host, MobEffect::INFESTED), Some(99));
        assert_eq!(duration(&host, MobEffect::RAID_OMEN), Some(599));
    }
}
