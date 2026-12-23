//! The death events of players and mobs: the game's records to the host's and back.

use hybrid_abi::events::{event, level_fate};
use hybrid_command_exec::items::EntitySlot;
use hybrid_game::entities::Entities;
use hybrid_game::hooks::{self as game, DamageWorld, HookWorld, LevelFate};
use hybrid_game::item::ItemStack;
use hybrid_game::level::Level;
use hybrid_plugin_host::api::Result;
use hybrid_plugin_host::{DeathSound, EntityDying, PlayerDeath, Victim};
use hybrid_protocol::text::Component;

use crate::player_events::{is_empty, new_component};
use crate::{Hooks, LevelView, inventories, players};

fn sound(s: &game::DeathSound) -> DeathSound {
    DeathSound {
        name: s.name.clone(),
        source: u32::try_from(s.source.id()).unwrap_or(0),
        volume: s.volume,
        pitch: s.pitch,
        plays: s.plays,
    }
}

/// The sound the plugins left; an unknown category keeps the server's.
fn heard(new: DeathSound, old: &game::DeathSound) -> game::DeathSound {
    let finite = |v: f32, or: f32| if v.is_finite() { v } else { or };
    game::DeathSound {
        source: players::category(new.source).unwrap_or(old.source),
        volume: finite(new.volume, old.volume),
        pitch: finite(new.pitch, old.pitch),
        name: new.name,
        plays: new.plays,
    }
}

fn json(text: Option<&Component>) -> String {
    text.map(Component::to_json_string).unwrap_or_default()
}

/// The stacks the plugins set; `None` when they cannot be read.
fn stacks(snbt: &str) -> Option<Vec<ItemStack>> {
    let mut items = game::parse_items(snbt)?;
    items.truncate(game::MAX_DROPS);
    Some(items)
}

fn experience(value: i32) -> i32 {
    game::experience_value(i64::from(value))
}

impl Hooks<'_> {
    pub(super) fn player_dying(
        &self,
        world: DamageWorld<'_>,
        player: u128,
        damage_type: &str,
        killer: Option<u128>,
        death: &mut game::Death,
    ) {
        if !self.host.wants(event::PLAYER_DEATH) {
            return;
        }
        let shown = json(death.message.as_ref());
        let full = json(death.message.as_ref().or(death.hidden_message.as_ref()));
        // The world as the damage event has it: `setKiller` of the dying player applies before
        // the death reads the kill credit.
        let mut view = self.view(HookWorld::default());
        view.damage = Some(world);
        let victim = Victim {
            world: self.world,
            entity: player,
            kind: "",
            damage_type,
            killer,
        };
        let mut record = PlayerDeath {
            keep_inventory: death.keep_inventory,
            drops: Some(game::items_snbt(&death.drops)),
            experience: death.experience,
            sound: sound(&death.sound),
            revive_health: death.revive_health,
            ..PlayerDeath::default()
        };
        self.host
            .player_death(Some(&mut view), victim, (&shown, &full), &mut record);
        death.cancelled = record.cancelled;
        death.revive_health = record.revive_health;
        if death.cancelled {
            return;
        }
        death.keep_inventory = record.keep_inventory;
        death.levels = match record.level_fate {
            level_fate::KEEP => LevelFate::Keep,
            level_fate::RESET => LevelFate::Reset {
                level: record.new_level,
                total: record.new_total_experience,
                points: record.new_experience,
            },
            _ => LevelFate::WithInventory,
        };
        if record.experience != death.experience {
            death.experience_out = Some(experience(record.experience));
        }
        death.drops_out = record.drops.as_deref().and_then(stacks);
        death.sound = heard(record.sound, &death.sound);
        if let Some(text) = record.message {
            death.message = (!is_empty(&text)).then(|| new_component(&text));
        }
        death.screen_message = record.screen_message.as_ref().map(new_component);
    }

    pub(super) fn mob_dying(
        &self,
        level: Option<&Level>,
        entities: &mut Entities,
        dying: &mut game::Dying,
    ) {
        if !self.host.wants(event::ENTITY_DYING) {
            return;
        }
        let mut view = self.view(HookWorld {
            level,
            ..HookWorld::default()
        });
        view.lent_entities = Some(entities);
        let victim = Victim {
            world: self.world,
            entity: dying.entity,
            kind: dying.entity_type,
            damage_type: &dying.damage_type,
            killer: Some(dying.killer).filter(|&k| k != 0),
        };
        let mut record = EntityDying {
            cancelled: false,
            drops: Some(game::items_snbt(&dying.drops)),
            experience: dying.experience,
            sound: sound(&dying.sound),
            revive_health: dying.revive_health,
        };
        self.host.entity_dying(Some(&mut view), victim, &mut record);
        dying.cancelled = record.cancelled;
        dying.revive_health = record.revive_health;
        dying.experience = experience(record.experience);
        dying.sound = heard(record.sound, &dying.sound);
        if let Some(drops) = record.drops.as_deref().and_then(stacks) {
            dying.drops = drops;
            dying.drops_changed = true;
        }
    }
}

impl LevelView<'_> {
    /// Puts `stack` into a slot of a mob whose death event runs with its world lent: a write that
    /// waited for the end of the step would find the mob emptied. Gives the stack back for any
    /// other entity.
    pub(super) fn set_dying_slot(
        &mut self,
        holder: u128,
        slot: &str,
        stack: ItemStack,
    ) -> Result<Option<ItemStack>> {
        let Ok(entities) = self.event_entities() else {
            return Ok(Some(stack));
        };
        let Some(id) = entities
            .store
            .by_uuid(holder)
            .filter(|&id| entities.mob(id).is_some_and(|m| m.dead))
        else {
            return Ok(Some(stack));
        };
        let slot = inventories::entity_slot(entities, id, slot)?;
        let Some(m) = entities.mob_mut(id) else {
            return Ok(Some(stack));
        };
        let target = match slot {
            EntitySlot::MobInventory(i) => {
                hybrid_game::mob::inventory_mut(m).and_then(|items| items.get_mut(i))
            }
            EntitySlot::MountChest(i) => hybrid_game::menu::mount_chest_mut(m, i),
            EntitySlot::Equipment(e) => {
                // Nobody hears a dying mob change its equipment.
                let _ = hybrid_game::equip::mob_set_slot(m, e, stack);
                entities.equipment_updates.push(id);
                return Ok(None);
            }
            _ => None,
        };
        let Some(target) = target else {
            return Ok(Some(stack));
        };
        *target = stack;
        Ok(None)
    }
}
