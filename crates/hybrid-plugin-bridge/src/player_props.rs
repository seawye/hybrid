//! Player properties and the shared helpers of entity functions: each works like the Vanilla
//! command that does the same (`/gamemode`, `/xp`, `/effect`) without its feedback.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use super::ReadWorld;
use std::ops::RangeInclusive;

use hybrid_abi::entities::prop;
use hybrid_abi::{game_mode, status};
use hybrid_base::Vec3;
use hybrid_config::GameMode;
use hybrid_game::entities::Entities;
use hybrid_game::survival::MAX_AIR;
use hybrid_world::entity::EntityId;

use super::PluginWorld;
use hybrid_command_exec::exec;
use hybrid_command_exec::{CommandSource, Env, SourceKind};

type Result<T> = std::result::Result<T, i32>;

/// `FoodData`'s exhaustion cap.
const MAX_EXHAUSTION: f32 = 40.0;

/// A player or another entity of this world by UUID.
pub(super) fn any_entity(entities: &Entities, uuid: u128) -> Result<EntityId> {
    entities.store.by_uuid(uuid).ok_or(status::NOT_FOUND)
}

/// A player of this world by UUID.
fn player_id(entities: &Entities, uuid: u128) -> Result<EntityId> {
    entities.player_by_uuid(uuid).ok_or(status::NOT_FOUND)
}

/// A position with finite coordinates.
pub(super) fn position([x, y, z]: [f64; 3]) -> Result<Vec3> {
    if x.is_finite() && y.is_finite() && z.is_finite() {
        Ok(Vec3::new(x, y, z))
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

/// A whole number within `range`.
pub(super) fn whole(value: f64, range: RangeInclusive<i32>) -> Result<i32> {
    let inside = value >= f64::from(*range.start()) && value <= f64::from(*range.end());
    if value.fract() == 0.0 && inside {
        Ok(value as i32)
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

/// A float within `range`.
pub(super) fn float(value: f64, range: RangeInclusive<f32>) -> Result<f32> {
    let value = value as f32;
    if range.contains(&value) {
        Ok(value)
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

/// The command environment of the plugin's world, with the parts of `w.1`.
pub(super) fn env<'a>(
    w: &'a mut PluginWorld<'_>,
    global: &'a hybrid_command_exec::Parts<'a>,
) -> Env<'a> {
    let world = w.0.id();
    let (level, frame) = w.0.level_and_frame();
    Env {
        frame,
        world,
        level,
        global,
        others: hybrid_command_exec::OtherLevels::none(),
    }
}

/// A silent source of the server at `pos` in the plugin's world, for the command code that
/// needs one.
pub(super) fn server_source(w: &PluginWorld<'_>, pos: Vec3) -> CommandSource {
    let mut source = CommandSource::new(
        w.0.plugin_frame(),
        SourceKind::Server,
        4,
        w.0.id(),
        pos,
        (0.0, 0.0),
        None,
    );
    source.silent = true;
    source
}

pub(super) fn player_get(w: &impl ReadWorld, player: u128, key: u32) -> Result<f64> {
    let (s, mode, selected, flying) = if let Some(lent) = w.lent_attributes(player) {
        (
            lent.survival,
            lent.game_mode,
            lent.selected,
            lent.connection.flying,
        )
    } else {
        let entities = w.entities()?;
        let p = entities
            .player(player_id(entities, player)?)
            .ok_or(status::NOT_FOUND)?;
        (
            &p.survival,
            p.game_mode,
            p.inventory.selected,
            p.survival.flying,
        )
    };
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    Ok(match key {
        prop::HEALTH => f64::from(s.health),
        prop::MAX_HEALTH => f64::from(s.max_health()),
        prop::PLAYER_FOOD => f64::from(s.food.food_level),
        prop::PLAYER_SATURATION => f64::from(s.food.saturation),
        prop::PLAYER_EXHAUSTION => f64::from(s.food.exhaustion),
        prop::PLAYER_XP_LEVEL => f64::from(s.xp.level),
        prop::PLAYER_XP_PROGRESS => f64::from(s.xp.progress),
        prop::PLAYER_XP_TOTAL => f64::from(s.xp.total),
        prop::PLAYER_GAME_MODE => f64::from(super::plugin_game_mode(mode)),
        prop::PLAYER_FLYING => flag(flying),
        prop::PLAYER_MAY_FLY => flag(s.abilities.mayfly),
        prop::PLAYER_FLY_SPEED => f64::from(s.abilities.flying_speed),
        prop::PLAYER_WALK_SPEED => f64::from(s.abilities.walking_speed),
        prop::PLAYER_SELECTED_SLOT => f64::from(u32::try_from(selected).unwrap_or(0)),
        prop::AIR => f64::from(s.air),
        prop::FIRE_TICKS => f64::from(s.fire_ticks),
        prop::PLAYER_SLEEPING_IGNORED => flag(s.sleeping_ignored),
        prop::PLAYER_TIME => s.own_time.map_or(0.0, |t| t.offset as f64),
        prop::PLAYER_TIME_FIXED => flag(s.own_time.is_some_and(|t| !t.relative)),
        prop::NO_DAMAGE_TICKS => f64::from(s.damage_cooldown),
        prop::PLAYER_WEATHER => match s.own_weather {
            None => 0.0,
            Some(false) => 1.0,
            Some(true) => 2.0,
        },
        _ => return Err(status::INVALID_ARGUMENT),
    })
}

/// A player's own time (`PLAYER_TIME`, `PLAYER_TIME_FIXED`): only it gets the changed clock.
fn set_player_time(
    w: &mut PluginWorld<'_>,
    id: EntityId,
    relative: bool,
    value: f64,
) -> Result<()> {
    if value.fract() != 0.0 || !value.is_finite() || value.abs() > 9.0e15 {
        return Err(status::INVALID_ARGUMENT);
    }
    let offset = value as i64;
    let time = (!relative || offset != 0)
        .then_some(hybrid_game::survival::PlayerTime { offset, relative });
    let uuid =
        w.0.entities()
            .store
            .get(id)
            .ok_or(status::NOT_FOUND)?
            .uuid();
    if let Some(p) = w.0.entities_mut().player_mut(id) {
        p.survival.own_time = time;
    }
    let global = w.1;
    if let Some((sink, world)) = global
        .parts()
        .roster
        .players
        .set_own_time(crate::player_list::Uuid(uuid), time)
    {
        sink.send(&global.time_for(uuid, world));
    }
    Ok(())
}

/// A player's own weather (`PLAYER_WEATHER`): only it gets the weather; back to the world's,
/// it gets the world's weather again.
fn set_player_weather(w: &mut PluginWorld<'_>, id: EntityId, value: f64) -> Result<()> {
    let weather = match whole(value, 0..=2)? {
        0 => None,
        1 => Some(false),
        _ => Some(true),
    };
    let uuid =
        w.0.entities()
            .store
            .get(id)
            .ok_or(status::NOT_FOUND)?
            .uuid();
    if let Some(p) = w.0.entities_mut().player_mut(id) {
        p.survival.own_weather = weather;
    }
    let global = w.1;
    if let Some((sink, _)) = global
        .parts()
        .roster
        .players
        .set_own_weather(crate::player_list::Uuid(uuid), weather)
    {
        let packets = match weather {
            Some(downfall) => w.1.own_weather(downfall),
            None if w.0.join_weather().is_empty() => w.1.own_weather(false),
            None => w.0.join_weather(),
        };
        for packet in &packets {
            sink.send(packet);
        }
    }
    Ok(())
}

/// Sets a player property. Health 0 kills as `/kill` does (Vanilla's `setHealth(0)` would
/// leave the player dying without `die`); the client learns health, food and experience
/// with the player's next tick as in Vanilla.
pub(super) fn player_set(
    w: &mut PluginWorld<'_>,
    player: u128,
    key: u32,
    value: f64,
) -> Result<()> {
    let id = player_id(w.0.entities(), player)?;
    match key {
        prop::PLAYER_GAME_MODE => return set_game_mode(w, id, value),
        prop::PLAYER_TIME => return set_player_time(w, id, true, value),
        prop::PLAYER_TIME_FIXED => return set_player_time(w, id, false, value),
        prop::PLAYER_WEATHER => return set_player_weather(w, id, value),
        prop::HEALTH if value == 0.0 => {
            // CraftBukkit: `die(generic)` at once, no damage (Paper's death event without one).
            let dimension = w.0.dimension().to_owned();
            w.1.player_die(w.0.level_mut(), &dimension, id);
            return Ok(());
        }
        prop::MAX_HEALTH => return Err(status::INVALID_ARGUMENT),
        _ => {}
    }
    set_live_player(w.0.entities_mut(), id, key, value)
}

/// Whether [`set_live_player`] sets the property from the player's own data; the others need
/// its whole world (game mode, time, weather, death) or are entity properties.
pub(super) fn live_player_key(key: u32) -> bool {
    matches!(
        key,
        prop::HEALTH
            | prop::PLAYER_FOOD
            | prop::PLAYER_SATURATION
            | prop::PLAYER_EXHAUSTION
            | prop::PLAYER_XP_LEVEL
            | prop::PLAYER_XP_PROGRESS
            | prop::PLAYER_XP_TOTAL
            | prop::PLAYER_FLYING
            | prop::PLAYER_MAY_FLY
            | prop::PLAYER_FLY_SPEED
            | prop::PLAYER_WALK_SPEED
            | prop::PLAYER_SELECTED_SLOT
            | prop::AIR
            | prop::FIRE_TICKS
            | prop::PLAYER_SLEEPING_IGNORED
            | prop::NO_DAMAGE_TICKS
    )
}

pub(super) fn set_live_player(
    entities: &mut Entities,
    id: EntityId,
    key: u32,
    value: f64,
) -> Result<()> {
    let p = entities.player_mut(id).ok_or(status::NOT_FOUND)?;
    let s = &mut p.survival;
    // Whether the synched entity data (health, air) changed.
    let mut data_changed = false;
    match key {
        prop::HEALTH
        | prop::PLAYER_FOOD
        | prop::PLAYER_SATURATION
        | prop::PLAYER_EXHAUSTION
        | prop::PLAYER_XP_LEVEL
        | prop::PLAYER_XP_PROGRESS
        | prop::PLAYER_XP_TOTAL => {
            data_changed = set_survival(s, key, value)?;
        }
        prop::PLAYER_FLYING | prop::PLAYER_MAY_FLY => {
            if let Some((mayfly, flying)) = flight_change(key, value, s.abilities.mayfly, s.flying)?
            {
                s.abilities.mayfly = mayfly;
                s.flying = flying;
                hybrid_game::player::send_abilities(p.connection.sink.as_ref(), s);
            }
        }
        prop::PLAYER_FLY_SPEED => {
            s.abilities.flying_speed = float(value, -1.0..=1.0)?;
            hybrid_game::player::send_abilities(p.connection.sink.as_ref(), s);
        }
        prop::PLAYER_WALK_SPEED => {
            // CraftBukkit's `setWalkSpeed`: the walking speed is the movement speed base too.
            let speed = float(value, -1.0..=1.0)?;
            s.abilities.walking_speed = speed;
            hybrid_game::player::send_abilities(p.connection.sink.as_ref(), s);
            return hybrid_game::effect::attribute_map::set_base(
                entities,
                id,
                hybrid_game::effect::attribute::Attribute::MOVEMENT_SPEED,
                f64::from(speed),
                false,
            )
            .map_err(|_| status::ERROR);
        }
        prop::PLAYER_SELECTED_SLOT => {
            let slot = whole(value, 0..=8)?;
            p.inventory.selected = usize::try_from(slot).map_err(|_| status::INVALID_ARGUMENT)?;
            p.connection
                .sink
                .send(&hybrid_protocol::packets::play::clientbound::SetHeldSlot { slot });
        }
        prop::AIR => {
            s.air = whole(value, i32::MIN..=s.max_air.unwrap_or(MAX_AIR).max(MAX_AIR))?;
            data_changed = true;
        }
        prop::FIRE_TICKS => s.set_fire_ticks(whole(value, i32::MIN..=i32::MAX)?),
        prop::PLAYER_SLEEPING_IGNORED => s.sleeping_ignored = whole(value, 0..=1)? == 1,
        prop::NO_DAMAGE_TICKS => s.damage_cooldown = whole(value, i32::MIN..=i32::MAX)?,
        _ => return Err(status::INVALID_ARGUMENT),
    }
    if data_changed && let Some(mut entity) = entities.store.get_mut(id) {
        entity.mark_data_dirty();
    }
    Ok(())
}

/// Updates shared by whole-world and synchronous play callbacks. Returns whether the
/// entity tracker must send updated metadata. Death needs the whole player's death path.
/// Whether [`set_survival`] sets `key`.
pub(super) fn survival_key(key: u32) -> bool {
    matches!(
        key,
        prop::HEALTH
            | prop::PLAYER_FOOD
            | prop::PLAYER_SATURATION
            | prop::PLAYER_EXHAUSTION
            | prop::PLAYER_XP_LEVEL
            | prop::PLAYER_XP_PROGRESS
            | prop::PLAYER_XP_TOTAL
            | prop::PLAYER_DEATH_SCORE
            | prop::PLAYER_EXP_COOLDOWN
    )
}

pub(super) fn set_survival(
    s: &mut hybrid_game::survival::Survival,
    key: u32,
    value: f64,
) -> Result<bool> {
    match key {
        prop::HEALTH if value == 0.0 => return Err(status::WRONG_OWNER),
        prop::HEALTH => {
            s.health = float(value, 0.0..=s.max_health())?;
            return Ok(true);
        }
        prop::PLAYER_FOOD => {
            s.food.food_level = whole(value, 0..=hybrid_game::survival::MAX_FOOD)?;
        }
        prop::PLAYER_SATURATION => {
            // `FoodData.setSaturation`'s cap is the food level.
            let max = s.food.food_level as f32;
            s.food.saturation = float(value, 0.0..=max)?;
        }
        prop::PLAYER_EXHAUSTION => s.food.exhaustion = float(value, 0.0..=MAX_EXHAUSTION)?,
        prop::PLAYER_XP_LEVEL => {
            s.xp.level = whole(value, 0..=i32::MAX)?;
            s.resend_experience();
        }
        prop::PLAYER_XP_PROGRESS => {
            s.xp.progress = float(value, 0.0..=1.0)?;
            s.resend_experience();
        }
        // CraftBukkit's `setTotalExperience`: the total alone (the score on the death screen).
        prop::PLAYER_XP_TOTAL => s.xp.total = whole(value, 0..=i32::MAX)?,
        prop::PLAYER_DEATH_SCORE => s.score = whole(value, i32::MIN..=i32::MAX)?,
        prop::PLAYER_EXP_COOLDOWN => s.take_xp_delay = whole(value, 0..=i32::MAX)?,
        _ => return Err(status::WRONG_OWNER),
    }
    Ok(false)
}

fn game_mode_of(value: f64) -> Result<GameMode> {
    Ok(match u32::try_from(whole(value, 0..=3)?) {
        Ok(game_mode::SURVIVAL) => GameMode::Survival,
        Ok(game_mode::CREATIVE) => GameMode::Creative,
        Ok(game_mode::ADVENTURE) => GameMode::Adventure,
        Ok(game_mode::SPECTATOR) => GameMode::Spectator,
        _ => return Err(status::INVALID_ARGUMENT),
    })
}

/// `CraftPlayer.setAllowFlight` always updates abilities and revoking it lands the
/// player. `setFlying` only sends a packet when the state actually changed.
fn flight_change(key: u32, value: f64, mayfly: bool, flying: bool) -> Result<Option<(bool, bool)>> {
    let on = whole(value, 0..=1)? == 1;
    match key {
        prop::PLAYER_MAY_FLY => Ok(Some((on, on && flying))),
        prop::PLAYER_FLYING if !on || mayfly => Ok((on != flying).then_some((mayfly, on))),
        _ => Err(status::INVALID_ARGUMENT),
    }
}

/// The connection is the authority during a packet batch, not the previous tick's save.
pub(super) fn set_acting_flight(
    w: &mut super::LevelView<'_>,
    player: u128,
    key: u32,
    value: f64,
) -> Result<()> {
    let frame = w.packet_frame.ok_or(status::WRONG_OWNER)?;
    let lent = w.lent_attributes(player).ok_or(status::WRONG_OWNER)?;
    let Some((mayfly, flying)) = flight_change(
        key,
        value,
        lent.survival.abilities.mayfly,
        lent.connection.flying,
    )?
    else {
        return Ok(());
    };
    let (sink, _) = frame
        .parts()
        .roster
        .players
        .connection(crate::player_list::Uuid(player))
        .ok_or(status::WRONG_OWNER)?;
    let play = w.play_mut().ok_or(status::WRONG_OWNER)?;
    if !play.set_flight(mayfly, flying) {
        return Err(status::WRONG_OWNER);
    }
    let survival = play.survival_mut().ok_or(status::WRONG_OWNER)?;
    hybrid_game::player::send_abilities(&*sink, survival);
    Ok(())
}

/// [`set_game_mode`] of the player whose own event `w` is, at once on its lent data.
/// `WRONG_OWNER` for what needs the player in its world: other events, and a spectator that
/// leaves its vehicle or stops using an item.
pub(super) fn set_acting_game_mode(
    w: &mut super::LevelView<'_>,
    player: u128,
    value: f64,
) -> Result<()> {
    let mode = game_mode_of(value)?;
    let frame = w
        .packet_frame
        .filter(|_| {
            w.play()
                .is_some_and(hybrid_game::hooks::LentPlay::sets_game_mode)
        })
        .ok_or(status::WRONG_OWNER)?;
    let lent = w.lent_attributes(player).ok_or(status::WRONG_OWNER)?;
    let from = lent.game_mode;
    if from == mode {
        return Ok(());
    }
    let using = lent.survival.using_item.is_some();
    let entities = w.entities()?;
    let id = player_id(entities, player)?;
    if mode == GameMode::Spectator && (using || entities.vehicle_of(id).is_some()) {
        return Err(status::WRONG_OWNER);
    }
    if !super::game_mode_change(frame, Some(w), player, from, mode) {
        return Err(status::ERROR);
    }
    let parts = frame.parts();
    let (sink, _) = parts
        .roster
        .players
        .connection(crate::player_list::Uuid(player))
        .ok_or(status::NOT_FOUND)?;
    let broadcast = &mut || exec::broadcast_game_mode(&parts, player, mode);
    let play = w.play_mut().ok_or(status::WRONG_OWNER)?;
    if play.set_game_mode(mode, &*sink, broadcast) {
        Ok(())
    } else {
        Err(status::WRONG_OWNER)
    }
}

/// `/gamemode` on one player of this world, with the plugins' change event: `ERROR` when a
/// plugin refused the change.
fn set_game_mode(w: &mut PluginWorld<'_>, id: EntityId, value: f64) -> Result<()> {
    let mode = game_mode_of(value)?;
    let target =
        hybrid_command_exec::local_target(w.0.entities(), w.0.id(), id).ok_or(status::NOT_FOUND)?;
    if target.game_mode == mode {
        return Ok(());
    }
    if !super::game_mode_change(w.1, Some(w), target.uuid, target.game_mode, mode) {
        return Err(status::ERROR);
    }
    let (w_level, w_frame) = w.0.level_and_frame();
    if exec::apply_approved_game_mode(w_level, &w.1.parts(), w_frame, &target, mode) {
        Ok(())
    } else {
        Err(status::ERROR)
    }
}

/// The spectator camera target of `player` (`prop::PLAYER_SPECTATOR_TARGET`), or
/// `Uuid::NIL` when watching itself.
pub(super) fn spectator_target(w: &impl ReadWorld, player: u128) -> Result<hybrid_abi::Uuid> {
    let entities = w.entities()?;
    let id = player_id(entities, player)?;
    Ok(entities
        .player(id)
        .and_then(|p| p.connection.camera)
        .and_then(|camera| entities.store.get(camera))
        .map_or(hybrid_abi::Uuid::NIL, |e| {
            hybrid_abi::Uuid::from_u128(e.uuid())
        }))
}

/// Sets a spectator player's camera target (`Player.setSpectatorTarget`), without running
/// commands.
pub(super) fn set_spectator_target(
    entities: &mut Entities,
    player: u128,
    value: &hybrid_abi::Value,
) -> Result<()> {
    if value.tag != hybrid_abi::value_tag::UUID {
        return Err(status::INVALID_ARGUMENT);
    }
    let id = player_id(entities, player)?;
    let mode = entities.player(id).ok_or(status::WRONG_OWNER)?.game_mode;
    if mode != GameMode::Spectator {
        return Err(status::INVALID_ARGUMENT);
    }
    let target_uuid = value.uuid.to_u128();
    let target = if target_uuid == 0 || target_uuid == player {
        None
    } else {
        Some(any_entity(entities, target_uuid)?)
    };
    hybrid_game::player::set_camera(entities, id, target, true);
    Ok(())
}
