//! `hybrid.client` for plugins: what only the clients a plugin names see. The views that
//! last (boss bars, boards, borders, fake entities, tab entries) live in
//! [`crate::client_views`]; the one-shots go out here as the packets that show them.

use std::sync::Arc;

use hybrid_abi::client::{
    AnimationSpec, BarSpec, ClientBorder, FakeEntitySpec, LevelEventSpec, LookSpec, MapUpdate,
    ObjectiveSpec, ScoreSpec, ServerLink, ShownEffect, TabEntry, TeamSpec, animation, bar_flag,
    client_limits, completion_action, level_event_flag, look_anchor, look_flag, map_update_flag,
    screen, server_link, tab_flag, team_flag,
};
use hybrid_abi::entities::effect_flag;
use hybrid_abi::players::EquipmentItem;
use hybrid_abi::scoreboard::{display_slot, render_type};
use hybrid_abi::{
    BlockPos as AbiPos, Key, Location, Str, Uuid as AbiUuid, WorldHandle, bossbars,
};
use hybrid_base::Vec3;
use hybrid_data::entity::EntityTypeId;
use hybrid_game::scoreboard::{CriteriaKind, Objective, RenderType, Scoreboard, Team};
use hybrid_nbt::Compound;
use hybrid_nbt::read::Budget;
use hybrid_plugin_host::api::{Caller, ClientGlobal, Error, Result, keys};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::common::{ServerLink as WireLink, ServerLinkLabel};
use hybrid_protocol::packets::play::clientbound::{
    Animate, BlockDestruction, BlockEntityData, BossBarFlags, ChatCompletionsAction, ClearTitles,
    CookieRequest, CustomChatCompletions, EntityEvent, GameEvent, GameMode, HurtAnimation,
    LevelEvent, LookAtEntity, MapDecoration, MapItemData, MapPatch, PlayerLookAt, RemoveMobEffect,
    ServerLinks, SetCamera, SetExperience, SetHealth, StoreCookie, SwingAnimation, TakeItemEntity,
    UpdateMobEffect,
};
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_protocol::types::{BlockPos as WirePos, Identifier, Property, RawBytes};

use super::scoreboard::{format_of, modify_team, name};
use super::{Services, component, field_bytes, field_items, field_str, field_text};
use crate::PluginFrame;
use crate::client_views::{BarState, FakeSpec, OwnBorder, Place, TabItem};
use hybrid_server_state::WorldId;

/// The `max-world-size` a player's own border carries (Vanilla's default).
const MAX_WORLD_SIZE: i32 = 29_999_984;
/// How far a level event reaches without named viewers (`ServerLevel.levelEvent`).
const LEVEL_EVENT_RANGE: f64 = 64.0;
/// `GameEvent` ids of [`screen`].
const DEMO_EVENT: u8 = 5;
const GUARDIAN_ELDER_EFFECT: u8 = 10;
/// The entity event that tells a client its permission level 0 (`24 + level`).
const OP_LEVEL_EVENT: u32 = 24;

/// A record a plugin passed, refused when it is older (smaller) than this version's.
fn sized<T>(size: u32) -> Result<()> {
    if (size as usize) < size_of::<T>() {
        return Err(Error::invalid("the record is too small"));
    }
    Ok(())
}

fn uuids(viewers: &[AbiUuid]) -> Vec<u128> {
    viewers.iter().map(|v| v.to_u128()).collect()
}

fn wire(pos: AbiPos) -> WirePos {
    WirePos {
        x: pos.x,
        y: pos.y,
        z: pos.z,
    }
}

/// The name of a key of a registry, `INVALID_ARGUMENT` for an unknown one.
fn registry_id(registry: &hybrid_data::registry::Registry, key: Key) -> Result<i32> {
    keys::name(key)
        .and_then(|name| registry.id(name))
        .map(i32::from)
        .ok_or_else(|| Error::invalid("unknown key"))
}

/// Binary NBT of a plugin as a compound; empty bytes: an empty compound.
fn compound(nbt: &[u8]) -> Result<Compound> {
    if nbt.is_empty() {
        return Ok(Compound::new());
    }
    hybrid_nbt::read::read_named(&mut &nbt[..], &mut Budget::record(nbt.len()))
        .map_err(|_| Error::invalid("the data is no named compound"))
}

/// Sends one packet to the viewers of a call (see [`crate::client_views::viewers`]), only to
/// those in `world` when given.
fn send(
    global: &dyn PluginFrame,
    named: &[AbiUuid],
    world: Option<WorldId>,
    packet: &Arc<SharedPacket>,
) -> Result<()> {
    let viewers = crate::client_views::viewers(global, &uuids(named))?;
    let viewers = viewers
        .into_iter()
        .filter(|&v| {
            world.is_none_or(|w| {
                global
                    .parts()
                    .roster
                    .players
                    .world_of(crate::player_list::Uuid(v))
                    == Some(w)
            })
        })
        .collect();
    crate::client_views::send_to(global, &viewers, std::slice::from_ref(packet));
    Ok(())
}

/// The world of a handle, `NOT_FOUND` for an unloaded one.
fn world(global: &dyn PluginFrame, handle: WorldHandle) -> Result<WorldId> {
    super::owners::world_of(global, handle).ok_or_else(|| Error::not_found("no such world"))
}

fn bar_state(spec: &BarSpec) -> Result<BarState> {
    sized::<BarSpec>(spec.size)?;
    let color = u8::try_from(spec.color)
        .ok()
        .filter(|&c| u32::from(c) <= bossbars::bossbar_color::WHITE)
        .ok_or_else(|| Error::invalid("unknown colour"))?;
    let style = u8::try_from(spec.style)
        .ok()
        .filter(|&s| u32::from(s) <= bossbars::bossbar_style::NOTCHED_20)
        .ok_or_else(|| Error::invalid("unknown style"))?;
    let name = component(field_text(spec, spec.name)?);
    Ok(BarState {
        name,
        progress: crate::client_views::check_progress(spec.progress)?,
        color: hybrid_command_exec::bossbars::color_of(color),
        overlay: hybrid_command_exec::bossbars::overlay_of(style),
        flags: BossBarFlags {
            darken_screen: spec.flags & bar_flag::DARKEN_SCREEN != 0,
            play_music: spec.flags & bar_flag::PLAY_MUSIC != 0,
            create_fog: spec.flags & bar_flag::CREATE_FOG != 0,
        },
    })
}

/// Adds or changes an objective of a board.
fn set_objective(board: &mut Scoreboard, spec: &ObjectiveSpec) -> Result<()> {
    sized::<ObjectiveSpec>(spec.size)?;
    let (objective, display, value) = (
        field_str(spec, spec.name)?,
        field_text(spec, spec.display)?,
        field_text(spec, spec.format_value)?,
    );
    let objective = name(objective)?;
    let render = match spec.render_type {
        render_type::INTEGER => RenderType::Integer,
        render_type::HEARTS => RenderType::Hearts,
        _ => return Err(Error::invalid("unknown render type")),
    };
    let format = format_of(spec.number_format, value)?;
    let display = component(display);
    if board.objective(objective).is_some() {
        board.modify_objective(objective, |o| {
            o.display_name = display;
            o.render_type = render;
            o.number_format = format;
        });
        return Ok(());
    }
    let criteria =
        CriteriaKind::by_name("dummy").ok_or_else(|| Error::code(hybrid_abi::status::ERROR))?;
    board.add_objective(Objective {
        name: objective.to_owned(),
        criteria,
        display_name: display,
        render_type: render,
        display_auto_update: false,
        number_format: format,
    });
    Ok(())
}

/// Sets a holder's score in an objective of a board.
fn set_score(
    board: &mut Scoreboard,
    objective: &str,
    holder: &str,
    spec: &ScoreSpec,
) -> Result<()> {
    sized::<ScoreSpec>(spec.size)?;
    let (objective, holder) = (name(objective)?, name(holder)?);
    let (display, value) = (
        field_text(spec, spec.display)?,
        field_text(spec, spec.format_value)?,
    );
    let display = (!display.as_str().is_empty()).then(|| component(display));
    let format = format_of(spec.number_format, value)?;
    if !board.set_score(holder, objective, spec.value, None) {
        return Err(Error::not_found("no such objective"));
    }
    board.set_score_display(holder, objective, display);
    board.set_score_format(holder, objective, format);
    Ok(())
}

/// Adds or changes a team of a board.
fn set_team(board: &mut Scoreboard, spec: &TeamSpec) -> Result<()> {
    sized::<TeamSpec>(spec.size)?;
    let (team, display, prefix, suffix, color, nametag, death, collision) = (
        field_str(spec, spec.name)?,
        field_text(spec, spec.display)?,
        field_text(spec, spec.prefix)?,
        field_text(spec, spec.suffix)?,
        field_str(spec, spec.color)?,
        field_str(spec, spec.nametag_visibility)?,
        field_str(spec, spec.death_message_visibility)?,
        field_str(spec, spec.collision_rule)?,
    );
    let team = name(team)?;
    let mut changed = board.team(team).cloned().unwrap_or_else(|| Team::new(team));
    changed.display_name = if display.as_str().is_empty() {
        hybrid_protocol::text::Component::text(team)
    } else {
        component(display)
    };
    changed.prefix = component(prefix);
    changed.suffix = component(suffix);
    let or = |v: &'static str, s: &str| if s.is_empty() { v } else { s }.to_owned();
    modify_team(&mut changed, "color", &or("reset", color))?;
    modify_team(&mut changed, "nametagVisibility", &or("always", nametag))?;
    modify_team(&mut changed, "deathMessageVisibility", &or("always", death))?;
    modify_team(&mut changed, "collisionRule", &or("always", collision))?;
    changed.allow_friendly_fire = spec.flags & team_flag::FRIENDLY_FIRE != 0;
    changed.see_friendly_invisibles = spec.flags & team_flag::SEE_FRIENDLY_INVISIBLES != 0;
    if board.team(team).is_none() {
        board.add_team(team);
    }
    board.modify_team(team, |t| *t = changed);
    Ok(())
}

fn own_border(global: &dyn PluginFrame, b: &ClientBorder) -> Result<OwnBorder> {
    sized::<ClientBorder>(b.size)?;
    let valid = |d: f64| d.is_finite() && (1.0..=6.0e7).contains(&d);
    if !valid(b.diameter) || !valid(b.target) || !b.center_x.is_finite() || !b.center_z.is_finite()
    {
        return Err(Error::invalid(
            "a diameter outside 1 to 60000000 or a centre that is no number",
        ));
    }
    if b.lerp_ticks < 0 || b.warning_blocks < 0 || b.warning_time < 0 {
        return Err(Error::invalid("a negative time or distance"));
    }
    Ok(OwnBorder {
        center_x: b.center_x,
        center_z: b.center_z,
        diameter: b.diameter,
        target: b.target,
        lerp_ticks: b.lerp_ticks,
        warning_blocks: b.warning_blocks,
        warning_time: b.warning_time,
        max_size: MAX_WORLD_SIZE,
        set_at: global.parts().world.level.game_time(),
    })
}

/// The packet of an animation.
fn animation_packet(entity: i32, spec: &AnimationSpec) -> Result<Arc<SharedPacket>> {
    sized::<AnimationSpec>(spec.size)?;
    let swing = |hand| {
        SharedPacket::of(&SwingAnimation {
            entity_id: entity,
            hand,
            kind: 1, // Default whack.
            duration: 6,
        })
    };
    let animate = |action| {
        SharedPacket::of(&Animate {
            entity_id: entity,
            action,
        })
    };
    Ok(match spec.kind {
        animation::SWING_MAIN_HAND => swing(Hand::MainHand),
        animation::SWING_OFF_HAND => swing(Hand::OffHand),
        animation::WAKE_UP => animate(0),
        animation::CRITICAL_HIT => animate(1),
        animation::MAGIC_CRITICAL_HIT => animate(2),
        animation::HURT => SharedPacket::of(&HurtAnimation {
            entity_id: entity,
            yaw: spec.yaw,
        }),
        animation::PICKUP => SharedPacket::of(&TakeItemEntity {
            item_id: spec.target,
            player_id: entity,
            amount: spec.amount,
        }),
        animation::ENTITY_EVENT => {
            let event = u8::try_from(spec.data)
                .map_err(|_| Error::invalid("an entity event outside 0 to 255"))?;
            SharedPacket::of(&EntityEvent {
                entity_id: entity,
                event: event.cast_signed(),
            })
        }
        _ => return Err(Error::invalid("unknown animation")),
    })
}

/// `level_event` without named viewers: the players of the world within 64 blocks, or all of
/// them for a global event.
fn level_event_viewers(
    global: &dyn PluginFrame,
    world: WorldId,
    spec: &LevelEventSpec,
) -> Vec<AbiUuid> {
    let center = Vec3::new(
        f64::from(spec.pos.x) + 0.5,
        f64::from(spec.pos.y) + 0.5,
        f64::from(spec.pos.z) + 0.5,
    );
    let global_event = spec.flags & level_event_flag::GLOBAL != 0;
    global
        .parts()
        .roster
        .players
        .presences()
        .into_iter()
        .filter(|(_, w, presence)| {
            *w == world
                && (global_event
                    || presence.latest().is_some_and(|p| {
                        p.pos.distance_to_sqr(center) < LEVEL_EVENT_RANGE * LEVEL_EVENT_RANGE
                    }))
        })
        .map(|(uuid, _, _)| AbiUuid::from_u128(uuid.0))
        .collect()
}

fn look_packet(spec: &LookSpec) -> Result<PlayerLookAt> {
    sized::<LookSpec>(spec.size)?;
    let anchor = |a: u32| match a {
        look_anchor::FEET | look_anchor::EYES => {
            i32::try_from(a).map_err(|_| Error::invalid("unknown anchor"))
        }
        _ => Err(Error::invalid("unknown anchor")),
    };
    let entity = if spec.flags & look_flag::AT_ENTITY != 0 {
        Some(LookAtEntity {
            entity_id: spec.entity,
            anchor: anchor(spec.entity_anchor)?,
        })
    } else {
        None
    };
    if !(spec.pos.x.is_finite() && spec.pos.y.is_finite() && spec.pos.z.is_finite()) {
        return Err(Error::invalid("a position that is no number"));
    }
    Ok(PlayerLookAt {
        from_anchor: anchor(spec.anchor)?,
        x: spec.pos.x,
        y: spec.pos.y,
        z: spec.pos.z,
        entity,
    })
}

fn place(global: &dyn PluginFrame, at: &Location) -> Result<Place> {
    let pos = Vec3::new(at.pos.x, at.pos.y, at.pos.z);
    if !(pos.x.is_finite()
        && pos.y.is_finite()
        && pos.z.is_finite()
        && at.yaw.is_finite()
        && at.pitch.is_finite())
    {
        return Err(Error::invalid("a location that is no number"));
    }
    Ok(Place {
        world: world(global, at.world)?,
        pos,
        yaw: at.yaw,
        pitch: at.pitch,
    })
}

fn fake_spec(global: &dyn PluginFrame, spec: &FakeEntitySpec) -> Result<FakeSpec> {
    sized::<FakeEntitySpec>(spec.size)?;
    let kind = keys::name(spec.kind)
        .and_then(EntityTypeId::by_name)
        .ok_or_else(|| Error::invalid("unknown entity type"))?;
    if !spec.range.is_finite() || spec.range < 0.0 {
        return Err(Error::invalid("a negative range"));
    }
    let nbt = compound(field_bytes(spec, spec.nbt))?;
    Ok(FakeSpec {
        kind,
        uuid: (!spec.uuid.is_nil()).then(|| spec.uuid.to_u128()),
        place: place(global, &spec.at)?,
        nbt,
        range: spec.range,
    })
}

fn tab_item(entry: &TabEntry) -> Result<TabItem> {
    sized::<TabEntry>(entry.size)?;
    let (profile_name, properties, display) = (
        field_str(entry, entry.name)?,
        field_str(entry, entry.properties)?,
        field_text(entry, entry.display_name)?,
    );
    if profile_name.is_empty() || profile_name.chars().count() > 16 || entry.uuid.is_nil() {
        return Err(Error::invalid(
            "a profile name outside 1 to 16 characters or no UUID",
        ));
    }
    let properties = super::npcs::parse_properties(properties)
        .map_err(Error::code)?
        .into_iter()
        .map(|p| Property {
            name: p.name,
            value: p.value,
            signature: p.signature,
        })
        .collect();
    let game_mode = match entry.game_mode {
        0 => GameMode::Survival,
        1 => GameMode::Creative,
        2 => GameMode::Adventure,
        3 => GameMode::Spectator,
        _ => return Err(Error::invalid("unknown game mode")),
    };
    Ok(TabItem {
        uuid: entry.uuid.to_u128(),
        name: profile_name.to_owned(),
        properties,
        listed: entry.flags & tab_flag::LISTED != 0,
        show_hat: entry.flags & tab_flag::SHOW_HAT != 0,
        latency: entry.latency,
        game_mode,
        display_name: (!display.as_str().is_empty()).then(|| component(display)),
        order: entry.order,
    })
}

fn map_packet(map: i32, spec: &MapUpdate) -> Result<MapItemData> {
    sized::<MapUpdate>(spec.size)?;
    let scale = i8::try_from(spec.scale)
        .ok()
        .filter(|s| (0..=4).contains(s))
        .ok_or_else(|| Error::invalid("a scale outside 0 to 4"))?;
    let patch = if spec.flags & map_update_flag::COLORS != 0 {
        let colors = field_items(spec, spec.colors);
        let fits = |start: u32, len: u32| (1..=128).contains(&len) && start + len <= 128;
        if !fits(spec.x, spec.width)
            || !fits(spec.z, spec.height)
            || colors.len() != (spec.width * spec.height) as usize
        {
            return Err(Error::invalid("the colours do not fit the map"));
        }
        let byte =
            |v: u32| u8::try_from(v).map_err(|_| Error::invalid("the colours do not fit the map"));
        Some(MapPatch {
            start_x: byte(spec.x)?,
            start_y: byte(spec.z)?,
            width: byte(spec.width)?,
            height: byte(spec.height)?,
            colors: colors.to_vec(),
        })
    } else {
        None
    };
    let decorations = if spec.flags & map_update_flag::CURSORS != 0 {
        let cursors = field_items(spec, spec.cursors);
        if cursors.len() > client_limits::MAX_NAMES as usize {
            return Err(Error::invalid("too many cursors"));
        }
        let coordinate =
            |v: i32| i8::try_from(v).map_err(|_| Error::invalid("a cursor outside -128 to 127"));
        let decorations = cursors
            .iter()
            .map(|c| {
                let label = field_text(c, c.name)?;
                let rot = i8::try_from(c.rotation)
                    .ok()
                    .filter(|r| (0..16).contains(r))
                    .ok_or_else(|| Error::invalid("a rotation outside 0 to 15"))?;
                Ok(MapDecoration {
                    kind: registry_id(&hybrid_data::registry::MAP_DECORATION_TYPE, c.kind)?,
                    x: coordinate(c.x)?,
                    y: coordinate(c.z)?,
                    rot,
                    name: (!label.as_str().is_empty()).then(|| component(label)),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Some(decorations)
    } else {
        None
    };
    Ok(MapItemData {
        map_id: map,
        scale,
        locked: spec.flags & map_update_flag::LOCKED != 0,
        decorations,
        patch,
    })
}

fn wire_links(links: &[ServerLink]) -> Result<Vec<WireLink>> {
    if links.len() > client_limits::MAX_LINKS as usize {
        return Err(Error::invalid("too many links"));
    }
    links
        .iter()
        .map(|l| {
            let (label, url) = (field_text(l, l.label)?, field_str(l, l.url)?);
            let label = match l.kind {
                server_link::CUSTOM => ServerLinkLabel::Custom(Box::new(component(label))),
                k if k <= server_link::ANNOUNCEMENTS => ServerLinkLabel::Known(
                    i32::try_from(k).map_err(|_| Error::invalid("unknown link kind"))?,
                ),
                _ => return Err(Error::invalid("unknown link kind")),
            };
            Ok(WireLink {
                label,
                url: url.to_owned(),
            })
        })
        .collect()
}

impl ClientGlobal for Services {
    fn bar_create(&self, caller: &Caller<'_>, spec: &BarSpec) -> Result<u64> {
        let global = self.live()?;
        global
            .plugin()
            .client_views
            .bar_create(caller.id(), bar_state(spec)?)
    }

    fn bar_set(&self, caller: &Caller<'_>, bar: u64, spec: &BarSpec) -> Result<()> {
        let global = self.live()?;
        global
            .plugin()
            .client_views
            .bar_set(&*global, caller.id(), bar, &bar_state(spec)?)
    }

    fn bar_show(
        &self,
        caller: &Caller<'_>,
        bar: u64,
        viewers: &[AbiUuid],
        shown: bool,
    ) -> Result<()> {
        let global = self.live()?;
        global
            .plugin()
            .client_views
            .bar_show(&*global, caller.id(), bar, &uuids(viewers), shown)
    }

    fn bar_release(&self, caller: &Caller<'_>, bar: u64) -> Result<()> {
        let global = self.live()?;
        global
            .plugin()
            .client_views
            .bar_release(&*global, caller.id(), bar)
    }

    fn board_create(&self, caller: &Caller<'_>) -> Result<u64> {
        self.live()?.plugin().client_views.board_create(caller.id())
    }

    fn board_objective(&self, caller: &Caller<'_>, board: u64, spec: &ObjectiveSpec) -> Result<()> {
        let global = self.live()?;
        global
            .plugin()
            .client_views
            .with_board(&*global, caller.id(), board, |b| set_objective(b, spec))
    }

    fn board_objective_remove(
        &self,
        caller: &Caller<'_>,
        board: u64,
        objective: &str,
    ) -> Result<()> {
        let global = self.live()?;
        let objective = name(objective)?;
        global
            .plugin()
            .client_views
            .with_board(&*global, caller.id(), board, |b| {
                if b.remove_objective(objective) {
                    Ok(())
                } else {
                    Err(Error::not_found("no such objective"))
                }
            })
    }

    fn board_display(
        &self,
        caller: &Caller<'_>,
        board: u64,
        slot: u32,
        objective: &str,
    ) -> Result<()> {
        let global = self.live()?;
        let slot = u8::try_from(slot)
            .ok()
            .filter(|s| u32::from(*s) < display_slot::SIDEBAR_TEAM_BLACK + 16)
            .ok_or_else(|| Error::invalid("unknown display slot"))?;
        let objective = (!objective.is_empty()).then_some(objective);
        global
            .plugin()
            .client_views
            .with_board(&*global, caller.id(), board, |b| {
                if objective.is_some_and(|o| b.objective(o).is_none()) {
                    return Err(Error::not_found("no such objective"));
                }
                b.set_display(slot, objective);
                Ok(())
            })
    }

    fn board_score(
        &self,
        caller: &Caller<'_>,
        board: u64,
        objective: &str,
        holder: &str,
        spec: &ScoreSpec,
    ) -> Result<()> {
        let global = self.live()?;
        global
            .plugin()
            .client_views
            .with_board(&*global, caller.id(), board, |b| {
                set_score(b, objective, holder, spec)
            })
    }

    fn board_score_reset(
        &self,
        caller: &Caller<'_>,
        board: u64,
        objective: &str,
        holder: &str,
    ) -> Result<()> {
        let global = self.live()?;
        let holder = name(holder)?;
        global
            .plugin()
            .client_views
            .with_board(&*global, caller.id(), board, |b| {
                if objective.is_empty() {
                    b.reset_all(holder);
                } else {
                    b.reset_score(holder, objective);
                }
                Ok(())
            })
    }

    fn board_team(&self, caller: &Caller<'_>, board: u64, spec: &TeamSpec) -> Result<()> {
        let global = self.live()?;
        global
            .plugin()
            .client_views
            .with_board(&*global, caller.id(), board, |b| set_team(b, spec))
    }

    fn board_team_remove(&self, caller: &Caller<'_>, board: u64, team: &str) -> Result<()> {
        let global = self.live()?;
        let team = name(team)?;
        global
            .plugin()
            .client_views
            .with_board(&*global, caller.id(), board, |b| {
                if b.remove_team(team) {
                    Ok(())
                } else {
                    Err(Error::not_found("no such team"))
                }
            })
    }

    fn board_team_members(
        &self,
        caller: &Caller<'_>,
        board: u64,
        team: &str,
        holders: &[Str],
        add: bool,
    ) -> Result<()> {
        let global = self.live()?;
        let team = name(team)?;
        if holders.len() > client_limits::MAX_NAMES as usize {
            return Err(Error::invalid("too many holders"));
        }
        let holders = holders
            .iter()
            .map(|h| field_str(holders, *h).and_then(name))
            .collect::<Result<Vec<_>>>()?;
        global
            .plugin()
            .client_views
            .with_board(&*global, caller.id(), board, |b| {
                if b.team(team).is_none() {
                    return Err(Error::not_found("no such team"));
                }
                for holder in holders {
                    if add {
                        b.join_team(holder, team);
                    } else if b.team_of(holder).is_some_and(|t| t.name == team) {
                        b.leave_team(holder);
                    }
                }
                Ok(())
            })
    }

    fn board_show(&self, caller: &Caller<'_>, player: AbiUuid, board: u64) -> Result<()> {
        let global = self.live()?;
        global
            .plugin()
            .client_views
            .board_show(&*global, caller.id(), player.to_u128(), board)
    }

    fn board_release(&self, caller: &Caller<'_>, board: u64) -> Result<()> {
        let global = self.live()?;
        global
            .plugin()
            .client_views
            .board_release(&*global, caller.id(), board)
    }

    fn set_border(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        border: Option<&ClientBorder>,
    ) -> Result<()> {
        let global = self.live()?;
        let border = border.map(|b| own_border(&*global, b)).transpose()?;
        global
            .plugin()
            .client_views
            .set_border(&*global, &self.live()?, player.to_u128(), border)
    }

    fn animate(
        &self,
        _caller: &Caller<'_>,
        entity: i32,
        spec: &AnimationSpec,
        viewers: &[AbiUuid],
    ) -> Result<()> {
        let global = self.live()?;
        send(&*global, viewers, None, &animation_packet(entity, spec)?)
    }

    fn block_damage(
        &self,
        _caller: &Caller<'_>,
        handle: WorldHandle,
        pos: AbiPos,
        source: i32,
        stage: i32,
        viewers: &[AbiUuid],
    ) -> Result<()> {
        let global = self.live()?;
        let world = world(&*global, handle)?;
        // Any stage outside 0 to 9 removes the progress (`destroyBlockProgress`).
        let progress = u8::try_from(stage).ok().filter(|&s| s <= 9).unwrap_or(255);
        let packet = SharedPacket::of(&BlockDestruction {
            id: source,
            pos: wire(pos),
            progress,
        });
        send(&*global, viewers, Some(world), &packet)
    }

    fn level_event(
        &self,
        _caller: &Caller<'_>,
        handle: WorldHandle,
        spec: &LevelEventSpec,
        viewers: &[AbiUuid],
    ) -> Result<()> {
        let global = self.live()?;
        sized::<LevelEventSpec>(spec.size)?;
        let world = world(&*global, handle)?;
        let packet = SharedPacket::of(&LevelEvent {
            event: spec.event,
            pos: wire(spec.pos),
            data: spec.data,
            global: spec.flags & level_event_flag::GLOBAL != 0,
        });
        if viewers.is_empty() {
            let near = level_event_viewers(&*global, world, spec);
            if near.is_empty() {
                return Ok(());
            }
            return send(&*global, &near, Some(world), &packet).or(Ok(()));
        }
        send(&*global, viewers, Some(world), &packet)
    }

    fn show_health(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        health: f32,
        food: i32,
        saturation: f32,
    ) -> Result<()> {
        if !health.is_finite() || !saturation.is_finite() {
            return Err(Error::invalid("a value that is no number"));
        }
        self.sink_of(player.to_u128())?.send(&SetHealth {
            health,
            food,
            saturation,
        });
        Ok(())
    }

    fn show_experience(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        progress: f32,
        level: i32,
        total: i32,
    ) -> Result<()> {
        if !(0.0..=1.0).contains(&progress) || level < 0 || total < 0 {
            return Err(Error::invalid(
                "a progress outside 0 to 1 or a negative level",
            ));
        }
        self.sink_of(player.to_u128())?.send(&SetExperience {
            progress,
            level,
            total,
        });
        Ok(())
    }

    fn show_effect(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        entity: i32,
        spec: &ShownEffect,
    ) -> Result<()> {
        sized::<ShownEffect>(spec.size)?;
        let effect = registry_id(&hybrid_data::registry::MOB_EFFECT, spec.effect)?;
        if !(0..=255).contains(&spec.amplifier) || spec.duration < -1 {
            return Err(Error::invalid(
                "an amplifier outside 0 to 255 or a duration below -1",
            ));
        }
        // The wire's bits: ambient 1, visible 2, show icon 4, blend 8. Shown like a newly added
        // effect (`onEffectAdded`): the client blends its visuals in.
        let mut flags = 8;
        if spec.flags & effect_flag::AMBIENT != 0 {
            flags |= 1;
        }
        if spec.flags & effect_flag::HIDE_PARTICLES == 0 {
            flags |= 2;
        }
        if spec.flags & effect_flag::HIDE_ICON == 0 {
            flags |= 4;
        }
        self.sink_of(player.to_u128())?.send(&UpdateMobEffect {
            entity_id: entity,
            effect,
            amplifier: spec.amplifier,
            duration: spec.duration,
            flags,
        });
        Ok(())
    }

    fn hide_effect(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        entity: i32,
        effect: Key,
    ) -> Result<()> {
        let effect = registry_id(&hybrid_data::registry::MOB_EFFECT, effect)?;
        self.sink_of(player.to_u128())?.send(&RemoveMobEffect {
            entity_id: entity,
            effect,
        });
        Ok(())
    }

    fn camera(&self, _caller: &Caller<'_>, player: AbiUuid, entity: i32) -> Result<()> {
        self.sink_of(player.to_u128())?
            .send(&SetCamera { camera_id: entity });
        Ok(())
    }

    fn clear_title(&self, _caller: &Caller<'_>, player: AbiUuid, reset: bool) -> Result<()> {
        self.sink_of(player.to_u128())?.send(&ClearTitles { reset });
        Ok(())
    }

    fn show_screen(&self, _caller: &Caller<'_>, player: AbiUuid, which: u32) -> Result<()> {
        let (event, param) = match which {
            screen::CREDITS => (GameEvent::WIN_GAME, 1.0),
            screen::DEMO => (DEMO_EVENT, 0.0),
            screen::ELDER_GUARDIAN => (GUARDIAN_ELDER_EFFECT, 1.0),
            screen::ELDER_GUARDIAN_SILENT => (GUARDIAN_ELDER_EFFECT, 0.0),
            _ => return Err(Error::invalid("unknown screen")),
        };
        self.sink_of(player.to_u128())?
            .send(&GameEvent { event, param });
        Ok(())
    }

    fn look_at(&self, _caller: &Caller<'_>, player: AbiUuid, spec: &LookSpec) -> Result<()> {
        let packet = look_packet(spec)?;
        self.sink_of(player.to_u128())?.send(&packet);
        Ok(())
    }

    fn show_op_level(&self, _caller: &Caller<'_>, player: AbiUuid, level: u32) -> Result<()> {
        if level > 4 {
            return Err(Error::invalid("a permission level outside 0 to 4"));
        }
        let global = self.live()?;
        let player = player.to_u128();
        let (world, _) = global
            .parts()
            .roster
            .players
            .presence(crate::player_list::Uuid(player))
            .ok_or_else(|| Error::not_found("the player is not online"))?;
        let event = u8::try_from(OP_LEVEL_EVENT + level)
            .map_err(|_| Error::invalid("a permission level outside 0 to 4"))?
            .cast_signed();
        // The player's network id lives in its world: sent from there, between its ticks.
        let sink = self.sink_of(player)?;
        self.live()?.run_in_world(world, move |w| {
            let ents = w.entities();
            if let Some(entity) = ents.store.by_uuid(player).and_then(|id| ents.store.get(id)) {
                sink.send(&EntityEvent {
                    entity_id: entity.network_id().0,
                    event,
                });
            }
        });
        Ok(())
    }

    fn show_block_entity(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        pos: AbiPos,
        kind: Key,
        nbt: &[u8],
    ) -> Result<()> {
        let kind = registry_id(&hybrid_data::registry::BLOCK_ENTITY_TYPE, kind)?;
        let mut bytes = Vec::new();
        hybrid_nbt::write::write_network_compound(&compound(nbt)?, &mut bytes)
            .map_err(|_| Error::invalid("the data is too large"))?;
        self.sink_of(player.to_u128())?.send(&BlockEntityData {
            pos: wire(pos),
            kind,
            nbt: bytes,
        });
        Ok(())
    }

    fn fake_spawn(&self, caller: &Caller<'_>, spec: &FakeEntitySpec) -> Result<i32> {
        let global = self.live()?;
        // Client-side fakes belong to no level: fresh unique seeds.
        let level_seeds = &hybrid_game::seeds::Seeds::default();
        let spec = fake_spec(&*global, spec)?;
        global
            .plugin()
            .client_views
            .fake_spawn(level_seeds, &*global, caller.id(), spec)
    }

    fn fake_move(&self, caller: &Caller<'_>, id: i32, to: &Location) -> Result<()> {
        let global = self.live()?;
        let to = place(&*global, to)?;
        global
            .plugin()
            .client_views
            .fake_move(&*global, caller.id(), id, to)
    }

    fn fake_data(&self, caller: &Caller<'_>, id: i32, nbt: &[u8]) -> Result<()> {
        let global = self.live()?;
        // Client-side fakes belong to no level: fresh unique seeds.
        let seeds = &hybrid_game::seeds::Seeds::default();
        global
            .plugin()
            .client_views
            .fake_data(seeds, &*global, caller.id(), id, &compound(nbt)?)
    }

    fn fake_equipment(&self, caller: &Caller<'_>, id: i32, items: &[EquipmentItem]) -> Result<()> {
        let global = self.live()?;
        let slots = items
            .iter()
            .map(|i| {
                let slot = u8::try_from(i.slot)
                    .ok()
                    .filter(|&s| u32::from(s) <= hybrid_abi::players::equipment_slot::SADDLE)
                    .ok_or_else(|| Error::invalid("unknown equipment slot"))?;
                Ok((slot, self.stacks.get(i.stack)?))
            })
            .collect::<Result<Vec<_>>>()?;
        if slots.len() > 8 {
            return Err(Error::invalid("too many equipment slots"));
        }
        global
            .plugin()
            .client_views
            .fake_equipment(&*global, caller.id(), id, slots)
    }

    fn fake_show(
        &self,
        caller: &Caller<'_>,
        id: i32,
        viewers: &[AbiUuid],
        shown: bool,
    ) -> Result<()> {
        let global = self.live()?;
        global
            .plugin()
            .client_views
            .fake_show(&*global, caller.id(), id, &uuids(viewers), shown)
    }

    fn fake_remove(&self, caller: &Caller<'_>, id: i32) -> Result<()> {
        let global = self.live()?;
        global
            .plugin()
            .client_views
            .fake_remove(&*global, caller.id(), id)
    }

    fn tab_entry(&self, caller: &Caller<'_>, entry: &TabEntry, viewers: &[AbiUuid]) -> Result<()> {
        let global = self.live()?;
        let item = tab_item(entry)?;
        global
            .plugin()
            .client_views
            .tab_entry(&*global, caller.id(), item, &uuids(viewers))
    }

    fn tab_remove(&self, caller: &Caller<'_>, uuid: AbiUuid, viewers: &[AbiUuid]) -> Result<()> {
        let global = self.live()?;
        global.plugin().client_views.tab_remove(
            &*global,
            caller.id(),
            uuid.to_u128(),
            &uuids(viewers),
        )
    }

    fn tab_listed(
        &self,
        _caller: &Caller<'_>,
        viewer: AbiUuid,
        player: AbiUuid,
        listed: bool,
    ) -> Result<()> {
        let global = self.live()?;
        global.plugin().client_views.tab_listed(
            &*global,
            viewer.to_u128(),
            player.to_u128(),
            listed,
        )
    }

    fn map_update(
        &self,
        _caller: &Caller<'_>,
        map: i32,
        spec: &MapUpdate,
        viewers: &[AbiUuid],
    ) -> Result<()> {
        let global = self.live()?;
        let packet = SharedPacket::of(&map_packet(map, spec)?);
        send(&*global, viewers, None, &packet)
    }

    fn store_cookie(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        key: &str,
        value: &[u8],
    ) -> Result<()> {
        if value.len() > client_limits::MAX_COOKIE as usize {
            return Err(Error::invalid("the cookie is too long"));
        }
        let key =
            Identifier::new(key).map_err(|_| Error::invalid("the key is no resource location"))?;
        self.sink_of(player.to_u128())?.send(&StoreCookie {
            key,
            payload: RawBytes(value.to_vec()),
        });
        Ok(())
    }

    fn request_cookie(&self, _caller: &Caller<'_>, player: AbiUuid, key: &str) -> Result<()> {
        let key =
            Identifier::new(key).map_err(|_| Error::invalid("the key is no resource location"))?;
        let uuid = player.to_u128();
        let sink = self.sink_of(uuid)?;
        let global = self.live()?;
        if !global
            .plugin()
            .plugins
            .cookie_requested(uuid, &key.to_string())
        {
            return Err(Error::invalid("too many cookie requests are open"));
        }
        sink.send(&CookieRequest { key });
        Ok(())
    }

    fn server_links(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        links: &[ServerLink],
    ) -> Result<()> {
        let links = wire_links(links)?;
        self.sink_of(player.to_u128())?.send(&ServerLinks { links });
        Ok(())
    }

    fn chat_completions(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        action: u32,
        entries: &[Str],
    ) -> Result<()> {
        let action = match action {
            completion_action::ADD => ChatCompletionsAction::Add,
            completion_action::REMOVE => ChatCompletionsAction::Remove,
            completion_action::SET => ChatCompletionsAction::Set,
            _ => return Err(Error::invalid("unknown action")),
        };
        if entries.len() > client_limits::MAX_NAMES as usize {
            return Err(Error::invalid("too many entries"));
        }
        let entries = entries
            .iter()
            .map(|e| field_str(entries, *e).map(str::to_owned))
            .collect::<Result<Vec<_>>>()?;
        self.sink_of(player.to_u128())?
            .send(&CustomChatCompletions { action, entries });
        Ok(())
    }

    fn entity_view(
        &self,
        caller: &Caller<'_>,
        viewer: AbiUuid,
        entity: i32,
        nbt: &[u8],
    ) -> Result<()> {
        let global = self.live()?;
        crate::client_views::entity_views::set(
            &*global,
            caller.id(),
            viewer.to_u128(),
            entity,
            &compound(nbt)?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn animation_spec(kind: u32) -> AnimationSpec {
        AnimationSpec {
            size: size_of::<AnimationSpec>() as u32,
            kind,
            target: 0,
            amount: 0,
            yaw: 0.0,
            data: 0,
        }
    }

    #[test]
    fn hand_swings_use_the_default_swing_animation() {
        for (kind, hand) in [
            (animation::SWING_MAIN_HAND, Hand::MainHand),
            (animation::SWING_OFF_HAND, Hand::OffHand),
        ] {
            let packet = animation_packet(300, &animation_spec(kind)).unwrap();
            let expected = SharedPacket::of(&SwingAnimation {
                entity_id: 300,
                hand,
                kind: 1,
                duration: 6,
            });
            assert_eq!(packet.body(), expected.body(), "animation kind {kind}");
        }
    }

    #[test]
    fn wake_up_and_critical_hits_use_animate_actions() {
        for (kind, action) in [
            (animation::WAKE_UP, 0),
            (animation::CRITICAL_HIT, 1),
            (animation::MAGIC_CRITICAL_HIT, 2),
        ] {
            let packet = animation_packet(300, &animation_spec(kind)).unwrap();
            let expected = SharedPacket::of(&Animate {
                entity_id: 300,
                action,
            });
            assert_eq!(packet.body(), expected.body(), "animation kind {kind}");
        }
    }
}
