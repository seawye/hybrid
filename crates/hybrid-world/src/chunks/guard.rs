//! Chunk steps that fail: a panicking step must not leave its chunks busy for ever (#607).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};

use hybrid_base::ChunkPos;
use std::sync::Arc;

use hybrid_chunk::slots::{ChunkGenerator, ChunkStatus, Neighbours, ProtoChunk};

impl super::Chunks {
    /// Whether the world's generator failed for good ([`ChunkGenerator::failed`]): chunks that
    /// need generating wait.
    pub fn generator_failed(&self) -> bool {
        self.slots.generator.failed()
    }
}

/// Runs a step of chunk `pos` towards `status`. If it panics, the error is logged with the
/// chunk and the job goes on as if the step had changed nothing: the chunks a step works on
/// change only when it ends (the generator puts its results back last), so the chunk keeps
/// what it had and moves on to full instead of waiting for ever, also after every restart.
pub(super) fn run(pos: ChunkPos, status: ChunkStatus, step: impl FnOnce()) {
    if let Err(payload) = catch_unwind(AssertUnwindSafe(step)) {
        let message = message(payload.as_ref());
        log::error!(
            "Step {status:?} of chunk {}, {} failed; the chunk goes on without it: {message}",
            pos.x,
            pos.z
        );
    }
}

fn message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_owned())
}

/// Decodes a stored record of chunk `pos`: a panic becomes an error, so the load completes
/// (as an unreadable record) instead of staying open for ever.
pub(super) fn decode<T>(
    pos: ChunkPos,
    decode: impl FnOnce() -> std::io::Result<T>,
) -> std::io::Result<T> {
    catch_unwind(AssertUnwindSafe(decode)).unwrap_or_else(|payload| {
        Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "decoding chunk {}, {} failed: {}",
                pos.x,
                pos.z,
                message(payload.as_ref())
            ),
        ))
    })
}

/// Whether the step to `next` is the generator's and the generator failed for good: the
/// step does not start and the chunk waits (#710). A step that ran while it failed is dropped
/// by the job ([`ChunkGenerator::failed`]).
pub(super) fn stopped(generator: &dyn ChunkGenerator, next: ChunkStatus) -> bool {
    !matches!(
        next,
        ChunkStatus::InitializeLight | ChunkStatus::Light | ChunkStatus::Spawn | ChunkStatus::Full
    ) && generator.failed()
}

/// Restores Java's floating point environment on the calling worker before a generation or
/// light job, in case a native library changed it (#291): logged once.
pub(super) fn ensure_fp_default() {
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if let Some(found) = hybrid_base::fpenv::ensure_default()
        && !LOGGED.swap(true, Ordering::Relaxed)
    {
        log::warn!(
            "A native library changed the floating point mode of a worker thread \
             (control register {found:#x}); restored it so world generation stays exact"
        );
    }
}

/// [`run`] of the generator's step `status` for the job of chunk `pos`.
pub(super) fn generate(
    generator: &dyn ChunkGenerator,
    pos: ChunkPos,
    status: ChunkStatus,
    targets: &mut [ProtoChunk],
    neighbours: &mut [Arc<ProtoChunk>],
) {
    run(pos, status, || {
        generator.generate(status, targets, &mut Neighbours::new(neighbours));
    });
}
