//! Gliding with an elytra (`glider` items): starting to fall fly (`tryToStartFallFlying`), the
//! durability and game event while gliding (`updateFallFlying`), the glide physics of players
//! the server moves itself (`travelFallFlying`), the player's pose, and putting worn items on
//! with a right click (`Equippable.swapWithEquipmentSlot`).

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{FireworkActions, Game, PlayerActions};
use hybrid_data::names;

use hybrid_base::Vec3;
use hybrid_base::random::RandomSource;
use hybrid_config::GameMode;
use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_world::entity::{EntityFlags, EntityId, EntityMut, EntityRef, Pose};

use crate::item::{self, EquipmentSlot, ItemStack};
use crate::output::play_sound;
use crate::state::Entities;
use crate::state::PlayerData;
use crate::state::context::Env;
use crate::state::using::Used;

/// Whether the stack has the `glider` component (elytras).
pub fn is_glider(stack: &ItemStack) -> bool {
    item::has_glider(stack)
}

/// `canGlideUsing(stack, slot)`: a glider worn in its slot that the next damage does not break.
pub fn can_glide_using(stack: &ItemStack, slot: EquipmentSlot) -> bool {
    is_glider(stack)
        && item::equippable_slot(stack) == Some(slot)
        && !(item::is_damageable(stack) && item::damage(stack) >= item::max_damage(stack) - 1)
}

/// The equipment slots of a player that hold a usable glider.
fn glider_slots(player: &PlayerData) -> Vec<EquipmentSlot> {
    [
        EquipmentSlot::MainHand,
        EquipmentSlot::OffHand,
        EquipmentSlot::Feet,
        EquipmentSlot::Legs,
        EquipmentSlot::Chest,
        EquipmentSlot::Head,
    ]
    .into_iter()
    .filter(|&s| can_glide_using(player.inventory.equipment(s), s))
    .collect()
}

/// `canGlide`: off the ground, riding nothing, no levitation, and a usable glider worn.
pub fn can_glide(entity: &EntityRef<'_>, player: &PlayerData) -> bool {
    let flags = entity.flags();
    if flags.contains(EntityFlags::ON_GROUND) || flags.contains(EntityFlags::PASSENGER) {
        return false;
    }
    !player
        .survival
        .effects
        .has(hybrid_item::effect::MobEffect::LEVITATION)
        && !glider_slots(player).is_empty()
}

/// `player_command` `START_FALL_FLYING`: `tryToStartFallFlying`, else `stopFallFlying`.
/// `level`: the level whose blocks plugins read in the event (its entities are `ents`).
pub fn start_fall_flying(
    ents: &mut Entities,
    level: Option<&crate::state::Level>,
    player: EntityId,
) {
    // Bukkit's `EntityToggleGlideEvent` before the glide starts or a glide stops.
    if ents
        .hooks_for(crate::hooks::EventKind::EntityToggle)
        .is_some()
        && let Some(entity) = ents.store.get(player)
        && let Some(data) = ents.player(player)
    {
        let f = data.survival.fluids;
        let flying = entity.flags().contains(EntityFlags::FALL_FLYING);
        let start = !flying && can_glide(&entity, data) && !f.in_water() && !f.in_lava();
        if (start || flying)
            && !crate::gameplay_events::toggle_of(
                ents,
                crate::hooks::HookWorld {
                    level,
                    entities: Some(ents),
                    player: None,
                    attributes: None,
                    held: None,
                },
                player,
                crate::gameplay_events::toggle_kind::GLIDE,
                start,
            )
        {
            return;
        }
    }
    let Some((mut entity, data)) = ents.player_entity_mut(player) else {
        return;
    };
    let f = data.survival.fluids;
    let flying = entity.as_ref().flags().contains(EntityFlags::FALL_FLYING);
    let start = !flying && can_glide(&entity.as_ref(), data) && !f.in_water() && !f.in_lava();
    // `stopFallFlying` sets the flag and clears it: the client hears it is off also when it
    // was off already (the client set it itself before it asked).
    entity.set_flags(EntityFlags::FALL_FLYING, start);
    entity.force_data_item(hybrid_world::entity::SHARED_FLAGS_ITEM);
}

/// Bukkit's `EntityToggleGlideEvent` of a gliding player about to stop (the world lent with
/// it, [`crate::survival::player::event_world`]): whether it may.
pub fn may_stop_gliding(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
) -> bool {
    let uuid = entity.as_ref().uuid();
    let kind = crate::hooks::EventKind::EntityToggle;
    crate::survival::player::event_world_if(env, entity, player, kind, true, |hooks, world| {
        let glide = crate::gameplay_events::toggle_kind::GLIDE;
        crate::gameplay_events::toggle(hooks, world, uuid, names::entity_type::PLAYER, glide, false)
    })
}

/// `updateFallFlying` of a gliding player (in `aiStep`, before its travel): a slow fall caps
/// the fall distance at 1; the gliding stops when the player cannot glide; every 10 ticks the
/// `elytra_glide` game event, every 20 a point of durability of a glider.
pub fn update_fall_flying(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) {
    // `checkFallDistanceAccumulation`.
    let dy = if player.survival.simulate_movement {
        entity.as_ref().velocity().y
    } else {
        player.connection.movement.known_movement.y
    };
    if dy > -0.5 && player.survival.fall_distance > 1.0 {
        player.survival.fall_distance = 1.0;
    }
    if !can_glide(&entity.as_ref(), player) {
        if may_stop_gliding(entity, player, env) {
            entity.set_flags(EntityFlags::FALL_FLYING, false);
            entity.mark_data_dirty();
        }
        return;
    }
    let ticks = player.survival.fall_fly_ticks.saturating_add(1);
    if ticks % 10 != 0 {
        return;
    }
    if (ticks / 10) % 2 == 0 {
        // `Util.getRandom(slots, random)` draws from the player's own random.
        let slots = glider_slots(player);
        if !slots.is_empty() {
            let n = i32::try_from(slots.len()).unwrap_or(i32::MAX);
            let i = player.survival.random.next_int_bounded(n);
            if let Some(&slot) = slots.get(usize::try_from(i).unwrap_or(0)) {
                hurt_slot(entity, player, env, slot);
            }
        }
    }
    let e = entity.as_ref();
    crate::output::game_event(
        env.out,
        crate::game_events::events().elytra_glide,
        e.pos(),
        Some(e.id()),
    );
}

/// `ItemStack.hurtAndBreak(1, player, slot)` of a worn glider: Unbreaking may save the point
/// (2·level / (5·level + 5) for armour enchantables); creative players' items keep it.
pub(crate) fn hurt_slot(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    slot: EquipmentSlot,
) {
    if player.game_mode == GameMode::Creative {
        return;
    }
    let index = match slot {
        EquipmentSlot::MainHand => player.inventory.selected,
        EquipmentSlot::OffHand => crate::inventory::OFFHAND,
        EquipmentSlot::Feet => 36,
        EquipmentSlot::Legs => 37,
        EquipmentSlot::Chest => 38,
        EquipmentSlot::Head => 39,
        EquipmentSlot::Body | EquipmentSlot::Saddle => return,
    };
    let stack = player.inventory.get(index).clone();
    // Its item events read the player in the world lent back to them.
    let change = crate::survival::player::item_damage(entity, player, env, &stack, 1, false);
    if change == 0 {
        return;
    }
    let Some(s) = player.inventory.get_mut(index) else {
        return;
    };
    let d = item::damage(s).saturating_add(change);
    let before = crate::gameplay_events::before_break(env.hooks, s);
    let broke = crate::advancements::view::apply_damage(
        Some(&mut player.advancements),
        Some(&mut player.stats),
        s,
        d,
    );
    if broke && let Some(before) = before {
        let uuid = entity.as_ref().uuid();
        crate::survival::player::event_world(env, entity, player, |hooks, world| {
            let owner = crate::gameplay_events::ItemOwner::player(hooks, world, uuid);
            crate::gameplay_events::item_break(owner, &before);
        });
    }
    if broke {
        let e = entity.as_ref();
        env.out.push(crate::output::Effect::Tracking {
            entity: e.id(),
            with_self: true,
            packet: crate::durability::break_packet(e.network_id().0, slot),
        });
    }
}

/// `LivingEntity.tick`'s `fallFlyTicks` after `aiStep`: counts while gliding.
pub fn count_fall_fly_ticks(entity: &EntityMut<'_>, player: &mut PlayerData) {
    let s = &mut player.survival;
    s.fall_fly_ticks = if entity.as_ref().flags().contains(EntityFlags::FALL_FLYING) {
        s.fall_fly_ticks.saturating_add(1)
    } else {
        0
    };
}

/// `updateFallFlyingMovement`: lift, the dive and pull-up conversions and drag.
pub fn fall_flying_movement(movement: Vec3, x_rot: f32, y_rot: f32, gravity: f64) -> Vec3 {
    let look = Game::firework_view_vector(x_rot, y_rot);
    let lean = x_rot * crate::mob::DEG_TO_RAD;
    let look_h = (look.x * look.x + look.z * look.z).sqrt();
    let move_h = (movement.x * movement.x + movement.z * movement.z).sqrt();
    let lift = hybrid_base::math::square(hybrid_base::jmath::cos(f64::from(lean)));
    let mut m = movement + Vec3::new(0.0, gravity * (-1.0 + lift * 0.75), 0.0);
    if m.y < 0.0 && look_h > 0.0 {
        let convert = m.y * -0.1 * lift;
        m = m + Vec3::new(
            look.x * convert / look_h,
            convert,
            look.z * convert / look_h,
        );
    }
    if lean < 0.0 && look_h > 0.0 {
        let convert = move_h * f64::from(-hybrid_base::math::sin(f64::from(lean))) * 0.04;
        m = m + Vec3::new(
            -look.x * convert / look_h,
            convert * 3.2,
            -look.z * convert / look_h,
        );
    }
    if look_h > 0.0 {
        m = m + Vec3::new(
            (look.x / look_h * move_h - m.x) * 0.1,
            0.0,
            (look.z / look_h * move_h - m.z) * 0.1,
        );
    }
    m.multiply(
        f64::from(0.99_f32),
        f64::from(0.98_f32),
        f64::from(0.99_f32),
    )
}

/// `handleFallFlyingCollisions`: a glider that loses speed against a wall takes
/// `10 * lost - 3` damage (`fly_into_wall`); returns it.
pub fn fly_into_wall_damage(last_speed: f64, new_speed: f64) -> Option<f32> {
    let damage = ((last_speed - new_speed) * 10.0 - 3.0) as f32;
    (damage > 0.0).then_some(damage)
}

/// `Player.updatePlayerPose`: sleeping stays (`getDesiredPose`), a dying player stands up again
/// (its next tick replaces the `DYING` pose of `die`); nothing changes unless the swimming box
/// fits (`fits`: `canPlayerFitWithinBlocksAndEntitiesWhen`); then the desired pose (swimming,
/// fall flying, the riptide spin, crouching with the shift key unless flying, standing) when
/// it fits or the player is exempt (a spectator or passenger), else crouching or swimming.
pub fn update_player_pose(
    entity: &mut EntityMut<'_>,
    spin_attack: bool,
    flying: bool,
    exempt: bool,
    scale: f64,
    fits: &mut dyn FnMut(Vec3, hybrid_world::entity::Dimensions) -> bool,
) {
    let current = entity.as_ref().pose();
    if current == Pose::Sleeping {
        return;
    }
    let pos = entity.as_ref().pos();
    let mut fits_as = |pose: Pose| fits(pos, crate::player_size::scaled_dimensions(pose, scale));
    let desired = desired_pose(entity.as_ref().flags(), spin_attack, flying);
    // Every pose here is as wide as swimming and reaches at least as high from the feet, so
    // its box holds the swimming box: when it fits, the swimming box fits too.
    let fits_desired = !exempt && fits_as(desired);
    if !fits_desired && !fits_as(Pose::Swimming) {
        return;
    }
    let pose = if exempt || fits_desired {
        desired
    } else if fits_as(Pose::Crouching) {
        Pose::Crouching
    } else {
        Pose::Swimming
    };
    if pose != current {
        entity.set_pose(pose);
        entity.set_dims(crate::player_size::scaled_dimensions(pose, scale));
    }
}

/// The pose [`update_player_pose`] wants for a player with `flags` (`Player.updatePlayerPose`).
pub fn desired_pose(flags: EntityFlags, spin_attack: bool, flying: bool) -> Pose {
    if flags.contains(EntityFlags::SWIMMING) {
        Pose::Swimming
    } else if flags.contains(EntityFlags::FALL_FLYING) {
        Pose::FallFlying
    } else if spin_attack {
        Pose::SpinAttack
    } else if flags.contains(EntityFlags::CROUCHING) && !flying {
        Pose::Crouching
    } else {
        Pose::Standing
    }
}

/// The equipment slot a right click puts the stack in (`equippable` with `swappable`).
pub fn swappable_slot(stack: &ItemStack) -> Option<EquipmentSlot> {
    let e = item::equippable(stack)?;
    (e.slot.is_armor() && e.swappable).then_some(e.slot)
}

/// `Equippable.swapWithEquipmentSlot`: the held item and the worn one change places (a stack
/// puts one on and the worn item into the inventory).
pub fn swap_with_equipment(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    stack: &mut ItemStack,
    slot: EquipmentSlot,
) -> Used {
    let Some(p) = ents.player(player) else {
        return Used::Pass;
    };
    let creative = p.game_mode == GameMode::Creative;
    let worn = p.inventory.equipment(slot).clone();
    let binding = env.data.is_some_and(|d| d.prevents_armor_change(&worn));
    if (binding && !creative) || worn.same_item_same_components(stack) {
        return Used::Pass;
    }
    let index = match slot {
        EquipmentSlot::Feet => 36,
        EquipmentSlot::Legs => 37,
        EquipmentSlot::Chest => 38,
        EquipmentSlot::Head => 39,
        _ => return Used::Pass,
    };
    let sound = crate::block::dispenser::equip_sound(stack);
    let Some(p) = ents.player_mut(player) else {
        return Used::Pass;
    };
    p.stats.award(
        crate::stats::Stat::of(crate::stats::StatType::Used, stack.item),
        1,
    );
    if stack.count <= 1 {
        // The hand keeps the stack only in creative mode when nothing was worn.
        let to_hand = match (worn.is_empty(), creative) {
            (true, true) => stack.clone(),
            (true, false) => ItemStack::default(),
            (false, _) => worn.clone(),
        };
        let to_slot = stack.clone();
        p.inventory.set(index, to_slot);
        *stack = to_hand;
    } else {
        let mut back = worn.clone();
        let one = stack.with_count(1);
        if !creative {
            stack.shrink(1);
        }
        p.inventory.set(index, one);
        if !back.is_empty() && !p.inventory.add(None, &mut back, false) {
            Game::drop_from_player(ents, env, player, back, false);
        }
    }
    // `onEquipItem`: the equip sound.
    if let Some(sound) = sound
        && let Some(pos) = ents.store.get(player).map(|e| e.pos())
    {
        play_sound(
            env.out,
            None,
            pos,
            &hybrid_data::registry::qualify(&sound),
            SoundSource::Players,
            1.0,
            1.0,
            crate::output::sound_seed(env.seeds),
        );
    }
    Used::Success
}
