//! Parts of the scenario parser: world options and the larger op kinds.

use std::collections::BTreeMap;

use hybrid_base::ChunkPos;
use serde_json::Value;

use super::{
    Op, OpKind, PacketOp, PlayerUse, SlotStack, UseItemOp, UseMode, View, forced_around, from_hex,
    pos,
};

/// `world.layers`: `[block, height]` pairs from the bottom (default: bedrock, dirt, grass).
pub(super) fn layers(world: Option<&Value>) -> Result<Vec<(String, u32)>, String> {
    Ok(match world.and_then(|w| w.get("layers")) {
        Some(l) => l
            .as_array()
            .ok_or("world.layers must be an array")?
            .iter()
            .map(|l| {
                let block = l.get(0).and_then(Value::as_str);
                let height = l.get(1).and_then(Value::as_u64);
                match (block, height) {
                    (Some(b), Some(h)) => Ok((b.to_owned(), u32::try_from(h).unwrap_or(0))),
                    _ => Err("a layer is [block, height]".to_owned()),
                }
            })
            .collect::<Result<_, _>>()?,
        None => vec![
            ("minecraft:bedrock".to_owned(), 1),
            ("minecraft:dirt".to_owned(), 2),
            ("minecraft:grass_block".to_owned(), 1),
        ],
    })
}

/// The game rules (values as text).
pub(super) fn rules(v: &Value) -> BTreeMap<String, String> {
    v.get("rules")
        .and_then(Value::as_object)
        .map(|r| {
            r.iter()
                .map(|(k, v)| {
                    let v = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
                    (k.clone(), v)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `view_distance` (2 to 32, default 2).
pub(super) fn view_distance(v: &Value) -> Result<u32, String> {
    v.get("view_distance")
        .and_then(Value::as_u64)
        .map_or(Ok(2), |d| {
            u32::try_from(d)
                .ok()
                .filter(|d| (2..=32).contains(d))
                .ok_or("view_distance must be 2 to 32")
        })
        .map_err(str::to_owned)
}

/// The views: further regions in other dimensions.
pub(super) fn views(v: &Value) -> Result<Vec<View>, String> {
    Ok(v.get("views")
        .and_then(Value::as_array)
        .map(|views| {
            views
                .iter()
                .map(|view| {
                    let region = view.get("region").ok_or("a view needs a region")?;
                    let (min, max) = (pos(region.get(0))?, pos(region.get(1))?);
                    Ok(View {
                        dimension: view
                            .get("dimension")
                            .and_then(Value::as_str)
                            .ok_or("a view needs a dimension")?
                            .to_owned(),
                        min,
                        max,
                        forced: forced_around(min, max),
                    })
                })
                .collect::<Result<Vec<_>, String>>()
        })
        .transpose()?
        .unwrap_or_default())
}

/// The enabled experimental features.
pub(super) fn features(v: &Value) -> Vec<String> {
    v.get("features")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The boolean `key` of `v` (`default` when missing).
pub(super) fn flag(v: &Value, key: &str, default: bool) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(default)
}

/// The text `key` of `v` (`default` when missing).
pub(super) fn text_or(v: &Value, key: &str, default: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or(default)
        .to_owned()
}

/// The boolean `key` of `world` (false when missing).
pub(super) fn world_flag(world: Option<&Value>, key: &str) -> bool {
    world
        .and_then(|w| w.get(key))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// `world.snapshot`: the world snapshot to start from.
pub(super) fn snapshot(world: Option<&Value>) -> Option<std::path::PathBuf> {
    world
        .and_then(|w| w.get("snapshot"))
        .and_then(Value::as_str)
        .map(|path| {
            // A relative path is in this crate's `scenarios/` (repository scenarios).
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("scenarios")
                .join(path)
        })
}

/// Dimension keys with their snapshot folders (`world.dimensions`).
type DimensionSnapshots = Vec<(String, std::path::PathBuf)>;

/// The scenario's `entities` and `world.dimensions`, which both need `dimensions` when they
/// leave the overworld.
pub(super) fn entities(
    v: &Value,
    dimensions: bool,
) -> Result<(Vec<super::EntitySpec>, DimensionSnapshots), String> {
    let world = v.get("world");
    let snapshot_dimensions = snapshot_dimensions(world)?;
    let entities: Vec<super::EntitySpec> = v
        .get("entities")
        .and_then(Value::as_array)
        .map_or(Ok(Vec::new()), |a| a.iter().map(super::entity).collect())?;
    if !dimensions && entities.iter().any(|e| e.dimension.is_some()) {
        return Err("a player in another dimension needs \"dimensions\"".to_owned());
    }
    if !snapshot_dimensions.is_empty() && (!dimensions || snapshot(world).is_none()) {
        return Err("world.dimensions needs \"dimensions\" and world.snapshot".to_owned());
    }
    Ok((entities, snapshot_dimensions))
}

/// `world.dimensions`: the snapshot folders of other dimensions by dimension key (a relative
/// path like `world.snapshot`'s).
fn snapshot_dimensions(world: Option<&Value>) -> Result<Vec<(String, std::path::PathBuf)>, String> {
    let Some(map) = world.and_then(|w| w.get("dimensions")) else {
        return Ok(Vec::new());
    };
    let map = map
        .as_object()
        .ok_or("world.dimensions maps dimension keys to folders")?;
    map.iter()
        .map(|(dimension, path)| {
            let path = path
                .as_str()
                .ok_or_else(|| format!("world.dimensions.{dimension} is no folder"))?;
            if dimension == super::OVERWORLD {
                return Err("world.dimensions: the overworld is world.snapshot".to_owned());
            }
            Ok((
                dimension.clone(),
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("scenarios")
                    .join(path),
            ))
        })
        .collect()
}

/// A `packet` action.
pub(super) fn packet_op(v: &Value, kind: OpKind) -> Result<Op, String> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    let tick = v
        .get("tick")
        .and_then(Value::as_u64)
        .and_then(|t| u32::try_from(t).ok())
        .filter(|&t| t >= 1)
        .ok_or("an action needs a tick >= 1")?;
    Ok(Op {
        tick,
        kind,
        packet: Some(PacketOp {
            entity: s("entity").ok_or("packet needs an entity")?,
            packet: s("packet").ok_or("packet needs a packet name")?,
            data: from_hex(&s("data").unwrap_or_default())?,
            target: s("target"),
        }),
        ..Op::default()
    })
}

/// A `use` or `attack` action (a player click on a block).
pub(super) fn use_op(v: &Value, kind: OpKind) -> Result<Op, String> {
    let tick = v
        .get("tick")
        .and_then(Value::as_u64)
        .and_then(|t| u32::try_from(t).ok())
        .filter(|&t| t >= 1)
        .ok_or("an action needs a tick >= 1")?;
    let p = pos(v.get("pos"))?;
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    let hit = match v.get("hit").and_then(Value::as_array) {
        Some(a) if a.len() == 3 => Some([
            a[0].as_f64().ok_or("bad hit")?,
            a[1].as_f64().ok_or("bad hit")?,
            a[2].as_f64().ok_or("bad hit")?,
        ]),
        Some(_) => return Err("hit needs three numbers".to_owned()),
        None => None,
    };
    Ok(Op {
        tick,
        kind,
        from: p,
        to: p,
        player_use: Some(PlayerUse {
            entity: s("entity").ok_or("use needs an entity")?,
            attack: kind == OpKind::Attack,
            air: false,
            pos: p,
            face: s("face").unwrap_or_else(|| "up".to_owned()),
            hit,
            item: s("item"),
            count: v
                .get("count")
                .and_then(Value::as_i64)
                .and_then(|c| i32::try_from(c).ok())
                .unwrap_or(1),
            components: s("components"),
            offhand: v.get("hand").and_then(Value::as_str) == Some("off"),
            sneak: v.get("sneak").and_then(Value::as_bool).unwrap_or(false),
            food: v
                .get("food")
                .and_then(Value::as_i64)
                .and_then(|f| i32::try_from(f).ok()),
        }),
        ..Op::default()
    })
}

/// A `force`, `unforce` or `restart` action.
pub(super) fn chunk_op(v: &Value, kind: OpKind) -> Result<Op, String> {
    let chunks = match v.get("chunks").and_then(Value::as_array) {
        Some(_) if kind == OpKind::Restart => return Err("restart takes no chunks".to_owned()),
        Some(list) => list
            .iter()
            .map(|c| {
                let c = |i: usize| {
                    c.get(i)
                        .and_then(Value::as_i64)
                        .and_then(|v| i32::try_from(v).ok())
                        .ok_or_else(|| format!("bad chunk {c:?}"))
                };
                Ok(ChunkPos::new(c(0)?, c(1)?))
            })
            .collect::<Result<_, String>>()?,
        None if kind == OpKind::Restart => Vec::new(),
        None => return Err("a chunk op needs chunks".to_owned()),
    };
    let tick = v
        .get("tick")
        .and_then(Value::as_u64)
        .and_then(|t| u32::try_from(t).ok())
        .filter(|&t| t >= 1)
        .ok_or("an action needs a tick >= 1")?;
    Ok(Op {
        tick,
        kind,
        chunks,
        ..Op::default()
    })
}

/// A `use_item`, `release_item`, `attack_entity`, `stab` or `interact` action.
pub(super) fn use_item_op(v: &Value, kind: OpKind, tick: u32) -> Result<Op, String> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    Ok(Op {
        tick,
        kind,
        use_item: Some(UseItemOp {
            entity: s("entity").ok_or("use_item needs an entity")?,
            item: s("item"),
            count: v
                .get("count")
                .and_then(Value::as_i64)
                .and_then(|n| i32::try_from(n).ok())
                .unwrap_or(1),
            components: s("components"),
            mode: match v.get("op").and_then(Value::as_str) {
                Some("release_item") => UseMode::Release,
                Some("stab") => UseMode::Stab,
                Some("attack_entity") => {
                    UseMode::Attack(s("target").ok_or("attack_entity needs a target")?)
                }
                _ => UseMode::Use,
            },
            fall_distance: v.get("fall_distance").and_then(Value::as_f64),
            food: v
                .get("food")
                .and_then(Value::as_i64)
                .and_then(|f| i32::try_from(f).ok()),
            inventory: v
                .get("inventory")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|e| {
                    Ok(SlotStack {
                        slot: e
                            .get("slot")
                            .and_then(Value::as_u64)
                            .and_then(|s| usize::try_from(s).ok())
                            .ok_or("an inventory entry needs a slot")?,
                        item: e
                            .get("item")
                            .and_then(Value::as_str)
                            .ok_or("an inventory entry needs an item")?
                            .to_owned(),
                        count: e
                            .get("count")
                            .and_then(Value::as_i64)
                            .and_then(|n| i32::try_from(n).ok())
                            .unwrap_or(1),
                        components: e
                            .get("components")
                            .and_then(Value::as_str)
                            .map(str::to_owned),
                    })
                })
                .collect::<Result<_, String>>()?,
            target: if kind == OpKind::Interact {
                Some(s("target").ok_or("interact needs a target")?)
            } else {
                None
            },
        }),
        ..Op::default()
    })
}
