//! Survival gameplay: health, damage, hunger, air, fire, death, experience, world clocks,
//! weather and game rules (Vanilla 26.3).
//!
//! The per-player logic works on the entity's core columns and its [`PlayerData`]; what it sends
//! to other players goes into an [`Effect`] list that the world flushes after the player loop
//! (viewers are looked up through the section index, so a broadcast never scans all players).
//!
//! [`PlayerData`]: crate::state::PlayerData

pub(crate) use crate::contact_blocks as blocks;
pub(crate) mod combat;
pub(crate) use crate::state::damage;
pub(crate) use crate::state::survival::clock;
pub(crate) mod food;
pub(crate) use crate::contact_inside as inside;
pub(crate) mod player;
pub(crate) mod respawn;
pub(crate) use crate::rules;
pub(crate) mod shoulder;
pub(crate) mod sleep;
pub(crate) use crate::state::survival::weather;

pub use blocks::{BlockAccess, BlockFacts};
pub use clock::{Clock, Clocks, MoveResult, TimeMarker, TimelineInfo};
pub use combat::{CombatEntry, CombatTracker, FallLocation, SourceNames, fall_location};
pub use damage::{
    DamageSource, DamageType, DamageTypes, DeathMessageType, Effects, RemoteCause, Scaling, tag,
};
pub use food::MAX_FOOD;
pub use player::client_travel::{note_vehicle_movement, server_step_solids};
pub use player::velocity::{dying_velocity, velocity_events};
pub use player::{
    AheadWorld, Env, KillCredit, LendSpares, MAX_AIR, PlayerAhead, PlayerHurt, PlayerLend,
    PlayerTime, RespawnConfig, Survival, TickResult, apply_moves, base_tick_after_portal,
    do_tick_ai, do_tick_base, do_tick_end, event_world, forget_last_hurt_by_mob, kill_credit,
    kill_credit_at, kill_credit_name, lend_player, main_hand_changed, start_swing, tick_entity,
    with_player,
};
pub use respawn::{
    find_respawn, find_respawn_and_use_spawn_block, find_spawn, respawn_block,
    respawn_chunks_loaded, spawn_pos_in_chunk, use_anchor_charge,
};
pub use rules::{Difficulty, GameRules, RULES, Rule, RuleType};
pub use sleep::{
    plugin_sleep, run_block_uses, skip_night, stop_sleep_in_bed, tick_players,
    update_sleeping_player_list,
};
pub use weather::event::{
    IMMEDIATE_RESPAWN, LIMITED_CRAFTING, RAIN_LEVEL_CHANGE, START_RAINING, STOP_RAINING,
    THUNDER_LEVEL_CHANGE,
};
pub use weather::{
    LevelWeather, RAIN_DELAY, RAIN_DURATION, THUNDER_DURATION, WeatherData, WeatherPacket,
    sample as weather_sample,
};

pub use crate::output::{Effect, game_event};
pub use crate::output::{play_sound, play_sound_event, sound_event, sound_seed};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{SoundEntity, SoundSource};
use hybrid_world::entity::EntityId;

/// `Level.playSound(except, sourceEntity, sound, source, volume, pitch)`: a sound that follows
/// the entity on the client (`ClientboundSoundEntityPacket`), heard around the entity's position
/// like [`play_sound`].
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn play_entity_sound(
    seeds: &crate::seeds::Seeds,
    out: &mut Vec<Effect>,
    ents: &crate::state::Entities,
    except: Option<EntityId>,
    entity: EntityId,
    sound: &str,
    source: SoundSource,
    volume: f32,
    pitch: f32,
) {
    let Some((pos, entity_id)) = ents.store.get(entity).map(|e| (e.pos(), e.network_id().0)) else {
        return;
    };
    let packet = SharedPacket::of(&SoundEntity {
        sound: sound_event(sound),
        source,
        entity_id,
        volume,
        pitch,
        seed: sound_seed(seeds),
    });
    out.push(Effect::Nearby {
        pos,
        range: f64::from(if volume > 1.0 { 16.0 * volume } else { 16.0 }),
        except,
        packet,
    });
}
