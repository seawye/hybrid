//! The allocator of the WASI build: per-thread caches of small blocks in front of the C
//! library's `malloc`.
//!
//! WASI's C library allocates with dlmalloc behind one lock for all threads. In the browser a
//! thread that finds it taken sleeps on the shared memory, so with several busy threads most
//! of the time goes to the lock (eight threads that allocate a lot: a tenth of the speed of
//! one each). mimalloc assumes one thread on WASI (no locks of its own, no thread end), so it
//! is no choice there. Here each thread keeps freed blocks of up to [`MAX`] bytes in lists per
//! size class and serves the next blocks of that class from them without a lock. A thread
//! that frees more than it allocates (a block made by one thread and dropped by another) hands
//! the surplus in batches to a list per class all threads share; a thread that runs out takes
//! a whole batch from there before it asks `malloc`. Larger blocks and over-aligned ones go to
//! `malloc` straight away.
//!
//! WebAssembly memory never shrinks, so what the caches keep is only lost to the other sizes
//! and threads: each thread keeps at most [`THREAD_MAX`] bytes, the shared lists
//! [`SHARED_MAX`]. [`release_thread_memory`] hands a thread's blocks back to `malloc`,
//! [`release_memory`] also the shared lists; the server calls them after bursts of work. When a
//! thread ends, its blocks go back too (a destructor of a thread key: std runs no destructors
//! of thread locals on WebAssembly).
//!
//! What the server has allocated ([`allocated`]) is counted where blocks come from and go back
//! to the C library, not on the cached paths, which only touch the thread's own lists. Each
//! thread adds up its changes and passes them on to the shared count once they reach
//! [`COUNT_BATCH`] bytes, so threads that call `malloc` a lot do not also contend for the count.
//!
//! The rule that keeps blocks interchangeable: a block whose layout falls into a class (size
//! up to [`MAX`], alignment up to [`ALIGN`]) always comes from `malloc` with at least the full
//! size of that class, through every way in (`alloc`, `alloc_zeroed`, `realloc`), and goes
//! back into that class's lists by the size of its layout.

use core::cell::{Cell, UnsafeCell};
use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicIsize, AtomicU32, AtomicUsize, Ordering};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::{Mutex, PoisonError};

unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
    safe fn pthread_key_create(
        key: &mut u32,
        destructor: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> i32;
    fn pthread_setspecific(key: u32, value: *const c_void) -> i32;
}

/// The alignment of every `malloc` block (C's `max_align_t` on wasm32).
const ALIGN: usize = 16;
/// The largest block size the caches keep.
pub const MAX: usize = 4 << 10;
/// Classes in steps of 16 bytes up to this size, then eight per doubling (at most 1/8 more
/// than asked for: page-sized buffers such as light arrays fall on a class exactly).
const FINE: usize = 512;
const FINE_CLASSES: usize = FINE / ALIGN;
/// The number of size classes: 32 fine ones, eight per doubling from 512 B to [`MAX`].
const CLASSES: usize = FINE_CLASSES + 8 * (MAX.trailing_zeros() - FINE.trailing_zeros()) as usize;
/// What one thread's lists may hold at most, in bytes.
pub const THREAD_MAX: usize = 128 << 10;
/// What the shared lists may hold at most, in bytes.
pub const SHARED_MAX: usize = 1 << 20;

/// The class of a block of `size` bytes (1 to [`MAX`]).
#[inline]
fn class(size: usize) -> usize {
    if size <= FINE {
        (size.max(1) - 1) / ALIGN
    } else {
        let log = (usize::BITS - 1 - (size - 1).leading_zeros()) as usize;
        let step = log - 3;
        FINE_CLASSES + (log - FINE.trailing_zeros() as usize) * 8 + (size - 1) / (1 << step) - 8
    }
}

/// The size of the blocks of class `class`.
#[inline]
fn class_size(class: usize) -> usize {
    if class < FINE_CLASSES {
        (class + 1) * ALIGN
    } else {
        let j = class - FINE_CLASSES;
        let log = FINE.trailing_zeros() as usize + j / 8;
        (9 + j % 8) << (log - 3)
    }
}

/// How many blocks of a class a thread keeps before it hands half of them on.
#[inline]
fn limit(class: usize) -> usize {
    ((32 << 10) / class_size(class)).clamp(4, 64)
}

/// The blocks a batch of a class has: half the thread's [`limit`].
#[inline]
fn batch(class: usize) -> usize {
    limit(class) / 2
}

/// A free block: the next one in its list, and in the first block of a shared batch the next
/// batch.
struct Free {
    next: *mut Free,
    next_batch: *mut Free,
}

/// Free `malloc` blocks of one class, linked through their first words. The list owns them.
struct List {
    head: *mut Free,
    len: usize,
}

impl Default for List {
    fn default() -> List {
        List {
            head: ptr::null_mut(),
            len: 0,
        }
    }
}

impl List {
    /// Takes a block off the list.
    #[inline]
    fn pop(&mut self) -> Option<*mut u8> {
        let head = self.head;
        if head.is_null() {
            return None;
        }
        // SAFETY: a listed block is a free block the list owns.
        self.head = unsafe { (*head).next };
        self.len -= 1;
        Some(head.cast())
    }

    /// Lists `block`.
    ///
    /// # Safety
    ///
    /// `block` is a free `malloc` block of at least 16 bytes that nothing else uses.
    #[inline]
    unsafe fn push(&mut self, block: *mut u8) {
        #[expect(
            clippy::cast_ptr_alignment,
            reason = "`malloc` blocks are aligned to `ALIGN`"
        )]
        let block = block.cast::<Free>();
        let free = Free {
            next: self.head,
            next_batch: ptr::null_mut(),
        };
        // SAFETY: the caller's contract: the block is writable, aligned and large enough.
        unsafe { block.write(free) };
        self.head = block;
        self.len += 1;
    }

    /// Takes the first `take` blocks (at most all) off as a list of their own.
    fn split(&mut self, take: usize) -> List {
        let take = take.min(self.len);
        if take == 0 {
            return List::default();
        }
        let head = self.head;
        let mut last = head;
        // SAFETY: the list has at least `take` blocks, all its own.
        unsafe {
            for _ in 1..take {
                last = (*last).next;
            }
            self.head = (*last).next;
            (*last).next = ptr::null_mut();
        }
        self.len -= take;
        List { head, len: take }
    }

    /// Returns the blocks, each `size` bytes, to `free`.
    fn free_all(self, size: usize) {
        unheld(self.len * size);
        let mut block = self.head;
        while !block.is_null() {
            // SAFETY: the list's own free `malloc` blocks; it is used up here.
            unsafe {
                let next = (*block).next;
                free(block.cast());
                block = next;
            }
        }
    }
}

/// The batches of one class all threads share, each [`batch`] blocks long, linked through
/// their first blocks.
#[derive(Default)]
struct Batches(*mut Free);

// SAFETY: the blocks belong to no thread while they are in the shared lists; the lock hands
// them to one.
unsafe impl Send for Batches {}

impl Batches {
    /// Adds a batch (an empty list adds nothing).
    #[expect(
        clippy::needless_pass_by_value,
        reason = "the batches take the list's blocks over"
    )]
    fn push(&mut self, batch: List) {
        let head = batch.head;
        if !head.is_null() {
            // SAFETY: the first block of a list; the batches own its blocks from now on.
            unsafe { (*head).next_batch = self.0 };
            self.0 = head;
        }
    }

    /// Takes a batch of `len` blocks.
    fn pop(&mut self, len: usize) -> Option<List> {
        let head = self.0;
        if head.is_null() {
            return None;
        }
        // SAFETY: the first block of a batch these batches own.
        self.0 = unsafe { (*head).next_batch };
        Some(List { head, len })
    }
}

static SHARED: [Mutex<Batches>; CLASSES] =
    [const { Mutex::new(Batches(ptr::null_mut())) }; CLASSES];
/// What the shared lists hold, in bytes.
static SHARED_BYTES: AtomicUsize = AtomicUsize::new(0);
/// What the allocator holds from the C library, in bytes, but for what the threads have not
/// passed on yet ([`PENDING`]): blocks of a class count with the class size, others with the
/// size of their layout.
static HELD: AtomicIsize = AtomicIsize::new(0);
/// How far a thread's count may run ahead of [`HELD`], in bytes.
pub const COUNT_BATCH: usize = 64 << 10;

thread_local! {
    /// The calling thread's change of [`HELD`] not passed on yet.
    static PENDING: Cell<isize> = const { Cell::new(0) };
}

/// Counts `delta` bytes taken from (positive) or given back to the C library.
#[inline]
#[expect(
    clippy::cast_possible_wrap,
    reason = "a block is never larger than `isize::MAX` bytes"
)]
fn count(delta: usize, taken: bool) {
    let delta = if taken {
        delta as isize
    } else {
        -(delta as isize)
    };
    PENDING.with(|pending| {
        let sum = pending.get() + delta;
        if sum.unsigned_abs() < COUNT_BATCH {
            pending.set(sum);
        } else {
            pending.set(0);
            HELD.fetch_add(sum, Ordering::Relaxed);
        }
    });
}

/// Passes the calling thread's count on to [`HELD`].
fn count_flush() {
    let sum = PENDING.with(|pending| pending.replace(0));
    HELD.fetch_add(sum, Ordering::Relaxed);
}

/// Counts `bytes` more taken from the C library.
#[inline]
fn held(bytes: usize) {
    count(bytes, true);
}

/// Counts `bytes` given back to the C library.
#[inline]
fn unheld(bytes: usize) {
    count(bytes, false);
}

/// Counts `bytes` taken if `block` is one (not null), and returns it.
#[inline]
fn held_if(block: *mut u8, bytes: usize) -> *mut u8 {
    if !block.is_null() {
        held(bytes);
    }
    block
}

/// The bytes the program has allocated through [`ThreadCache`] and not freed: what it holds
/// from the C library less the shared lists. The threads' own lists (at most [`THREAD_MAX`]
/// each) count as allocated, and each thread's count may be up to [`COUNT_BATCH`] off; blocks
/// the C library hands out itself (thread stacks) do not count. 0 when [`ThreadCache`] is not
/// the global allocator.
pub fn allocated() -> usize {
    usize::try_from(HELD.load(Ordering::Relaxed))
        .unwrap_or(0)
        .saturating_sub(SHARED_BYTES.load(Ordering::Relaxed))
}

/// A thread's caches are not set up yet, set up, or ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    New,
    On,
    Off,
}

/// One thread's lists.
struct Cache {
    state: State,
    bytes: usize,
    lists: [List; CLASSES],
}

thread_local! {
    static CACHE: UnsafeCell<Cache> = const {
        UnsafeCell::new(Cache {
            state: State::New,
            bytes: 0,
            lists: [const { List { head: ptr::null_mut(), len: 0 } }; CLASSES],
        })
    };
}

/// Runs `f` on the calling thread's caches.
#[inline]
fn with_cache<R>(f: impl FnOnce(&mut Cache) -> R) -> R {
    // SAFETY: only this thread reaches its caches, and nothing `f` runs calls back into the
    // allocator (the C library's `malloc` and `free`, the thread key and the shared lists' locks
    // allocate nothing).
    CACHE.with(|cache| f(unsafe { &mut *cache.get() }))
}

impl Cache {
    /// A block of `class`: from the thread's list, else [`Cache::refill`].
    #[inline]
    fn alloc(&mut self, class: usize) -> *mut u8 {
        match self.lists[class].pop() {
            Some(block) => {
                self.bytes -= class_size(class);
                block
            }
            None => self.refill(class),
        }
    }

    /// Serves a block of `class` when the thread's list is empty: a batch from the shared list,
    /// else `malloc` (of the full class size, the module's rule).
    #[cold]
    fn refill(&mut self, class: usize) -> *mut u8 {
        if self.start() {
            let batch = SHARED[class]
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop(batch(class));
            if let Some(mut list) = batch {
                SHARED_BYTES.fetch_sub(list.len * class_size(class), Ordering::Relaxed);
                let block = list.pop();
                self.bytes += list.len * class_size(class);
                self.lists[class] = list;
                if let Some(block) = block {
                    return block;
                }
            }
        }
        let size = class_size(class);
        // SAFETY: `malloc` takes any size.
        held_if(unsafe { malloc(size).cast() }, size)
    }

    /// Keeps a freed block of `class`, or frees it on a thread without caches.
    ///
    /// # Safety
    ///
    /// `block` is a free `malloc` block of `class` (the module's rule) that nothing else uses.
    #[inline]
    unsafe fn dealloc(&mut self, block: *mut u8, class: usize) {
        if !self.start() {
            unheld(class_size(class));
            // SAFETY: the caller's contract.
            return unsafe { free(block.cast()) };
        }
        // SAFETY: the caller's contract; blocks of a class have at least 16 bytes.
        unsafe { self.lists[class].push(block) };
        self.bytes += class_size(class);
        if self.lists[class].len > limit(class) || self.bytes > THREAD_MAX {
            self.overflow(class);
        }
    }

    /// Hands a batch of `class` on: to the shared list if it has room, else to `free`. With
    /// fewer listed blocks than a batch (the thread is over [`THREAD_MAX`]), they go to `free`.
    #[cold]
    fn overflow(&mut self, class: usize) {
        let blocks = batch(class);
        let bytes = blocks * class_size(class);
        let room = self.lists[class].len >= blocks
            && SHARED_BYTES
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |held| {
                    (held + bytes <= SHARED_MAX).then_some(held + bytes)
                })
                .is_ok();
        let list = self.lists[class].split(blocks);
        self.bytes -= list.len * class_size(class);
        if room {
            SHARED[class]
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(list);
        } else {
            list.free_all(class_size(class));
        }
    }

    /// Returns all of the thread's blocks to `free`.
    fn flush(&mut self) {
        for (class, list) in self.lists.iter_mut().enumerate() {
            core::mem::take(list).free_all(class_size(class));
        }
        self.bytes = 0;
    }

    /// Whether the thread keeps blocks; sets that up on its first call ([`Cache::set_up`]).
    #[inline]
    fn start(&mut self) -> bool {
        self.state == State::On || self.set_up()
    }

    /// Sets up the thread's caches: registers the thread key whose destructor returns them. A
    /// thread whose key cannot be set, or that has ended, keeps nothing.
    #[cold]
    fn set_up(&mut self) -> bool {
        if self.state == State::Off {
            return false;
        }
        let Some(key) = thread_key() else {
            return false;
        };
        // SAFETY: a key `pthread_key_create` made; a non-null value makes its destructor run
        // when the thread ends.
        if unsafe { pthread_setspecific(key, ptr::dangling()) } != 0 {
            return false;
        }
        self.state = State::On;
        true
    }
}

/// The thread key whose destructor returns a thread's blocks when it ends, made by the first
/// thread that asks; `None` while another thread makes it (the caller tries again with its
/// next block) or if it cannot be made.
fn thread_key() -> Option<u32> {
    /// [`KEY`] is not made yet (0), being made (1), made (2), or could not be made (3).
    static STATE: AtomicU32 = AtomicU32::new(0);
    static KEY: AtomicU32 = AtomicU32::new(0);
    match STATE.compare_exchange(0, 1, Ordering::Acquire, Ordering::Acquire) {
        Ok(_) => {
            let mut key = 0;
            if pthread_key_create(&mut key, Some(thread_end)) != 0 {
                STATE.store(3, Ordering::Release);
                return None;
            }
            KEY.store(key, Ordering::Relaxed);
            STATE.store(2, Ordering::Release);
            Some(key)
        }
        Err(2) => Some(KEY.load(Ordering::Relaxed)),
        Err(_) => None,
    }
}

/// The thread key's destructor: the ending thread returns its blocks and keeps no more.
extern "C" fn thread_end(_: *mut c_void) {
    with_cache(|cache| {
        cache.flush();
        cache.state = State::Off;
    });
    count_flush();
}

/// The class of the blocks of `layout`, if the caches keep them.
#[inline]
fn cached(layout: Layout) -> Option<usize> {
    (layout.align() <= ALIGN && layout.size() <= MAX).then(|| class(layout.size()))
}

/// The global allocator of the WASI build (see the module).
#[derive(Debug)]
pub struct ThreadCache;

// SAFETY: blocks come from the C library's `malloc` and `realloc` (`System` uses them too) and
// go back to `free`; a kept block is handed out only for a layout of its class, which the
// module's rule makes it large enough for.
unsafe impl GlobalAlloc for ThreadCache {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        match cached(layout) {
            Some(class) => with_cache(|cache| cache.alloc(class)),
            // SAFETY: the caller's contract.
            None => held_if(unsafe { System.alloc(layout) }, layout.size()),
        }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let Some(class) = cached(layout) else {
            // SAFETY: the caller's contract.
            return held_if(unsafe { System.alloc_zeroed(layout) }, layout.size());
        };
        let block = with_cache(|cache| cache.alloc(class));
        if !block.is_null() {
            // SAFETY: a block of `class` has at least `layout.size()` bytes.
            unsafe { block.write_bytes(0, layout.size()) };
        }
        block
    }

    #[inline]
    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        let Some(class) = cached(layout) else {
            unheld(layout.size());
            // SAFETY: the caller's contract.
            return unsafe { System.dealloc(block, layout) };
        };
        // SAFETY: the caller's contract: a block of `layout`, so one of `class`.
        with_cache(|cache| unsafe { cache.dealloc(block, class) });
    }

    #[inline]
    unsafe fn realloc(&self, block: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if layout.align() > ALIGN {
            // SAFETY: the caller's contract.
            let new = unsafe { System.realloc(block, layout, new_size) };
            if !new.is_null() {
                unheld(layout.size());
                held(new_size);
            }
            return new;
        }
        let old = if layout.size() <= MAX {
            class_size(class(layout.size()))
        } else {
            layout.size()
        };
        let size = if new_size <= MAX {
            if layout.size() <= MAX && class(layout.size()) == class(new_size) {
                return block;
            }
            class_size(class(new_size))
        } else {
            new_size
        };
        // SAFETY: every block of this alignment is a `malloc` block (the module's rule).
        let new: *mut u8 = unsafe { realloc(block.cast(), size).cast() };
        if !new.is_null() {
            unheld(old);
            held(size);
        }
        new
    }
}

/// Returns the calling thread's blocks and those of the shared lists to `free`, where they
/// serve every size again.
pub fn release_memory() {
    release_thread_memory();
    for (class, shared) in SHARED.iter().enumerate() {
        let mut batches =
            core::mem::take(&mut *shared.lock().unwrap_or_else(PoisonError::into_inner));
        while let Some(list) = batches.pop(batch(class)) {
            SHARED_BYTES.fetch_sub(list.len * class_size(class), Ordering::Relaxed);
            list.free_all(class_size(class));
        }
    }
}

/// Returns the calling thread's blocks to `free`.
pub fn release_thread_memory() {
    with_cache(Cache::flush);
}
