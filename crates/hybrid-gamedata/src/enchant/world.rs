//! The enchantment entity effects that change the world (`replace_block`, `replace_disk`,
//! `set_block_properties`, `run_function`, `summon_entity`, `explode`) and their parts read
//! from the enchantment definitions: block predicates (`BlockPredicate`), block state
//! providers (`BlockStateProvider`), float providers and the particle sources of
//! `spawn_particles`. The effects that need the level wait in a [`EnchantAction`]
//! (`WorldAction::Enchant`) until the level is at hand.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_data::names;
use std::sync::Arc;

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, Direction, Vec3};
use hybrid_chunk::HeightmapKind;
use hybrid_data::block::{BlockId, BlockState};
use hybrid_data::registry::{HolderSetRef, qualify, qualify_entry};
use hybrid_world::entity::EntityId;
use hybrid_worldgen::anchor::VerticalAnchor;
use hybrid_worldgen::carver::providers::IntProvider;
use hybrid_worldgen::feature::placement::parse_heightmap;
use hybrid_worldgen::feature::predicate::FluidProperty;
use hybrid_worldgen::feature::state_provider::BlockStateProvider as NoiseProvider;
use serde_json::Value;

use super::{FloatRandom, LevelBased};
use crate::explosion::ExplosionLook;
use hybrid_protocol::packets::play::clientbound::Particle;

fn f32_of(v: &Value) -> Option<f32> {
    v.as_f64().map(|v| v as f32)
}

fn int_of(v: &Value) -> Option<i32> {
    v.as_i64().and_then(|v| i32::try_from(v).ok())
}

fn kind_of(o: &serde_json::Map<String, Value>) -> &str {
    o.get("type")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim_start_matches("minecraft:")
}

/// A holder set (`"ns:id"`, `"#ns:tag"` or a list of ids) as its entries.
pub fn holder_entries(v: &Value) -> Option<Vec<String>> {
    match v {
        Value::String(s) => Some(vec![qualify_entry(s).into_owned()]),
        Value::Array(a) => a
            .iter()
            .map(|e| e.as_str().map(|s| qualify(s).into_owned()))
            .collect(),
        _ => None,
    }
}

/// `Vec3i.CODEC` (`[x, y, z]`), zero when absent.
fn vec3i(v: Option<&Value>) -> Option<[i32; 3]> {
    match v {
        None => Some([0; 3]),
        Some(v) => match v.as_array()?.as_slice() {
            [x, y, z] => Some([int_of(x)?, int_of(y)?, int_of(z)?]),
            _ => None,
        },
    }
}

#[inline]
pub fn offset(pos: BlockPos, o: [i32; 3]) -> BlockPos {
    pos.offset(o[0], o[1], o[2])
}

/// `FloatProvider`.
#[derive(Clone, Debug, PartialEq)]
pub enum FloatProvider {
    Constant(f32),
    /// `uniform`: `min_inclusive`, `max_exclusive`.
    Uniform(f32, f32),
    /// `clamped_normal`: mean, deviation, min, max.
    ClampedNormal(f32, f32, f32, f32),
    /// `trapezoid`: min, max, plateau.
    Trapezoid(f32, f32, f32),
}

impl FloatProvider {
    /// Parses `FloatProviders.CODEC`: a number or a typed provider.
    pub fn parse(v: &Value) -> Option<FloatProvider> {
        if let Some(n) = f32_of(v) {
            return Some(FloatProvider::Constant(n));
        }
        let o = v.as_object()?;
        let f = |k: &str| o.get(k).and_then(f32_of);
        Some(match kind_of(o) {
            "constant" => FloatProvider::Constant(f("value")?),
            "uniform" => FloatProvider::Uniform(f("min_inclusive")?, f("max_exclusive")?),
            "clamped_normal" => {
                FloatProvider::ClampedNormal(f("mean")?, f("deviation")?, f("min")?, f("max")?)
            }
            "trapezoid" => FloatProvider::Trapezoid(f("min")?, f("max")?, f("plateau")?),
            _ => return None,
        })
    }

    /// `sample(random)`.
    pub fn sample(&self, random: &mut dyn FloatRandom) -> f32 {
        match *self {
            FloatProvider::Constant(v) => v,
            // `Mth.randomBetween`.
            FloatProvider::Uniform(min, max) => random.next_float() * (max - min) + min,
            // `Mth.clamp(Mth.normal(random, mean, deviation), min, max)`.
            FloatProvider::ClampedNormal(mean, deviation, min, max) => {
                (mean + random.next_gaussian() as f32 * deviation).clamp(min, max)
            }
            FloatProvider::Trapezoid(min, max, plateau) => {
                let range = max - min;
                let plateau_start = (range - plateau) / 2.0;
                let plateau_end = range - plateau_start;
                min + random.next_float() * plateau_end + random.next_float() * plateau_start
            }
        }
    }
}

/// An entry of a block or fluid holder set: a registry id or a tag.
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Id(u16),
    Tag(String),
}

impl Entry {
    fn parse_blocks(v: &Value) -> Option<Vec<Entry>> {
        holder_entries(v)?
            .into_iter()
            .map(|e| match HolderSetRef::parse(&e) {
                HolderSetRef::Tag(tag) => Some(Entry::Tag(tag.into_owned())),
                HolderSetRef::Id(id) => BlockId::by_name(&id).map(|b| Entry::Id(b.0)),
            })
            .collect()
    }

    fn parse_fluids(v: &Value) -> Option<Vec<Entry>> {
        holder_entries(v)?
            .into_iter()
            .map(|e| match HolderSetRef::parse(&e) {
                HolderSetRef::Tag(tag) => Some(Entry::Tag(tag.into_owned())),
                HolderSetRef::Id(id) => hybrid_data::registry::FLUID.id(&id).map(Entry::Id),
            })
            .collect()
    }

    #[inline]
    pub fn has_block(data: Option<&crate::GameData>, entries: &[Entry], block: u16) -> bool {
        entries.iter().any(|e| match e {
            Entry::Id(id) => *id == block,
            Entry::Tag(tag) => data.is_some_and(|d| d.block_in_tag(block, tag)),
        })
    }

    pub fn has_fluid(data: Option<&crate::GameData>, entries: &[Entry], fluid: u16) -> bool {
        entries.iter().any(|e| match e {
            Entry::Id(id) => *id == fluid,
            Entry::Tag(tag) => data.is_some_and(|d| {
                d.holder_set(names::registry::FLUID, &format!("#{tag}"))
                    .contains(&u32::from(fluid))
            }),
        })
    }
}

/// A block predicate (`BlockPredicate`) on a position of the level.
#[derive(Clone, Debug, PartialEq)]
pub enum BlockTest {
    True,
    MatchingBlocks([i32; 3], Vec<Entry>),
    /// `matching_fluids`: the fluid type and every property of its state.
    MatchingFluids([i32; 3], Vec<Entry>, Vec<FluidProperty>),
    /// `below_heightmap`: `y < getHeight(heightmap, x, z)`.
    BelowHeightmap(HeightmapKind),
    HasSturdyFace([i32; 3], Direction),
    Solid([i32; 3]),
    Replaceable([i32; 3]),
    WouldSurvive([i32; 3], BlockState),
    InsideWorldBounds([i32; 3]),
    AnyOf(Vec<BlockTest>),
    AllOf(Vec<BlockTest>),
    Not(Box<BlockTest>),
    /// `unobstructed`: no entity that blocks building is in the block (the offset is not
    /// used, like in Vanilla).
    Unobstructed,
    /// `volume_match`: the predicate at every offset of the box.
    VolumeMatch([i32; 3], [i32; 3], Box<BlockTest>),
    /// `matching_biomes`: the biome holder set entries (`"ns:id"` or `"#tag"`).
    MatchingBiomes(Vec<String>),
    /// `height_range`: the Y lies within the anchors resolved against the level.
    HeightRange(VerticalAnchor, VerticalAnchor),
    /// A definition that is not understood: never true.
    Unsupported,
}

fn direction(name: &str) -> Option<Direction> {
    Some(match name {
        "down" => Direction::Down,
        "up" => Direction::Up,
        "north" => Direction::North,
        "south" => Direction::South,
        "west" => Direction::West,
        "east" => Direction::East,
        _ => return None,
    })
}

impl BlockTest {
    /// Parses `BlockPredicate.CODEC`. A predicate with any part that is not understood is
    /// [`BlockTest::Unsupported`] as a whole (inside a `not` the part would hold).
    pub fn parse(v: &Value) -> BlockTest {
        Self::try_parse(v).unwrap_or_else(|| {
            log::warn!("enchantment block predicate is not valid, it never matches: {v}");
            BlockTest::Unsupported
        })
    }

    fn try_parse(v: &Value) -> Option<BlockTest> {
        let o = v.as_object()?;
        let off = || vec3i(o.get("offset"));
        let list = |k: &str| -> Option<Vec<BlockTest>> {
            o.get(k)?
                .as_array()?
                .iter()
                .map(BlockTest::try_parse)
                .collect()
        };
        Some(match kind_of(o) {
            "true" => BlockTest::True,
            "matching_blocks" => {
                BlockTest::MatchingBlocks(off()?, Entry::parse_blocks(o.get("blocks")?)?)
            }
            "matching_block_tag" => BlockTest::MatchingBlocks(
                off()?,
                vec![Entry::Tag(qualify(o.get("tag")?.as_str()?).into_owned())],
            ),
            "matching_fluids" => {
                let state = match o.get("state") {
                    None => Vec::new(),
                    Some(state) => FluidProperty::parse_all(state).ok()?,
                };
                BlockTest::MatchingFluids(off()?, Entry::parse_fluids(o.get("fluids")?)?, state)
            }
            "below_heightmap" => {
                BlockTest::BelowHeightmap(parse_heightmap(o.get("heightmap")?).ok()?)
            }
            "has_sturdy_face" => {
                BlockTest::HasSturdyFace(off()?, direction(o.get("direction")?.as_str()?)?)
            }
            "solid" => BlockTest::Solid(off()?),
            "replaceable" => BlockTest::Replaceable(off()?),
            "would_survive" => BlockTest::WouldSurvive(
                off()?,
                hybrid_worldgen::blocks::parse_block_state(o.get("state")?).ok()?,
            ),
            "inside_world_bounds" => BlockTest::InsideWorldBounds(off()?),
            "matching_biomes" => BlockTest::MatchingBiomes(holder_entries(o.get("biomes")?)?),
            "height_range" => BlockTest::HeightRange(
                VerticalAnchor::parse(o.get("min_inclusive")?).ok()?,
                VerticalAnchor::parse(o.get("max_inclusive")?).ok()?,
            ),
            "any_of" => BlockTest::AnyOf(list("predicates")?),
            "all_of" => BlockTest::AllOf(list("predicates")?),
            "not" => BlockTest::Not(Box::new(BlockTest::try_parse(o.get("predicate")?)?)),
            "unobstructed" => BlockTest::Unobstructed,
            "volume_match" => BlockTest::VolumeMatch(
                vec3i(Some(o.get("min")?))?,
                vec3i(Some(o.get("max")?))?,
                Box::new(BlockTest::try_parse(o.get("match")?)?),
            ),
            _ => return None,
        })
    }
}

/// A noise based provider of worldgen, equal by identity (its noise is built once at load).
#[derive(Clone, Debug)]
pub struct NoiseState(pub Arc<NoiseProvider>);

impl PartialEq for NoiseState {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// A block state provider (`BlockStateProvider`).
#[derive(Clone, Debug, PartialEq)]
pub enum StateProvider {
    /// A plain state or `simple`.
    Simple(BlockState),
    /// `weighted`: states with their weights.
    Weighted(Vec<(BlockState, i32)>),
    /// `random_block`: the default state of one of the blocks.
    RandomBlock(Vec<BlockState>),
    /// `rule_based`: the first rule whose predicate holds, else the fallback.
    RuleBased(Option<Box<StateProvider>>, Vec<(BlockTest, StateProvider)>),
    /// `noise`, `dual_noise` and `noise_threshold` (worldgen's providers: they read no
    /// blocks).
    Noise(NoiseState),
    /// `randomized_int`: the source's state with an integer property set to a sample.
    RandomizedInt(Box<StateProvider>, String, IntProvider),
    /// `rotated`: the source's state turned towards a fixed or random direction.
    Rotated(Box<StateProvider>, Option<Direction>),
    /// `copy_properties`: the source's state with the properties of the block at the
    /// position.
    CopyProperties(Box<StateProvider>),
    /// Registry references and unknown types: the effect does nothing.
    Unsupported,
}

impl StateProvider {
    /// Parses `BlockStateProvider.CODEC`: a block state or a typed provider.
    pub fn parse(v: &Value) -> StateProvider {
        let parse_state = |v: &Value| hybrid_worldgen::blocks::parse_block_state(v).ok();
        let Some(o) = v.as_object().filter(|o| o.contains_key("type")) else {
            return parse_state(v).map_or(StateProvider::Unsupported, StateProvider::Simple);
        };
        let parsed = match kind_of(o) {
            "simple" => o
                .get("state")
                .and_then(parse_state)
                .map(StateProvider::Simple),
            "weighted" => o.get("entries").and_then(Value::as_array).and_then(|a| {
                a.iter()
                    .map(|e| Some((parse_state(e.get("data")?)?, int_of(e.get("weight")?)?)))
                    .collect::<Option<Vec<_>>>()
                    .map(StateProvider::Weighted)
            }),
            "random_block" => o
                .get("blocks")
                .and_then(holder_entries)
                .and_then(|entries| {
                    entries
                        .iter()
                        .map(|e| {
                            BlockId::by_name(e).map(hybrid_data::block::BlockId::default_state)
                        })
                        .collect::<Option<Vec<_>>>()
                        .map(StateProvider::RandomBlock)
                }),
            "rule_based" => o.get("rules").and_then(Value::as_array).map(|rules| {
                StateProvider::RuleBased(
                    o.get("fallback").map(|f| Box::new(StateProvider::parse(f))),
                    rules
                        .iter()
                        .map(|r| {
                            (
                                r.get("if_true")
                                    .map_or(BlockTest::Unsupported, BlockTest::parse),
                                r.get("then")
                                    .map_or(StateProvider::Unsupported, StateProvider::parse),
                            )
                        })
                        .collect(),
                )
            }),
            kind @ ("noise" | "dual_noise" | "noise_threshold") => {
                NoiseProvider::parse_noise_kind(kind, v)
                    .ok()
                    .map(|p| StateProvider::Noise(NoiseState(Arc::new(p))))
            }
            "randomized_int" => o
                .get("source")
                .zip(o.get("values"))
                .and_then(|(src, values)| {
                    Some(StateProvider::RandomizedInt(
                        Box::new(StateProvider::parse(src)),
                        o.get("property")?.as_str()?.to_owned(),
                        IntProvider::from_json(values).ok()?,
                    ))
                }),
            "rotated" => o.get("state").and_then(|state| {
                let direction = match o.get("direction") {
                    None => None,
                    Some(d) => Some(direction(d.as_str()?)?),
                };
                Some(StateProvider::Rotated(
                    Box::new(StateProvider::parse(state)),
                    direction,
                ))
            }),
            "copy_properties" => o
                .get("source")
                .map(|src| StateProvider::CopyProperties(Box::new(StateProvider::parse(src)))),
            _ => None,
        };
        parsed.unwrap_or(StateProvider::Unsupported)
    }

    /// Whether the provider and the predicates of its rules are understood.
    fn supported(&self) -> bool {
        match self {
            StateProvider::Unsupported => false,
            StateProvider::RuleBased(fallback, rules) => {
                fallback.as_ref().is_none_or(|f| f.supported())
                    && rules
                        .iter()
                        .all(|(test, then)| *test != BlockTest::Unsupported && then.supported())
            }
            StateProvider::RandomizedInt(source, ..)
            | StateProvider::Rotated(source, _)
            | StateProvider::CopyProperties(source) => source.supported(),
            _ => true,
        }
    }
}

/// `replace_block`, and the block part of `replace_disk`.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockChange {
    pub offset: [i32; 3],
    pub predicate: Option<BlockTest>,
    pub state: StateProvider,
    /// `trigger_game_event`.
    pub game_event: Option<String>,
}

impl BlockChange {
    fn parse(o: &serde_json::Map<String, Value>) -> Option<BlockChange> {
        let state = StateProvider::parse(o.get("block_state")?);
        state.supported().then(|| BlockChange {
            offset: vec3i(o.get("offset")).unwrap_or([0; 3]),
            predicate: o.get("predicate").map(BlockTest::parse),
            state,
            game_event: o
                .get("trigger_game_event")
                .and_then(Value::as_str)
                .map(|s| qualify(s).into_owned()),
        })
    }
}

/// `replace_disk`.
#[derive(Clone, Debug, PartialEq)]
pub struct DiskChange {
    pub radius: LevelBased,
    pub height: LevelBased,
    pub change: BlockChange,
}

/// `set_block_properties`.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyChange {
    pub properties: Vec<(String, String)>,
    pub offset: [i32; 3],
    pub game_event: Option<String>,
}

/// `summon_entity`.
#[derive(Clone, Debug, PartialEq)]
pub struct Summon {
    /// `entity`: the entity type entries (`"ns:id"` or `"#tag"`).
    pub entities: Vec<String>,
    /// `join_team`.
    pub join_team: bool,
}

/// `Level.ExplosionInteraction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interaction {
    None,
    Block,
    Mob,
    Tnt,
    Trigger,
}

/// `explode`.
#[derive(Clone, Debug, PartialEq)]
pub struct Explode {
    pub attribute_to_user: bool,
    pub damage_type: Option<String>,
    pub knockback: Option<LevelBased>,
    /// `immune_blocks` entries.
    pub immune: Option<Vec<String>>,
    pub offset: Vec3,
    pub radius: LevelBased,
    pub create_fire: bool,
    pub interaction: Interaction,
    pub look: Arc<ExplosionLook>,
}

/// A particle of the data packs (`ParticleTypes.CODEC`): its type and options.
fn particle(v: &Value) -> Option<Particle> {
    let o = v.as_object()?;
    let id = qualify(o.get("type")?.as_str()?);
    let mut options = hybrid_nbt::Compound::new();
    for (k, v) in o {
        if k != "type" {
            options.insert(k.as_str(), hybrid_nbt::json::to_nbt(v));
        }
    }
    crate::particle_options::from_options(&id, Some(&options)).ok()
}

impl Explode {
    fn parse(o: &serde_json::Map<String, Value>) -> Option<Explode> {
        let interaction = match o.get("block_interaction")?.as_str()? {
            "none" => Interaction::None,
            "block" => Interaction::Block,
            "mob" => Interaction::Mob,
            "tnt" => Interaction::Tnt,
            "trigger" => Interaction::Trigger,
            _ => return None,
        };
        let offset = match o.get("offset") {
            None => Vec3::ZERO,
            Some(v) => match v.as_array()?.as_slice() {
                [x, y, z] => Vec3::new(x.as_f64()?, y.as_f64()?, z.as_f64()?),
                _ => return None,
            },
        };
        let block_particles = match o.get("block_particles") {
            None => Vec::new(),
            Some(v) => v
                .as_array()?
                .iter()
                .map(|e| {
                    // `WeightedList` of a map codec: the entry fields next to `weight`.
                    let data = e.get("data").unwrap_or(e);
                    Some((
                        particle(data.get("particle")?)?,
                        data.get("scaling").map_or(Some(1.0), f32_of)?,
                        data.get("speed").map_or(Some(1.0), f32_of)?,
                        int_of(e.get("weight")?)?,
                    ))
                })
                .collect::<Option<Vec<_>>>()?,
        };
        let sound = match o.get("sound")? {
            Value::String(s) => qualify(s).into_owned(),
            Value::Object(s) => qualify(s.get("sound_id")?.as_str()?).into_owned(),
            _ => return None,
        };
        Some(Explode {
            attribute_to_user: o
                .get("attribute_to_user")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            damage_type: o
                .get("damage_type")
                .and_then(Value::as_str)
                .map(|s| qualify(s).into_owned()),
            knockback: match o.get("knockback_multiplier") {
                None => None,
                Some(v) => Some(LevelBased::parse(v)?),
            },
            immune: match o.get("immune_blocks") {
                None => None,
                Some(v) => Some(holder_entries(v)?),
            },
            offset,
            radius: LevelBased::parse(o.get("radius")?)?,
            create_fire: o
                .get("create_fire")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            interaction,
            look: Arc::new(ExplosionLook {
                small: particle(o.get("small_particle")?)?,
                large: particle(o.get("large_particle")?)?,
                block_particles,
                sound,
            }),
        })
    }
}

/// `SpawnParticlesEffect.PositionSource`: `entity_position` (`false`) or `in_bounding_box`,
/// with its offset and scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionSource {
    pub in_box: bool,
    pub offset: f32,
    pub scale: f32,
}

impl PositionSource {
    fn parse(v: &Value) -> Option<PositionSource> {
        let in_box = match v.get("type")?.as_str()? {
            "entity_position" => false,
            "in_bounding_box" => true,
            _ => return None,
        };
        let scale = v.get("scale").map_or(Some(1.0), f32_of)?;
        // `Cannot scale an entity position coordinate source`.
        if !in_box && scale.to_bits() != 1.0_f32.to_bits() {
            return None;
        }
        Some(PositionSource {
            in_box,
            offset: v.get("offset").map_or(Some(0.0), f32_of)?,
            scale,
        })
    }

    /// `getCoordinate(position, center, boundingBoxSpan, random)`.
    fn coordinate(&self, position: f64, center: f64, span: f32, random: &mut LegacyRandom) -> f64 {
        let base = if self.in_box {
            center + (random.next_double() - 0.5) * f64::from(span * self.scale)
        } else {
            position
        };
        base + f64::from(self.offset)
    }
}

/// `SpawnParticlesEffect.VelocitySource`.
#[derive(Clone, Debug, PartialEq)]
pub struct VelocitySource {
    pub movement_scale: f32,
    pub base: FloatProvider,
}

impl VelocitySource {
    fn parse(v: &Value) -> Option<VelocitySource> {
        Some(VelocitySource {
            movement_scale: v.get("movement_scale").map_or(Some(0.0), f32_of)?,
            base: v
                .get("base")
                .map_or(Some(FloatProvider::Constant(0.0)), FloatProvider::parse)?,
        })
    }

    fn velocity(&self, movement: f64, random: &mut LegacyRandom) -> f64 {
        movement * f64::from(self.movement_scale) + f64::from(self.base.sample(random))
    }
}

/// `spawn_particles`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParticleSpawn {
    pub particle: Particle,
    pub horizontal_position: PositionSource,
    pub vertical_position: PositionSource,
    pub horizontal_velocity: VelocitySource,
    pub vertical_velocity: VelocitySource,
    pub speed: FloatProvider,
}

impl ParticleSpawn {
    pub fn parse(o: &serde_json::Map<String, Value>) -> Option<ParticleSpawn> {
        Some(ParticleSpawn {
            particle: particle(o.get("particle")?)?,
            horizontal_position: PositionSource::parse(o.get("horizontal_position")?)?,
            vertical_position: PositionSource::parse(o.get("vertical_position")?)?,
            horizontal_velocity: VelocitySource::parse(o.get("horizontal_velocity")?)?,
            vertical_velocity: VelocitySource::parse(o.get("vertical_velocity")?)?,
            speed: o
                .get("speed")
                .map_or(Some(FloatProvider::Constant(0.0)), FloatProvider::parse)?,
        })
    }

    /// `SpawnParticlesEffect.apply`: the particle packet at `position` of an entity with
    /// the known movement and box size, its coordinates drawn from the entity's random.
    pub fn packet(
        &self,
        position: Vec3,
        movement: Vec3,
        (width, height): (f32, f32),
        random: &mut LegacyRandom,
    ) -> hybrid_protocol::packets::play::clientbound::LevelParticles {
        let h = &self.horizontal_position;
        let x = h.coordinate(position.x, position.x, width, random);
        let y = self.vertical_position.coordinate(
            position.y,
            position.y + f64::from(height / 2.0),
            height,
            random,
        );
        let z = h.coordinate(position.z, position.z, width, random);
        let vx = self.horizontal_velocity.velocity(movement.x, random);
        let vy = self.vertical_velocity.velocity(movement.y, random);
        let vz = self.horizontal_velocity.velocity(movement.z, random);
        let speed = self.speed.sample(random);
        crate::particle_options::packet(
            self.particle.clone(),
            Vec3::new(x, y, z),
            0,
            Vec3::new(vx, vy, vz),
            f64::from(speed),
        )
    }
}

/// The world effects of [`super::EntityEffect`].
#[derive(Clone, Debug, PartialEq)]
pub enum WorldEffect {
    ReplaceBlock(BlockChange),
    ReplaceDisk(DiskChange),
    SetBlockProperties(PropertyChange),
    RunFunction(String),
    Summon(Summon),
    Explode(Explode),
}

impl WorldEffect {
    /// Parses the world effect types; `None` for other types or definitions that are not
    /// understood.
    pub fn parse(kind: &str, o: &serde_json::Map<String, Value>) -> Option<WorldEffect> {
        Some(match kind {
            "replace_block" => WorldEffect::ReplaceBlock(BlockChange::parse(o)?),
            "replace_disk" => WorldEffect::ReplaceDisk(DiskChange {
                radius: LevelBased::parse(o.get("radius")?)?,
                height: LevelBased::parse(o.get("height")?)?,
                change: BlockChange::parse(o)?,
            }),
            "set_block_properties" => WorldEffect::SetBlockProperties(PropertyChange {
                properties: o
                    .get("properties")?
                    .as_object()?
                    .iter()
                    .map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                    .collect::<Option<Vec<_>>>()?,
                offset: vec3i(o.get("offset"))?,
                // The codec's default is no event; the Java constructor's is `block_change`.
                game_event: o
                    .get("trigger_game_event")
                    .and_then(Value::as_str)
                    .map(|s| qualify(s).into_owned()),
            }),
            "run_function" => {
                WorldEffect::RunFunction(qualify(o.get("function")?.as_str()?).into_owned())
            }
            "summon_entity" => WorldEffect::Summon(Summon {
                entities: holder_entries(o.get("entity")?)?,
                join_team: o.get("join_team").and_then(Value::as_bool).unwrap_or(false),
            }),
            "explode" => WorldEffect::Explode(Explode::parse(o)?),
            _ => return None,
        })
    }
}

/// A world effect of an enchantment waiting for the level.
#[derive(Clone, Debug, PartialEq)]
pub struct EnchantAction {
    pub effect: WorldEffect,
    /// The enchantment level.
    pub level: i32,
    /// The affected entity.
    pub entity: EntityId,
    /// The effect's position (the entity's, or where a projectile hit).
    pub pos: Vec3,
    /// The owner of the enchanted item (`EnchantedItemInUse.owner`).
    pub owner: Option<EntityId>,
    /// The damage type of an `explode` effect, resolved where the damage types are known.
    pub damage: Option<hybrid_item::damage::DamageKind>,
}
