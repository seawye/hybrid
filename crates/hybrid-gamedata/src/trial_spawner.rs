//! The trial spawner configurations (`TrialSpawnerConfig`, the `minecraft:trial_spawner`
//! registry): read from the data packs and from block entity NBT.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_data::names;
use std::collections::HashMap;

use serde_json::Value;
use hybrid_data::registry::qualify;
use hybrid_nbt::{Compound, Tag};

use crate::spawn_data::{SpawnData, SpawnPotentials};

/// `TrialSpawnerConfig`.
#[derive(Clone, Debug, PartialEq)]
pub struct TrialConfig {
    pub spawn_range: i32,
    pub total_mobs: f32,
    pub simultaneous_mobs: f32,
    pub total_mobs_added_per_player: f32,
    pub simultaneous_mobs_added_per_player: f32,
    pub ticks_between_spawn: i32,
    pub spawn_potentials: SpawnPotentials,
    /// Weighted loot table ids.
    pub loot_tables_to_eject: Vec<(String, i32)>,
    pub items_to_drop_when_ominous: String,
}

impl Default for TrialConfig {
    /// `TrialSpawnerConfig.DEFAULT`.
    fn default() -> Self {
        TrialConfig {
            spawn_range: 4,
            total_mobs: 6.0,
            simultaneous_mobs: 2.0,
            total_mobs_added_per_player: 2.0,
            simultaneous_mobs_added_per_player: 1.0,
            ticks_between_spawn: 40,
            spawn_potentials: SpawnPotentials::default(),
            loot_tables_to_eject: vec![
                (
                    names::loot_table::SPAWNERS_TRIAL_CHAMBER_CONSUMABLES.to_owned(),
                    1,
                ),
                (names::loot_table::SPAWNERS_TRIAL_CHAMBER_KEY.to_owned(), 1),
            ],
            items_to_drop_when_ominous:
                names::loot_table::SPAWNERS_TRIAL_CHAMBER_ITEMS_TO_DROP_WHEN_OMINOUS.to_owned(),
        }
    }
}

pub fn num(tag: Option<&Tag>) -> Option<f64> {
    match tag? {
        Tag::Byte(v) => Some(f64::from(*v)),
        Tag::Short(v) => Some(f64::from(*v)),
        Tag::Int(v) => Some(f64::from(*v)),
        Tag::Long(v) => Some(*v as f64),
        Tag::Float(v) => Some(f64::from(*v)),
        Tag::Double(v) => Some(*v),
        _ => None,
    }
}

#[inline]
pub fn num_i32(tag: Option<&Tag>, default: i32) -> i32 {
    num(tag).map_or(default, |v| v as i32)
}

#[inline]
pub fn num_f32(tag: Option<&Tag>, default: f32) -> f32 {
    num(tag).map_or(default, |v| v as f32)
}

/// `Codec.floatRange(0, MAX)`: a negative value takes the default.
#[inline]
pub fn non_negative(v: f32, default: f32) -> f32 {
    if v >= 0.0 { v } else { default }
}

impl TrialConfig {
    /// `TrialSpawnerConfig.DIRECT_CODEC` from NBT.
    pub fn from_nbt(c: &Compound) -> TrialConfig {
        let d = TrialConfig::default();
        let loot = match c.get("loot_tables_to_eject") {
            Some(Tag::List(l)) => {
                l.0.iter()
                    .filter_map(|t| {
                        let e = t.as_compound()?;
                        let id = qualify(e.get("data")?.as_str()?).into_owned();
                        Some((id, num_i32(e.get("weight"), 1)))
                    })
                    .filter(|(_, w)| *w > 0)
                    .collect()
            }
            _ => d.loot_tables_to_eject,
        };
        TrialConfig {
            // A field out of its codec's range takes its default.
            spawn_range: Some(num_i32(c.get("spawn_range"), d.spawn_range))
                .filter(|v| (1..=128).contains(v))
                .unwrap_or(d.spawn_range),
            total_mobs: non_negative(num_f32(c.get("total_mobs"), d.total_mobs), d.total_mobs),
            simultaneous_mobs: non_negative(
                num_f32(c.get("simultaneous_mobs"), d.simultaneous_mobs),
                d.simultaneous_mobs,
            ),
            total_mobs_added_per_player: non_negative(
                num_f32(
                    c.get("total_mobs_added_per_player"),
                    d.total_mobs_added_per_player,
                ),
                d.total_mobs_added_per_player,
            ),
            simultaneous_mobs_added_per_player: non_negative(
                num_f32(
                    c.get("simultaneous_mobs_added_per_player"),
                    d.simultaneous_mobs_added_per_player,
                ),
                d.simultaneous_mobs_added_per_player,
            ),
            ticks_between_spawn: Some(num_i32(c.get("ticks_between_spawn"), d.ticks_between_spawn))
                .filter(|v| *v >= 0)
                .unwrap_or(d.ticks_between_spawn),
            spawn_potentials: SpawnPotentials::from_nbt(c.get("spawn_potentials"))
                .unwrap_or_default(),
            loot_tables_to_eject: loot,
            items_to_drop_when_ominous: c
                .get("items_to_drop_when_ominous")
                .and_then(Tag::as_str)
                .map_or(d.items_to_drop_when_ominous, |s| qualify(s).into_owned()),
        }
    }

    /// `TrialSpawnerConfig.CODEC` to NBT (every field written).
    pub fn to_nbt(&self) -> Compound {
        let mut c = Compound::new();
        c.insert("spawn_range", self.spawn_range);
        c.insert("total_mobs", self.total_mobs);
        c.insert("simultaneous_mobs", self.simultaneous_mobs);
        c.insert(
            "total_mobs_added_per_player",
            self.total_mobs_added_per_player,
        );
        c.insert(
            "simultaneous_mobs_added_per_player",
            self.simultaneous_mobs_added_per_player,
        );
        c.insert("ticks_between_spawn", self.ticks_between_spawn);
        c.insert("spawn_potentials", self.spawn_potentials.to_nbt());
        let loot: Vec<Tag> = self
            .loot_tables_to_eject
            .iter()
            .map(|(id, weight)| {
                let mut e = Compound::new();
                e.insert("data", Tag::String(id.clone()));
                e.insert("weight", *weight);
                Tag::Compound(e)
            })
            .collect();
        c.insert("loot_tables_to_eject", Tag::List(hybrid_nbt::List(loot)));
        c.insert(
            "items_to_drop_when_ominous",
            Tag::String(self.items_to_drop_when_ominous.clone()),
        );
        c
    }

    /// `withSpawning(type)`: only `type` spawns (`SpawnData` with just the entity id).
    #[must_use]
    /// With `extra` (an operator's spawn egg's `entity_data`) merged into the entity
    /// (`withSpawning(TypedEntityData)`, `loadInto(spawnData)`).
    pub fn with_spawning(mut self, entity: &str, extra: &Compound) -> TrialConfig {
        let mut e = Compound::new();
        e.insert("id", Tag::String(entity.to_owned()));
        e.merge(extra);
        let mut data = Compound::new();
        data.insert("entity", e);
        self.spawn_potentials = SpawnPotentials(vec![(SpawnData(data), 1)]);
        self
    }

    /// A registry entry (`data/<ns>/trial_spawner/**.json`).
    pub fn from_json(json: &Value) -> TrialConfig {
        // `SpawnData.entity` is `CompoundTag.CODEC`: Vanilla's number types; the numbers of the
        // configuration itself are read as any numeric type.
        match hybrid_nbt::json::convert(json) {
            Tag::Compound(c) => TrialConfig::from_nbt(&c),
            _ => TrialConfig::default(),
        }
    }

    /// `calculateTargetTotalMobs`.
    #[inline]
    pub fn target_total_mobs(&self, additional_players: i32) -> i32 {
        (self.total_mobs + self.total_mobs_added_per_player * additional_players as f32).floor()
            as i32
    }

    /// `calculateTargetSimultaneousMobs`.
    #[inline]
    pub fn target_simultaneous_mobs(&self, additional_players: i32) -> i32 {
        (self.simultaneous_mobs
            + self.simultaneous_mobs_added_per_player * additional_players as f32)
            .floor() as i32
    }

    /// `ticksBetweenItemSpawners`.
    #[inline]
    pub fn ticks_between_item_spawners(&self) -> i64 {
        160
    }
}

/// The parsed `minecraft:trial_spawner` registry, by id.
pub type TrialConfigs = HashMap<String, TrialConfig>;
