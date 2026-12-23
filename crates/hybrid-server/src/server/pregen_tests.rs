//! `/hybrid pregen` (#671): pregenerated chunks are the chunks normal generation makes, and a
//! pregeneration stopped by a shutdown goes on after the restart where it stopped.

use std::path::Path;

use hybrid_base::ChunkPos;
use hybrid_world::chunks::FULL_LEVEL;

use super::super::*;
use crate::operator::pregen::{self, Area, Shape, Spec};

impl Server {
    fn pregen_test_step(&mut self) {
        self.wait_until_next_tick(0, true);
        self.tick_server();
        self.wait_until_next_tick(0, true);
    }

    fn pregen_test_overworld(&mut self) -> &mut ServerWorld {
        match &mut self.worlds {
            Worlds::Sequential(worlds) => worlds
                .first_mut()
                .and_then(Option::as_mut)
                .expect("the overworld is loaded"),
            Worlds::Parallel(_) => panic!("the test runs the worlds in sequence"),
        }
    }

    /// Steps until no pregeneration runs.
    fn pregen_test_finish(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(300);
        while !self.frame.operator.pregen.list().is_empty() {
            assert!(Instant::now() < deadline, "the pregeneration ends");
            self.pregen_test_step();
        }
    }

    /// Loads (or generates) the chunks with tickets of their own and hashes their blocks.
    fn pregen_test_fingerprints(&mut self, positions: &[ChunkPos]) -> Vec<u64> {
        let world = self.pregen_test_overworld();
        for &pos in positions {
            world.chunks_mut().add_ticket_deferred(pos, FULL_LEVEL);
        }
        let deadline = Instant::now() + Duration::from_secs(300);
        loop {
            let world = self.pregen_test_overworld();
            if positions.iter().all(|&p| world.chunks().is_full(p)) {
                break;
            }
            assert!(Instant::now() < deadline, "the chunks load");
            self.pregen_test_step();
        }
        let world = self.pregen_test_overworld();
        positions
            .iter()
            .map(|&pos| {
                let chunk = world.chunks().chunk(pos).expect("full");
                let mut hasher = std::hash::DefaultHasher::new();
                let blocks = &chunk.chunk;
                for y in blocks.min_y()..blocks.min_y() + i32::try_from(blocks.height()).unwrap() {
                    for z in 0..16 {
                        for x in 0..16 {
                            std::hash::Hash::hash(&blocks.block(x, y, z), &mut hasher);
                        }
                    }
                }
                std::hash::Hasher::finish(&hasher)
            })
            .collect()
    }
}

/// A server in a new folder; `hybrid` is its `hybrid.toml`.
fn test_server(name: &str, hybrid: &str) -> (PathBuf, Server) {
    let dir = std::env::temp_dir().join(format!("hybrid-pregen-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    fs::write(
        dir.join("server.properties"),
        "view-distance=2\nsimulation-distance=2\npause-when-empty-seconds=0\nlevel-seed=671\n",
    )
    .unwrap();
    fs::write(dir.join(HYBRID_FILE), hybrid).unwrap();
    (dir.clone(), restart_test_server(&dir))
}

fn restart_test_server(dir: &Path) -> Server {
    let mut builder = ServerBuilder::new(dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    builder.harness = true;
    let mut server = builder.start().expect("server starts");
    pregen::resume(&mut server);
    server
}

#[test]
fn pregenerated_chunks_match_normal_generation() {
    let area = Area {
        center: (40, -40),
        radius: 2,
        shape: Shape::Square,
    };
    let positions: Vec<ChunkPos> = (-1..=1)
        .flat_map(|dx| (-1..=1).map(move |dz| ChunkPos::new(40 + dx, -40 + dz)))
        .collect();

    let (dir, mut server) = test_server("same", "");
    let job = pregen::start(&mut server, Spec::new(WorldId(0), area), None).expect("starts");
    server.pregen_test_finish();
    assert_eq!(job.done.load(Ordering::Relaxed), 25);
    let pregenerated = server.pregen_test_fingerprints(&positions);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);

    let (dir, mut server) = test_server("normal", "");
    let generated = server.pregen_test_fingerprints(&positions);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(pregenerated, generated);
}

#[test]
fn pregeneration_resumes_after_a_restart() {
    let area = Area {
        center: (-30, 20),
        radius: 5,
        shape: Shape::Circle,
    };
    let (dir, mut server) = test_server("resume", "[pregen]\nmax-chunks-in-flight = 2\n");
    let job = pregen::start(&mut server, Spec::new(WorldId(0), area), None).expect("starts");
    let deadline = Instant::now() + Duration::from_secs(300);
    while job.done.load(Ordering::Relaxed) < 20 {
        assert!(
            Instant::now() < deadline,
            "the pregeneration makes progress"
        );
        server.pregen_test_step();
    }
    assert!(
        job.done.load(Ordering::Relaxed) < job.total,
        "stopped halfway"
    );
    // The shutdown writes the progress; the next start goes on from it.
    server.shutdown();
    assert!(dir.join(pregen::STATE_FILE).is_file());

    let mut server = restart_test_server(&dir);
    let resumed = server
        .frame
        .operator
        .pregen
        .of(WorldId(0))
        .expect("resumed after the restart");
    assert_eq!(resumed.area, area);
    server.pregen_test_finish();
    assert_eq!(resumed.done.load(Ordering::Relaxed), area.total());
    assert!(resumed.started.1 > 0, "it goes on where it stopped");
    assert!(!dir.join(pregen::STATE_FILE).exists());
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// How many chunks of the overworld's Anvil files are saved at each status.
fn saved_statuses(dir: &Path, area: Area) -> std::collections::BTreeMap<String, u64> {
    use hybrid_storage::region::RegionFile;
    let region = dir.join("world/dimensions/minecraft/overworld/region");
    let mut statuses = std::collections::BTreeMap::new();
    let (r, (cx, cz)) = (area.radius, area.center);
    for pos in (-r..=r).flat_map(|dx| (-r..=r).map(move |dz| ChunkPos::new(cx + dx, cz + dz))) {
        let (x, z) = pos.region();
        let file = RegionFile::open_read_only(&region.join(format!("r.{x}.{z}.mca"))).unwrap();
        let status = file
            .and_then(|mut file| file.read(pos).unwrap())
            .map_or_else(
                || "missing".to_owned(),
                |(compression, data)| {
                    let nbt = compression.decompress(&data).unwrap();
                    let root = hybrid_nbt::read::read_named(
                        &mut nbt.as_slice(),
                        &mut hybrid_nbt::Budget::file(),
                    )
                    .unwrap();
                    let status = root.get("status").and_then(hybrid_nbt::Tag::as_str);
                    status.unwrap_or("none").to_owned()
                },
            );
        *statuses.entry(status).or_default() += 1;
    }
    statuses
}

/// Anvil files keep the status of a chunk only inside its record: a pregeneration finishes the
/// chunks saved during their generation around those loaded before, to what they are when they
/// are generated at once, and skips the finished ones.
#[test]
fn pregeneration_finishes_started_chunks_of_anvil_worlds() {
    const ANVIL: &str = "[storage]\nworld-format = \"anvil\"\n";
    let area = Area {
        center: (40, -40),
        radius: 4,
        shape: Shape::Square,
    };
    let positions: Vec<ChunkPos> = (-3..=3)
        .flat_map(|dx| (-3..=3).map(move |dz| ChunkPos::new(40 + dx, -40 + dz)))
        .collect();
    let (dir, mut server) = test_server("anvil", ANVIL);
    server.pregen_test_fingerprints(&[ChunkPos::new(40, -40)]);
    server.shutdown();
    let before = saved_statuses(&dir, area);
    let full = before.get("minecraft:full").copied().unwrap_or(0);
    let missing = before.get("missing").copied().unwrap_or(0);
    assert!(full > 0 && full + missing < area.total(), "{before:?}");

    let mut server = restart_test_server(&dir);
    let job = pregen::start(&mut server, Spec::new(WorldId(0), area), None).expect("starts");
    server.pregen_test_finish();
    assert_eq!(job.done.load(Ordering::Relaxed), area.total());
    assert_eq!(job.skipped.load(Ordering::Relaxed), full);
    let finished = server.pregen_test_fingerprints(&positions);
    server.shutdown();
    let after = saved_statuses(&dir, area);
    assert_eq!(
        after.get("minecraft:full"),
        Some(&area.total()),
        "{after:?}"
    );
    let _ = fs::remove_dir_all(&dir);

    let (dir, mut server) = test_server("anvil-normal", ANVIL);
    let generated = server.pregen_test_fingerprints(&positions);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(finished, generated);
}
