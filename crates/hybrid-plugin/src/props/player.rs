//! Generated from the ABI's definition of the player properties by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]

#[allow(unused_imports, reason = "only some properties take them")]
use hybrid_abi::{Uuid, Vec3};
use hybrid_abi::entities::prop;

use crate::player::PlayerMut;

crate::props::prop_methods! {
    impl PlayerMut;
    /// Players: food level, 0 to 20.
    get food: i64 = prop::PLAYER_FOOD;
    /// Sets [`food`](Self::food).
    set set_food: i64 = prop::PLAYER_FOOD;
    /// Players: saturation, 0 to the food level.
    get saturation: f64 = prop::PLAYER_SATURATION;
    /// Sets [`saturation`](Self::saturation).
    set set_saturation: f64 = prop::PLAYER_SATURATION;
    /// Players: exhaustion, 0 to 40.
    get exhaustion: f64 = prop::PLAYER_EXHAUSTION;
    /// Sets [`exhaustion`](Self::exhaustion).
    set set_exhaustion: f64 = prop::PLAYER_EXHAUSTION;
    /// Players: experience level.
    get xp_level: i64 = prop::PLAYER_XP_LEVEL;
    /// Sets [`xp_level`](Self::xp_level).
    set set_xp_level: i64 = prop::PLAYER_XP_LEVEL;
    /// Players: progress to the next level, 0 to 1.
    get xp_progress: f64 = prop::PLAYER_XP_PROGRESS;
    /// Sets [`xp_progress`](Self::xp_progress).
    set set_xp_progress: f64 = prop::PLAYER_XP_PROGRESS;
    /// Players: total experience points (read only).
    get xp_total: i64 = prop::PLAYER_XP_TOTAL;
    /// Players: game mode, one of `game_mode` (set: as `/gamemode`, with its event).
    get game_mode: i64 = prop::PLAYER_GAME_MODE;
    /// Sets [`game_mode`](Self::game_mode).
    set set_game_mode: i64 = prop::PLAYER_GAME_MODE;
    /// Players: flying now.
    get flying: bool = prop::PLAYER_FLYING;
    /// Sets [`flying`](Self::flying).
    set set_flying: bool = prop::PLAYER_FLYING;
    /// Players: may fly (a game mode change sets it again; taking it away ends the
    /// flight).
    get may_fly: bool = prop::PLAYER_MAY_FLY;
    /// Sets [`may_fly`](Self::may_fly).
    set set_may_fly: bool = prop::PLAYER_MAY_FLY;
    /// Players: flying speed, -1 to 1 (Vanilla's default 0.05).
    get fly_speed: f64 = prop::PLAYER_FLY_SPEED;
    /// Sets [`fly_speed`](Self::fly_speed).
    set set_fly_speed: f64 = prop::PLAYER_FLY_SPEED;
    /// Players: walking speed, -1 to 1 (Vanilla's default 0.1; set: the
    /// `movement_speed` base too).
    get walk_speed: f64 = prop::PLAYER_WALK_SPEED;
    /// Sets [`walk_speed`](Self::walk_speed).
    set set_walk_speed: f64 = prop::PLAYER_WALK_SPEED;
    /// Players: the selected hotbar slot, 0 to 8.
    get selected_slot: i64 = prop::PLAYER_SELECTED_SLOT;
    /// Sets [`selected_slot`](Self::selected_slot).
    set set_selected_slot: i64 = prop::PLAYER_SELECTED_SLOT;
    /// Players: ignored by the night skip: counts as sleeping while another player
    /// sleeps (not saved).
    get sleeping_ignored: bool = prop::PLAYER_SLEEPING_IGNORED;
    /// Sets [`sleeping_ignored`](Self::sleeping_ignored).
    set set_sleeping_ignored: bool = prop::PLAYER_SLEEPING_IGNORED;
    /// Players: an own time, only sent to the player (not saved). Set: an own time that
    /// runs on with the world's, this many ticks ahead (0: the world's time again).
    /// Get: the offset, 0 without one.
    get time: i64 = prop::PLAYER_TIME;
    /// Sets [`time`](Self::time).
    set set_time: i64 = prop::PLAYER_TIME;
    /// Players: set: an own time that stands still at the world's day start plus this
    /// many ticks. Get: whether the own time stands still.
    get time_fixed: bool = prop::PLAYER_TIME_FIXED;
    /// Sets [`time_fixed`](Self::time_fixed).
    set set_time_fixed: i64 = prop::PLAYER_TIME_FIXED;
    /// Players: an own weather, only sent to the player (not saved): 0 the world's, 1
    /// clear, 2 downfall.
    get weather: i64 = prop::PLAYER_WEATHER;
    /// Sets [`weather`](Self::weather).
    set set_weather: i64 = prop::PLAYER_WEATHER;
    /// Since 1.3. Players: ticks per heal while saturated with a full food bar (Vanilla's
    /// 10, not saved; a respawn starts over at it).
    get saturated_regen_rate: i64 = prop::PLAYER_SATURATED_REGEN_RATE;
    /// Sets [`saturated_regen_rate`](Self::saturated_regen_rate).
    set set_saturated_regen_rate: i64 = prop::PLAYER_SATURATED_REGEN_RATE;
    /// Since 1.3. Players: ticks per heal at a food level of 18 or more without
    /// saturation (Vanilla's 80, not saved).
    get unsaturated_regen_rate: i64 = prop::PLAYER_UNSATURATED_REGEN_RATE;
    /// Sets [`unsaturated_regen_rate`](Self::unsaturated_regen_rate).
    set set_unsaturated_regen_rate: i64 = prop::PLAYER_UNSATURATED_REGEN_RATE;
    /// Since 1.3. Players: ticks per starvation hit at food level 0 (Vanilla's 80, not
    /// saved).
    get starvation_rate: i64 = prop::PLAYER_STARVATION_RATE;
    /// Sets [`starvation_rate`](Self::starvation_rate).
    set set_starvation_rate: i64 = prop::PLAYER_STARVATION_RATE;
    /// Since 1.8. Players: ticks until the next experience orb (`takeXpDelay`).
    get exp_cooldown: i64 = prop::PLAYER_EXP_COOLDOWN;
    /// Sets [`exp_cooldown`](Self::exp_cooldown).
    set set_exp_cooldown: i64 = prop::PLAYER_EXP_COOLDOWN;
    /// Since 1.8. Players: milliseconds since the last action (`lastActionTime`, the
    /// `player-idle-timeout`); setting 0 resets it (`resetLastActionTime`).
    get idle_millis: i64 = prop::PLAYER_IDLE_MILLIS;
    /// Sets [`idle_millis`](Self::idle_millis).
    set set_idle_millis: i64 = prop::PLAYER_IDLE_MILLIS;
    /// Since 1.8. Players: connected through a transfer from another server; read only.
    get transferred: bool = prop::PLAYER_TRANSFERRED;
    /// Since 1.8. Players: the score on the death screen (`Player.getScore`, saved as
    /// `Score`).
    get death_score: i64 = prop::PLAYER_DEATH_SCORE;
    /// Sets [`death_score`](Self::death_score).
    set set_death_score: i64 = prop::PLAYER_DEATH_SCORE;
    /// Since 1.8. Players: Paper's `flyingFallDamage`, -1 not set (Vanilla), 0 false,
    /// 1 true: a player that may fly takes fall damage too (not saved).
    get flying_fall_damage: i64 = prop::PLAYER_FLYING_FALL_DAMAGE;
    /// Sets [`flying_fall_damage`](Self::flying_fall_damage).
    set set_flying_fall_damage: i64 = prop::PLAYER_FLYING_FALL_DAMAGE;
    /// Since 1.8. Players: an own view distance, 2 to 32, or -1 for the world's (not
    /// saved). Chunks are sent within it and the client's own distance; the world's
    /// view distance still bounds what is loaded.
    get view_distance: i64 = prop::PLAYER_VIEW_DISTANCE;
    /// Sets [`view_distance`](Self::view_distance).
    set set_view_distance: i64 = prop::PLAYER_VIEW_DISTANCE;
    /// Since 1.8. Players: an own simulation distance, 2 to 32, or -1 for the world's
    /// (not saved). The client learns it; the server simulates the world's.
    get simulation_distance: i64 = prop::PLAYER_SIMULATION_DISTANCE;
    /// Sets [`simulation_distance`](Self::simulation_distance).
    set set_simulation_distance: i64 = prop::PLAYER_SIMULATION_DISTANCE;
    /// Since 1.8. Players: the fishing hook of the player (`fishing`), a
    /// `value_tag::UUID` (nil: none); read only.
    get fishing: Option<Uuid> = prop::PLAYER_FISHING;
    /// Since 1.10. Players: whether the player counts for mob spawning, despawning and
    /// spawners (Paper's `affectsSpawning`, 1 unless a plugin set it). Not saved.
    get affects_spawning: bool = prop::PLAYER_AFFECTS_SPAWNING;
    /// Sets [`affects_spawning`](Self::affects_spawning).
    set set_affects_spawning: bool = prop::PLAYER_AFFECTS_SPAWNING;
    /// Since 1.11. Players: `enchantmentSeed`, the seed of the enchanting table offers.
    get enchantment_seed: i64 = prop::PLAYER_ENCHANTMENT_SEED;
    /// Sets [`enchantment_seed`](Self::enchantment_seed).
    set set_enchantment_seed: i64 = prop::PLAYER_ENCHANTMENT_SEED;
    /// Since 1.11. Players: `seenCredits`, whether the player saw the credits of the End.
    get seen_credits: bool = prop::PLAYER_SEEN_CREDITS;
    /// Sets [`seen_credits`](Self::seen_credits).
    set set_seen_credits: bool = prop::PLAYER_SEEN_CREDITS;
    /// Since 1.11. Players: the warning level of the warden spawn tracker (0 to 4).
    get warden_level: i64 = prop::PLAYER_WARDEN_LEVEL;
    /// Sets [`warden_level`](Self::warden_level).
    set set_warden_level: i64 = prop::PLAYER_WARDEN_LEVEL;
    /// Since 1.11. Players: the cooldown ticks of the warden spawn tracker.
    get warden_cooldown: i64 = prop::PLAYER_WARDEN_COOLDOWN;
    /// Sets [`warden_cooldown`](Self::warden_cooldown).
    set set_warden_cooldown: i64 = prop::PLAYER_WARDEN_COOLDOWN;
    /// Since 1.11. Players: the ticks since the last warning of the warden spawn tracker.
    get warden_since_warning: i64 = prop::PLAYER_WARDEN_SINCE_WARNING;
    /// Sets [`warden_since_warning`](Self::warden_since_warning).
    set set_warden_since_warning: i64 = prop::PLAYER_WARDEN_SINCE_WARNING;
    /// Since 1.22. Players: the entity a spectator player watches (`Camera`,
    /// `setSpectatorTarget`), a `value_tag::UUID` (nil: none, watching itself).
    get spectator_target: Option<Uuid> = prop::PLAYER_SPECTATOR_TARGET;
    /// Sets [`spectator_target`](Self::spectator_target).
    set set_spectator_target: Option<Uuid> = prop::PLAYER_SPECTATOR_TARGET;
}
