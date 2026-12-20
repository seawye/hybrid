//! Benchmarks for block state property access: the typed handles (`BlockState::get/set`)
//! against access by property name (`value_by_name`/`with_by_name`), over a spread of states.

use std::hint::black_box;

use microbench::{Bench, bench_group, bench_main};
use hybrid_base::Direction;
use hybrid_data::block::property::{FACING, POWER, POWERED, WATERLOGGED};
use hybrid_data::block::{BlockState, ids};

/// Every 7th state id up to the last valid one: blocks with and without the properties.
fn states() -> Vec<BlockState> {
    (0u16..)
        .step_by(7)
        .map(BlockState)
        .take_while(|s| s.is_valid())
        .collect()
}

fn block_props(c: &mut Bench) {
    let states = states();
    let wire = ids::REDSTONE_WIRE.default_state();
    let mut group = c.benchmark_group("block_props");
    group.bench_function("get_typed", |b| {
        b.iter(|| {
            let mut n = 0u32;
            for &s in &states {
                n += u32::from(s.get(FACING) == Some(Direction::North));
                n += u32::from(s.flag(POWERED));
            }
            black_box(n)
        });
    });
    group.bench_function("get_by_name", |b| {
        b.iter(|| {
            let mut n = 0u32;
            for &s in &states {
                n += u32::from(s.value_by_name("facing") == Some("north"));
                n += u32::from(s.value_by_name("powered") == Some("true"));
            }
            black_box(n)
        });
    });
    group.bench_function("set_typed", |b| {
        b.iter(|| {
            let mut n = 0u32;
            for &s in &states {
                n = n.wrapping_add(u32::from(s.set(WATERLOGGED, true).0));
            }
            black_box(n)
        });
    });
    group.bench_function("set_by_name", |b| {
        b.iter(|| {
            let mut n = 0u32;
            for &s in &states {
                let set = s.with_by_name("waterlogged", "true").unwrap_or(s);
                n = n.wrapping_add(u32::from(set.0));
            }
            black_box(n)
        });
    });
    group.bench_function("wire_power_typed", |b| {
        b.iter(|| {
            let mut s = wire;
            for p in 0..1024 {
                s = s.set(POWER, p & 15);
                black_box(s.get(POWER));
            }
            black_box(s)
        });
    });
    group.bench_function("wire_power_by_name", |b| {
        const VALUES: [&str; 16] = [
            "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15",
        ];
        b.iter(|| {
            let mut s = wire;
            for p in 0..1024 {
                s = s.with_by_name("power", VALUES[p & 15]).unwrap_or(s);
                black_box(s.value_by_name("power"));
            }
            black_box(s)
        });
    });
    group.finish();
}

bench_group!(benches, block_props);
bench_main!(benches);
