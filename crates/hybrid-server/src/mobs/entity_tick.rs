//! Parts of [`WorldMobs::tick_entities`]: the piglin anger of the players' packets, the
//! parallel path phase and the leads after the walk.

use hybrid_game::entities::Entities;
use hybrid_game::level::Level;
use hybrid_game::level::WorldValues;
use hybrid_game::mob;

use super::WorldMobs;
use crate::global::Global;
use crate::survival::{WorldBlocks, WorldSurvival};

impl WorldMobs {
    /// `PiglinAi.angerNearbyPiglins` of the block uses and breaks of the players' packets.
    #[inline]
    pub(super) fn anger_piglins(
        &mut self,
        level: &mut Level,
        survival: &mut WorldSurvival,
        global: &Global,
        dimension: &str,
        values: &WorldValues,
        hooks: &crate::plugins::Hooks<'_>,
    ) {
        let state = &global.world.level;
        let anger = std::mem::take(&mut level.output().piglin_anger);
        if !anger.is_empty() {
            let mut ents = std::mem::take(&mut level.entities);
            let mut random = level.lend_random();
            {
                let blocks = WorldBlocks(&level.chunks);
                let raining = |_| false;
                let mut no_gateway = |_| false;
                let names =
                    |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
                let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
                let mut env = survival.env(
                    level.game_data(),
                    &level.seeds,
                    &mut random,
                    state,
                    values,
                    &blocks,
                    &raining,
                    dimension,
                    &mut no_gateway,
                    hooks,
                    &names,
                    &teams,
                );
                env.level = Some(level);
                for (player, only_if_seen) in anger {
                    hybrid_game::mob::anger_nearby_piglins(
                        level,
                        &mut ents,
                        &mut env,
                        &mut self.cx,
                        player,
                        only_if_seen,
                    );
                }
            }
            level.restore_random(random);
            level.entities = ents;
        }
    }

    /// The parallel path phase: the searches queued by the entities' tick run against the
    /// world as it is now; each mob takes its path at its next tick.
    #[inline]
    pub(super) fn run_paths(
        &mut self,
        level: &Level,
        survival: &WorldSurvival,
        path_threads: usize,
    ) {
        if !self.cx.paths.is_empty() {
            let view = level.view();
            let (requests, lanes) = self.cx.paths.lanes(path_threads);
            match &survival.compute {
                Some(compute) => compute.parts(lanes, 1, |_, part| {
                    for lane in part {
                        lane.run(level.game_data(), requests, &view);
                    }
                }),
                None => lanes
                    .iter_mut()
                    .for_each(|lane| lane.run(level.game_data(), requests, &view)),
            }
            self.cx.paths.deliver();
        }
    }
}

/// The leads of knots and loaded mobs, after the walk of the entity phase.
#[inline]
pub(super) fn tick_leashes(
    level: &mut Level,
    ents: &mut Entities,
    survival: &mut WorldSurvival,
    global: &Global,
    dimension: &str,
    values: &WorldValues,
    hooks: &crate::plugins::Hooks<'_>,
) {
    let state = &global.world.level;
    let mut random = level.lend_random();
    {
        let blocks = WorldBlocks(&level.chunks);
        let raining = |_| false;
        let mut no_gateway = |_| false;
        let names = |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
        let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
        let mut env = survival.env(
            level.game_data(),
            &level.seeds,
            &mut random,
            state,
            values,
            &blocks,
            &raining,
            dimension,
            &mut no_gateway,
            hooks,
            &names,
            &teams,
        );
        env.level = Some(level);
        // Leads of knots and loaded mobs.
        let mut discarded = Vec::new();
        mob::tick_leashes(level, ents, &mut env, &mut discarded);
        for d in discarded {
            ents.despawn_in(
                Some(level),
                d,
                hybrid_game::gameplay_actions::remove_cause::DISCARD,
            );
        }
    }
    level.restore_random(random);
}
