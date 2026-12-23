//! Gameplay translation: block breaking and placing, entities with their data and equipment,
//! health, hunger, experience, effects, death and respawn, dimension and server changes, time,
//! weather, sounds, titles and boss bars.

use hybrid_protocol::codec::{Decode, Reader as JReader};
use hybrid_protocol::item::ItemStack;
use hybrid_protocol::packets::play::clientbound::{self as pcb, GameMode};
use hybrid_protocol::packets::play::serverbound::{self as psb, DigAction, Hand};
use hybrid_protocol::types::BlockPos;
use rustc_hash::FxHashMap;

use super::{EYE, Entity, Session, f3, rid, uid};
use crate::data::{Blocks, WATERLOGGED};
use crate::entity::{pet, shared};
use crate::num::f32_of;

mod entities;
mod entity_events;
pub(super) mod fuse;
mod mob_properties;
mod other;
mod state;

use crate::packets::{self as bp, Transaction, action, id, level_event, meta};

fn java_pos(p: [i32; 3]) -> BlockPos {
    BlockPos {
        x: p[0],
        y: p[1],
        z: p[2],
    }
}

fn block_center(p: BlockPos) -> [f32; 3] {
    [p.x, p.y, p.z].map(|v| f32_of(f64::from(v) + 0.5))
}

/// Bedrock runtime id of a Java block state (without the water layer).
fn bedrock_block(blocks: &Blocks, state: i32) -> u32 {
    let e = blocks.entry(u32::try_from(state).unwrap_or(0));
    u32::from(e & !WATERLOGGED)
}

/// Blocks from the player at which a waypoint known only by its direction is placed.
const WAYPOINT_FAR: f64 = 1000.0;

impl Session {
    /// Bedrock runtime id of a Java entity id (the own player keeps the id of its first join).
    pub(super) fn actor(&self, java: i32) -> u64 {
        match &self.world {
            Some(w) if java == w.java_id => rid(w.entity_id),
            _ => rid(java),
        }
    }

    fn own_runtime(&self) -> u64 {
        self.world.as_ref().map_or(0, |w| rid(w.entity_id))
    }

    pub(super) fn next_sequence(&mut self) -> i32 {
        let Some(w) = &mut self.world else {
            return 0;
        };
        w.sequence = w.sequence.wrapping_add(1).max(1);
        w.sequence
    }

    /// Sends a Java dig and returns its sequence.
    pub(super) fn dig(&mut self, action: DigAction, pos: [i32; 3], face: i32) -> i32 {
        let sequence = self.next_sequence();
        self.java_send(&psb::PlayerActionPacket {
            action,
            pos: java_pos(pos),
            direction: u8::try_from(face.clamp(0, 5)).unwrap_or(0),
            sequence,
        });
        sequence
    }

    /// A dig after which the client shows the block at `pos` broken.
    fn dig_breaking(&mut self, action: DigAction, pos: [i32; 3], face: i32) {
        let sequence = self.dig(action, pos, face);
        self.predictions.predicted(pos, sequence);
    }

    // ---- Bedrock -> Java ----------------------------------------------------------------

    /// Server authoritative block breaking (`player_auth_input` block actions).
    pub(super) fn block_actions(&mut self, actions: &[bp::BlockAction]) {
        let creative = self
            .world
            .as_ref()
            .is_some_and(|w| w.game_mode == GameMode::Creative);
        for a in actions {
            let breaking = self.world.as_ref().and_then(|w| w.breaking);
            let frame = self
                .world
                .as_ref()
                .and_then(|w| w.frames.get(&a.pos).copied());
            match a.action {
                // Hitting a frame block hits the Java item frame.
                action::START_BREAK if frame.is_some() => self.attack(frame.unwrap_or(0)),
                // Hitting a lectern with a book takes the book on Bedrock: the Java lectern
                // menu's take button (`LecternMenu` button 3) once the menu opens.
                action::START_BREAK
                    if self.world.as_ref().is_some_and(|w| {
                        w.lecterns.contains(&a.pos) && w.game_mode != GameMode::Adventure
                    }) =>
                {
                    self.taking_book = true;
                    let sequence = self.next_sequence();
                    self.java_send(&psb::UseItemOn {
                        hand: Hand::MainHand,
                        pos: java_pos(a.pos),
                        face: 0,
                        cursor_x: 0.0,
                        cursor_y: 0.0,
                        cursor_z: 0.0,
                        inside: false,
                        world_border_hit: false,
                        sequence,
                    });
                }
                action::START_BREAK => {
                    if let Some(w) = &mut self.world {
                        w.breaking = Some(a.pos);
                    }
                    if creative {
                        self.dig_breaking(DigAction::StartDestroyBlock, a.pos, a.face);
                    } else {
                        self.dig(DigAction::StartDestroyBlock, a.pos, a.face);
                        self.dig_started(a.pos);
                    }
                }
                action::CONTINUE_DESTROY_BLOCK | action::CRACK_BREAK => {
                    if breaking != Some(a.pos) && !creative {
                        if let Some(old) = breaking {
                            self.dig(DigAction::AbortDestroyBlock, old, a.face);
                        }
                        if let Some(w) = &mut self.world {
                            w.breaking = Some(a.pos);
                        }
                        self.dig(DigAction::StartDestroyBlock, a.pos, a.face);
                        self.dig_started(a.pos);
                    }
                }
                action::ABORT_BREAK => {
                    if let Some(w) = &mut self.world {
                        w.breaking = None;
                    }
                    self.dig_stopped();
                    if !creative {
                        self.dig(DigAction::AbortDestroyBlock, a.pos, a.face);
                    }
                }
                action::PREDICT_DESTROY_BLOCK => {
                    if let Some(w) = &mut self.world {
                        w.breaking = None;
                    }
                    if creative {
                        // Creative breaks on the start already; only a new block needs one.
                        if breaking != Some(a.pos) {
                            self.dig_breaking(DigAction::StartDestroyBlock, a.pos, a.face);
                        }
                    } else {
                        self.dig_breaking(DigAction::StopDestroyBlock, a.pos, a.face);
                        if let Some(ticks) = self.dig_finished(a.pos) {
                            let deadline = self.mining.clock.wrapping_add(ticks);
                            self.predictions.late(a.pos, deadline);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// An item use: placing, using an item, breaking (legacy) or hitting an entity.
    pub(super) fn transaction(&mut self, t: Transaction) {
        match t {
            Transaction::UseItem {
                action,
                pos,
                face,
                hotbar,
                click,
                block,
                repeat,
                held,
            } => {
                if action == 2 {
                    self.predictions.reported(pos, block);
                }
                if let Ok(h) = u8::try_from(hotbar) {
                    self.select_hotbar(h);
                }
                let frame = self
                    .world
                    .as_ref()
                    .and_then(|w| w.frames.get(&pos).copied());
                match action {
                    // A frame block is the Java item frame entity.
                    0 if frame.is_some() => {
                        let sneaking = self.world.as_ref().is_some_and(|w| w.sneaking);
                        self.java_send(&psb::Interact {
                            entity_id: frame.unwrap_or(0),
                            hand: Hand::MainHand,
                            location: hybrid_protocol::types::LpVec3::default(),
                            using_secondary_action: sneaking,
                        });
                    }
                    2 if frame.is_some() => self.attack(frame.unwrap_or(0)),
                    0 if (0..6).contains(&face) => {
                        self.interacted = true;
                        self.note_use(super::container::Used::Block(pos));
                        let sequence = self.next_sequence();
                        let click = click.map(|c| c.clamp(0.0, 1.0));
                        self.java_send(&psb::UseItemOn {
                            hand: Hand::MainHand,
                            pos: java_pos(pos),
                            face,
                            cursor_x: click[0],
                            cursor_y: click[1],
                            cursor_z: click[2],
                            inside: false,
                            world_border_hit: false,
                            sequence,
                        });
                        self.offhand_after_block_use(sequence, pos, face, click);
                    }
                    0 | 1 => {
                        self.interacted = true;
                        self.use_in_air(repeat, &held);
                    }
                    2 => {
                        let creative = self
                            .world
                            .as_ref()
                            .is_some_and(|w| w.game_mode == GameMode::Creative);
                        if creative {
                            self.dig_breaking(DigAction::StartDestroyBlock, pos, face);
                        }
                    }
                    _ => {}
                }
            }
            Transaction::UseItemOnEntity {
                target,
                action,
                hotbar,
            } => {
                if let Ok(h) = u8::try_from(hotbar) {
                    self.select_hotbar(h);
                }
                let Some(java) = self.java_entity(target) else {
                    return;
                };
                if action == 0 {
                    self.interacted = true;
                    self.note_use(super::container::Used::Entity(java));
                    // Use on the entity: mount, trade, feed, leash, ...
                    let sneaking = self.world.as_ref().is_some_and(|w| w.sneaking);
                    self.java_send(&psb::Interact {
                        entity_id: java,
                        hand: Hand::MainHand,
                        location: hybrid_protocol::types::LpVec3::default(),
                        using_secondary_action: sneaking,
                    });
                } else if action == 1 {
                    self.attack(java);
                }
            }
            // Action 1 (consume) only says the client finished eating or drinking: the Java
            // server finishes on its own, and a release would cancel it.
            Transaction::Release { action: 0 } => self.release_use(),
            Transaction::Release { .. } => {}
            Transaction::Other => {}
        }
    }

    /// `attack` (Java 26.3): the target's entity id.
    fn attack(&mut self, java: i32) {
        if self.try_stab() {
            return;
        }
        self.reset_attack_strength();
        let mut body = Vec::with_capacity(8);
        hybrid_protocol::codec::write_varint(
            &mut body,
            hybrid_protocol::ids::play::serverbound::ATTACK,
        );
        hybrid_protocol::codec::write_varint(&mut body, java);
        self.java_send_raw(body);
    }

    /// The Java entity id of a Bedrock runtime id.
    fn java_entity(&self, runtime: u64) -> Option<i32> {
        let w = self.world.as_ref()?;
        let java = i32::from_ne_bytes(u32::try_from(runtime.checked_sub(1)?).ok()?.to_ne_bytes());
        w.entities.contains_key(&java).then_some(java)
    }

    /// `interact`: opening the inventory needs the server's answer.
    pub(super) fn interact(&mut self, body: &[u8]) -> crate::io::Result<()> {
        let (kind, _target) = bp::read_interact(body)?;
        if kind == 3 {
            self.leave_vehicle();
        }
        if kind == 6 {
            let Some(w) = &self.world else {
                return Ok(());
            };
            // Riding a mount with an inventory: the Java client asks the server to open it.
            let mount = w.vehicle.and_then(|v| w.entities.get(&v)).is_some_and(|e| {
                super::container::has_inventory_screen(java_type_name(e.java_type))
            });
            if mount {
                let entity_id = w.java_id;
                self.java_send(&psb::PlayerCommand {
                    entity_id,
                    action: psb::PlayerAction::OpenInventory,
                    data: 0,
                });
                return Ok(());
            }
            let pos = [w.pos[0], w.pos[1], w.pos[2]].map(crate::num::floor_i32);
            let own = uid(w.entity_id);
            self.send(id::CONTAINER_OPEN, &bp::container_open(0, -1, pos, own));
            self.inventory_open = true;
        }
        Ok(())
    }

    /// `container_close` from the client.
    pub(super) fn container_close(&mut self, body: &[u8]) -> crate::io::Result<()> {
        let window = bp::read_container_close(body)?;
        if window != 0 && self.client_closed(window) {
            return Ok(());
        }
        if window == 0 {
            self.inventory_open = false;
            self.java_send(&psb::ContainerClose { container_id: 0 });
        }
        self.send(id::CONTAINER_CLOSE, &bp::container_close(window, -1, false));
        Ok(())
    }

    /// `player_action`: respawn and the legacy actions.
    pub(super) fn player_action(&mut self, body: &[u8]) -> crate::io::Result<()> {
        let (act, _pos, _face) = bp::read_player_action(body)?;
        if act == action::RESPAWN {
            self.request_respawn();
        }
        if act == action::DIMENSION_CHANGE_DONE {
            // The client sometimes stays in the loading screen without a second spawn status.
            self.send(id::PLAY_STATUS, &bp::play_status(bp::status::PLAYER_SPAWN));
        }
        if act == action::STOP_SLEEPING
            && let Some(w) = &self.world
        {
            // The "Leave bed" button.
            let entity_id = w.java_id;
            self.java_send(&psb::PlayerCommand {
                entity_id,
                action: psb::PlayerAction::StopSleeping,
                data: 0,
            });
        }
        Ok(())
    }

    /// The arm swing of the tick: a Java `punch` for attack and mining swings (and swings at
    /// nothing); the Java server shows the swings of uses and drops itself.
    pub(super) fn flush_swing(&mut self, missed: bool) {
        let swing = std::mem::take(&mut self.swing_pending) || missed;
        if swing && !std::mem::take(&mut self.interacted) {
            // A spear stabs at whatever is in front of it.
            if missed {
                self.try_stab();
            }
            self.java_send(&psb::Punch);
            // The Java client's attack strength starts again on swings at nothing, not on
            // mining swings (attacks reset it themselves).
            if missed {
                self.reset_attack_strength();
            }
        }
        self.interacted = false;
    }

    /// Whether the own player holds a shield in `hand`.
    fn own_shield(&self, hand: Hand) -> bool {
        let slot = match hand {
            Hand::MainHand => 36 + usize::from(self.inv.selected),
            Hand::OffHand => 45,
        };
        self.inv
            .slots
            .get(slot)
            .is_some_and(|s| s.stack.item == hybrid_data::item::ids::SHIELD.0)
    }

    /// Bedrock raises a shield while sneaking: the Java use of the shield, released when the
    /// player stops sneaking.
    pub(super) fn shield_on_sneak(&mut self, sneaking: bool) {
        let Some(w) = &self.world else {
            return;
        };
        if sneaking {
            if w.blocking.is_some() || w.game_mode == GameMode::Spectator {
                return;
            }
            let Some(hand) = [Hand::MainHand, Hand::OffHand]
                .into_iter()
                .find(|&h| self.own_shield(h))
            else {
                return;
            };
            let (yaw, pitch) = (w.yaw, w.pitch);
            if let Some(w) = &mut self.world {
                w.blocking = Some(hand);
            }
            let sequence = self.next_sequence();
            self.java_send(&psb::UseItem {
                hand,
                sequence,
                y_rot: yaw,
                x_rot: pitch,
            });
        } else if let Some(w) = &mut self.world
            && w.blocking.take().is_some()
        {
            self.dig(DigAction::ReleaseUseItem, [0; 3], 0);
        }
    }

    /// `respawn` from the client (state 2: ready, after the death screen).
    pub(super) fn bedrock_respawn(&mut self, body: &[u8]) -> crate::io::Result<()> {
        if bp::read_respawn_state(body)? == 2 {
            self.request_respawn();
        }
        Ok(())
    }

    fn request_respawn(&mut self) {
        let Some(w) = &self.world else {
            return;
        };
        if !w.dead {
            return;
        }
        let eye = [w.pos[0], w.pos[1] + EYE, w.pos[2]];
        let own = rid(w.entity_id);
        self.send(id::RESPAWN, &bp::respawn(f3(eye), 1, own));
        self.java_send(&psb::ClientCommand {
            action: psb::ClientCommandAction::PerformRespawn,
        });
    }

    /// `block_pick_request`.
    pub(super) fn pick_block(&mut self, body: &[u8]) -> crate::io::Result<()> {
        let pos = bp::read_block_pick(body)?;
        self.java_send(&psb::PickItemFromBlock {
            pos: java_pos(pos),
            include_data: false,
        });
        Ok(())
    }

    // ---- Java -> Bedrock: blocks --------------------------------------------------------

    pub(super) fn java_section_update(&mut self, s: &pcb::SectionBlocksUpdate) {
        let section = s.section;
        let sx = i32::try_from(section.wrapping_shr(42)).unwrap_or(0);
        let sy = i32::try_from(section.wrapping_shl(44).wrapping_shr(44)).unwrap_or(0);
        let sz = i32::try_from(section.wrapping_shl(22).wrapping_shr(42)).unwrap_or(0);
        for &v in &s.changes {
            let state = u32::try_from(v.wrapping_shr(12)).unwrap_or(0);
            let local = i32::try_from(v & 0xfff).unwrap_or(0);
            let pos = [
                sx.wrapping_mul(16).wrapping_add(local.wrapping_shr(8) & 15),
                sy.wrapping_mul(16).wrapping_add(local & 15),
                sz.wrapping_mul(16).wrapping_add(local.wrapping_shr(4) & 15),
            ];
            self.block_update(pos, state);
        }
    }

    pub(super) fn java_level_event(&mut self, e: &pcb::LevelEvent) {
        // 2001: a block was destroyed (particles and sound of the state in `data`).
        if e.event == 2001 {
            let block = bedrock_block(self.version.palette.blocks(), e.data);
            let pos = block_center(e.pos);
            self.send(
                id::LEVEL_EVENT,
                &bp::level_event(
                    level_event::PARTICLES_DESTROY_BLOCK,
                    pos,
                    i32::try_from(block).unwrap_or(0),
                ),
            );
            self.send(
                id::LEVEL_SOUND_EVENT,
                &bp::level_sound_event("break", pos, i32::try_from(block).unwrap_or(0)),
            );
        }
        // 1010/1011: a jukebox starts or stops its song (Bedrock's `record.<song>` sounds).
        if e.event == 1010 {
            use hybrid_protocol::components_nbt::RegistryNames;
            let Some(song) = usize::try_from(e.data).ok().and_then(|i| {
                hybrid_protocol::item::InstalledRegistries.entry_name("minecraft:jukebox_song", i)
            }) else {
                return;
            };
            let name = format!(
                "record.{}",
                song.strip_prefix("minecraft:").unwrap_or(&song)
            );
            let pos = block_center(e.pos);
            self.send(
                id::PLAY_SOUND,
                &bp::play_sound(&name, pos, 4.0, 1.0, self.version),
            );
            if self.records.len() < 64 {
                let jukebox = [e.pos.x, e.pos.y, e.pos.z];
                self.records.insert(jukebox, name);
                self.parrots_dance(jukebox);
            }
        } else if e.event == 1011
            && let Some(name) = self.records.remove(&[e.pos.x, e.pos.y, e.pos.z])
        {
            self.send(id::STOP_SOUND, &bp::stop_sound(&name, false));
        }
    }

    /// `sound` with a direct sound event (`/playsound`), which the packet set does not decode.
    pub(super) fn java_sound_direct(&mut self, body: &[u8]) -> bool {
        use hybrid_protocol::ids::play::clientbound as ids;
        let mut r = JReader::new(body);
        if r.varint().ok() != Some(ids::SOUND) {
            return false;
        }
        let Ok(s) = pcb::SoundDirect::decode(&mut r) else {
            return false;
        };
        if let Some(name) = crate::data::sound_name(s.sound.as_str(), self.version) {
            let pos = [s.x, s.y, s.z].map(|v| f32_of(f64::from(v) / 8.0));
            self.send(
                id::PLAY_SOUND,
                &bp::play_sound(name, pos, s.volume, s.pitch, self.version),
            );
        }
        true
    }

    pub(super) fn java_sound(&mut self, s: &pcb::Sound) {
        let Some(name) = u16::try_from(s.sound.0)
            .ok()
            .and_then(|i| {
                hybrid_data::registry::Registry::by_name("minecraft:sound_event")?.name(i)
            })
            .and_then(|s| crate::data::sound_name(s, self.version))
        else {
            return;
        };
        let pos = [s.x, s.y, s.z].map(|v| f64::from(v) / 8.0);
        if self.animation_plays(name, pos) {
            return;
        }
        self.send(
            id::PLAY_SOUND,
            &bp::play_sound(name, f3(pos), s.volume, s.pitch, self.version),
        );
    }

    /// Whether the Bedrock client plays a mob's sound at `pos` itself: the animations of the
    /// mob contain it.
    fn animation_plays(&self, sound: &str, pos: [f64; 3]) -> bool {
        let Some(mob) = crate::looks::animated(sound) else {
            return false;
        };
        self.world.as_ref().is_some_and(|w| {
            w.entities.values().any(|e| {
                java_type_name(e.java_type).strip_prefix("minecraft:") == Some(mob)
                    && e.pos.iter().zip(pos).all(|(a, b)| (a - b).abs() < 1.0)
            })
        })
    }

    // ---- Java -> Bedrock: entities ------------------------------------------------------
}

/// The look of an entity ([`crate::looks`]), if it is a mob.
fn look_of(e: &Entity, java_name: &str) -> Option<crate::looks::Look> {
    crate::looks::of(java_name).map(|m| m.look(&e.look, e.baby))
}

/// The Java name of an entity type id ("" when unknown).
pub(super) fn java_type_name(id: u16) -> &'static str {
    hybrid_data::registry::Registry::by_name("minecraft:entity_type")
        .and_then(|r| r.name(id))
        .unwrap_or("")
}

/// The size of a painting variant in blocks (the Vanilla variants; others count as 1×1).
fn painting_size(java: &str) -> (i32, i32) {
    let path = java.strip_prefix("minecraft:").unwrap_or(java);
    match path {
        "wanderer" | "graham" | "prairie_ride" => (1, 2),
        "pool" | "courbet" | "sunset" | "sea" | "creebet" => (2, 1),
        "match" | "bust" | "stage" | "void" | "skull_and_roses" | "wither" | "earth" | "wind"
        | "water" | "fire" | "baroque" | "humble" => (2, 2),
        "fighters" | "changing" | "finding" | "lowmist" | "passage" => (4, 2),
        "skeleton" | "donkey_kong" => (4, 3),
        "pointer" | "pigscene" | "burning_skull" | "unpacked" | "orb" => (4, 4),
        "backyard" => (3, 4),
        "bouquet" | "cavebird" | "cotan" | "endboss" | "fern" | "owlemons" | "sunflowers"
        | "tides" => (3, 3),
        "dennis" => (3, 3),
        _ => (1, 1),
    }
}

/// The centre of a painting on its wall (`Painting.calculateBoundingBox`): `direction` is the
/// Java 3D direction it faces.
fn painting_center(block: [i32; 3], direction: u8, w: i32, h: i32) -> [f32; 3] {
    let (nx, nz) = match direction {
        2 => (0.0, -1.0),
        3 => (0.0, 1.0),
        4 => (-1.0, 0.0),
        _ => (1.0, 0.0),
    };
    // `getCounterClockWise`: north -> west, south -> east, west -> south, east -> north.
    let (lx, lz) = (nz, -nx);
    let offset = |size: i32| if size.rem_euclid(2) == 0 { 0.5 } else { 0.0 };
    let c = block.map(|v| f64::from(v) + 0.5);
    [
        c[0] - nx * 0.46875 + lx * offset(w),
        c[1] + offset(h),
        c[2] - nz * 0.46875 + lz * offset(w),
    ]
    .map(f32_of)
}

/// All Bedrock flags of a known entity.
/// The Bedrock flags of the own player's entity data.
pub(super) fn own_actor_flags(e: &Entity) -> i64 {
    actor_flags(e, true, false)
}

fn actor_flags(e: &Entity, player: bool, tnt: bool) -> i64 {
    let mut fl = base_flags(e.flags, player);
    if !player && let Some(l) = look_of(e, java_type_name(e.java_type)) {
        fl |= l.flags;
    }
    for (on, flag) in [
        (e.baby, meta::FLAG_BABY),
        (tnt, meta::FLAG_IGNITED),
        (e.saddled, meta::FLAG_SADDLED),
        (e.riding, meta::FLAG_RIDING),
        (e.tamed || e.tame & pet::TAME != 0, meta::FLAG_TAMED),
        (e.tame & pet::SITTING != 0, meta::FLAG_SITTING),
        (e.chested, meta::FLAG_CHESTED),
        (e.leashed, meta::FLAG_LEASHED),
    ] {
        if on {
            fl |= 1i64.wrapping_shl(flag);
        }
    }
    fl
}

/// The Bedrock flags of an entity from its Java shared flags.
fn base_flags(java: u8, player: bool) -> i64 {
    let mut f = bp::entity_flags(java & shared::CROUCHING != 0, java & shared::SPRINTING != 0);
    if !player {
        f &= !(1i64.wrapping_shl(meta::FLAG_ALWAYS_SHOW_NAME)
            | 1i64.wrapping_shl(meta::FLAG_SHOW_NAME));
    }
    for (bit, flag) in [
        (shared::ON_FIRE, meta::FLAG_ON_FIRE),
        (shared::INVISIBLE, meta::FLAG_INVISIBLE),
        (shared::SWIMMING, meta::FLAG_SWIMMING),
        (shared::FALL_FLYING, meta::FLAG_GLIDING),
    ] {
        if java & bit != 0 {
            f |= 1i64.wrapping_shl(flag);
        }
    }
    f
}

/// Per-entity Java equipment (mainhand, offhand, feet, legs, chest, head, body, saddle).
pub(super) type Equipment = FxHashMap<i32, [ItemStack; 8]>;
