//! Fatal exceptions on Windows, where a crash has no signal: the report runs, and the
//! exception goes on to the next handler (Rust's stack overflow message, the JVM's crash
//! report). A vectored handler sees faults in the server's own code (a Rust stack overflow,
//! an access violation) first, which no one handles; faults elsewhere may be the JVM's own
//! (implicit null checks, safepoint polls) and count only once nothing handled them, in the
//! unhandled exception filter. Nothing here allocates.

use std::os::windows::ffi::OsStrExt as _;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Once, OnceLock};

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HMODULE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_ALWAYS, WriteFile,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS,
    LPTOP_LEVEL_EXCEPTION_FILTER, SetUnhandledExceptionFilter,
};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleHandleExW,
};
use windows_sys::Win32::System::ProcessStatus::{GetModuleInformation, MODULEINFO};
use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// A path for the handler: a NUL-terminated wide string.
pub(crate) type FaultPath = Vec<u16>;

/// The address range of the module the server's code is in.
static OWN: OnceLock<(usize, usize)> = OnceLock::new();
/// The unhandled exception filter before this one.
static PREVIOUS: AtomicUsize = AtomicUsize::new(0);
static INSTALL: Once = Once::new();

/// A path as a NUL-terminated wide string.
pub(super) fn path(path: &Path) -> Option<FaultPath> {
    Some(
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect(),
    )
}

pub(super) fn install() {
    INSTALL.call_once(|| {
        let mut module: HMODULE = std::ptr::null_mut();
        // SAFETY: the address of a function of this module; `module` is writable. The
        // reference count stays unchanged, the module is never unloaded.
        let found = unsafe {
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS
                    | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                (install as *const ()).cast::<u16>(),
                &raw mut module,
            )
        } != 0;
        let mut info = MODULEINFO {
            lpBaseOfDll: std::ptr::null_mut(),
            SizeOfImage: 0,
            EntryPoint: std::ptr::null_mut(),
        };
        let size = u32::try_from(size_of::<MODULEINFO>()).unwrap_or(0);
        let known = found
            // SAFETY: the pseudo handle of the own process, a module of it and a writable
            // record of `size` bytes.
            && unsafe { GetModuleInformation(GetCurrentProcess(), module, &raw mut info, size) }
                != 0;
        if known {
            let base = info.lpBaseOfDll as usize;
            let _ = OWN.set((base, base.saturating_add(info.SizeOfImage as usize)));
        }
        // SAFETY: handlers that stay valid for the life of the process.
        unsafe {
            AddVectoredExceptionHandler(1, Some(vectored));
            let previous: LPTOP_LEVEL_EXCEPTION_FILTER =
                SetUnhandledExceptionFilter(Some(unhandled));
            PREVIOUS.store(previous.map_or(0, |f| f as usize), Ordering::Release);
        }
    });
}

/// The name of a fatal exception code; `None` for the codes the vectored handler leaves
/// alone (not a fault: a Rust panic, a breakpoint, a debugger's message).
fn fault(code: u32) -> Option<&'static [u8]> {
    Some(match code {
        0xC000_0005 => b"access violation (0xC0000005)",
        0xC000_00FD => b"stack overflow (0xC00000FD)",
        0xC000_001D => b"illegal instruction (0xC000001D)",
        0xC000_0096 => b"privileged instruction (0xC0000096)",
        0xC000_0094 => b"integer division by zero (0xC0000094)",
        0xC000_0006 => b"in-page error (0xC0000006)",
        0xC000_008C => b"array bounds exceeded (0xC000008C)",
        0x8000_0002 => b"datatype misalignment (0x80000002)",
        _ => return None,
    })
}

/// `code` in hex for an exception without a name.
fn hex(code: u32, out: &mut [u8; 22]) -> &[u8] {
    out[..12].copy_from_slice(b"exception 0x");
    for (i, slot) in out[12..20].iter_mut().enumerate() {
        let digit = ((code >> ((7 - i) * 4)) & 0xF) as u8;
        *slot = if digit < 10 {
            b'0' + digit
        } else {
            b'A' + digit - 10
        };
    }
    &out[..20]
}

/// Seconds since 1970.
pub(super) fn now() -> u64 {
    let mut time = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    // SAFETY: a writable FILETIME.
    unsafe { GetSystemTimeAsFileTime(&raw mut time) };
    let ticks = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    // 100-nanosecond units since 1601.
    (ticks / 10_000_000).saturating_sub(11_644_473_600)
}

/// Appends `bytes` to the file `path` (NUL-terminated); the log writer's handle shares it.
pub(super) fn append(path: &[u16], bytes: &[u8]) {
    let len = u32::try_from(bytes.len()).unwrap_or(0);
    // SAFETY: a NUL-terminated path and a valid buffer; the handle is closed again.
    unsafe {
        let file = CreateFileW(
            path.as_ptr(),
            FILE_APPEND_DATA,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        );
        if file != INVALID_HANDLE_VALUE {
            WriteFile(
                file,
                bytes.as_ptr(),
                len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            CloseHandle(file);
        }
    }
}

/// Writes `bytes` to the standard error of the process (if it has one).
pub(super) fn stderr(bytes: &[u8]) {
    let len = u32::try_from(bytes.len()).unwrap_or(0);
    // SAFETY: the standard error handle of the process (maybe none); a valid buffer.
    unsafe {
        let err = GetStdHandle(STD_ERROR_HANDLE);
        if !err.is_null() && err != INVALID_HANDLE_VALUE {
            WriteFile(
                err,
                bytes.as_ptr(),
                len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
    }
}

/// The code and address of an exception.
///
/// # Safety
/// `info` is the record the system passes to an exception handler.
unsafe fn exception(info: *const EXCEPTION_POINTERS) -> Option<(u32, usize)> {
    // SAFETY: guaranteed by the caller.
    let record = unsafe { info.as_ref()?.ExceptionRecord.as_ref()? };
    Some((
        record.ExceptionCode.cast_unsigned(),
        record.ExceptionAddress as usize,
    ))
}

unsafe extern "system" fn vectored(info: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: the system's record.
    if let Some((code, address)) = unsafe { exception(info) }
        && let Some(what) = fault(code)
        && OWN
            .get()
            .is_some_and(|&(start, end)| (start..end).contains(&address))
    {
        crate::fault::report(what);
    }
    EXCEPTION_CONTINUE_SEARCH
}

unsafe extern "system" fn unhandled(info: *const EXCEPTION_POINTERS) -> i32 {
    // SAFETY: the system's record.
    if let Some((code, _)) = unsafe { exception(info) } {
        let mut buffer = [0; 22];
        crate::fault::report(fault(code).unwrap_or_else(|| hex(code, &mut buffer)));
    }
    let previous = PREVIOUS.load(Ordering::Acquire);
    if previous == 0 {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    // SAFETY: the filter that was installed before this one, still loaded.
    let previous: unsafe extern "system" fn(*const EXCEPTION_POINTERS) -> i32 =
        unsafe { std::mem::transmute(previous) };
    // SAFETY: the system's record, passed on.
    unsafe { previous(info) }
}
