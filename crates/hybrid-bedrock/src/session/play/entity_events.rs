//! Links, rotation, equipment, motion and events of Java entities.

use super::super::{Kind, Session, f3};
use super::{actor_flags, java_type_name};
use crate::packets::{self as bp, actor_event, id, level_event, meta};
use hybrid_protocol::codec::Reader as JReader;
use hybrid_protocol::item::ItemStack;
use hybrid_protocol::packets::play::clientbound::{self as pcb};

impl Session {
    /// `set_entity_link`: a lead between an entity and its holder (`0`: none).
    pub(crate) fn java_entity_link(&mut self, leashed: i32, holder: i32) {
        let Some(e) = self
            .world
            .as_mut()
            .and_then(|w| w.entities.get_mut(&leashed))
        else {
            return;
        };
        e.leashed = holder != 0;
        let holder_runtime = if holder == 0 {
            -1
        } else {
            i64::try_from(self.actor(holder)).unwrap_or(-1)
        };
        let Some(flags) = self.actor_flags_of(leashed) else {
            return;
        };
        let m = bp::Metadata::default()
            .long(meta::FLAGS, flags)
            .long(meta::LEASH_HOLDER, holder_runtime);
        let runtime = self.actor(leashed);
        self.send(id::SET_ACTOR_DATA, &bp::set_actor_data(runtime, &m));
    }

    /// `player_rotation`: turns the own player (absolute or relative).
    pub(crate) fn java_player_rotation(&mut self, p: &pcb::PlayerRotation) {
        let Some(w) = &mut self.world else {
            return;
        };
        w.yaw = if p.relative_y {
            w.yaw + p.y_rot
        } else {
            p.y_rot
        };
        w.pitch = if p.relative_x {
            w.pitch + p.x_rot
        } else {
            p.x_rot
        };
        let pos = w.pos;
        self.send_own_position(pos);
    }

    /// Sends the flags of a known entity again (after a change outside its entity data).
    pub(crate) fn send_actor_flags(&mut self, java: i32) {
        let Some(e) = self
            .world
            .as_ref()
            .and_then(|w| w.entities.get(&java))
            .filter(|e| matches!(e.kind, Kind::Actor | Kind::Player))
            .cloned()
        else {
            return;
        };
        let tnt = java_type_name(e.java_type) == "minecraft:tnt";
        let m =
            bp::Metadata::default().long(meta::FLAGS, actor_flags(&e, e.kind == Kind::Player, tnt));
        let runtime = self.actor(java);
        self.send(id::SET_ACTOR_DATA, &bp::set_actor_data(runtime, &m));
    }

    pub(crate) fn java_equipment(&mut self, e: &pcb::SetEquipment) {
        if self
            .world
            .as_ref()
            .is_some_and(|w| w.java_id == e.entity_id)
        {
            return;
        }
        if !self
            .world
            .as_ref()
            .is_some_and(|w| w.entities.contains_key(&e.entity_id))
        {
            return;
        }
        // 7: the saddle slot (Bedrock shows it as a flag).
        if let Some((_, saddle)) = e.slots.iter().rev().find(|(slot, _)| *slot == 7) {
            let saddled = !saddle.is_empty();
            let changed = self
                .world
                .as_mut()
                .and_then(|w| w.entities.get_mut(&e.entity_id))
                .is_some_and(|ent| std::mem::replace(&mut ent.saddled, saddled) != saddled);
            if changed {
                self.send_actor_flags(e.entity_id);
            }
        }
        let runtime = self.actor(e.entity_id);
        let items = self.version.palette.items();
        let eq = self.equipment.entry(e.entity_id).or_default();
        for (slot, stack) in &e.slots {
            if let Some(s) = eq.get_mut(usize::from(*slot)) {
                *s = stack.clone();
            }
        }
        let eq = eq.clone();
        let enchantments = self.enchantments.clone();
        let one = |s: &ItemStack| {
            let mut out = Vec::new();
            items.write_instance(&mut out, s, 0, &enchantments);
            out
        };
        let empty = ItemStack::EMPTY;
        let get = |i: usize| eq.get(i).unwrap_or(&empty);
        self.send(
            id::MOB_EQUIPMENT,
            &bp::mob_equipment(runtime, &one(get(0)), 0, 0),
        );
        self.send(
            id::MOB_EQUIPMENT,
            &bp::mob_equipment(runtime, &one(get(1)), 1, 119),
        );
        let mut armour = Vec::new();
        for i in [5usize, 4, 3, 2, 6] {
            armour.extend_from_slice(&one(get(i)));
        }
        self.send(
            id::MOB_ARMOUR_EQUIPMENT,
            &bp::mob_armour_equipment(runtime, &armour),
        );
    }

    pub(crate) fn java_motion(&mut self, m: &pcb::SetEntityMotion) {
        let known = self.world.as_ref().is_some_and(|w| {
            w.java_id == m.entity_id
                || w.entities
                    .get(&m.entity_id)
                    .is_some_and(|e| e.kind != Kind::PendingItem)
        });
        if known {
            let v = m.movement.0;
            let runtime = self.actor(m.entity_id);
            self.send(
                id::SET_ACTOR_MOTION,
                &bp::set_actor_motion(runtime, f3([v.x, v.y, v.z])),
            );
        }
    }

    pub(crate) fn java_take_item(&mut self, t: &pcb::TakeItemEntity) {
        let known = self.world.as_ref().is_some_and(|w| {
            w.entities
                .get(&t.item_id)
                .is_some_and(|e| e.kind == Kind::Item)
        });
        if known {
            let (item, taker) = (self.actor(t.item_id), self.actor(t.player_id));
            self.send(id::TAKE_ITEM_ACTOR, &bp::take_item_actor(item, taker));
        }
    }

    pub(crate) fn java_swing(&mut self, s: &pcb::SwingAnimation) {
        let runtime = self.actor(s.entity_id);
        if self
            .world
            .as_ref()
            .is_some_and(|w| w.java_id != s.entity_id)
        {
            self.send(id::ANIMATE, &bp::animate(1, runtime, self.version));
        }
    }

    pub(crate) fn java_hurt(&mut self, entity_id: i32) {
        let runtime = self.actor(entity_id);
        self.send(
            id::ACTOR_EVENT,
            &bp::actor_event(runtime, actor_event::HURT, 0),
        );
    }

    pub(crate) fn java_entity_event(&mut self, e: &pcb::EntityEvent) {
        let runtime = self.actor(e.entity_id);
        let own = self
            .world
            .as_ref()
            .is_some_and(|w| w.java_id == e.entity_id);
        let java_name = self
            .world
            .as_ref()
            .and_then(|w| w.entities.get(&e.entity_id))
            .map_or("", |x| java_type_name(x.java_type));
        // 22/23: reduced debug info on/off (`/gamerule reducedDebugInfo`): no coordinates.
        if own && matches!(e.event, 22 | 23) {
            let reduced = e.event == 22;
            if let Some(w) = &mut self.world {
                w.reduced_debug = reduced;
            }
            self.send(
                id::GAME_RULES_CHANGED,
                &bp::game_rule_changed("showcoordinates", !reduced),
            );
            return;
        }
        // `EntityEvent` ids of 26.3.
        let event = match e.event {
            3 => actor_event::DEATH,
            // Attacks of iron golems, evoker fangs, wardens, ravagers, hoglins and zoglins.
            4 if matches!(
                java_name,
                "minecraft:iron_golem"
                    | "minecraft:evoker_fangs"
                    | "minecraft:warden"
                    | "minecraft:ravager"
                    | "minecraft:hoglin"
                    | "minecraft:zoglin"
            ) =>
            {
                actor_event::START_ATTACKING
            }
            9 => actor_event::USE_ITEM,
            46 => {
                // Teleport particles (chorus fruit, endermen, shulkers).
                if let Some(pos) = self.entity_pos(e.entity_id) {
                    let at = f3([pos[0], pos[1] + 1.0, pos[2]]);
                    self.send(
                        id::LEVEL_EVENT,
                        &bp::level_event(level_event::PARTICLES_TELEPORT, at, 0),
                    );
                }
                return;
            }
            58 if java_name == "minecraft:goat" => actor_event::START_ATTACKING,
            59 if java_name == "minecraft:goat" => actor_event::STOP_ATTACKING,
            60 => {
                // The poof of a dying or converting mob.
                if let (Some(pos), Some(name)) = (
                    self.entity_pos(e.entity_id),
                    crate::data::particle_name("minecraft:poof", self.version),
                ) {
                    let dimension = self.dimension();
                    let at = f3([pos[0], pos[1] + 0.5, pos[2]]);
                    self.send(
                        id::SPAWN_PARTICLE_EFFECT,
                        &bp::spawn_particle_effect(dimension, at, name),
                    );
                }
                return;
            }
            6 => actor_event::TAME_FAILED,
            7 => actor_event::TAME_SUCCEEDED,
            8 => actor_event::SHAKE_WETNESS,
            10 if java_name == "minecraft:sheep" => actor_event::EAT_GRASS,
            // Villager mating and animals in love.
            12 | 18 => actor_event::LOVE_PARTICLES,
            13 => actor_event::VILLAGER_ANGRY,
            14 => actor_event::VILLAGER_HAPPY,
            15 => actor_event::WITCH_HAT_MAGIC,
            17 => actor_event::FIREWORK_EXPLODE,
            29 | 30 => {
                // Shield block and shield break: the Java client plays the sound.
                let sound = if e.event == 29 {
                    "item.shield.block"
                } else {
                    "random.break"
                };
                self.entity_sound(e.entity_id, sound);
                return;
            }
            35 => {
                self.totem(e.entity_id, runtime, own);
                return;
            }
            // Equipment breaks (main hand ... feet, body): the Java client plays the sound.
            47..=52 | 65 => {
                self.entity_sound(e.entity_id, "random.break");
                return;
            }
            _ => return,
        };
        self.send(id::ACTOR_EVENT, &bp::actor_event(runtime, event, 0));
    }

    /// The position of a known entity or the own player.
    fn entity_pos(&self, java: i32) -> Option<[f64; 3]> {
        let w = self.world.as_ref()?;
        if w.java_id == java {
            Some(w.pos)
        } else {
            w.entities.get(&java).map(|e| e.pos)
        }
    }

    /// A sound at an entity (or the own player).
    fn entity_sound(&mut self, java: i32, sound: &str) {
        let Some(w) = &self.world else {
            return;
        };
        let pos = if w.java_id == java {
            w.pos
        } else if let Some(e) = w.entities.get(&java) {
            e.pos
        } else {
            return;
        };
        self.send(
            id::PLAY_SOUND,
            &bp::play_sound(sound, f3(pos), 1.0, 1.0, self.version),
        );
    }

    /// A totem of undying saves an entity. Bedrock animates it only with the totem in the
    /// own player's hand, which Java already took: it is shown in the off hand for the event.
    fn totem(&mut self, java: i32, runtime: u64, own: bool) {
        self.entity_sound(java, "random.totem");
        if own {
            let totem = super::super::inventory::Slot {
                stack: ItemStack::new(hybrid_data::item::ids::TOTEM_OF_UNDYING.0, 1),
                net: 0,
            };
            let item = self.instance(&totem);
            self.send(
                id::INVENTORY_CONTENT,
                &bp::inventory_content(bp::window::OFFHAND, 1, &item),
            );
        }
        self.send(
            id::ACTOR_EVENT,
            &bp::actor_event(runtime, actor_event::TALISMAN_ACTIVATE, 0),
        );
        if own {
            let offhand = self
                .inv
                .slots
                .get(45)
                .map(|s| self.instance(s))
                .unwrap_or_default();
            self.send(
                id::INVENTORY_CONTENT,
                &bp::inventory_content(bp::window::OFFHAND, 1, &offhand),
            );
        }
    }

    /// Java `animate`: waking up and critical hits.
    pub(super) fn java_animate(&mut self, r: &mut JReader<'_>) {
        let (Ok(entity), Ok(action)) = (r.varint(), r.u8()) else {
            return;
        };
        let action = match action {
            0 => bp::animate::WAKE_UP,
            1 => bp::animate::CRITICAL_HIT,
            2 => bp::animate::MAGIC_CRITICAL_HIT,
            _ => return,
        };
        let runtime = self.actor(entity);
        self.send(id::ANIMATE, &bp::animate(action, runtime, self.version));
    }

    // ---- Java -> Bedrock: the own player ------------------------------------------------
}
