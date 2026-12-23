//! Block state, block, fluid, location and distance predicates.

use super::{Bounds, IdSet, ItemPredicate, Res, World, object, string};
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_data::registry::{self, qualify};
use hybrid_data::{names, tags};
use hybrid_item::item::ItemStack;
use serde_json::{Map, Value};

/// A property value matcher of `StatePropertiesPredicate`.
#[derive(Clone, Debug, PartialEq)]
enum ValueMatcher {
    Exact(String),
    Range(Option<String>, Option<String>),
}

/// `StatePropertiesPredicate`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StateMatcher(Vec<(String, ValueMatcher)>);

/// The type of a fluid state property (`BooleanProperty`, `IntegerProperty`).
#[derive(Clone, Copy, Debug)]
enum PropertyKind {
    Bool,
    Int,
}

impl StateMatcher {
    /// Parses `{"name": "value" | {"min": .., "max": ..}}`.
    pub fn parse(v: &Value) -> Res<StateMatcher> {
        let text = |v: &Value| -> Res<String> {
            Ok(match v {
                Value::String(s) => s.clone(),
                Value::Bool(b) => b.to_string(),
                Value::Number(n) => n.to_string(),
                other => return Err(format!("bad state value {other}")),
            })
        };
        let mut out = Vec::new();
        for (name, value) in object(v)? {
            let matcher = match value {
                Value::Object(range) => ValueMatcher::Range(
                    range.get("min").map(text).transpose()?,
                    range.get("max").map(text).transpose()?,
                ),
                other => ValueMatcher::Exact(text(other)?),
            };
            out.push((name.clone(), matcher));
        }
        Ok(StateMatcher(out))
    }

    /// `matches(FluidState)`: `value` gives the value of a property of the state and its type
    /// (`None`: the state has no such property).
    fn matches_values(&self, value: impl Fn(&str) -> Option<(String, PropertyKind)>) -> bool {
        self.0.iter().all(|(name, matcher)| {
            let Some((actual, kind)) = value(name) else {
                return false;
            };
            // `Property.getValue(string)` and the values' order.
            let typed = |v: &str| -> Option<i64> {
                match kind {
                    PropertyKind::Bool => match v {
                        "false" => Some(0),
                        "true" => Some(1),
                        _ => None,
                    },
                    PropertyKind::Int => v.parse().ok(),
                }
            };
            let Some(actual) = typed(&actual) else {
                return false;
            };
            match matcher {
                ValueMatcher::Exact(expected) => typed(expected) == Some(actual),
                ValueMatcher::Range(min, max) => {
                    min.as_ref()
                        .is_none_or(|m| typed(m).is_some_and(|m| actual >= m))
                        && max
                            .as_ref()
                            .is_none_or(|m| typed(m).is_some_and(|m| actual <= m))
                }
            }
        })
    }

    /// `matches(BlockState)`.
    pub fn matches(&self, state: BlockState) -> bool {
        use crate::loot::{property_key, property_values};
        let block = state.block();
        self.0.iter().all(|(name, matcher)| {
            let (Some(values), Some(actual)) =
                (property_values(block, name), state.value_by_name(name))
            else {
                return false;
            };
            let Some(actual) = property_key(values, actual) else {
                return false;
            };
            match matcher {
                ValueMatcher::Exact(expected) => property_key(values, expected) == Some(actual),
                ValueMatcher::Range(min, max) => {
                    min.as_ref()
                        .is_none_or(|m| property_key(values, m).is_some_and(|m| actual >= m))
                        && max
                            .as_ref()
                            .is_none_or(|m| property_key(values, m).is_some_and(|m| actual <= m))
                }
            }
        })
    }
}

/// `BlockPredicate`.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockPredicate {
    blocks: Option<IdSet>,
    state: Option<StateMatcher>,
    /// `nbt`: compared with the block entity's full data (`NbtPredicate.matches`).
    nbt: Option<hybrid_nbt::Compound>,
    /// `components` and `predicates` (`DataComponentMatchers`) against the block entity's
    /// collected components, as an item predicate over them; `None` when both are empty.
    components: Option<ItemPredicate>,
    /// Every part is evaluated.
    pub(super) supported: bool,
}

impl BlockPredicate {
    /// Parses the fields of a block predicate.
    pub fn parse(o: &Map<String, Value>) -> Res<BlockPredicate> {
        let non_empty = |k: &str| {
            o.get(k)
                .and_then(Value::as_object)
                .is_some_and(|m| !m.is_empty())
        };
        let nbt = match o.get("nbt") {
            None => None,
            Some(Value::String(s)) => Some(
                hybrid_nbt::snbt::parse_compound(s).map_err(|e| format!("bad nbt {s}: {e:?}"))?,
            ),
            Some(other) => return Err(format!("bad nbt {other}")),
        };
        let components = (non_empty("components") || non_empty("predicates"))
            .then(|| {
                let mut m = Map::new();
                for k in ["components", "predicates"] {
                    if let Some(v) = o.get(k) {
                        m.insert(k.to_owned(), v.clone());
                    }
                }
                ItemPredicate::parse(&Value::Object(m))
            })
            .transpose()?;
        Ok(BlockPredicate {
            blocks: o.get("blocks").map(IdSet::parse).transpose()?,
            state: o.get("state").map(StateMatcher::parse).transpose()?,
            nbt,
            supported: components.as_ref().is_none_or(ItemPredicate::is_supported),
            components,
        })
    }

    /// `matchesState` (a predicate with `nbt` or components needs the block entity:
    /// [`Self::matches`]).
    #[inline]
    pub fn matches_state(&self, state: BlockState, world: &dyn World) -> bool {
        self.supported
            && self.nbt.is_none()
            && self.components.is_none()
            && self.matches_state_only(state, world)
    }

    fn matches_state_only(&self, state: BlockState, world: &dyn World) -> bool {
        self.supported
            && self
                .blocks
                .as_ref()
                .is_none_or(|b| b.contains(names::registry::BLOCK, state.block().name(), world))
            && self.state.as_ref().is_none_or(|s| s.matches(state))
    }

    /// `matchesState` and `matchesBlockEntity` of a state with its block entity's full data
    /// and collected components (`MatchBlock`; `None`: no block entity).
    pub fn matches_block(
        &self,
        game_data: Option<&crate::GameData>,
        state: BlockState,
        nbt: Option<&hybrid_nbt::Compound>,
        components: Option<&crate::loot::ComponentList>,
        world: &dyn World,
    ) -> bool {
        self.matches_state_only(state, world)
            && self.nbt.as_ref().is_none_or(|expected| {
                nbt.is_some_and(|actual| hybrid_item::item_nbt::compare_compounds(expected, actual))
            })
            && self.components.as_ref().is_none_or(|p| {
                components.is_some_and(|c| p.test(game_data, &component_carrier(c), world))
            })
    }

    /// `matches(level, pos)`: the block must be loaded.
    pub fn matches(
        &self,
        data: Option<&crate::GameData>,
        world: &dyn World,
        pos: BlockPos,
    ) -> bool {
        world.block(pos).is_some_and(|state| {
            self.matches_state_only(state, world)
                && self.nbt.as_ref().is_none_or(|nbt| {
                    world.block_entity_nbt(pos).is_some_and(|actual| {
                        hybrid_item::item_nbt::compare_compounds(nbt, &actual)
                    })
                })
                && self.components.as_ref().is_none_or(|p| {
                    world
                        .block_components(pos)
                        .is_some_and(|c| p.test(data, &component_carrier(&c), world))
                })
        })
    }
}

/// A stack whose effective components are exactly `components` (every default of the
/// carrier item removed), so item predicates test a block entity's `collectComponents`.
fn component_carrier(components: &[(u16, Box<[u8]>)]) -> ItemStack {
    let item = registry::ITEM.id(names::item::STONE).unwrap_or(1);
    let mut stack = ItemStack::new(item, 1);
    let types = u16::try_from(registry::DATA_COMPONENT_TYPE.len()).unwrap_or(u16::MAX);
    for t in 0..types {
        stack.remove_component(t);
    }
    for (t, v) in components {
        stack.patch_mut().set(*t, v.clone());
    }
    stack
}

/// `FluidPredicate`: the fluids and the state properties of the fluid state.
#[derive(Clone, Debug, PartialEq)]
pub struct FluidPredicate {
    fluids: Option<IdSet>,
    state: Option<StateMatcher>,
}

impl FluidPredicate {
    fn parse(v: &Value) -> Res<FluidPredicate> {
        let o = object(v)?;
        Ok(FluidPredicate {
            fluids: o.get("fluids").map(IdSet::parse).transpose()?,
            state: o.get("state").map(StateMatcher::parse).transpose()?,
        })
    }

    /// `matches(level, pos)` of a loaded position.
    fn matches(&self, world: &dyn World, pos: BlockPos) -> bool {
        let Some(state) = world.block(pos) else {
            return false;
        };
        let fluid = state.fluid_state();
        let info = fluid.info();
        let name = registry::FLUID
            .name(info.fluid)
            .unwrap_or(names::fluid::EMPTY);
        self.fluids
            .as_ref()
            .is_none_or(|f| f.contains(names::registry::FLUID, name, world))
            && self.state.as_ref().is_none_or(|s| {
                // 26.4 `FlowingFluid.SOURCE` and `LEVEL` (8 for sources) of every fluid but
                // the empty one.
                s.matches_values(|property| match property {
                    "source" if !fluid.is_empty() => {
                        Some((info.source.to_string(), PropertyKind::Bool))
                    }
                    "level" if !fluid.is_empty() => {
                        Some((info.amount.to_string(), PropertyKind::Int))
                    }
                    _ => None,
                })
            })
    }
}

/// `Entity.getOnPos(offset)` of an entity at `pos`: with a supporting block its column at
/// `offset` below the feet (the supporting block itself under fences, walls and fence gates),
/// else the block at `offset` below the position.
pub fn on_pos(world: &dyn World, pos: Vec3, supporting: Option<BlockPos>, offset: f32) -> BlockPos {
    let below = hybrid_base::block_pos_of(Vec3::new(pos.x, pos.y - f64::from(offset), pos.z));
    let Some(s) = supporting else {
        return below;
    };
    let keeps = || {
        world.block(s).is_some_and(|state| {
            let name = state.block().name();
            let is = |tag: &str| world.in_tag(names::registry::BLOCK, tag, name);
            (offset <= 0.5 && is(tags::block::FENCES.name()))
                || is(tags::block::WALLS.name())
                || is(tags::block::FENCE_GATES.name())
        })
    };
    if offset <= 1.0e-5 || keeps() {
        s
    } else {
        BlockPos::new(s.x, below.y, s.z)
    }
}

/// `LocationPredicate`.
#[derive(Clone, Debug, PartialEq)]
pub struct LocationPredicate {
    position: [Bounds; 3],
    biomes: Option<IdSet>,
    structures: Option<Box<IdSet>>,
    dimension: Option<String>,
    smokey: Option<bool>,
    /// `LightPredicate`: the `light` bounds.
    light: Option<Bounds>,
    block: Option<Box<BlockPredicate>>,
    fluid: Option<Box<FluidPredicate>>,
    can_see_sky: Option<bool>,
}

impl LocationPredicate {
    /// Parses a location predicate.
    pub fn parse(v: &Value) -> Res<LocationPredicate> {
        let o = object(v)?;
        let position = match o.get("position") {
            Some(p) => {
                let p = object(p)?;
                [
                    Bounds::field(p, "x")?,
                    Bounds::field(p, "y")?,
                    Bounds::field(p, "z")?,
                ]
            }
            None => [Bounds::default(); 3],
        };
        let flag = |k: &str| {
            o.get(k)
                .map(|v| v.as_bool().ok_or_else(|| format!("{k} is not a boolean")))
                .transpose()
        };
        Ok(LocationPredicate {
            position,
            biomes: o.get("biomes").map(IdSet::parse).transpose()?,
            structures: o
                .get("structures")
                .map(IdSet::parse)
                .transpose()?
                .map(Box::new),
            dimension: o
                .get("dimension")
                .map(string)
                .transpose()?
                .map(|s| qualify(s).into_owned()),
            smokey: flag("smokey")?,
            light: o
                .get("light")
                .map(|l| object(l).and_then(|l| Bounds::field(l, "light")))
                .transpose()?,
            block: o
                .get("block")
                .map(|b| object(b).and_then(BlockPredicate::parse))
                .transpose()?
                .map(Box::new),
            fluid: o
                .get("fluid")
                .map(FluidPredicate::parse)
                .transpose()?
                .map(Box::new),
            can_see_sky: flag("can_see_sky")?,
        })
    }

    /// Whether every part is evaluated.
    pub(crate) fn is_supported(&self) -> bool {
        self.block.as_ref().is_none_or(|b| b.supported)
    }

    /// The fields of the predicate `v` that are not valid or not evaluated, by name; empty when
    /// it is no object.
    pub(crate) fn unsupported_fields(v: &Value) -> Vec<String> {
        v.as_object()
            .into_iter()
            .flatten()
            .filter(|(k, v)| {
                let field = std::iter::once(((*k).clone(), (*v).clone())).collect();
                !LocationPredicate::parse(&Value::Object(field)).is_ok_and(|p| p.is_supported())
            })
            .map(|(k, v)| format!("`{k}` ({v})"))
            .collect()
    }

    /// `matches(level, x, y, z)`.
    pub fn matches(&self, data: Option<&crate::GameData>, world: &dyn World, at: Vec3) -> bool {
        if !(self.position[0].matches(at.x)
            && self.position[1].matches(at.y)
            && self.position[2].matches(at.z))
        {
            return false;
        }
        if self
            .dimension
            .as_ref()
            .is_some_and(|d| d != world.dimension())
        {
            return false;
        }
        let pos = hybrid_base::block_pos_of(at);
        let loaded = world.block(pos).is_some();
        if let Some(biomes) = &self.biomes {
            let inside = loaded
                && world
                    .biome(pos)
                    .is_some_and(|b| biomes.contains(names::registry::WORLDGEN_BIOME, &b, world));
            if !inside {
                return false;
            }
        }
        if self
            .structures
            .as_ref()
            .is_some_and(|s| !(loaded && world.structure_at(pos, s)))
        {
            return false;
        }
        if self
            .smokey
            .is_some_and(|s| !(loaded && s == world.smokey(pos)))
        {
            return false;
        }
        // `LightPredicate.matches`: loaded, with the light in the bounds.
        if self
            .light
            .is_some_and(|l| !(loaded && l.matches(f64::from(world.light(pos)))))
        {
            return false;
        }
        if self
            .block
            .as_ref()
            .is_some_and(|b| !b.matches(data, world, pos))
        {
            return false;
        }
        if self.fluid.as_ref().is_some_and(|f| !f.matches(world, pos)) {
            return false;
        }
        self.can_see_sky.is_none_or(|s| s == world.can_see_sky(pos))
    }
}

/// `DistancePredicate`.
#[derive(Clone, Debug, PartialEq)]
pub struct DistancePredicate {
    x: Bounds,
    y: Bounds,
    z: Bounds,
    horizontal: Bounds,
    absolute: Bounds,
}

impl DistancePredicate {
    pub fn parse(v: &Value) -> Res<DistancePredicate> {
        let o = object(v)?;
        Ok(DistancePredicate {
            x: Bounds::field(o, "x")?,
            y: Bounds::field(o, "y")?,
            z: Bounds::field(o, "z")?,
            horizontal: Bounds::field(o, "horizontal")?,
            absolute: Bounds::field(o, "absolute")?,
        })
    }

    /// `matches(x0, y0, z0, x1, y1, z1)` with float differences.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::as_conversions,
        reason = "Java's primitive cast"
    )]
    pub fn matches(&self, a: Vec3, b: Vec3) -> bool {
        let (dx, dy, dz) = ((a.x - b.x) as f32, (a.y - b.y) as f32, (a.z - b.z) as f32);
        self.x.matches(f64::from(dx.abs()))
            && self.y.matches(f64::from(dy.abs()))
            && self.z.matches(f64::from(dz.abs()))
            && self.horizontal.matches_sqr(f64::from(dx * dx + dz * dz))
            && self
                .absolute
                .matches_sqr(f64::from(dx * dx + dy * dy + dz * dz))
    }
}
