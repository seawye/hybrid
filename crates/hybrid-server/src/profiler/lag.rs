//! `/hybrid lag` (#665): what cost tick time during a measurement, ranked by chunk, entity
//! type, block (block entities, scheduled block and fluid ticks, block events, random ticks), world and
//! plugin. Built once when the measurement ends; the command shows it in pages.

use std::time::Duration;

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_data::entity::EntityTypeId;
use hybrid_data::registry;
use hybrid_game::level::BlockCost;

use super::{Finished, WorldProfile};

/// A ranking of the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    /// Chunks by the time of their entities and blocks.
    Chunks,
    /// Entity types.
    Entities,
    /// Block entities, scheduled ticks and block events by block.
    Blocks,
    /// Worlds by their tick time.
    Worlds,
    /// Plugins by their own time.
    Plugins,
}

impl View {
    /// Every ranking, in report order.
    pub(crate) const ALL: [View; 5] = [
        View::Chunks,
        View::Entities,
        View::Blocks,
        View::Worlds,
        View::Plugins,
    ];

    /// The subcommand word (`/hybrid lag <word>`).
    pub(crate) fn word(self) -> &'static str {
        match self {
            View::Chunks => "chunks",
            View::Entities => "entities",
            View::Blocks => "blocks",
            View::Worlds => "worlds",
            View::Plugins => "plugins",
        }
    }

    /// The ranking of a subcommand word.
    pub(crate) fn of_word(word: &str) -> Option<View> {
        View::ALL.into_iter().find(|v| v.word() == word)
    }

    fn index(self) -> usize {
        View::ALL.iter().position(|v| *v == self).unwrap_or(0)
    }
}

/// A line of a ranking.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LagRow {
    pub(crate) name: String,
    pub(crate) millis_per_tick: f64,
    /// Share of the server tick time in percent.
    pub(crate) percent: f64,
    /// Ticks or calls behind the time.
    pub(crate) count: u64,
    /// The chunk of a chunk row (dimension, position), for the teleport click.
    pub(crate) chunk: Option<(String, ChunkPos)>,
    /// What the time is made of, for the hover text.
    pub(crate) details: Vec<String>,
}

/// A finished lag measurement.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LagReport {
    pub(crate) seconds: f64,
    pub(crate) ticks: u64,
    /// The server's mean tick time in milliseconds.
    pub(crate) mspt: f64,
    rankings: [Vec<LagRow>; View::ALL.len()],
}

impl LagReport {
    /// The rows of a ranking, most time first.
    pub(crate) fn rows(&self, view: View) -> &[LagRow] {
        self.rankings.get(view.index()).map_or(&[], Vec::as_slice)
    }

    /// Ticks per second during the measurement.
    pub(crate) fn tps(&self) -> f64 {
        if self.seconds > 0.0 {
            per(self.ticks) / self.seconds
        } else {
            0.0
        }
    }
}

/// Lines of the hover text of a row.
const DETAILS: usize = 5;

/// `n` as a float (counts stay far below 2^53).
fn per(n: u64) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// A time with its count, summed.
type Sum = (Duration, u64);

fn add(slot: &mut Sum, time: Duration, count: u64) {
    slot.0 += time;
    slot.1 += count;
}

/// The name of a block cost.
pub(super) fn block_name(cost: BlockCost) -> String {
    let (registry, id, what) = match cost {
        BlockCost::Precipitation => return "precipitation (snow, ice)".to_owned(),
        BlockCost::BlockEntity(id) => (&registry::BLOCK_ENTITY_TYPE, id, "block entity"),
        BlockCost::BlockTick(id) => (&registry::BLOCK, id, "block tick"),
        BlockCost::FluidTick(id) => (&registry::FLUID, id, "fluid tick"),
        BlockCost::BlockEvent(id) => (&registry::BLOCK, id, "block event"),
        BlockCost::RandomTick(id) => (&registry::BLOCK, id, "random tick"),
    };
    let name = registry.name(id).unwrap_or("unknown");
    format!("{} ({what})", short(name))
}

fn short(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

fn entity_name(kind: EntityTypeId) -> String {
    short(kind.name()).to_owned()
}

/// The sums of one kind of cost by name, with the chunks they came from.
#[derive(Default)]
struct ByName {
    totals: FxHashMap<String, Sum>,
    chunks: FxHashMap<String, Vec<(String, Duration)>>,
}

impl ByName {
    fn add(&mut self, name: &str, chunk: &str, time: Duration, count: u64) {
        match self.totals.get_mut(name) {
            Some(slot) => add(slot, time, count),
            None => {
                self.totals.insert(name.to_owned(), (time, count));
            }
        }
        self.chunks
            .entry(name.to_owned())
            .or_default()
            .push((chunk.to_owned(), time));
    }
}

/// Builds the report from the server's part and each world's (dimension name, profile).
pub(crate) fn report<S>(finished: &Finished<S>, worlds: &[(String, WorldProfile)]) -> LagReport {
    let ticks = finished.ticks.max(1);
    let ms = |d: Duration| d.as_secs_f64() * 1000.0 / per(ticks);
    let mspt = ms(finished.tick_time);
    let row = |name: String, (time, count): Sum, details: Vec<String>| {
        let millis_per_tick = ms(time);
        LagRow {
            name,
            millis_per_tick,
            percent: if mspt > 0.0 {
                millis_per_tick * 100.0 / mspt
            } else {
                0.0
            },
            count,
            chunk: None,
            details,
        }
    };
    let detail = |name: &str, time: Duration| format!("{name}: {:.3} ms", ms(time));
    let mut chunks = Vec::new();
    let mut entities = ByName::default();
    let mut blocks = ByName::default();
    let mut world_rows = Vec::new();
    for (dimension, world) in worlds {
        let world_name = short(dimension);
        // The parts of each chunk: (name, time, count).
        let mut parts: FxHashMap<ChunkPos, Vec<(String, Duration, u64)>> = FxHashMap::default();
        for ((kind, pos), (time, count)) in &world.entities.by {
            let name = entity_name(*kind);
            let chunk = format!("{world_name} {} {}", pos.x, pos.z);
            entities.add(&name, &chunk, *time, *count);
            parts.entry(*pos).or_default().push((name, *time, *count));
        }
        for ((cost, pos), (time, count)) in &world.blocks.costs {
            let name = block_name(*cost);
            let chunk = format!("{world_name} {} {}", pos.x, pos.z);
            blocks.add(&name, &chunk, *time, *count);
            parts.entry(*pos).or_default().push((name, *time, *count));
        }
        for (pos, mut parts) in parts {
            let mut sum = (Duration::ZERO, 0);
            for (_, time, count) in &parts {
                add(&mut sum, *time, *count);
            }
            parts.sort_by_key(|a| std::cmp::Reverse(a.1));
            let details = parts
                .iter()
                .take(DETAILS)
                .map(|(name, time, count)| format!("{} ({count})", detail(name, *time)))
                .collect();
            let mut r = row(format!("{world_name} {} {}", pos.x, pos.z), sum, details);
            r.chunk = Some((dimension.clone(), pos));
            chunks.push(r);
        }
        let mut phases: Vec<_> = world.phases().filter(|(_, t)| !t.is_zero()).collect();
        phases.sort_by_key(|a| std::cmp::Reverse(a.1));
        let total = phases.iter().map(|(_, t)| *t).sum();
        let details = phases
            .iter()
            .take(DETAILS)
            .map(|(phase, time)| detail(phase.label(), *time))
            .collect();
        world_rows.push(row(world_name.to_owned(), (total, world.ticks()), details));
    }
    let ranked = |by: ByName| {
        let mut chunks_of = by.chunks;
        by.totals
            .into_iter()
            .map(|(name, sum)| {
                let mut places = chunks_of.remove(&name).unwrap_or_default();
                places.sort_by_key(|a| std::cmp::Reverse(a.1));
                let details = places
                    .iter()
                    .take(DETAILS)
                    .map(|(chunk, time)| detail(chunk, *time))
                    .collect();
                row(name, sum, details)
            })
            .collect::<Vec<_>>()
    };
    let plugins = finished
        .plugins
        .iter()
        .map(|p| row(p.name.clone(), (p.time, p.calls), Vec::new()))
        .collect();
    let mut rankings = [
        chunks,
        ranked(entities),
        ranked(blocks),
        world_rows,
        plugins,
    ];
    for rows in &mut rankings {
        rows.sort_by(|a, b| {
            b.millis_per_tick
                .total_cmp(&a.millis_per_tick)
                .then_with(|| a.name.cmp(&b.name))
        });
    }
    LagReport {
        seconds: finished.wall.as_secs_f64(),
        ticks: finished.ticks,
        mspt,
        rankings,
    }
}

#[cfg(test)]
mod tests {
    use hybrid_plugin_host::PluginTime;

    use super::super::{Kind, Phase};
    use super::*;

    #[test]
    fn ranks_chunks_entities_blocks_worlds_and_plugins() {
        let mut world = WorldProfile::new(
            (0, Duration::ZERO),
            hybrid_world::chunks::Relights::default(),
        );
        world.begin_tick();
        world.add(Phase::Entities, Duration::from_millis(30));
        world.add(Phase::BlockEntities, Duration::from_millis(50));
        let zombie = EntityTypeId::by_name("minecraft:zombie").unwrap();
        let hopper = registry::BLOCK_ENTITY_TYPE.id("minecraft:hopper").unwrap();
        world.entities.by.insert(
            (zombie, ChunkPos::new(0, 0)),
            (Duration::from_millis(20), 10),
        );
        world.blocks.costs.insert(
            (BlockCost::BlockEntity(hopper), ChunkPos::new(3, -5)),
            (Duration::from_millis(40), 100),
        );
        world.blocks.costs.insert(
            (BlockCost::BlockEntity(hopper), ChunkPos::new(0, 0)),
            (Duration::from_millis(10), 20),
        );
        let finished = Finished {
            source: (),
            kind: Kind::Lag,
            wall: Duration::from_secs(1),
            ticks: 10,
            server: [Duration::ZERO; 3],
            tick_time: Duration::from_millis(100),
            plugins: vec![PluginTime {
                name: "Example".into(),
                time: Duration::from_millis(5),
                calls: 7,
            }],
        };
        let report = report(&finished, &[("minecraft:overworld".to_owned(), world)]);
        assert!((report.mspt - 10.0).abs() < 1e-9);
        let chunks = report.rows(View::Chunks);
        assert_eq!(chunks[0].name, "overworld 3 -5");
        assert_eq!(
            chunks[0].chunk,
            Some(("minecraft:overworld".to_owned(), ChunkPos::new(3, -5)))
        );
        assert!((chunks[0].millis_per_tick - 4.0).abs() < 1e-9);
        assert!((chunks[0].percent - 40.0).abs() < 1e-9);
        assert_eq!(chunks[1].name, "overworld 0 0");
        assert_eq!(chunks[1].count, 30);
        assert_eq!(chunks[1].details[0], "zombie: 2.000 ms (10)");
        let blocks = report.rows(View::Blocks);
        assert_eq!(blocks[0].name, "hopper (block entity)");
        assert_eq!(blocks[0].count, 120);
        assert_eq!(blocks[0].details[0], "overworld 3 -5: 4.000 ms");
        assert_eq!(report.rows(View::Entities)[0].name, "zombie");
        let worlds = report.rows(View::Worlds);
        assert_eq!(worlds[0].name, "overworld");
        assert!((worlds[0].millis_per_tick - 8.0).abs() < 1e-9);
        assert_eq!(worlds[0].details[0], "block entities: 5.000 ms");
        assert_eq!(report.rows(View::Plugins)[0].count, 7);
        assert_eq!(View::of_word("blocks"), Some(View::Blocks));
    }
}
