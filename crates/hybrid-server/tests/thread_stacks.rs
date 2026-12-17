//! Every thread that runs plugin code has the server's fixed stack, on every system: a plugin
//! generator that recurses deeply runs in parallel on all compute and plugin compute threads
//! (where a JVM's entry also touches a fixed zone below the stack pointer on Windows) and on
//! a thread of `hybrid_platform::thread::named`, without overflowing.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test: a failed step fails it"
)]

use std::hint::black_box;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use hybrid_server::compute::{Compute, ComputePool};

/// Frames of at least 4 KiB each: 1024 of them take 4 MiB or more, twice the 2 MiB of a plain
/// Rust thread (and four times the 1 MiB of a Windows main thread).
const DEPTH: usize = 1024;

/// A generator step that recurses `depth` frames deep, each with a 4 KiB local.
#[inline(never)]
fn generate(depth: usize) -> u64 {
    let column = black_box([u8::try_from(depth % 251).unwrap(); 4096]);
    if depth == 0 {
        return u64::from(column[0]);
    }
    generate(depth - 1) + u64::from(black_box(&column)[depth % 4096])
}

#[test]
fn deep_plugin_generators_run_in_parallel_on_every_pool_thread() {
    let compute = Compute::new(Arc::new(ComputePool::new(4).unwrap()));
    let (tx, rx) = mpsc::channel();
    let jobs = 32;
    for i in 0..jobs {
        let tx = tx.clone();
        let job = move || tx.send(generate(DEPTH)).unwrap();
        if i % 2 == 0 {
            compute.spawn_plugin(0, job);
        } else {
            compute.spawn_background(0, job);
        }
    }
    let results: Vec<u64> = (0..jobs)
        .map(|_| rx.recv_timeout(Duration::from_secs(120)).unwrap())
        .collect();
    assert!(results.iter().all(|&r| r == results[0]));
}

#[test]
fn named_threads_have_the_fixed_stack() {
    let threads: Vec<_> = (0..8)
        .map(|i| {
            hybrid_platform::thread::named(format!("deep {i}"))
                .spawn(|| generate(DEPTH))
                .unwrap()
        })
        .collect();
    let results: Vec<u64> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    assert!(results.iter().all(|&r| r == results[0]));
}
