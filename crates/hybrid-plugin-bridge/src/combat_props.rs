//! The entity properties and actions of entities 1.11: Paper's friction state, a player's
//! enchantment seed, credits and warden spawn tracker, the combat tracker of living entities,
//! a player's attack, attack strength, floating ticks, riptide spin and post effects, a mob's
//! experience reward and daylight. Each reads or runs the game's own state and code.

use hybrid_abi::entities::{ActionSpec, entity_action as action, prop};
use hybrid_abi::status;
use hybrid_abi::{Str, Value};
use hybrid_base::Vec3 as GameVec3;
use hybrid_game::entities::Entities;
use hybrid_game::survival::{
    CombatEntry, CombatTracker, DamageSource, DamageTypes, FallLocation,
};
use hybrid_nbt::{Compound, List, Tag};
use hybrid_world::entity::EntityId;

use super::entity_gaps::{boolean, flag, int, whole};
use super::player_props::any_entity;
use super::{PluginWorld, ReadWorld};

type Result<T> = std::result::Result<T, i32>;

fn ours(p: u32) -> bool {
    (prop::FRICTION_STATE..=prop::COMBAT_LAST_DAMAGE_TIME).contains(&p)
}

/// One of this module's properties, `None` for the others.
pub(super) fn get(w: &impl ReadWorld, entity: u128, p: u32) -> Option<Result<Value>> {
    ours(p).then(|| read(w.entities()?, entity, p))
}

fn read(ents: &Entities, entity: u128, p: u32) -> Result<Value> {
    let id = any_entity(ents, entity)?;
    if p == prop::FRICTION_STATE {
        return Ok(int(ents.friction(id).map_or(-1, i64::from)));
    }
    if p >= prop::COMBAT_IN {
        let (tracker, tick_count) = tracker(ents, id)?;
        return Ok(match p {
            prop::COMBAT_IN => flag(tracker.in_combat()),
            prop::COMBAT_TAKING_DAMAGE => flag(tracker.taking_damage()),
            prop::COMBAT_DURATION => int(i64::from(tracker.combat_duration(tick_count))),
            _ => int(i64::from(tracker.last_damage_time())),
        });
    }
    let s = &ents.player(id).ok_or(status::INVALID_ARGUMENT)?.survival;
    let warden = &s.warden_spawn_tracker;
    Ok(match p {
        prop::PLAYER_ENCHANTMENT_SEED => int(i64::from(s.xp.seed)),
        prop::PLAYER_SEEN_CREDITS => flag(s.portal.seen_credits),
        prop::PLAYER_WARDEN_LEVEL => int(i64::from(warden.warning_level)),
        prop::PLAYER_WARDEN_COOLDOWN => int(i64::from(warden.cooldown_ticks)),
        _ => int(i64::from(warden.ticks_since_last_warning)),
    })
}

/// The combat tracker of a living entity as `recheckStatus` leaves it now, and its
/// `tickCount`.
fn tracker(ents: &Entities, id: EntityId) -> Result<(CombatTracker, i32)> {
    if let Some(p) = ents.player(id) {
        let s = &p.survival;
        let mut t = s.combat.clone();
        t.recheck_status(s.tick_count, !s.is_dead_or_dying());
        return Ok((t, s.tick_count));
    }
    let m = ents.mob(id).ok_or(status::INVALID_ARGUMENT)?;
    let t = hybrid_game::mob::combat_tracker(ents, id).unwrap_or_default();
    Ok((t, m.tick_count))
}

/// Sets one of this module's properties, `None` for the others.
pub(super) fn set(w: &mut PluginWorld<'_>, entity: u128, p: u32, v: &Value) -> Option<Result<()>> {
    ours(p).then(|| write(w.0.entities_mut(), entity, p, v))
}

fn write(ents: &mut Entities, entity: u128, p: u32, v: &Value) -> Result<()> {
    let id = any_entity(ents, entity)?;
    if p == prop::FRICTION_STATE {
        let state = match whole(v)? {
            -1 => None,
            0 => Some(false),
            1 => Some(true),
            _ => return Err(status::INVALID_ARGUMENT),
        };
        ents.change_paper(id, |s| s.friction = state);
        return Ok(());
    }
    if p >= prop::COMBAT_IN {
        return Err(status::INVALID_ARGUMENT);
    }
    let s = &mut ents
        .player_mut(id)
        .ok_or(status::INVALID_ARGUMENT)?
        .survival;
    let warden = &mut s.warden_spawn_tracker;
    match p {
        prop::PLAYER_ENCHANTMENT_SEED => s.xp.seed = whole(v)?,
        prop::PLAYER_SEEN_CREDITS => s.portal.seen_credits = boolean(v)?,
        prop::PLAYER_WARDEN_LEVEL => warden.set_warning_level(whole(v)?),
        prop::PLAYER_WARDEN_COOLDOWN => warden.cooldown_ticks = whole(v)?.max(0),
        _ => warden.ticks_since_last_warning = whole(v)?.max(0),
    }
    Ok(())
}

/// The text an action takes ([`ActionSpec::data`]), empty when the record has none.
pub(super) fn data(spec: &ActionSpec) -> Result<&str> {
    let end = std::mem::offset_of!(ActionSpec, data) + size_of::<Str>();
    if (spec.size as usize) < end || spec.data.len == 0 {
        return Ok("");
    }
    // SAFETY: the plugin's string is valid for the call.
    let bytes = unsafe { spec.data.as_bytes() };
    std::str::from_utf8(bytes).map_err(|_| status::INVALID_ARGUMENT)
}

/// Runs one of this module's actions, `None` for the others.
pub(super) fn act(
    w: &mut PluginWorld<'_>,
    entity: u128,
    spec: &ActionSpec,
) -> Option<Result<Value>> {
    Some(match spec.action {
        action::PLAYER_ATTACK => {
            let target = spec.target.to_u128();
            super::entity_gap_acts::in_world(w, entity, |level, ents, env, cx, id| {
                let Some(to) = ents.store.by_uuid(target) else {
                    return false;
                };
                if ents.player(id).is_none() {
                    return false;
                }
                hybrid_game::mob::player_attack(level, ents, env, cx, id, to);
                true
            })
        }
        action::RESET_ATTACK_STRENGTH | action::RESET_FLYING_TICKS | action::WARDEN_WARN => {
            player_change(w.0.entities_mut(), entity, spec.action)
        }
        action::RIPTIDE => riptide(w, entity, spec),
        action::XP_REWARD => {
            let ents = w.0.entities_mut();
            any_entity(ents, entity).and_then(|id| {
                let m = ents.mob_mut(id).ok_or(status::INVALID_ARGUMENT)?;
                Ok(int(i64::from(hybrid_game::mob::experience_reward(m))))
            })
        }
        action::IN_DAYLIGHT => super::goals::with_mob(w, entity, |t| {
            Ok(flag(hybrid_game::mob::is_sun_burn_tick(t)))
        }),
        action::COMBAT_RESET => combat_reset(w.0.entities_mut(), entity),
        action::COMBAT_SET_ENTRIES => set_entries(w, entity, spec),
        action::COMBAT_SIGNIFICANT_FALL => {
            let types = &w.1.parts().world.level.damage_types;
            any_entity(w.0.entities(), entity)
                .and_then(|id| tracker(w.0.entities(), id))
                .map(|(t, _)| {
                    int(t
                        .significant_fall_index(types)
                        .and_then(|i| i64::try_from(i).ok())
                        .unwrap_or(-1))
                })
        }
        action::SET_POST_EFFECTS => set_post_effects(w.0.entities_mut(), entity, spec),
        _ => return None,
    })
}

/// A player's attack strength, floating ticks or warden warning.
fn player_change(ents: &mut Entities, entity: u128, what: u32) -> Result<Value> {
    let id = any_entity(ents, entity)?;
    let p = ents.player_mut(id).ok_or(status::INVALID_ARGUMENT)?;
    match what {
        action::RESET_ATTACK_STRENGTH => p.survival.attack_ticker = 0,
        action::RESET_FLYING_TICKS => p.connection.movement.floating.reset_ticks(),
        _ => p.survival.warden_spawn_tracker.increase_warning_level(),
    }
    Ok(flag(true))
}

/// `startAutoSpinAttack(ticks, damage, item)` with the plugin's item.
fn riptide(w: &mut PluginWorld<'_>, entity: u128, spec: &ActionSpec) -> Result<Value> {
    let c =
        hybrid_nbt::snbt::parse_compound(data(spec)?).map_err(|_| status::INVALID_ARGUMENT)?;
    let damage = match c.get("damage") {
        Some(Tag::Float(f)) => *f,
        Some(Tag::Double(d)) => {
            #[allow(clippy::cast_possible_truncation, reason = "Paper takes a float")]
            let f = *d as f32;
            f
        }
        _ => return Err(status::INVALID_ARGUMENT),
    };
    let item = c
        .get("item")
        .and_then(Tag::as_compound)
        .map(hybrid_item::item_nbt::stack_from_nbt)
        .unwrap_or_default();
    let ticks = i32::try_from(spec.arg).map_err(|_| status::INVALID_ARGUMENT)?;
    super::entity_gap_acts::in_world(w, entity, |_, ents, env, _, id| {
        let Some(index) = ents.player(id).map(|p| p.inventory.selected) else {
            return false;
        };
        hybrid_game::trident::start_spin_attack(ents, env, id, ticks, damage, item, index);
        true
    })
}

/// Paper's `resetCombatState`.
fn combat_reset(ents: &mut Entities, entity: u128) -> Result<Value> {
    let id = any_entity(ents, entity)?;
    if let Some(p) = ents.player_mut(id) {
        let tick_count = p.survival.tick_count;
        p.survival.combat.reset(tick_count);
        return Ok(flag(true));
    }
    let m = ents.mob(id).ok_or(status::INVALID_ARGUMENT)?;
    let tick_count = m.tick_count;
    if let Some(t) = ents.kinds_of_mut(id).and_then(|p| p.combat.get_mut(&id)) {
        t.reset(tick_count);
    }
    Ok(flag(true))
}

/// The location id of a fall location (`FallLocation.id`).
fn fall_id(f: FallLocation) -> &'static str {
    match f {
        FallLocation::Generic => "generic",
        FallLocation::Ladder => "ladder",
        FallLocation::Vines => "vines",
        FallLocation::WeepingVines => "weeping_vines",
        FallLocation::TwistingVines => "twisting_vines",
        FallLocation::Scaffolding => "scaffolding",
        FallLocation::OtherClimbable => "other_climbable",
        FallLocation::Water => "water",
    }
}

fn fall_of(id: &str) -> Option<FallLocation> {
    [
        FallLocation::Generic,
        FallLocation::Ladder,
        FallLocation::Vines,
        FallLocation::WeepingVines,
        FallLocation::TwistingVines,
        FallLocation::Scaffolding,
        FallLocation::OtherClimbable,
        FallLocation::Water,
    ]
    .into_iter()
    .find(|f| fall_id(*f) == id)
}

/// A combat entry as the SNBT compound of [`action::COMBAT_ENTRIES`].
fn entry_tag(ents: &Entities, types: &DamageTypes, e: &CombatEntry) -> Tag {
    let mut c = Compound::new();
    c.insert("type", types.get(e.source.kind).id.clone());
    let uuid = |id: Option<EntityId>| id.and_then(|i| ents.store.get(i)).map(|e| e.uuid());
    for (name, id) in [("causing", e.source.cause), ("direct", e.source.direct)] {
        if let Some(u) = uuid(id) {
            c.insert(name, Tag::uuid(u));
        }
    }
    if let Some(p) = e.source.position {
        c.insert(
            "pos",
            Tag::List(List(vec![
                Tag::Double(p.x),
                Tag::Double(p.y),
                Tag::Double(p.z),
            ])),
        );
    }
    c.insert("damage", Tag::Float(e.damage));
    if let Some(f) = e.fall_location {
        c.insert("fall_location", fall_id(f).to_owned());
    }
    c.insert("fall_distance", Tag::Float(e.fall_distance));
    Tag::Compound(c)
}

/// An entry from its SNBT compound; the entities of the source must be in this world.
fn entry_of(ents: &Entities, types: &DamageTypes, entry: &Compound) -> Result<DamageSource> {
    let kind = entry
        .get("type")
        .and_then(Tag::as_str)
        .and_then(|t| types.kind(t))
        .ok_or(status::INVALID_ARGUMENT)?;
    let entity = |name: &str| -> Result<Option<EntityId>> {
        match entry.get_uuid(name) {
            Some(uuid) => ents.store.by_uuid(uuid).map(Some).ok_or(status::NOT_FOUND),
            None => Ok(None),
        }
    };
    let (cause, direct) = (entity("causing")?, entity("direct")?);
    let position = match entry.get("pos") {
        Some(Tag::List(list)) => match list.0.as_slice() {
            [Tag::Double(x), Tag::Double(y), Tag::Double(z)] => Some(GameVec3::new(*x, *y, *z)),
            _ => None,
        },
        _ => None,
    };
    let cause_kind = cause
        .or(direct)
        .and_then(|id| ents.store.get(id))
        .and_then(|e| hybrid_game::mob::Kind::by_name(e.kind().name()));
    Ok(DamageSource {
        cause: cause.or(direct),
        direct,
        position: position.or_else(|| direct.and_then(|id| ents.store.get(id)).map(|e| e.pos())),
        cause_is_mob: cause_kind.is_some(),
        cause_name: cause_kind.map(hybrid_game::mob::Kind::translation_key),
        ..DamageSource::of(kind)
    })
}

fn number(c: &Compound, name: &str) -> f32 {
    match c.get(name) {
        Some(Tag::Float(f)) => *f,
        #[allow(clippy::cast_possible_truncation, reason = "the tracker keeps floats")]
        Some(Tag::Double(d)) => *d as f32,
        Some(t) => t.as_i64().map_or(0.0, |i| i as f32),
        None => 0.0,
    }
}

/// Paper's `setCombatEntries` and `addCombatEntry`.
fn set_entries(w: &mut PluginWorld<'_>, entity: u128, spec: &ActionSpec) -> Result<Value> {
    let tag = hybrid_nbt::snbt::parse(data(spec)?).map_err(|_| status::INVALID_ARGUMENT)?;
    let Tag::List(list) = tag else {
        return Err(status::INVALID_ARGUMENT);
    };
    let append = spec.arg == 1;
    let mut entries = Vec::with_capacity(list.0.len());
    super::entity_gap_acts::in_world(w, entity, |_, ents, env, _, _| {
        for t in &list.0 {
            let Some(c) = t.as_compound() else {
                return false;
            };
            let Ok(source) = entry_of(ents, env.types, c) else {
                return false;
            };
            entries.push(CombatEntry {
                source,
                damage: number(c, "damage"),
                fall_location: c
                    .get("fall_location")
                    .and_then(Tag::as_str)
                    .and_then(fall_of),
                fall_distance: number(c, "fall_distance"),
                names: hybrid_game::mob::source_names(ents, env, &source),
            });
        }
        true
    })?;
    let ents = w.0.entities_mut();
    let id = any_entity(ents, entity)?;
    let (mut t, tick_count) = tracker(ents, id)?;
    if append {
        let mut all = t.entries().to_vec();
        all.extend(entries);
        t.set_entries(all, tick_count);
    } else {
        t.set_entries(entries, tick_count);
    }
    if let Some(p) = ents.player_mut(id) {
        p.survival.combat = t;
    } else if let Some(kinds) = ents.kinds_of_mut(id) {
        kinds.combat.insert(id, t);
    }
    Ok(flag(true))
}

/// A player's post effects from the keys in the action's text.
fn set_post_effects(ents: &mut Entities, entity: u128, spec: &ActionSpec) -> Result<Value> {
    let keys: Vec<String> = data(spec)?
        .split(',')
        .filter(|k| !k.is_empty())
        .map(|k| hybrid_data::registry::qualify(k).into_owned())
        .collect();
    let id = any_entity(ents, entity)?;
    let p = ents.player_mut(id).ok_or(status::INVALID_ARGUMENT)?;
    if p.post_effects == keys {
        return Ok(flag(false));
    }
    p.post_effects = keys;
    hybrid_command_exec::send_post_effects(p);
    Ok(flag(true))
}

/// Runs one of this module's text actions, `None` for the others.
pub(super) fn act_text(
    w: &mut PluginWorld<'_>,
    entity: u128,
    spec: &ActionSpec,
) -> Option<Result<String>> {
    Some(match spec.action {
        action::COMBAT_ENTRIES => {
            let types = &w.1.parts().world.level.damage_types;
            let ents = w.0.entities();
            any_entity(ents, entity)
                .and_then(|id| tracker(ents, id))
                .map(|(t, _)| {
                    let list = t
                        .entries()
                        .iter()
                        .map(|e| entry_tag(ents, types, e))
                        .collect();
                    hybrid_nbt::snbt::to_string(&Tag::List(List(list)))
                })
        }
        action::COMBAT_DEATH_MESSAGE => death_message(w, entity),
        action::COMBAT_FALL_LOCATION => {
            let ents = w.0.entities();
            any_entity(ents, entity).and_then(|id| {
                let fall = if let Some(p) = ents.player(id) {
                    hybrid_game::survival::fall_location(&p.survival)
                } else {
                    let m = ents.mob(id).ok_or(status::INVALID_ARGUMENT)?;
                    m.fluids.in_water().then_some(FallLocation::Water)
                };
                Ok(fall.map(fall_id).unwrap_or_default().to_owned())
            })
        }
        action::POST_EFFECTS => {
            let ents = w.0.entities();
            any_entity(ents, entity).and_then(|id| {
                let p = ents.player(id).ok_or(status::INVALID_ARGUMENT)?;
                Ok(p.post_effects.join(","))
            })
        }
        _ => return None,
    })
}

/// `getDeathMessage` of the tracker with the entity's display name and its kill credit.
fn death_message(w: &mut PluginWorld<'_>, entity: u128) -> Result<String> {
    let (t, _) = any_entity(w.0.entities(), entity).and_then(|id| tracker(w.0.entities(), id))?;
    let mut out = None;
    super::entity_gap_acts::in_world(w, entity, |_, ents, env, _, id| {
        use hybrid_game::mob::attacker_name;
        let credit = if let Some(p) = ents.player(id) {
            // The name it hurt with while the credit is in another world.
            hybrid_game::survival::kill_credit(&p.survival)
                .and_then(|c| attacker_name(ents, env, c))
                .map(|a| a.name)
                .or_else(|| hybrid_game::survival::kill_credit_name(&p.survival))
        } else {
            ents.mob(id)
                .and_then(|m| m.last_hurt_by_player.or(m.last_hurt_by_mob))
                .and_then(|c| attacker_name(ents, env, c))
                .map(|a| a.name)
        };
        let victim = attacker_name(ents, env, id)
            .map_or_else(hybrid_protocol::text::Component::empty, |a| a.name);
        out = Some(t.death_message(env.types, victim, credit).to_json_string());
        true
    })?;
    out.ok_or(status::INVALID_ARGUMENT)
}
