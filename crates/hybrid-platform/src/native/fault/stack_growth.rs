//! Stack growth for a fault on the thread's own uncommitted stack (Windows).
//!
//! Windows commits a thread's stack page by page: a touch of the guard pages below the
//! committed part commits them and moves the guard down. Compiled Java code probes its stack
//! 32 KiB and more below the stack pointer, so a probe can land below the guard, in reserved
//! memory that is not committed. HotSpot's handler for that fault (JDK 27.0 and older; fixed
//! upstream by JDK-8394484) commits the memory directly: the guard is gone and the thread's
//! stack limit stays where it was, so the next touch below it from the JVM's own or native
//! code is an access violation nothing handles, and the process ends without a report.
//!
//! This handler runs before the JVM's and grows the stack the way Windows does for a
//! sequential touch: it touches the top guard page until the faulting address is committed.
//! It acts only on a fault in reserved memory of the current thread's stack right below its
//! guard pages; every other fault goes on unchanged, and nothing here allocates.

use std::sync::Once;

use windows_sys::Win32::Foundation::EXCEPTION_ACCESS_VIOLATION;
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH,
    EXCEPTION_POINTERS,
};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_GUARD, VirtualQuery,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadStackLimits;

/// The page size of 64-bit Windows (x64 and ARM64).
const PAGE: usize = 4096;
/// Faults this close to the end of the stack are a real overflow, where the guard zones of
/// Windows and the JVM are: they stay with the JVM's and the system's handling.
const FLOOR: usize = 256 * 1024;

static INSTALL: Once = Once::new();

/// Installs the handler (once), in front of all other vectored handlers.
pub(crate) fn install() {
    INSTALL.call_once(|| {
        // SAFETY: a handler that stays valid for the life of the process.
        unsafe { AddVectoredExceptionHandler(1, Some(grow)) };
    });
}

unsafe extern "system" fn grow(info: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: the record the system passes to an exception handler.
    let record = unsafe { info.as_ref().and_then(|info| info.ExceptionRecord.as_ref()) };
    match record {
        Some(record)
            if record.ExceptionCode == EXCEPTION_ACCESS_VIOLATION
                && record.NumberParameters >= 2
                && commit_to(record.ExceptionInformation[1]) =>
        {
            EXCEPTION_CONTINUE_EXECUTION
        }
        _ => EXCEPTION_CONTINUE_SEARCH,
    }
}

/// The region of pages with the same state from the page of `address` upwards.
fn query(address: usize) -> Option<MEMORY_BASIC_INFORMATION> {
    let mut info = MEMORY_BASIC_INFORMATION::default();
    let size = size_of::<MEMORY_BASIC_INFORMATION>();
    // SAFETY: a writable record of `size` bytes; any address may be queried.
    let written = unsafe { VirtualQuery(address as *const _, &raw mut info, size) };
    (written == size).then_some(info)
}

/// Grows the current thread's stack until `address` is committed; false (nothing touched) if
/// `address` is not reserved stack memory right below the stack's guard pages.
fn commit_to(address: usize) -> bool {
    let (mut low, mut high) = (0, 0);
    // SAFETY: two writable values.
    unsafe { GetCurrentThreadStackLimits(&raw mut low, &raw mut high) };
    if address < low.saturating_add(FLOOR) || address >= high {
        return false;
    }
    // Each round commits at least one page; the bound only guards against a stack whose state
    // does not change.
    for _ in 0..=(high - address) / PAGE {
        let Some(at) = query(address) else {
            return false;
        };
        if at.State == MEM_COMMIT {
            return true;
        }
        if at.State != MEM_RESERVE {
            return false;
        }
        let Some(guard) = query((at.BaseAddress as usize).saturating_add(at.RegionSize)) else {
            return false;
        };
        let limit = (guard.BaseAddress as usize).saturating_add(guard.RegionSize);
        if guard.State != MEM_COMMIT || guard.Protect & PAGE_GUARD == 0 || limit > high {
            return false;
        }
        let probe = (limit - PAGE) as *const u8;
        // SAFETY: the top guard page of this thread's own stack: Windows answers the touch by
        // committing it and moving the guard one page down, as for any growing stack.
        unsafe { std::ptr::read_volatile(probe) };
    }
    false
}
