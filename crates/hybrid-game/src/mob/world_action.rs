//! Explosion requests and the world actions mob ticks hand back to the level.

use crate::actions::{DecorationActions, EnchantActions, Game, MinecartActions};
use hybrid_data::names;

use super::nbt;
use hybrid_base::BlockPos;
use hybrid_world::entity::EntityId;

pub use crate::state::mob::world_action::{ExplosionRequest, WindBurst, WorldAction};

impl ExplosionRequest {
    /// `Level.explode` with the block interaction of the rules (`ExplosionInteraction.MOB` or
    /// `TNT`).
    pub fn run(&self, level: &mut crate::state::Level, rules: &crate::rules::GameRules) {
        use crate::level::explosion::BlockInteraction;
        use crate::rules::Rule;
        let decay = if self.mob {
            Rule::MOB_EXPLOSION_DROP_DECAY
        } else {
            Rule::TNT_EXPLOSION_DROP_DECAY
        };
        let interaction = if self.mob && !rules.bool(Rule::MOB_GRIEFING) {
            BlockInteraction::Keep
        } else if rules.bool(decay) {
            BlockInteraction::DestroyWithDecay
        } else {
            BlockInteraction::Destroy
        };
        // `getIndirectSourceEntity`: a living source caused it itself.
        level.explode_with(
            self.source,
            self.indirect.or(self.source),
            self.pos,
            self.radius,
            interaction,
            crate::level::explosion::ExplosionStyle {
                resistance: self.resistance,
                fire: self.fire,
                ..Default::default()
            },
        );
    }
}

impl WorldAction {
    /// Runs an explosion ([`WorldAction::Explode`], [`WorldAction::ExplodeWith`]) with the
    /// block interaction of the rules; returns `false` for every other action. The entities
    /// it hurts wait in the level's `explosion_hurts` for the caller.
    pub fn explode(
        &self,
        level: &mut crate::state::Level,
        rules: &crate::rules::GameRules,
    ) -> bool {
        use crate::level::explosion::BlockInteraction;
        use crate::rules::Rule;
        match *self {
            WorldAction::Explode(ref e) => e.run(level, rules),
            WorldAction::ExplodeWith {
                source,
                indirect,
                pos,
                radius,
                blocks,
            } => {
                // `ExplosionInteraction.BLOCK` decays with `blockExplosionDropDecay`.
                let interaction = if !blocks {
                    BlockInteraction::Keep
                } else if rules.bool(Rule::BLOCK_EXPLOSION_DROP_DECAY) {
                    BlockInteraction::DestroyWithDecay
                } else {
                    BlockInteraction::Destroy
                };
                level.explode(source, indirect, pos, radius, interaction);
            }
            _ => return false,
        }
        true
    }

    /// Applies the actions that need nothing but the level; returns `false` for the others.
    pub fn apply_to_level(&self, level: &mut crate::state::Level) -> bool {
        match *self {
            WorldAction::SetBlock(pos, block, flags) => {
                level.set_block(pos, block, flags);
            }
            WorldAction::DestroyBlock(pos, drop) => {
                level.destroy_block(pos, drop, None);
            }
            WorldAction::PlaceShaped(pos, state) => {
                let state = hybrid_block::update_from_neighbour_shapes(level, state, pos);
                level.set_block(pos, state, 3);
            }
            WorldAction::StatueName(pos, ref name) => set_statue_name(level, pos, name.as_deref()),
            WorldAction::LevelEvent(event, pos, data) => {
                level.level_event(None, event, pos, data);
            }
            WorldAction::GlobalLevelEvent(event, pos, data) => {
                level.global_level_event(event, pos, data);
            }
            WorldAction::EntityInside(pos, id) => {
                if level.entities.store.contains(id) {
                    level.entity_inside(pos, id);
                }
            }
            WorldAction::StepOn(pos, id) => {
                if level.entities.store.contains(id) {
                    crate::block::contact::step_on(level, pos, id);
                }
            }
            WorldAction::SpawnCloud(pos, ref data) => {
                let seeds = level.seeds.clone();
                level.with_spawn_world(|ents, level, ids| {
                    crate::effect::cloud::spawn_cloud(
                        &seeds,
                        ents,
                        level,
                        ids,
                        pos,
                        (**data).clone(),
                    );
                });
            }
            WorldAction::PlayerDeathEffects(player, cramming) => {
                crate::effect::living::player_death_effects(level, player, cramming);
            }
            WorldAction::BubbleColumnParticles(pos) => {
                crate::level::particles::bubble_column_particles(level, pos);
            }
            WorldAction::TrampleFarmland(pos, id, known) => {
                crate::block::contact::trample_farmland(level, pos, Some(id), known);
            }
            WorldAction::DestroyBlockBy(pos, drop, id) => {
                level.destroy_block(pos, drop, Some(id));
            }
            WorldAction::PiglinAnger(player) => {
                level.output().piglin_anger.push((player, true));
            }
            WorldAction::Enchant(ref a) => {
                Game::enchant_apply(level, a);
            }
            WorldAction::ProjectileHitBlock(pos, at, id, speed) => {
                crate::block::projectile_hit::projectile_hit_block(level, pos, at, id, speed);
            }
            WorldAction::HopperMinecart(id, pos) => Game::hopper_suck(level, id, pos),
            WorldAction::SpawnerMinecart(id) => crate::block::spawner::tick_minecart(level, id),
            WorldAction::DestroyLootVehicle(ref drop) => {
                Game::destroy_with_loot(level, (**drop).clone());
            }
            WorldAction::OutputSignal(pos) => {
                level.update_neighbour_for_output_signal(pos, hybrid_data::block::ids::AIR);
            }
            WorldAction::MinecartCommand(id) => {
                crate::block::technical::command_block::perform_command(
                    level,
                    crate::block::technical::command_block::Owner::Minecart(id),
                );
            }
            WorldAction::BurningInCauldron(pos) => {
                crate::block::cauldron::burning_inside(level, pos);
            }
            WorldAction::RingBell(pos, entity) => {
                crate::block::bell::attempt_to_ring(level, entity, pos, None);
            }
            WorldAction::PopResource(pos, ref stack) => {
                crate::block::drops::pop_resource(level, pos, stack.clone());
            }
            WorldAction::PickGlowBerries(pos, by) => {
                let state = level.block(pos);
                if state.get(hybrid_data::block::property::BERRIES) == Some(true) {
                    crate::block::interact::cave_vines_use(level, Some(by), 0, state, pos);
                }
            }
            WorldAction::EnterHive {
                hive,
                bee,
                ref data,
                flower,
            } => crate::block::beehive::add_occupant(level, hive, bee, data, flower),
            WorldAction::CreakingHurt(pos) => {
                crate::block::creaking_heart::creaking_hurt(level, pos);
            }
            WorldAction::BreakDecoration(id) => Game::break_in_level(level, id),
            WorldAction::ContainerOpen(c, open, by) => container_open(level, c, open, by),
            WorldAction::ContainerSlots(c, ref slots) => {
                for (slot, stack) in slots {
                    c.set(level, *slot, stack.clone());
                }
                c.set_changed(level);
            }
            WorldAction::BoneMeal(pos) => {
                let mut meal = crate::item::ItemStack::new(hybrid_data::item::ids::BONE_MEAL.0, 1);
                crate::block::bonemeal::grow_crop(level, pos, &mut meal);
            }
            WorldAction::TrampleTurtleEgg {
                pos,
                by,
                can_destroy,
                randomness,
            } => crate::block::eggs::trample_turtle_egg(level, pos, by, can_destroy, randomness),
            WorldAction::SetDoorOpen(pos, open, source) => {
                crate::block::redstone::set_door_open(level, pos, open, source);
            }
            WorldAction::Particles(ref p) => level.send_particles_packet((**p).clone()),
            WorldAction::WindBurst(b) => wind_burst(level, b),
            WorldAction::Explode(_)
            | WorldAction::ExplodeWith { .. }
            | WorldAction::Level(_)
            | WorldAction::PearlLanding(_)
            | WorldAction::ConvertTeam { .. } => {
                return false;
            }
        }
        true
    }
}

/// [`WorldAction::StatueName`]: names the copper golem statue at `pos`.
fn set_statue_name(level: &mut crate::state::Level, pos: BlockPos, name: Option<&[u8]>) {
    if let Some(crate::level::block_entity::BlockEntity::CopperGolemStatue(c)) =
        level.block_entity_mut(pos)
    {
        let mut components = c.take().map(|b| *b).unwrap_or_default();
        components.remove(names::data_component_type::CUSTOM_NAME);
        if let Some(tag) = name.and_then(nbt::component_tag) {
            components.insert(names::data_component_type::CUSTOM_NAME, tag);
        }
        *c = (!components.is_empty()).then(|| Box::new(components));
        level.block_entity_changed(pos);
    }
}

/// [`WorldAction::ContainerOpen`]: opens or closes the halves of a block container.
fn container_open(
    level: &mut crate::state::Level,
    c: crate::block::container::ContainerRef,
    open: bool,
    by: EntityId,
) {
    let halves = match c {
        crate::block::container::ContainerRef::Block(p) => [Some(p), None],
        crate::block::container::ContainerRef::Double(a, b) => [Some(a), Some(b)],
        crate::block::container::ContainerRef::Entity(_)
        | crate::block::container::ContainerRef::Composter(..) => [None, None],
    };
    for p in halves.into_iter().flatten() {
        if open {
            crate::block::container::start_open(level, p, false, Some(by));
        } else {
            crate::block::container::stop_open(level, p, false, Some(by));
        }
    }
}

/// [`WorldAction::WindBurst`]: the knockback-only explosion of a wind charge.
fn wind_burst(level: &mut crate::state::Level, b: WindBurst) {
    // `ExplosionInteraction.TRIGGER` without damage (`damagesEntities` off).
    level.explode_with(
        b.source,
        None,
        b.pos,
        b.radius,
        crate::level::explosion::BlockInteraction::TriggerBlock,
        crate::level::explosion::ExplosionStyle {
            damages_entities: false,
            knockback: b.knockback,
            wind_sound: Some(b.sound),
            resistance: crate::level::explosion::BlockResistance::WindCharge,
            fire: false,
            bad_respawn_point: false,
            damage: None,
        },
    );
}
