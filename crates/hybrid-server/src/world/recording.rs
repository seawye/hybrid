//! Session recordings of the world (`debug.session-recording`).

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;
use hybrid_base::jcast;
use hybrid_data::names;

impl ServerWorld {
    /// What this world does for the running session at the start of its tick
    /// (`debug.session-recording`): copies its dimension into the snapshot (saved and written
    /// first) and captures its part of a checkpoint (#392), the chunks within the view distance
    /// of its recorded players, written in the background. The overworld also gives the
    /// session's state.
    pub(super) fn session_duties(&mut self, global: &Global) {
        if !global.diagnostics.session.is_on() {
            return;
        }
        let duties = global
            .diagnostics
            .session
            .duties(self.id(), self.dimension());
        let overworld = self.dimension() == names::dimension::OVERWORLD;
        if let Some(target) = duties.snapshot {
            self.save(true, false, true);
            // The saved data is written in the background: the copy needs it on disk.
            self.data.flush();
            let start = overworld.then(|| self.session_start(global));
            global.diagnostics.session.snapshot(
                self.level.chunks.info(),
                &target,
                start.as_ref(),
                global.world.level.writer().journal().map(AsRef::as_ref),
            );
        }
        let Some(part) = duties.checkpoint else {
            return;
        };
        let started = hybrid_platform::time::now();
        let radius = self.players.view_distance();
        let mut chunks = Vec::new();
        for &id in &part.players {
            let Some(entity) = self.level.entities.store.get(id) else {
                continue;
            };
            let pos = entity.pos();
            let (cx, cz) = (
                jcast::d2i(pos.x.floor()) >> 4,
                jcast::d2i(pos.z.floor()) >> 4,
            );
            for x in cx - radius..=cx + radius {
                for z in cz - radius..=cz + radius {
                    chunks.push(ChunkPos::new(x, z));
                }
            }
        }
        chunks.sort_unstable_by_key(|c| (c.x, c.z));
        chunks.dedup();
        let chunks = self.level.checkpoint(&chunks);
        let start = overworld.then(|| self.session_start(global));
        let capture = started.elapsed();
        global.diagnostics.session.checkpoint(
            part,
            self.level.chunks.info(),
            start.as_ref(),
            chunks,
            &self.level.entities,
            capture,
        );
    }

    /// The state of the world a session recording keeps besides its chunks.
    pub(super) fn session_start(&self, global: &Global) -> crate::session_recording::SessionStart {
        let day_time = global.world.level.clocks().overworld_ticks();
        let weather = &self.survival.weather;
        crate::session_recording::SessionStart {
            seed: self.level.chunks.info().seed,
            day_time,
            game_time: self.level.game_time(),
            weather: if weather.thunder_level > 0.0 {
                "thunder"
            } else if weather.rain_level > 0.0 {
                "rain"
            } else {
                "clear"
            },
            difficulty: match global.world.level.difficulty() {
                hybrid_game::survival::Difficulty::Peaceful => "peaceful",
                hybrid_game::survival::Difficulty::Easy => "easy",
                hybrid_game::survival::Difficulty::Normal => "normal",
                hybrid_game::survival::Difficulty::Hard => "hard",
            },
            settings: self.session_settings(global),
            packs: global.systems.packs.selected_sources(),
        }
    }

    /// What changes the simulation besides the chunks, as a session keeps it in `settings`: the
    /// view and simulation distance, the world spawn, the world border, the game rules that are
    /// not at their default, the enabled data packs and feature flags, and whether the server
    /// has operators (spawn protection only applies then).
    fn session_settings(&self, global: &Global) -> String {
        use hybrid_game::survival::{RULES, Rule};
        let (view, simulation) = global
            .world
            .dimensions
            .distances(self.id())
            .unwrap_or((0, 0));
        let spawn = global.world.level.spawn().map(|s| {
            serde_json::json!({"dimension": s.dimension, "pos": s.pos, "yaw": s.yaw, "pitch": s.pitch})
        });
        let rules = global.world.level.rules();
        let changed: serde_json::Map<String, serde_json::Value> = RULES
            .iter()
            .filter_map(|info| {
                let rule = Rule::by_name(info.name)?;
                let value = rules.get(rule);
                (value != info.default).then(|| {
                    (
                        info.name.to_owned(),
                        serde_json::Value::String(rule.serialize(value)),
                    )
                })
            })
            .collect();
        drop(rules);
        let border = &self.level.border;
        let packs = global.systems.packs.repository().selected().to_vec();
        serde_json::json!({
            "overworld_random_state": self.level.random_ref().state(),
            "entity_seed": self.level.seeds.parity().and_then(|_| self.level.seeds.parity_mut().resume_seed()),
            "view_distance": view,
            "simulation_distance": simulation,
            "spawn": spawn,
            "border": {"center": [border.center_x(), border.center_z()], "size": border.size()},
            "rules": changed,
            "packs": packs,
            "features": global.systems.packs.features,
            "operators": !global.roster.access.ops().is_empty(),
        })
        .to_string()
    }
}
