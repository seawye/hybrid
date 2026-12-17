//! The memory under the C library's `malloc`: an `sbrk` that grows the shared memory ahead of
//! what it hands out.
//!
//! WASI's C library takes memory for `malloc` with `sbrk`, which there grows the memory by just
//! the pages asked for, so `malloc` hands out memory grown a moment ago. With threads that
//! breaks under V8 (Node and Chromium): a thread that grows the shared memory sees the new size
//! at once, the others only once they handle the interrupt the grow sends them (at their next
//! function entry or loop check), and until then their bounds checks use the old size. A
//! thread that got such memory from `malloc` (it carved the top another thread had just
//! extended) trapped with "memory access out of bounds" on its first write.
//!
//! This `sbrk` replaces the C library's (the linker takes the first definition) and keeps the
//! memory [`HEADROOM`] ahead of the break: when less than half of it is left, it grows the
//! memory to [`HEADROOM`] beyond the new break. So memory a grow adds is handed out only after
//! `malloc` has taken at least half the headroom more, long after every thread has caught up.
//! Only a single request larger than the headroom left gets memory grown in the same call; the
//! calling thread grew it and sees it. Pages nobody has written to cost no RAM (the engines
//! map them on first use), only address space within the 4 GiB the memory may reach anyway.

use core::arch::wasm32::{memory_grow, memory_size};
use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

/// The bytes of a WebAssembly page.
const PAGE: usize = 64 << 10;
/// How far the memory is grown ahead of what `malloc` has taken, in bytes.
const HEADROOM: usize = 32 << 20;
/// The end of what [`sbrk`] has handed out; 0 until its first call, which starts at the end of
/// the memory (the C library's `malloc` first uses the heap of the initial memory).
static BREAK: AtomicUsize = AtomicUsize::new(0);

/// Moves the break by `increment` bytes and returns its old place; `(void*)-1` if the memory
/// cannot grow that far or `increment` is negative (the memory never shrinks). The caller
/// (`malloc`) sets `errno` itself when it fails.
#[unsafe(no_mangle)]
extern "C" fn sbrk(increment: isize) -> *mut c_void {
    let failed = ptr::without_provenance_mut(usize::MAX);
    let Ok(increment) = usize::try_from(increment) else {
        return failed;
    };
    let mut old = BREAK.load(Ordering::Relaxed);
    loop {
        let start = match old {
            0 => match memory_size(0).checked_mul(PAGE) {
                Some(end) => end,
                None => return failed,
            },
            old => old,
        };
        let Some(end) = start.checked_add(increment) else {
            return failed;
        };
        if !reserve(end) {
            return failed;
        }
        match BREAK.compare_exchange_weak(old, end, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return ptr::with_exposed_provenance_mut(start),
            Err(now) => old = now,
        }
    }
}

/// Makes the memory reach `end` and, if it can, [`HEADROOM`] beyond: grows it when less than
/// half of the headroom is left.
fn reserve(end: usize) -> bool {
    let need = end.div_ceil(PAGE);
    let ahead = HEADROOM / PAGE;
    need + ahead / 2 <= memory_size(0) || grow_to(need + ahead) || grow_to(need)
}

/// Grows the memory to `pages` pages unless it has them.
fn grow_to(pages: usize) -> bool {
    let have = memory_size(0);
    pages <= have || memory_grow(0, pages - have) != usize::MAX
}
