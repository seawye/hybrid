//! The platform facades against the calls they stand for: the same time per call (the
//! facades bind to the native backend at compile time).

use hybrid_platform::{fs, limits, thread, time};
use microbench::{Bench, bench_group, bench_main, black_box};

fn clocks(c: &mut Bench) {
    c.bench_function("time_now", |b| b.iter(|| black_box(time::now())));
    c.bench_function("std_instant_now", |b| {
        b.iter(|| black_box(std::time::Instant::now()));
    });
    c.bench_function("time_wall", |b| b.iter(|| black_box(time::wall())));
    c.bench_function("std_system_time_now", |b| {
        b.iter(|| black_box(std::time::SystemTime::now()));
    });
    let start = time::now();
    c.bench_function("instant_elapsed", |b| b.iter(|| black_box(start.elapsed())));
}

fn process(c: &mut Bench) {
    c.bench_function("limits_process_cpu", |b| {
        b.iter(|| black_box(limits::process_cpu()));
    });
    c.bench_function("thread_cores", |b| b.iter(|| black_box(thread::cores())));
    c.bench_function("std_available_parallelism", |b| {
        b.iter(|| black_box(std::thread::available_parallelism().ok()));
    });
}

fn files(c: &mut Bench) {
    let path = std::env::temp_dir().join(format!("hybrid-facades-{}", std::process::id()));
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .expect("a temporary file");
    let sector = [7u8; 4096];
    fs::write_all_at(&file, &sector, 0).expect("write the sector");
    let mut buf = [0u8; 4096];
    c.bench_function("fs_read_exact_at", |b| {
        b.iter(|| fs::read_exact_at(&file, black_box(&mut buf), black_box(0)));
    });
    #[cfg(unix)]
    c.bench_function("std_read_exact_at", |b| {
        b.iter(|| {
            std::os::unix::fs::FileExt::read_exact_at(&file, black_box(&mut buf), black_box(0))
        });
    });
    c.bench_function("fs_write_all_at", |b| {
        b.iter(|| fs::write_all_at(&file, black_box(&sector), black_box(0)));
    });
    #[cfg(unix)]
    c.bench_function("std_write_all_at", |b| {
        b.iter(|| {
            std::os::unix::fs::FileExt::write_all_at(&file, black_box(&sector), black_box(0))
        });
    });
    drop(file);
    let _ = std::fs::remove_file(&path);
}

bench_group!(benches, clocks, process, files);
bench_main!(benches);
