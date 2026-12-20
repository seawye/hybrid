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
    survival: &mut hybrid_game::survival::Survival,
    inventory: &mut hybrid_game::inventory::PlayerInventory,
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
    let pick = survival.random.next_int_bounded(n);
    let Some(&orb) = usize::try_from(pick).ok().and_then(|i| near.get(i)) else {
        return;
    };
    if survival.take_xp_delay != 0 {
        return;
    }
    // Paper's `PlayerPickupExperienceEvent`: cancelled, the orb stays; then the cooldown
    // (`PlayerExpCooldownChangeEvent`, which a plugin may change).
    let fired = hybrid_game::gameplay_actions::fire(
        &level.entities,
        hybrid_game::gameplay_actions::action::PICKUP_EXPERIENCE,
        id,
        |a| {
            a.other_of(&level.entities, Some(orb))
                .value(i64::from(orbs::TAKE_XP_DELAY))
        },
    );
    if fired.as_ref().is_some_and(|f| f.cancelled) {
        return;
    }
    survival.take_xp_delay = fired.map_or(orbs::TAKE_XP_DELAY, |f| {
        i32::try_from(f.value.max(0)).unwrap_or(i32::MAX)
    });
    let random = &mut survival.random;
    let Some(value) = orbs::take(&mut level.entities, orb) else {
        return;
    };
    let mend_hooks = level.hooks_for(hybrid_game::hooks::EventKind::PlayerItemMend);
    let uuids = (
        level.entities.store.get(id).map_or(0, |e| e.uuid()),
        level.entities.store.get(orb).map_or(0, |e| e.uuid()),
    );
    let level_ref = &*level;
    let points = orbs::repair_player_items_with(
        inventory,
        &global.world.game().enchanting,
        value,
        &mut |n| random.next_int_bounded(n),
        &mut |stack, slot, repair, used| match &mend_hooks {
            Some(hooks) => hybrid_game::gameplay_events::item_mend(
                &**hooks,
                hybrid_game::hooks::HookWorld::of(level_ref),
                uuids.0,
                uuids.1,
                stack,
                hybrid_game::gameplay_events::equipment_slot(slot),
                repair,
                used,
            ),
            None => Some(repair),
        },
    );
    taken.push((orb, id));
    if points > 0 {
        // Bukkit's `PlayerExpChangeEvent`: handlers may change the points.
        let mut points = points;
        if let Some(hooks) = level.hooks_for(hybrid_game::hooks::EventKind::PlayerExpChange)
            && let (Some(player), Some(orb)) =
                (level.entities.store.get(id), level.entities.store.get(orb))
        {
            let mut ev = hybrid_game::hooks::Event {
                entity: player.uuid(),
                entity_type: names::entity_type::PLAYER.to_owned(),
                other: orb.uuid(),
                other_type: names::entity_type::EXPERIENCE_ORB.to_owned(),
                value: i64::from(points),
                ..hybrid_game::hooks::Event::new(
                    hybrid_game::hooks::EventKind::PlayerExpChange,
                )
            };
            hooks.event(hybrid_game::hooks::HookWorld::of(level), &mut ev);
            points = i32::try_from(ev.value.clamp(0, i64::from(i32::MAX))).unwrap_or(0);
        }
        if points <= 0 {
            return;
        }
        let volume = survival.give_experience_points(points);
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
