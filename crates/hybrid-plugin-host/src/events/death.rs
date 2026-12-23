//! The events of a death: `PLAYER_DEATH`, `ENTITY_DYING` (both before anything of it happens)
//! and `ENTITY_DEATH`.

use hybrid_abi::events::{self as ev, event};
use hybrid_abi::{self as abi, Items};

use super::bus::{self, record};
use super::{NewText, TextSlot, id, uuid};
use crate::PluginHost;
use crate::api::events::convert::Conv;
use crate::api::keys;

/// The sound of a death.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeathSound {
    /// The sound event; empty for none.
    pub name: String,
    /// Its category ([`sound_source`](hybrid_abi::players::sound_source)).
    pub source: u32,
    /// Its volume.
    pub volume: f32,
    /// Its pitch.
    pub pitch: f32,
    /// Whether it plays.
    pub plays: bool,
}

/// Who dies of what.
#[derive(Clone, Copy, Debug)]
pub struct Victim<'a> {
    /// The index of its world.
    pub world: u32,
    /// The entity.
    pub entity: u128,
    /// Its type; not read for a player.
    pub kind: &'a str,
    /// The damage type.
    pub damage_type: &'a str,
    /// The entity responsible.
    pub killer: Option<u128>,
}

/// What a player's death does, as the server starts it and the plugins leave it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerDeath {
    /// The player lives on.
    pub cancelled: bool,
    /// The death message a plugin set (an empty one shows none); `None` keeps the server's.
    pub message: Option<NewText>,
    /// The text a plugin set for the death screen.
    pub screen_message: Option<NewText>,
    /// Whether the player keeps its inventory.
    pub keep_inventory: bool,
    /// What becomes of its level ([`level_fate`](hybrid_abi::events::level_fate)).
    pub level_fate: u32,
    /// The drops as an SNBT list; what the plugins set in their place, else `None` afterwards.
    pub drops: Option<String>,
    /// The experience that drops.
    pub experience: i32,
    /// The level after the respawn.
    pub new_level: i32,
    /// The total experience after the respawn.
    pub new_total_experience: i32,
    /// The points given at the respawn.
    pub new_experience: i32,
    /// The sound.
    pub sound: DeathSound,
    /// The health of a player that lives on.
    pub revive_health: f64,
}

/// What a mob's death does, as the server starts it and the plugins leave it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityDying {
    /// It lives on.
    pub cancelled: bool,
    /// The drops as an SNBT list; what the plugins set in their place, else `None` afterwards.
    pub drops: Option<String>,
    /// The experience that drops.
    pub experience: i32,
    /// The sound.
    pub sound: DeathSound,
    /// The health it lives on with.
    pub revive_health: f64,
}

impl DeathSound {
    /// Takes over what the handlers left in the record; a key that is none keeps the sound.
    fn read(&mut self, sound: abi::Key, source: u32, (volume, pitch): (f32, f32), plays: u32) {
        if sound == abi::key::NONE {
            self.name.clear();
        } else if let Some(name) = keys::name(sound) {
            name.clone_into(&mut self.name);
        }
        self.source = source;
        self.volume = volume;
        self.pitch = pitch;
        self.plays = plays != 0;
    }
}

impl PluginHost {
    /// A player is about to die; `message` is its death message as JSON (empty when none is
    /// shown), `full` the same without that rule and `access` its world as far as the hook site
    /// lends it.
    pub fn player_death(
        &self,
        access: Option<&mut dyn crate::api::World>,
        victim: Victim<'_>,
        (message, full): (&str, &str),
        death: &mut PlayerDeath,
    ) {
        let kind = event::PLAYER_DEATH;
        if !self.wants(kind) {
            return;
        }
        let (slot, screen) = (TextSlot::display(), TextSlot::display());
        let drops = death.drops.take().unwrap_or_default();
        let mut d = std::mem::take(death);
        d.cancelled = self.inner.fire_kind(
            kind,
            access,
            false,
            &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                let (world, stacks) = (conv.world(victim.world), conv.items(&drops));
                let items = conv.items_slot();
                let r = record!(
                    h,
                    c,
                    event::PLAYER_DEATH,
                    ev::PlayerDeathEvent {
                        world,
                        player: id(victim.entity),
                        damage_type: Conv::key(victim.damage_type),
                        killer: uuid(victim.killer),
                        message: abi::Str::new(message),
                        message_out: slot.out(),
                        keep_inventory: u32::from(d.keep_inventory),
                        level_fate: d.level_fate,
                        drops: Items::new(&stacks),
                        drops_out: items.record(),
                        experience: d.experience,
                        new_level: d.new_level,
                        new_total_experience: d.new_total_experience,
                        new_experience: d.new_experience,
                        sound: Conv::key(&d.sound.name),
                        sound_source: d.sound.source,
                        sound_volume: d.sound.volume,
                        sound_pitch: d.sound.pitch,
                        play_sound: u32::from(d.sound.plays),
                        revive_health: d.revive_health,
                        full_message: abi::Str::new(full),
                        screen_message_out: screen.out(),
                    }
                );
                d.keep_inventory = r.keep_inventory != 0;
                d.level_fate = r.level_fate;
                d.experience = r.experience;
                d.new_level = r.new_level;
                d.new_total_experience = r.new_total_experience;
                d.new_experience = r.new_experience;
                d.revive_health = r.revive_health;
                let heard = (r.sound_volume, r.sound_pitch);
                d.sound.read(r.sound, r.sound_source, heard, r.play_sound);
                d.drops = items.take().or(d.drops.take());
            },
        );
        d.message = slot.take();
        d.screen_message = screen.take();
        *death = d;
    }

    /// A mob or armor stand is about to die; `access` is its world as far as the hook site
    /// lends it.
    pub fn entity_dying(
        &self,
        access: Option<&mut dyn crate::api::World>,
        victim: Victim<'_>,
        dying: &mut EntityDying,
    ) {
        let kind = event::ENTITY_DYING;
        if !self.wants(kind) {
            return;
        }
        let drops = dying.drops.take().unwrap_or_default();
        let mut d = std::mem::take(dying);
        d.cancelled = self.inner.fire_kind(
            kind,
            access,
            false,
            &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                let (world, stacks) = (conv.world(victim.world), conv.items(&drops));
                let items = conv.items_slot();
                let r = record!(
                    h,
                    c,
                    event::ENTITY_DYING,
                    ev::EntityDyingEvent {
                        world,
                        entity: id(victim.entity),
                        kind: Conv::key(victim.kind),
                        killer: uuid(victim.killer),
                        damage_type: Conv::key(victim.damage_type),
                        drops: Items::new(&stacks),
                        drops_out: items.record(),
                        experience: d.experience,
                        sound: Conv::key(&d.sound.name),
                        sound_source: d.sound.source,
                        sound_volume: d.sound.volume,
                        sound_pitch: d.sound.pitch,
                        play_sound: u32::from(d.sound.plays),
                        revive_health: d.revive_health,
                    }
                );
                d.experience = r.experience;
                d.revive_health = r.revive_health;
                let heard = (r.sound_volume, r.sound_pitch);
                d.sound.read(r.sound, r.sound_source, heard, r.play_sound);
                d.drops = items.take().or(d.drops.take());
            },
        );
        *dying = d;
    }

    /// A mob died; `access` is its world as far as the hook site lends it.
    pub fn entity_death(&self, access: Option<&mut dyn crate::api::World>, victim: Victim<'_>) {
        let kind = event::ENTITY_DEATH;
        if !self.wants(kind) {
            return;
        }
        self.inner.fire_kind(
            kind,
            access,
            false,
            &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    event::ENTITY_DEATH,
                    ev::EntityDeathEvent {
                        world: conv.world(victim.world),
                        entity: id(victim.entity),
                        kind: Conv::key(victim.kind),
                        damage_type: Conv::key(victim.damage_type),
                        killer: uuid(victim.killer),
                    }
                );
            },
        );
    }
}
