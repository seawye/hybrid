//! The larger behaviours of [`super::execute`] (`DispenseItemBehavior.bootStrap`), one fn per
//! behaviour.

use crate::actions::{
    ArmorStand, DecorationActions, Game, LevelActions, MobActions, MobAnimal, MobBoss, MobBrainy,
    MobCompanion, MobUndead, PlayerUse,
};
use hybrid_data::names;

use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_block::StateExt;
use hybrid_data::block::ids;
use hybrid_data::block::property::{CHARGES, ROTATION};
use hybrid_data::item::ids as items;

use super::{
    Source, WAX_ON, consume_with_remainder, default_execute, dispense_equipment,
    empty_bucket_contents, empty_bucket_contents_by, hooked, hurt_and_break, play_empty_sound,
    waxed,
};
use crate::block::{block_tags, sound_id};
use crate::game_events::events;
use crate::item::{self, ItemStack};
use crate::output::SOUND_BLOCKS;
use crate::state::level::Level;

/// An armour stand: spawned in front, facing like the dispenser.
pub(super) fn armor_stand(
    level: &mut Level,
    source: Source,
    target: BlockPos,
    mut stack: ItemStack,
) -> ItemStack {
    // `EntityType.create` snaps the stand to a random yaw from the level random before
    // the dispenser's configuration turns it. Vanilla's head keeps the `LivingEntity`
    // constructor's yaw from the stand's unseeded own random; it follows the yaw here, as an
    // armour stand's head never shows its yaw (`ArmorStandArmorModel` poses the head from
    // `headPose` alone).
    let _ = level.random().next_float();
    // `EntityType.spawn(level, config, pos, DISPENSER, false, false)` facing the
    // dispenser's direction (`toYRot`).
    let pos = Vec3::new(
        f64::from(target.x) + 0.5,
        f64::from(target.y),
        f64::from(target.z) + 0.5,
    );
    let yaw = ((Game::decoration_data_2d(source.facing) & 3) * 90) as f32;
    let id = Game::spawn_stand(
        level,
        pos,
        yaw,
        &stack,
        crate::hooks::codes::spawn_reason::DISPENSER,
    );
    // 26.4 `ArmorStandItem.playSound` at the stand.
    if let Some(at) = level.entities.store.get(id).map(|e| e.pos()) {
        level.play_sound(
            None,
            at.x,
            at.y,
            at.z,
            Game::sound_id(names::sound_event::ENTITY_ARMOR_STAND_PLACE),
            SOUND_BLOCKS,
            0.75,
            0.8,
        );
    }
    stack.shrink(1);
    stack
}

/// A chest: onto a chested horse in front.
pub(super) fn chest(
    level: &mut Level,
    source: Source,
    target: BlockPos,
    mut stack: ItemStack,
) -> ItemStack {
    // The chested horses in front without a chest: the first tame one takes it.
    let mut found = Vec::new();
    level
        .entities
        .store
        .for_each_in(&Aabb::of_block(target), false, |id| found.push(id));
    for id in found {
        if let Some(sound) = Game::dispense_chest(&mut level.entities, id) {
            // 26.4: the chest equip sound at the block in front, its pitch from the level
            // random.
            let r = level.random();
            let pitch = (r.next_float() - r.next_float()) * 0.2 + 1.0;
            level.play_sound(
                None,
                f64::from(target.x) + 0.5,
                f64::from(target.y) + 0.5,
                f64::from(target.z) + 0.5,
                Game::sound_id(sound),
                SOUND_BLOCKS,
                1.0,
                pitch,
            );
            stack.shrink(1);
            return stack;
        }
    }
    default_execute(level, source, stack)
}

/// A spawn egg: spawns its entity in front.
pub(super) fn spawn_egg(
    level: &mut Level,
    source: Source,
    target: BlockPos,
    mut stack: ItemStack,
) -> ItemStack {
    let Some(ty) = Game::spawn_egg_type(&stack) else {
        return stack;
    };
    let reason = crate::spawn_data::SpawnReason::Dispenser;
    let move_down = source.facing != Direction::Up;
    let spawned = match crate::mob_kind::Kind::of(ty) {
        Some(kind) => Game::spawn_from_item(level, kind, &stack, target, reason, move_down, false),
        None => Game::spawn_entity_from_item(level, ty, &stack, target, reason, move_down, false),
    };
    if spawned.is_some() {
        stack.shrink(1);
        level.game_event_at(None, events().entity_place, source.pos);
    }
    stack
}

/// A filled (fluid or mob) bucket: empties it in front.
pub(super) fn filled_bucket(
    level: &mut Level,
    source: Source,
    target: BlockPos,
    stack: ItemStack,
) -> ItemStack {
    let id = item::item_id(&stack);
    let fluid = if id == items::LAVA_BUCKET {
        ids::LAVA
    } else {
        ids::WATER
    };
    let mob = Game::mob_bucket_kind(id);
    let emptied = match mob {
        // `MobBucketItem.emptyContents` of `Fluids.EMPTY`: only the empty sound.
        Some(kind @ crate::mob_kind::Kind::SulfurCube) => {
            let sound = Game::mob_bucket_sound(kind);
            play_empty_sound(level, None, fluid, target, Some(sound));
            true
        }
        Some(kind) => {
            let sound = Game::mob_bucket_sound(kind);
            empty_bucket_contents_by(level, None, fluid, target, None, false, Some(sound))
        }
        None => empty_bucket_contents(level, fluid, target),
    };
    if emptied {
        // `MobBucketItem.checkExtraContent`.
        if let Some(kind) = mob {
            Game::release_mob(level, kind, &stack, target);
            level.game_event_at(None, events().entity_place, target);
        }
        consume_with_remainder(level, source, stack, ItemStack::new(items::BUCKET.0, 1))
    } else {
        default_execute(level, source, stack)
    }
}

/// TNT: primes it in front.
pub(super) fn tnt(
    level: &mut Level,
    source: Source,
    target: BlockPos,
    mut stack: ItemStack,
    success: &mut bool,
) -> ItemStack {
    if !level.settings.tnt_explodes || !hooked::may_prime(level, target, source.pos) {
        *success = false;
        return stack;
    }
    // `SulfurCubeBlockDispenseItemBehavior.dispenseBlock`: a sulfur cube swallows it.
    if Game::dispense_swallow(level, target, &mut stack) {
        return stack;
    }
    let at = Vec3::new(
        f64::from(target.x) + 0.5,
        f64::from(target.y),
        f64::from(target.z) + 0.5,
    );
    crate::block::tnt::spawn_primed(level, at, None, None);
    let sound = sound_id("entity.tnt.primed");
    level.play_sound(None, at.x, at.y, at.z, sound, SOUND_BLOCKS, 1.0, 1.0);
    level.game_event_at(None, events().entity_place, target);
    stack.shrink(1);
    stack
}

/// A wither skeleton skull: on a wither base, else equipped.
pub(super) fn wither_skull(
    level: &mut Level,
    source: Source,
    target: BlockPos,
    mut stack: ItemStack,
    success: &mut bool,
) -> ItemStack {
    let difficulty = level.spawner_env.difficulty;
    if level.block(target).is_air() && Game::can_spawn_mob(level, target, difficulty) {
        // `RotationSegment.convertToSegment(direction)` of `Direction.toYRot`.
        let y_rot = match source.facing {
            Direction::South => 0.0_f32,
            Direction::West => 90.0,
            Direction::North => 180.0,
            _ => 270.0,
        };
        let segment = ((y_rot / 22.5 + 0.5).floor() as i32) & 15;
        let skull = hybrid_data::block::ids::WITHER_SKELETON_SKULL
            .default_state()
            .set(ROTATION, segment);
        level.set_block_and_update(target, skull);
        level.game_event_at(None, events().block_place, target);
        let seed = crate::seeds::new_entity_seed(&level.seeds);
        Game::check_spawn(level, target, difficulty, seed);
        stack.shrink(1);
        *success = true;
    } else {
        *success = dispense_equipment(level, source, &mut stack);
    }
    stack
}

/// A carved pumpkin: on a golem body, else equipped.
pub(super) fn carved_pumpkin(
    level: &mut Level,
    source: Source,
    target: BlockPos,
    mut stack: ItemStack,
    success: &mut bool,
) -> ItemStack {
    if level.block(target).is_air() && Game::can_spawn_golem(level, target) {
        let pumpkin = hybrid_data::block::ids::CARVED_PUMPKIN.default_state();
        level.set_block_and_update(target, pumpkin);
        level.game_event_at(None, events().block_place, target);
        stack.shrink(1);
        *success = true;
    } else {
        *success = dispense_equipment(level, source, &mut stack);
    }
    stack
}

/// Glowstone: charges a respawn anchor in front.
pub(super) fn glowstone(
    level: &mut Level,
    source: Source,
    target: BlockPos,
    mut stack: ItemStack,
    success: &mut bool,
) -> ItemStack {
    let state = level.block(target);
    if !state.is(ids::RESPAWN_ANCHOR) {
        return default_execute(level, source, stack);
    }
    let charge = state.get(CHARGES).unwrap_or(0);
    if charge == 4 {
        *success = false;
        return stack;
    }
    crate::block::bed::charge_anchor(level, None, target, state);
    stack.shrink(1);
    stack
}

/// A brush: an armadillo in front sheds a scute.
pub(super) fn brush(
    level: &mut Level,
    target: BlockPos,
    mut stack: ItemStack,
    success: &mut bool,
) -> ItemStack {
    // The armadillos in front (no spectators): the first adult sheds a scute.
    let mut armadillos = Vec::new();
    level
        .entities
        .store
        .for_each_in(&Aabb::of_block(target), false, |id| armadillos.push(id));
    armadillos.retain(|&id| {
        level
            .entities
            .mob(id)
            .is_some_and(|m| m.kind == crate::mob_kind::Kind::Armadillo)
    });
    let brushed = !armadillos.is_empty()
        && Game::with_mob_env(level, |level, ents, env, cx| {
            armadillos
                .into_iter()
                .any(|id| Game::dispense_brush(level, ents, env, cx, id, &stack))
        });
    *success = brushed;
    if brushed {
        hurt_and_break(level, &mut stack, 16);
    }
    stack
}

/// A honeycomb: waxes the block in front.
pub(super) fn honeycomb(
    level: &mut Level,
    source: Source,
    target: BlockPos,
    mut stack: ItemStack,
) -> ItemStack {
    let state = level.block(target);
    let Some(waxed) = waxed(state) else {
        return default_execute(level, source, stack);
    };
    level.set_block_and_update(target, waxed);
    level.level_event(None, WAX_ON, target, 0);
    level.play_block_sound(
        None,
        target,
        sound_id("item.honeycomb.wax_on"),
        SOUND_BLOCKS,
        1.0,
        1.0,
    );
    stack.shrink(1);
    stack
}

/// A water potion: turns the block in front into mud.
pub(super) fn potion(
    level: &mut Level,
    source: Source,
    target: BlockPos,
    stack: ItemStack,
) -> ItemStack {
    let water = hybrid_data::registry::POTION.id(names::potion::WATER);
    if water.is_none() || crate::recipe::potion_of(&stack) != water {
        return default_execute(level, source, stack);
    }
    if !block_tags()
        .convertible_to_mud
        .contains(level.block(target))
    {
        return default_execute(level, source, stack);
    }
    // `sendParticles(SPLASH, ...)` five times on top of the dispenser.
    let pos = source.pos;
    for _ in 0..5 {
        let x = f64::from(pos.x) + level.random().next_double();
        let z = f64::from(pos.z) + level.random().next_double();
        let at = hybrid_base::Vec3::new(x, f64::from(pos.y + 1), z);
        let splash = crate::particles::simple(names::particle_type::SPLASH);
        level.send_particles(splash, at, 1, hybrid_base::Vec3::ZERO, 1.0);
    }
    level.play_block_sound(
        None,
        pos,
        sound_id("item.bottle.empty"),
        SOUND_BLOCKS,
        1.0,
        1.0,
    );
    level.game_event_at(None, events().fluid_place, pos);
    level.set_block_and_update(target, ids::MUD.default_state());
    let bottle = ItemStack::new(items::GLASS_BOTTLE.0, 1);
    consume_with_remainder(level, source, stack, bottle)
}
