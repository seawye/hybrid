//! One entity's tick in the walk of the entity phase (`ServerLevel.tick`'s
//! `entityTickList.forEach`): [`WorldMobs::tick_one`], with what the walk lends every entity
//! ([`PhaseRun`]).

use hybrid_base::BlockPos;
use hybrid_data::entity::ids;
use hybrid_game::entities::{Entities, is_mob_kind};
use hybrid_game::level::Level;
use hybrid_game::level::WorldValues;
use hybrid_game::minecart::{self, MinecartKind};
use hybrid_game::mob::{self, Decision, is_special_kind};
use hybrid_game::portal;
use hybrid_game::vehicle::{self, BoatKind};
use hybrid_world::chunks::Visibility;
use hybrid_world::entity::EntityId;

use super::{ItemTick, WorldMobs};
use crate::global::Global;
use crate::survival::{WorldBlocks, WorldSurvival, raining_at};

/// What the walk of the entity phase lends each entity's tick, and what it carries from one
/// entity to the next.
pub(super) struct PhaseRun<'a> {
    pub(super) survival: &'a mut WorldSurvival,
    pub(super) global: &'a Global,
    /// The server's handle and operator tools.
    pub(super) frame: &'a std::sync::Arc<crate::frame::Frame>,
    pub(super) state: &'a crate::level::LevelState,
    pub(super) dimension: &'a str,
    pub(super) values: &'a WorldValues,
    pub(super) hooks: &'a crate::plugins::Hooks<'a>,
    pub(super) items: ItemTick,
    /// The players' `ServerPlayer.tick`.
    pub(super) players: &'a crate::players::PlayerWalk<'a>,
    pub(super) in_end: bool,
    /// Whether the activation range is on (`performance.activation-range`).
    pub(super) activation: bool,
    /// What `max-tnt-per-tick` still allows this tick.
    pub(super) tnt_left: Option<u32>,
    /// `/hybrid profile`: the time of each entity by type and chunk.
    pub(super) profile: Option<crate::profiler::EntityProfile>,
}

impl WorldMobs {
    /// The tick of entity `id` in the walk; `ents` are the world's entities, taken out of
    /// `level` (they go back into it around the ticks that need the whole level).
    #[allow(
        clippy::too_many_lines,
        reason = "the per-kind dispatch of the walk, one branch per kind as in `ServerLevel.tick`"
    )]
    pub(super) fn tick_one(
        &mut self,
        level: &mut Level,
        run: &mut PhaseRun<'_>,
        ents: &mut Entities,
        id: EntityId,
    ) {
        let (global, frame, state, dimension, values, hooks) = (
            run.global,
            run.frame,
            run.state,
            run.dimension,
            run.values,
            run.hooks,
        );
        let (in_end, activation, items) = (run.in_end, run.activation, &run.items);
        let survival = &mut *run.survival;
        let tnt_left = &mut run.tnt_left;
        let profile = &mut run.profile;
        let Some(mut entity) = ents.store.get_mut(id) else {
            return;
        };
        entity.set_old_pos();
        let kind = entity.as_ref().kind();
        let pos = entity.as_ref().pos();
        if let Some(profile) = profile.as_mut() {
            profile.next(kind, BlockPos::containing(pos.x, pos.y, pos.z).chunk());
        }
        if kind == ids::LIGHTNING_BOLT {
            let chunk = BlockPos::containing(pos.x, pos.y, pos.z).chunk();
            if !level.chunks.in_entity_ticking_range(chunk) {
                return;
            }
            std::mem::swap(&mut *level.entities, ents);
            self.tick_bolt(level, survival, global, frame, dimension, id);
            std::mem::swap(&mut *level.entities, ents);
            return;
        }
        if kind == ids::OMINOUS_ITEM_SPAWNER {
            let chunk = BlockPos::containing(pos.x, pos.y, pos.z).chunk();
            if !level.chunks.in_entity_ticking_range(chunk) {
                return;
            }
            std::mem::swap(&mut *level.entities, ents);
            hybrid_game::block::tick_item_spawner(level, id);
            std::mem::swap(&mut *level.entities, ents);
            return;
        }
        if kind == ids::ITEM {
            // `ItemEntity.tick` in the same list as every other entity: `baseTick` handles
            // the portal before the item moves.
            let chunk = BlockPos::containing(pos.x, pos.y, pos.z).chunk();
            if !level.chunks.in_entity_ticking_range(chunk) {
                return;
            }
            if portal::tick_portal(level, &mut *ents, id, in_end, &mut self.cx.travel) {
                return;
            }
            let burn = {
                let chunks = &level.chunks;
                let (weather, climate) = (&survival.weather, survival.climate());
                let raining = |pos| raining_at(chunks, climate.map(|c| &**c), weather, pos);
                crate::blocks::tick_item(
                    &mut *ents,
                    level,
                    id,
                    level.min_y(),
                    items.settings,
                    &mut self.item_scratch,
                    &hybrid_game::item_entity::FireWorld {
                        blocks: &WorldBlocks(chunks),
                        facts: &state.block_facts,
                        types: &state.damage_types,
                        raining_at: &raining,
                        reacts: &|s| level.has_entity_inside(s),
                        // Set by the item's tick where a plugin listens.
                        veto: None,
                    },
                )
            };
            if !burn.is_none() {
                // Rare: the item took fire or lava damage.
                std::mem::swap(&mut *level.entities, ents);
                hybrid_game::item_entity::burn_effects(level, id, &burn);
                std::mem::swap(&mut *level.entities, ents);
                crate::blocks::finish_item(
                    &mut *ents,
                    level,
                    items.settings,
                    &mut self.item_scratch,
                );
            }
            portal::enter_portals(level, &mut *ents, id, &mut self.cx.gateways);
            return;
        }
        if kind == ids::FALLING_BLOCK || kind == ids::TNT {
            let chunk = BlockPos::containing(pos.x, pos.y, pos.z).chunk();
            if !level.chunks.in_entity_ticking_range(chunk) {
                return;
            }
            // `max-tnt-per-tick`: the rest waits for a later tick.
            if kind == ids::TNT
                && let Some(left) = tnt_left.as_mut()
            {
                if *left == 0 {
                    return;
                }
                *left -= 1;
            }
            self.tick_gravity_entity(level, ents, survival, global, frame, dimension, id);
            return;
        }
        if kind == ids::PLAYER {
            run.players.tick(level, ents, id);
            return;
        }
        let is_mob = is_mob_kind(kind);
        let is_special = is_special_kind(kind);
        let is_boat = BoatKind::of(kind).is_some();
        let is_minecart = MinecartKind::of(kind).is_some();
        let is_missile = hybrid_game::mob::is_missile_kind(kind);
        let is_decor = hybrid_game::decoration::ticks(kind);
        if !is_mob
            && !is_special
            && !is_boat
            && !is_minecart
            && !is_missile
            && !is_decor
            && !mob::is_arrow_kind(kind)
            && kind != ids::EXPERIENCE_ORB
            && kind != ids::AREA_EFFECT_CLOUD
        {
            return;
        }
        let chunk = BlockPos::containing(pos.x, pos.y, pos.z).chunk();
        // `inEntityTickingRange`: simulation level 31, not the block ticking ring at 32.
        if !level.chunks.in_entity_ticking_range(chunk) || !level.is_block_ticking(chunk) {
            // `checkDespawn` runs for the whole tick list, also outside the simulation distance.
            if is_mob && level.chunks.visibility(chunk) == Visibility::Ticking {
                self.despawn_idle(level, ents, values.difficulty(), id);
            }
            return;
        }
        if kind == ids::EXPERIENCE_ORB {
            if portal::tick_portal(level, &mut *ents, id, in_end, &mut self.cx.travel) {
                return;
            }
            std::mem::swap(&mut *level.entities, ents);
            hybrid_game::entities::tick_entity(level, id, kind);
            std::mem::swap(&mut *level.entities, ents);
            portal::enter_portals(level, &mut *ents, id, &mut self.cx.gateways);
            return;
        }
        // `performance.activation-range`: inactive mobs only age or think.
        let mut think = false;
        self.cx.ai_throttled = false;
        if is_mob && activation {
            match self.activation.check(&mut *ents, id) {
                Decision::Active => {}
                Decision::Throttled => self.cx.ai_throttled = true,
                Decision::Inactive => {
                    if self.despawn_idle(level, ents, values.difficulty(), id) {
                        return;
                    }
                    if let Some(m) = ents.mob_mut(id) {
                        hybrid_game::mob::activation_age(m);
                    }
                    return;
                }
                Decision::Think => {
                    if self.despawn_idle(level, ents, values.difficulty(), id) {
                        return;
                    }
                    think = true;
                }
            }
        }
        // Throwables handle portals inside their tick (`ThrowableProjectile.tick`).
        let throwable = is_missile && ents.missile(id).is_some_and(|d| d.kind.is_throwable());
        if !throwable
            && !think
            && portal::tick_portal(level, &mut *ents, id, in_end, &mut self.cx.travel)
        {
            return;
        }
        if kind == ids::VILLAGER && !think {
            let now = survival.tick_time.unwrap_or_else(|| level.game_time());
            mob::prepare_villager_beds(level, ents, id, now);
        }
        let mut random = level.lend_random();
        {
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
            let level_ref: &Level = level;
            if think {
                mob::think(level_ref, &mut *ents, &mut env, &mut self.cx, id);
            } else if is_mob {
                mob::tick(level_ref, &mut *ents, &mut env, &mut self.cx, id);
            } else if is_special {
                mob::special_tick(level_ref, &mut *ents, &mut env, &mut self.cx, id);
            } else if is_boat {
                vehicle::tick_boat(level_ref, &mut *ents, &mut env, &mut self.cx, id);
            } else if is_minecart {
                minecart::tick(level_ref, &mut *ents, &mut env, &mut self.cx, id);
            } else if mob::is_arrow_kind(kind) {
                mob::tick_arrow(level_ref, &mut *ents, &mut env, &mut self.cx, id);
            } else if is_missile {
                hybrid_game::mob::missile_tick(level_ref, &mut *ents, &mut env, &mut self.cx, id);
            } else if kind == ids::AREA_EFFECT_CLOUD {
                hybrid_game::effect::cloud_tick(level_ref, &mut *ents, &mut env, &mut self.cx, id);
            } else if is_decor {
                hybrid_game::decoration::tick(level_ref, &mut *ents, &mut env, &mut self.cx, id);
            }
        }
        level.restore_random(random);
        self.cx.ai_throttled = false;
        if !self.cx.actions.is_empty() || !self.cx.dragon_events.is_empty() {
            std::mem::swap(&mut *level.entities, ents);
            self.apply_actions(level, survival, global, frame, dimension);
            std::mem::swap(&mut *level.entities, ents);
        }
        if !throwable && !think {
            portal::enter_portals(level, &mut *ents, id, &mut self.cx.gateways);
        }
        if ents.mob(id).is_some_and(|m| m.removed) {
            ents.despawn_removed_mob(Some(level), id);
        }
        self.cx.despawn_removed(Some(level), &mut *ents);
    }

    /// `checkDespawn` of a mob that does not tick ([`mob::living::check_despawn_idle`]);
    /// a despawned mob leaves the world. Returns whether it did.
    fn despawn_idle(
        &mut self,
        level: &hybrid_game::level::Level,
        ents: &mut Entities,
        difficulty: hybrid_game::survival::Difficulty,
        id: EntityId,
    ) -> bool {
        if !mob::check_despawn_idle(ents, &self.cx, difficulty, id) {
            return false;
        }
        ents.despawn_removed_mob(Some(level), id);
        true
    }
}
