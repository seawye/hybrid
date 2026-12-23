//! Experience orbs touched by players (`ExperienceOrb.playerTouch`).

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;
use hybrid_data::names;

/// `ExperienceOrb.playerTouch` of the orb `Util.getRandom` picks among those `reach`
/// touches: with `takeXpDelay` over, one orb of its stack repairs with Mending and gives the
/// rest as experience points.
pub(super) fn touch_orb(
    level: &mut Level,
    id: EntityId,
    player: &mut hybrid_game::player::PlayerData,
    reach: &hybrid_base::Aabb,
    global: &Global,
    taken: &mut Vec<(EntityId, EntityId)>,
) {
    use hybrid_base::random::RandomSource;
    use hybrid_game::experience_orb as orbs;
    let mut near = Vec::new();
    orbs::touching(&level.entities, reach, &mut near);
    if near.is_empty() {
        return;
    }
    let n = i32::try_from(near.len()).unwrap_or(i32::MAX);
    // `Util.getRandom(orbs, player.getRandom())`.
    let pick = player.survival.random.next_int_bounded(n);
    let Some(&orb) = usize::try_from(pick).ok().and_then(|i| near.get(i)) else {
        return;
    };
    if player.survival.take_xp_delay != 0 {
        return;
    }
    // Paper's `PlayerPickupExperienceEvent`: cancelled, the orb stays; then the cooldown
    // (`PlayerExpCooldownChangeEvent`, which a plugin may change).
    let fired = player.lend_to(level, id, |level| {
        hybrid_game::gameplay_actions::fire(
            &level.entities,
            hybrid_game::gameplay_actions::action::PICKUP_EXPERIENCE,
            id,
            |a| {
                a.other_of(&level.entities, Some(orb))
                    .value(i64::from(orbs::TAKE_XP_DELAY))
            },
        )
    });
    if fired.as_ref().is_some_and(|f| f.cancelled) {
        return;
    }
    player.survival.take_xp_delay = fired.map_or(orbs::TAKE_XP_DELAY, |f| {
        i32::try_from(f.value.max(0)).unwrap_or(i32::MAX)
    });
    let Some(value) = orbs::take(&mut level.entities, orb) else {
        return;
    };
    let mend_hooks = level.hooks_for(hybrid_game::hooks::EventKind::PlayerItemMend);
    let uuids = (
        level.entities.store.get(id).map_or(0, |e| e.uuid()),
        level.entities.store.get(orb).map_or(0, |e| e.uuid()),
    );
    let mut random = player.survival.random.clone();
    let points = player.acting(level, id, |player, level| {
        orbs::repair_player_items_with(
            &mut player.inventory,
            &global.world.game().enchanting,
            value,
            &mut |n| random.next_int_bounded(n),
            &mut |inventory, stack, slot, repair, used| match &mend_hooks {
                Some(hooks) => hybrid_game::gameplay_events::item_mend(
                    &**hooks,
                    hybrid_game::hooks::HookWorld::of(level).with_player(uuids.0, inventory),
                    uuids.0,
                    uuids.1,
                    stack,
                    hybrid_game::gameplay_events::equipment_slot(slot),
                    repair,
                    used,
                ),
                None => Some(repair),
            },
        )
    });
    player.survival.random = random;
    taken.push((orb, id));
    if points > 0 {
        // Bukkit's `PlayerExpChangeEvent`: handlers may change the points.
        let mut points = points;
        if let Some(hooks) = level.hooks_for(hybrid_game::hooks::EventKind::PlayerExpChange)
            && let (Some(entity), Some(orb)) =
                (level.entities.store.get(id), level.entities.store.get(orb))
        {
            let mut ev = hybrid_game::hooks::Event {
                entity: entity.uuid(),
                entity_type: names::entity_type::PLAYER.to_owned(),
                other: orb.uuid(),
                other_type: names::entity_type::EXPERIENCE_ORB.to_owned(),
                value: i64::from(points),
                ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::PlayerExpChange)
            };
            player.lend_to(level, id, |level| {
                hooks.event(hybrid_game::hooks::HookWorld::of(level), &mut ev);
            });
            points = i32::try_from(ev.value.clamp(0, i64::from(i32::MAX))).unwrap_or(0);
        }
        if points <= 0 {
            return;
        }
        let volume = player.survival.give_experience_points(points);
        let Some(mut entity) = level.entities.store.get_mut(id) else {
            return;
        };
        // The score is synched data.
        entity.mark_data_dirty();
        let pos = entity.as_ref().pos();
        if let Some(volume) = volume {
            level.play_sound(
                None,
                pos.x,
                pos.y,
                pos.z,
                hybrid_game::block::sound_id("entity.player.levelup"),
                hybrid_game::level::SOUND_PLAYERS,
                volume,
                1.0,
            );
        }
    }
}
