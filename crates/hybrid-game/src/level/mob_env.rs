//! Mob logic run from a block of the level (a dispenser shearing a sheep): the entities are
//! taken out of the level, the mob code runs with an [`Env`] built from the level, and what it
//! asks of the world is applied right away, as Vanilla does inside the block's tick.

use std::sync::OnceLock;

use hybrid_base::BlockPos;
use hybrid_data::block::BlockState;

use super::Level;
use crate::actions::{Game, RidingActions};
use crate::contact_blocks::BlockAccess;
use crate::contact_blocks::BlockFacts;
use crate::output::Effect;
use crate::rules::GameRules;
use crate::state::Entities;
use crate::state::context::Env;
use crate::state::context::MobContext;
use crate::state::damage::DamageTypes;
use crate::state::mob::world_action::WorldAction;

struct Blocks<'a>(&'a Level);

impl BlockAccess for Blocks<'_> {
    fn block_state(&self, pos: BlockPos) -> Option<BlockState> {
        self.0.is_loaded(pos).then(|| self.0.block(pos))
    }
}

/// Runs `f` with the level's entities, a mob environment over the level (its random, border,
/// difficulty and plugin hooks) and a mob context, then applies the effects, world actions
/// and removals it produced.
pub fn with_mob_env<R>(
    level: &mut Level,
    f: impl FnOnce(&Level, &mut Entities, &mut Env<'_>, &mut MobContext) -> R,
) -> R {
    static TYPES: OnceLock<DamageTypes> = OnceLock::new();
    static RULES: OnceLock<GameRules> = OnceLock::new();
    let types = TYPES.get_or_init(DamageTypes::built_in);
    let facts = BlockFacts::fluids_only();
    let rules = RULES.get_or_init(GameRules::default);
    let mut ents = std::mem::take(&mut level.entities);
    let mut random = level.lend_random();
    let mut out = Vec::new();
    let mut cx = MobContext::default();
    let r = {
        let level_ref: &Level = level;
        let blocks = Blocks(level_ref);
        let raining = |_| false;
        let mut no_gateway = |_| false;
        let names = |name: &str, _| hybrid_protocol::text::Component::text(name);
        let hooks = level_ref.hooks().cloned();
        let hooks: &dyn crate::hooks::GameHooks = match &hooks {
            Some(h) => &**h,
            None => &crate::hooks::NoHooks,
        };
        let mut env = Env {
            types,
            data: level_ref.game_data(),
            level: Some(level_ref),
            seeds: &level_ref.seeds,
            facts,
            blocks: &blocks,
            rules,
            difficulty: level_ref.spawner_env.difficulty,
            game_time: level_ref.game_time(),
            min_y: level_ref.min_y(),
            logical_height: level_ref.max_y() - level_ref.min_y() + 1,
            dimension: "",
            raining_at: &raining,
            border: Some(&level_ref.border),
            void_damage: level_ref.settings.void_damage,
            invulnerable_heal_exhaustion: level_ref.settings.invulnerable_heal_exhaustion,
            enter_gateway: &mut no_gateway,
            random: &mut random,
            out: &mut out,
            hooks,
            // The entities are lent to `f`: plugins read only the level's blocks here.
            hook_world: crate::hooks::HookWorld {
                level: Some(level_ref),
                entities: None,
                player: None,
                attributes: None,
                held: None,
            },
            display_name: &names,
            entity_team: &|_| None,
            ahead: &[],
            lend: None,
        };
        f(level_ref, &mut ents, &mut env, &mut cx)
    };
    level.restore_random(random);
    level.entities = ents;
    apply(level, out, cx);
    r
}

/// Applies what the mob code produced to the level.
fn apply(level: &mut Level, out: Vec<Effect>, mut cx: MobContext) {
    for effect in out {
        match effect {
            Effect::Tracking { entity, packet, .. } => {
                if let Some(pos) = level.entities.store.get(entity).map(|e| e.pos()) {
                    level.output().push_nearby((pos, 160.0, packet));
                }
            }
            Effect::Damage { entity, packet, .. } => {
                if let Some(pos) = level.entities.store.get(entity).map(|e| e.pos()) {
                    let packet = hybrid_protocol::SharedPacket::of(&packet);
                    level.output().push_nearby((pos, 160.0, packet));
                }
            }
            Effect::TrackingAt { pos, packet, .. } => {
                level.output().push_nearby((pos, 160.0, packet));
            }
            Effect::Nearby {
                pos, range, packet, ..
            } => level.output().push_nearby((pos, range, packet)),
            Effect::DropItem {
                dropper,
                uuid,
                random,
                pos,
                velocity,
                y_rot,
                pickup_delay,
                stack,
            } => {
                let item = crate::item::item_id(&stack);
                let network_id = level.network_ids().next();
                let id = level.entities.spawn_item(
                    network_id,
                    uuid,
                    pos,
                    velocity,
                    y_rot,
                    crate::state::item_entity::ItemData::new(stack, pickup_delay, None, random),
                );
                if let Some(dropper) = dropper
                    && let Some(hooks) = level
                        .entities
                        .hooks_for(crate::hooks::EventKind::EntityDropItem)
                    && !crate::hook_events::entity_drop_item(
                        &*hooks,
                        crate::hooks::HookWorld::of(level),
                        dropper,
                        uuid,
                        item,
                    )
                {
                    level.entities.despawn_unspawned(id);
                    continue;
                }
                level.spawned(id, crate::hooks::codes::spawn_reason::DEFAULT, 0);
            }
            Effect::Experience { pos, amount, .. } => level.output().experience.push((pos, amount)),
            Effect::GameEvent {
                event,
                pos,
                context,
            } => level.game_event(event, pos, context),
            _ => {}
        }
    }
    for action in std::mem::take(&mut cx.actions) {
        if let WorldAction::Particles(p) = action {
            level.send_particles_packet(*p);
        } else {
            action.apply_to_level(level);
        }
    }
    level.despawn_removed(&mut cx);
}

impl Level {
    /// [`MobContext::despawn_removed`](crate::mob::MobContext::despawn_removed) of this level,
    /// and what plugins' removals left for the level since.
    pub fn despawn_removed(&mut self, cx: &mut crate::state::context::MobContext) {
        if cx.discarded.is_empty() {
            self.post_dismounts();
        } else {
            self.with_lent_entities(|level, ents| cx.despawn_removed(Some(level), ents));
        }
    }

    /// [`Entities::remove_by_plugin`](crate::state::Entities::remove_by_plugin) of this level.
    /// A container's contents drop first, as `remove(DISCARDED)` does.
    pub fn remove_by_plugin(&mut self, id: hybrid_world::entity::EntityId) -> bool {
        self.entities.spill_contents(id);
        self.post_dismounts();
        self.with_lent_entities(|level, ents| ents.remove_by_plugin_in(Some(level), id))
    }

    /// [`Entities::despawn`](crate::state::Entities::despawn) of this level.
    pub fn despawn(&mut self, id: hybrid_world::entity::EntityId) {
        self.despawn_for(id, crate::gameplay_actions::remove_cause::DISCARD);
    }

    /// [`Entities::despawn_for`](crate::state::Entities::despawn_for) of this level.
    pub fn despawn_for(&mut self, id: hybrid_world::entity::EntityId, cause: u32) {
        if self.entities.riding_is_empty() {
            self.entities.despawn_for(id, cause);
        } else {
            self.with_lent_entities(|level, ents| ents.despawn_in(Some(level), id, cause));
        }
    }

    /// [`crate::riding::leave_removed`] of an entity of this level that leaves it.
    pub fn leave_removed(&mut self, id: hybrid_world::entity::EntityId) {
        if !self.entities.riding_is_empty() {
            self.with_lent_entities(|level, ents| {
                Game::leave_removed(ents, Some(level), id);
            });
        }
    }

    /// Runs `f` on the entities lent out next to the level, then posts the dismounts it left.
    pub(crate) fn with_lent_entities<R>(
        &mut self,
        f: impl FnOnce(&Level, &mut crate::state::Entities) -> R,
    ) -> R {
        let mut ents = self.lend_entities();
        let r = f(self, &mut ents);
        self.return_entities(ents);
        self.post_dismounts();
        r
    }

    /// [`crate::state::Entities::launch_event`] of `id` when it is a projectile, with the
    /// entities lent out next to the level for the plugins' reads. Whether it stays.
    pub(super) fn launch_event(&mut self, id: hybrid_world::entity::EntityId) -> bool {
        if !self.entities.is_projectile(id)
            || self
                .entities
                .hooks_for(crate::hooks::EventKind::ProjectileLaunch)
                .is_none()
        {
            return true;
        }
        let mut ents = self.lend_entities();
        let stays = ents.launch_event(Some(self), id, 0);
        self.return_entities(ents);
        stays
    }
}
