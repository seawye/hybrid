//! Spawning, removing and the entity data of Java entities.

use super::super::{EYE, Entity, Kind, Session, f3, uid};
use super::{
    actor_flags, base_flags, bedrock_block, java_type_name, painting_center, painting_size,
};
use crate::entity::{self, shared};
use crate::num::{angle_deg, f32_of};
use crate::packets::{self as bp, id, meta};
use hybrid_protocol::packets::play::clientbound::{self as pcb};
use hybrid_protocol::packets::play::serverbound::Hand;

impl Session {
    /// The player part of [`Self::add_entity`]: `entity` (a player named `name`) is stored and
    /// added.
    fn add_java_player(
        &mut self,
        e: &pcb::AddEntity,
        entity: &Entity,
        name: String,
        pos: [f64; 3],
    ) {
        let name = self.team_name(&name).unwrap_or(name);
        let Some(w) = &mut self.world else {
            return;
        };
        let mode = super::super::bedrock_game_mode(w.game_mode);
        w.entities.insert(e.entity_id, entity.clone());
        let eye = [pos[0], pos[1] + EYE, pos[2]];
        let body = bp::add_player(
            &bp::AddPlayer {
                uuid: e.uuid.0,
                name: &name,
                entity_id: uid(e.entity_id),
                pos: f3(eye),
                pitch: entity.pitch,
                yaw: entity.yaw,
                head_yaw: entity.head_yaw,
                game_mode: if mode == 6 { 0 } else { mode },
                sneaking: false,
                skull: false,
            },
            self.version,
        );
        self.send(id::ADD_PLAYER, &body);
        self.below_name_of(e.entity_id);
    }

    /// The mannequin part of [`Self::add_entity`]: a player model, a nameless list entry for
    /// the skin, then the player.
    fn add_mannequin(&mut self, e: &pcb::AddEntity, entity: &Entity, pos: [f64; 3]) {
        let skin = std::sync::Arc::clone(&self.shared.plain);
        let entry = bp::ListEntry {
            uuid: e.uuid.0,
            entity_id: uid(e.entity_id),
            name: "",
            xuid: "",
            skin: &skin,
        };
        self.send(
            id::PLAYER_LIST,
            &bp::player_list_add(&[entry], self.version),
        );
        let body = bp::add_player(
            &bp::AddPlayer {
                uuid: e.uuid.0,
                name: "",
                entity_id: uid(e.entity_id),
                pos: f3([pos[0], pos[1] + EYE, pos[2]]),
                pitch: entity.pitch,
                yaw: entity.yaw,
                head_yaw: entity.head_yaw,
                game_mode: 0,
                sneaking: false,
                skull: false,
            },
            self.version,
        );
        self.send(id::ADD_PLAYER, &body);
        self.send(id::PLAYER_LIST, &bp::player_list_remove(&[e.uuid.0]));
    }

    pub(crate) fn add_entity(&mut self, e: &pcb::AddEntity) {
        let Some(w) = &mut self.world else {
            return;
        };
        let pos = [e.position.x, e.position.y, e.position.z];
        let mut entity = Entity {
            pos,
            yaw: angle_deg(e.y_rot),
            pitch: angle_deg(e.x_rot),
            head_yaw: angle_deg(e.y_head_rot),
            kind: Kind::Actor,
            java_type: u16::try_from(e.entity_type).unwrap_or(u16::MAX),
            ..Entity::default()
        };
        let kind = u16::try_from(e.entity_type)
            .ok()
            .filter(|&k| usize::from(k) < hybrid_data::entity::ENTITY_TYPES.len())
            .map(hybrid_data::entity::EntityTypeId);
        if kind == Some(hybrid_data::entity::ids::PLAYER) {
            let name = w.names.get(&e.uuid.0).cloned().unwrap_or_default();
            entity.kind = Kind::Player;
            entity.uuid = e.uuid.0;
            self.add_java_player(e, &entity, name, pos);
            return;
        }
        let Some(java_name) = kind.map(hybrid_data::entity::EntityTypeId::name) else {
            return;
        };
        if java_name == "minecraft:item" {
            // The item arrives with the entity data.
            entity.kind = Kind::PendingItem;
            w.entities.insert(e.entity_id, entity);
            return;
        }
        let block = pos.map(crate::num::floor_i32);
        match java_name {
            // Nothing on Bedrock shows them.
            "minecraft:marker"
            | "minecraft:block_display"
            | "minecraft:item_display"
            | "minecraft:cushion" => {
                entity.kind = Kind::Hidden;
                w.entities.insert(e.entity_id, entity);
                return;
            }
            "minecraft:painting" => {
                // `add_painting` needs the variant from the entity data.
                entity.kind = Kind::PendingPainting;
                entity.block = block;
                entity.direction = u8::try_from(e.data.clamp(0, 5)).unwrap_or(3);
                w.entities.insert(e.entity_id, entity);
                return;
            }
            "minecraft:item_frame" | "minecraft:glow_item_frame" => {
                entity.kind = Kind::Frame;
                entity.block = block;
                entity.direction = u8::try_from(e.data.clamp(0, 5)).unwrap_or(0);
                let glow = java_name == "minecraft:glow_item_frame";
                let direction = entity.direction;
                w.frames.insert(block, e.entity_id);
                w.entities.insert(e.entity_id, entity);
                let rid = self.version.palette.frame_block(glow, false, direction);
                self.send(id::UPDATE_BLOCK, &bp::update_block(block, rid, 0));
                return;
            }
            "minecraft:mannequin" => {
                // A player model: a nameless list entry for the skin, then the player.
                entity.kind = Kind::Player;
                w.entities.insert(e.entity_id, entity.clone());
                self.add_mannequin(e, &entity, pos);
                return;
            }
            _ => {}
        }
        // Text displays show as the name of an invisible armor stand, interactions as its
        // hit box.
        let marker_stand = matches!(
            java_name,
            "minecraft:text_display" | "minecraft:interaction"
        );
        let name = if marker_stand {
            Some("minecraft:armor_stand".to_owned())
        } else {
            entity::bedrock_identifier(java_name, &self.shared.entity_types)
        };
        let Some(name) = name else {
            return;
        };
        w.entities.insert(e.entity_id, entity.clone());
        let v = e.movement.0;
        let mut m = bp::Metadata::default().long(meta::FLAGS, base_flags(0, false));
        match java_name {
            "minecraft:falling_block" => {
                let block = bedrock_block(self.version.palette.blocks(), e.data);
                m = m.int(meta::VARIANT, i32::try_from(block).unwrap_or(0));
            }
            // The owner draws the fishing line.
            "minecraft:fishing_bobber" => {
                let owner = i64::try_from(self.actor(e.data)).unwrap_or(-1);
                m = m.long(meta::OWNER, owner);
            }
            "minecraft:tnt" => {
                m = bp::Metadata::default()
                    .long(
                        meta::FLAGS,
                        base_flags(0, false) | 1i64.wrapping_shl(meta::FLAG_IGNITED),
                    )
                    .int(meta::FUSE, 80);
            }
            "minecraft:text_display" | "minecraft:interaction" => {
                let flags = (base_flags(0, false) | 1i64.wrapping_shl(meta::FLAG_INVISIBLE))
                    & !1i64.wrapping_shl(meta::FLAG_HAS_GRAVITY);
                let size = if java_name == "minecraft:interaction" {
                    1.0
                } else {
                    0.0
                };
                m = bp::Metadata::default()
                    .long(meta::FLAGS, flags)
                    .float(meta::WIDTH, size)
                    .float(meta::HEIGHT, size);
            }
            _ => {}
        }
        let body = bp::add_actor(
            self.version,
            uid(e.entity_id),
            &name,
            f3(pos),
            f3([v.x, v.y, v.z]),
            entity.pitch,
            entity.yaw,
            entity.head_yaw,
            &m.float(meta::SCALE, 1.0),
        );
        self.send(id::ADD_ACTOR, &body);
    }

    pub(crate) fn remove_entities(&mut self, ids: &[i32]) {
        for &e in ids {
            if self
                .world
                .as_ref()
                .is_some_and(|w| w.passengers.contains_key(&e))
            {
                self.java_passengers(e, Vec::new());
            }
            self.combat_entity_removed(e);
            let removed = self.world.as_mut().and_then(|w| w.entities.remove(&e));
            if let Some(frame) = removed.as_ref().filter(|r| r.kind == Kind::Frame) {
                // The frame block goes back to air (frames hang in air).
                if let Some(w) = &mut self.world {
                    w.frames.remove(&frame.block);
                }
                let air = bedrock_block(self.version.palette.blocks(), 0);
                self.send(id::UPDATE_BLOCK, &bp::update_block(frame.block, air, 0));
            }
            let known = removed.is_some_and(|r| {
                !matches!(
                    r.kind,
                    Kind::PendingItem | Kind::PendingPainting | Kind::Frame | Kind::Hidden
                )
            });
            if known {
                self.send(id::REMOVE_ACTOR, &bp::remove_actor(uid(e)));
            }
        }
    }

    /// The item entity `e` (waiting for its item) shows once the item is known.
    fn add_pending_item(
        &mut self,
        d: &pcb::SetEntityData,
        e: &Entity,
        item: Option<hybrid_protocol::item::ItemStack>,
    ) {
        let Some(item) = item.filter(|i| !i.is_empty()) else {
            return;
        };
        if let Some(w) = &mut self.world
            && let Some(ent) = w.entities.get_mut(&d.entity_id)
        {
            ent.kind = Kind::Item;
        }
        let mut stack = Vec::new();
        self.version
            .palette
            .items()
            .write_instance(&mut stack, &item, 0, &self.enchantments);
        let body = bp::add_item_actor(uid(d.entity_id), &stack, f3(e.pos), [0.0; 3]);
        self.send(id::ADD_ITEM_ACTOR, &body);
    }

    /// The painting `e` (waiting for its variant) shows once the variant is known.
    fn add_pending_painting(&mut self, d: &pcb::SetEntityData, e: &Entity, painting: Option<i32>) {
        use hybrid_protocol::components_nbt::RegistryNames;
        let Some(variant) = painting else {
            return;
        };
        let java = hybrid_protocol::item::InstalledRegistries
            .entry_name(
                "minecraft:painting_variant",
                usize::try_from(variant).unwrap_or(0),
            )
            .unwrap_or("minecraft:kebab".into());
        let (w, h) = painting_size(&java);
        let pos = painting_center(e.block, e.direction, w, h);
        if let Some(world) = &mut self.world
            && let Some(ent) = world.entities.get_mut(&d.entity_id)
        {
            ent.kind = Kind::Painting;
        }
        let direction = match e.direction {
            3 => 0,
            4 => 1,
            2 => 2,
            _ => 3,
        };
        let title = entity::painting_title(&java);
        self.send(
            id::ADD_PAINTING,
            &bp::add_painting(uid(d.entity_id), pos, direction, &title),
        );
    }

    /// The name, size and scale of text displays, interactions and armor stands.
    fn display_data(&mut self, runtime: u64, data: &entity::Data) {
        let mut m = bp::Metadata::default();
        let mut any = false;
        if let Some(t) = &data.text {
            m = m.string(meta::NAME, t).byte(meta::ALWAYS_SHOW_NAME, 1);
            any = true;
        }
        if let (Some(w), Some(h)) = (data.width, data.height) {
            m = m.float(meta::WIDTH, w).float(meta::HEIGHT, h);
            any = true;
        }
        if let Some(f) = data.stand_flags {
            // Small stands at half size, markers without a hit box.
            let scale = if f & 1 != 0 { 0.5 } else { 1.0 };
            m = m.float(meta::SCALE, scale);
            if f & 16 != 0 {
                m = m.float(meta::WIDTH, 0.0).float(meta::HEIGHT, 0.0);
            }
            any = true;
        }
        if any {
            self.send(id::SET_ACTOR_DATA, &bp::set_actor_data(runtime, &m));
        }
    }

    /// The actor flags (both words) of `next` and its frozen overlay strength.
    fn data_flags(
        &self,
        entity_id: i32,
        next: &Entity,
        frozen: Option<i32>,
        [own, player, tnt]: [bool; 3],
    ) -> (i64, i64, Option<f32>) {
        let mut fl = actor_flags(next, player, tnt);
        let mut fl2 = 0i64;
        if next.pose == entity::POSE_SLEEPING {
            fl2 |= 1i64.wrapping_shl(meta::FLAG2_SLEEPING);
        }
        // Java crawls in the swimming pose without the swimming flag.
        if next.pose == entity::POSE_SWIMMING && next.flags & shared::SWIMMING == 0 {
            fl2 |= 1i64.wrapping_shl(meta::FLAG2_CRAWLING);
        }
        // A riptide spin attack of another player.
        if player && !own && next.using & 4 != 0 {
            fl |= 1i64.wrapping_shl(meta::FLAG_DAMAGE_NEARBY_MOBS);
        }
        if own && self.combat.weightless {
            fl &= !1i64.wrapping_shl(meta::FLAG_HAS_GRAVITY);
        }
        // The Java client caps the frozen overlay at 140 ticks.
        let frozen = frozen.map(|t| f32_of(f64::from(t.clamp(0, 140)) / 140.0));
        if !own && frozen.is_some_and(|f| f >= 1.0) {
            fl |= 1i64.wrapping_shl(meta::FLAG_SHAKING);
        }
        if next.using & 1 != 0 {
            let hand = if next.using & 2 != 0 {
                Hand::OffHand
            } else {
                Hand::MainHand
            };
            if self.holds_shield(entity_id, own, hand) {
                fl2 |= 1i64.wrapping_shl(meta::FLAG2_BLOCKING);
            } else {
                fl |= 1i64.wrapping_shl(meta::FLAG_USING_ITEM);
            }
        }
        (fl, fl2, frozen)
    }

    pub(crate) fn java_entity_data(&mut self, d: &pcb::SetEntityData) {
        let own = self
            .world
            .as_ref()
            .is_some_and(|w| w.java_id == d.entity_id);
        let Some(e) = self
            .world
            .as_ref()
            .and_then(|w| {
                w.entities
                    .get(&d.entity_id)
                    .or_else(|| own.then_some(&w.me))
            })
            .cloned()
        else {
            return;
        };
        let java_name = if e.kind == Kind::Player {
            "minecraft:player"
        } else {
            java_type_name(e.java_type)
        };
        let tnt = java_name == "minecraft:tnt";
        let mut data = entity::read_data(&d.items.0, java_name);
        let runtime = self.actor(d.entity_id);
        if e.kind == Kind::PendingItem {
            self.add_pending_item(d, &e, data.item);
            return;
        }
        if e.kind == Kind::Hidden {
            return;
        }
        if e.kind == Kind::PendingPainting {
            self.add_pending_painting(d, &e, data.painting);
            return;
        }
        if e.kind == Kind::Frame {
            if let Some(item) = &data.frame_item {
                let glow = java_name == "minecraft:glow_item_frame";
                let map = item.item == hybrid_data::item::ids::FILLED_MAP.0;
                let rid = self.version.palette.frame_block(glow, map, e.direction);
                self.send(id::UPDATE_BLOCK, &bp::update_block(e.block, rid, 0));
            }
            return;
        }
        if matches!(
            java_name,
            "minecraft:text_display" | "minecraft:interaction" | "minecraft:armor_stand"
        ) {
            self.display_data(runtime, &data);
        }
        let mut next = e.clone();
        if let Some(f) = data.flags {
            next.flags = f;
        }
        if let Some(n) = data.custom_name.take() {
            next.name = n;
        }
        if let Some(b) = data.baby {
            next.baby = b;
        }
        if let Some(w) = data.wool {
            next.wool = w;
        }
        if let Some(p) = data.pose {
            next.pose = p;
        }
        if let Some(b) = data.sleeping_pos {
            next.bed = b;
        }
        if let Some(target) = data.attached {
            self.rocket_attached(d.entity_id, target);
        }
        if let Some(h) = data.health {
            self.mount_health(d.entity_id, h);
        }
        let player = e.kind == Kind::Player;
        if player {
            for (side, left) in [(0, true), (1, false)] {
                if let Some(Some(v)) = data.shoulders.get(side) {
                    self.shoulder_parrot(d.entity_id, left, *v);
                }
            }
        }
        if player && let Some(u) = data.living_flags {
            next.using = u;
        }
        let bed_changed = next.bed != e.bed;
        let changed = next.flags != e.flags
            || next.name != e.name
            || next.baby != e.baby
            || next.wool != e.wool
            || next.pose != e.pose
            || next.using != e.using
            || bed_changed;
        if let Some(w) = &mut self.world {
            if let Some(ent) = w.entities.get_mut(&d.entity_id) {
                *ent = next.clone();
            } else if own {
                w.me = next.clone();
            }
        }
        if !changed
            && data.fuse.is_none()
            && data.effect_color.is_none()
            && data.villager.is_none()
            && data.frozen.is_none()
        {
            return;
        }
        let (fl, fl2, frozen) =
            self.data_flags(d.entity_id, &next, data.frozen, [own, player, tnt]);
        let mut m = bp::Metadata::default()
            .long(meta::FLAGS, fl)
            .long(meta::FLAGS_TWO, fl2);
        if bed_changed {
            // The bed position is what makes Bedrock show a sleeping entity (and the own
            // player's sleep screen with its "Leave bed" button).
            m = m.block_pos(meta::BED_POSITION, next.bed.unwrap_or_default());
            if player {
                let sleep = if next.bed.is_some() {
                    meta::PLAYER_FLAG_SLEEP
                } else {
                    0
                };
                m = m.byte(meta::PLAYER_FLAGS, sleep);
            }
        }
        if let Some(f) = frozen {
            m = m.float(meta::FREEZING_EFFECT_STRENGTH, f);
        }
        if own && let Some(a) = data.absorption {
            self.own_attribute("minecraft:absorption", a.clamp(0.0, 1024.0), 0.0);
        }
        if own {
            // The own player: only the flags Bedrock shows to itself, and its new box.
            self.send(id::SET_ACTOR_DATA, &bp::set_actor_data(runtime, &m));
            if next.pose != e.pose {
                self.send_own_box();
            }
            return;
        }
        let m = other_data(m, &data, &next, java_name, player);
        self.send(id::SET_ACTOR_DATA, &bp::set_actor_data(runtime, &m));
    }

    /// One attribute of the own player (maximum 1024).
    pub(crate) fn own_attribute(&mut self, name: &'static str, value: f32, default: f32) {
        let own = self.own_runtime();
        let attribute = bp::Attribute {
            name,
            min: 0.0,
            max: 1024f32.max(value),
            value,
            default,
        };
        self.send(
            id::UPDATE_ATTRIBUTES,
            &bp::update_attributes(own, &[attribute]),
        );
    }

    /// Whether a player (`own`: the own one) holds a shield in `hand`.
    fn holds_shield(&self, java: i32, own: bool, hand: Hand) -> bool {
        if own {
            return self.own_shield(hand);
        }
        let i = usize::from(hand == Hand::OffHand);
        self.equipment
            .get(&java)
            .and_then(|e| e.get(i))
            .is_some_and(|s| s.item == hybrid_data::item::ids::SHIELD.0)
    }

    /// The Bedrock flags of a known entity.
    pub(crate) fn actor_flags_of(&self, java: i32) -> Option<i64> {
        let e = self.world.as_ref()?.entities.get(&java)?;
        let tnt = java_type_name(e.java_type) == "minecraft:tnt";
        Some(actor_flags(e, e.kind == Kind::Player, tnt))
    }
}

/// The rest of the entity data of another entity (variants, color, name, effects, fuse).
fn other_data(
    mut m: bp::Metadata,
    data: &entity::Data,
    next: &Entity,
    java_name: &str,
    player: bool,
) -> bp::Metadata {
    let villager = data.villager.map(entity::villager_variants);
    if let Some((profession, _)) = villager {
        m = m.int(meta::VARIANT, profession);
    }
    if java_name == "minecraft:sheep" {
        m = m.byte(meta::COLOR, next.wool & 0x0f);
    }
    if !player && let Some(n) = &next.name {
        m = m.string(meta::NAME, n);
    }
    if !player && let Some(v) = data.name_visible {
        m = m.byte(meta::ALWAYS_SHOW_NAME, u8::from(v));
    }
    if let Some(c) = data.effect_color {
        m = m.int(meta::EFFECT_COLOR, c);
    }
    if let Some((_, region)) = villager {
        m = m.int(meta::MARK_VARIANT, region);
    }
    if let Some(fuse) = data.fuse {
        m = m.int(meta::FUSE, fuse);
    }
    m
}
