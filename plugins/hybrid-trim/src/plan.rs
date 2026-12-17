//! What a scan finds and a trim keeps: the reasons chunks stay, the protected chunks, the
//! plan by region with the fingerprint of each chunk, and a trim's state in its `run.json`.

use std::collections::HashMap;

use hybrid_plugin::abi::trim::trim_keep;

/// Why a chunk is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Keep {
    /// Players spent more time near it than the limit.
    Inhabited,
    /// A block entity players made or used (signs, containers with items, ...).
    BlockEntity,
    /// An entity players made, named, tamed, leashed or left (items, frames, boats, ...).
    Entity,
    /// Near a place of players: a respawn point, last position or death location, a lit
    /// portal, a lodestone.
    Protected,
    /// Near the world spawn.
    Spawn,
    /// A player is near it, or it is loaded.
    Player,
    /// It holds data the server does not know (plugins, mods, a newer version).
    UnknownData,
    /// A record of it could not be read.
    Unreadable,
}

impl Keep {
    /// Every reason, in the order shown.
    pub(crate) const ALL: [Keep; 8] = [
        Keep::Inhabited,
        Keep::BlockEntity,
        Keep::Entity,
        Keep::Protected,
        Keep::Spawn,
        Keep::Player,
        Keep::UnknownData,
        Keep::Unreadable,
    ];

    /// The reason of a `trim_keep` code; `None` for [`trim_keep::NONE`]. An unknown code (a
    /// newer server's reason) keeps the chunk as unknown data.
    pub(crate) fn of_code(code: u32) -> Option<Keep> {
        Some(match code {
            trim_keep::NONE => return None,
            trim_keep::INHABITED => Keep::Inhabited,
            trim_keep::BLOCK_ENTITY => Keep::BlockEntity,
            trim_keep::ENTITY => Keep::Entity,
            trim_keep::PROTECTED => Keep::Protected,
            trim_keep::SPAWN => Keep::Spawn,
            trim_keep::PLAYER => Keep::Player,
            trim_keep::UNREADABLE => Keep::Unreadable,
            _ => Keep::UnknownData,
        })
    }

    /// The key in plans.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Keep::Inhabited => "inhabited",
            Keep::BlockEntity => "block_entity",
            Keep::Entity => "entity",
            Keep::Protected => "protected",
            Keep::Spawn => "spawn",
            Keep::Player => "player",
            Keep::UnknownData => "unknown_data",
            Keep::Unreadable => "unreadable",
        }
    }

    /// What it means, for operators.
    pub(crate) fn text(self) -> &'static str {
        match self {
            Keep::Inhabited => "players spent time there",
            Keep::BlockEntity => "blocks players placed or used (signs, filled containers, ...)",
            Keep::Entity => "entities of players (items, frames, boats, named or tamed mobs, ...)",
            Keep::Protected => "near respawn points, last positions, deaths, portals, lodestones",
            Keep::Spawn => "near the world spawn",
            Keep::Player => "a player is near or the chunk is loaded",
            Keep::UnknownData => "data of plugins or mods",
            Keep::Unreadable => "unreadable records (left alone)",
        }
    }

    fn from_key(key: &str) -> Option<Keep> {
        Keep::ALL.into_iter().find(|k| k.key() == key)
    }
}

/// A chunk position.
pub(crate) type Pos = (i32, i32);

/// The region of a chunk.
pub(crate) fn region_of((x, z): Pos) -> Pos {
    (x >> 5, z >> 5)
}

/// What a trim keeps besides the rules of the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    /// Chunks players spent more ticks near (`InhabitedTime`) are kept.
    pub(crate) max_inhabited_ticks: i64,
    /// Chunks around places of players that stay (Chebyshev radius in chunks).
    pub(crate) protect_radius: i32,
    /// Chunks around the world spawn that stay.
    pub(crate) spawn_radius: i32,
}

/// The chunks that stay whatever they hold, with the reason.
#[derive(Clone, Debug, Default)]
pub(crate) struct Protected {
    chunks: HashMap<Pos, Keep>,
}

impl Protected {
    /// Keeps the square of `radius` chunks around `center`; the first reason stays.
    pub(crate) fn add(&mut self, center: Pos, radius: i32, why: Keep) {
        let radius = radius.clamp(0, 64);
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let pos = (center.0.saturating_add(dx), center.1.saturating_add(dz));
                self.chunks.entry(pos).or_insert(why);
            }
        }
    }

    /// Why `pos` stays, if it does.
    pub(crate) fn get(&self, pos: Pos) -> Option<Keep> {
        self.chunks.get(&pos).copied()
    }
}

/// The chunks of one region a trim removes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RegionPlan {
    /// Region x and z.
    pub(crate) region: Pos,
    /// Its chunks to remove with the fingerprint of their records at the scan (0: unknown, a
    /// plan from before fingerprints).
    pub(crate) chunks: Vec<(Pos, u64)>,
    /// Bytes of their records.
    pub(crate) bytes: u64,
}

/// What a scan found: the chunks to remove by region, and what it kept and why.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// The dimension.
    pub(crate) dimension: String,
    /// Chunks looked at.
    pub(crate) scanned: u64,
    /// Chunks kept by reason.
    pub(crate) kept: Vec<(Keep, u64)>,
    /// The regions with chunks to remove.
    pub(crate) regions: Vec<RegionPlan>,
}

fn bad() -> String {
    "not a trim plan".to_owned()
}

fn int(v: &serde_json::Value) -> Result<i32, String> {
    v.as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(bad)
}

impl Plan {
    /// Chunks to remove.
    pub(crate) fn chunks(&self) -> u64 {
        self.regions.iter().map(|r| r.chunks.len() as u64).sum()
    }

    /// Bytes of their records (what the files shrink by, about).
    pub(crate) fn bytes(&self) -> u64 {
        self.regions.iter().map(|r| r.bytes).sum()
    }

    /// The regions with the most chunks to remove, most first.
    pub(crate) fn biggest(&self, n: usize) -> Vec<&RegionPlan> {
        let mut list: Vec<&RegionPlan> = self.regions.iter().collect();
        list.sort_by_key(|r| std::cmp::Reverse(r.chunks.len()));
        list.truncate(n);
        list
    }

    /// As JSON for `run.json`: chunks as `[x, z, stamp]`.
    pub(crate) fn to_json(&self) -> serde_json::Value {
        let kept: serde_json::Map<String, serde_json::Value> = self
            .kept
            .iter()
            .map(|(k, n)| (k.key().to_owned(), (*n).into()))
            .collect();
        let regions: Vec<serde_json::Value> = self
            .regions
            .iter()
            .map(|r| {
                let chunks: Vec<serde_json::Value> = r
                    .chunks
                    .iter()
                    .map(|&((x, z), stamp)| serde_json::json!([x, z, stamp]))
                    .collect();
                serde_json::json!({
                    "x": r.region.0,
                    "z": r.region.1,
                    "bytes": r.bytes,
                    "chunks": chunks,
                })
            })
            .collect();
        serde_json::json!({
            "dimension": self.dimension,
            "scanned": self.scanned,
            "kept": kept,
            "regions": regions,
        })
    }

    /// From [`Plan::to_json`], or a plan of the server's own trims before (chunks as
    /// `[x, z]`, without a fingerprint).
    ///
    /// # Errors
    /// When the JSON is no plan.
    pub(crate) fn from_json(value: &serde_json::Value) -> Result<Plan, String> {
        let mut plan = Plan {
            dimension: value
                .get("dimension")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(bad)?
                .to_owned(),
            scanned: value
                .get("scanned")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0),
            ..Plan::default()
        };
        if let Some(kept) = value.get("kept").and_then(serde_json::Value::as_object) {
            for (key, n) in kept {
                if let (Some(k), Some(n)) = (Keep::from_key(key), n.as_u64()) {
                    plan.kept.push((k, n));
                }
            }
            plan.kept.sort_unstable();
        }
        for r in value
            .get("regions")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(bad)?
        {
            let mut chunks = Vec::new();
            for c in r
                .get("chunks")
                .and_then(serde_json::Value::as_array)
                .ok_or_else(bad)?
            {
                let entry = c.as_array().ok_or_else(bad)?;
                let (Some(x), Some(z)) = (entry.first(), entry.get(1)) else {
                    return Err(bad());
                };
                let stamp = entry
                    .get(2)
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0);
                chunks.push(((int(x)?, int(z)?), stamp));
            }
            plan.regions.push(RegionPlan {
                region: (
                    int(r.get("x").ok_or_else(bad)?)?,
                    int(r.get("z").ok_or_else(bad)?)?,
                ),
                chunks,
                bytes: r
                    .get("bytes")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0),
            });
        }
        Ok(plan)
    }
}

/// Where a trim stands (`state` of its `run.json`).
pub(crate) mod state {
    /// Trimming, or interrupted by a stop: it goes on with the next start.
    pub(crate) const RUNNING: &str = "running";
    /// Paused: it goes on paused with the next start.
    pub(crate) const PAUSED: &str = "paused";
    /// Finished.
    pub(crate) const DONE: &str = "done";
    /// Cancelled after a region.
    pub(crate) const CANCELLED: &str = "cancelled";
    /// Its chunks were put back.
    pub(crate) const UNDONE: &str = "undone";
}

/// A trim's plan, settings and progress (`run.json`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunState {
    /// The plan.
    pub(crate) plan: Plan,
    /// The settings it was planned with.
    pub(crate) settings: Settings,
    /// The world format of the records in its undo store (the server keeps it).
    pub(crate) format: String,
    /// One of [`state`].
    pub(crate) state: String,
    /// The index of the next region to trim.
    pub(crate) next: usize,
    /// Chunks removed so far.
    pub(crate) removed: u64,
    /// Bytes freed so far.
    pub(crate) freed: u64,
}

impl RunState {
    /// As `run.json`.
    pub(crate) fn to_json(&self) -> Vec<u8> {
        let mut value = self.plan.to_json();
        value["format"] = self.format.clone().into();
        value["state"] = self.state.clone().into();
        value["next"] = self.next.into();
        value["removed"] = self.removed.into();
        value["freed"] = self.freed.into();
        value["max_inhabited_ticks"] = self.settings.max_inhabited_ticks.into();
        value["protect_radius"] = self.settings.protect_radius.into();
        value["spawn_radius"] = self.settings.spawn_radius.into();
        serde_json::to_vec(&value).unwrap_or_default()
    }

    /// From a `run.json` (also one of the server's own trims before).
    ///
    /// # Errors
    /// When it is no trim's.
    pub(crate) fn from_json(bytes: &[u8]) -> Result<RunState, String> {
        let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let text = |key: &str| {
            value
                .get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let int = |key: &str| value.get(key).and_then(serde_json::Value::as_i64);
        let count = |key: &str| {
            value
                .get(key)
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0)
        };
        let radius = |key: &str| int(key).and_then(|v| i32::try_from(v).ok()).unwrap_or(64);
        Ok(RunState {
            plan: Plan::from_json(&value)?,
            settings: Settings {
                max_inhabited_ticks: int("max_inhabited_ticks").unwrap_or(0),
                protect_radius: radius("protect_radius"),
                spawn_radius: radius("spawn_radius"),
            },
            format: text("format"),
            state: text("state"),
            next: usize::try_from(count("next")).unwrap_or(usize::MAX),
            removed: count("removed"),
            freed: count("freed"),
        })
    }

    /// Whether it is finished: done, cancelled or undone.
    pub(crate) fn finished(&self) -> bool {
        matches!(
            self.state.as_str(),
            state::DONE | state::CANCELLED | state::UNDONE
        )
    }
}
