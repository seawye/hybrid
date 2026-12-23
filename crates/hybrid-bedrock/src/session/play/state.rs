//! Health, experience, time, game events, respawn and dimension changes of the player.

use super::super::{EYE, Kind, Session, f3, uid};
use super::WAYPOINT_FAR;
use crate::entity;
use crate::num::f32_of;
use crate::packets::{self as bp, action, actor_event, id, level_event};
use hybrid_protocol::packets::play::clientbound::{self as pcb, GameMode};
use hybrid_protocol::packets::play::serverbound::{self as psb};

impl Session {
    pub(crate) fn java_health(&mut self, h: &pcb::SetHealth) {
        let own = self.own_runtime();
        let health = h.health.clamp(0.0, 1024.0);
        let food = f32_of(f64::from(h.food.clamp(0, 20)));
        let attributes = [
            bp::Attribute {
                name: "minecraft:health",
                min: 0.0,
                max: self
                    .world
                    .as_ref()
                    .map_or(20.0, |w| w.max_health)
                    .max(health.ceil()),
                value: health.ceil(),
                default: 20.0,
            },
            bp::Attribute {
                name: "minecraft:player.hunger",
                min: 0.0,
                max: 20.0,
                value: food,
                default: 20.0,
            },
            bp::Attribute {
                name: "minecraft:player.saturation",
                min: 0.0,
                max: 20.0,
                value: h.saturation.clamp(0.0, 20.0),
                default: 5.0,
            },
        ];
        self.send(
            id::UPDATE_ATTRIBUTES,
            &bp::update_attributes(own, &attributes),
        );
        let Some(w) = &mut self.world else {
            return;
        };
        if health <= 0.0 && !w.dead {
            w.dead = true;
            // The death screen; its button sends `respawn` (state 2).
            self.send(id::RESPAWN, &bp::respawn([0.0; 3], 0, own));
        } else if health > 0.0 {
            w.dead = false;
        }
    }

    pub(crate) fn java_combat_kill(&mut self, k: &pcb::PlayerCombatKill) {
        if self
            .world
            .as_ref()
            .is_some_and(|w| w.java_id == k.player_id)
        {
            let text = self.text(&k.message);
            self.send(id::DEATH_INFO, &bp::death_info(&text));
        }
    }

    pub(crate) fn java_experience(&mut self, x: &pcb::SetExperience) {
        let own = self.own_runtime();
        let attributes = [
            bp::Attribute {
                name: "minecraft:player.level",
                min: 0.0,
                max: 24_791.0,
                value: f32_of(f64::from(x.level.max(0))),
                default: 0.0,
            },
            bp::Attribute {
                name: "minecraft:player.experience",
                min: 0.0,
                max: 1.0,
                value: x.progress.clamp(0.0, 1.0),
                default: 0.0,
            },
        ];
        self.send(
            id::UPDATE_ATTRIBUTES,
            &bp::update_attributes(own, &attributes),
        );
    }

    pub(crate) fn java_time(&mut self, t: &pcb::SetTime) {
        let Some(index) = self
            .world_clocks
            .iter()
            .position(|c| c == "minecraft:overworld")
            .and_then(|i| i32::try_from(i).ok())
        else {
            return;
        };
        let Some(clock) = t.clocks.iter().find(|c| c.clock == index) else {
            return;
        };
        let ticks = i32::try_from(clock.total_ticks.rem_euclid(1 << 30)).unwrap_or(0);
        self.send(id::SET_TIME, &bp::set_time(ticks));
        if let Some(w) = &mut self.world {
            w.day_clock = clock.rate > 0.0;
        }
        self.sync_daylight();
    }

    /// `ticking_state`: `/tick freeze` stops the Java level, also its daylight cycle, which
    /// Bedrock runs itself between `set_time`s. Entities stand still on their own (the server
    /// stops moving them); Bedrock cannot change the client's tick rate (`/tick rate`).
    pub(crate) fn java_ticking_state(&mut self, frozen: bool) {
        if let Some(w) = &mut self.world {
            w.frozen = frozen;
        }
        self.sync_daylight();
    }

    /// `waypoint`: an entry of the Java locator bar as a Bedrock locator bar waypoint. Java
    /// sends a block position near, a chunk further and only a direction far away (placed far
    /// in that direction here). The waypoint is named by the Java source (entity UUID or name).
    pub(crate) fn java_waypoint(&mut self, wp: &pcb::Waypoint) {
        use hybrid_protocol::packets::play::clientbound::{WaypointOperation, WaypointTarget};
        let Some(w) = &self.world else {
            return;
        };
        let handle = match &wp.id {
            Ok(uuid) => uuid.0,
            Err(name) => hybrid_protocol::types::Uuid::from_name_bytes(name.as_bytes()).0,
        };
        let player = w.pos;
        let at = match wp.target {
            WaypointTarget::Empty => None,
            WaypointTarget::Position { x, y, z } => {
                Some([f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5])
            }
            WaypointTarget::Chunk { x, z } => Some([
                f64::from(x) * 16.0 + 8.0,
                player[1],
                f64::from(z) * 16.0 + 8.0,
            ]),
            // The angle of the direction in the x-z plane (`atan2(dz, dx)`).
            WaypointTarget::Azimuth(a) => {
                let a = f64::from(a);
                Some([
                    player[0] + a.cos() * WAYPOINT_FAR,
                    player[1],
                    player[2] + a.sin() * WAYPOINT_FAR,
                ])
            }
        };
        let action = match (wp.operation, at) {
            (WaypointOperation::Untrack, _) | (_, None) => bp::waypoint::REMOVE,
            (WaypointOperation::Track, Some(_)) => bp::waypoint::ADD,
            (WaypointOperation::Update, Some(_)) => bp::waypoint::UPDATE,
        };
        let colour = wp
            .color
            .map(|rgb| rgb | i32::from_be_bytes([0xff, 0, 0, 0]));
        let dimension = i32::from(self.dimension());
        let body = bp::locator_bar(handle, action, at.map(|p| (f3(p), dimension)), colour);
        self.send(id::LOCATOR_BAR, &body);
    }

    /// `dodaylightcycle` from the overworld clock and the freeze.
    fn sync_daylight(&mut self) {
        let Some(w) = &mut self.world else {
            return;
        };
        let running = w.day_clock && !w.frozen;
        if w.daylight != Some(running) {
            w.daylight = Some(running);
            self.send(
                id::GAME_RULES_CHANGED,
                &bp::game_rule_changed("dodaylightcycle", running),
            );
        }
    }

    /// Weather and game mode (`game_event`).
    pub(crate) fn java_game_event(&mut self, e: &pcb::GameEvent) {
        use hybrid_protocol::packets::play::clientbound::GameEvent as E;
        let pos = [0.0f32; 3];
        let level = |v: f32| crate::num::f32_to_i32(v.clamp(0.0, 1.0) * 65_535.0);
        match e.event {
            E::CHANGE_GAME_MODE => {
                let mode = match crate::num::f32_to_u8(e.param) {
                    1 => GameMode::Creative,
                    2 => GameMode::Adventure,
                    3 => GameMode::Spectator,
                    _ => GameMode::Survival,
                };
                if let Some(w) = &mut self.world {
                    w.game_mode = mode;
                }
                self.send(
                    id::SET_PLAYER_GAME_TYPE,
                    &bp::set_player_game_type(super::super::bedrock_game_mode(mode)),
                );
                self.send_abilities();
            }
            1 => self.send(
                id::LEVEL_EVENT,
                &bp::level_event(level_event::START_RAIN, pos, 65_535),
            ),
            2 => {
                self.send(
                    id::LEVEL_EVENT,
                    &bp::level_event(level_event::STOP_RAIN, pos, 0),
                );
                self.send(
                    id::LEVEL_EVENT,
                    &bp::level_event(level_event::STOP_THUNDER, pos, 0),
                );
            }
            7 => {
                self.storm_level(|w| w.rain_level = e.param);
                let (event, data) = if e.param > 0.0 {
                    (level_event::START_RAIN, level(e.param))
                } else {
                    (level_event::STOP_RAIN, 0)
                };
                self.send(id::LEVEL_EVENT, &bp::level_event(event, pos, data));
            }
            8 => {
                self.storm_level(|w| w.thunder_level = e.param);
                let (event, data) = if e.param > 0.0 {
                    (level_event::START_THUNDER, level(e.param))
                } else {
                    (level_event::STOP_THUNDER, 0)
                };
                self.send(id::LEVEL_EVENT, &bp::level_event(event, pos, data));
            }
            // `NO_RESPAWN_BLOCK_AVAILABLE`: the Java client shows the message itself.
            0 => {
                let c = hybrid_protocol::text::Component::translatable(
                    "block.minecraft.spawn.not_valid",
                    Vec::new(),
                );
                let line = self.text(&c);
                self.send(id::TEXT, &bp::text_raw(&line));
            }
            E::WIN_GAME => self.java_win_game(),
            // `PLAY_ARROW_HIT_SOUND`: the ding of an arrow hitting another player.
            6 => self.own_sound("minecraft:entity.arrow.hit_player", 0.18, 0.45),
            // `PUFFER_FISH_STING` (Bedrock has no sting sound: the closest one).
            9 => self.own_sound("minecraft:entity.puffer_fish.sting", 1.0, 1.0),
            // `GUARDIAN_ELDER_EFFECT`: the elder guardian's curse in front of the camera.
            10 => {
                let own = self.own_runtime();
                self.send(
                    id::ACTOR_EVENT,
                    &bp::actor_event(own, actor_event::ELDER_GUARDIAN_CURSE, 0),
                );
            }
            // `IMMEDIATE_RESPAWN` (1: no death screen).
            11 => self.send(
                id::GAME_RULES_CHANGED,
                &bp::game_rule_changed("doimmediaterespawn", e.param > 0.5),
            ),
            _ => {}
        }
    }

    /// A Java sound event at the own player.
    fn own_sound(&mut self, java: &str, volume: f32, pitch: f32) {
        let Some(name) = crate::data::sound_name(java, self.version) else {
            return;
        };
        let Some(w) = &self.world else {
            return;
        };
        let at = f3(w.pos);
        self.send(
            id::PLAY_SOUND,
            &bp::play_sound(name, at, volume, pitch, self.version),
        );
    }

    /// `game_event` `WIN_GAME`: the end credits, after which the Java client asks to respawn.
    /// The 26.3 server sends it only while the credits are unseen, always with 0.
    fn java_win_game(&mut self) {
        let own = self.own_runtime();
        self.send(id::SHOW_CREDITS, &bp::show_credits(own, 0));
    }

    /// `position_tracking_db_client_request`: where a lodestone compass of the inventory points.
    pub(crate) fn tracking_request(&mut self, body: &[u8]) -> crate::io::Result<()> {
        let Some(handle) = bp::read_tracking_request(body)? else {
            return Ok(());
        };
        let target = self
            .inv
            .slots
            .iter()
            .chain(std::iter::once(&self.inv.cursor))
            .filter_map(|s| crate::items::lodestone_target(&s.stack))
            .find(|&(dim, pos)| crate::items::tracking_handle(dim, pos) == handle);
        self.send(
            id::POSITION_TRACKING_DB_BROADCAST,
            &bp::tracking_broadcast(handle, target),
        );
        Ok(())
    }

    /// `show_credits` from the client: status 1 when the credits ended or were skipped.
    pub(crate) fn credits_done(&mut self, body: &[u8]) -> crate::io::Result<()> {
        if bp::read_show_credits(body)? == 1 {
            self.java_send(&psb::ClientCommand {
                action: psb::ClientCommandAction::PerformRespawn,
            });
        }
        Ok(())
    }

    pub(crate) fn java_spawn_position(&mut self, s: &pcb::SetDefaultSpawnPosition) {
        let Some(w) = &self.world else {
            return;
        };
        let p = s.pos.pos;
        let dim = w.layout.dimension;
        self.send(
            id::SET_SPAWN_POSITION,
            &bp::set_spawn_position([p.x, p.y, p.z], dim),
        );
    }

    /// `respawn`: after death, or a new dimension.
    pub(crate) fn java_respawn(&mut self, r: &pcb::Respawn) {
        let dim_type = usize::try_from(r.spawn.dimension_type)
            .ok()
            .and_then(|i| self.dimension_types.get(i))
            .cloned()
            .unwrap_or_else(|| r.spawn.dimension.as_str().to_owned());
        let layout = super::super::layout_for(r.spawn.dimension.as_str(), &dim_type);
        self.reset_world(layout, r.spawn.game_mode, false);
        // Bedrock sends no `set_local_player_as_initialized` again: without this the server
        // ignores moves and inputs until its load timeout after a respawn.
        self.java_send(&psb::PlayerLoaded);
    }

    /// A new world on the Java side (respawn, dimension change or a server switch through a
    /// proxy): forget the entities, switch the Bedrock dimension when the position is known.
    pub(crate) fn reset_world(
        &mut self,
        layout: crate::chunk::Layout,
        mode: GameMode,
        switch: bool,
    ) {
        self.clear_heads();
        self.pistons.clear();
        self.predictions.clear();
        self.fuses.clear();
        self.combat_world_reset();
        let Some(w) = &mut self.world else {
            return;
        };
        let ids: Vec<i32> = w
            .entities
            .iter()
            .filter(|(_, e)| e.kind != Kind::PendingItem)
            .map(|(&id, _)| id)
            .collect();
        w.entities.clear();
        w.skins.retain(|u, _| w.listed.contains(u));
        w.rain_level = 0.0;
        w.thunder_level = 0.0;
        w.lecterns.clear();
        w.passengers.clear();
        w.vehicle = None;
        w.predicted_vehicle = None;
        w.merchant = None;
        let bosses: Vec<i64> = w.bosses.drain().map(|(_, b)| b.0).collect();
        let changed = w.layout.dimension != layout.dimension || switch;
        if changed {
            w.pending_dimension = Some((
                layout.dimension,
                switch && w.layout.dimension == layout.dimension,
            ));
        }
        w.layout = layout;
        let mode_changed = w.game_mode != mode;
        w.game_mode = mode;
        if w.dead || w.me.pose == entity::POSE_DYING {
            // The new Java player stands; Java does not send the default pose.
            w.me.pose = 0;
            w.sprinting = false;
        }
        w.dead = false;
        w.breaking = None;
        self.mining_reset(changed);
        self.equipment.clear();
        for e in ids {
            self.send(id::REMOVE_ACTOR, &bp::remove_actor(uid(e)));
        }
        for b in bosses {
            self.send(
                id::BOSS_EVENT,
                &bp::boss_event(b, 2, "", 0.0, 0, self.version),
            );
            self.send(id::REMOVE_ACTOR, &bp::remove_actor(b));
        }
        if mode_changed {
            self.send(
                id::SET_PLAYER_GAME_TYPE,
                &bp::set_player_game_type(super::super::bedrock_game_mode(mode)),
            );
            self.send_abilities();
        }
        self.send_own_box();
    }

    /// The dimension switch of [`Self::reset_world`], once the new position is known.
    pub(crate) fn finish_dimension_change(&mut self, target: [f64; 3]) {
        let Some(w) = &mut self.world else {
            return;
        };
        let Some((dim, same)) = w.pending_dimension.take() else {
            return;
        };
        let eye = f3([target[0], target[1] + EYE, target[2]]);
        let own = self.own_runtime();
        let dims = if same {
            // Bedrock drops its chunks only on a dimension change: pass through another one.
            [Some(i32::from(dim == 0)), Some(dim)]
        } else {
            [Some(dim), None]
        };
        for d in dims.into_iter().flatten() {
            self.send(id::CHANGE_DIMENSION, &bp::change_dimension(d, eye, false));
            // Since 1.19.50 the server acks the change; without it the client keeps the
            // loading screen up until its own timeout (the player stands in the portal).
            self.send(
                id::PLAYER_ACTION,
                &bp::player_action(own, action::DIMENSION_CHANGE_DONE),
            );
        }
        self.send(id::PLAY_STATUS, &bp::play_status(bp::status::PLAYER_SPAWN));
        self.send_own_box();
    }

    // ---- Java -> Bedrock: packets without a typed decoder -------------------------------
}
