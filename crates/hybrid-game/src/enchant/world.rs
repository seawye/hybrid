//! Running the world effects of enchantments ([`hybrid_gamedata::enchant::world`]) on the
//! level: block changes, summons, explosions, particles and sounds.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{Game, LightningActions, SpearActions};
use hybrid_data::names;

pub use hybrid_gamedata::enchant::world::*;

use crate::level::explosion::{BlockInteraction, CustomExplosion, ExplosionStyle};
use crate::state::Level;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, Direction, Vec3};
use hybrid_chunk::HeightmapKind;
use hybrid_data::block::BlockState;
use hybrid_data::registry::HolderSetRef;
use hybrid_world::entity::EntityId;
use hybrid_worldgen::anchor::WorldGenerationContext;
use hybrid_worldgen::feature::state_provider::{self};
use std::sync::Arc;

/// Runs `f` with the entity's random (`Entity.getRandom`): a mob's or player's own, else the
/// shared entity random.
fn with_entity_random<T>(
    level: &mut Level,
    id: EntityId,
    f: impl FnOnce(&mut Level, &mut LegacyRandom) -> T,
) -> T {
    let taken = if let Some(m) = level.entities.mob_mut(id) {
        Some(std::mem::replace(&mut m.random, LegacyRandom::new(0)))
    } else {
        level
            .entities
            .player_mut(id)
            .map(|p| std::mem::replace(&mut p.survival.random, LegacyRandom::new(0)))
    };
    let Some(mut random) = taken else {
        let seeds = level.seeds.clone();
        return crate::experience_orb::with_entity_random(&seeds, |r| f(level, r));
    };
    let out = f(level, &mut random);
    if let Some(m) = level.entities.mob_mut(id) {
        m.random = random;
    } else if let Some(p) = level.entities.player_mut(id) {
        p.survival.random = random;
    }
    out
}

/// `serverLevel.gameEvent(entity, event, pos)`.
fn game_event(level: &mut Level, event: Option<&str>, entity: EntityId, pos: BlockPos) {
    let Some(id) = event.and_then(|e| hybrid_data::registry::GAME_EVENT.id(e)) else {
        return;
    };
    let context = crate::level::game_event::GameEventContext {
        source: Some(entity),
        affected: None,
        owner: None,
    };
    level.game_event(
        id,
        Vec3::new(
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        ),
        context,
    );
}

fn block_of(pos: Vec3) -> BlockPos {
    BlockPos::new(
        hybrid_base::math::floor(pos.x),
        hybrid_base::math::floor(pos.y),
        hybrid_base::math::floor(pos.z),
    )
}

/// `replace_block` / one block of `replace_disk` at `pos`: the predicate, then
/// `setBlockAndUpdate` with the provider's state and the game event.
fn replace_at(
    level: &mut Level,
    change: &BlockChange,
    entity: EntityId,
    pos: BlockPos,
    random: &mut LegacyRandom,
) {
    if change
        .predicate
        .as_ref()
        .is_some_and(|p| !p.test(level, pos))
    {
        return;
    }
    let state = change.state.get_state(level, random, pos);
    // `ENTITY_BLOCK_FORM` (Bukkit's `EntityBlockFormEvent`, e.g. Frost Walker's ice).
    if !crate::block::hook_events::passes(level, crate::hooks::EventKind::EntityBlockForm, |base| {
        crate::hooks::Event {
            pos,
            key: crate::block::hook_events::state_text(level.block(pos)),
            state: Some(state),
            entity: crate::block::hook_events::uuid(level, Some(entity)),
            ..base
        }
    }) {
        return;
    }
    if level.set_block_and_update(pos, state) {
        game_event(level, change.game_event.as_deref(), entity, pos);
    }
}

/// `EnchantmentEntityEffect.apply` of a world effect.
///
/// Returns the entity a `summon_entity` effect with `join_team` made, which then joins the
/// team of the affected entity (the caller has the scoreboard).
pub fn apply(level: &mut Level, a: &EnchantAction) -> Option<EntityId> {
    let entity = a.entity;
    match &a.effect {
        WorldEffect::ReplaceBlock(change) => {
            let pos = offset(block_of(a.pos), change.offset);
            with_entity_random(level, entity, |level, random| {
                replace_at(level, change, entity, pos, random);
            });
        }
        WorldEffect::ReplaceDisk(disk) => {
            let center = offset(block_of(a.pos), disk.change.offset);
            let (dist, height) = (
                disk.radius.calculate(a.level) as i32,
                disk.height.calculate(a.level) as i32,
            );
            // `BlockPos.betweenClosed(center - (dist, 0, dist), center + (dist, min(height - 1,
            // 0), dist))`: x fastest, then y, then z.
            let (y0, y1) = {
                let top = center.y.saturating_add(height.saturating_sub(1).min(0));
                (center.y.min(top), center.y.max(top))
            };
            let limit = f64::from(dist) * f64::from(dist);
            let span = |c: i32| {
                let (a, b) = (c.saturating_sub(dist), c.saturating_add(dist));
                a.min(b)..=a.max(b)
            };
            with_entity_random(level, entity, |level, random| {
                for z in span(center.z) {
                    for y in y0..=y1 {
                        for x in span(center.x) {
                            let dx = f64::from(x) + 0.5 - a.pos.x;
                            let dz = f64::from(z) + 0.5 - a.pos.z;
                            if dx * dx + dz * dz < limit {
                                replace_at(
                                    level,
                                    &disk.change,
                                    entity,
                                    BlockPos::new(x, y, z),
                                    random,
                                );
                            }
                        }
                    }
                }
            });
        }
        WorldEffect::SetBlockProperties(change) => {
            let pos = offset(block_of(a.pos), change.offset);
            let state = level.block(pos);
            let modified = change
                .properties
                .iter()
                .fold(state, |s, (k, v)| s.with_by_name(k, v).unwrap_or(s));
            if modified != state && level.set_block_and_update(pos, modified) {
                game_event(level, change.game_event.as_deref(), entity, pos);
            }
        }
        WorldEffect::RunFunction(id) => {
            let rot = level
                .entities
                .store
                .get(entity)
                .map_or((0.0, 0.0), |e| (e.rot().y_rot, e.rot().x_rot));
            if let Some(runner) = level.command_runner() {
                runner.run_function(level, id, entity, a.pos, rot);
            }
        }
        WorldEffect::Summon(summon) => {
            return apply_summon(level, a, summon).filter(|_| summon.join_team);
        }
        WorldEffect::Explode(e) => apply_explode(level, a, e),
    }
    None
}

/// `SummonEntityEffect.apply`: in spawnable bounds, an entity type picked with the level
/// random, made like `EntityType.spawn(level, pos, TRIGGERED)` (at the block's centre with its
/// yaw from the level random; a mob is finalized there and plays its ambient sound) and then
/// moved to the exact position; a lightning bolt's cause is a player owner. Returns the new
/// entity.
fn apply_summon(level: &mut Level, a: &EnchantAction, summon: &Summon) -> Option<EntityId> {
    let block = block_of(a.pos);
    let in_bounds = (-30_000_000..30_000_000).contains(&block.x)
        && (-30_000_000..30_000_000).contains(&block.z)
        && (-20_000_000..20_000_000).contains(&block.y);
    if !in_bounds {
        return None;
    }
    let types: Vec<String> = level.game_data().map_or_else(Vec::new, |d| {
        summon
            .entities
            .iter()
            .flat_map(|e| d.holder_set(names::registry::ENTITY_TYPE, e))
            .filter_map(|id| u16::try_from(id).ok())
            .filter_map(|id| hybrid_data::registry::ENTITY_TYPE.name(id))
            .map(str::to_owned)
            .collect()
    });
    let n = i32::try_from(types.len()).ok().filter(|&n| n > 0)?;
    // `HolderSet.getRandomElement(level.getRandom())`.
    let pick = level.random().next_int_bounded(n);
    let kind = usize::try_from(pick).ok().and_then(|i| types.get(i))?;
    if let Some(mob) =
        crate::mob::kinds::Kind::by_name(kind).filter(|k| k.family() != crate::mob::Family::Decor)
    {
        let id = crate::mob::animal::spawn_from_item(
            level,
            mob,
            &crate::item::ItemStack::EMPTY,
            block,
            crate::mob::fam::SpawnReason::Triggered,
            false,
            false,
        )?;
        // `snapTo(position, yRot, xRot)`.
        if let Some(mut e) = level.entities.store.get_mut(id) {
            e.set_pos(a.pos);
            e.set_old_pos();
        }
        return Some(id);
    }
    // `snapTo(..., wrapDegrees(level.getRandom().nextFloat() * 360), 0)`.
    let yaw = hybrid_base::math::wrap_degrees_f(RandomSource::next_float(level.random()) * 360.0);
    if kind == names::entity_type::LIGHTNING_BOLT {
        if !Game::may_strike(
            level,
            a.pos,
            false,
            crate::hooks::codes::lightning_cause::TRIDENT,
        ) {
            return None;
        }
        let bolt = Game::lightning_spawn(level, a.pos, false);
        let cause = a.owner.filter(|&o| level.entities.player(o).is_some());
        if let Some(b) = level.entities.bolt_mut(bolt) {
            b.cause = cause;
        }
        return Some(bolt);
    }
    let mut nbt = hybrid_nbt::Compound::new();
    nbt.insert("id", kind.as_str());
    nbt.insert(
        "Pos",
        hybrid_nbt::Tag::List(hybrid_nbt::List(vec![
            hybrid_nbt::Tag::Double(a.pos.x),
            hybrid_nbt::Tag::Double(a.pos.y),
            hybrid_nbt::Tag::Double(a.pos.z),
        ])),
    );
    nbt.insert(
        "Rotation",
        hybrid_nbt::Tag::List(hybrid_nbt::List(vec![
            hybrid_nbt::Tag::Float(yaw),
            hybrid_nbt::Tag::Float(0.0),
        ])),
    );
    // `EntityType.create`: the constructor takes its seed and UUID like `/summon`'s.
    let (uuid, seed) = level.new_uuid_and_seed();
    nbt.insert("UUID", hybrid_nbt::Tag::uuid(uuid));
    level
        .load_entity_seeded(nbt, Some(seed))
        .then(|| level.entities.store.by_uuid(uuid))
        .flatten()
}

/// `ExplodeEffect.apply`: `serverLevel.explode` at the position plus the offset with a
/// `SimpleExplosionDamageCalculator` and the effect's particles and sound.
fn apply_explode(level: &mut Level, a: &EnchantAction, e: &Explode) {
    let pos = Vec3::new(
        a.pos.x + e.offset.x,
        a.pos.y + e.offset.y,
        a.pos.z + e.offset.z,
    );
    let s = &level.settings;
    let decay = |rule: bool| {
        if rule {
            BlockInteraction::DestroyWithDecay
        } else {
            BlockInteraction::Destroy
        }
    };
    let interaction = match e.interaction {
        Interaction::None => BlockInteraction::Keep,
        Interaction::Block => decay(s.block_explosion_drop_decay),
        Interaction::Mob if s.mob_griefing => decay(s.mob_explosion_drop_decay),
        Interaction::Mob => BlockInteraction::Keep,
        Interaction::Tnt => decay(s.tnt_explosion_drop_decay),
        Interaction::Trigger => BlockInteraction::TriggerBlock,
    };
    let immune = e.immune.as_ref().map(|entries| {
        let mut ids: Vec<u16> = level.game_data().map_or_else(Vec::new, |d| {
            entries
                .iter()
                .flat_map(|x| d.holder_set(names::registry::BLOCK, x))
                .filter_map(|id| u16::try_from(id).ok())
                .collect()
        });
        ids.sort_unstable();
        ids
    });
    let damage = if e.damage_type.is_some() {
        a.damage.map(|kind| (kind, e.attribute_to_user))
    } else {
        None
    };
    let style = ExplosionStyle {
        damages_entities: e.damage_type.is_some(),
        knockback: e
            .knockback
            .as_ref()
            .map_or(1.0, |k| f64::from(k.calculate(a.level))),
        wind_sound: None,
        resistance: if immune.is_some() {
            crate::level::explosion::BlockResistance::Immune
        } else {
            crate::level::explosion::BlockResistance::Default
        },
        fire: e.create_fire,
        bad_respawn_point: false,
        damage,
    };
    level.explode_custom(
        e.attribute_to_user.then_some(a.entity),
        pos,
        e.radius.calculate(a.level).max(0.0),
        interaction,
        style,
        CustomExplosion {
            immune: immune.unwrap_or_default(),
            look: Arc::clone(&e.look),
        },
    );
}

/// Runs `f` with the random of an entity (`Entity.getRandom`) while the entities are out of
/// the level: a mob's or player's own, else the shared entity random.
pub fn with_ents_random<T>(
    seeds: &crate::seeds::Seeds,
    ents: &mut crate::state::Entities,
    id: EntityId,
    f: impl FnOnce(&mut LegacyRandom) -> T,
) -> T {
    if let Some(m) = ents.mob_mut(id) {
        return f(&mut m.random);
    }
    if let Some(p) = ents.player_mut(id) {
        return f(&mut p.survival.random);
    }
    crate::experience_orb::with_entity_random(seeds, f)
}

/// `SpawnParticlesEffect.apply` on `entity` at `pos`: the packet, its coordinates drawn from
/// the entity's random now.
pub fn spawn_particles(
    seeds: &crate::seeds::Seeds,
    ents: &mut crate::state::Entities,
    effect: &ParticleSpawn,
    entity: EntityId,
    pos: Vec3,
) -> Option<crate::level::particles::LevelParticles> {
    let dims = ents.store.get(entity)?.dims();
    let movement = Game::known_movement(ents, entity);
    Some(with_ents_random(seeds, ents, entity, |r| {
        effect.packet(pos, movement, (dims.width, dims.height), r)
    }))
}

/// `PlaySoundEffect.apply` on `entity` at `pos` (nothing for a silent entity): the sound,
/// its source, volume and pitch (drawn from the entity's random now).
pub fn sound(
    seeds: &crate::seeds::Seeds,
    ents: &mut crate::state::Entities,
    sounds: &[String],
    volume: &FloatProvider,
    pitch: &FloatProvider,
    level: i32,
    entity: EntityId,
) -> Option<(
    String,
    hybrid_protocol::packets::play::clientbound::SoundSource,
    f32,
    f32,
)> {
    use hybrid_protocol::packets::play::clientbound::SoundSource;
    if ents.mob(entity).is_some_and(|m| m.silent) {
        return None;
    }
    let sound = super::EntityEffect::sound_of_level(sounds, level)?.to_owned();
    let source = if ents.player(entity).is_some() {
        SoundSource::Players
    } else {
        ents.mob(entity).map_or(
            SoundSource::Neutral,
            super::super::mob::MobData::sound_source,
        )
    };
    let (v, p) = with_ents_random(seeds, ents, entity, |r| (volume.sample(r), pitch.sample(r)));
    Some((sound, source, v, p))
}

/// The [`EnchantAction`] of a world effect on `entity` at `pos`, with the damage type of an
/// `explode` resolved.
pub fn action(
    effect: &WorldEffect,
    level: i32,
    entity: EntityId,
    pos: Vec3,
    owner: Option<EntityId>,
    types: &crate::state::damage::DamageTypes,
) -> EnchantAction {
    let damage = match effect {
        WorldEffect::Explode(e) => e.damage_type.as_deref().and_then(|t| types.kind(t)),
        _ => None,
    };
    EnchantAction {
        effect: effect.clone(),
        level,
        entity,
        pos,
        owner,
        damage,
    }
}

/// `BlockPredicate.test(level, pos)` of an enchantment's block predicate.
pub trait BlockTestExt {
    /// `test(level, pos)`.
    fn test(&self, level: &Level, pos: BlockPos) -> bool;
}

impl BlockTestExt for BlockTest {
    fn test(&self, level: &Level, pos: BlockPos) -> bool {
        use hybrid_protocol::components_nbt::RegistryNames;
        match self {
            BlockTest::True => true,
            BlockTest::MatchingBlocks(o, entries) => Entry::has_block(
                level.game_data(),
                entries,
                level.block(offset(pos, *o)).block().0,
            ),
            BlockTest::MatchingFluids(o, entries, state) => {
                let fluid = level.block(offset(pos, *o)).fluid_state();
                Entry::has_fluid(level.game_data(), entries, fluid.info().fluid)
                    && state.iter().all(|p| p.matches(fluid))
            }
            BlockTest::BelowHeightmap(kind) => {
                // Live chunks keep no generation heightmaps; they count the same blocks.
                let kind = match kind {
                    HeightmapKind::WorldSurfaceWg => HeightmapKind::WorldSurface,
                    HeightmapKind::OceanFloorWg => HeightmapKind::OceanFloor,
                    kind => *kind,
                };
                pos.y < level.heightmap_y(kind, pos)
            }
            BlockTest::HasSturdyFace(o, d) => {
                crate::block_types::is_face_sturdy(level.block(offset(pos, *o)), *d)
            }
            BlockTest::Solid(o) => crate::block_types::is_solid(level.block(offset(pos, *o))),
            BlockTest::Replaceable(o) => {
                crate::block_types::can_be_replaced(level.block(offset(pos, *o)))
            }
            BlockTest::WouldSurvive(o, state) => level.can_survive(*state, offset(pos, *o)),
            BlockTest::InsideWorldBounds(o) => {
                let y = offset(pos, *o).y;
                y >= level.min_y() && y <= level.max_y()
            }
            BlockTest::AnyOf(l) => l.iter().any(|t| t.test(level, pos)),
            BlockTest::AllOf(l) => l.iter().all(|t| t.test(level, pos)),
            BlockTest::Not(t) => !t.test(level, pos),
            BlockTest::Unobstructed => crate::enchant::location::unobstructed(
                level,
                hybrid_data::block::ids::STONE.default_state(),
                pos,
            ),
            BlockTest::VolumeMatch(min, max, t) => (min[0]..=max[0]).all(|x| {
                (min[2]..=max[2])
                    .all(|z| (min[1]..=max[1]).all(|y| t.test(level, pos.offset(x, y, z))))
            }),
            BlockTest::MatchingBiomes(entries) => {
                const BIOME: &str = names::registry::WORLDGEN_BIOME;
                let Some(name) = level
                    .climate()
                    .map(|c| c.biomes.get(level.biome(pos)).name.clone())
                else {
                    return false;
                };
                let Some(d) = level.game_data() else {
                    return false;
                };
                let id = hybrid_protocol::item::InstalledRegistries
                    .entry_id(BIOME, &name)
                    .and_then(|id| u32::try_from(id).ok());
                entries.iter().any(|e| match HolderSetRef::parse(e) {
                    HolderSetRef::Tag(_) => {
                        id.is_some_and(|id| d.holder_set(BIOME, e).contains(&id))
                    }
                    HolderSetRef::Id(entry) => *entry == *name,
                })
            }
            BlockTest::HeightRange(min, max) => {
                // `WorldGenerationContext.of(level)` of a server level: its own range and sea
                // level.
                let context = WorldGenerationContext::new(
                    level.min_y(),
                    level.max_y() - level.min_y() + 1,
                    crate::mob::sea_level(level),
                );
                pos.y >= min.resolve_y(&context) && pos.y <= max.resolve_y(&context)
            }
            BlockTest::Unsupported => false,
        }
    }
}

/// `BlockStateProvider.getState` on a level.
pub trait StateProviderExt {
    /// `getState(level, random, pos)`.
    fn get_state(&self, level: &Level, random: &mut LegacyRandom, pos: BlockPos) -> BlockState;
    /// `getOptionalState(level, random, pos)`.
    fn get_optional_state(
        &self,
        level: &Level,
        random: &mut LegacyRandom,
        pos: BlockPos,
    ) -> Option<BlockState>;
}

impl StateProviderExt for StateProvider {
    fn get_state(&self, level: &Level, random: &mut LegacyRandom, pos: BlockPos) -> BlockState {
        self.get_optional_state(level, random, pos)
            .unwrap_or_else(|| level.block(pos))
    }

    fn get_optional_state(
        &self,
        level: &Level,
        random: &mut LegacyRandom,
        pos: BlockPos,
    ) -> Option<BlockState> {
        match self {
            StateProvider::Simple(s) => Some(*s),
            StateProvider::Weighted(list) => {
                // `WeightedList.getRandomOrThrow`.
                let total: i32 = list.iter().map(|(_, w)| *w).sum();
                if total <= 0 {
                    return None;
                }
                let mut pick = random.next_int_bounded(total);
                for (state, weight) in list {
                    pick -= weight;
                    if pick < 0 {
                        return Some(*state);
                    }
                }
                None
            }
            StateProvider::RandomBlock(blocks) => {
                let n = i32::try_from(blocks.len()).ok().filter(|&n| n > 0)?;
                let i = usize::try_from(random.next_int_bounded(n)).ok()?;
                blocks.get(i).copied()
            }
            StateProvider::RuleBased(fallback, rules) => {
                for (test, then) in rules {
                    if test.test(level, pos)
                        && let Some(s) = then.get_optional_state(level, random, pos)
                    {
                        return Some(s);
                    }
                }
                fallback
                    .as_ref()
                    .and_then(|f| f.get_optional_state(level, random, pos))
            }
            StateProvider::Noise(p) => p.0.noise_state(random, pos),
            // `RandomizedIntStateProvider.getState`: a value the property does not have keeps
            // the state (Vanilla throws).
            StateProvider::RandomizedInt(source, name, values) => {
                let state = source.get_state(level, random, pos);
                let Some(property) = state_provider::integer_property(state, name) else {
                    return Some(state);
                };
                let value = values.sample(random).to_string();
                Some(state.with_by_name(property.name, &value).unwrap_or(state))
            }
            StateProvider::Rotated(source, direction) => {
                // `Direction.getRandom(random)` before the source's state.
                let direction = if let Some(d) = direction {
                    *d
                } else {
                    let i = usize::try_from(random.next_int_bounded(6)).unwrap_or(0);
                    Direction::ALL.get(i).copied().unwrap_or(Direction::Down)
                };
                Some(state_provider::rotate(
                    source.get_state(level, random, pos),
                    direction,
                ))
            }
            StateProvider::CopyProperties(source) => Some(state_provider::with_properties_of(
                source.get_state(level, random, pos),
                level.block(pos),
            )),
            StateProvider::Unsupported => None,
        }
    }
}
