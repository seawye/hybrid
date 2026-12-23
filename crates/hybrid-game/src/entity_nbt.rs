//! The parts of `Entity.load` / `saveWithoutId` that every kind has (flags, portal cooldown,
//! custom data), a mob's `DeathLootTable` and `attributes`, and how Vanilla reads numbers.
//!
//! Vanilla's `ValueInput` getters and the `Codec` number codecs take every numeric tag type
//! (`NumericTag`); a floating point value read as an integer is floored.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{
    BlockActions, BlockNbt, DecorationActions, Game, MobMissile, MobNbt, MobProjectile,
};
use hybrid_data::names;
use hybrid_item::effect::attribute::Attribute;

use hybrid_base::Vec3;
use hybrid_config::GameMode;
use hybrid_data::entity::{EntityTypeId, ids};
use hybrid_data::registry::qualify;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_world::entity::{EntityFlags, EntityId, Rotation};

use crate::state::Entities;
use hybrid_item::effect::MobEffect;

/// `NumericTag.doubleValue()`; `None` for other tags.
pub fn number(tag: &Tag) -> Option<f64> {
    // FloatTag.valueOf and DoubleTag.valueOf reuse positive zero for either sign.
    tag.as_f64().map(|v| if v == 0.0 { 0.0 } else { v })
}

/// `NumericTag.longValue()`: floating point values are floored.
pub fn long_value(tag: &Tag) -> Option<i64> {
    match tag {
        Tag::Float(_) | Tag::Double(_) => number(tag).map(|v| v.floor() as i64),
        _ => tag.as_i64(),
    }
}

/// `NumericTag.intValue()`: floating point values are floored (and saturate), a long keeps its
/// low bits.
pub fn int_value(tag: &Tag) -> Option<i32> {
    match tag {
        Tag::Float(_) | Tag::Double(_) => number(tag).map(|v| v.floor() as i32),
        _ => tag.as_i64().map(|v| v as i32),
    }
}

/// The integer under `key`.
pub fn get_int(tag: &Compound, key: &str) -> Option<i32> {
    tag.get(key).and_then(int_value)
}

/// The finite double under `key`.
pub fn get_double(tag: &Compound, key: &str) -> Option<f64> {
    tag.get(key).and_then(number).filter(|v| v.is_finite())
}

/// The finite float under `key`.
pub fn get_float(tag: &Compound, key: &str) -> Option<f32> {
    get_double(tag, key)
        .map(|v| v as f32)
        .filter(|v| v.is_finite())
}

/// `N` finite numbers: a list or array of any numeric type (`Codec.DOUBLE.listOf()`).
pub fn numbers<const N: usize>(tag: Option<&Tag>) -> Option<[f64; N]> {
    let values: Vec<f64> = match tag? {
        Tag::List(List(l)) => l.iter().map(number).collect::<Option<_>>()?,
        Tag::ByteArray(v) => v.iter().map(|&v| f64::from(v)).collect(),
        Tag::IntArray(v) => v.iter().map(|&v| f64::from(v)).collect(),
        Tag::LongArray(v) => v.iter().map(|&v| v as f64).collect(),
        _ => return None,
    };
    let values: [f64; N] = values.try_into().ok()?;
    values.iter().all(|v| v.is_finite()).then_some(values)
}

/// A position or motion (`Vec3.CODEC`).
pub fn vec3(tag: Option<&Tag>) -> Option<Vec3> {
    numbers::<3>(tag).map(|[x, y, z]| Vec3::new(x, y, z))
}

/// `Pos` of an entity, kept within the limits of `Entity.load`.
pub fn position(tag: &Compound) -> Option<Vec3> {
    vec3(tag.get("Pos")).map(clamp_position)
}

/// The limits `Entity.load` keeps a position within.
pub(crate) fn clamp_position(pos: Vec3) -> Vec3 {
    Vec3::new(
        pos.x.clamp(-3.000_051_2e7, 3.000_051_2e7),
        pos.y.clamp(-2.0e7, 2.0e7),
        pos.z.clamp(-3.000_051_2e7, 3.000_051_2e7),
    )
}

/// `Rotation` as yaw and pitch (`Vec2.CODEC`).
pub fn rotation(tag: Option<&Tag>) -> Option<(f32, f32)> {
    numbers::<2>(tag).map(|[y, x]| (y as f32, x as f32))
}

/// `Entity.load`: the head takes the stored yaw, then `setRot` keeps yaw and pitch `% 360`.
pub fn loaded_rotation(tag: &Compound) -> Rotation {
    let (y_rot, x_rot) = rotation(tag.get("Rotation")).unwrap_or_default();
    Rotation {
        y_rot: y_rot % 360.0,
        x_rot: x_rot % 360.0,
        y_head_rot: y_rot,
    }
}

/// `Entity.load`'s motion: a component beyond 10 becomes 0.
pub fn motion(tag: Option<&Tag>) -> Option<Vec3> {
    let clamp = |v: f64| if v.abs() > 10.0 { 0.0 } else { v };
    vec3(tag).map(|v| Vec3::new(clamp(v.x), clamp(v.y), clamp(v.z)))
}

/// The boolean `Entity` keys kept as entity flags.
const FLAG_KEYS: [(&str, EntityFlags); 5] = [
    ("Invulnerable", EntityFlags::INVULNERABLE),
    ("NoGravity", EntityFlags::NO_GRAVITY),
    ("Glowing", EntityFlags::GLOWING_TAG),
    ("CustomNameVisible", EntityFlags::NAME_VISIBLE),
    ("HasVisualFire", EntityFlags::VISUAL_FIRE),
];

/// The flag keys of `saveWithoutId` for an entity with `flags`: `Invulnerable` always, the
/// others when set.
pub fn save_flags(flags: EntityFlags, out: &mut Compound) {
    out.insert("Invulnerable", flags.contains(EntityFlags::INVULNERABLE));
    for (key, flag) in &FLAG_KEYS[1..] {
        if flags.contains(*flag) {
            out.insert(*key, true);
        }
    }
}

/// The keys [`load_base`] reads, copied out of an entity compound (loading consumes the
/// compound before the common keys are applied; the rest is not cloned).
pub fn base_keys(tag: &Compound) -> Compound {
    let mut out = Compound::new();
    let keys = FLAG_KEYS.iter().map(|(k, _)| *k).chain([
        "PortalCooldown",
        "data",
        "attributes",
        "DeathLootTable",
        "DeathLootTableSeed",
    ]);
    for key in keys {
        if let Some(v) = tag.get(key) {
            out.insert(key, v.clone());
        }
    }
    out
}

/// Whether the entity keeps its `Entity` state somewhere else: players (in their data) and
/// decorations (in their [`crate::decoration::Decor`]).
fn keeps_own_base(ents: &Entities, id: EntityId) -> bool {
    ents.decor(id).is_some() || ents.store.get(id).is_none_or(|e| e.kind() == ids::PLAYER)
}

/// The common `Entity` keys (and a mob's `DeathLootTable`) of `tag` on a live entity.
/// `complete`: `tag` is the entity's whole data (`/data merge`, `/summon`), so a missing key
/// resets its value like `Entity.load`; otherwise (loading a new entity) what the kind set up
/// when it was created stays.
pub fn load_base(ents: &mut Entities, id: EntityId, tag: &Compound, complete: bool) {
    if keeps_own_base(ents, id) {
        return;
    }
    let glowing_effect = ents
        .mob(id)
        .is_some_and(|m| m.effects.has(MobEffect::GLOWING));
    if let Some(mut e) = ents.store.get_mut(id) {
        // End crystals keep `Invulnerable` in their own data (the dragon fight changes it).
        let kind = e.as_ref().kind();
        let before = e.as_ref().flags();
        for (key, flag) in FLAG_KEYS {
            if flag == EntityFlags::INVULNERABLE && kind == ids::END_CRYSTAL {
                continue;
            }
            let value = tag.get_bool(key);
            if complete || value.is_some() {
                e.set_flags(flag, value.unwrap_or(false));
            }
        }
        let tagged = e.as_ref().flags().contains(EntityFlags::GLOWING_TAG);
        if complete || tag.get_bool("Glowing").is_some() {
            e.set_flags(EntityFlags::GLOWING, tagged || glowing_effect);
        }
        if e.as_ref().flags() != before {
            e.mark_data_dirty();
        }
    }
    let cooldown = get_int(tag, "PortalCooldown");
    if complete || cooldown.is_some() {
        let cooldown = cooldown.unwrap_or(0);
        if cooldown > 0 {
            if let Some(kinds) = ents.kinds_of_mut(id) {
                kinds.portals.entry(id).or_default().cooldown = cooldown;
            }
        } else if let Some(p) = ents.kinds_of_mut(id).and_then(|p| p.portals.get_mut(&id)) {
            p.cooldown = 0;
        }
    }
    let mut extra = ents.extra(id).cloned().unwrap_or_default();
    match tag.get("data") {
        Some(Tag::Compound(c)) => extra.data = (!c.is_empty()).then(|| c.clone()),
        _ if complete => extra.data = None,
        _ => {}
    }
    if let Some(kind) = ents.mob(id).map(|m| m.kind) {
        extra.attributes.read(kind, tag.get("attributes"));
        match tag.get("DeathLootTable").and_then(Tag::as_str) {
            Some(table) => {
                extra.death_loot_table = Some(qualify(table).into_owned());
            }
            None if complete => extra.death_loot_table = None,
            None => {}
        }
        let seed = tag.get("DeathLootTableSeed").and_then(long_value);
        if complete || seed.is_some() {
            extra.death_loot_seed = seed.unwrap_or(0);
        }
    }
    ents.set_extra(id, extra);
}

/// Adds what [`load_base`] keeps to the saved data of a live entity.
pub fn save_base(ents: &Entities, id: EntityId, out: &mut Compound) {
    if keeps_own_base(ents, id) {
        return;
    }
    let Some(e) = ents.store.get(id) else {
        return;
    };
    let flags = e.flags();
    for (key, flag) in FLAG_KEYS {
        if flags.contains(flag) {
            out.insert(key, true);
        } else if matches!(e.kind(), ids::ITEM | ids::FALLING_BLOCK | ids::TNT) {
            // Their saved data starts from the loaded one: a cleared flag goes.
            if flag == EntityFlags::INVULNERABLE {
                out.insert(key, false);
            } else {
                out.remove(key);
            }
        }
    }
    let cooldown = ents
        .kinds_of(id)
        .and_then(|p| p.portals.get(&id))
        .map_or(0, |p| p.cooldown);
    out.insert("PortalCooldown", cooldown);
    let extra = ents.extra(id);
    match extra.and_then(|x| x.data.clone()) {
        Some(data) => out.insert("data", data),
        None => {
            out.remove("data");
        }
    }
    if ents.mob(id).is_some()
        && let Some(x) = extra
    {
        x.attributes.save(out);
        if let Some(table) = &x.death_loot_table {
            out.insert("DeathLootTable", table.clone());
        }
        if x.death_loot_seed != 0 {
            out.insert("DeathLootTableSeed", x.death_loot_seed);
        }
    }
}

/// `isInvulnerableToBase`'s `Invulnerable` part: damage that neither bypasses it nor comes
/// from a player in creative mode.
pub fn invulnerable_to(
    ents: &Entities,
    types: &crate::state::damage::DamageTypes,
    id: EntityId,
    source: &crate::state::damage::DamageSource,
) -> bool {
    is_invulnerable(ents, id)
        && !types.is(
            source.kind,
            crate::state::damage::tag::BYPASSES_INVULNERABILITY,
        )
        && !source
            .cause
            .and_then(|c| ents.player(c))
            .is_some_and(|p| p.game_mode == hybrid_config::GameMode::Creative)
}

/// `Entity.isInvulnerable`: the `Invulnerable` tag or a mob's `invulnerable_time`.
pub fn is_invulnerable(ents: &Entities, id: EntityId) -> bool {
    ents.store
        .get(id)
        .is_some_and(|e| e.flags().contains(EntityFlags::INVULNERABLE))
        || ents.mob(id).is_some_and(|m| m.invulnerable_time > 0)
        || ents.player(id).is_some_and(|p| p.survival.invulnerable)
}

fn vec3_list(v: Vec3) -> Tag {
    Tag::List(List(vec![
        Tag::Double(v.x),
        Tag::Double(v.y),
        Tag::Double(v.z),
    ]))
}

/// `Entity.saveWithoutId` (`NbtPredicate.getEntityTagToCompare`, `/data get entity`) for the data the server keeps for every entity, with the kind's own
/// data for players and items.
pub fn save_full(
    data: Option<&hybrid_gamedata::GameData>,
    entities: &Entities,
    id: EntityId,
) -> Option<Compound> {
    let mut nbt = save_own(data, entities, id)?;
    // Paper's `Entity.saveWithoutId`.
    entities.save_spawn_info(id, &mut nbt);
    // `Leashable.writeLeashData`: the holder, a knot by its block.
    if let Some(h) = entities.leash_holder(id)
        && let Some(holder) = entities.store.get(h)
    {
        let leash = if let Some(k) = entities.knot(h) {
            Tag::IntArray(vec![k.pos.x, k.pos.y, k.pos.z])
        } else {
            let mut c = Compound::new();
            c.insert("UUID", Tag::uuid(holder.uuid()));
            Tag::Compound(c)
        };
        nbt.insert("leash", leash);
    }
    // `saveWithoutId`: the passengers as `saveAsPassenger` writes them (players are left out).
    let passengers: Vec<Tag> = entities
        .passengers_of(id)
        .iter()
        .filter(|&&p| entities.player(p).is_none())
        .filter_map(|&p| {
            let kind = entities.store.get(p)?.kind();
            let mut c = Compound::new();
            c.insert("id", Tag::String(kind.name().to_owned()));
            c.insert_all(&save_full(data, entities, p)?);
            Some(Tag::Compound(c))
        })
        .collect();
    if !passengers.is_empty() {
        nbt.insert("Passengers", Tag::List(List(passengers)));
    }
    Some(nbt)
}

/// The attribute instances every joined player has in `AttributeMap.pack` (looked up from its
/// first tick and packets on: speed, reach, waypoint range), added with their base values when
/// the player's own list lacks them.
fn add_player_attributes(out: &mut Compound, kind: EntityTypeId) {
    const CREATED: [&str; 4] = [
        names::attribute::ENTITY_INTERACTION_RANGE,
        names::attribute::MOVEMENT_SPEED,
        names::attribute::WAYPOINT_TRANSMIT_RANGE,
        names::attribute::BLOCK_INTERACTION_RANGE,
    ];
    let mut list = match out.remove("attributes") {
        Some(Tag::List(List(l))) => l,
        _ => Vec::new(),
    };
    for name in CREATED {
        let has = list.iter().any(
            |t| matches!(t, Tag::Compound(c) if c.get("id").and_then(Tag::as_str) == Some(name)),
        );
        if let (false, Some(a)) = (has, Attribute::by_name(name)) {
            let mut c = Compound::new();
            c.insert("id", name);
            c.insert("base", a.base_of(kind));
            list.push(Tag::Compound(c));
        }
    }
    out.insert("attributes", List(list));
}

/// The whole stored data of the kinds the server keeps it for: decorations, mobs (armor
/// stands and mannequins too), minecarts, boats (the leash comes from `save_full`), arrows
/// and other missiles.
fn save_stored(
    data: Option<&hybrid_gamedata::GameData>,
    entities: &Entities,
    id: EntityId,
) -> Option<Compound> {
    let e = entities.store.get(id)?;
    Game::decoration_save(entities, id)
        .or_else(|| entities.mob(id).map(|m| Game::save_mob(data, &e, m)))
        .or_else(|| entities.minecart(id).map(|m| Game::save_minecart(&e, m)))
        .or_else(|| entities.boat(id).map(|b| Game::save_boat(&e, b, None)))
        .or_else(|| {
            let owner =
                |o: Option<EntityId>| o.and_then(|o| entities.store.get(o)).map(|o| o.uuid());
            if Game::is_arrow_kind(e.kind()) {
                let a = entities.arrow(id)?;
                Some(Game::save_arrow(&e, a, owner(a.owner)))
            } else {
                let d = entities.missile(id)?;
                Some(with_entity_keys(Game::missile_save(&e, d, owner(d.owner))))
            }
        })
        .or_else(|| entities.experience_orb(id).map(|o| Game::save_orb(&e, o)))
        .or_else(|| {
            entities
                .cloud(id)
                .map(|c| with_entity_keys(Game::save_cloud(&e, c)))
        })
        .or_else(|| {
            entities
                .special(id)
                .and_then(|s| Game::save_special(&e, s))
                .map(with_entity_keys)
        })
}

/// `Entity.saveWithoutId`'s keys a kind's own saver leaves out, as the live data of an entity
/// without them showed them before.
fn with_entity_keys(mut out: Compound) -> Compound {
    for (key, value) in [
        ("fall_distance", Tag::Double(0.0)),
        ("Fire", Tag::Short(0)),
        ("Air", Tag::Short(300)),
    ] {
        if out.get(key).is_none() {
            out.insert(key, value);
        }
    }
    out
}

/// [`save_full`] without the passengers.
fn save_own(
    data: Option<&hybrid_gamedata::GameData>,
    entities: &Entities,
    id: EntityId,
) -> Option<Compound> {
    if let Some(mut full) = save_stored(data, entities, id) {
        full.remove("id");
        save_base(entities, id, &mut full);
        if let Some(tags) = entities.tags_nbt(id) {
            full.insert("Tags", tags);
        }
        return Some(full);
    }
    let e = entities.store.get(id)?;
    let mut out = Compound::new();
    out.insert("Pos", vec3_list(e.pos()));
    out.insert("Motion", vec3_list(e.velocity()));
    let rot = e.rot();
    out.insert(
        "Rotation",
        Tag::List(List(vec![Tag::Float(rot.y_rot), Tag::Float(rot.x_rot)])),
    );
    out.insert("fall_distance", Tag::Double(0.0));
    out.insert("Fire", Tag::Short(0));
    out.insert("Air", Tag::Short(300));
    out.insert(
        "OnGround",
        Tag::Byte(i8::from(e.flags().contains(EntityFlags::ON_GROUND))),
    );
    save_flags(e.flags(), &mut out);
    // `Player.addAdditionalSaveData`: the entities on the shoulders.
    if let Some(p) = entities.player(id) {
        p.survival.shoulders.save(&mut out);
    }
    out.insert("PortalCooldown", Tag::Int(0));
    out.insert("UUID", Tag::uuid(e.uuid()));
    save_base(entities, id, &mut out);
    if let Some(tags) = entities.tags_nbt(id) {
        out.insert("Tags", tags);
    }
    if e.kind() == ids::PLAYER
        && let Some(p) = entities.player(id)
    {
        p.survival.save(&mut out);
        add_player_attributes(&mut out, e.kind());
        p.inventory.save(&mut out);
        out.insert("playerGameType", Tag::Int(game_type(p.game_mode)));
        if let Some(prev) = p.previous_game_mode {
            out.insert("previousPlayerGameType", Tag::Int(game_type(prev)));
        }
        // `ServerPlayer.addAdditionalSaveData`'s other live state.
        out.insert(
            "FallFlying",
            Tag::Byte(i8::from(e.flags().contains(EntityFlags::FALL_FLYING))),
        );
        out.insert(
            "abilities",
            Tag::Compound(abilities_nbt(
                &p.survival.abilities,
                p.survival.flying,
                Compound::new(),
            )),
        );
        out.insert("recipeBook", p.recipe_book.save());
        if !entities.dimension.is_empty() {
            out.insert("Dimension", &*entities.dimension);
        }
        // `LivingEntity.addAdditionalSaveData`: an empty brain and the impulse grace time.
        let mut brain = Compound::new();
        brain.insert("memories", Compound::new());
        out.insert("Brain", brain);
        out.insert("current_impulse_context_reset_grace_time", Tag::Int(0));
        // `LivingEntity.addAdditionalSaveData`: the mob that hurt the player last.
        if let Some((attacker, tick)) = p.survival.last_hurt_by_mob
            && let Some(uuid) = last_hurt_by_mob_uuid(p, entities, attacker)
        {
            out.insert("last_hurt_by_mob", Tag::uuid(uuid));
            out.insert(
                "ticks_since_last_hurt_by_mob",
                Tag::Int(p.survival.tick_count.wrapping_sub(tick)),
            );
        }
        out.insert(
            "post_effects",
            Tag::List(List(
                p.post_effects
                    .iter()
                    .map(|e| Tag::String(e.clone()))
                    .collect(),
            )),
        );
        // `NbtPredicate.getEntityTagToCompare`: the selected item of a player.
        let selected = p.inventory.selected_item();
        if !selected.is_empty() {
            out.insert(
                "SelectedItem",
                Tag::Compound(crate::inventory::stack_to_nbt(selected)),
            );
        }
    } else if e.kind() == ids::ITEM
        && let Some(item) = entities.item(id)
    {
        out.insert(
            "Item",
            Tag::Compound(crate::inventory::stack_to_nbt(&item.stack)),
        );
        out.insert("Health", Tag::Short(item.health));
        out.insert(
            "Fire",
            Tag::Short(item.fire_ticks.clamp(0, i32::from(i16::MAX)) as i16),
        );
        out.insert("Age", Tag::Short(item.age));
        out.insert("PickupDelay", Tag::Short(item.pickup_delay));
        if let Some(name) = item.custom_name.as_deref().and_then(component_tag) {
            out.insert("CustomName", name);
        }
        if let Some(owner) = item.target {
            out.insert("Owner", Tag::uuid(owner));
        }
        if let Some(thrower) = item.thrower {
            out.insert("Thrower", Tag::uuid(thrower));
        }
    } else if let Some(f) = entities.falling_block(id) {
        Game::save_data(f, &mut out);
    } else if let Some(tnt) = entities.primed_tnt(id) {
        // `PrimedTnt.addAdditionalSaveData`.
        out.insert("fuse", Tag::Short(tnt.fuse as i16));
        out.insert("fall_distance", Tag::Double(tnt.fall_distance));
        out.insert("block_state", Game::write_state_codec(tnt.state));
        if tnt.explosion_power.to_bits() != 4.0_f32.to_bits() {
            out.insert("explosion_power", Tag::Float(tnt.explosion_power));
        }
        if let Some(owner) = tnt.owner.and_then(|o| entities.store.get(o)) {
            out.insert("owner", Tag::uuid(owner.uuid()));
        }
    }
    Some(out)
}

fn game_type(mode: GameMode) -> i32 {
    match mode {
        GameMode::Survival => 0,
        GameMode::Creative => 1,
        GameMode::Adventure => 2,
        GameMode::Spectator => 3,
    }
}

/// `Abilities.Packed.CODEC` of a player's abilities with the flying state over `out` (the
/// saved compound keeps its unknown keys).
pub fn abilities_nbt(
    abilities: &crate::state::survival::player::Abilities,
    flying: bool,
    out: Compound,
) -> Compound {
    abilities.save(flying, out)
}

/// The UUID of the mob that hurt player `p` last (its `EntityReference`): the remembered one,
/// also while the mob is gone, else the entity's.
pub fn last_hurt_by_mob_uuid(
    p: &crate::state::PlayerData,
    entities: &Entities,
    attacker: Option<EntityId>,
) -> Option<u128> {
    if p.survival.last_hurt_by_mob_uuid != 0 {
        return Some(p.survival.last_hurt_by_mob_uuid);
    }
    entities.store.get(attacker?).map(|a| a.uuid())
}
/// A text component of a `custom_name` component value (network NBT) as an NBT tag.
pub fn component_tag(encoded: &[u8]) -> Option<Tag> {
    let mut input = encoded;
    let mut budget = hybrid_nbt::read::Budget::new(1 << 16, 64);
    hybrid_nbt::read::read_network(&mut input, &mut budget)
        .ok()
        .flatten()
}
/// The `custom_name` component value (network NBT) of a text component NBT tag.
pub fn tag_component(tag: &Tag) -> Option<Box<[u8]>> {
    let mut out = Vec::new();
    hybrid_nbt::write::write_network(tag, &mut out).ok()?;
    Some(out.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_stays_within_the_limits_of_a_loaded_entity() {
        let tag = Compound::new().with("Pos", vec3_list(Vec3::new(1.0e300, -1.0e9, -4.0e7)));
        let limit = 3.000_051_2e7;
        assert_eq!(position(&tag), Some(Vec3::new(limit, -2.0e7, -limit)));
        let tag = Compound::new().with("Pos", vec3_list(Vec3::new(1.5, 64.0, -2.5)));
        assert_eq!(position(&tag), Some(Vec3::new(1.5, 64.0, -2.5)));
    }
}
