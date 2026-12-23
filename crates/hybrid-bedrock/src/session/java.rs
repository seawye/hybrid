//! Dispatch of the packets of the Java server.

use super::{Event, JavaState, Phase, Session, reason_text};
use crate::num::angle_deg;
use crate::packets::{self as bp, id};
use hybrid_protocol::packets::configuration::serverbound as csb;
use hybrid_protocol::packets::login::LoginAcknowledged;
use hybrid_protocol::packets::play::clientbound::{self as pcb};
use hybrid_protocol::packets::play::serverbound as psb;
use hybrid_protocol::sets::{ClientboundLogin, ClientboundPlay};

impl Session {
    pub(crate) fn event(&mut self, e: Event) {
        match e {
            // Before the start too: the players online are listed by then.
            Event::Skin(texture, skin) => self.skin_loaded(&texture, skin.as_ref()),
            Event::Form(form, json) if self.phase == Phase::Playing => {
                self.send(id::MODAL_FORM_REQUEST, &bp::modal_form_request(form, &json));
            }
            Event::Form(..) => {}
        }
    }

    pub(crate) fn java_closed(&mut self) {
        self.java_rx = None;
        if self.java_tx.is_some() {
            self.kick("Disconnected from the server");
        }
    }

    pub(crate) fn java_packet(&mut self, body: &[u8]) {
        if self.closing.is_some() {
            return;
        }
        match self.java {
            JavaState::Login => self.java_login(body),
            JavaState::Configuration => self.java_configuration(body),
            JavaState::Play => self.java_play(body),
        }
    }

    fn java_login(&mut self, body: &[u8]) {
        match ClientboundLogin::decode(body) {
            Ok(ClientboundLogin::LoginFinished(_)) => {
                self.java_send(&LoginAcknowledged);
                self.java = JavaState::Configuration;
                let info = self.client_info();
                self.java_send(&csb::ClientInformation(info));
            }
            Ok(ClientboundLogin::LoginDisconnect(d)) => {
                self.kick(&reason_text(&d.reason.0, &self.shared.config.language));
            }
            Ok(ClientboundLogin::CustomQuery(q)) => {
                self.java_send(&hybrid_protocol::packets::login::CustomQueryAnswer {
                    transaction_id: q.transaction_id,
                    payload: None,
                });
            }
            Ok(ClientboundLogin::CookieRequest(c)) => {
                self.java_send(&hybrid_protocol::packets::login::CookieResponse {
                    key: c.key,
                    payload: None,
                });
            }
            Ok(_) => {}
            Err(e) => self.kick(&format!("Bad server packet: {e}")),
        }
    }

    fn java_play(&mut self, body: &[u8]) {
        let packet = match ClientboundPlay::decode(body) {
            Ok(p) => p,
            Err(e) => {
                if !self.java_sound_direct(body) {
                    log::debug!("Undecodable Java packet for {}: {e}", self.name);
                }
                return;
            }
        };
        if self.spawning.is_some() {
            self.finish_spawn(match &packet {
                ClientboundPlay::SetEntityData(d) => Some(d),
                _ => None,
            });
        }
        match packet {
            ClientboundPlay::Login(l) => self.java_join(&l),
            ClientboundPlay::PlayerPosition(p) => self.teleport(&p),
            ClientboundPlay::KeepAlive(k) => self.java_send(&psb::KeepAlive { id: k.id }),
            ClientboundPlay::Ping(p) => self.java_send(&psb::Pong { id: p.id }),
            ClientboundPlay::CookieRequest(c) => {
                self.java_send(&psb::CookieResponse {
                    key: c.key,
                    payload: None,
                });
            }
            ClientboundPlay::LevelChunkWithLight(c) => self.chunk(c.x, c.z, &c.data.0),
            ClientboundPlay::ChunkBatchFinished(_) => {
                if let Some(w) = &mut self.world {
                    w.batch_ack_due = true;
                }
                self.spawn_if_ready();
            }
            ClientboundPlay::SetChunkCacheCenter(_) => self.publish_chunks(),
            ClientboundPlay::SetChunkCacheRadius(r) => {
                self.combat.server_radius = Some(r.radius);
                let radius = self.effective_radius();
                self.send(id::CHUNK_RADIUS_UPDATED, &bp::chunk_radius_updated(radius));
                self.publish_chunks();
            }
            ClientboundPlay::BlockChangedAck(a) => {
                self.predictions_ack(a.sequence);
                self.offhand_ack(a.sequence);
            }
            ClientboundPlay::PlayerLookAt(l) => self.java_look_at(&l),
            ClientboundPlay::Disconnect(d) => {
                let restarting = self
                    .shared
                    .restarting
                    .load(std::sync::atomic::Ordering::Acquire);
                if !(restarting && self.transfer_back()) {
                    self.kick(&reason_text(&d.reason, &self.shared.config.language));
                }
            }
            ClientboundPlay::SystemChat(c) => {
                let text = self.text(&c.content);
                if text.is_empty() {
                    // Bedrock rejects an empty text; Java clears the action bar this way.
                } else if c.overlay {
                    self.server_action_bar();
                    self.send(id::TEXT, &bp::text_tip(&text));
                } else {
                    self.send(id::TEXT, &bp::text_raw(&text));
                }
            }
            ClientboundPlay::PlayerChat(c) => self.java_player_chat(&c),
            ClientboundPlay::DisguisedChat(c) => {
                let line = format!(
                    "<{}§r> {}",
                    self.text(&c.chat_type.name),
                    self.text(&c.message)
                );
                self.send(id::TEXT, &bp::text_raw(&line));
            }
            ClientboundPlay::Commands(t) => {
                let (body, probes) = crate::commands::available_commands(&t.0);
                self.send(id::AVAILABLE_COMMANDS, &body);
                self.probes = probes;
                self.next_probe = 0;
            }
            ClientboundPlay::CommandSuggestions(c) => self.java_suggestions(&c),
            ClientboundPlay::UpdateAdvancements(a) => self.java_advancements(a),
            ClientboundPlay::HurtAnimation(h) => self.java_hurt(h.entity_id),
            ClientboundPlay::GameEvent(e) => self.java_game_event(&e),
            ClientboundPlay::PlayerAbilities(a) => {
                if let Some(w) = &mut self.world {
                    w.abilities = a.flags;
                    w.fly_speed = a.flying_speed;
                    w.walk_speed = a.walking_speed;
                }
                self.send_abilities();
            }
            ClientboundPlay::PlayerInfoUpdate(u) => self.player_info(&u),
            ClientboundPlay::PlayerInfoRemove(r) => {
                let ids: Vec<u128> = r.ids.iter().map(|u| u.0).collect();
                self.player_info_remove(&ids);
            }
            ClientboundPlay::AddEntity(e) => self.add_entity(&e),
            ClientboundPlay::RemoveEntities(r) => self.remove_entities(&r.ids.0),
            other => self.java_play_more(other, body),
        }
    }

    /// The second half of [`Self::java_play`]: entity movement, blocks, inventory, ... and the
    /// packets handled by id.
    fn java_play_more(&mut self, packet: ClientboundPlay, body: &[u8]) {
        match packet {
            ClientboundPlay::MoveEntityPos(m) => {
                self.move_entity(m.entity_id, Some(&m.delta), None, m.on_ground);
            }
            ClientboundPlay::MoveEntityPosRot(m) => {
                self.move_entity(
                    m.entity_id,
                    Some(&m.delta),
                    Some((angle_deg(m.y_rot), angle_deg(m.x_rot))),
                    m.on_ground,
                );
            }
            ClientboundPlay::MoveEntityRot(m) => {
                self.move_entity(
                    m.entity_id,
                    None,
                    Some((angle_deg(m.y_rot), angle_deg(m.x_rot))),
                    m.on_ground,
                );
            }
            ClientboundPlay::EntityPositionSync(s) => {
                let target = match &s.path {
                    pcb::PositionPath::Linear(p) => *p,
                    pcb::PositionPath::Stepped(steps, _) => {
                        steps.last().map(|(p, _)| *p).unwrap_or_default()
                    }
                    pcb::PositionPath::OneStep(p, ..) => *p,
                };
                if let Some(e) = self
                    .world
                    .as_mut()
                    .and_then(|w| w.entities.get_mut(&s.entity_id))
                {
                    e.pos = [target.x, target.y, target.z];
                    e.yaw = s.y_rot;
                    e.pitch = s.x_rot;
                }
                self.send_entity_move(s.entity_id, s.on_ground, true);
            }
            // Minecarts with the experimental `minecart_improvements`: Java interpolates along
            // the steps of the tick; Bedrock has no such minecarts and moves to the last step.
            ClientboundPlay::MoveMinecartAlongTrack(m) => {
                let Some(last) = m.steps.last() else {
                    return;
                };
                if let Some(e) = self
                    .world
                    .as_mut()
                    .and_then(|w| w.entities.get_mut(&m.entity_id))
                {
                    e.pos = [last.position.x, last.position.y, last.position.z];
                    e.yaw = angle_deg(last.y_rot);
                    e.pitch = angle_deg(last.x_rot);
                }
                self.send_entity_move(m.entity_id, true, false);
            }
            ClientboundPlay::Waypoint(w) => self.java_waypoint(&w),
            // Bedrock has no statistics screen (the frontend never asks for them; its pause
            // menu has nothing to open one from) and no chat completion besides commands.
            ClientboundPlay::AwardStats(_) | ClientboundPlay::CustomChatCompletions(_) => {}
            ClientboundPlay::RotateHead(h) => {
                if let Some(e) = self
                    .world
                    .as_mut()
                    .and_then(|w| w.entities.get_mut(&h.entity_id))
                {
                    e.head_yaw = angle_deg(h.head_y_rot);
                }
                self.send_entity_move(h.entity_id, false, false);
            }
            ClientboundPlay::BlockUpdate(b) => {
                self.offhand_block(
                    [b.pos.x, b.pos.y, b.pos.z],
                    u32::try_from(b.state).unwrap_or(0),
                );
                self.block_update(
                    [b.pos.x, b.pos.y, b.pos.z],
                    u32::try_from(b.state).unwrap_or(0),
                );
            }
            ClientboundPlay::SectionBlocksUpdate(s) => self.java_section_update(&s),
            ClientboundPlay::BlockDestruction(d) => self.java_block_destruction(&d),
            ClientboundPlay::ForgetLevelChunk(f) => self.java_forget_chunk(f.pos),
            ClientboundPlay::LevelEvent(e) => self.java_level_event(&e),
            ClientboundPlay::ContainerSetContent(c) => self.java_container_content(c),
            ClientboundPlay::ContainerSetSlot(c) => self.java_container_slot(c),
            ClientboundPlay::SetCursorItem(c) => self.java_cursor(c.item),
            ClientboundPlay::SetPlayerInventory(i) => self.java_player_inventory(i.slot, i.item),
            ClientboundPlay::SetHeldSlot(h) => self.java_held_slot(h.slot),
            ClientboundPlay::SetEquipment(e) => self.java_equipment(&e),
            ClientboundPlay::SetEntityData(d) => self.java_entity_data(&d),
            ClientboundPlay::SetEntityMotion(m) => self.java_motion(&m),
            ClientboundPlay::TakeItemEntity(t) => self.java_take_item(&t),
            ClientboundPlay::SwingAnimation(a) => self.java_swing(&a),
            ClientboundPlay::DamageEvent(d) => self.java_hurt(d.entity_id),
            ClientboundPlay::EntityEvent(e) => self.java_entity_event(&e),
            ClientboundPlay::SetHealth(h) => self.java_health(&h),
            ClientboundPlay::SetExperience(x) => self.java_experience(&x),
            ClientboundPlay::PlayerCombatKill(k) => self.java_combat_kill(&k),
            ClientboundPlay::SetTime(t) => self.java_time(&t),
            ClientboundPlay::ChangeDifficulty(d) => {
                let d = u32::try_from(d.difficulty.clamp(0, 3)).unwrap_or(0);
                self.send(id::SET_DIFFICULTY, &bp::set_difficulty(d));
            }
            ClientboundPlay::Respawn(r) => self.java_respawn(&r),
            ClientboundPlay::SetDefaultSpawnPosition(s) => self.java_spawn_position(&s),
            ClientboundPlay::Sound(s) => self.java_sound(&s),
            ClientboundPlay::UpdateMobEffect(m) => self.java_mob_effect(
                m.entity_id,
                m.effect,
                Some((m.amplifier, m.duration, m.flags)),
            ),
            ClientboundPlay::RemoveMobEffect(m) => {
                self.java_mob_effect(m.entity_id, m.effect, None);
            }
            ClientboundPlay::Cooldown(c) => self.java_cooldown(&c),
            ClientboundPlay::MapItemData(m) => self.java_map_data(&m),
            // Bedrock opens written books itself.
            ClientboundPlay::OpenBook(_) => {}
            ClientboundPlay::Unhandled { id } => self.java_unhandled(id, body),
            // Packets the set decodes but this match does not take (`start_configuration`,
            // `teleport_entity`, `sound_entity`, ...) go to the raw handlers by id.
            _ => {
                if let Ok(id) = hybrid_protocol::codec::Reader::new(body).varint() {
                    self.java_unhandled(id, body);
                }
            }
        }
    }

    /// The Bedrock text of a Java component (translated with the server's language table).
    pub(crate) fn text(&self, c: &hybrid_protocol::text::Component) -> String {
        crate::text::render(c, &self.shared.config.language)
    }

    fn java_unhandled(&mut self, packet: i32, body: &[u8]) {
        use hybrid_protocol::ids::play::clientbound as ids;
        if packet == ids::START_CONFIGURATION {
            self.java_send(&psb::ConfigurationAcknowledged);
            self.java = JavaState::Configuration;
            return;
        }
        self.java_other(packet, body);
    }
}
