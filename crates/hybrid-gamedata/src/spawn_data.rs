//! Spawn data of spawners (`SpawnData`, `WeightedList<SpawnData>`): kept as NBT.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::random::RandomSource;
use hybrid_data::entity::EntityTypeId;
use hybrid_item::EquipmentSlot;
use hybrid_nbt::{Compound, List, Tag};

/// `SpawnData`: the entity to spawn (`entity`), optional `custom_spawn_rules` and `equipment`,
/// kept as its NBT.
#[derive(Clone, Debug, PartialEq)]
pub struct SpawnData(pub Compound);

impl Default for SpawnData {
    /// `new SpawnData()`: an empty entity.
    #[inline]
    fn default() -> Self {
        let mut c = Compound::new();
        c.insert("entity", Compound::new());
        SpawnData(c)
    }
}

impl SpawnData {
    /// Spawn data from its NBT; a missing `entity` becomes an empty one.
    #[inline]
    pub fn from_nbt(mut c: Compound) -> SpawnData {
        if !matches!(c.get("entity"), Some(Tag::Compound(_))) {
            c.insert("entity", Compound::new());
        }
        SpawnData(c)
    }

    /// Spawn data of an entity type only (`withSpawning(type)`).
    pub fn of_type(name: &str) -> SpawnData {
        let mut entity = Compound::new();
        entity.insert("id", Tag::String(name.to_owned()));
        let mut c = Compound::new();
        c.insert("entity", entity);
        SpawnData(c)
    }

    /// `getEntityToSpawn`.
    #[inline]
    pub fn entity(&self) -> Option<&Compound> {
        self.0.get("entity").and_then(Tag::as_compound)
    }

    /// The `id` of the entity to spawn.
    #[inline]
    pub fn entity_name(&self) -> Option<&str> {
        self.entity()?.get("id").and_then(Tag::as_str)
    }

    /// The entity type to spawn (`EntityType.by`).
    #[inline]
    pub fn entity_type(&self) -> Option<EntityTypeId> {
        self.entity()?
            .get("id")
            .and_then(Tag::as_str)
            .and_then(EntityTypeId::by_name)
    }

    /// `getCustomSpawnRules`.
    pub fn custom_spawn_rules(&self) -> Option<CustomSpawnRules> {
        let c = self.0.get("custom_spawn_rules")?.as_compound()?;
        Some(CustomSpawnRules {
            block_light: light_range(c.get("block_light_limit")),
            sky_light: light_range(c.get("sky_light_limit")),
        })
    }

    /// `getEquipment`: the `equipment` table (`EquipmentTable`): its loot table and the drop
    /// chances of the slots (`slot_drop_chances`: one chance for every slot or per slot).
    pub fn equipment(&self) -> Option<(&str, Vec<(EquipmentSlot, f32)>)> {
        let c = self.0.get("equipment")?.as_compound()?;
        let table = c.get("loot_table")?.as_str()?;
        let float = |t: &Tag| match t {
            Tag::Float(f) => Some(*f),
            Tag::Double(d) => Some(*d as f32),
            _ => None,
        };
        let chances = match c.get("slot_drop_chances") {
            Some(Tag::Compound(m)) => m
                .iter()
                .filter_map(|(name, v)| {
                    let i = SLOT_NAMES.iter().position(|n| *n == &*name)?;
                    Some((
                        EquipmentSlot::from_ordinal(u8::try_from(i).ok()?)?,
                        float(v)?,
                    ))
                })
                .collect(),
            Some(t) => float(t).map_or_else(Vec::new, |f| {
                (0..8)
                    .filter_map(EquipmentSlot::from_ordinal)
                    .map(|s| (s, f))
                    .collect()
            }),
            None => Vec::new(),
        };
        Some((table, chances))
    }

    /// The entity compound holds only its `id`: the mob gets `finalizeSpawn`.
    #[inline]
    pub fn has_no_configuration(&self) -> bool {
        self.entity()
            .is_some_and(|e| e.len() == 1 && e.get("id").and_then(Tag::as_str).is_some())
    }
}

/// The serialized names of the equipment slots by ordinal (`EquipmentSlot.getSerializedName`).
const SLOT_NAMES: [&str; 8] = [
    "mainhand", "offhand", "feet", "legs", "chest", "head", "body", "saddle",
];

/// `WeightedList<SpawnData>`: entries with their weights.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpawnPotentials(pub Vec<(SpawnData, i32)>);

impl SpawnPotentials {
    /// `isEmpty`.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `getRandom(random)`: `nextInt(totalWeight)` picks an entry; empty for no weight.
    pub fn get_random(&self, random: &mut impl RandomSource) -> Option<&SpawnData> {
        let total: i32 = self.0.iter().map(|(_, w)| *w).sum();
        if total <= 0 {
            return None;
        }
        let mut roll = random.next_int_bounded(total);
        for (data, weight) in &self.0 {
            if roll < *weight {
                return Some(data);
            }
            roll -= weight;
        }
        None
    }

    /// `SpawnData.LIST_CODEC` from NBT: `[{data, weight}]`.
    pub fn from_nbt(tag: Option<&Tag>) -> Option<SpawnPotentials> {
        let Some(Tag::List(list)) = tag else {
            return None;
        };
        let mut out = Vec::new();
        for t in &list.0 {
            let Some(c) = t.as_compound() else {
                continue;
            };
            let Some(data) = c.get("data").and_then(Tag::as_compound) else {
                continue;
            };
            let weight = c
                .get("weight")
                .and_then(Tag::as_i64)
                .and_then(|v| i32::try_from(v).ok())
                .unwrap_or(1);
            if weight > 0 {
                out.push((SpawnData::from_nbt(data.clone()), weight));
            }
        }
        Some(SpawnPotentials(out))
    }

    /// The list as NBT.
    pub fn to_nbt(&self) -> Tag {
        Tag::List(List(
            self.0
                .iter()
                .map(|(d, w)| {
                    let mut c = Compound::new();
                    c.insert("data", d.0.clone());
                    c.insert("weight", *w);
                    Tag::Compound(c)
                })
                .collect(),
        ))
    }
}

/// `SpawnData.CustomSpawnRules`: inclusive light ranges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CustomSpawnRules {
    pub block_light: (i32, i32),
    pub sky_light: (i32, i32),
}

/// `InclusiveRange.INT` (a single int or `min_inclusive`/`max_inclusive`), `0..=15` if absent.
fn light_range(tag: Option<&Tag>) -> (i32, i32) {
    let int = |t: Option<&Tag>| t.and_then(Tag::as_i64).and_then(|v| i32::try_from(v).ok());
    match tag {
        Some(Tag::Compound(c)) => {
            match (int(c.get("min_inclusive")), int(c.get("max_inclusive"))) {
                (Some(lo), Some(hi)) => (lo, hi),
                _ => (0, 15),
            }
        }
        Some(t) => int(Some(t)).map_or((0, 15), |v| (v, v)),
        None => (0, 15),
    }
}
