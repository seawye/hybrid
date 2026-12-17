//! Allocation patterns of the server's hot paths, with the allocator of the release builds
//! where it is built in (feature `release-allocator`: jemalloc on x86-64, mimalloc elsewhere;
//! else the system allocator): small objects made and freed (packets, events), a buffer grown
//! to 64 KiB (a chunk packet), a tree of 1 000 small strings (an NBT compound), and blocks
//! freed by another thread than the one that made them (tick thread to network thread).

use std::sync::mpsc;

use microbench::{Bench, bench_group, bench_main, black_box};

#[cfg(all(feature = "release-allocator", unix, target_arch = "x86_64"))]
#[global_allocator]
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

#[cfg(all(feature = "release-allocator", unix, not(target_arch = "x86_64")))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn alloc(c: &mut Bench) {
    let mut group = c.benchmark_group("alloc");
    group.bench_function("small_64b_x100", |b| {
        b.iter(|| {
            for i in 0..100u8 {
                black_box(Box::new([i; 64]));
            }
        });
    });
    group.bench_function("vec_grow_64k", |b| {
        b.iter(|| {
            let mut v = Vec::new();
            for i in 0..64 * 1024 {
                v.push(u8::try_from(i & 0xff).unwrap_or(0));
            }
            v
        });
    });
    group.bench_function("strings_1000", |b| {
        b.iter(|| {
            (0..1000)
                .map(|i| format!("minecraft:key_{i}"))
                .collect::<Vec<String>>()
        });
    });
    let (tx, rx) = mpsc::sync_channel::<Vec<Vec<u8>>>(4);
    let freer = std::thread::spawn(move || while rx.recv().is_ok() {});
    group.bench_function("cross_thread_free_100x256b", |b| {
        b.iter(|| {
            let blocks: Vec<Vec<u8>> = (0..100).map(|_| vec![1u8; 256]).collect();
            tx.send(blocks).unwrap();
        });
    });
    drop(tx);
    freer.join().unwrap();
    group.finish();
}

bench_group!(benches, alloc);
bench_main!(benches);
