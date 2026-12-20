//! The `minecraft:context_int_provider` registry: integers that depend on the block they are
//! evaluated at (composter layers, furnace burn times).

use hybrid_data::names;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use hybrid_base::random::RandomSource;
use hybrid_data::block::{BlockId, BlockState};
use serde_json::Value;

/// A `minecraft:context_int_provider` as far as compostables use it.
#[derive(Clone, Debug, PartialEq)]
pub enum IntProvider {
    /// A plain number.
    Constant(i32),
    /// `minecraft:number_dispatcher`: the value of the first case whose condition holds.
    Dispatcher {
        cases: Vec<(BlockCondition, IntProvider)>,
        default: Box<IntProvider>,
    },
    /// `minecraft:weighted_list`: one entry by weight (`WeightedList.getRandomOrThrow`).
    Weighted(Vec<(IntProvider, i32)>),
    /// Any other provider of the packs: evaluated by the full `context_int_provider` engine
    /// of the loot tables (the block state in the context).
    Full(Box<str>),
}

/// A `minecraft:match_block` condition on the block of the loot context.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockCondition {
    /// Matching blocks (`None` = any).
    pub blocks: Option<Vec<BlockId>>,
    /// Required property values.
    pub state: Vec<(String, String)>,
}

impl BlockCondition {
    fn test(&self, state: BlockState) -> bool {
        self.blocks
            .as_ref()
            .is_none_or(|b| b.contains(&state.block()))
            && self
                .state
                .iter()
                .all(|(k, v)| state.value_by_name(k).is_some_and(|x| x == v))
    }

    fn parse(v: &Value) -> Option<BlockCondition> {
        if v["type"].as_str()? != names::loot_condition_type::MATCH_BLOCK {
            return None;
        }
        let blocks = match &v["blocks"] {
            Value::Null => None,
            Value::String(s) => Some(vec![BlockId::by_name(s)?]),
            Value::Array(a) => Some(
                a.iter()
                    .filter_map(|b| b.as_str().and_then(BlockId::by_name))
                    .collect(),
            ),
            _ => return None,
        };
        let state = v["state"]
            .as_object()
            .map(|m| {
                m.iter()
                    .map(|(k, v)| {
                        let v = match v {
                            Value::String(s) => s.clone(),
                            other => other.to_string(),
                        };
                        (k.clone(), v)
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(BlockCondition { blocks, state })
    }
}

/// Loads the `minecraft:context_int_provider` entries (later packs override) of the kinds
/// [`IntProvider`] covers.
pub fn load_providers(roots: &[PathBuf]) -> HashMap<String, IntProvider> {
    let mut files = BTreeMap::new();
    for root in roots {
        let Ok(namespaces) = hybrid_datapack::files::read_dir(&root.join("data")) else {
            continue;
        };
        for ns in namespaces.flatten() {
            let ns_name = ns.file_name().to_string_lossy().into_owned();
            crate::loot::collect_json(
                &ns.path().join("context_int_provider"),
                &format!("{ns_name}:"),
                &mut files,
            );
        }
    }
    // Every entry: patched `compostable` and `brewing_fuel` components may name any of them.
    // The kinds this module covers run here; the others through the loot tables' engine.
    let mut out = HashMap::new();
    for (id, json) in crate::loot::read_files(&files) {
        let p = json
            .ok()
            .and_then(|v| IntProvider::parse(&v))
            .unwrap_or_else(|| IntProvider::Full(id.as_str().into()));
        out.insert(id, p);
    }
    out
}

/// Where a provider of a block is read: the level as loot conditions see it, the block's
/// center and the interacting entity.
#[allow(missing_debug_implementations, reason = "the loot world has no Debug")]
pub struct ProviderSite<'a> {
    pub world: Option<&'a dyn crate::loot::LootWorld>,
    pub origin: hybrid_base::Vec3,
    pub source: Option<hybrid_world::entity::EntityId>,
}

impl IntProvider {
    /// Parses the JSON of a provider (the subset compostables use).
    pub fn parse(v: &Value) -> Option<IntProvider> {
        if let Some(n) = v.as_i64() {
            return Some(IntProvider::Constant(i32::try_from(n).ok()?));
        }
        match v["type"].as_str()? {
            names::context_int_provider_type::CONSTANT => Some(IntProvider::Constant(
                i32::try_from(v["value"].as_i64()?).ok()?,
            )),
            names::context_int_provider_type::NUMBER_DISPATCHER => {
                let cases = v["cases"]
                    .as_array()?
                    .iter()
                    .map(|c| {
                        Some((
                            BlockCondition::parse(&c["condition"])?,
                            IntProvider::parse(&c["value"])?,
                        ))
                    })
                    .collect::<Option<Vec<_>>>()?;
                let default = match v.get("default") {
                    Some(d) => IntProvider::parse(d)?,
                    None => IntProvider::Constant(0),
                };
                Some(IntProvider::Dispatcher {
                    cases,
                    default: Box::new(default),
                })
            }
            names::context_int_provider_type::WEIGHTED_LIST => {
                let entries = v["distribution"]
                    .as_array()?
                    .iter()
                    .map(|e| {
                        Some((
                            IntProvider::parse(&e["data"])?,
                            i32::try_from(e["weight"].as_i64()?).ok()?,
                        ))
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some(IntProvider::Weighted(entries))
            }
            _ => None,
        }
    }

    /// `getInt(context)` with the context's block state and random, at `site` (the origin,
    /// the interacting entity and the level that conditions of the full engine read).
    pub fn get<R: RandomSource>(
        &self,
        game_data: Option<&crate::GameData>,
        site: Option<&ProviderSite<'_>>,
        state: BlockState,
        random: &mut R,
    ) -> i32 {
        match self {
            IntProvider::Constant(n) => *n,
            IntProvider::Full(id) => {
                let Some(data) = game_data else {
                    return 0;
                };
                let ctx = crate::loot::LootContext {
                    block_state: Some(state),
                    origin: site.map(|s| s.origin),
                    interacting_entity: site.and_then(|s| s.source),
                    world: site.and_then(|s| s.world),
                    ..crate::loot::LootContext::empty()
                };
                match data
                    .loot
                    .compute_int(game_data, Some(id), None, &ctx, random)
                {
                    Ok(Ok(n)) => n,
                    _ => 0,
                }
            }
            IntProvider::Dispatcher { cases, default } => cases
                .iter()
                .find(|(c, _)| c.test(state))
                .map_or(default.as_ref(), |(_, v)| v)
                .get(game_data, site, state, random),
            IntProvider::Weighted(entries) => {
                let total: i32 = entries.iter().map(|(_, w)| *w).sum();
                if total <= 0 {
                    return 0;
                }
                let mut selection = random.next_int_bounded(total);
                for (value, weight) in entries {
                    if selection < *weight {
                        return value.get(game_data, site, state, random);
                    }
                    selection -= weight;
                }
                0
            }
        }
    }
}
