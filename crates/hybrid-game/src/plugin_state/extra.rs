//! More of the entity state Paper adds to Vanilla's (entities 1.8): why and where an entity
//! was added to its world (`getEntitySpawnReason`, `getOrigin`, saved under Paper's keys), a
//! fishing hook's wait times and lure angles (`FishHook.setMinWaitTime`, ...) and a player's own
//! settings (`setViewDistance`, `setFlyingFallDamage`, the transfer flag and the blocks a
//! plugin breaks for it). Only entities that have any keep an entry: a world without plugins
//! pays nothing.

use hybrid_base::random::RandomSource;
use hybrid_data::names;
use hybrid_world::entity::EntityId;

use crate::state::Entities;

/// Paper's saved key of [`SpawnInfo::reason`] (a Bukkit `SpawnReason` name).
pub const SPAWN_REASON_KEY: &str = "Paper.SpawnReason";
use crate::state::plugin_state::{ORIGIN_KEY, load_origin, save_origin};
use hybrid_nbt::{Compound, Tag};

pub use crate::state::plugin_state::extra::{HookMods, PaperPlayer, SpawnInfo};

/// The Bukkit names of the spawn reasons, by `spawn_reason` id (as the Bukkit layer maps them).
const REASON_NAMES: [&str; 20] = [
    "DEFAULT",
    "NATURAL",
    "CHUNK_GEN",
    "SPAWNER",
    "DEFAULT",
    "BREEDING",
    "DEFAULT",
    "JOCKEY",
    "RAID",
    "DEFAULT",
    "REINFORCEMENTS",
    "TRAP",
    "BUCKET",
    "SPAWNER_EGG",
    "COMMAND",
    "DISPENSE_EGG",
    "PATROL",
    "TRIAL_SPAWNER",
    "DEFAULT",
    "CUSTOM",
];

/// The Bukkit name of a spawn reason.
pub fn reason_name(reason: u8) -> &'static str {
    REASON_NAMES
        .get(usize::from(reason))
        .copied()
        .unwrap_or("DEFAULT")
}

/// The spawn reason of a Bukkit name that maps back to one id (`None` for the others, which
/// stay with the entity's foreign keys as they are).
fn reason_of(name: &str) -> Option<u8> {
    let i = REASON_NAMES.iter().position(|n| *n == name)?;
    let unique = REASON_NAMES.iter().filter(|n| **n == name).count() == 1;
    (unique || name == "DEFAULT")
        .then(|| u8::try_from(i).ok())
        .flatten()
}

impl Default for HookMods {
    fn default() -> Self {
        HookMods {
            min_wait: 100,
            max_wait: 600,
            min_angle: 0.0,
            max_angle: 360.0,
            apply_lure: true,
            min_lure_time: 20,
            max_lure_time: 80,
            max_distance: 32.0,
            rain: true,
            sky: true,
        }
    }
}

impl HookMods {
    /// `Mth.nextFloat(random, minLureAngle, maxLureAngle)` (Vanilla: 0 to 360).
    pub fn fish_angle(&self, r: &mut impl RandomSource) -> f32 {
        if self.min_angle >= self.max_angle {
            self.min_angle
        } else {
            r.next_float() * (self.max_angle - self.min_angle) + self.min_angle
        }
    }

    /// `Mth.nextInt(random, minLureTime, maxLureTime)` (Vanilla: 20 to 80).
    pub fn bite_time(&self, r: &mut impl RandomSource) -> i32 {
        hybrid_base::random::mth_next_int(r, self.min_lure_time, self.max_lure_time)
    }

    /// The lure countdown: `Mth.nextInt(random, minWaitTime, maxWaitTime)` (Vanilla: 100 to
    /// 600), shortened by the lure as [`HookMods::lured_time`].
    pub fn wait_time(&self, r: &mut impl RandomSource, lure_speed: i32) -> i32 {
        self.lured_time(
            hybrid_base::random::mth_next_int(r, self.min_wait, self.max_wait),
            lure_speed,
        )
    }

    /// The lure countdown of a roll `rolled` within the wait times and the hook's lure speed
    /// (Paper: the lure shortens it unless it would end the wait at once).
    pub fn lured_time(&self, rolled: i32, lure_speed: i32) -> i32 {
        if !self.apply_lure {
            rolled
        } else if lure_speed >= self.max_wait {
            1
        } else {
            rolled - lure_speed
        }
    }
}

impl PaperPlayer {
    /// The view distance chunks are sent with: the client's, within the player's own and the
    /// world's `server` distance.
    pub fn view_distance(&self, client: &crate::player::ClientInformation, server: i32) -> i32 {
        let own = self
            .view_distance
            .map_or(server, |d| i32::from(d).min(server));
        crate::player::effective_view_distance(client, own)
    }

    /// Whether flying (or being able to) keeps the player from fall damage, as in Vanilla.
    pub fn flying_spares_falls(&self) -> bool {
        self.flying_fall_damage != Some(true)
    }
}

pub use crate::state::plugin_state::default_gravity;
/// `getAirDrag` of a type that is no living entity.
pub fn default_air_drag(kind: hybrid_data::entity::EntityTypeId) -> f32 {
    match kind.name() {
        names::entity_type::LLAMA_SPIT
        | names::entity_type::SNOWBALL
        | names::entity_type::ICE_BALL
        | names::entity_type::EGG
        | names::entity_type::ENDER_PEARL
        | names::entity_type::EXPERIENCE_BOTTLE
        | names::entity_type::SPLASH_POTION
        | names::entity_type::LINGERING_POTION
        | names::entity_type::ARROW
        | names::entity_type::SPECTRAL_ARROW
        | names::entity_type::TRIDENT => 0.99,
        name if name.ends_with("minecart") => 0.95,
        name if name.ends_with("boat") || name.ends_with("raft") => 1.0,
        _ => 0.98,
    }
}

/// `LivingEntity.getAirDrag`: 0.91 for the mobs that move alike in all directions in the air
/// (`omnidirectionalAirMover`), 0.98 for the others, with the `air_drag_modifier`.
pub fn living_air_drag(mob: Option<&crate::state::MobData>, modifier: f32) -> f32 {
    let omni = mob.is_some_and(crate::mob::living::travel::omnidirectional_air_mover);
    crate::mob::living::travel::modified_friction(if omni { 0.91 } else { 0.98 }, modifier)
}

impl Entities {
    /// Records why and where `id` was added while plugins are loaded (Paper's spawn reason and
    /// origin); no-op without plugins.
    pub(crate) fn record_spawn(&mut self, id: EntityId, reason: u32) {
        if !self.has_hooks() {
            return;
        }
        let Some(e) = self.store.get(id) else {
            return;
        };
        if e.kind() == hybrid_data::entity::ids::PLAYER {
            return;
        }
        let origin = Some(e.pos());
        let reason = u8::try_from(reason).unwrap_or(0);
        if let Some(kinds) = self.kinds_of_mut(id) {
            kinds.spawn_info.insert(id, SpawnInfo { reason, origin });
        }
    }

    /// Paper's origin of a player that joins while plugins are loaded: where it joined first.
    pub fn record_player_origin(&mut self, id: EntityId) {
        if !self.has_hooks() {
            return;
        }
        let Some(pos) = self.store.get(id).map(|e| e.pos()) else {
            return;
        };
        if let Some(p) = self.player_mut(id)
            && p.survival.origin.is_none()
        {
            p.survival.origin = Some(pos);
        }
    }

    /// Why and where an entity was added, when known.
    pub fn spawn_info(&self, id: EntityId) -> Option<SpawnInfo> {
        if self.kinds.spawn_info.is_empty() {
            return None;
        }
        self.kinds_of(id)?.spawn_info.get(&id).copied()
    }

    /// Writes Paper's keys of the spawn info of `id` to its saved data.
    pub(crate) fn save_spawn_info(&self, id: EntityId, out: &mut Compound) {
        let Some(info) = self.spawn_info(id) else {
            return;
        };
        out.insert(
            SPAWN_REASON_KEY,
            Tag::String(reason_name(info.reason).into()),
        );
        save_origin(info.origin, out);
    }

    /// Takes Paper's spawn keys out of the foreign keys an entity was loaded with (those whose
    /// reason maps to one of ours; the others stay as they are).
    pub(crate) fn load_spawn_info(&mut self, id: EntityId, foreign: &mut Compound) {
        let reason = match foreign.get(SPAWN_REASON_KEY) {
            Some(Tag::String(name)) => reason_of(name),
            _ => None,
        };
        let Some(reason) = reason else {
            return;
        };
        let origin = load_origin(foreign);
        foreign.remove(SPAWN_REASON_KEY);
        if origin.is_some() {
            foreign.remove(ORIGIN_KEY);
        }
        if let Some(kinds) = self.kinds_of_mut(id) {
            kinds.spawn_info.insert(id, SpawnInfo { reason, origin });
        }
    }

    /// Whether a plugin set `noPhysics` on the entity.
    #[inline]
    pub fn no_physics(&self, id: EntityId) -> bool {
        self.paper(id).is_some_and(|p| p.no_physics)
    }

    /// `Player.tick`'s `noPhysics = isSpectator()`: a plugin's `noPhysics` on a player lasts
    /// until the player's next tick.
    pub fn reset_players_no_physics(&mut self) {
        if self.paper_empty() {
            return;
        }
        let set: Vec<EntityId> = self
            .all_players()
            .map(|(id, _)| id)
            .filter(|&id| self.no_physics(id))
            .collect();
        for id in set {
            self.change_paper(id, |s| s.no_physics = false);
        }
    }

    /// Whether a plugin set the riptide flag of the entity.
    #[inline]
    pub fn plugin_riptide(&self, id: EntityId) -> bool {
        self.paper(id).is_some_and(|p| p.riptide)
    }

    /// A fishing hook's wait times and lure angles.
    #[inline]
    pub fn hook_mods(&self, id: EntityId) -> HookMods {
        self.paper(id).map(|p| p.hook).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reason_names_round_trip() {
        for id in 0..20u8 {
            let name = reason_name(id);
            match reason_of(name) {
                Some(back) if name != "DEFAULT" => assert_eq!(back, id),
                Some(back) => assert_eq!(back, 0),
                None => panic!("{name} does not map back"),
            }
        }
        assert_eq!(reason_of("INFECTION"), None);
    }

    #[test]
    fn lure_shortens_the_wait_as_paper() {
        let m = HookMods::default();
        assert_eq!(m.lured_time(300, 100), 200);
        assert_eq!(m.lured_time(300, 600), 1);
        let off = HookMods {
            apply_lure: false,
            ..HookMods::default()
        };
        assert_eq!(off.lured_time(300, 100), 300);
    }
}
