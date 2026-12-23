//! Player and dispenser interaction, item pickup and archetype equipment of cubes.

use super::super::sound;
use super::{
    ArchetypeItems, Traits, can_explode, cs, cs_mut, has_body_item, is_primed, prime,
    register_goals, set_speed, sulfur_is_food, swallowable,
};
use crate::item::{EquipmentSlot, ItemStack};
use crate::mob::animal::Interaction;
use crate::mob::equipment;
use crate::mob::fam::Interact;
use crate::mob::goals;
use crate::mob::{Kind, MobData, Tick};
use crate::state::Level;
use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::names;
use hybrid_world::entity::EntityId;

/// `SulfurCube.mobInteract`: feeding babies, shearing out the block, swallowing a held
/// block, bucketing.
pub fn interact(ix: &mut Interact<'_, '_>) -> Interaction {
    let Some(m) = ix.ents.mob(ix.target) else {
        return Interaction::Pass;
    };
    if m.kind != Kind::SulfurCube {
        return Interaction::Pass;
    }
    let name = crate::item::item_id(ix.stack).name();
    if m.baby {
        let locked = m.age_locked;
        if sulfur_is_food(ix.level.game_data(), ix.stack.item) && !locked {
            crate::mob::animal::use_item(ix.ents, ix.player, ix.hand);
            if let Some(m) = ix.ents.mob_mut(ix.target) {
                // `ageUp(getSpeedUpSecondsWhenFeeding(-age), true)`.
                let secs = crate::mob::animal::speed_up_seconds_when_feeding(-m.age);
                crate::mob::animal::age_up(m, secs, true);
            }
            let pos = ix.ents.store.get(ix.target).map_or(Vec3::ZERO, |e| e.pos());
            let seed = crate::output::sound_seed(&ix.level.seeds);
            crate::output::play_sound(
                ix.env.out,
                None,
                pos,
                names::sound_event::ENTITY_SMALL_SULFUR_CUBE_EAT,
                hybrid_protocol::packets::play::clientbound::SoundSource::Neutral,
                1.0,
                1.0,
                seed,
            );
            return Interaction::Success;
        }
        // `AgeableMob.mobInteract`: the golden dandelion.
        return crate::mob::age_lock::interact_pub(ix).unwrap_or(Interaction::Pass);
    }
    if is_primed(m) {
        return Interaction::Pass;
    }
    if can_explode(m)
        && matches!(
            name,
            names::item::FLINT_AND_STEEL | names::item::FIRE_CHARGE
        )
    {
        if !ix.level.settings.tnt_explodes {
            // The "TNT explosions are disabled" overlay message is not sent (as for TNT).
            return Interaction::Pass;
        }
        prime(ix.level, ix.ents, ix.env, ix.target, false);
        // 26.4: the item's use sound at the cube's block (`FlintAndSteelItem.playSound`,
        // `FireChargeItem.playSound`), pitched with the level random.
        let at = ix.ents.store.get(ix.target).map_or(Vec3::ZERO, |e| e.pos());
        let b = BlockPos::containing(at.x, at.y, at.z);
        let at = Vec3::new(
            f64::from(b.x) + 0.5,
            f64::from(b.y) + 0.5,
            f64::from(b.z) + 0.5,
        );
        let (sound, source, pitch) = if name == names::item::FLINT_AND_STEEL {
            let source = hybrid_protocol::packets::play::clientbound::SoundSource::Players;
            (
                names::sound_event::ITEM_FLINTANDSTEEL_USE,
                source,
                ix.env.random.next_float() * 0.4 + 0.8,
            )
        } else {
            let (a, b) = (ix.env.random.next_float(), ix.env.random.next_float());
            let source = hybrid_protocol::packets::play::clientbound::SoundSource::Blocks;
            (
                names::sound_event::ITEM_FIRECHARGE_USE,
                source,
                (a - b) * 0.2 + 1.0,
            )
        };
        let seed = crate::output::sound_seed(&ix.level.seeds);
        crate::output::play_sound(ix.env.out, None, at, sound, source, 1.0, pitch, seed);
        if name == names::item::FLINT_AND_STEEL {
            crate::mob::animal::hurt_held(ix.ents, ix.env, ix.player, ix.hand, 1);
        } else {
            crate::mob::animal::use_item(ix.ents, ix.player, ix.hand);
        }
        return Interaction::Success;
    }
    let pos = ix.ents.store.get(ix.target).map_or(Vec3::ZERO, |e| e.pos());
    let height = ix
        .ents
        .store
        .get(ix.target)
        .map_or(0.0, |e| f64::from(e.dims().height));
    if name == names::item::SHEARS && has_body_item(m) && crate::gameplay_actions::shear_ok(ix) {
        // `shear`: the block pops out at the passenger point.
        let sheared = crate::state::advancements::trigger::TriggerKind::PLAYER_SHEARED_EQUIPMENT;
        let award = crate::advancements::view::listens(ix.ents, ix.player, sheared)
            .then(|| m.equipment.get(EquipmentSlot::Body).clone());
        shear(ix.ents, ix.env, ix.target);
        crate::mob::animal::entity_game_event(
            ix.ents,
            ix.env,
            ix.target,
            crate::game_events::events().shear,
            Some(ix.player),
        );
        crate::mob::animal::hurt_held(ix.ents, ix.env, ix.player, ix.hand, 1);
        if let Some(stack) = award {
            let target = ix.target;
            crate::advancements::view::fire(ix.ents, ix.player, sheared, |ents| {
                crate::state::advancements::trigger::Event::EntityItem(
                    sheared,
                    crate::advancements::view::snapshot(ix.level.game_data(), ents, target),
                    stack,
                )
            });
        }
        if let Some(mut e) = ix.ents.store.get_mut(ix.target) {
            e.mark_data_dirty();
        }
        return Interaction::Success;
    }
    if swallowable(ix.level.game_data(), ix.stack) {
        // `equipItem`.
        if m.equipment.get(EquipmentSlot::Body).item == ix.stack.item && has_body_item(m) {
            return Interaction::Pass;
        }
        let old = m.equipment.get(EquipmentSlot::Body).clone();
        let dropper = ix.ents.dropper(ix.target);
        super::super::drop_item(ix.env, pos + Vec3::new(0.0, height, 0.0), old, dropper);
        set_body_item(ix.ents, ix.env, ix.target, ix.stack.with_count(1));
        crate::mob::animal::use_item(ix.ents, ix.player, ix.hand);
        play(ix, pos, names::sound_event::ENTITY_SULFUR_CUBE_ABSORB);
        // The cube's own event; `Mob.interact` posts the player's after it.
        let event = crate::game_events::events().entity_interact;
        crate::mob::animal::entity_game_event(ix.ents, ix.env, ix.target, event, Some(ix.target));
        return Interaction::Success;
    }
    if name == names::item::BUCKET {
        return bucket(ix, pos);
    }
    Interaction::Pass
}

/// `setItemSlotAndDropWhenKilled(BODY, stack)`: the swallowed block, a guaranteed drop.
pub(super) fn set_body_item(
    ents: &mut crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    id: EntityId,
    stack: ItemStack,
) {
    if let Some(m) = ents.mob_mut(id) {
        let equipped = crate::equip::mob_set_slot(m, EquipmentSlot::Body, stack);
        m.equipment.set_guaranteed_drop(EquipmentSlot::Body);
        equipped.emit_to(ents, env.out, id);
    }
}

/// The sulfur cubes in the block at `pos` (`getEntitiesOfClass(SulfurCube, new AABB(pos))`).
fn cubes_in(level: &Level, pos: BlockPos) -> Vec<EntityId> {
    let (x, y, z) = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
    let area = Aabb::new(x, y, z, x + 1.0, y + 1.0, z + 1.0);
    let mut found = Vec::new();
    level.entities.store.for_each_in(&area, false, |id| {
        if level
            .entities
            .mob(id)
            .is_some_and(|m| m.kind == Kind::SulfurCube)
        {
            found.push(id);
        }
    });
    found
}

/// `SulfurCubeBlockDispenseItemBehavior.dispenseBlock`: the first sulfur cube in the block at
/// `pos` that swallows one of `stack` (`equipItem`: not a baby, not primed, not the block it
/// already holds, which pops out) takes it.
pub fn dispense_swallow(level: &mut Level, pos: BlockPos, stack: &mut ItemStack) -> bool {
    let found = cubes_in(level, pos);
    if found.is_empty() {
        return false;
    }
    let swallowed = crate::level::mob_env::with_mob_env(level, |_, ents, env, _| {
        for id in found {
            let Some(m) = ents.mob(id) else {
                continue;
            };
            // 26.4 `equipItem`: not while primed either.
            if m.baby
                || is_primed(m)
                || has_body_item(m) && m.equipment.get(EquipmentSlot::Body).item == stack.item
            {
                continue;
            }
            let Some((pos, height)) = ents
                .store
                .get(id)
                .map(|e| (e.pos(), f64::from(e.dims().height)))
            else {
                continue;
            };
            let old = m.equipment.get(EquipmentSlot::Body).clone();
            let dropper = ents.dropper(id);
            super::super::drop_item(env, pos + Vec3::new(0.0, height, 0.0), old, dropper);
            set_body_item(ents, env, id, stack.with_count(1));
            let seed = crate::output::sound_seed(env.seeds);
            crate::output::play_sound(
                env.out,
                None,
                pos,
                names::sound_event::ENTITY_SULFUR_CUBE_ABSORB,
                hybrid_protocol::packets::play::clientbound::SoundSource::Neutral,
                1.0,
                1.0,
                seed,
            );
            return true;
        }
        false
    });
    if swallowed {
        stack.shrink(1);
    }
    swallowed
}

/// `FlintAndSteelDispenseItemBehavior.tryIgniteExplosiveEntities`: the first sulfur cube in the
/// block at `pos` that can explode lights its fuse.
pub fn dispense_ignite(level: &mut Level, pos: BlockPos) -> bool {
    let found: Vec<EntityId> = cubes_in(level, pos)
        .into_iter()
        .filter(|&id| level.entities.mob(id).is_some_and(can_explode))
        .collect();
    let Some(&first) = found.first() else {
        return false;
    };
    crate::level::mob_env::with_mob_env(level, |level, ents, env, _| {
        prime(level, ents, env, first, false);
    });
    true
}

/// `SulfurCube.shear`: the swallowed block pops out at the passenger point, then the eject
/// sound; no pickup for 100 ticks.
pub(crate) fn shear(
    ents: &mut crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    target: hybrid_world::entity::EntityId,
) {
    let Some((pos, height)) = ents
        .store
        .get(target)
        .map(|e| (e.pos(), f64::from(e.dims().height)))
    else {
        return;
    };
    let dropper = ents.dropper(target);
    let Some(m) = ents.mob_mut(target) else {
        return;
    };
    cs_mut(m).pickup_timer = 100;
    let (block, equipped) =
        crate::equip::mob_swap_slot(m, EquipmentSlot::Body, ItemStack::default());
    equipped.emit_to(ents, env.out, target);
    super::super::drop_item(env, pos + Vec3::new(0.0, height, 0.0), block, dropper);
    let seed = crate::output::sound_seed(env.seeds);
    crate::output::play_sound(
        env.out,
        None,
        pos,
        names::sound_event::ENTITY_SULFUR_CUBE_EJECT,
        hybrid_protocol::packets::play::clientbound::SoundSource::Neutral,
        1.0,
        1.0,
        seed,
    );
}

fn play(ix: &mut Interact<'_, '_>, pos: Vec3, s: &str) {
    let seed = crate::output::sound_seed(&ix.level.seeds);
    crate::output::play_sound(
        ix.env.out,
        None,
        pos,
        s,
        hybrid_protocol::packets::play::clientbound::SoundSource::Neutral,
        1.0,
        1.0,
        seed,
    );
}

/// `Bucketable.bucketMobPickup`: the cube goes into a sulfur cube bucket.
fn bucket(ix: &mut Interact<'_, '_>, pos: Vec3) -> Interaction {
    let Some(m) = ix.ents.mob(ix.target) else {
        return Interaction::Pass;
    };
    if !m.is_alive() {
        return Interaction::Pass;
    }
    // `SulfurCube.saveToBucketTag`: the default data, the swallowed block as
    // `sulfur_cube_content`, the age and the age lock.
    let flags = ix
        .ents
        .store
        .get(ix.target)
        .map(|e| e.flags())
        .unwrap_or_default();
    let (mut stack, mut data) =
        crate::mob::fam::bucket_default(m, flags, names::item::SULFUR_CUBE_BUCKET);
    let body = m.equipment.get(EquipmentSlot::Body);
    if !body.is_empty()
        && let Some(id) = hybrid_data::registry::DATA_COMPONENT_TYPE
            .id(names::data_component_type::SULFUR_CUBE_CONTENT)
    {
        let mut bytes = Vec::new();
        body.encode_template(&mut bytes);
        stack.set_component(id, bytes.into());
    }
    data.insert("age", m.age);
    data.insert("age_locked", m.age_locked);
    crate::mob::fam::set_bucket_data(&mut stack, data);
    if !ix.bucket_allowed(&stack) {
        return Interaction::Consume;
    }
    play(ix, pos, names::sound_event::ITEM_BUCKET_FILL_SULFUR_CUBE);
    crate::mob::animal::filled_bucket(ix.ents, ix.player, &stack);
    crate::mob::animal::fill_held_unlimited(ix.ents, ix.env, ix.player, ix.hand, stack);
    crate::mob::tame::drop_leash(ix.ents, ix.env, ix.target, true);
    if let Some(m) = ix.ents.mob_mut(ix.target) {
        m.removed = true;
    }
    ix.cx.discarded.push(ix.target);
    Interaction::Success
}

/// Sulfur cubes swallow blocks lying around (`pickUpItem`); the others pick nothing up.
pub fn pick_up_items(t: &mut Tick<'_, '_>) {
    let m = t.mob_ref();
    if m.kind != Kind::SulfurCube || has_body_item(m) || m.baby || !m.is_alive() {
        return;
    }
    if cs(m).is_some_and(|c| c.pickup_timer > 0) {
        return;
    }
    if !t.env.rules.bool(crate::rules::Rule::MOB_GRIEFING) {
        return;
    }
    let area = t.aabb().inflate(1.0, 0.0, 1.0);
    let mut found = std::mem::take(&mut t.cx.ids);
    found.clear();
    t.ents.store.for_each_in(&area, false, |id| found.push(id));
    for &id in &found {
        let Some(d) = t.ents.item(id) else {
            continue;
        };
        if d.pickup_delay > 0
            || !swallowable(t.level.game_data(), &d.stack)
            || t.cx.discarded.contains(&id)
        {
            continue;
        }
        let one = d.stack.with_count(1);
        set_body_item(t.ents, t.env, t.id, one);
        sound(t, names::sound_event::ENTITY_SULFUR_CUBE_ABSORB, 1.0, 1.0);
        equipment::take(t, id, 1);
        break;
    }
    t.cx.ids = found;
}

// --- Sulfur cube archetypes ---------------------------------------------------------------

/// `matchingArchetypes`: the archetypes (of the game data) whose items hold the stack.
fn archetypes_of(data: &hybrid_gamedata::GameData, stack: &ItemStack) -> Vec<usize> {
    if stack.is_empty() {
        return Vec::new();
    }
    data.sulfur_archetypes
        .iter()
        .filter(|(_, a)| match &a.items {
            ArchetypeItems::Tag(tag) => data.item_in_tag(stack.item, tag),
            ArchetypeItems::Ids(ids) => ids.contains(&stack.item),
        })
        .map(|(i, _)| i)
        .collect()
}

/// The traits and the attribute modifiers of the archetypes of `body`, applied to the base
/// values (`collectEquipmentChanges`: the old modifiers removed, the new ones added).
fn apply_archetypes(
    game_data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    body: &ItemStack,
) {
    let base = crate::mob::Attrs::of(m.kind.type_id());
    let mut traits = Traits {
        bounciness: crate::mob::living::entity_bounciness(m.kind),
        ..Traits::default()
    };
    let (mut kb, mut ekb, mut bounce, mut friction, mut drag) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    if let Some(data) = game_data {
        for i in archetypes_of(data, body) {
            let Some(a) = data.sulfur_archetypes.get(i) else {
                continue;
            };
            traits.floats |= a.buoyant;
            if a.explosion.is_some() {
                traits.explosion = a.explosion;
            }
            if a.contact_damage.is_some() {
                traits.contact.push(i);
            }
            traits.knockback = a.knockback;
            traits.sounds = Some(i);
            for (attribute, op, amount) in &a.modifiers {
                let list = match attribute.as_str() {
                    "knockback_resistance" => &mut kb,
                    "explosion_knockback_resistance" => &mut ekb,
                    "bounciness" => &mut bounce,
                    "friction_modifier" => &mut friction,
                    "air_drag_modifier" => &mut drag,
                    // The attributes a cube's archetype can change in this server.
                    _ => continue,
                };
                list.push((*op, *amount));
            }
        }
    }
    let value = crate::item::attribute_value;
    m.attrs.knockback_resistance = value(base.knockback_resistance, &kb, -2.0, 1.0);
    m.attrs.explosion_knockback_resistance =
        value(base.explosion_knockback_resistance, &ekb, 0.0, 1.0);
    m.attrs.friction_modifier = value(base.friction_modifier, &friction, 0.0, 2048.0);
    m.attrs.air_drag_modifier = value(base.air_drag_modifier, &drag, 0.0, 2048.0);
    traits.bounciness = value(traits.bounciness, &bounce, 0.0, 1.0);
    cs_mut(m).traits = traits;
}

/// `LivingEntity.detectEquipmentUpdates` → `SulfurCube.collectEquipmentChanges` (before
/// `aiStep`): a newly swallowed block removes all goals and stops it, an emptied body
/// registers them again; the archetypes of the new block replace those of the old, and the
/// players tracking the cube get its equipment (`handleEquipmentChanges`), whichever path
/// changed the block (player, dispenser, pickup, shears, plugin).
pub fn detect_equipment(t: &mut Tick<'_, '_>) {
    let level_data = t.level.game_data();
    if t.mob_ref().kind != Kind::SulfurCube {
        return;
    }
    let current = t.mob_ref().equipment.get(EquipmentSlot::Body).clone();
    let last = cs(t.mob_ref()).map_or(ItemStack::EMPTY, |c| c.last_body.clone());
    if crate::item::matches(&last, &current) {
        return;
    }
    if current.is_empty() {
        register_goals(t.mob());
    } else {
        goals::remove_all_goals(t);
        set_speed(t.mob(), 0.0);
    }
    let m = t.mob();
    apply_archetypes(level_data, m, &current);
    cs_mut(m).last_body = current;
    equipment::broadcast(t);
}
