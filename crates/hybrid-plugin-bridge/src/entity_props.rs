//! Typed entity properties, custom names, passengers (`/ride`) and attributes (`/attribute`) of
//! the world a plugin call runs on.
//!
//! Properties use the fields the game keeps for players and mobs; decorations and armor stands
//! take their flags through their entity data as `/data merge` does, and a change the entity
//! does not keep is refused rather than faked.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use super::ReadWorld;
use hybrid_abi::entities::prop as p;
use hybrid_abi::entities::{attribute_op, item_use_end};
use hybrid_abi::{hand, status};
use hybrid_data::entity::{ATTRIBUTES, ids};
use hybrid_data::registry::qualify;
use hybrid_game::effect::{MobEffect, Operation, attribute::Attribute};
use hybrid_game::entities::Entities;
use hybrid_game::player::using;
use hybrid_plugin_host::Text;
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_protocol::text::Component;
use hybrid_world::entity::{EntityFlags, EntityId};

use super::PluginWorld;
use super::player_props::{any_entity, float, whole};

type Result<T> = std::result::Result<T, i32>;

/// The longest custom name (its network NBT) a plugin may set: what a name reads back with.
const MAX_NAME_BYTES: usize = (1 << 16) - 1;

fn flag(on: bool) -> f64 {
    if on { 1.0 } else { 0.0 }
}

/// A decoration or an armor stand (mannequin): entities whose flags live in their own data.
fn decor_like(entities: &Entities, id: EntityId) -> bool {
    entities.decor(id).is_some()
        || entities
            .mob(id)
            .is_some_and(|m| hybrid_game::decoration::is_stand(m.kind))
}

/// The shared flag (synched data 0) of a settable flag property: crouching, sprinting, fall
/// flying, swimming. Vanilla's next tick may end the state again (players' input, gliding
/// without elytra, swimming out of water).
fn shared_flag(prop: u32) -> Option<EntityFlags> {
    Some(match prop {
        p::SNEAKING => EntityFlags::CROUCHING,
        p::SPRINTING => EntityFlags::SPRINTING,
        p::GLIDING => EntityFlags::FALL_FLYING,
        p::SWIMMING => EntityFlags::SWIMMING,
        _ => return None,
    })
}

/// The entity data key of a flag decorations and armor stands keep.
fn decor_key(prop: u32) -> Option<&'static str> {
    Some(match prop {
        p::NO_GRAVITY => "NoGravity",
        p::SILENT => "Silent",
        p::GLOWING => "Glowing",
        p::INVULNERABLE => "Invulnerable",
        p::CUSTOM_NAME_VISIBLE => "CustomNameVisible",
        p::INVISIBLE => "Invisible",
        _ => return None,
    })
}

/// A flag of a decoration or armor stand from its entity data.
fn decor_flag(
    game_data: Option<&hybrid_gamedata::GameData>,
    entities: &Entities,
    id: EntityId,
    key: &str,
) -> Result<f64> {
    let data = hybrid_command_exec::entity_nbt(game_data, entities, id).ok_or(status::NOT_FOUND)?;
    Ok(flag(data.get_bool_or(key, false)))
}

/// Sets a flag of a decoration or armor stand as `/data merge entity` would; `UNSUPPORTED`
/// when the entity does not keep it.
fn set_decor_flag(
    seeds: &hybrid_game::seeds::Seeds,
    data: Option<&hybrid_gamedata::GameData>,
    entities: &mut Entities,
    id: EntityId,
    key: &str,
    on: bool,
) -> Result<()> {
    let old = hybrid_command_exec::entity_nbt(data, entities, id).ok_or(status::NOT_FOUND)?;
    if old.get_bool_or(key, false) == on {
        return Ok(());
    }
    let mut new = old.clone();
    new.insert(key, on);
    hybrid_command_exec::apply_entity_nbt(seeds, data, entities, id, &new)
        .map_err(|_| status::INVALID_ARGUMENT)?;
    let now = hybrid_command_exec::entity_nbt(data, entities, id).ok_or(status::NOT_FOUND)?;
    if now.get_bool_or(key, false) == on {
        Ok(())
    } else {
        Err(status::UNSUPPORTED)
    }
}

/// The portal cooldown of a player or another entity.
fn portal_cooldown(entities: &Entities, id: EntityId) -> i32 {
    match entities.player(id) {
        Some(p) => p.survival.portal.cooldown,
        None => entities
            .kinds_of(id)
            .and_then(|p| p.portals.get(&id))
            .map_or(0, |p| p.cooldown),
    }
}

pub(super) fn entity_get(w: &impl ReadWorld, entity: u128, prop: u32) -> Result<f64> {
    let entities = w.entities()?;
    let id = any_entity(entities, entity)?;
    let entity_ref = entities.store.get(id).ok_or(status::NOT_FOUND)?;
    if let Some(r) = super::npcs::get(entities, id, prop) {
        return r;
    }
    if let Some(r) = super::hurt_props::get(entities, id, prop) {
        return r;
    }
    if let Some(r) = super::mob_props::get(entities, id, prop) {
        return r;
    }
    if let Some(r) = super::paper_props::get(entities, id, prop) {
        return r;
    }
    match prop {
        p::NETWORK_ID => return Ok(f64::from(entity_ref.network_id().0)),
        p::WIDTH => return Ok(f64::from(entity_ref.dims().width)),
        p::HEIGHT => return Ok(f64::from(entity_ref.dims().height)),
        _ => {}
    }
    let flags = entity_ref.flags();
    match prop {
        p::ON_GROUND => return Ok(flag(flags.contains(EntityFlags::ON_GROUND))),
        p::SNEAKING => return Ok(flag(flags.contains(EntityFlags::CROUCHING))),
        p::SPRINTING => return Ok(flag(flags.contains(EntityFlags::SPRINTING))),
        p::GLIDING => return Ok(flag(flags.contains(EntityFlags::FALL_FLYING))),
        p::SWIMMING => return Ok(flag(flags.contains(EntityFlags::SWIMMING))),
        p::PORTAL_COOLDOWN => return Ok(f64::from(portal_cooldown(entities, id))),
        _ => {}
    }
    if let Some(key) = decor_key(prop)
        && decor_like(entities, id)
    {
        return decor_flag(crate::game_data_of(w).as_deref(), entities, id, key);
    }
    match prop {
        p::NO_GRAVITY => return Ok(flag(flags.contains(EntityFlags::NO_GRAVITY))),
        p::INVISIBLE => return Ok(flag(flags.contains(EntityFlags::INVISIBLE))),
        p::GLOWING => return Ok(flag(flags.contains(EntityFlags::GLOWING_TAG))),
        _ => {}
    }
    if let Some(s) = entities
        .player(id)
        .map(|p| &p.survival)
        .or_else(|| w.lent_attributes(entity).map(|lent| lent.survival))
    {
        return Ok(match prop {
            p::HEALTH | p::MAX_HEALTH | p::AIR | p::FIRE_TICKS => {
                super::player_props::player_get(w, entity, prop)?
            }
            p::ABSORPTION => f64::from(s.absorption),
            p::FREEZE_TICKS => f64::from(s.ticks_frozen),
            p::FALL_DISTANCE => s.fall_distance,
            p::TICKS_LIVED => f64::from(s.tick_count),
            p::ITEM_USE_HAND => s.using_item.map_or(-1.0, |u| match u.hand {
                Hand::MainHand => f64::from(hand::MAIN),
                Hand::OffHand => f64::from(hand::OFF),
            }),
            p::ITEM_USE_REMAINING => f64::from(
                s.using_item
                    .map_or(0, |u| u.duration.saturating_sub(u.ticks)),
            ),
            p::ITEM_USE_START | p::ITEM_USE_END => 0.0,
            p::SILENT => flag(s.silent),
            p::INVULNERABLE => flag(s.invulnerable),
            p::CUSTOM_NAME_VISIBLE => flag(flags.contains(EntityFlags::NAME_VISIBLE)),
            _ => return Err(status::INVALID_ARGUMENT),
        });
    }
    if let Some(m) = entities.mob(id) {
        return Ok(match prop {
            p::HEALTH => f64::from(m.health),
            p::MAX_HEALTH => live_max_health(entities, id).unwrap_or(m.attrs.max_health),
            p::ABSORPTION => f64::from(m.absorption),
            p::FIRE_TICKS => f64::from(m.fire_ticks),
            p::FREEZE_TICKS => f64::from(m.ticks_frozen),
            p::AIR => f64::from(m.air),
            p::FALL_DISTANCE => m.fall_distance,
            p::SILENT => flag(m.silent),
            p::NO_AI => flag(m.no_ai),
            p::PERSISTENT => flag(m.persistent),
            p::AGE if m.kind.ageable() => f64::from(m.age),
            p::READY_TO_SHEAR => flag(hybrid_game::mob::shear_ready(
                crate::game_data_of(w).as_deref(),
                m,
            )),
            p::TICKS_LIVED => f64::from(m.tick_count),
            // Mobs use their bow or crossbow in the main hand.
            p::ITEM_USE_HAND if m.using_item >= 0 => f64::from(hand::MAIN),
            p::ITEM_USE_HAND => -1.0,
            p::ITEM_USE_END => 0.0,
            // `Entity.isInvulnerable`: the `Invulnerable` tag (`invulnerable_time` is not part of it).
            p::INVULNERABLE => flag(flags.contains(EntityFlags::INVULNERABLE)),
            p::CUSTOM_NAME_VISIBLE => flag(flags.contains(EntityFlags::NAME_VISIBLE)),
            _ => return Err(status::INVALID_ARGUMENT),
        });
    }
    match (prop, entities.decor(id)) {
        (p::TICKS_LIVED, Some(d)) => Ok(f64::from(d.tick_count)),
        (p::TICKS_LIVED, None) => entities
            .primed_tnt(id)
            .map(|t| f64::from(t.tick_count))
            .or_else(|| object_field(entities, id, prop))
            .ok_or(status::INVALID_ARGUMENT),
        _ => object_base(w, entities, id, prop),
    }
}

/// The `Entity` fields every other entity (items, vehicles, projectiles ...) has, as its
/// saved data shows them (`Entity.saveWithoutId`: the values the server keeps for it).
fn object_base(w: &impl ReadWorld, entities: &Entities, id: EntityId, prop: u32) -> Result<f64> {
    if let Some(value) = object_field(entities, id, prop) {
        return Ok(value);
    }
    let key = match prop {
        p::FIRE_TICKS => "Fire",
        p::FREEZE_TICKS => "TicksFrozen",
        p::FALL_DISTANCE => "fall_distance",
        p::SILENT => "Silent",
        p::INVULNERABLE => "Invulnerable",
        p::CUSTOM_NAME_VISIBLE => "CustomNameVisible",
        _ => return Err(status::INVALID_ARGUMENT),
    };
    let data = hybrid_command_exec::entity_nbt(crate::game_data_of(w).as_deref(), entities, id)
        .ok_or(status::NOT_FOUND)?;
    Ok(data
        .get(key)
        .and_then(hybrid_nbt::Tag::as_f64)
        .unwrap_or(0.0))
}

/// The fire, fall and age of an item, minecart or boat as the server keeps them.
fn object_field(entities: &Entities, id: EntityId, prop: u32) -> Option<f64> {
    let (fire, fall, ticks) = if let Some(i) = entities.item(id) {
        (i.fire_ticks, i.fall_distance, f64::from(i.tick_count))
    } else if let Some(m) = entities.minecart(id) {
        (m.fire_ticks, m.fall_distance, f64::from(m.tick_count))
    } else {
        let b = entities.boat(id)?;
        (b.fire_ticks, b.fall_distance, f64::from(b.tick_count))
    };
    match prop {
        p::FIRE_TICKS => Some(f64::from(fire)),
        p::FALL_DISTANCE => Some(fall),
        p::TICKS_LIVED => Some(ticks),
        _ => None,
    }
}

/// `setFireTicks`, `setFallDistance`, `setTicksLived` and `setInvulnerable` of an item,
/// minecart or boat (`None`: not one of them, or another field).
fn set_object(entities: &mut Entities, id: EntityId, prop: u32, value: f64) -> Option<Result<()>> {
    // A hanging or display entity keeps its fire among the stored fields it does not model.
    if prop == p::FIRE_TICKS
        && let Some(d) = entities.decor_mut(id)
    {
        return Some(whole(value, i32::MIN..=i32::MAX).map(|fire| {
            d.extra.insert("Fire", fire.clamp(-32768, 32767) as i16);
        }));
    }
    if !matches!(
        prop,
        p::FIRE_TICKS | p::FALL_DISTANCE | p::TICKS_LIVED | p::INVULNERABLE
    ) || (entities.item(id).is_none()
        && entities.minecart(id).is_none()
        && entities.boat(id).is_none())
    {
        return None;
    }
    Some(set_object_field(entities, id, prop, value))
}

fn set_object_field(entities: &mut Entities, id: EntityId, prop: u32, value: f64) -> Result<()> {
    if prop == p::INVULNERABLE {
        // `Entity.setInvulnerable`: the `Invulnerable` tag their hurt checks read.
        let on = whole(value, 0..=1)? == 1;
        let mut e = entities.store.get_mut(id).ok_or(status::NOT_FOUND)?;
        e.set_flags(EntityFlags::INVULNERABLE, on);
        return Ok(());
    }
    let fire = whole(value, i32::MIN..=i32::MAX);
    let ticks = whole(value, 0..=i32::MAX);
    if prop == p::FALL_DISTANCE && value < 0.0 {
        return Err(status::INVALID_ARGUMENT);
    }
    if let Some(i) = entities.item_mut(id) {
        match prop {
            p::FIRE_TICKS => i.fire_ticks = fire?,
            p::FALL_DISTANCE => i.fall_distance = value,
            _ => {
                let ticks = ticks?;
                i.tick_count = ticks.unsigned_abs();
                // `CraftItem.setTicksLived`: also the age it despawns at.
                if i.age != hybrid_game::item_entity::UNLIMITED_LIFETIME {
                    i.age = i16::try_from(ticks).unwrap_or(i16::MAX);
                }
            }
        }
    } else if let Some(m) = entities.minecart_mut(id) {
        match prop {
            p::FIRE_TICKS => m.fire_ticks = fire?,
            p::FALL_DISTANCE => m.fall_distance = value,
            _ => m.tick_count = ticks?,
        }
    } else {
        let b = entities.boat_mut(id).ok_or(status::NOT_FOUND)?;
        match prop {
            p::FIRE_TICKS => b.fire_ticks = fire?,
            p::FALL_DISTANCE => b.fall_distance = value,
            _ => b.tick_count = ticks?,
        }
    }
    Ok(())
}

pub(super) fn set_glowing(entities: &mut Entities, id: EntityId, on: bool) -> Result<()> {
    let glowing_effect = if let Some(mob) = entities.mob_mut(id) {
        if hybrid_game::decoration::is_stand(mob.kind) {
            hybrid_game::decoration::stand_state_mut(mob).glowing = on;
        }
        mob.effects.has(MobEffect::GLOWING)
    } else if entities.store.get(id).ok_or(status::NOT_FOUND)?.kind() == ids::PLAYER {
        let player = entities.player(id).ok_or(status::WRONG_OWNER)?;
        player.survival.effects.has(MobEffect::GLOWING)
    } else {
        false
    };
    set_lent_glowing(entities, id, on, glowing_effect)
}

pub(super) fn set_lent_glowing(
    entities: &mut Entities,
    id: EntityId,
    on: bool,
    glowing_effect: bool,
) -> Result<()> {
    let decor = entities.decor(id).is_some();
    let mut e = entities.store.get_mut(id).ok_or(status::NOT_FOUND)?;
    if !decor {
        e.set_flags(EntityFlags::GLOWING_TAG, on);
    }
    e.set_flags(EntityFlags::GLOWING, on || glowing_effect);
    Ok(())
}

#[test]
fn glowing_tag_and_effect_control_the_client_outline() {
    use hybrid_game::effect::EffectInstance;
    use hybrid_game::hooks::HookWorld;
    use hybrid_game::player::all_entity_data;
    use hybrid_nbt::Tag;

    let stacks = crate::items::Stacks::default();
    let mut level = crate::test_level::flat_level();
    for (uuid, kind) in [(1, "cow"), (2, "armor_stand"), (3, "item_display")] {
        let tag = crate::entities::parse_snbt("{Pos:[0.5d,-59.0d,0.5d]}")
            .expect("entity")
            .with("id", Tag::String(qualify(kind).into_owned()))
            .with("UUID", Tag::uuid(uuid));
        assert!(level.load_entity(tag), "{kind}");
        let id = level.entities.store.by_uuid(uuid).expect("spawned");
        for (on, effect) in [(true, false), (false, false), (true, false), (false, true)] {
            if effect {
                if kind == "item_display" {
                    break;
                }
                let fx = level.entities.effects_mut(id).expect("living entity");
                fx.force_add(EffectInstance::new(MobEffect::GLOWING, 100, 0));
            }
            level.entities.store.clear_sync_flags();
            set_glowing(&mut level.entities, id, on).expect("set glowing");
            let view = crate::LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
            assert_eq!(entity_get(&view, uuid, p::GLOWING), Ok(flag(on)));
            assert_eq!(
                level
                    .save_entity(id)
                    .expect("saved")
                    .get_bool_or("Glowing", false),
                on
            );
            let flags = level.entities.store.get(id).expect("live").flags();
            assert_eq!(flags.contains(EntityFlags::DATA_DIRTY), !effect);
            let data = all_entity_data(&level.entities, id).expect("metadata");
            assert!(data.starts_with(&[0, 0]));
            assert_eq!(data[2] & 0x40 != 0, on || effect, "{kind}");
        }
    }
}

#[test]
fn items_and_vehicles_answer_their_entity_fields() {
    use hybrid_game::hooks::HookWorld;
    use hybrid_nbt::Tag;

    let stacks = crate::items::Stacks::default();
    let mut level = crate::test_level::flat_level();
    for (uuid, snbt) in [
        (
            1,
            "{id:\"minecraft:item\",Pos:[0.5d,-59.0d,0.5d],Item:{id:\"minecraft:stone\",count:2},Fire:5s,Invulnerable:1b}",
        ),
        (
            2,
            "{id:\"minecraft:minecart\",Pos:[0.5d,-59.0d,2.5d],CustomNameVisible:1b,fall_distance:2.5d}",
        ),
        (
            3,
            "{id:\"minecraft:oak_boat\",Pos:[0.5d,-59.0d,4.5d],Fire:7s}",
        ),
        (
            4,
            "{id:\"minecraft:item_display\",Pos:[0.5d,-59.0d,6.5d],Fire:9s}",
        ),
    ] {
        let tag = crate::entities::parse_snbt(snbt)
            .expect("entity")
            .with("UUID", Tag::uuid(uuid));
        assert!(level.load_entity(tag), "{snbt}");
    }
    let view = crate::LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
    let read = |uuid, prop| entity_get(&view, uuid, prop);
    assert_eq!(read(1, p::FIRE_TICKS), Ok(5.0));
    assert_eq!(read(1, p::INVULNERABLE), Ok(1.0));
    assert_eq!(read(1, p::SILENT), Ok(0.0));
    assert_eq!(read(1, p::FREEZE_TICKS), Ok(0.0));
    assert_eq!(read(2, p::SILENT), Ok(0.0));
    assert_eq!(read(4, p::FIRE_TICKS), Ok(9.0));
    assert_eq!(read(4, p::FALL_DISTANCE), Ok(0.0));
    assert_eq!(read(2, p::CUSTOM_NAME_VISIBLE), Ok(1.0));
    assert_eq!(read(2, p::FALL_DISTANCE), Ok(2.5));
    assert_eq!(read(2, p::FIRE_TICKS), Ok(0.0));
    assert_eq!(read(2, p::INVULNERABLE), Ok(0.0));
    assert_eq!(read(2, p::HEALTH), Err(status::INVALID_ARGUMENT));
    assert_eq!(read(3, p::FIRE_TICKS), Ok(7.0));
    // Plugins set the fields every entity has; a minecart keeps any fire count.
    for uuid in 1..=3 {
        let id = level.entities.store.by_uuid(uuid).expect("spawned");
        for (prop, value) in [
            (p::FIRE_TICKS, f64::from(i32::MIN)),
            (p::FALL_DISTANCE, 4.0),
            (p::TICKS_LIVED, 30.0),
            (p::INVULNERABLE, 1.0),
        ] {
            assert_eq!(
                set_object(&mut level.entities, id, prop, value),
                Some(Ok(()))
            );
            let view = crate::LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
            assert_eq!(entity_get(&view, uuid, prop), Ok(value), "{uuid} {prop}");
        }
        assert_eq!(
            set_object(&mut level.entities, id, p::FALL_DISTANCE, -1.0),
            Some(Err(status::INVALID_ARGUMENT))
        );
        assert_eq!(set_object(&mut level.entities, id, p::SILENT, 1.0), None);
    }
    let display = level.entities.store.by_uuid(4).expect("spawned");
    assert_eq!(
        set_object(&mut level.entities, display, p::FIRE_TICKS, 20.0),
        Some(Ok(()))
    );
    let saved = level.save_entity(display).expect("saved");
    assert_eq!(saved.get("Fire").and_then(Tag::as_f64), Some(20.0));
    let cart = level.entities.store.by_uuid(2).expect("spawned");
    assert_eq!(
        set_object(&mut level.entities, cart, p::FIRE_TICKS, 1000.0),
        Some(Ok(()))
    );
    let saved = level.save_entity(cart).expect("saved");
    assert_eq!(saved.get("Fire").and_then(Tag::as_f64), Some(1000.0));
    // `setItemStack(null)`: the item entity stays, empty, until its next tick.
    let item = level.entities.store.by_uuid(1).expect("spawned");
    let empty = crate::entities::parse_snbt("{Item:{}}").expect("nbt");
    assert!(crate::entity_ops::empties_item(
        &mut level.entities,
        item,
        &empty
    ));
    assert!(
        level
            .entities
            .item(item)
            .is_some_and(|i| i.stack.is_empty())
    );
    assert!(!crate::entity_ops::empties_item(
        &mut level.entities,
        cart,
        &empty
    ));
}

#[test]
fn mobs_keep_the_invulnerable_tag_plugins_set() {
    use hybrid_game::hooks::HookWorld;
    use hybrid_nbt::Tag;

    let stacks = crate::items::Stacks::default();
    let mut level = crate::test_level::flat_level();
    let tag = crate::entities::parse_snbt(
        "{id:\"minecraft:pig\",Pos:[0.5d,-59.0d,0.5d],Invulnerable:1b}",
    )
    .expect("entity")
    .with("UUID", Tag::uuid(3));
    assert!(level.load_entity(tag));
    let view = crate::LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
    assert_eq!(entity_get(&view, 3, p::INVULNERABLE), Ok(1.0));
    let id = crate::player_props::any_entity(&level.entities, 3).expect("pig");
    assert_eq!(
        set_live_mob(&mut level.entities, id, p::INVULNERABLE, 0.0, false),
        Ok(())
    );
    let view = crate::LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
    assert_eq!(entity_get(&view, 3, p::INVULNERABLE), Ok(0.0));
}

/// Sets a property. Health 0 kills as `/kill` does (as `player_set`); flags take 0 or 1;
/// read-only properties and those the entity does not have are `INVALID_ARGUMENT`, those the
/// server does not keep for it `UNSUPPORTED`.
pub(super) fn entity_set(
    w: &mut PluginWorld<'_>,
    entity: u128,
    prop: u32,
    value: f64,
) -> Result<()> {
    let id = any_entity(w.0.entities(), entity)?;
    if let Some(r) = super::npcs::set(w, id, prop, value) {
        return r;
    }
    if let Some(r) = super::hurt_props::set(w, id, prop, value) {
        return r;
    }
    if let Some(r) = super::mob_props::set(w, id, prop, value) {
        return r;
    }
    if let Some(r) = super::paper_props::set(w, id, prop, value) {
        return r;
    }
    if matches!(
        prop,
        p::MAX_HEALTH
            | p::ON_GROUND
            | p::NETWORK_ID
            | p::WIDTH
            | p::HEIGHT
            | p::ITEM_USE_HAND
            | p::READY_TO_SHEAR
    ) {
        return Err(status::INVALID_ARGUMENT);
    }
    if matches!(
        prop,
        p::ITEM_USE_REMAINING | p::ITEM_USE_START | p::ITEM_USE_END
    ) {
        return set_item_use(w, id, prop, value);
    }
    if let Some(bit) = shared_flag(prop) {
        let on = whole(value, 0..=1)? == 1;
        let mut e =
            w.0.entities_mut()
                .store
                .get_mut(id)
                .ok_or(status::NOT_FOUND)?;
        if e.as_ref().flags().contains(bit) != on {
            e.set_flags(bit, on);
            e.mark_data_dirty();
        }
        return Ok(());
    }
    let is_flag = matches!(
        prop,
        p::NO_GRAVITY
            | p::SILENT
            | p::GLOWING
            | p::INVULNERABLE
            | p::NO_AI
            | p::PERSISTENT
            | p::CUSTOM_NAME_VISIBLE
            | p::INVISIBLE
    );
    let on = is_flag && whole(value, 0..=1)? == 1;
    if prop == p::GLOWING {
        return set_glowing(w.0.entities_mut(), id, on);
    }
    // An armor stand keeps `Invulnerable` as its entity flag, as the other mobs do.
    let stand_flag = prop == p::INVULNERABLE && w.0.entities().mob(id).is_some();
    if let Some(key) = decor_key(prop)
        && !stand_flag
        && decor_like(w.0.entities(), id)
    {
        return set_decor_flag(
            &crate::seeds_of(&*w),
            crate::game_data_of(&*w).as_deref(),
            w.0.entities_mut(),
            id,
            key,
            on,
        );
    }
    if let Some(r) = set_object(w.0.entities_mut(), id, prop, value) {
        return r;
    }
    let is_player = w.0.entities().player(id).is_some();
    let is_mob = w.0.entities().mob(id).is_some();
    match prop {
        // `setNoGravity`, `setInvisible`: the shared flags (an invisibility effect sets the
        // latter again when the effects change, as in Vanilla).
        // `setCustomNameVisible` of any other entity: the flag its data and NBT show.
        p::NO_GRAVITY | p::INVISIBLE | p::CUSTOM_NAME_VISIBLE => {
            if prop == p::INVISIBLE
                && let Some(m) = w.0.entities_mut().mob_mut(id)
            {
                m.persistent_invisible = on;
            }
            let bit = match prop {
                p::NO_GRAVITY => EntityFlags::NO_GRAVITY,
                p::INVISIBLE => EntityFlags::INVISIBLE,
                _ => EntityFlags::NAME_VISIBLE,
            };
            let mut e =
                w.0.entities_mut()
                    .store
                    .get_mut(id)
                    .ok_or(status::NOT_FOUND)?;
            if e.as_ref().flags().contains(bit) != on {
                e.set_flags(bit, on);
                e.mark_data_dirty();
            }
            return Ok(());
        }
        p::PORTAL_COOLDOWN => {
            // Vanilla's field is any int: a negative cooldown counts as none
            let cooldown = whole(value, i32::MIN..=i32::MAX)?;
            let entities = w.0.entities_mut();
            match entities.player_mut(id) {
                Some(player) => player.survival.portal.cooldown = cooldown,
                None => {
                    if let Some(kinds) = entities.kinds_of_mut(id) {
                        kinds.portals.entry(id).or_default().cooldown = cooldown;
                    }
                }
            }
            return Ok(());
        }
        _ => {}
    }
    if is_player {
        return set_player(w, entity, id, prop, value);
    }
    if is_mob {
        return set_mob(w, id, prop, value, on);
    }
    match (prop, w.0.entities_mut().decor_mut(id)) {
        (p::TICKS_LIVED, Some(d)) => {
            d.tick_count = whole(value, 0..=i32::MAX)?;
            Ok(())
        }
        _ => Err(status::INVALID_ARGUMENT),
    }
}

fn set_player(
    w: &mut PluginWorld<'_>,
    uuid: u128,
    id: EntityId,
    prop: u32,
    value: f64,
) -> Result<()> {
    if matches!(prop, p::HEALTH | p::AIR | p::FIRE_TICKS) {
        return super::player_props::player_set(w, uuid, prop, value);
    }
    let entities = w.0.entities_mut();
    let s = &mut entities.player_mut(id).ok_or(status::NOT_FOUND)?.survival;
    match prop {
        // `setAbsorptionAmount`: clamped to the maximum.
        p::ABSORPTION => {
            let amount = float(value, 0.0..=f32::MAX)?;
            s.absorption = amount.min(s.max_absorption());
        }
        p::FREEZE_TICKS => s.ticks_frozen = whole(value, 0..=i32::MAX)?,
        p::FALL_DISTANCE if value >= 0.0 => {
            s.fall_distance = value;
            return Ok(());
        }
        // `Entity.tickCount` (`setTicksLived`)
        p::TICKS_LIVED => {
            s.tick_count = whole(value, 0..=i32::MAX)?;
            return Ok(());
        }
        // `setSilent` (the client's `DATA_SILENT` too) and `setInvulnerable` (the hurt checks).
        p::SILENT => s.silent = value != 0.0,
        p::INVULNERABLE => {
            s.invulnerable = value != 0.0;
            return Ok(());
        }
        _ => return Err(status::INVALID_ARGUMENT),
    }
    if let Some(mut e) = entities.store.get_mut(id) {
        e.mark_data_dirty();
    }
    Ok(())
}

/// The item use of a player (`startUsingItem`, `stopUsingItem`, `releaseUsingItem`,
/// `completeUsingItem`, `useItemRemaining`) with its effects as in the tick; a mob's use can
/// only be stopped.
fn set_item_use(w: &mut PluginWorld<'_>, id: EntityId, prop: u32, value: f64) -> Result<()> {
    let arg = match prop {
        p::ITEM_USE_START => whole(value, 0..=1)?,
        p::ITEM_USE_END => whole(value, 0..=2)?,
        _ => whole(value, 0..=i32::MAX)?,
    };
    let code = u32::try_from(arg).map_err(|_| status::INVALID_ARGUMENT)?;
    let entities = w.0.entities_mut();
    if entities.player(id).is_none() {
        let m = entities.mob_mut(id).ok_or(status::INVALID_ARGUMENT)?;
        // A release or completion without an item in use only stops (nothing).
        if prop != p::ITEM_USE_END || (code != item_use_end::STOP && m.using_item >= 0) {
            return Err(status::UNSUPPORTED);
        }
        // `stopUsingItem` (`projectile::stop_using_item`).
        if m.using_item >= 0 {
            m.using_item = -1;
            m.stabbed = Vec::new();
            if let Some(mut e) = entities.store.get_mut(id) {
                e.mark_data_dirty();
            }
        }
        return Ok(());
    }
    if prop == p::ITEM_USE_REMAINING {
        let s = &mut entities.player_mut(id).ok_or(status::NOT_FOUND)?.survival;
        if let Some(u) = s.using_item.as_mut() {
            u.ticks = u.duration.saturating_sub(arg);
        }
        return Ok(());
    }
    let dimension = w.0.dimension().to_owned();
    let (w_level, w_frame) = w.0.level_and_frame();
    w_frame.with_entities(w_level, &dimension, |level, ents, env, _| {
        let network_ids = level.network_ids();
        if prop == p::ITEM_USE_START {
            let hand = if code == hand::OFF {
                Hand::OffHand
            } else {
                Hand::MainHand
            };
            using::start_hand(ents, env, id, hand);
            return;
        }
        match code {
            item_use_end::RELEASE => using::release(ents, env, network_ids, id),
            item_use_end::COMPLETE => using::complete(ents, env, network_ids, id),
            _ => using::stop_current(ents, env, id),
        }
    });
    Ok(())
}

/// A mob's `getMaxHealth` now: the attribute's value, also right after a plugin changed its
/// base or modifiers (the cached value follows with the next effect sync).
fn live_max_health(entities: &Entities, id: EntityId) -> Option<f64> {
    hybrid_game::effect::attribute_map::value(entities, id, Attribute::MAX_HEALTH).ok()
}

fn set_mob(w: &mut PluginWorld<'_>, id: EntityId, prop: u32, value: f64, on: bool) -> Result<()> {
    if prop == p::HEALTH && value == 0.0 {
        let dimension = w.0.dimension().to_owned();
        let dragon =
            w.0.entities()
                .mob(id)
                .is_some_and(|m| m.kind == hybrid_game::mob::Kind::EnderDragon);
        if dragon {
            let (w_level, w_frame) = w.0.level_and_frame();
            hybrid_command_exec::kill_any(w_level, &w.1.parts(), w_frame, &dimension, id);
            return Ok(());
        }
        // CraftBukkit: `setHealth(0)`, then `die(generic)` at once (no damage, as Paper).
        let source =
            hybrid_game::survival::DamageSource::of(w.1.parts().world.level.damage_types.generic);
        let (w_level, w_frame) = w.0.level_and_frame();
        w_frame.with_entities(w_level, &dimension, |level, ents, e, cx| {
            match ents.mob_mut(id) {
                Some(m) if !m.is_dead_or_dying() => m.health = 0.0,
                _ => return,
            }
            hybrid_game::mob::blame_and_die(level, ents, e, cx, id, source);
        });
        return Ok(());
    }
    set_live_mob(w.0.entities_mut(), id, prop, value, on)
}

pub(super) fn set_live_mob(
    entities: &mut Entities,
    id: EntityId,
    prop: u32,
    value: f64,
    on: bool,
) -> Result<()> {
    // Borrowed-event writes use this entry point directly: validate the flag here, too,
    // rather than trusting the caller's partial flag classification.
    let on = if matches!(
        prop,
        p::NO_GRAVITY | p::INVULNERABLE | p::NO_AI | p::SILENT | p::PERSISTENT
    ) {
        whole(value, 0..=1)? == 1
    } else {
        on
    };
    if matches!(prop, p::INVULNERABLE | p::NO_GRAVITY) {
        // These flags live in the entity store even when the mob is written by an event.
        entities.mob(id).ok_or(status::NOT_FOUND)?;
        let bit = if prop == p::NO_GRAVITY {
            EntityFlags::NO_GRAVITY
        } else {
            EntityFlags::INVULNERABLE
        };
        let mut e = entities.store.get_mut(id).ok_or(status::NOT_FOUND)?;
        if e.as_ref().flags().contains(bit) != on {
            e.set_flags(bit, on);
            if prop == p::NO_GRAVITY {
                e.mark_data_dirty();
            }
        }
        return Ok(());
    }
    let live_max = live_max_health(entities, id);
    let m = entities.mob_mut(id).ok_or(status::NOT_FOUND)?;
    // Whether the synched entity data changed.
    let mut data_changed = true;
    match prop {
        p::HEALTH => {
            if m.is_dead_or_dying() {
                return Err(status::INVALID_ARGUMENT);
            }
            let max = live_max.unwrap_or(m.attrs.max_health) as f32;
            m.health = float(value, 0.0..=max)?;
        }
        // `setAbsorptionAmount`: clamped to the maximum.
        p::ABSORPTION => {
            let amount = float(value, 0.0..=f32::MAX)?;
            let max = m.effects.attribute(Attribute::MAX_ABSORPTION, 0.0);
            let max = max as f32;
            m.absorption = amount.min(max);
            data_changed = false;
        }
        p::FIRE_TICKS => {
            m.fire_ticks = whole(value, i32::MIN..=i32::MAX)?;
            data_changed = false;
        }
        p::FREEZE_TICKS => m.ticks_frozen = whole(value, 0..=i32::MAX)?,
        p::AIR => m.air = whole(value, i32::MIN..=i32::MAX)?,
        p::FALL_DISTANCE if value >= 0.0 => {
            m.fall_distance = value;
            data_changed = false;
        }
        p::SILENT => m.silent = on,
        p::NO_AI => {
            data_changed = m.no_ai != on;
            m.no_ai = on;
        }
        p::PERSISTENT => {
            m.persistent = on;
            data_changed = false;
        }
        // `AgeableMob.setAge`: the baby flag and size follow with its next tick.
        p::AGE if m.kind.ageable() => {
            m.age = whole(value, i32::MIN..=i32::MAX)?;
            data_changed = false;
        }
        p::TICKS_LIVED => {
            m.tick_count = whole(value, 0..=i32::MAX)?;
            data_changed = false;
        }
        // A mob flag (`setJumping`, `setAggressive`, ...) as outside events.
        _ => {
            let flag = super::entity_gaps::mob_flag(prop).ok_or(status::INVALID_ARGUMENT)?;
            let on = whole(value, 0..=1)? == 1;
            if !hybrid_game::mob::plugin_state::set(m, flag, on) {
                return Err(status::INVALID_ARGUMENT);
            }
        }
    }
    if data_changed && let Some(mut e) = entities.store.get_mut(id) {
        e.mark_data_dirty();
    }
    Ok(())
}

/// Where an entity keeps its custom name (network NBT of the `custom_name` component).
fn name_slot(entities: &mut Entities, id: EntityId) -> Option<&mut Option<Box<[u8]>>> {
    if entities.mob(id).is_some() {
        return entities.mob_mut(id).map(|m| &mut m.custom_name);
    }
    if entities.decor(id).is_some() {
        return entities.decor_mut(id).map(|d| &mut d.name);
    }
    if entities.boat(id).is_some() {
        return entities.boat_mut(id).map(|b| &mut b.custom_name);
    }
    if entities.item(id).is_some() {
        return entities.item_mut(id).map(|i| &mut i.custom_name);
    }
    entities.minecart_mut(id).map(|c| &mut c.custom_name)
}

fn name_of(entities: &Entities, id: EntityId) -> Option<&[u8]> {
    if let Some(m) = entities.mob(id) {
        return m.custom_name.as_deref();
    }
    if let Some(d) = entities.decor(id) {
        return d.name.as_deref();
    }
    if let Some(b) = entities.boat(id) {
        return b.custom_name.as_deref();
    }
    if let Some(i) = entities.item(id) {
        return i.custom_name.as_deref();
    }
    entities.minecart(id)?.custom_name.as_deref()
}

/// `getCustomName` as JSON.
pub(super) fn entity_name(w: &impl ReadWorld, entity: u128) -> Result<Option<String>> {
    let entities = w.entities()?;
    let id = any_entity(entities, entity)?;
    Ok(name_of(entities, id)
        .and_then(hybrid_game::mob::component_tag)
        .map(|tag| Component::from_nbt(&tag).to_json_string()))
}

/// `setCustomName`: mobs, decorations, boats, minecarts and item entities keep one.
pub(super) fn set_entity_name(
    w: &mut PluginWorld<'_>,
    entity: u128,
    name: Option<Text<'_>>,
) -> Result<()> {
    let entities = w.0.entities_mut();
    let id = any_entity(entities, entity)?;
    set_name_of(entities, id, name)
}

/// [`set_entity_name`] of the entity `id`.
pub(super) fn set_name_of(
    entities: &mut Entities,
    id: EntityId,
    name: Option<Text<'_>>,
) -> Result<()> {
    let encoded = match name {
        Some(text) => {
            let tag = super::component(text).to_nbt();
            let bytes = hybrid_game::mob::tag_component(&tag).ok_or(status::INVALID_ARGUMENT)?;
            if bytes.len() > MAX_NAME_BYTES {
                return Err(status::INVALID_ARGUMENT);
            }
            Some(bytes)
        }
        None => None,
    };
    let slot = name_slot(entities, id).ok_or(status::UNSUPPORTED)?;
    if *slot != encoded {
        *slot = encoded;
        if let Some(mut e) = entities.store.get_mut(id) {
            e.mark_data_dirty();
        }
    }
    Ok(())
}

pub(super) fn passengers(w: &impl ReadWorld, entity: u128) -> Result<Vec<u128>> {
    let entities = w.entities()?;
    let id = any_entity(entities, entity)?;
    Ok(entities
        .passengers_of(id)
        .iter()
        .filter_map(|&p| entities.store.get(p).map(|e| e.uuid()))
        .collect())
}

pub(super) fn vehicle(w: &impl ReadWorld, entity: u128) -> Result<Option<u128>> {
    let entities = w.entities()?;
    let id = any_entity(entities, entity)?;
    Ok(entities
        .vehicle_of(id)
        .and_then(|v| entities.store.get(v))
        .map(|e| e.uuid()))
}

/// `/ride <passenger> mount <vehicle>`, leaving an old vehicle first: `INVALID_ARGUMENT` for a
/// player vehicle or a loop, `ERROR` when the vehicle does not take it.
pub(super) fn mount(w: &mut PluginWorld<'_>, passenger: u128, vehicle: u128) -> Result<()> {
    let entities = w.0.entities();
    let t = any_entity(entities, passenger)?;
    let v = any_entity(entities, vehicle)?;
    // Plugins may seat entities on players (`startRiding(vehicle, true)`); only `/ride` refuses
    // player vehicles.
    if entities.player(v).is_none() && hybrid_command_exec::mount_refusal(entities, t, v).is_some()
    {
        return Err(status::INVALID_ARGUMENT);
    }
    let dimension = w.0.dimension().to_owned();
    let (w_level, w_frame) = w.0.level_and_frame();
    if hybrid_command_exec::mount(w_level, w_frame, &dimension, t, v) {
        Ok(())
    } else {
        Err(status::ERROR)
    }
}

/// `Entity.discard`: its passengers get off as off a removed vehicle, then it goes; players
/// cannot be removed.
pub(super) fn remove(w: &mut PluginWorld<'_>, entity: u128) -> Result<()> {
    super::entity_ops::remove_entity(w.0.level_mut(), entity)
}

/// `/ride <passenger> dismount`: `NOT_FOUND` when it rides nothing.
pub(super) fn dismount(w: &mut PluginWorld<'_>, passenger: u128) -> Result<()> {
    let entities = w.0.entities();
    let t = any_entity(entities, passenger)?;
    if entities.vehicle_of(t).is_none() {
        return Err(status::NOT_FOUND);
    }
    let dimension = w.0.dimension().to_owned();
    let (w_level, w_frame) = w.0.level_and_frame();
    hybrid_command_exec::dismount(w_level, w_frame, &dimension, t);
    Ok(())
}

/// An attribute of a living entity as `AttributeArgument` reads it (`speed` is
/// `minecraft:speed`): `INVALID_ARGUMENT` when the entity does not have it
/// (`commands.attribute.failed.entity`, `...no_attribute`).
fn attribute_of(entities: &Entities, id: EntityId, name: &str, lent: bool) -> Result<Attribute> {
    use hybrid_game::effect::attribute_map as map;
    let kind = entities.store.get(id).ok_or(status::NOT_FOUND)?.kind();
    let attribute = attribute_named(name)?;
    let living = lent || entities.player(id).is_some() || entities.mob(id).is_some();
    let has = map::has_attribute(kind, attribute) || map::registered(entities, id, attribute);
    if living && has {
        Ok(attribute)
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

/// The attributes of a player whose data is out of the level, when the hook lends them (the
/// acting player during the events of its own packets).
fn lent_player<'w>(
    w: &'w impl ReadWorld,
    entities: &Entities,
    id: EntityId,
    uuid: u128,
) -> Option<hybrid_game::hooks::LentAttributes<'w>> {
    if entities.player(id).is_some() {
        return None;
    }
    w.lent_attributes(uuid)
}

fn lent_kind(entities: &Entities, id: EntityId) -> Result<hybrid_data::entity::EntityTypeId> {
    Ok(entities.store.get(id).ok_or(status::NOT_FOUND)?.kind())
}

/// An attribute of the Vanilla registry by its id (`movement_speed` is
/// `minecraft:movement_speed`).
pub(super) fn attribute_named(name: &str) -> Result<Attribute> {
    let name = qualify(name);
    ATTRIBUTES
        .iter()
        .position(|a| a.name == name)
        .and_then(|i| u8::try_from(i).ok())
        .map(Attribute)
        .ok_or(status::INVALID_ARGUMENT)
}

/// `Attributable.registerAttribute`.
pub(super) fn register_attribute(w: &mut PluginWorld<'_>, entity: u128, name: &str) -> Result<()> {
    let attribute = attribute_named(name)?;
    let entities = w.0.entities_mut();
    let id = any_entity(entities, entity)?;
    hybrid_game::effect::attribute_map::register(entities, id, attribute)
        .map_err(|_| status::INVALID_ARGUMENT)
}

/// `/attribute ... base get` and `/attribute ... get`.
pub(super) fn attribute(w: &impl ReadWorld, entity: u128, name: &str) -> Result<(f64, f64)> {
    use hybrid_game::effect::attribute_map as map;
    let entities = w.entities()?;
    let id = any_entity(entities, entity)?;
    if let Some(lent) = lent_player(w, entities, id, entity) {
        let a = attribute_of(entities, id, name, true)?;
        return Ok(map::lent(lent_kind(entities, id)?, &lent, a));
    }
    let a = attribute_of(entities, id, name, false)?;
    let base = map::base(entities, id, a).map_err(|_| status::INVALID_ARGUMENT)?;
    let value = map::value(entities, id, a).map_err(|_| status::INVALID_ARGUMENT)?;
    Ok((base, value))
}

/// `AttributeInstance.getModifiers`: each modifier's id, amount and [`attribute_op`].
pub(super) fn modifiers(
    w: &impl ReadWorld,
    entity: u128,
    name: &str,
    out: &mut dyn FnMut(&str, f64, u32),
) -> Result<()> {
    use hybrid_game::effect::attribute_map as map;
    let entities = w.entities()?;
    let id = any_entity(entities, entity)?;
    let lent = lent_player(w, entities, id, entity);
    let a = attribute_of(entities, id, name, lent.is_some())?;
    let list = match lent {
        Some(lent) => map::lent_modifiers(&lent, a),
        None => map::modifiers_of(entities, id, a).map_err(|_| status::INVALID_ARGUMENT)?,
    };
    for m in list {
        let op = match m.operation {
            Operation::AddValue => attribute_op::ADD_VALUE,
            Operation::AddMultipliedBase => attribute_op::ADD_MULTIPLIED_BASE,
            Operation::AddMultipliedTotal => attribute_op::ADD_MULTIPLIED_TOTAL,
        };
        out(&m.id, m.amount, op);
    }
    Ok(())
}

/// The players an entity is shown to: the tracker's `seenBy` (of the last update, or as the
/// tracker pairs an entity added since).
pub(super) fn viewers(w: &PluginWorld<'_>, entity: u128) -> Result<Vec<u128>> {
    let entities = w.0.entities();
    let id = any_entity(entities, entity)?;
    Ok(uuids(entities, &w.0.viewers_now(id)))
}

/// `Entity.getTrackedBy` in the middle of a step, from the entities alone: the players the
/// entity is shown to ([`Entities::viewers`]).
pub(super) fn tracked_by(entities: &Entities, entity: u128) -> Result<Vec<u128>> {
    let id = any_entity(entities, entity)?;
    Ok(uuids(entities, entities.viewers(id)))
}

fn uuids(entities: &Entities, ids: &[EntityId]) -> Vec<u128> {
    ids.iter()
        .filter_map(|&p| entities.store.get(p).map(|e| e.uuid()))
        .collect()
}

/// `/attribute ... base set`; a base outside the attribute's range is `INVALID_ARGUMENT`.
pub(super) fn set_attribute_base(
    entities: &mut Entities,
    entity: u128,
    name: &str,
    value: f64,
) -> Result<()> {
    let id = any_entity(entities, entity)?;
    let a = attribute_of(entities, id, name, false)?;
    // `setBaseValue` keeps any value (the attribute's value is clamped to its range); one that
    // is not finite is stored clamped, so the entity's saved data stays a number.
    let value = if value.is_finite() {
        value
    } else {
        a.sanitize(value)
    };
    hybrid_game::effect::attribute_map::set_base(entities, id, a, value, false)
        .map_err(|_| status::INVALID_ARGUMENT)
}

/// `AttributeMap.getInstance` of an attribute the entity's type has (`NOT_FOUND` for one it
/// does not have): its instance is saved from now on.
pub(super) fn touch_attribute(entities: &mut Entities, entity: u128, name: &str) -> Result<()> {
    let id = any_entity(entities, entity)?;
    let a = attribute_named(name)?;
    hybrid_game::effect::attribute_map::touch(entities, id, a).map_err(|e| match e {
        hybrid_game::effect::attribute_map::AttributeError::NoAttribute => status::NOT_FOUND,
        _ => status::INVALID_ARGUMENT,
    })
}

/// `/attribute ... modifier add` (`INVALID_ARGUMENT` when the id is already there) and
/// `... modifier remove` (`NOT_FOUND` when it is not); the value and the trackers follow
/// with the entity's next effect sync.
pub(super) fn attribute_modifier(
    entities: &mut Entities,
    entity: u128,
    name: &str,
    modifier: &str,
    change: Option<(f64, Operation)>,
) -> Result<()> {
    use hybrid_game::effect::attribute_map as map;
    let id = any_entity(entities, entity)?;
    let a = attribute_of(entities, id, name, false)?;
    let Some((amount, operation)) = change else {
        return map::remove_modifier(entities, id, a, modifier, false)
            .map_err(|_| status::NOT_FOUND);
    };
    map::add_modifier(entities, id, a, modifier, amount, operation, false)
        .map_err(|_| status::INVALID_ARGUMENT)
}

#[derive(Clone, Copy)]
pub(super) enum AttributeWrite<'a> {
    Touch,
    Base(f64),
    Modifier(&'a str, Option<(f64, Operation)>),
}

pub(super) fn write_lent_attribute(
    w: &mut super::LevelView<'_>,
    entity: u128,
    name: &str,
    write: AttributeWrite<'_>,
) -> hybrid_plugin_host::api::Result<()> {
    use hybrid_plugin_host::api::Error;
    if w.lent_play(entity).is_none() {
        let entities = w.event_entities()?;
        return match write {
            AttributeWrite::Touch => touch_attribute(entities, entity, name),
            AttributeWrite::Base(value) => set_attribute_base(entities, entity, name, value),
            AttributeWrite::Modifier(id, change) => {
                attribute_modifier(entities, entity, name, id, change)
            }
        }
        .map_err(Error::code);
    }
    let mut done = Err(Error::wrong_owner());
    w.acting_player(entity)?
        .with_survival(&mut |entities, survival| {
            done = write_attribute(entities, survival, entity, name, write);
        });
    done
}

/// [`write_lent_attribute`] on the survival data of the acting player.
fn write_attribute(
    entities: &Entities,
    survival: &mut hybrid_game::survival::Survival,
    entity: u128,
    name: &str,
    write: AttributeWrite<'_>,
) -> hybrid_plugin_host::api::Result<()> {
    use hybrid_game::effect::attribute_map as map;
    use hybrid_plugin_host::api::Error;
    let id = any_entity(entities, entity).map_err(Error::code)?;
    let kind = lent_kind(entities, id).map_err(Error::code)?;
    let attribute = attribute_named(name).map_err(Error::code)?;
    let has = map::has_attribute(kind, attribute);
    match write {
        AttributeWrite::Touch => {
            if !has {
                return Err(Error::code(status::NOT_FOUND));
            }
            let base = survival
                .effects
                .modifiers
                .base(attribute)
                .unwrap_or_else(|| attribute.base_of(kind));
            survival.attributes.entry(attribute, base);
            Ok(())
        }
        AttributeWrite::Base(value) => {
            if !has && !map::registered(entities, id, attribute) {
                return Err(Error::code(status::INVALID_ARGUMENT));
            }
            let value = if value.is_finite() {
                value
            } else {
                attribute.sanitize(value)
            };
            map::lent_base(survival, kind, attribute, value);
            Ok(())
        }
        AttributeWrite::Modifier(modifier, change) => {
            if !has && !map::registered(entities, id, attribute) {
                return Err(Error::code(status::INVALID_ARGUMENT));
            }
            map::lent_modifier(survival, kind, attribute, modifier, change).map_err(|e| {
                Error::code(match e {
                    map::AttributeError::NoModifier => status::NOT_FOUND,
                    _ => status::INVALID_ARGUMENT,
                })
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use hybrid_abi::Uuid;
    use hybrid_base::{ChunkPos, Vec3};
    use hybrid_config::{Profile, RuleSet, WorldRules};
    use hybrid_game::hooks::HookWorld;
    use hybrid_game::player::PlayerData;
    use hybrid_game::presence::{PlayerValues, PlayersElsewhere, RemotePlayer};
    use hybrid_plugin_host::api::EntitiesRead;
    use hybrid_world::entity::Rotation;
    use hybrid_world::tracking::{
        ChunkTracker, EntityTracker, TrackerInput, TrackerOutput, TrackerSettings, Viewer,
        inline_fork,
    };

    use crate::LevelView;

    /// `Entity.getTrackedBy` in an event of a step that lends only the entities (a mob's
    /// tick): the players of the tracker's last update, as from the whole world.
    #[test]
    fn tracked_by_reads_from_the_entities_in_the_middle_of_a_step() {
        let mut level = crate::test_level::flat_level();
        let ids = std::sync::Arc::clone(level.network_ids_arc());
        let players = [(1, 1.5), (2, 4.5)].map(|(uuid, x)| {
            level.entities.spawn_player(
                &ids,
                uuid,
                Vec3::new(x, -60.0, 2.5),
                Rotation::default(),
                PlayerData::placeholder(),
            )
        });
        let viewers = players.map(|entity| Viewer {
            entity,
            view_center: ChunkPos::new(0, 0),
            view_distance: 4,
            sent_radius: 4,
        });
        let rules = WorldRules::for_profile(Profile::Vanilla);
        let mut tracker = ChunkTracker::new(TrackerSettings::new(4, 100, &rules.tracking));
        let (entities, seen) = level.entities.tracking_parts();
        let input = TrackerInput {
            entities: entities.store,
            viewers: &viewers,
            chunk_pending: &|_, _| false,
            moved_viewers: &[],
            shown: &|_, _| None,
            update_scale: 1,
            threads: 1,
            fork: &inline_fork,
        };
        tracker.update(&input, seen, &mut TrackerOutput::default());
        let stacks = crate::items::Stacks::default();
        let view = LevelView::new(HookWorld::entities(&level.entities), 0, 0, &stacks);
        let mut tracked_by = Vec::new();
        view.viewers(Uuid::from_u128(1), &mut |v| tracked_by.push(v.to_u128()))
            .expect("the entities answer");
        assert_eq!(tracked_by, [2]);
    }

    /// The players of other worlds as one published them, for a player travelling between
    /// worlds.
    struct Travelling(PlayerValues);

    impl PlayersElsewhere for Travelling {
        fn find(&self, _uuid: u128) -> Option<RemotePlayer> {
            None
        }

        fn values(&self, uuid: u128) -> Option<(PlayerValues, bool)> {
            (uuid == 7).then_some((self.0, true))
        }
    }

    /// A player between worlds, read in the `PlayerTeleportEvent` of a portal and in the
    /// `InventoryCloseEvent` (`UNLOADED`) of its arrival: the landing lends its inventory, its
    /// place answers from what its world published last.
    #[test]
    fn a_player_between_worlds_answers_from_its_landing_and_its_last_tick() {
        use hybrid_abi::inventories::{Holder, SlotContent, holder};
        use hybrid_game::item::ItemStack;
        use hybrid_game::presence::{Elsewhere, PLAYER_PROPS};
        use hybrid_plugin_host::api::{InventoriesRead, Owned, Subject};

        let mut level = crate::test_level::flat_level();
        let published = PlayerValues {
            world: 1,
            generation: 0,
            pos: Vec3::new(8.5, 70.0, -3.5),
            rot: (90.0, 10.0),
            velocity: Vec3::ZERO,
            props: [0.0; PLAYER_PROPS],
        };
        level.entities.elsewhere = Elsewhere(Some(std::sync::Arc::new(Travelling(published))));
        let stone = hybrid_data::registry::ITEM
            .id(hybrid_data::names::item::STONE)
            .expect("stone");
        let mut inventory = PlayerData::placeholder().inventory;
        inventory.set(0, ItemStack::new(stone, 3));
        let stacks = crate::items::Stacks::default();
        let world = HookWorld::of(&level).with_player(7, &inventory);
        let view = LevelView::new(world, 0, 0, &stacks);
        let uuid = Uuid::from_u128(7);
        let player = Subject::Entity(uuid);
        assert!(view.owns(&player) && view.owns_inventory_only(&player));
        let mut location = None;
        view.last_tick(&player, &mut |w| location = Some(w.location(uuid)));
        let location = location.expect("published").expect("its place");
        assert_eq!(location.world.index, 1);
        assert_eq!(
            (location.pos.x, location.pos.y, location.pos.z),
            (8.5, 70.0, -3.5)
        );
        let inventory = Holder {
            size: hybrid_abi::size_of::<Holder>(),
            kind: holder::ENTITY,
            entity: uuid,
            pos: hybrid_abi::BlockPos { x: 0, y: 0, z: 0 },
            world: hybrid_abi::WorldHandle {
                index: 0,
                generation: 0,
            },
            container: 0,
        };
        let mut out = [SlotContent {
            item: 0,
            count: 0,
            stack: hybrid_abi::item_stack::EMPTY,
        }];
        view.slot_contents(&inventory, 0, &mut out)
            .expect("the landing lends it");
        assert_eq!((out[0].item, out[0].count), (u32::from(stone), 3));
    }
}
