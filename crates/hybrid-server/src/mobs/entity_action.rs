//! A player's actions on entities: attacks, interactions, reach checks and picking.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;
use hybrid_data::names;
use hybrid_game::advancements;
use hybrid_world::entity::Rotation;

/// One attack, interaction, entity item use, spectate or pick of a player
/// (`handleAttack`, `handleInteract`, `handleUseItem`, ...), as [`WorldMobs::player_actions`]
/// runs it. The scenario harness drives its packet-level players through it too. The
/// `projectile_spawned` effects of the arrows it shot follow.
pub fn player_entity_action(
    level: &Level,
    ents: &mut Entities,
    env: &mut hybrid_game::survival::Env<'_>,
    cx: &mut MobContext,
    network_ids: &Arc<hybrid_world::entity::NetworkIds>,
    player: EntityId,
    action: EntityAction,
) {
    // A queued item use acts on the hands as they were when its packet came.
    with_held(ents, player, action.held(), |ents| {
        entity_action(level, ents, env, cx, network_ids, player, action);
    });
    hybrid_game::mob::run_projectile_spawned(level, ents, env, cx);
}

/// Runs `f` with the hands of `held` (its hotbar slot selected, later swaps with the
/// offhand undone): a use queued for the world acts on the stacks the client used, even after
/// later hotbar changes and hand swaps of the tick. The undone swaps are redone after `f`, on
/// whatever `f` left in the slots.
fn with_held<R>(
    ents: &mut Entities,
    player: EntityId,
    held: Option<hybrid_game::player::HeldAt>,
    f: impl FnOnce(&mut Entities) -> R,
) -> R {
    let Some(held) = held else {
        return f(ents);
    };
    let selected = |ents: &mut Entities, to: usize| {
        ents.player_mut(player)
            .map(|p| std::mem::replace(&mut p.inventory.selected, to))
    };
    if let Some(p) = ents.player_mut(player) {
        held.undo_swaps(&mut p.inventory);
    }
    let before = selected(ents, held.slot);
    let r = f(ents);
    if let Some(b) = before {
        selected(ents, b);
    }
    if let Some(p) = ents.player_mut(player) {
        held.redo_swaps(&mut p.inventory);
    }
    r
}

/// A player's attack or interaction may change what the target holds or may drop next
/// (shearing, feeding, trading, a name tag): its record goes into the next journal cut.
fn cut_mark_target(ents: &mut Entities, network_id: i32) {
    if let Some(&target) = ents.by_network_id.get(&network_id) {
        ents.cut_mark(target);
    }
}

fn entity_action(
    level: &Level,
    ents: &mut Entities,
    env: &mut hybrid_game::survival::Env<'_>,
    cx: &mut MobContext,
    network_ids: &Arc<hybrid_world::entity::NetworkIds>,
    player: EntityId,
    action: EntityAction,
) {
    let usable = ents
        .player(player)
        .is_some_and(|p| p.game_mode != GameMode::Spectator && !p.survival.is_dead_or_dying());
    unknown_entity_event(env.hooks, ents, player, &action);
    match action {
        EntityAction::Attack {
            entity: network_id,
            pose,
        } => {
            if !usable {
                return;
            }
            attack(level, ents, env, cx, player, network_id, &pose);
        }
        EntityAction::Interact {
            entity,
            hand,
            sneaking,
            location,
        } => {
            interact(
                level,
                ents,
                env,
                cx,
                player,
                (entity, hand, sneaking, location),
            );
        }
        EntityAction::HitBlock(pos, state) => {
            if !usable {
                return;
            }
            hit_block(level, ents, env, cx, player, pos, state);
        }
        EntityAction::Punch => {
            // `handlePunch`: `resetAttackStrengthTicker` (also for spectators).
            if let Some(p) = ents.player_mut(player) {
                p.survival.attack_ticker = 0;
            }
        }
        EntityAction::UseItem {
            hand,
            known_movement,
            pos,
            rot,
            on_ground,
            ..
        } => {
            if usable {
                // Thrown projectiles start where the packet came.
                as_at_packet(
                    ents,
                    player,
                    (known_movement, pos, rot, on_ground),
                    |ents| {
                        player::use_item(level, ents, env, cx, network_ids, player, hand);
                    },
                );
            }
        }
        EntityAction::UseItemOn {
            hand,
            pos,
            face,
            location,
            op,
            ..
        } => {
            if usable {
                player::use_item_on(
                    level,
                    ents,
                    env,
                    network_ids,
                    player,
                    hand,
                    pos,
                    face,
                    location,
                    op,
                );
            }
        }
        EntityAction::StartUsing(hand, _) => {
            if usable {
                using::start(ents, env, network_ids, player, hand);
            }
        }
        EntityAction::BindToFence(pos) => {
            if usable {
                mob::bind_player_mobs(ents, Some(level), env, network_ids, player, pos);
            }
        }
        EntityAction::StartFallFlying => {
            if usable {
                hybrid_game::elytra::start_fall_flying(ents, Some(level), player);
            }
        }
        EntityAction::Stab => {
            if usable {
                hybrid_game::spear::player_stab(level, ents, env, cx, player);
            }
        }
        EntityAction::StopUsing { main_hand_only } => {
            let using = ents.player(player).and_then(|p| p.survival.using_item);
            if let Some(u) = using
                && (!main_hand_only
                    || u.hand == hybrid_protocol::packets::play::serverbound::Hand::MainHand)
            {
                let stack = hybrid_game::item::ItemStack::new(u.item, 1);
                using::stop(ents, env, player, &stack);
            }
        }
        EntityAction::ReleaseUseItem {
            known_movement,
            pos,
            rot,
            on_ground,
            ..
        } => {
            // A bow shoots from where the packet came.
            as_at_packet(
                ents,
                player,
                (known_movement, pos, rot, on_ground),
                |ents| {
                    using::release(ents, env, network_ids, player);
                },
            );
        }
        EntityAction::Spectate(network_id) => {
            if let Some(target) = in_reach_bordered(level, ents, player, network_id) {
                hybrid_game::player::spectate(ents, &level.border, env.hooks, player, target);
            }
        }
        EntityAction::PickItem {
            entity,
            include_data,
        } => {
            pick_item_from_entity(level, env.hooks, ents, player, (entity, include_data));
        }
        EntityAction::OpenVehicleInventory => {
            // `openCustomInventoryScreen` of a chest boat or mount the player
            // rides.
            if let Some(v) = ents.vehicle_of(player) {
                if ents.boat(v).is_some_and(|b| b.kind.chest) {
                    minecart::open_container(ents, env, cx, player, v);
                    hybrid_game::mob::chest_vehicle_opened(level, ents, env, cx, player, v);
                } else if let Some(request) = hybrid_game::menu::mount_request(ents, v, player) {
                    cx.menus.push(request);
                }
            }
        }
    }
}

/// `handleAttack` of `player` on the entity (or dragon part) `network_id`.
fn attack(
    level: &Level,
    ents: &mut Entities,
    env: &mut hybrid_game::survival::Env<'_>,
    cx: &mut MobContext,
    player: EntityId,
    network_id: i32,
    pose: &hybrid_game::player::AttackPose,
) {
    cut_mark_target(ents, network_id);
    // `handleAttack` runs when the packet arrives: the attacker as it was then.
    hybrid_game::mob::with_attack_pose(ents, player, pose, |ents| {
        if let Some(target) = begin_attack(level, ents, env, player, network_id) {
            player::attack_entity(level, ents, env, cx, player, target);
        }
    });
}

fn begin_attack(
    level: &Level,
    ents: &mut Entities,
    env: &hybrid_game::survival::Env<'_>,
    player: EntityId,
    network_id: i32,
) -> Option<EntityId> {
    let target = attack_target(level, ents, player, network_id)?;
    if player_entity_event(env.hooks, level, ents, player, target, None) {
        return None;
    }
    // The part the player hit takes the damage (`EnderDragon.hurt(part)`).
    if let Some(i) = mob::part_of(ents, target, network_id)
        && let Some(s) = ents.mob_mut(target).and_then(|m| m.boss.dragon_mut())
    {
        s.hit_part = Some(i);
    }
    Some(target)
}

type Hit = (mob::PacketAttack, mob::SavedPose);

fn start_attack(
    level: &Level,
    ents: &mut Entities,
    env: &mut hybrid_game::survival::Env<'_>,
    cx: &mut MobContext,
    player: EntityId,
    network_id: i32,
    pose: &player::AttackPose,
) -> Option<Hit> {
    let saved = mob::SavedPose::enter(ents, player, pose)?;
    if let Some(target) = begin_attack(level, ents, env, player, network_id) {
        if ents.mob(target).is_some() || ents.player(target).is_some() {
            if let Some(hit) = mob::PacketAttack::start(level, ents, env, cx, player, target) {
                return Some((hit, saved));
            }
        } else {
            player::attack_entity(level, ents, env, cx, player, target);
        }
    }
    saved.restore(ents);
    None
}

/// `handleInteract` of `player` on the entity `entity` with `hand`, sneaking or not, at
/// `location` on it.
fn interact(
    level: &Level,
    ents: &mut Entities,
    env: &mut hybrid_game::survival::Env<'_>,
    cx: &mut MobContext,
    player: EntityId,
    (entity, hand, sneaking, location): (
        i32,
        hybrid_protocol::packets::play::serverbound::Hand,
        bool,
        Vec3,
    ),
) {
    cut_mark_target(ents, entity);
    let Some(target) = in_reach_bordered(level, ents, player, entity) else {
        return;
    };
    if player_entity_event(
        env.hooks,
        level,
        ents,
        player,
        target,
        Some((hand, location)),
    ) {
        return;
    }
    // `handleInteract`: the stack before the interaction for
    // `player_interacted_with_entity`.
    let interacted = TriggerKind::PLAYER_INTERACTED_WITH_ENTITY;
    let used =
        advancements::listens(ents, player, interacted).then(|| mob::held(ents, player, hand));
    // The target as it was, for a target the interaction removes (a bucketed fish
    // still matches: Vanilla passes the removed entity object).
    let before = used
        .is_some()
        .then(|| advancements::snapshot(level.game_data(), ents, target))
        .flatten();
    // `Player.interactOn`: a spectator only opens menus.
    let spectator = ents
        .player(player)
        .is_none_or(|p| p.game_mode == GameMode::Spectator);
    let knot = ents
        .store
        .get(target)
        .is_some_and(|e| e.kind() == ids::LEASH_KNOT);
    // `Player.interactOn`: a held item on cooldown (a thrown ender pearl's) does nothing.
    let cooling =
        !spectator && player::is_on_cooldown(ents, player, &mob::held(ents, player, hand));
    let r = if cooling || spectator && (knot || ents.decor(target).is_some()) {
        mob::Interaction::Pass
    } else if knot {
        mob::knot_interact(ents, env, &mut cx.discarded, player, target, hand, sneaking)
    } else if ents.decor(target).is_some() {
        hybrid_game::decoration::interact(level, ents, env, cx, player, target, hand, sneaking)
    } else if ents
        .mob(target)
        .is_some_and(|m| m.kind == hybrid_game::mob::Kind::ArmorStand && m.is_alive())
        && let r @ (mob::Interaction::Success | mob::Interaction::Consume) =
            hybrid_game::decoration::stand_interact(ents, env, player, target, hand, location)
    {
        r
    } else {
        mob::interact_on(level, ents, env, cx, player, target, hand, sneaking)
    };
    if r.consumes()
        && let Some(used) = used
    {
        advancements::fire(ents, player, interacted, |ents| {
            Event::EntityItem(
                interacted,
                advancements::snapshot(level.game_data(), ents, target).or(before),
                used,
            )
        });
    }
    if r == mob::Interaction::Success
        && let Some(p) = ents.player_mut(player)
    {
        // `swingAndResetAttackStrength`.
        p.survival.attack_ticker = 0;
    }
}

/// The enchantment effects of the weapon of `player` hitting the block `state` at `pos`.
fn hit_block(
    level: &Level,
    ents: &mut Entities,
    env: &mut hybrid_game::survival::Env<'_>,
    cx: &mut MobContext,
    player: EntityId,
    pos: BlockPos,
    state: hybrid_data::block::BlockState,
) {
    // `EnchantmentHelper.onHitBlock(level, mainHand, player, player, MAINHAND,
    // atCenterOf(pos), state)`.
    let Some(weapon) = ents
        .player(player)
        .map(|p| p.inventory.selected_item().clone())
    else {
        return;
    };
    hybrid_game::mob::hit_block_effects(
        level,
        ents,
        env,
        cx,
        &weapon,
        player,
        Some(player),
        Some(hybrid_game::item::EquipmentSlot::MainHand),
        pos,
        state,
        Vec3::new(
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        ),
    );
}

/// The entity (or dragon part) with `network_id` other than `player` and its box: a dragon
/// part (`getEntityOrPart`) is reached by its own box; the hit goes to the dragon.
fn entity_or_part(ents: &Entities, player: EntityId, network_id: i32) -> Option<(EntityId, Aabb)> {
    let target = ents.by_network_id(network_id)?;
    if target == player {
        return None;
    }
    let te = ents.store.get(target)?;
    let target_box = match mob::part_of(ents, target, network_id) {
        Some(i) => ents
            .mob(target)
            .and_then(|m| m.boss.dragon())
            .map_or(te.aabb(), |s| s.part_box(i)),
        None => te.aabb(),
    };
    Some((target, target_box))
}

/// `getEyePosition` of a player.
fn eye_of(ents: &Entities, player: EntityId) -> Option<Vec3> {
    let pe = ents.store.get(player)?;
    // `getEyePosition()`: the pose's eye height (crouching 1.27, not 1.5 / 1.8 * 1.62).
    Some(Vec3::new(
        pe.pos().x,
        pe.pos().y + hybrid_game::player::player_eye_height(ents, player),
        pe.pos().z,
    ))
}

/// The player's `entityInteractionRange()`.
fn entity_range(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &Entities,
    player: EntityId,
) -> f64 {
    ents.player(player).map_or(3.0, |p| {
        hybrid_game::player::interaction_ranges(data, &p.inventory, p.game_mode).1
    })
}

/// `level.getWorldBorder().isWithinBounds(target.blockPosition())`.
fn in_border(level: &Level, ents: &Entities, target: EntityId) -> bool {
    ents.store.get(target).is_some_and(|e| {
        let p = BlockPos::containing(e.pos().x, e.pos().y, e.pos().z);
        level
            .border
            .is_within_bounds(f64::from(p.x), f64::from(p.z))
    })
}

/// The entity with `network_id` if `player` can reach it (`isWithinEntityInteractionRange`
/// with a buffer of 3: the entity interaction range plus 3 from the eyes to its box).
fn in_reach(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &Entities,
    player: EntityId,
    network_id: i32,
) -> Option<EntityId> {
    let (target, target_box) = entity_or_part(ents, player, network_id)?;
    let max = entity_range(data, ents, player) + 3.0;
    (distance_sqr_to_box(&target_box, eye_of(ents, player)?) < max * max).then_some(target)
}

/// [`in_reach`] inside the world border (`handleInteract`, `handleSpectatorAction`).
fn in_reach_bordered(
    level: &Level,
    ents: &Entities,
    player: EntityId,
    network_id: i32,
) -> Option<EntityId> {
    in_reach(level.game_data(), ents, player, network_id).filter(|&t| in_border(level, ents, t))
}

/// `handleAttack`'s checks: the target is inside the world border and within the main hand's
/// `attack_range` (`isWithinAttackRange(mainHand, box, 3)`), the main hand holds no
/// `piercing_weapon` and its `minimum_attack_charge` is reached (`cannotAttackWithItem(5)`);
/// the player itself, items, experience orbs and arrows that cannot be attacked are refused.
fn attack_target(
    level: &Level,
    ents: &Entities,
    player: EntityId,
    network_id: i32,
) -> Option<EntityId> {
    let (target, target_box) = entity_or_part(ents, player, network_id)?;
    if target == player || !in_border(level, ents, target) {
        return None;
    }
    let p = ents.player(player)?;
    let main_hand = p.inventory.selected_item();
    let range = hybrid_game::spear::attack_range(
        main_hand,
        // `AttackRange.defaultFor`: the entity interaction range.
        entity_range(level.game_data(), ents, player) as f32,
    );
    let creative = p.game_mode == GameMode::Creative;
    let (min, max) = if creative {
        (range.min_creative_reach, range.max_creative_reach)
    } else {
        (range.min_reach, range.max_reach)
    };
    let distance = distance_sqr_to_box(&target_box, eye_of(ents, player)?).sqrt();
    let margin = f64::from(range.hitbox_margin);
    if distance < f64::from(min) - margin - 3.0 || distance > f64::from(max) + margin + 3.0 {
        return None;
    }
    if hybrid_game::spear::piercing_weapon(main_hand).is_some() {
        return None;
    }
    let kind = ents.store.get(target)?.kind();
    if [
        ids::ITEM,
        ids::EXPERIENCE_ORB,
        ids::ARROW,
        ids::SPECTRAL_ARROW,
        ids::TRIDENT,
    ]
    .contains(&kind)
    {
        return None;
    }
    // `cannotAttackWithItem(mainHand, 5)`.
    let required = hybrid_game::spear::minimum_attack_charge(main_hand);
    let optimistic = (p.survival.attack_ticker as f32 + 5.0)
        / hybrid_game::mob::attack_strength_delay(ents, player);
    if required > 0.0 && optimistic < required {
        return None;
    }
    Some(target)
}

/// `Entity.getPickResult`: a mob's spawn egg, or the item of a vehicle or decoration.
fn pick_result(ents: &Entities, target: EntityId) -> Option<ItemStack> {
    use hybrid_data::registry::ITEM;
    let kind = ents.store.get(target)?.kind();
    if kind == hybrid_data::entity::ids::PLAYER {
        return None;
    }
    if ents.decor(target).is_some() {
        return hybrid_game::decoration::pick_result(ents, target);
    }
    let name = kind.name();
    let item = match name.strip_prefix("minecraft:").unwrap_or(name) {
        "end_crystal" => names::item::END_CRYSTAL.to_owned(),
        "leash_knot" => names::item::LEAD.to_owned(),
        "painting" => names::item::PAINTING.to_owned(),
        "armor_stand" => names::item::ARMOR_STAND.to_owned(),
        "spawner_minecart" => names::entity_type::MINECART.to_owned(),
        "item_frame" | "glow_item_frame" => name.to_owned(),
        other => {
            let egg = format!("minecraft:{other}_spawn_egg");
            if ITEM.id(&egg).is_some() {
                egg
            } else if other.ends_with("minecart")
                || other.ends_with("boat")
                || other.ends_with("raft")
            {
                name.to_owned()
            } else {
                return None;
            }
        }
    };
    ITEM.id(&item).map(|id| ItemStack::new(id, 1))
}

/// `handlePickItemFromEntity` + `tryPickItem`: the entity's item goes to the hotbar.
fn pick_item_from_entity(
    level: &Level,
    hooks: &dyn hybrid_game::hooks::GameHooks,
    ents: &mut Entities,
    player: EntityId,
    (network_id, include_data): (i32, bool),
) {
    let Some(target) = in_reach(level.game_data(), ents, player, network_id) else {
        return;
    };
    let Some(stack) = pick_result(ents, target) else {
        return;
    };
    let (Some(uuid), Some(picked)) = (
        ents.store.get(player).map(|e| e.uuid()),
        ents.store
            .get(target)
            .map(|t| hybrid_game::player::Picked::Entity(t.uuid(), t.kind())),
    ) else {
        return;
    };
    let Some(slots) = ents.player(player).map(|p| p.inventory.pick_slots(&stack)) else {
        return;
    };
    let Some((target_slot, source)) = hybrid_game::player::pick_event(
        hooks,
        uuid,
        picked,
        &stack,
        include_data,
        slots,
        |event| hooks.event_entities(Some(level), ents, event),
    ) else {
        return;
    };
    let Some(p) = ents.player_mut(player) else {
        return;
    };
    let infinite = p.game_mode == GameMode::Creative;
    p.inventory
        .pick_item_at(stack, infinite, target_slot, source);
    let slot = i32::try_from(p.inventory.selected).unwrap_or(0);
    let sink = Arc::clone(&p.connection.sink);
    sink.send(&hybrid_protocol::packets::play::clientbound::SetHeldSlot { slot });
    p.inventory.broadcast_changes(sink.as_ref());
}

/// The player's position and rotation now, and moves it to those of a packet's time.
/// Runs `f` with the player's known movement, position, rotation and ground contact of a
/// packet's time, then puts back the later ones of the tick.
fn as_at_packet(
    ents: &mut Entities,
    player: EntityId,
    (known_movement, pos, rot, on_ground): (Vec3, Vec3, (f32, f32), bool),
    f: impl FnOnce(&mut Entities),
) {
    use hybrid_world::entity::EntityFlags;
    let known = ents
        .player_mut(player)
        .map(|p| std::mem::replace(&mut p.connection.movement.known_movement, known_movement));
    let later_ground = ents.store.get_mut(player).map(|mut e| {
        let later = e.as_ref().flags().contains(EntityFlags::ON_GROUND);
        e.set_flags(EntityFlags::ON_GROUND, on_ground);
        later
    });
    let later = at_packet_time(ents, player, pos, rot);
    f(ents);
    if let (Some(k), Some(p)) = (known, ents.player_mut(player)) {
        p.connection.movement.known_movement = k;
    }
    if let (Some(g), Some(mut e)) = (later_ground, ents.store.get_mut(player)) {
        e.set_flags(EntityFlags::ON_GROUND, g);
    }
    if let Some(later) = later {
        back_to_later(ents, player, (pos, rot), later);
    }
}

fn at_packet_time(
    ents: &mut Entities,
    player: EntityId,
    pos: Vec3,
    (y_rot, x_rot): (f32, f32),
) -> Option<(Vec3, Rotation)> {
    let mut e = ents.store.get_mut(player)?;
    let later = (e.as_ref().pos(), e.as_ref().rot());
    if later.0 != pos {
        e.set_pos(pos);
    }
    e.set_rot(Rotation {
        y_rot,
        x_rot,
        ..later.1
    });
    Some(later)
}

/// Puts the player back to the later position and rotation of the tick, unless using the
/// item moved or turned it.
fn back_to_later(
    ents: &mut Entities,
    player: EntityId,
    (pos, (y_rot, x_rot)): (Vec3, (f32, f32)),
    (later_pos, later_rot): (Vec3, Rotation),
) {
    let Some(mut e) = ents.store.get_mut(player) else {
        return;
    };
    let (now_pos, now_rot) = (e.as_ref().pos(), e.as_ref().rot());
    if now_pos == pos && now_pos != later_pos {
        e.set_pos(later_pos);
    }
    if now_rot.y_rot == y_rot && now_rot.x_rot == x_rot {
        e.set_rot(later_rot);
    }
}

/// The players' entity actions and vehicle input of a tick that did not run yet
/// ([`WorldMobs::player_actions`]).
#[derive(Debug)]
pub(crate) struct PlayerActions {
    actions: std::vec::IntoIter<(EntityId, EntityAction)>,
    inputs: std::vec::IntoIter<(EntityId, VehicleInput)>,
}

impl PlayerActions {
    /// Takes them from the players' connections.
    pub(crate) fn take(level: &mut Level) -> PlayerActions {
        let mut actions = Vec::new();
        let mut inputs = Vec::new();
        let riding = !level.entities.riding_is_empty();
        for (id, p) in level.entities.all_players_mut() {
            for action in p.connection.entity_actions.drain(..) {
                actions.push((id, action));
            }
            let v = &mut p.connection.vehicle;
            if riding || v.moved.is_some() {
                inputs.push((id, *v));
                v.moved = None;
                v.jump = None;
            }
        }
        PlayerActions {
            actions: actions.into_iter(),
            inputs: inputs.into_iter(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.actions.len() == 0 && self.inputs.len() == 0
    }
}

impl WorldMobs {
    /// The attacks, interactions, entity item uses and vehicle input of the players since the
    /// last tick (`handleAttack`, `handleInteract`, `handleUseItem`, `handleMoveVehicle`,
    /// `handlePaddleBoat`, sneaking off a vehicle). It stops after an action whose events made
    /// plugins queue writes and leaves the rest in `todo`: the caller applies the writes first,
    /// as the next action (the other hand of the same click) acts on what they changed.
    pub(crate) fn player_actions(
        &mut self,
        todo: &mut PlayerActions,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
    ) {
        let state = &global.world.level;
        let hooks = crate::plugins::hooks(global, dimension);
        let values = std::sync::Arc::clone(&level.values);
        let network_ids = std::sync::Arc::clone(level.network_ids_arc());
        let mut resume: Option<Hit> = None;
        // Each call runs an action at least, also when writes still wait.
        let mut ran = false;
        loop {
            let mut ents = std::mem::take(&mut level.entities);
            let mut random = level.lend_random();
            let pause = 'actions: {
                let blocks = WorldBlocks(&level.chunks);
                let (weather, climate) = (survival.weather, survival.climate().cloned());
                let chunks = &level.chunks;
                let raining = move |pos| raining_at(chunks, climate.as_deref(), &weather, pos);
                let mut no_gateway = |_| false;
                let names =
                    |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
                let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
                let mut env = survival.env(
                    level.game_data(),
                    &level.seeds,
                    &mut random,
                    state,
                    &values,
                    &blocks,
                    &raining,
                    dimension,
                    &mut no_gateway,
                    &hooks,
                    &names,
                    &teams,
                );
                env.level = Some(level);
                // The actions of the packets run on the packets' time (the level's, see
                // `TickContext::packet_time`), not on the time the overworld advanced meanwhile.
                env.game_time = level.game_time();
                let level: &Level = level;
                // Plugins read the level's blocks in the events of these actions (getting on and
                // off vehicles); the entities are lent to the actions.
                env.hook_world = hybrid_game::hooks::HookWorld {
                    level: Some(level),
                    entities: None,
                    player: None,
                    attributes: None,
                    held: None,
                };
                if let Some((hit, saved)) = resume.take() {
                    hit.finish(level, &mut ents, &mut env, &mut self.cx);
                    saved.restore(&mut ents);
                    mob::run_projectile_spawned(level, &mut ents, &mut env, &mut self.cx);
                }
                while !todo.is_empty() {
                    if ran && level.plugin_safe_point_due() {
                        break 'actions None;
                    }
                    ran = true;
                    let Some((player, action)) = todo.actions.next() else {
                        if let Some((player, input)) = todo.inputs.next() {
                            player_vehicle_input(
                                level,
                                &mut ents,
                                &mut env,
                                &mut self.cx,
                                player,
                                input,
                            );
                        }
                        continue;
                    };
                    if let EntityAction::Attack { entity, pose } = action
                        && env.hooks.wants(hybrid_game::hooks::EventKind::EntityDamage)
                    {
                        unknown_entity_event(env.hooks, &ents, player, &action);
                        if ents.player(player).is_some_and(|p| {
                            p.game_mode != GameMode::Spectator && !p.survival.is_dead_or_dying()
                        }) && let Some(hit) = start_attack(
                            level,
                            &mut ents,
                            &mut env,
                            &mut self.cx,
                            player,
                            entity,
                            &pose,
                        ) {
                            break 'actions Some(hit);
                        }
                        mob::run_projectile_spawned(level, &mut ents, &mut env, &mut self.cx);
                        continue;
                    }
                    player_entity_action(
                        level,
                        &mut ents,
                        &mut env,
                        &mut self.cx,
                        &network_ids,
                        player,
                        action,
                    );
                }
                None
            };
            level.restore_random(random);
            level.entities = ents;
            let Some((mut hit, saved)) = pause else {
                break;
            };
            hit.ask(level, &hooks, &state.damage_types);
            resume = Some((hit, saved));
        }
        self.apply_actions(level, survival, global, frame, dimension);
        hybrid_game::menu::open_requests(level, std::mem::take(&mut self.cx.menus));
        survival.deliver(level, global, frame);
    }
}
