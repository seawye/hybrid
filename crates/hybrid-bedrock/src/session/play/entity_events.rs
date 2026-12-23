//! Links, rotation, equipment, motion and events of Java entities.

use super::super::{Kind, Session, f3};
use super::{actor_flags, java_type_name};
use crate::looks;
use crate::packets::{self as bp, actor_event, id, level_event, meta};
use hybrid_platform::time::{Duration, Instant};
use hybrid_protocol::codec::Reader as JReader;
use hybrid_protocol::item::ItemStack;
use hybrid_protocol::packets::play::clientbound::{self as pcb};

/// The length of the ravager's bite on Bedrock (`variable.bite_anim_duration`).
const RAVAGER_BITE: Duration = Duration::from_millis(750);

/// The Bedrock actor event (and its data) of a Java `EntityEvent` id of 26.4.
fn actor_event_of(event: i8, java_name: &str) -> Option<(u8, i32)> {
    let event = match event {
        // The hit of a spear charge.
        2 => actor_event::KINETIC_DAMAGE_DEALT,
        3 => actor_event::DEATH,
        // Attacks of iron golems, evoker fangs, wardens, hoglins, zoglins, creakings.
        4 if matches!(
            java_name,
            "minecraft:iron_golem"
                | "minecraft:evoker_fangs"
                | "minecraft:warden"
                | "minecraft:hoglin"
                | "minecraft:zoglin"
                | "minecraft:creaking"
        ) =>
        {
            actor_event::START_ATTACKING
        }
        // Tamed or not, and an ocelot that trusts or not.
        6 | 40 => actor_event::TAME_FAILED,
        7 | 41 => actor_event::TAME_SUCCEEDED,
        8 => actor_event::SHAKE_WETNESS,
        // In rain a wet wolf starts to shake and cancels it in the same tick, every tick.
        56 => actor_event::SHAKE_WETNESS_STOP,
        9 => actor_event::USE_ITEM,
        10 if java_name == "minecraft:sheep" => actor_event::EAT_GRASS,
        // An iron golem holds out a poppy and puts it away.
        11 => actor_event::FLOWER_OFFER,
        34 => actor_event::FLOWER_WITHDRAW,
        // Villager mating and animals in love.
        12 | 18 => actor_event::LOVE_PARTICLES,
        13 => actor_event::VILLAGER_ANGRY,
        14 => actor_event::VILLAGER_HAPPY,
        15 => actor_event::WITCH_HAT_MAGIC,
        17 => actor_event::FIREWORK_EXPLODE,
        21 => actor_event::GUARDIAN_ATTACK,
        58 if java_name == "minecraft:goat" => actor_event::START_ATTACKING,
        59 if java_name == "minecraft:goat" => actor_event::STOP_ATTACKING,
        61 => actor_event::VIBRATION_DETECTED,
        70 => return Some((actor_event::PRIME_TNT_MINECART, 80)),
        _ => return None,
    };
    Some((event, 0))
}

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
        let Some(java_name) = self
            .world
            .as_ref()
            .and_then(|w| w.entities.get(&e.entity_id))
            .map(|x| java_type_name(x.java_type))
        else {
            return;
        };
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
        let tags = self.enchantments.tags();
        let loved = tags.item_tag(hybrid_data::tags::item::PIGLIN_LOVED.name());
        let held = |s: &ItemStack| looks::held(s, loved.contains(&s.item));
        let hands = [
            (looks::MAIN_HAND, held(&eq[0])),
            (looks::OFF_HAND, held(&eq[1])),
        ];
        self.change_look(e.entity_id, &hands);
        let enchantments = self.enchantments.clone();
        let one = |s: &ItemStack| {
            let mut out = Vec::new();
            items.write_instance(&mut out, s, 0, &enchantments);
            out
        };
        let empty = ItemStack::EMPTY;
        let get = |i: usize| eq.get(i).unwrap_or(&empty);
        // Bedrock's sulfur cube holds the block it swallowed.
        let hand = if java_name == "minecraft:sulfur_cube" {
            6
        } else {
            0
        };
        self.send(
            id::MOB_EQUIPMENT,
            &bp::mob_equipment(runtime, &one(get(hand)), 0, 0),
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
        self.update_properties(e.entity_id);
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
        if let Some((event, data)) = actor_event_of(e.event, java_name) {
            self.send(id::ACTOR_EVENT, &bp::actor_event(runtime, event, data));
            return;
        }
        let java = e.entity_id;
        match e.event {
            // The poof of a spawner's mob and of a dying or converting mob.
            20 | 60 => self.entity_particles(java, "minecraft:poof", 1, 0.5, [0.0; 3]),
            // Shield block and shield break: the Java client plays the sound, like the next ones.
            29 => self.entity_sound(java, "item.shield.block"),
            // Broken equipment: shield, main hand ... feet, body, saddle.
            30 | 47..=52 | 65 | 68 => self.entity_sound(java, "random.break"),
            16 => self.entity_sound(java, "mob.zombie.remedy"),
            32 => self.entity_sound(java, "mob.armor_stand.hit"),
            // An armadillo peeks out, a creaking sways when hit.
            64 | 66 => self.show_gesture(java),
            31 => self.hook_pull(java),
            35 => self.totem(java, runtime, own),
            // A dolphin shows the way, a villager sweats in a raid, a mob drowns.
            38 => {
                self.entity_particles(java, "minecraft:happy_villager", 7, 0.5, [0.9, 0.3, 0.9]);
            }
            42 => self.entity_particles(java, "minecraft:splash", 5, 2.0, [0.6, 1.0, 0.6]),
            67 => self.entity_particles(java, "minecraft:bubble", 8, 1.0, [1.0; 3]),
            46 => {
                // Teleport particles (chorus fruit, endermen, shulkers).
                if let Some(pos) = self.entity_pos(java) {
                    let at = f3([pos[0], pos[1] + 1.0, pos[2]]);
                    self.send(
                        id::LEVEL_EVENT,
                        &bp::level_event(level_event::PARTICLES_TELEPORT, at, 0),
                    );
                }
            }
            // A ravager bites.
            4 if java_name == "minecraft:ravager" => self.set_event_flags(
                java,
                1i64.wrapping_shl(meta::FLAG2_DELAYED_ATTACK),
                &[(RAVAGER_BITE, 0)],
            ),
            // A ravager is stunned for 40 ticks and then roars for 20.
            39 => {
                let roaring = 1i64.wrapping_shl(meta::FLAG2_ROARING);
                self.set_event_flags(
                    java,
                    1i64.wrapping_shl(meta::FLAG2_STUNNED),
                    &[
                        (Duration::from_secs(2), roaring),
                        (Duration::from_secs(3), 0),
                    ],
                );
            }
            62 => self.set_event_flags(
                java,
                1i64.wrapping_shl(meta::FLAG2_SONIC_BOOM),
                &[(Duration::from_secs(3), 0)],
            ),
            69 => {
                self.entity_particles(java, "minecraft:poof", 8, 1.0, [1.5, 0.5, 1.5]);
                self.roar_push(java);
            }
            _ => {}
        }
    }

    /// Shows the `FLAGS_TWO` bits `now` on an entity and each of `later` after its time.
    fn set_event_flags(&mut self, java: i32, now: i64, later: &[(Duration, i64)]) {
        self.event_flags.retain(|(_, e, _)| *e != java);
        let start = hybrid_platform::time::now();
        for &(after, flags) in later {
            if let Some(at) = start.checked_add(after) {
                self.event_flags.push((at, java, flags));
            }
        }
        self.show_event_flags(java, now);
    }

    fn show_event_flags(&mut self, java: i32, flags: i64) {
        let Some(e) = self.world.as_mut().and_then(|w| w.entities.get_mut(&java)) else {
            return;
        };
        e.event_flags = flags;
        let e = e.clone();
        let (fl, fl2, _) = self.data_flags(java, &e, None, [false; 3]);
        let m = bp::Metadata::default()
            .long(meta::FLAGS, fl)
            .long(meta::FLAGS_TWO, fl2);
        let runtime = self.actor(java);
        self.send(id::SET_ACTOR_DATA, &bp::set_actor_data(runtime, &m));
    }

    /// Changes the flags of entity events whose time is over.
    pub(crate) fn expire_event_flags(&mut self, now: Instant) {
        while let Some(i) = self.event_flags.iter().position(|(at, ..)| *at <= now) {
            let (_, java, flags) = self.event_flags.remove(i);
            self.show_event_flags(java, flags);
        }
    }

    /// `FishingHook.pullEntity`: the Java client pulls itself to the angler that reels it in.
    fn hook_pull(&mut self, hook: i32) {
        let Some(w) = &self.world else {
            return;
        };
        let Some(e) = w.entities.get(&hook) else {
            return;
        };
        if e.hooked.checked_sub(1) != Some(w.java_id) {
            return;
        }
        let (from, own) = (e.pos, w.java_id);
        if let Some(to) = self.entity_pos(e.data) {
            let pull = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
            self.add_motion(own, pull.map(|v| v * 0.1));
        }
    }

    /// `Ravager.applyRoarKnockbackClient`: the Java client pushes itself away from a roar
    /// within 4 blocks of the ravager's box.
    fn roar_push(&mut self, ravager: i32) {
        let Some(w) = &self.world else {
            return;
        };
        let Some(e) = w.entities.get(&ravager) else {
            return;
        };
        let (p, r) = (w.pos, e.pos);
        let d = [p[0] - r[0], p[1] - r[1], p[2] - r[2]];
        // The half widths of both boxes (1.95 and 0.6), their heights 2.2 and 1.8.
        let reach = 4.0 + 0.975 + 0.3;
        if d[0].abs() >= reach || d[2].abs() >= reach || d[1] >= 6.2 || d[1] <= -5.8 {
            return;
        }
        let own = w.java_id;
        let dd = (d[0] * d[0] + d[2] * d[2]).max(0.001);
        self.add_motion(own, [d[0] / dd * 4.0, 0.2, d[2] / dd * 4.0]);
    }

    /// `count` particles of a Java type around a point `height` above an entity's feet.
    fn entity_particles(
        &mut self,
        java: i32,
        particle: &str,
        count: i32,
        height: f64,
        dist: [f32; 3],
    ) {
        if let (Some(pos), Some(name)) = (
            self.entity_pos(java),
            crate::data::particle_name(particle, self.version),
        ) {
            self.spawn_particles(name, [pos[0], pos[1] + height, pos[2]], count, dist);
        }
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
