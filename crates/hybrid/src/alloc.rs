//! The global allocator of the release builds and its memory release hooks.
//!
//! The static (musl) builds and the glibc builds for plugins (hybrid-gnu, feature
//! `release-allocator`) bring their own allocator (`build.rs` sets `alloc`): musl's is slow
//! with many threads, and glibc's keeps more freed memory. jemalloc on x86-64: against
//! mimalloc, the same or more ticks and chunks per second with 15-35 MiB less RSS with players
//! online (#591); mimalloc on other architectures, where jemalloc's page size is fixed at build
//! time and would not start on kernels with 16 or 64 KiB pages. Other builds use the system
//! allocator.

#[cfg(alloc = "mimalloc")]
#[global_allocator]
static GLOBAL: Allocator = Allocator;

#[cfg(alloc = "jemalloc")]
#[global_allocator]
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

/// jemalloc's options for this server; `_RJEM_MALLOC_CONF` still overrides them. A background
/// thread returns freed pages after about 1 s instead of the allocating threads after 10 s,
/// and skips the "muzzy" stage, so RSS follows the live data (#591: 8 MiB less at idle than
/// jemalloc's defaults, ticks and chunk generation as fast as with mimalloc).
#[cfg(alloc = "jemalloc")]
const JEMALLOC_OPTIONS: &core::ffi::CStr =
    c"background_thread:true,dirty_decay_ms:1000,muzzy_decay_ms:0";

/// [`JEMALLOC_OPTIONS`] below the tiny memory tier's limit
/// ([`hybrid_server::budget::TINY_MEMORY`]): one arena instead of four per CPU the process
/// may run on, and thread caches of fewer and only small blocks. A few MiB less metadata,
/// fragmentation and cached blocks, which a server that small cannot spare; its one or two
/// cores seldom allocate at the same time.
#[cfg(all(target_os = "linux", alloc = "jemalloc"))]
const JEMALLOC_TINY_OPTIONS: &core::ffi::CStr = c"background_thread:true,dirty_decay_ms:1000,\
muzzy_decay_ms:0,narenas:1,tcache_max:4096,tcache_nslots_small_max:32,tcache_nslots_large:4";

/// The options jemalloc reads when it starts (its `malloc_conf`): [`JEMALLOC_OPTIONS`], or
/// [`JEMALLOC_TINY_OPTIONS`] as [`JEMALLOC_TIER`] chooses before.
#[cfg(alloc = "jemalloc")]
#[unsafe(export_name = "_rjem_malloc_conf")]
static JEMALLOC_CONF: core::sync::atomic::AtomicPtr<core::ffi::c_char> =
    core::sync::atomic::AtomicPtr::new(JEMALLOC_OPTIONS.as_ptr().cast_mut());

/// Chooses jemalloc's options for the memory limit before jemalloc starts (its own constructor
/// runs after the numbered ones): the limit `performance.budget.memory` sets through its
/// environment variable, else the cgroup's. A limit only the configuration file sets keeps
/// [`JEMALLOC_OPTIONS`]. Where `performance.memory.huge-pages` turns transparent huge pages off
/// (`off`, or `auto` below [`hybrid_server::budget::HUGE_PAGES_MIN_MEMORY`] on a system that
/// backs all memory with them), they go off here already, so not even the start's memory is
/// filled up to them.
#[cfg(all(target_os = "linux", alloc = "jemalloc"))]
#[used]
#[unsafe(link_section = ".init_array.00100")]
static JEMALLOC_TIER: extern "C" fn() = {
    extern "C" fn choose() {
        let limit = early_limit::memory_limit();
        if limit.is_some_and(|l| l < hybrid_server::budget::TINY_MEMORY) {
            JEMALLOC_CONF.store(
                JEMALLOC_TINY_OPTIONS.as_ptr().cast_mut(),
                core::sync::atomic::Ordering::Relaxed,
            );
        }
        let huge_pages_off = match early_limit::huge_pages_env() {
            Some(b"off") => true,
            None | Some(b"auto" | b"default" | b"") => {
                limit.is_some_and(|l| l < hybrid_server::budget::HUGE_PAGES_MIN_MEMORY)
                    && early_limit::system_huge_pages_always()
            }
            Some(_) => false,
        };
        if huge_pages_off {
            hybrid_server::budget::huge_pages_off_at_start();
        }
    }
    choose
};

/// The memory limit as the server's budget detects it, read before the allocator starts:
/// nothing here allocates.
#[cfg(all(target_os = "linux", alloc = "jemalloc"))]
mod early_limit {
    use core::ffi::CStr;

    /// `performance.budget.memory` from its environment variable if set and not 0, else the
    /// smallest `memory.max` or `memory.high` along the cgroup v2 path, else cgroup v1's limit.
    pub(super) fn memory_limit() -> Option<u64> {
        // SAFETY: reads the environment before any thread could change it; the result is a
        // NUL-terminated string or null.
        let var = unsafe { libc::getenv(c"HYBRID_PERFORMANCE__BUDGET__MEMORY".as_ptr()) };
        if !var.is_null() {
            // SAFETY: a non-null result of `getenv` is a NUL-terminated string.
            let mib = number(unsafe { CStr::from_ptr(var) }.to_bytes());
            if let Some(mib) = mib.filter(|&mib| mib > 0) {
                return Some(mib << 20);
            }
        }
        cgroup_v2().or_else(|| {
            let mut buf = [0u8; 32];
            let len = read(c"/sys/fs/cgroup/memory/memory.limit_in_bytes", &mut buf)?;
            // v1 reports "no limit" as a huge number.
            number(&buf[..len]).filter(|&limit| limit < 1 << 60)
        })
    }

    /// `performance.memory.huge-pages` from its environment variable, trimmed and in lower
    /// case (at most 8 bytes, longer values are not valid ones); the configuration file is read
    /// later.
    pub(super) fn huge_pages_env() -> Option<&'static [u8]> {
        // SAFETY: as in `memory_limit`.
        let var = unsafe { libc::getenv(c"HYBRID_PERFORMANCE__MEMORY__HUGE_PAGES".as_ptr()) };
        if var.is_null() {
            return None;
        }
        // SAFETY: a non-null result of `getenv` is a NUL-terminated string.
        let value = unsafe { CStr::from_ptr(var) }.to_bytes().trim_ascii();
        Some(match value {
            v if v.eq_ignore_ascii_case(b"off") => b"off",
            v if v.eq_ignore_ascii_case(b"auto") => b"auto",
            v if v.eq_ignore_ascii_case(b"default") => b"default",
            b"" => b"",
            _ => b"other",
        })
    }

    /// Whether the system backs all anonymous memory with transparent huge pages.
    pub(super) fn system_huge_pages_always() -> bool {
        let mut mode = [0u8; 64];
        read(c"/sys/kernel/mm/transparent_hugepage/enabled", &mut mode)
            .is_some_and(|len| mode[..len].windows(8).any(|w| w == b"[always]"))
    }

    /// The smallest `memory.max` or `memory.high` from the process's cgroup up to the root.
    fn cgroup_v2() -> Option<u64> {
        const ROOT: &[u8] = b"/sys/fs/cgroup";
        let mut cgroups = [0u8; 4096];
        let len = read(c"/proc/self/cgroup", &mut cgroups)?;
        let path = cgroups[..len]
            .split(|&b| b == b'\n')
            .find_map(|line| line.strip_prefix(b"0::"))?;
        let mut dir = path;
        let mut smallest: Option<u64> = None;
        loop {
            for file in [b"/memory.max".as_slice(), b"/memory.high"] {
                let mut name = [0u8; 4096];
                let parts = [ROOT, dir, file];
                if parts.iter().map(|p| p.len()).sum::<usize>() >= name.len() {
                    return smallest;
                }
                let mut at = 0;
                for part in parts {
                    name[at..at + part.len()].copy_from_slice(part);
                    at += part.len();
                }
                let mut value = [0u8; 32];
                let limit = CStr::from_bytes_until_nul(&name)
                    .ok()
                    .and_then(|name| read(name, &mut value))
                    .and_then(|len| number(&value[..len]));
                if let Some(limit) = limit {
                    smallest = Some(smallest.map_or(limit, |s| s.min(limit)));
                }
            }
            match dir.iter().rposition(|&b| b == b'/') {
                Some(slash) if !dir.is_empty() && dir != b"/" => dir = &dir[..slash],
                _ => return smallest,
            }
        }
    }

    /// A decimal number with surrounding whitespace ("max" and other text: `None`).
    fn number(bytes: &[u8]) -> Option<u64> {
        core::str::from_utf8(bytes).ok()?.trim().parse().ok()
    }

    /// Reads up to `buf.len()` bytes of the file `path` into `buf`; the length read.
    fn read(path: &CStr, buf: &mut [u8]) -> Option<usize> {
        // SAFETY: `path` is NUL-terminated; the descriptor is closed below.
        let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
        if fd < 0 {
            return None;
        }
        let mut len = 0;
        while len < buf.len() {
            let rest = &mut buf[len..];
            // SAFETY: `rest` is writable for `rest.len()` bytes.
            let n = unsafe { libc::read(fd, rest.as_mut_ptr().cast(), rest.len()) };
            match usize::try_from(n) {
                Ok(n) if n > 0 => len += n,
                _ => break,
            }
        }
        // SAFETY: `fd` is the descriptor opened above, closed once.
        unsafe { libc::close(fd) };
        Some(len)
    }
}

/// Runs a jemalloc control command that takes and returns nothing.
#[cfg(alloc = "jemalloc")]
fn jemalloc_command(name: &core::ffi::CStr) {
    jemalloc_ctl::<u8>(name, None, None);
}

/// Runs the jemalloc control `name` whose value has the type `T`: reads it into `old` and
/// writes `new`, each if given. Whether jemalloc accepted it.
#[cfg(alloc = "jemalloc")]
fn jemalloc_ctl<T: Copy>(name: &core::ffi::CStr, old: Option<&mut T>, new: Option<T>) -> bool {
    let mut old_len = core::mem::size_of::<T>();
    let (old_ptr, old_len_ptr) = match old {
        Some(old) => (core::ptr::from_mut(old).cast(), &raw mut old_len),
        None => (core::ptr::null_mut(), core::ptr::null_mut()),
    };
    let mut new = new;
    let (new_ptr, new_len) = match new.as_mut() {
        Some(new) => (core::ptr::from_mut(new).cast(), core::mem::size_of::<T>()),
        None => (core::ptr::null_mut(), 0),
    };
    // SAFETY: `old` and `new`, when given, point to values of `T`, the size passed with them;
    // the caller names a control whose value has that type, so jemalloc reads and writes only
    // within them.
    unsafe {
        tikv_jemalloc_sys::mallctl(name.as_ptr(), old_ptr, old_len_ptr, new_ptr, new_len) == 0
    }
}

/// What jemalloc holds in its arenas (all arenas): the pages of live blocks (with the gaps in
/// partly used pages) and the freed pages it keeps for reuse (dirty and muzzy), which its
/// background thread returns about a second after they were freed. Readable without
/// jemalloc's statistics.
#[cfg(alloc = "jemalloc")]
pub(crate) fn memory() -> hybrid_server::budget::AllocatorMemory {
    let read = |name: &core::ffi::CStr| -> Option<usize> {
        let mut value = 0usize;
        let mut len = core::mem::size_of::<usize>();
        // SAFETY: `name` is a read-only `size_t` value, `value` a writable `size_t` of `len`
        // bytes.
        let failed = unsafe {
            tikv_jemalloc_sys::mallctl(
                name.as_ptr(),
                (&raw mut value).cast(),
                &raw mut len,
                core::ptr::null_mut(),
                0,
            )
        };
        (failed == 0).then_some(value)
    };
    let mut epoch = 1u64;
    // SAFETY: writing the `uint64_t` epoch refreshes the arena figures read below.
    unsafe {
        tikv_jemalloc_sys::mallctl(
            c"epoch".as_ptr(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            (&raw mut epoch).cast(),
            core::mem::size_of::<u64>(),
        );
    }
    let bytes = |pages: Option<usize>| -> Option<u64> {
        u64::try_from(pages? * read(c"arenas.page")?).ok()
    };
    let reserve = read(c"stats.arenas.4096.pdirty")
        .zip(read(c"stats.arenas.4096.pmuzzy"))
        .map(|(dirty, muzzy)| dirty + muzzy);
    hybrid_server::budget::AllocatorMemory {
        active: bytes(read(c"stats.arenas.4096.pactive")),
        reserve: bytes(reserve),
    }
}

/// mimalloc, with blocks of 128-512 KiB on pages of their own (#412).
///
/// mimalloc keeps blocks of 84-512 KiB on shared 4 MiB pages and hands a page back only once
/// all its blocks are free: a few long-lived buffers of that size kept whole pages resident
/// with freed buffers around them (about 12 MiB after a player walked). A block of more than
/// 512 KiB gets a page of its own, which goes back as soon as the block is freed, and only its
/// touched part is resident; so blocks from 128 KiB on are asked for at that size (below
/// 128 KiB this saved nothing more). With the purge delay below, a freed page is reused
/// before it goes back while such blocks come often (generating chunks), so they cost no
/// more than on a shared page.
#[cfg(alloc = "mimalloc")]
struct Allocator;

#[cfg(alloc = "mimalloc")]
impl Allocator {
    /// The smallest block that gets a page of its own.
    const OWN_PAGE_MIN: usize = 128 * 1024;
    /// The size a block with a page of its own is asked for: just above mimalloc's largest
    /// block on shared pages (`MI_LARGE_MAX_OBJ_SIZE`, 512 KiB on 64-bit).
    const OWN_PAGE: usize = 512 * 1024 + 1;

    #[inline]
    fn size(size: usize) -> usize {
        if (Self::OWN_PAGE_MIN..Self::OWN_PAGE).contains(&size) {
            Self::OWN_PAGE
        } else {
            size
        }
    }
}

#[cfg(alloc = "mimalloc")]
mod mi {
    use core::ffi::c_void;

    // Part of the mimalloc library the global allocator links.
    unsafe extern "C" {
        pub fn mi_malloc_aligned(size: usize, alignment: usize) -> *mut c_void;
        pub fn mi_realloc_aligned(p: *mut c_void, size: usize, alignment: usize) -> *mut c_void;
    }
}

// SAFETY: mimalloc's functions as `mimalloc::MiMalloc` calls them; a block is only asked for
// larger than the layout, and mimalloc frees and reallocates any of its blocks whatever size it
// was asked for.
#[cfg(alloc = "mimalloc")]
unsafe impl std::alloc::GlobalAlloc for Allocator {
    #[inline]
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        // SAFETY: see the impl.
        unsafe { mi::mi_malloc_aligned(Self::size(layout.size()), layout.align()).cast() }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        // At its own size: zeroing a reused page of its own would touch all of it.
        // SAFETY: see the impl.
        unsafe { std::alloc::GlobalAlloc::alloc_zeroed(&mimalloc::MiMalloc, layout) }
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        // SAFETY: see the impl.
        unsafe { std::alloc::GlobalAlloc::dealloc(&mimalloc::MiMalloc, ptr, layout) }
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new: usize) -> *mut u8 {
        // SAFETY: see the impl.
        unsafe { mi::mi_realloc_aligned(ptr.cast(), Self::size(new), layout.align()).cast() }
    }
}

/// mimalloc's defaults for this server, set before mimalloc reads its options (the program's
/// first constructors run before mimalloc's own); `MIMALLOC_<OPTION>` variables still win.
/// Committing arena memory only on use keeps transparent huge pages from filling and freed
/// memory from staying resident (#313: 20-60 MiB less RSS at idle and under load, #164).
/// Freed pages go back after 10 ms (mimalloc's default; 100 ms for arena pages) instead of at
/// once: the same RSS after load (the server's memory releases force it), and a page of its
/// own ([`Allocator`]) freed and asked for again soon after is not faulted in anew (#412).
#[cfg(all(target_os = "linux", alloc = "mimalloc"))]
#[used]
#[unsafe(link_section = ".init_array.00100")]
static MIMALLOC_DEFAULTS: extern "C" fn() = {
    extern "C" fn set() {
        unsafe extern "C" {
            fn mi_option_set_default(option: core::ffi::c_int, value: core::ffi::c_long);
        }
        // mimalloc's `mi_option_t`: arena_eager_commit and purge_delay.
        const ARENA_EAGER_COMMIT: core::ffi::c_int = 4;
        const PURGE_DELAY: core::ffi::c_int = 15;
        // SAFETY: only sets the default values of two options; allocates nothing.
        unsafe {
            mi_option_set_default(ARENA_EAGER_COMMIT, 0);
            mi_option_set_default(PURGE_DELAY, 10);
        }
    }
    set
};

/// Gives the server this binary's allocator hooks.
pub(crate) fn install(builder: &mut hybrid_server::ServerBuilder) {
    builder.memory_release(release_memory);
    #[cfg(any(alloc = "jemalloc", alloc = "mimalloc"))]
    builder.thread_memory_release(release_thread_memory);
    #[cfg(alloc = "jemalloc")]
    builder.allocator_memory(memory).worker_heap(worker_arena);
}

/// Returns freed memory of the allocators to the system. glibc's malloc serves the server
/// itself without a release allocator, and C libraries and the Open Bukkit Layer's Java runtime always: its
/// freed memory otherwise stays in the arenas of the threads that used it (#331).
pub(crate) fn release_memory() {
    #[cfg(alloc = "mimalloc")]
    release_thread_memory();
    // Purges the unused pages of all arenas (`MALLCTL_ARENAS_ALL`).
    #[cfg(alloc = "jemalloc")]
    jemalloc_command(c"arena.4096.purge");
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: `malloc_trim` may be called from any thread at any time.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// Arenas of the idle-class compute workers ([`worker_arena`]): created on first use, then
/// shared round robin, so restarted pools reuse them instead of creating more.
#[cfg(alloc = "jemalloc")]
static WORKER_ARENAS: [core::sync::atomic::AtomicU32; 64] =
    [const { core::sync::atomic::AtomicU32::new(0) }; 64];
/// The next slot of [`WORKER_ARENAS`] a worker takes.
#[cfg(alloc = "jemalloc")]
static NEXT_WORKER_ARENA: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// Moves the calling compute worker to a jemalloc arena no tick thread uses
/// ([`hybrid_server::ServerBuilder::worker_heap`]). Threads are spread over the automatic
/// arenas round robin, so a tick thread used to share an arena, and the locks of its bins and
/// extents, with idle-class workers: one preempted inside such a lock stalled the tick until it
/// got a core again. Arenas made with `arenas.create` are never handed out automatically. If
/// jemalloc refuses, the worker stays where it is. Not below the tiny memory tier, whose one
/// arena saves the memory more arenas would hold.
#[cfg(alloc = "jemalloc")]
pub(crate) fn worker_arena() {
    use core::sync::atomic::Ordering;
    if !core::ptr::eq(
        JEMALLOC_CONF.load(Ordering::Relaxed).cast_const(),
        JEMALLOC_OPTIONS.as_ptr(),
    ) {
        return;
    }
    let slot =
        &WORKER_ARENAS[NEXT_WORKER_ARENA.fetch_add(1, Ordering::Relaxed) % WORKER_ARENAS.len()];
    let mut arena = slot.load(Ordering::Acquire);
    if arena == 0 {
        let mut created: core::ffi::c_uint = 0;
        let made = jemalloc_ctl(c"arenas.create", Some(&mut created), None);
        // Arena 0 is an automatic one: never a worker arena.
        if !made || created == 0 {
            return;
        }
        arena = match slot.compare_exchange(0, created, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => created,
            // Another worker filled the slot meanwhile; the arena made here stays unused.
            Err(other) => other,
        };
    }
    jemalloc_ctl::<core::ffi::c_uint>(c"thread.arena", None, Some(arena));
}

/// Returns what the calling thread's jemalloc cache keeps to its arena, so that the next
/// purge reaches it ([`hybrid_server::ServerBuilder::thread_memory_release`]).
#[cfg(alloc = "jemalloc")]
pub(crate) fn release_thread_memory() {
    jemalloc_command(c"thread.tcache.flush");
}

/// Returns what the calling thread's mimalloc heap keeps: mimalloc reaches only that heap, so
/// the server runs it on every thread ([`hybrid_server::ServerBuilder::thread_memory_release`]).
#[cfg(alloc = "mimalloc")]
pub(crate) fn release_thread_memory() {
    // Part of the mimalloc library the global allocator links.
    unsafe extern "C" {
        fn mi_collect(force: bool);
    }
    // SAFETY: `mi_collect` may be called from any thread at any time.
    unsafe { mi_collect(true) };
}
