//! The start values of the mobs that chunk generation places with structures
//! ([`StructureMobs`]): the same `finalizeSpawn` as in the live world, run on the generator's
//! threads from what the world publishes for them.

use std::sync::Arc;
use std::sync::atomic::{AtomicI32, AtomicI64, AtomicU32, Ordering};

use hybrid_base::Vec3;
use hybrid_gamedata::GameData;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_world::entity::{EntityId, NetworkIds, Rotation};
use hybrid_worldgen::feature::mobs::{MobSite, StructureMobs};

use super::SpawnTable;
use crate::level::difficulty::DifficultyInstance;
use crate::mob::fam::{ExtraMob, Relation, SpawnContext, SpawnRandom, SpawnReason};
use crate::mob::{kinds, nbt};
use crate::mob_kind::{Family, Kind};
use crate::rules::Difficulty;
use crate::spawn_data::INSTALLED;
use crate::state::{Entities, Level};

/// [`StructureMobs`] of one world.
pub struct GeneratedMobs {
    data: Option<Arc<GameData>>,
    table: Option<Arc<SpawnTable>>,
    dimension: String,
    /// What the mobs depend on of the world as it is now ([`Self::publish`]).
    difficulty: AtomicI32,
    clock_time: AtomicI64,
    moon_brightness: AtomicU32,
    game_time: AtomicI64,
}

impl GeneratedMobs {
    /// The rules for the generator of `level`, which is of `dimension`.
    pub fn new(level: &Level, dimension: &str) -> Arc<Self> {
        let mobs = GeneratedMobs {
            data: level.game_data_arc().cloned(),
            table: INSTALLED.get().map(|t| (*t).clone()),
            dimension: dimension.to_owned(),
            difficulty: AtomicI32::new(0),
            clock_time: AtomicI64::new(0),
            moon_brightness: AtomicU32::new(0),
            game_time: AtomicI64::new(0),
        };
        mobs.publish(level);
        Arc::new(mobs)
    }

    /// Takes over the difficulty and the times of `level`, once per tick.
    pub fn publish(&self, level: &Level) {
        let s = &level.settings;
        self.difficulty.store(s.difficulty.id(), Ordering::Relaxed);
        self.clock_time
            .store(s.overworld_clock_time, Ordering::Relaxed);
        self.moon_brightness
            .store(s.moon_brightness.to_bits(), Ordering::Relaxed);
        self.game_time.store(level.game_time(), Ordering::Relaxed);
    }

    /// `WorldGenRegion.getCurrentDifficultyAt`: no inhabited time.
    fn difficulty(&self) -> DifficultyInstance {
        DifficultyInstance::new(
            Difficulty::from_id(self.difficulty.load(Ordering::Relaxed)),
            self.clock_time.load(Ordering::Relaxed),
            0,
            f32::from_bits(self.moon_brightness.load(Ordering::Relaxed)),
        )
    }

    fn context<'a>(&'a self, site: &'a MobSite<'a>) -> SpawnContext<'a> {
        let difficulty = self.difficulty();
        let biome = self.table.as_ref().and_then(|t| t.biome(site.biome()));
        SpawnContext {
            special_multiplier: difficulty.special_multiplier(),
            effective_difficulty: difficulty.effective,
            climate: biome.map_or_else(Default::default, |b| b.climate),
            biome,
            pos: site.pos(),
            site: Some(site),
            site_dimension: Some(&self.dimension),
            site_game_time: self.game_time.load(Ordering::Relaxed),
            ..SpawnContext::simple(difficulty.base, SpawnReason::Structure)
        }
    }
}

impl StructureMobs for GeneratedMobs {
    fn finalize(
        &self,
        entity: Compound,
        site: &MobSite<'_>,
        random: &mut SpawnRandom,
    ) -> Vec<Compound> {
        // Armor stands and mannequins are no `Mob`.
        if nbt::type_of(&entity)
            .and_then(Kind::of)
            .is_none_or(|k| k.family() == Family::Decor)
        {
            return vec![entity];
        }
        let turned = crate::entity_nbt::rotation(entity.get("Rotation"));
        // The mob alone, away from the world: a region has no entities to meet.
        let (mut ents, ids) = (Entities::new(), NetworkIds::new());
        let mut ctx = self.context(site);
        let data = self.data.as_deref();
        let Some(id) = crate::level::load_detached(&ctx.seeds, data, &mut ents, &ids, entity)
        else {
            return Vec::new();
        };
        crate::level::finalize_loaded(&mut ents, id, |mob| {
            kinds::finalize_spawn_with(data, mob, &mut ctx, random);
        });
        let (y_rot, x_rot) = turned.unwrap_or_default();
        if let Some(mut e) = ents.store.get_mut(id) {
            e.set_rot(Rotation {
                y_rot,
                x_rot,
                y_head_rot: y_rot,
            });
        }
        let pos = ents.store.get(id).map_or(Vec3::ZERO, |e| e.pos());
        let mut added = Vec::with_capacity(ctx.extra.len());
        for ExtraMob {
            mob,
            offset,
            relation,
        } in ctx.extra
        {
            let rot = Rotation {
                y_rot,
                x_rot: 0.0,
                y_head_rot: y_rot,
            };
            let uuid = crate::seeds::new_uuid(&ctx.seeds);
            let other = crate::mob::spawn(&mut ents, &ids, uuid, pos + offset, rot, mob);
            added.push(other);
            match relation {
                Relation::RidesIt => ents.add_passenger(other, id, false),
                Relation::CarriesIt => ents.add_passenger(id, other, false),
                Relation::RidesExtra(i) => {
                    if let Some(&vehicle) = added.get(i) {
                        ents.add_passenger(other, vehicle, false);
                    }
                }
                // Without a level no existing entity is found.
                Relation::Beside | Relation::Existing(_) => {}
            }
        }
        // What spawned with the mob was added before it.
        added.push(id);
        added
            .into_iter()
            .filter(|&id| ents.vehicle_of(id).is_none())
            .filter_map(|id| save_tree(data, &ents, id))
            .collect()
    }
}

/// `Entity.save` with the passengers. The UUIDs stay out: who loads the entities into the
/// world gives them one.
fn save_tree(data: Option<&GameData>, ents: &Entities, id: EntityId) -> Option<Compound> {
    let mut out = crate::level::save_detached_mob(data, ents, id)?;
    out.remove("UUID");
    let passengers: Vec<Tag> = ents
        .passengers_of(id)
        .iter()
        .filter_map(|&p| save_tree(data, ents, p))
        .map(Tag::Compound)
        .collect();
    if !passengers.is_empty() {
        out.insert("Passengers", Tag::List(List(passengers)));
    }
    Some(out)
}

impl std::fmt::Debug for GeneratedMobs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeneratedMobs")
            .field("dimension", &self.dimension)
            .finish_non_exhaustive()
    }
}
