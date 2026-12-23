//! Spawning, removing and the entity data of Java entities.

use super::super::{EYE, Entity, Kind, Session, World, f3, uid};
use super::{
    actor_flags, base_flags, bedrock_block, java_type_name, painting_center, painting_size,
};
use crate::entity::{self, shared};
use crate::num::{angle_deg, f32_of};
use crate::packets::{self as bp, id, meta};
use hybrid_protocol::packets::play::clientbound::{self as pcb};
use hybrid_protocol::packets::play::serverbound::Hand;

/// The Bedrock owner of a pet whose owner is not the own player: above every runtime id.
const ABSENT_OWNER: i64 = 1 << 40;

/// Whether the new entity data changes the look of a mob, and the actor event of a gesture that
/// starts. Counters of the Java data change every tick without a change of the look.
fn look_change(old: &Entity, new: &Entity, java_name: &str) -> (bool, Option<u8>) {
    if new.look == old.look && new.baby == old.baby {
        return (false, None);
    }
    let [before, after] = [old, new].map(|e| super::look_of(e, java_name));
    let event = |l: Option<crate::looks::Look>| l.and_then(|l| l.event);
    let starts = event(after).filter(|_| event(after) != event(before));
    (before != after, starts)
}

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
        // `ClientMannequin.DEFAULT_SKIN`: the default skin of the nil UUID.
        let skin = self.skin_of(e.uuid.0, Some(crate::skin::Texture::default_of(0)));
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
            data: e.data,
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
        let Some(java_name) = kind.map(|k| entity::shown_type(k.name(), self.version)) else {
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
                entity.uuid = e.uuid.0;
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
        if crate::looks::of(java_name).is_some() {
            self.spawning = Some((Box::new(e.clone()), false));
            return;
        }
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
        self.add_actor(e, &entity, &name, &m.float(meta::SCALE, 1.0));
    }

    /// Adds the mob that waits for the entity data following its `add_entity`: with the look
    /// `data` gives it if that is its data, else as Java shows a mob without data.
    pub(crate) fn finish_spawn(&mut self, data: Option<&pcb::SetEntityData>) {
        let Some((e, _)) = self.spawning.take() else {
            return;
        };
        let thunder = i32::from(self.world.as_ref().is_some_and(World::thunders));
        let Some(w) = self
            .world
            .as_mut()
            .and_then(|w| w.entities.get_mut(&e.entity_id))
        else {
            return;
        };
        let java_name = entity::shown_type(java_type_name(w.java_type), self.version);
        if let Some(mob) = crate::looks::of(java_name) {
            mob.read(&mut w.look, crate::looks::THUNDER, thunder);
        }
        if let Some(d) = data.filter(|d| d.entity_id == e.entity_id) {
            let data = entity::read_data(&d.items.0, java_name);
            w.flags = data.flags.unwrap_or(w.flags);
            merge_mob(w, &data);
        }
        let entity = w.clone();
        let Some(name) = entity::bedrock_identifier(java_name, &self.shared.entity_types) else {
            return;
        };
        let (fl, fl2, _) = self.data_flags(e.entity_id, &entity, None, [false; 3]);
        let mut m = bp::Metadata::default().long(meta::FLAGS, fl);
        if fl2 != 0 {
            m = m.long(meta::FLAGS_TWO, fl2);
        }
        m = self.look_data(m, e.entity_id, &entity);
        m = self.pet_data(m, &entity, java_name);
        if let Some(mob) = self.property_mob(java_name) {
            m = m.properties(mob, &entity.properties);
        }
        self.add_actor(&e, &entity, &name, &m);
    }

    /// Adds the mob that still waits for entity data after a whole tick: none follows.
    pub(crate) fn expire_spawn(&mut self) {
        match &mut self.spawning {
            Some((_, true)) => self.finish_spawn(None),
            Some((_, waited)) => *waited = true,
            None => {}
        }
    }

    /// The size and look of a mob besides its flags.
    fn look_data(&self, m: bp::Metadata, java: i32, e: &Entity) -> bp::Metadata {
        let name = entity::shown_type(java_type_name(e.java_type), self.version);
        match super::look_of(e, name) {
            Some(l) => l.write(
                m,
                self.scale_attribute(java),
                |state| bedrock_block(self.version.palette.blocks(), state),
                |target| self.actor(target.unwrap_or(java)),
            ),
            None => m,
        }
    }

    /// Records what the look of a mob follows from besides its entity data (the indices from
    /// [`crate::looks::MAIN_HAND`] on) and shows the change.
    pub(super) fn change_look(&mut self, java: i32, values: &[(u8, i32)]) {
        let version = self.version;
        let Some(e) = self.world.as_mut().and_then(|w| w.entities.get_mut(&java)) else {
            return;
        };
        let Some(mob) = crate::looks::of(entity::shown_type(java_type_name(e.java_type), version))
        else {
            return;
        };
        let before = mob.look(&e.look, e.baby);
        for &(index, v) in values {
            mob.read(&mut e.look, index, v);
        }
        if mob.look(&e.look, e.baby) == before {
            return;
        }
        let e = e.clone();
        let (fl, fl2, _) = self.data_flags(java, &e, None, [false; 3]);
        let m = bp::Metadata::default()
            .long(meta::FLAGS, fl)
            .long(meta::FLAGS_TWO, fl2);
        let m = self.look_data(m, java, &e);
        let runtime = self.actor(java);
        self.send(id::SET_ACTOR_DATA, &bp::set_actor_data(runtime, &m));
    }

    /// The mobs whose look follows from the value at `index`.
    pub(super) fn mobs_reading(&self, index: u8) -> Vec<i32> {
        let entities = self.world.iter().flat_map(|w| &w.entities);
        entities
            .filter(|(_, e)| {
                crate::looks::of(java_type_name(e.java_type)).is_some_and(|m| m.reads(index))
            })
            .map(|(java, _)| *java)
            .collect()
    }

    /// The scale of an entity: what Bedrock scales the mob with, times the `scale` attribute.
    pub(in crate::session) fn actor_scale(&self, java: i32) -> f32 {
        let own = self
            .world
            .as_ref()
            .and_then(|w| w.entities.get(&java))
            .and_then(|e| {
                let name = entity::shown_type(java_type_name(e.java_type), self.version);
                super::look_of(e, name)
            })
            .map_or(1.0, |l| l.scale);
        own * self.scale_attribute(java)
    }

    fn add_actor(&mut self, e: &pcb::AddEntity, entity: &Entity, name: &str, m: &bp::Metadata) {
        let v = e.movement.0;
        let body = bp::add_actor(
            self.version,
            uid(e.entity_id),
            name,
            f3(entity.pos),
            f3([v.x, v.y, v.z]),
            entity.pitch,
            entity.yaw,
            entity.head_yaw,
            m,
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
            self.equipment.remove(&e);
            let removed = self.world.as_mut().and_then(|w| w.entities.remove(&e));
            if let Some(frame) = removed.as_ref().filter(|r| r.kind == Kind::Frame) {
                // The frame block goes back to air (frames hang in air).
                if let Some(w) = &mut self.world {
                    w.frames.remove(&frame.block);
                }
                let air = bedrock_block(self.version.palette.blocks(), 0);
                self.send(id::UPDATE_BLOCK, &bp::update_block(frame.block, air, 0));
            }
            if let Some(player) = removed.as_ref().filter(|r| r.kind == Kind::Player) {
                self.forget_skin(player.uuid);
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
    pub(super) fn data_flags(
        &self,
        entity_id: i32,
        next: &Entity,
        frozen: Option<i32>,
        [own, player, tnt]: [bool; 3],
    ) -> (i64, i64, Option<f32>) {
        let mut fl = actor_flags(next, player, tnt);
        let mut fl2 = next.event_flags;
        if !player && let Some(l) = super::look_of(next, java_type_name(next.java_type)) {
            fl2 |= l.flags_two;
        }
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

    /// An item frame is a block on Bedrock: a map in it changes the block's look.
    fn frame_item(&mut self, e: &Entity, data: &entity::Data, java_name: &str) {
        if let Some(item) = &data.frame_item {
            let glow = java_name == "minecraft:glow_item_frame";
            let map = item.item == hybrid_data::item::ids::FILLED_MAP.0;
            let rid = self.version.palette.frame_block(glow, map, e.direction);
            self.send(id::UPDATE_BLOCK, &bp::update_block(e.block, rid, 0));
        }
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
            entity::shown_type(java_type_name(e.java_type), self.version)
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
            self.frame_item(&e, &data, java_name);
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
        if let Some(p) = data.pose {
            next.pose = p;
        }
        merge_mob(&mut next, &data);
        if let Some(b) = data.sleeping_pos {
            next.bed = b;
        }
        if let Some(h) = data.hooked {
            next.hooked = h;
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
            if own {
                self.own_use(u);
            }
        }
        let bed_changed = next.bed != e.bed;
        let (look_changed, gesture) = look_change(&e, &next, java_name);
        let changed = next.flags != e.flags
            || next.name != e.name
            || look_changed
            || next.pose != e.pose
            || next.using != e.using
            || next.tame != e.tame
            || next.owner != e.owner
            || next.collar != e.collar
            || bed_changed;
        if let Some(w) = &mut self.world {
            if let Some(ent) = w.entities.get_mut(&d.entity_id) {
                *ent = next.clone();
            } else if own {
                w.me = next.clone();
                let sprint = entity::shared::SPRINTING;
                w.sprint_stopped |= e.flags & sprint != 0 && next.flags & sprint == 0;
            }
        }
        self.update_properties(d.entity_id);
        if let Some(ticks) = data.fuse.filter(|_| !tnt) {
            self.burn_fuse(d.entity_id, ticks);
        }
        if !changed && data.fuse.is_none() && data.effect_color.is_none() && data.frozen.is_none() {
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
        if look_changed {
            m = self.look_data(m, d.entity_id, &next);
        }
        let m = self.pet_data(m, &next, java_name);
        let m = other_data(m, &data, &next, player);
        self.send(id::SET_ACTOR_DATA, &bp::set_actor_data(runtime, &m));
        if let Some(event) = gesture {
            self.send(id::ACTOR_EVENT, &bp::actor_event(runtime, event, 0));
        }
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

    /// The owner and collar of a wolf, cat or parrot. Bedrock draws the collar of a tame pet
    /// only with an owner: the own player, else an id of no actor.
    fn pet_data(&self, mut m: bp::Metadata, next: &Entity, java_name: &str) -> bp::Metadata {
        let Some(p) = entity::Pet::of(java_name) else {
            return m;
        };
        let tame = next.tame & entity::pet::TAME != 0;
        let owner = match next.owner {
            _ if !tame => 0,
            Some(u) if u == self.uuid => i64::try_from(self.own_runtime()).unwrap_or(0),
            _ => ABSENT_OWNER,
        };
        m = m.long(meta::OWNER, owner);
        if tame && p.has_collar() {
            m = m.byte(
                meta::COLOR,
                next.collar.unwrap_or(entity::pet::DEFAULT_COLLAR),
            );
        }
        m
    }

    /// The Bedrock flags of a known entity.
    pub(crate) fn actor_flags_of(&self, java: i32) -> Option<i64> {
        let e = self.world.as_ref()?.entities.get(&java)?;
        let tnt = java_type_name(e.java_type) == "minecraft:tnt";
        Some(actor_flags(e, e.kind == Kind::Player, tnt))
    }
}

/// Takes the data of single kinds of mobs from `data`: babies, pets and what looks and entity
/// properties come from.
fn merge_mob(next: &mut Entity, data: &entity::Data) {
    if let Some(b) = data.baby {
        next.baby = b;
    }
    for (have, new) in next.look.iter_mut().zip(data.look) {
        *have = new.or(*have);
    }
    for (have, new) in next.mob_data.iter_mut().zip(data.mob) {
        *have = new.or(*have);
    }
    if let Some(t) = data.tame {
        next.tame = t;
    }
    if let Some(o) = data.owner {
        next.owner = o;
    }
    if data.collar.is_some() {
        next.collar = data.collar;
    }
}

/// The rest of the entity data of another entity (name, effects, fuse).
fn other_data(
    mut m: bp::Metadata,
    data: &entity::Data,
    next: &Entity,
    player: bool,
) -> bp::Metadata {
    if !player && let Some(n) = &next.name {
        m = m.string(meta::NAME, n);
    }
    if !player && let Some(v) = data.name_visible {
        m = m.byte(meta::ALWAYS_SHOW_NAME, u8::from(v));
    }
    if let Some(c) = data.effect_color {
        m = m.int(meta::EFFECT_COLOR, c);
    }
    if let Some(fuse) = data.fuse {
        m = m.int(meta::FUSE, fuse);
    }
    m
}
