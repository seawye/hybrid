//! Collision candidate scans; all setup is outside the measured loop.
use hybrid_base::Aabb;
use microbench::{Bench, bench_group, bench_main, black_box};

fn collisions(bench: &mut Bench) {
    let query = Aabb::new(0.0, 0.0, 0.0, 1.0, 2.0, 1.0);
    for (name, spread) in [("nearby", 2.0), ("sparse", 32.0), ("overlap", 0.25)] {
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut coordinate = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            f64::from(u32::try_from(state & 0xffff).unwrap_or_default()) / 65536.0 * spread
                - spread / 2.0
        };
        let candidates: Vec<_> = (0..4096)
            .map(|_| query.offset(coordinate(), coordinate(), coordinate()))
            .collect();
        bench.bench_function(format!("aabb/{name}/4096"), |b| {
            b.iter(|| {
                let query = black_box(&query);
                let hits = black_box(&candidates)
                    .iter()
                    .filter(|candidate| query.intersects(candidate))
                    .count();
                black_box(hits)
            });
        });
    }
}

bench_group!(benches, collisions);
bench_main!(benches);
