//! Linux: a real-time signal to one thread (`tgkill`). Its handler records the instruction the
//! thread was interrupted at and walks the stack with the unwinder std links
//! (`_Unwind_Backtrace`) into static slots, allocating and locking nothing of its own; the
//! sampling thread waits for it, bounded. One sample at a time.

use std::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, Once, PoisonError};
use std::time::{Duration, Instant};

use crate::stack::StackThread;

/// The most frames a sample keeps.
const MAX_FRAMES: usize = 128;

/// No sample asked.
const IDLE: u8 = 0;
/// The signal is on its way to [`TARGET`].
const ASKED: u8 = 1;
/// The handler writes the frames.
const WRITING: u8 = 2;
/// The frames are written.
const DONE: u8 = 3;

/// `_URC_NO_REASON`: walk on.
#[cfg(not(all(target_env = "musl", target_arch = "x86_64")))]
const UNWIND_CONTINUE: c_int = 0;
/// `_URC_NORMAL_STOP`: enough frames.
#[cfg(not(all(target_env = "musl", target_arch = "x86_64")))]
const UNWIND_STOP: c_int = 4;

static INSTALL: Once = Once::new();
static INSTALLED: AtomicBool = AtomicBool::new(false);
static SAMPLING: Mutex<()> = Mutex::new(());
static TARGET: AtomicI32 = AtomicI32::new(0);
static STATE: AtomicU8 = AtomicU8::new(IDLE);
static PC: AtomicUsize = AtomicUsize::new(0);
static COUNT: AtomicUsize = AtomicUsize::new(0);
static FRAMES: [AtomicUsize; MAX_FRAMES] = [const { AtomicUsize::new(0) }; MAX_FRAMES];

#[cfg(not(all(target_env = "musl", target_arch = "x86_64")))]
/// The unwinder's frame context (opaque).
#[repr(C)]
struct UnwindContext {
    _private: [u8; 0],
}

#[cfg(not(all(target_env = "musl", target_arch = "x86_64")))]
type Trace = extern "C" fn(*mut UnwindContext, *mut c_void) -> c_int;

#[cfg(not(all(target_env = "musl", target_arch = "x86_64")))]
// The unwinder std links (libgcc_s with glibc, libunwind with musl).
unsafe extern "C" {
    fn _Unwind_Backtrace(trace: Trace, data: *mut c_void) -> c_int;
    fn _Unwind_GetIP(context: *mut UnwindContext) -> usize;
}

/// The signal: one of the real-time signals the C library leaves to programs, which neither
/// std, a JVM nor the usual profilers use.
fn signal() -> c_int {
    libc::SIGRTMIN() + 3
}

/// The calling thread's id (async-signal-safe).
fn gettid() -> i32 {
    // SAFETY: `gettid` takes no arguments and cannot fail.
    let tid = unsafe { libc::syscall(libc::SYS_gettid) };
    i32::try_from(tid).unwrap_or(0)
}

pub(super) fn current() -> StackThread {
    StackThread(u64::try_from(gettid()).unwrap_or(0))
}

fn install() -> bool {
    INSTALL.call_once(|| {
        // SAFETY: a plain sigaction call with a zero-initialised struct. `SA_RESTART`: the
        // system calls the signal interrupts go on.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = handler as *const () as libc::sighandler_t;
            action.sa_flags = libc::SA_SIGINFO | libc::SA_RESTART;
            libc::sigemptyset(&raw mut action.sa_mask);
            if libc::sigaction(signal(), &raw const action, std::ptr::null_mut()) == 0 {
                INSTALLED.store(true, Ordering::Release);
            }
        }
    });
    INSTALLED.load(Ordering::Acquire)
}

pub(super) fn sample(thread: StackThread, timeout: Duration) -> Option<Vec<usize>> {
    let tid = i32::try_from(thread.0).ok().filter(|&tid| tid > 0)?;
    if !install() {
        return None;
    }
    let _one = SAMPLING.lock().unwrap_or_else(PoisonError::into_inner);
    // A handler of an earlier sample that did not answer in time may still write: leave it.
    if STATE.load(Ordering::Acquire) == WRITING {
        return None;
    }
    COUNT.store(0, Ordering::Relaxed);
    PC.store(0, Ordering::Relaxed);
    TARGET.store(tid, Ordering::Release);
    STATE.store(ASKED, Ordering::Release);
    // SAFETY: `tgkill` to a thread of this process; a thread that ended gives ESRCH.
    let sent = unsafe { libc::syscall(libc::SYS_tgkill, libc::getpid(), tid, signal()) } == 0;
    let until = Instant::now() + timeout;
    while sent && STATE.load(Ordering::Acquire) != DONE && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1));
    }
    let answered = STATE
        .compare_exchange(DONE, IDLE, Ordering::AcqRel, Ordering::Acquire)
        .is_ok();
    if !answered {
        // A late signal finds nothing asked (unless its handler writes already).
        let _ = STATE.compare_exchange(ASKED, IDLE, Ordering::AcqRel, Ordering::Acquire);
    }
    TARGET.store(0, Ordering::Release);
    if !answered {
        return None;
    }
    let count = COUNT.load(Ordering::Relaxed).min(MAX_FRAMES);
    let frames: Vec<usize> = FRAMES
        .iter()
        .take(count)
        .map(|frame| frame.load(Ordering::Relaxed))
        .collect();
    Some(from_interrupted(PC.load(Ordering::Relaxed), &frames))
}

/// The frames from the interrupted instruction on: the walk starts in the handler and passes
/// the signal frame. Where the unwinder cannot pass it, only the interrupted instruction.
fn from_interrupted(pc: usize, frames: &[usize]) -> Vec<usize> {
    if pc == 0 {
        return frames.to_vec();
    }
    match frames.iter().position(|&frame| frame == pc) {
        Some(at) => frames.get(at..).unwrap_or_default().to_vec(),
        None => vec![pc],
    }
}

pub(super) fn threads() -> Vec<(StackThread, String)> {
    let Ok(tasks) = std::fs::read_dir("/proc/self/task") else {
        return Vec::new();
    };
    let mut threads: Vec<(StackThread, String)> = tasks
        .filter_map(Result::ok)
        .filter_map(|task| {
            let tid = task.file_name().to_str()?.parse::<u64>().ok()?;
            let name = std::fs::read_to_string(task.path().join("comm")).unwrap_or_default();
            Some((StackThread(tid), name.trim_end().to_owned()))
        })
        .collect();
    threads.sort_by_key(|(thread, _)| thread.0);
    threads
}

extern "C" fn handler(_: c_int, _: *mut libc::siginfo_t, context: *mut c_void) {
    if TARGET.load(Ordering::Acquire) != gettid()
        || STATE
            .compare_exchange(ASKED, WRITING, Ordering::AcqRel, Ordering::Relaxed)
            .is_err()
    {
        return;
    }
    PC.store(interrupted_pc(context), Ordering::Relaxed);
    COUNT.store(walk(context), Ordering::Relaxed);
    STATE.store(DONE, Ordering::Release);
}

/// Walks the stack from the handler through the signal frame into [`FRAMES`]; the number of
/// frames.
#[cfg(not(all(target_env = "musl", target_arch = "x86_64")))]
fn walk(_context: *mut c_void) -> usize {
    let mut count = 0usize;
    // SAFETY: `trace` writes only the static slots and `count`, which outlives the call.
    unsafe { _Unwind_Backtrace(trace, (&raw mut count).cast()) };
    count
}

/// Walks the interrupted stack into [`FRAMES`]; the number of frames. LLVM's libunwind (the
/// unwinder of musl builds) cannot pass the signal frame on x86-64, so the walk starts from
/// the interrupted registers instead, given to it as its register context.
#[cfg(all(target_env = "musl", target_arch = "x86_64"))]
fn walk(context: *mut c_void) -> usize {
    /// `unw_context_t` of x86-64: rax, rbx, rcx, rdx, rdi, rsi, rbp, rsp, r8–r15, rip, rflags,
    /// cs, fs, gs.
    #[repr(C, align(16))]
    struct UnwContext([u64; 21]);
    /// `unw_cursor_t`, with room to spare.
    #[repr(C, align(16))]
    struct UnwCursor([u64; 128]);
    /// `UNW_REG_IP`.
    const REG_IP: c_int = -1;
    unsafe extern "C" {
        fn unw_init_local(cursor: *mut UnwCursor, context: *mut UnwContext) -> c_int;
        fn unw_step(cursor: *mut UnwCursor) -> c_int;
        fn unw_get_reg(cursor: *mut UnwCursor, register: c_int, value: *mut u64) -> c_int;
    }
    if context.is_null() {
        return 0;
    }
    // SAFETY: the kernel passes the interrupted thread's `ucontext_t` to an `SA_SIGINFO`
    // handler.
    let gregs = unsafe { &(*context.cast::<libc::ucontext_t>()).uc_mcontext.gregs };
    let order = [
        libc::REG_RAX,
        libc::REG_RBX,
        libc::REG_RCX,
        libc::REG_RDX,
        libc::REG_RDI,
        libc::REG_RSI,
        libc::REG_RBP,
        libc::REG_RSP,
        libc::REG_R8,
        libc::REG_R9,
        libc::REG_R10,
        libc::REG_R11,
        libc::REG_R12,
        libc::REG_R13,
        libc::REG_R14,
        libc::REG_R15,
        libc::REG_RIP,
        libc::REG_EFL,
    ];
    let mut registers = UnwContext([0; 21]);
    for (slot, register) in registers.0.iter_mut().zip(order) {
        let value = usize::try_from(register)
            .ok()
            .and_then(|i| gregs.get(i))
            .copied()
            .unwrap_or(0);
        *slot = u64::from_ne_bytes(value.to_ne_bytes());
    }
    let mut cursor = UnwCursor([0; 128]);
    let mut count = 0;
    // SAFETY: a cursor and register context of the sizes libunwind expects, alive during the
    // walk; it only reads the stack they describe.
    unsafe {
        if unw_init_local(&raw mut cursor, &raw mut registers) != 0 {
            return 0;
        }
        while let Some(slot) = FRAMES.get(count) {
            let mut ip = 0u64;
            if unw_get_reg(&raw mut cursor, REG_IP, &raw mut ip) != 0 || ip == 0 {
                break;
            }
            slot.store(usize::try_from(ip).unwrap_or(0), Ordering::Relaxed);
            count += 1;
            if unw_step(&raw mut cursor) <= 0 {
                break;
            }
        }
    }
    count
}

#[cfg(not(all(target_env = "musl", target_arch = "x86_64")))]
extern "C" fn trace(context: *mut UnwindContext, data: *mut c_void) -> c_int {
    // SAFETY: `data` is the handler's `count`, alive and only used here during the walk.
    let count = unsafe { &mut *data.cast::<usize>() };
    let Some(slot) = FRAMES.get(*count) else {
        return UNWIND_STOP;
    };
    // SAFETY: `context` is the unwinder's current frame, valid during this call.
    slot.store(unsafe { _Unwind_GetIP(context) }, Ordering::Relaxed);
    *count += 1;
    UNWIND_CONTINUE
}

/// The instruction the thread was interrupted at, from the signal's `ucontext`.
fn interrupted_pc(context: *mut c_void) -> usize {
    if context.is_null() {
        return 0;
    }
    #[cfg(target_arch = "x86_64")]
    {
        // SAFETY: the kernel passes the interrupted thread's `ucontext_t` to an `SA_SIGINFO`
        // handler.
        let context = unsafe { &*context.cast::<libc::ucontext_t>() };
        usize::try_from(libc::REG_RIP)
            .ok()
            .and_then(|rip| context.uc_mcontext.gregs.get(rip))
            .and_then(|&pc| usize::try_from(pc).ok())
            .unwrap_or(0)
    }
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: as above.
        let context = unsafe { &*context.cast::<libc::ucontext_t>() };
        usize::try_from(context.uc_mcontext.pc).unwrap_or(0)
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, mpsc};

    #[inline(never)]
    fn spin_in_known_function(stop: &AtomicBool) {
        while !stop.load(Ordering::Relaxed) {
            std::hint::spin_loop();
        }
    }

    #[test]
    fn samples_a_spinning_thread_through_the_signal_frame() {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let spinning = Arc::clone(&stop);
        let worker = crate::thread::named("spinning".to_owned())
            .spawn(move || {
                let _ = tx.send(current());
                spin_in_known_function(&spinning);
            })
            .expect("thread");
        let thread = rx.recv().expect("thread id");
        // The thread may still be on its way out of `send`: sample until it spins.
        let mut lines = Vec::new();
        for _ in 0..100 {
            let frames = sample(thread, Duration::from_secs(5)).expect("a sample");
            lines = super::super::elf::describe(&frames);
            if lines
                .iter()
                .take(3)
                .any(|l| l.contains("spin_in_known_function"))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        stop.store(true, Ordering::Relaxed);
        worker.join().expect("worker");
        assert!(
            lines
                .iter()
                .take(3)
                .any(|line| line.contains("spin_in_known_function")),
            "{lines:#?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("std::sys::thread") || line.contains("std::thread")),
            "the walk passed the signal frame down to the thread start: {lines:#?}"
        );
    }

    #[test]
    fn a_gone_thread_gives_none() {
        let thread = crate::thread::named("gone".to_owned())
            .spawn(current)
            .and_then(|t| t.join().map_err(|_| std::io::Error::other("panicked")))
            .expect("thread");
        assert!(sample(thread, Duration::from_millis(200)).is_none());
    }
}
