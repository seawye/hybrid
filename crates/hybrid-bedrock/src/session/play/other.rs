//! The remaining Java play packets, particles, explosions and skins.

use super::super::{EYE, Session, f3, rid};
use crate::entity;
use crate::num::f32_of;
use crate::packets::{self as bp, id, move_mode};
use hybrid_platform::time::Duration;
use hybrid_protocol::codec::{Decode, Reader as JReader};
use hybrid_protocol::packets::play::clientbound::{self as pcb};
use hybrid_protocol::packets::play::serverbound::{self as psb};
use std::sync::Arc;

/// Java skins kept; failed loads are retried after [`SKIN_RETRY`].
const MAX_SKINS_KEPT: usize = 4096;
const SKIN_RETRY: Duration = Duration::from_secs(600);
/// Skin loads waiting or running at most; further skins stay plain until seen again.
const MAX_SKINS_QUEUED: usize = 256;
/// Time a load holds one of the [`crate::session::SKIN_FETCHES`] slots at least.
const SKIN_FETCH_SLOT: Duration = Duration::from_millis(200);

impl Session {
    /// Titles, boss bars and effects.
    pub(crate) fn java_other(&mut self, packet: i32, body: &[u8]) {
        use hybrid_protocol::ids::play::clientbound as ids;
        let mut r = JReader::new(body);
        if r.varint().is_err() {
            return;
        }
        let language = std::sync::Arc::clone(&self.shared.config.language);
        let text = |r: &mut JReader<'_>| {
            entity::component(r)
                .map(|c| crate::text::render(&c, &language))
                .ok()
        };
        if matches!(
            packet,
            ids::OPEN_SCREEN | ids::MOUNT_SCREEN_OPEN | ids::OPEN_SIGN_EDITOR | ids::SHOW_DIALOG
        ) {
            self.offhand_consumed();
        }
        match packet {
            ids::SET_TITLE_TEXT => {
                self.server_title();
                if let Some(t) = text(&mut r) {
                    self.send(id::SET_TITLE, &bp::set_title(2, &t, [0; 3]));
                }
            }
            ids::SET_SUBTITLE_TEXT => {
                self.server_title();
                if let Some(t) = text(&mut r) {
                    self.send(id::SET_TITLE, &bp::set_title(3, &t, [0; 3]));
                }
            }
            ids::SET_ACTION_BAR_TEXT => {
                if let Some(t) = text(&mut r) {
                    self.send(id::SET_TITLE, &bp::set_title(4, &t, [0; 3]));
                }
            }
            ids::SET_TITLES_ANIMATION => {
                if let (Ok(a), Ok(b), Ok(c)) = (r.i32(), r.i32(), r.i32()) {
                    self.server_title_times(Some([a, b, c]));
                    self.send(id::SET_TITLE, &bp::set_title(5, "", [a, b, c]));
                }
            }
            ids::CLEAR_TITLES => {
                let reset = r.u8().is_ok_and(|v| v != 0);
                if reset {
                    self.server_title_times(None);
                }
                self.send(id::SET_TITLE, &bp::set_title(i32::from(reset), "", [0; 3]));
            }
            ids::BOSS_EVENT => self.java_boss(&mut r),
            ids::ANIMATE => self.java_animate(&mut r),
            ids::SET_PASSENGERS => {
                if let Ok(p) = pcb::SetPassengers::decode(&mut r) {
                    self.java_passengers(p.vehicle, p.passengers.0);
                }
            }
            ids::MOVE_VEHICLE => {
                if let Ok(m) = pcb::MoveVehicleBack::decode(&mut r) {
                    self.java_move_vehicle(&m);
                }
            }
            ids::LEVEL_PARTICLES => {
                if let Ok(p) = pcb::LevelParticles::decode(&mut r) {
                    self.java_particles(&p);
                }
            }
            ids::RESOURCE_PACK_PUSH => {
                if let Ok(p) = pcb::ResourcePackPush::decode(&mut r) {
                    use hybrid_protocol::packets::common::ResourcePackAction as A;
                    for action in [A::Accepted, A::SuccessfullyLoaded] {
                        self.java_send(&psb::ResourcePack { id: p.id, action });
                    }
                }
            }
            ids::EXPLODE => self.java_explode(&mut r),
            ids::ADD_ENTITY_MOTION => self.java_add_motion(&mut r),
            ids::SOUND_ENTITY => self.java_entity_sound(&mut r),
            ids::OPEN_SCREEN => self.java_open_screen(&mut r),
            ids::MOUNT_SCREEN_OPEN => {
                if let Ok(m) = pcb::MountScreenOpen::decode(&mut r) {
                    self.java_mount_screen(m.container_id, m.inventory_columns, m.entity_id);
                }
            }
            ids::SET_ENTITY_LINK => {
                if let Ok(l) = pcb::SetEntityLink::decode(&mut r) {
                    self.java_entity_link(l.source_id, l.dest_id);
                }
            }
            ids::PLAYER_ROTATION => {
                if let Ok(p) = pcb::PlayerRotation::decode(&mut r) {
                    self.java_player_rotation(&p);
                }
            }
            ids::SET_PLAYER_TEAM => {
                if let Ok(t) = pcb::SetPlayerTeam::decode(&mut r) {
                    self.java_team(t);
                }
            }
            _ => self.java_other_more(packet, &mut r),
        }
    }

    /// The second half of [`Self::java_other`]: containers, blocks, borders, dialogs, tags,
    /// recipes, ...
    fn java_other_more(&mut self, packet: i32, r: &mut JReader<'_>) {
        use hybrid_protocol::ids::play::clientbound as ids;
        match packet {
            ids::MERCHANT_OFFERS => self.java_merchant_offers(r),
            ids::CONTAINER_CLOSE => {
                if let Ok(container) = r.varint() {
                    self.java_container_closed(container);
                    self.java_menu_closed(container);
                }
            }
            ids::CONTAINER_SET_DATA => self.java_container_data(r),
            ids::SET_OBJECTIVE | ids::SET_DISPLAY_OBJECTIVE | ids::SET_SCORE | ids::RESET_SCORE => {
                self.java_scoreboard(packet, r);
            }
            ids::TELEPORT_ENTITY => self.java_teleport_entity(r),
            ids::BLOCK_ENTITY_DATA => self.java_block_entity(r),
            ids::OPEN_SIGN_EDITOR => {
                if let Ok(o) = pcb::OpenSignEditor::decode(r) {
                    let pos = [o.pos.x, o.pos.y, o.pos.z];
                    self.editing_sign = Some((pos, o.front));
                    self.send(id::OPEN_SIGN, &bp::open_sign(pos, o.front));
                }
            }
            ids::UPDATE_ATTRIBUTES => self.java_attributes(r),
            ids::BLOCK_EVENT => self.java_block_event(r),
            ids::UPDATE_RECIPES => {
                if let Some(list) = crate::recipes::read_stonecutter(r, self.enchantments.tags()) {
                    let items = self.version.palette.items();
                    let body = self.recipes.set_stonecutter(items, list);
                    self.send(id::CRAFTING_DATA, &body);
                }
            }
            ids::TICKING_STATE => {
                if let Ok(t) = pcb::TickingState::decode(r) {
                    self.java_ticking_state(t.is_frozen);
                }
            }
            // `/tick step`: Bedrock cannot step a frozen level on the client; the server moves
            // the entities of the steps.
            ids::TICKING_STEP => {}
            ids::STOP_SOUND => self.java_stop_sound(r),
            ids::TRANSFER => self.java_transfer(r),
            ids::INITIALIZE_BORDER
            | ids::SET_BORDER_CENTER
            | ids::SET_BORDER_LERP_SIZE
            | ids::SET_BORDER_SIZE
            | ids::SET_BORDER_WARNING_DISTANCE
            | ids::SET_BORDER_WARNING_DELAY => self.java_border(packet, r),
            ids::SHOW_DIALOG => {
                if let Ok(d) = pcb::ShowDialog::decode(r) {
                    self.java_show_dialog(d.dialog);
                }
            }
            ids::CLEAR_DIALOG => self.clear_dialog(),
            ids::SET_CAMERA => {
                if let Ok(c) = r.varint() {
                    self.java_set_camera(c);
                }
            }
            ids::UPDATE_TAGS => {
                if let Ok(t) = pcb::UpdateTags::decode(r) {
                    self.java_tags(&t);
                }
            }
            // Bedrock cannot take back a chat message. It keeps the biomes a chunk came with:
            // the server sends a Bedrock player the whole chunk again instead.
            ids::DELETE_CHAT | ids::CHUNKS_BIOMES => {}
            ids::SERVER_LINKS => {
                if let Ok(l) = pcb::ServerLinks::decode(r) {
                    self.java_server_links(&l.links);
                }
            }
            // Bedrock has no header or footer in its player list.
            ids::TAB_LIST => {}
            ids::RECIPE_BOOK_ADD => {
                if let Ok(mut book) = pcb::RecipeBookAdd::decode(r) {
                    crate::recipes::resolve_tags(&mut book.entries, self.enchantments.tags());
                    let items = self.version.palette.items();
                    if let Some(body) = self.recipes.add(items, &book.entries, book.replace) {
                        self.send(id::CRAFTING_DATA, &body);
                    }
                }
            }
            ids::RECIPE_BOOK_REMOVE => {
                if let Ok(remove) = pcb::RecipeBookRemove::decode(r) {
                    let items = self.version.palette.items();
                    let tags = self.enchantments.tags();
                    if let Some(body) = self.recipes.remove(items, tags, &remove.ids) {
                        self.send(id::CRAFTING_DATA, &body);
                    }
                }
            }
            _ => {}
        }
    }

    /// `update_mob_effect` (`Some((amplifier, duration, flags))`) or `remove_mob_effect`.
    pub(crate) fn java_mob_effect(
        &mut self,
        entity: i32,
        effect: i32,
        update: Option<(i32, i32, u8)>,
    ) {
        let Some(bedrock) = u16::try_from(effect)
            .ok()
            .and_then(|e| {
                hybrid_data::registry::Registry::by_name("minecraft:mob_effect")?.name(e)
            })
            .and_then(entity::effect_id)
        else {
            return;
        };
        let own = self.world.as_ref().is_some_and(|w| w.java_id == entity);
        if own
            && let Some(name) = u16::try_from(effect).ok().and_then(|e| {
                hybrid_data::registry::Registry::by_name("minecraft:mob_effect")?.name(e)
            })
        {
            self.mining_effect(name, update.map(|(amplifier, _, _)| amplifier));
        }
        if own
            && hybrid_data::registry::Registry::by_name("minecraft:mob_effect")
                .and_then(|r| r.id("minecraft:jump_boost"))
                .is_some_and(|j| i32::from(j) == effect)
            && self.own_jump_boost(update.map(|(a, d, _)| (a, d)))
        {
            // Shown together with a raised `jump_strength`.
            return;
        }
        let runtime = self.actor(entity);
        let body = match update {
            None => bp::mob_effect(runtime, 3, bedrock, 0, false, 0),
            Some((amplifier, duration, flags)) => {
                bp::mob_effect(runtime, 1, bedrock, amplifier, flags & 2 != 0, duration)
            }
        };
        self.send(id::MOB_EFFECT, &body);
    }

    /// The Bedrock dimension the player is in.
    pub(super) fn dimension(&self) -> u8 {
        self.world
            .as_ref()
            .and_then(|w| u8::try_from(w.layout.dimension).ok())
            .unwrap_or(0)
    }

    /// `level_particles`: vanilla Bedrock particle effects, at most 8 per packet spread over the
    /// packet's distribution box.
    fn java_particles(&mut self, p: &pcb::LevelParticles) {
        let Some(name) = u16::try_from(p.particle.kind)
            .ok()
            .and_then(|k| hybrid_data::registry::PARTICLE_TYPE.name(k))
            .and_then(|p| crate::data::particle_name(p, self.version))
        else {
            return;
        };
        let dimension = self.dimension();
        let n = p.count.clamp(1, 8);
        let dist = [p.x_dist, p.y_dist, p.z_dist].map(|d| d.clamp(0.0, 16.0));
        let mut seed = u32::try_from((p.x.to_bits() ^ p.z.to_bits()) & 0xffff_ffff).unwrap_or(0);
        for i in 0..n {
            let mut pos = [p.x, p.y, p.z].map(f32_of);
            if p.count > 0 && i > 0 {
                for (v, d) in pos.iter_mut().zip(dist) {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let unit = f32_of(f64::from(seed >> 8) / f64::from(1u32 << 24)) * 2.0 - 1.0;
                    *v += unit * d;
                }
            }
            self.send(
                id::SPAWN_PARTICLE_EFFECT,
                &bp::spawn_particle_effect(dimension, pos, name),
            );
        }
    }

    /// `explode` (26.4: centre, radius, block count, optional particle, optional sound, block
    /// particles): the explosion's particle and sound. The knockback comes as
    /// `add_entity_motion` ([`Self::java_add_motion`]).
    fn java_explode(&mut self, r: &mut JReader<'_>) {
        let (Ok(x), Ok(y), Ok(z), Ok(_radius), Ok(_blocks)) =
            (r.f64(), r.f64(), r.f64(), r.f32(), r.i32())
        else {
            return;
        };
        let pos = [x, y, z].map(f32_of);
        let particle = match r.u8() {
            Ok(0) => None,
            Ok(_) => match pcb::Particle::decode(r) {
                Ok(p) => Some(p),
                Err(_) => return,
            },
            Err(_) => return,
        };
        if let Some(name) = particle
            .and_then(|p| u16::try_from(p.kind).ok())
            .and_then(|k| hybrid_data::registry::PARTICLE_TYPE.name(k))
            .and_then(|p| crate::data::particle_name(p, self.version))
        {
            let dimension = self.dimension();
            self.send(
                id::SPAWN_PARTICLE_EFFECT,
                &bp::spawn_particle_effect(dimension, pos, name),
            );
        }
        // No sound when the source is silent; a direct sound event has no Bedrock name.
        if !matches!(r.u8(), Ok(1..)) {
            return;
        }
        let name = pcb::SoundEvent::decode(r)
            .ok()
            .and_then(|s| u16::try_from(s.0).ok())
            .and_then(|i| hybrid_data::registry::SOUND_EVENT.name(i));
        match name {
            Some("minecraft:entity.generic.explode") | None => self.send(
                id::LEVEL_SOUND_EVENT,
                &bp::level_sound_event("explode", pos, -1),
            ),
            Some(java) => {
                if let Some(bedrock) = crate::data::sound_name(java, self.version) {
                    // `ClientLevel.playLocalSound` of the explosion: volume 4, pitch about 0.7.
                    self.send(
                        id::PLAY_SOUND,
                        &bp::play_sound(bedrock, pos, 4.0, 0.7, self.version),
                    );
                }
            }
        }
    }

    /// `add_entity_motion`: an impulse the Java client adds to what it moves itself (explosion
    /// knockback of the own player or of the vehicle it steers).
    fn java_add_motion(&mut self, r: &mut JReader<'_>) {
        let Ok(m) = pcb::AddEntityMotion::decode(r) else {
            return;
        };
        let Some(w) = &self.world else {
            return;
        };
        let base = if m.entity_id == w.java_id {
            self.combat.motion
        } else if w.entities.contains_key(&m.entity_id) {
            [0.0; 3]
        } else {
            return;
        };
        let k = m.impulse.0;
        let v = [
            base[0] + f32_of(k.x),
            base[1] + f32_of(k.y),
            base[2] + f32_of(k.z),
        ];
        let runtime = self.actor(m.entity_id);
        self.send(id::SET_ACTOR_MOTION, &bp::set_actor_motion(runtime, v));
    }

    /// `sound_entity`: a sound at an entity.
    fn java_entity_sound(&mut self, r: &mut JReader<'_>) {
        let (Ok(sound), Ok(_source), Ok(entity), Ok(volume), Ok(pitch)) = (
            pcb::SoundEvent::decode(r),
            r.varint(),
            r.varint(),
            r.f32(),
            r.f32(),
        ) else {
            return;
        };
        let Some(pos) = self.world.as_ref().and_then(|w| {
            if entity == w.java_id {
                Some(w.pos)
            } else {
                w.entities.get(&entity).map(|e| e.pos)
            }
        }) else {
            return;
        };
        let Some(name) = u16::try_from(sound.0)
            .ok()
            .and_then(|i| {
                hybrid_data::registry::Registry::by_name("minecraft:sound_event")?.name(i)
            })
            .and_then(|s| crate::data::sound_name(s, self.version))
        else {
            return;
        };
        self.send(
            id::PLAY_SOUND,
            &bp::play_sound(name, f3(pos), volume, pitch, self.version),
        );
    }

    // ---- Skins ------------------------------------------------------------------------

    /// Loads the Java skin of a listed player in the background (once per texture).
    pub(crate) fn fetch_java_skin(
        &mut self,
        uuid: u128,
        properties: &[hybrid_protocol::types::Property],
    ) {
        let Some((url, slim)) = crate::skin::java_texture(properties) else {
            return;
        };
        self.fetch_skin(uuid, url, slim);
    }

    /// Loads a Java skin in the background (once per texture) for `uuid`.
    pub(crate) fn fetch_skin(&mut self, uuid: u128, url: String, slim: bool) {
        use crate::skin::JavaSkin;
        use std::sync::atomic::Ordering;
        let now = hybrid_platform::time::now();
        let tx = self.events_tx.clone();
        let shared = Arc::clone(&self.shared);
        {
            let Ok(mut cache) = shared.java_skins.lock() else {
                return;
            };
            match cache.get(&url) {
                Some(JavaSkin::Loaded(skin)) => {
                    let _ = tx.try_send(super::super::Event::Skin(uuid, Arc::clone(skin)));
                    return;
                }
                // Being loaded for another player, or failed a short while ago: this one keeps
                // the plain skin.
                Some(JavaSkin::Loading) => return,
                Some(JavaSkin::Failed(at)) if now.saturating_duration_since(*at) < SKIN_RETRY => {
                    return;
                }
                _ => {}
            }
            if shared.skin_queue.load(Ordering::Acquire) >= MAX_SKINS_QUEUED {
                return;
            }
            if cache.len() >= MAX_SKINS_KEPT {
                cache.retain(|_, s| !matches!(s, JavaSkin::Failed(_)));
                if cache.len() >= MAX_SKINS_KEPT {
                    cache.clear();
                }
            }
            cache.insert(url.clone(), JavaSkin::Loading);
            shared.skin_queue.fetch_add(1, Ordering::AcqRel);
        }
        tokio::spawn(async move {
            // A few loads at a time, each holding its slot for a while: a player who places
            // heads with ever new textures cannot make the server hammer the texture host.
            let permit = shared.skin_fetches.acquire().await;
            let started = hybrid_platform::time::now();
            let skin = tokio::task::spawn_blocking(move || {
                crate::skin::fetch_java(&url, slim)
                    .map(Arc::new)
                    .map_or(Err(url.clone()), |s| Ok((url, s)))
            })
            .await;
            if let Ok(skin) = &skin
                && let Ok(mut cache) = shared.java_skins.lock()
            {
                match skin {
                    Ok((url, s)) => cache.insert(url.clone(), JavaSkin::Loaded(Arc::clone(s))),
                    Err(url) => cache.insert(
                        url.clone(),
                        JavaSkin::Failed(hybrid_platform::time::now()),
                    ),
                };
            }
            if let Ok(Ok((_, skin))) = skin {
                let _ = tx.try_send(super::super::Event::Skin(uuid, skin));
            }
            tokio::time::sleep(SKIN_FETCH_SLOT.saturating_sub(started.elapsed())).await;
            drop(permit);
            shared.skin_queue.fetch_sub(1, Ordering::AcqRel);
        });
    }

    /// A loaded Java skin.
    pub(crate) fn apply_skin(&mut self, uuid: u128, skin: &crate::skin::Skin) {
        if self.head_skin(uuid, skin) {
            return;
        }
        if self
            .world
            .as_ref()
            .is_some_and(|w| w.listed.contains(&uuid))
        {
            self.send(id::PLAYER_SKIN, &bp::player_skin(uuid, skin, self.version));
        }
    }

    /// Sends the own player's teleport after a respawn or dimension change.
    pub(crate) fn send_own_position(&mut self, target: [f64; 3]) {
        let Some(w) = &self.world else {
            return;
        };
        let (yaw, pitch, rid) = (w.yaw, w.pitch, rid(w.entity_id));
        let eye = [target[0], target[1] + EYE, target[2]];
        self.send(
            id::MOVE_PLAYER,
            &bp::move_player(rid, f3(eye), pitch, yaw, yaw, move_mode::TELEPORT, false, 0),
        );
    }
}
