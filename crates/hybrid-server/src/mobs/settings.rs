//! The mob settings of a world's rules: activation ranges, spawn limits and intervals.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

pub(super) fn settings(rules: &WorldRules) -> MobSettings {
    let vanilla = MobSettings::default();
    let spawning = &rules.spawning;
    MobSettings {
        path_nodes_per_tick: rules.mobs.path_nodes_per_tick,
        parallel_pathfinding: rules.mobs.parallel_pathfinding,
        activation: activation_settings(rules),
        max_entity_collisions: match rules.collisions.max_entity_collisions {
            VanillaOr::Vanilla => None,
            VanillaOr::Value(n) => Some(n),
        },
        arrow_despawn_ticks: i32::from(rules.items.arrow_despawn_ticks),
        hard_despawn_range: spawning.hard_despawn_range.map(f64::from),
        soft_despawn_range: spawning
            .soft_despawn_range
            .map_or(vanilla.soft_despawn_range, f64::from),
        max_tnt_per_tick: rules.explosions.max_tnt_per_tick.get(),
        sensor_interval_scale: rules.mobs.sensor_interval_scale,
        villager_lobotomy: rules.mobs.villager_lobotomy.get(),
    }
}

/// The activation range of `performance.activation-range`.
fn activation_settings(rules: &WorldRules) -> ActivationSettings {
    let a = &rules.activation;
    let w = &rules.wake_up;
    let wake = |max_per_tick, every, ticks: u16| WakeUp {
        max_per_tick,
        every,
        ticks: u32::from(ticks),
    };
    let none = WakeUp::default();
    ActivationSettings {
        // In `Group` order.
        ranges: [
            a.animals,
            a.monsters,
            a.raiders,
            a.misc,
            a.water,
            a.villagers,
            a.flying,
        ],
        wake_up: [
            wake(w.animals_max_per_tick, w.animals_every, w.animals_for),
            wake(w.monsters_max_per_tick, w.monsters_every, w.monsters_for),
            none,
            none,
            none,
            wake(w.villagers_max_per_tick, w.villagers_every, w.villagers_for),
            wake(w.flying_max_per_tick, w.flying_every, w.flying_for),
        ],
        villager_work_after: u32::from(a.villagers_work_immunity_after),
        villager_work_for: u32::from(a.villagers_work_immunity_for),
        villager_panic: a.villagers_active_for_panic,
        goal_throttle: a.inactive_mob_goal_selector_throttle.get(),
        dynamic: rules
            .dynamic_activation
            .start_distance
            .get()
            .map(|start_distance| Dynamic {
                start_distance,
                max_interval: rules.dynamic_activation.max_interval,
                distance_shift: rules.dynamic_activation.distance_shift,
            }),
    }
}

/// The mob caps and despawn distance of `performance.spawning`.
pub(super) fn spawn_limits(rules: &WorldRules) -> SpawnLimits {
    let s = &rules.spawning;
    let caps = [
        s.monster_cap,
        s.creature_cap,
        s.ambient_cap,
        s.axolotls_cap,
        s.underground_water_creature_cap,
        s.water_creature_cap,
        s.water_ambient_cap,
    ];
    SpawnLimits {
        caps: std::array::from_fn(|i| caps[i].map_or(SpawnLimits::default().caps[i], i32::from)),
        despawn_distance: s.hard_despawn_range.map(i32::from),
        skip_out_of_reach: s.skip_out_of_reach,
    }
}

/// `performance.spawning.*-interval` in [`spawn::Category::ALL`] order.
pub(super) fn spawn_intervals(rules: &WorldRules) -> [u16; 7] {
    let s = &rules.spawning;
    [
        s.monster_interval,
        s.creature_interval,
        s.ambient_interval,
        s.axolotls_interval,
        s.underground_water_creature_interval,
        s.water_creature_interval,
        s.water_ambient_interval,
    ]
}
