//! Pieces of `Raid.tick` (`Raid::tick_raid`): the wave cooldown, the wave spawns, the victory
//! and the celebration.

use crate::hooks::codes::raid_stop_reason;
use hybrid_protocol::text::Component;

use super::{HERO_DURATION, MAX_CELEBRATION_TICKS, Raid, RaidStatus, RaidTick, raid_name};
use crate::effect::{EffectInstance, MobEffect};
use crate::output::Effect;
use crate::raid::snapshot::RaidSnapshot;
use crate::state::Level;

impl Raid {
    /// The wave cooldown of `Raid.tick` (no raider alive, more waves to come): whether the
    /// tick ends here.
    #[inline]
    pub(super) fn tick_wave_cooldown(
        &mut self,
        level: &Level,
        valid: &RaidSnapshot,
        out: &mut Vec<Effect>,
    ) -> bool {
        if self.raid_cooldown_ticks <= 0 {
            if self.raid_cooldown_ticks == 0 && self.groups_spawned > 0 {
                self.raid_cooldown_ticks = 300;
                self.bar.set_name(raid_name(), out);
                return true;
            }
        } else {
            let cached = self.wave_spawn_pos.is_some();
            let mut find = !cached && self.raid_cooldown_ticks % 5 == 0;
            if let Some(p) = self.wave_spawn_pos
                && !level.chunks.in_entity_ticking_range(p.chunk())
            {
                find = true;
            }
            if find {
                self.wave_spawn_pos = self.find_random_spawn_pos(level, 8);
            }
            if self.raid_cooldown_ticks == 300 || self.raid_cooldown_ticks % 20 == 0 {
                self.update_players(level, valid, out);
            }
            self.raid_cooldown_ticks -= 1;
            #[allow(clippy::cast_precision_loss, reason = "Java's primitive cast")]
            let progress = ((300 - self.raid_cooldown_ticks) as f32 / 300.0).clamp(0.0, 1.0);
            self.bar.set_progress(progress, out);
        }
        false
    }

    /// The wave spawn loop of `Raid.tick` (`while (this.shouldSpawnGroup())`).
    #[inline]
    pub(super) fn tick_spawn_groups(
        &mut self,
        level: &mut Level,
        raid_id: i32,
        cx: &mut RaidTick<'_>,
    ) {
        let mut sound_played = false;
        let mut attempt = 0;
        while self.should_spawn_group() {
            let pos = match self.wave_spawn_pos {
                Some(p) => Some(p),
                None => self.find_random_spawn_pos(level, 20),
            };
            if let Some(pos) = pos {
                self.started = true;
                self.spawn_group(level, raid_id, pos, cx);
                if !sound_played {
                    self.play_horn(level, pos, cx.out);
                    sound_played = true;
                }
            } else {
                attempt += 1;
            }
            if attempt > 5 {
                let reason = raid_stop_reason::UNSPAWNABLE;
                self.stop_because(&level.entities, raid_id, reason, cx.out);
                break;
            }
        }
    }

    /// The victory of `Raid.tick`: the raid is won and its heroes get Hero of the Village.
    #[inline]
    pub(super) fn tick_victory(&mut self, level: &mut Level, raid_id: i32) {
        let level_data = level.game_data_arc().cloned();
        self.status = RaidStatus::Victory;
        self.finish_event(&level.entities, raid_id);
        for &hero in &self.heroes {
            let Some(&pid) = level.entities.players_by_uuid.get(&hero) else {
                continue;
            };
            let spectator = level
                .entities
                .player(pid)
                .is_some_and(|p| p.game_mode == hybrid_config::GameMode::Spectator);
            if spectator {
                continue;
            }
            crate::effect::living::add_detached(
                level_data.as_deref(),
                &mut level.entities,
                pid,
                EffectInstance::with_flags(
                    MobEffect::HERO_OF_THE_VILLAGE,
                    HERO_DURATION,
                    self.raid_omen_level - 1,
                    false,
                    false,
                    true,
                ),
            );
            if let Some(p) = level.entities.player_mut(pid) {
                p.stats.award(crate::stats::custom::RAID_WIN, 1);
                p.advancements.trigger_player(
                    crate::state::advancements::trigger::TriggerKind::HERO_OF_THE_VILLAGE,
                );
            }
        }
    }

    /// The celebration of `Raid.tick` once the raid is over (`isOver()`).
    #[inline]
    pub(super) fn tick_celebration(
        &mut self,
        level: &Level,
        raid_id: i32,
        valid: &RaidSnapshot,
        out: &mut Vec<Effect>,
    ) {
        self.celebration_ticks += 1;
        if self.celebration_ticks >= MAX_CELEBRATION_TICKS {
            self.stop_because(&level.entities, raid_id, raid_stop_reason::FINISHED, out);
            return;
        }
        if self.celebration_ticks % 20 == 0 {
            self.update_players(level, valid, out);
            self.bar.set_visible(true, out);
            if self.is_victory() {
                self.bar.set_progress(0.0, out);
                self.bar.set_name(
                    Component::translatable("event.minecraft.raid.victory.full", Vec::new()),
                    out,
                );
            } else {
                self.bar.set_name(
                    Component::translatable("event.minecraft.raid.defeat.full", Vec::new()),
                    out,
                );
            }
        }
    }
}
