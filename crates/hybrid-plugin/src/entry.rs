//! The plugin side of the entry point: the plugin info, the lifecycle functions, the plugin's
//! state and the panic guard around every function the host calls.

use std::any::Any;
use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::panic::{self, AssertUnwindSafe};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use hybrid_abi::{self as abi, Status, status};

use crate::ctx::Ctx;
use crate::error::Result;
use crate::load::Load;
use crate::{ConcurrentPlugin, Plugin};

/// How the host calls a plugin, and so how its handlers see the plugin's state.
pub trait Mode<P: 'static>: 'static + Sized {
    /// What a handler gets of the plugin.
    type This<'a>;

    /// Runs `f` with the plugin's state; `None` before `load` finished or when the state is in
    /// use by a call that is still running on this thread (a nested call).
    #[doc(hidden)]
    fn with<R>(f: impl FnOnce(Self::This<'_>) -> R) -> Option<R>;
}

/// `threading = "serialized"` (the default): the host never calls the plugin on two threads at
/// once, so handlers get `&mut P`. A call that arrives while the state is in use (only possible
/// for handlers registered as nested) is refused instead of aliasing it.
#[derive(Debug)]
pub enum Serialized {}

/// `threading = "concurrent"`: the host calls the plugin from every owner at once; handlers get
/// `&P` and keep mutable state in atomics, locks or [`OwnerLocal`](crate::OwnerLocal).
#[derive(Debug)]
pub enum Concurrent {}

impl<P: Send + 'static> Mode<P> for Serialized {
    type This<'a> = &'a mut P;

    fn with<R>(f: impl FnOnce(&mut P) -> R) -> Option<R> {
        SLOT.exclusive(f)
    }
}

impl<P: Send + Sync + 'static> Mode<P> for Concurrent {
    type This<'a> = &'a P;

    fn with<R>(f: impl FnOnce(&P) -> R) -> Option<R> {
        SLOT.shared(f)
    }
}

const EMPTY: u8 = 0;
const READY: u8 = 1;
const IN_USE: u8 = 2;

/// The plugin's state (one per library): set once at the end of `load`.
struct Slot {
    state: AtomicU8,
    plugin: UnsafeCell<Option<Box<dyn Any + Send>>>,
}

// SAFETY: the plugin is written once (EMPTY -> READY) before any handler runs; afterwards
// `exclusive` hands out `&mut P` only to the caller that moved READY -> IN_USE, and `shared`
// hands out `&P` only for `P: Sync` (concurrent plugins never take the exclusive path).
unsafe impl Sync for Slot {}

static SLOT: Slot = Slot {
    state: AtomicU8::new(EMPTY),
    plugin: UnsafeCell::new(None),
};

impl Slot {
    fn set(&self, plugin: Box<dyn Any + Send>) {
        if self
            .state
            .compare_exchange(EMPTY, IN_USE, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            // SAFETY: this thread moved EMPTY -> IN_USE: nobody else reads the cell.
            unsafe { *self.plugin.get() = Some(plugin) };
            self.state.store(READY, Ordering::Release);
        }
    }

    fn exclusive<P: 'static, R>(&self, f: impl FnOnce(&mut P) -> R) -> Option<R> {
        self.state
            .compare_exchange(READY, IN_USE, Ordering::Acquire, Ordering::Relaxed)
            .ok()?;
        let _release = Release(&self.state);
        // SAFETY: this thread moved READY -> IN_USE: it is the only one using the plugin.
        let plugin = unsafe { (*self.plugin.get()).as_mut() }?.downcast_mut::<P>()?;
        Some(f(plugin))
    }

    fn shared<P: Sync + 'static, R>(&self, f: impl FnOnce(&P) -> R) -> Option<R> {
        if self.state.load(Ordering::Acquire) != READY {
            return None;
        }
        // SAFETY: READY: the plugin was written before and is never written again.
        let plugin = unsafe { (*self.plugin.get()).as_ref() }?.downcast_ref::<P>()?;
        Some(f(plugin))
    }
}

/// Gives the plugin's state back when a call ends, also by a panic.
struct Release<'a>(&'a AtomicU8);

impl Drop for Release<'_> {
    fn drop(&mut self) {
        self.0.store(READY, Ordering::Release);
    }
}

/// Runs `f`, turning a panic into [`status::PANICKED`].
pub(crate) fn guard(f: impl FnOnce() -> Status) -> Status {
    panic::catch_unwind(AssertUnwindSafe(f)).unwrap_or(status::PANICKED)
}

/// Logs a handler's error under the plugin's name and answers OK: an error of a handler is the
/// plugin's business, a panic disables it.
pub(crate) fn report(what: &str, result: Option<Result<()>>) -> Status {
    match result {
        Some(Ok(())) => status::OK,
        Some(Err(e)) => {
            crate::raw::log(abi::log_level::ERROR, &format!("{what} failed: {e}"));
            status::OK
        }
        None => status::WRONG_PHASE,
    }
}

/// Frees a boxed callback when the host drops it.
pub(crate) unsafe extern "C" fn drop_box<T>(user: *mut c_void) {
    if !user.is_null() {
        // SAFETY: `user` is a `Box<T>` leaked by the SDK and handed to the host once.
        drop(unsafe { Box::from_raw(user.cast::<T>()) });
    }
}

/// A value boxed as the `user` data of a registration whose `drop` is [`drop_box::<T>`]. It owns
/// the box until the host accepted the registration; a refused one frees it here (the host
/// never frees the data of a registration it refused).
pub(crate) struct Handover<T>(std::ptr::NonNull<T>);

impl<T> Handover<T> {
    pub(crate) fn new(value: T) -> Self {
        Handover(std::ptr::NonNull::from(Box::leak(Box::new(value))))
    }

    /// The pointer to pass as `user`.
    pub(crate) fn user(&self) -> *mut c_void {
        self.0.as_ptr().cast()
    }

    /// The host's answer to the registration: when it accepted, the host owns the box now.
    pub(crate) fn settle<R>(self, result: Result<R>) -> Result<R> {
        if result.is_ok() {
            std::mem::forget(self);
        }
        result
    }
}

impl<T> Drop for Handover<T> {
    fn drop(&mut self) {
        // SAFETY: made from a box by `new`; not handed over (`settle` forgets accepted ones).
        drop(unsafe { Box::from_raw(self.0.as_ptr()) });
    }
}

/// The lifecycle of a plugin type, whichever its mode.
#[doc(hidden)]
pub trait Lifecycle: 'static {
    /// The plugin's type.
    type Plugin: Send + 'static;
    /// How handlers see the plugin.
    type Mode: Mode<Self::Plugin>;
    /// [`Plugin::EXCLUSIVE_LIFECYCLE`].
    const EXCLUSIVE_LIFECYCLE: bool;
    /// [`Plugin::REGION_SAFE`].
    const REGION_SAFE: bool;
    /// Whether the host may call it on several threads at once ([`ConcurrentPlugin`]).
    const CONCURRENT: bool;
    /// Creates the plugin.
    fn create(load: &mut Load<Self::Plugin, Self::Mode>) -> Result<Self::Plugin>;
    /// Enables it.
    fn start(this: <Self::Mode as Mode<Self::Plugin>>::This<'_>, ctx: &Ctx<'_>) -> Result<()>;
    /// Disables it.
    fn stop(this: <Self::Mode as Mode<Self::Plugin>>::This<'_>, ctx: &Ctx<'_>) -> Result<()>;
    /// Saves the state of a development reload.
    fn save(this: <Self::Mode as Mode<Self::Plugin>>::This<'_>) -> Vec<u8>;
    /// Restores it.
    fn restore(this: <Self::Mode as Mode<Self::Plugin>>::This<'_>, state: &[u8]);
}

/// Serialized plugins ([`Plugin`]).
#[doc(hidden)]
#[derive(Debug)]
pub struct AsSerialized<P>(PhantomData<P>);

/// Concurrent plugins ([`ConcurrentPlugin`]).
#[doc(hidden)]
#[derive(Debug)]
pub struct AsConcurrent<P>(PhantomData<P>);

impl<P: Plugin> Lifecycle for AsSerialized<P> {
    type Plugin = P;
    type Mode = Serialized;
    const EXCLUSIVE_LIFECYCLE: bool = P::EXCLUSIVE_LIFECYCLE;
    const REGION_SAFE: bool = P::REGION_SAFE;
    const CONCURRENT: bool = false;

    fn create(load: &mut Load<P, Serialized>) -> Result<P> {
        P::load(load)
    }

    fn start(this: &mut P, ctx: &Ctx<'_>) -> Result<()> {
        this.enable(ctx)
    }

    fn stop(this: &mut P, ctx: &Ctx<'_>) -> Result<()> {
        this.disable(ctx)
    }

    fn save(this: &mut P) -> Vec<u8> {
        this.save_state()
    }

    fn restore(this: &mut P, state: &[u8]) {
        this.restore_state(state);
    }
}

impl<P: ConcurrentPlugin> Lifecycle for AsConcurrent<P> {
    type Plugin = P;
    type Mode = Concurrent;
    const EXCLUSIVE_LIFECYCLE: bool = P::EXCLUSIVE_LIFECYCLE;
    const REGION_SAFE: bool = P::REGION_SAFE;
    const CONCURRENT: bool = true;

    fn create(load: &mut Load<P, Concurrent>) -> Result<P> {
        P::load(load)
    }

    fn start(this: &P, ctx: &Ctx<'_>) -> Result<()> {
        this.enable(ctx)
    }

    fn stop(this: &P, ctx: &Ctx<'_>) -> Result<()> {
        this.disable(ctx)
    }

    fn save(this: &P) -> Vec<u8> {
        this.save_state()
    }

    fn restore(this: &P, state: &[u8]) {
        this.restore_state(state);
    }
}

/// Sync wrapper of the static plugin info (it holds pointers to static strings).
struct Info(abi::PluginInfo);

// SAFETY: the info only points to static data and functions.
unsafe impl Sync for Info {}
// SAFETY: as above.
unsafe impl Send for Info {}

static INFO: OnceLock<Info> = OnceLock::new();

/// The plugin info of `L` (the entry point of [`export_plugin!`](crate::export_plugin)).
pub fn info<L: Lifecycle>() -> *const abi::PluginInfo {
    let info = INFO.get_or_init(|| {
        Info(abi::PluginInfo {
            size: hybrid_abi::size_of::<abi::PluginInfo>(),
            abi_major: abi::ABI_MAJOR,
            abi_minor: abi::ABI_MINOR,
            panic_strategy: if cfg!(panic = "unwind") {
                abi::panic_strategy::UNWIND
            } else {
                abi::panic_strategy::ABORT
            },
            data_version: 0,
            sdk_version: abi::Str::new(env!("CARGO_PKG_VERSION")),
            target: abi::Str::new(abi::TARGET),
            flags: if L::EXCLUSIVE_LIFECYCLE {
                abi::plugin_flag::EXCLUSIVE_LIFECYCLE
            } else {
                0
            } | if L::REGION_SAFE {
                abi::plugin_flag::REGION_SAFE
            } else {
                0
            } | if L::CONCURRENT {
                abi::plugin_flag::CONCURRENT
            } else {
                0
            },
            load: load::<L>,
            enable: enable::<L>,
            disable: disable::<L>,
            save_state: Some(save_state::<L>),
            restore_state: Some(restore_state::<L>),
        })
    });
    &raw const info.0
}

unsafe extern "C" fn load<L: Lifecycle>(root: *const abi::HostRoot, id: abi::PluginId) -> Status {
    guard(|| {
        // SAFETY: the host passes a root table that lives as long as the process.
        let Some(root) = (unsafe { root.as_ref() }) else {
            return status::INVALID_ARGUMENT;
        };
        if root.abi_major != abi::ABI_MAJOR || (root.size as usize) < size_of::<abi::HostRoot>() {
            return status::UNSUPPORTED;
        }
        if let Err(e) = crate::raw::connect(root, id) {
            crate::raw::log(abi::log_level::ERROR, &e);
            return status::UNSUPPORTED;
        }
        panic::set_hook(Box::new(|info| {
            crate::raw::log(abi::log_level::ERROR, &format!("panic: {info}"));
        }));
        let mut load = Load::new();
        match L::create(&mut load) {
            Ok(plugin) => {
                SLOT.set(Box::new(plugin));
                status::OK
            }
            Err(e) => {
                crate::raw::log(abi::log_level::ERROR, &format!("load failed: {e}"));
                e.status()
            }
        }
    })
}

unsafe extern "C" fn enable<L: Lifecycle>(ctx: abi::Ctx) -> Status {
    guard(|| {
        let ctx = Ctx::new(ctx);
        report(
            "enable",
            <L::Mode as Mode<L::Plugin>>::with(|this| L::start(this, &ctx)),
        )
    })
}

unsafe extern "C" fn disable<L: Lifecycle>(ctx: abi::Ctx) -> Status {
    guard(|| {
        let ctx = Ctx::new(ctx);
        report(
            "disable",
            <L::Mode as Mode<L::Plugin>>::with(|this| L::stop(this, &ctx)),
        )
    })
}

unsafe extern "C" fn save_state<L: Lifecycle>(sink: *const abi::ByteSink) -> Status {
    guard(|| {
        // SAFETY: the host passes a valid sink for the call.
        let Some(sink) = (unsafe { sink.as_ref() }) else {
            return status::INVALID_ARGUMENT;
        };
        let Some(state) = <L::Mode as Mode<L::Plugin>>::with(L::save) else {
            return status::WRONG_PHASE;
        };
        // SAFETY: the sink's function takes its own state and the bytes for the call.
        unsafe { (sink.write)(sink.state, abi::Bytes::new(&state)) };
        status::OK
    })
}

unsafe extern "C" fn restore_state<L: Lifecycle>(state: abi::Bytes) -> Status {
    guard(|| {
        // SAFETY: the host passes bytes valid for the call.
        let bytes = unsafe { state.as_slice() };
        <L::Mode as Mode<L::Plugin>>::with(|this| L::restore(this, bytes))
            .map_or(status::WRONG_PHASE, |()| status::OK)
    })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    /// Counts how often it is dropped.
    struct Counted(Rc<Cell<u32>>);

    impl Drop for Counted {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    /// Registration data is freed exactly once: by the SDK when the host refused it, by the
    /// host's call of `drop` when it accepted it.
    #[test]
    fn handed_over_data_is_freed_exactly_once() {
        let drops = Rc::new(Cell::new(0));
        let refused = Handover::new(Counted(Rc::clone(&drops)));
        let result: Result<()> = Err(crate::Error::from_host(status::INVALID_ARGUMENT));
        assert!(refused.settle(result).is_err());
        assert_eq!(drops.get(), 1);

        let accepted = Handover::new(Counted(Rc::clone(&drops)));
        let user = accepted.user();
        assert!(accepted.settle(Ok(())).is_ok());
        assert_eq!(drops.get(), 1);
        // SAFETY: the host's one call of the registration's `drop` with its `user`.
        unsafe { drop_box::<Counted>(user) };
        assert_eq!(drops.get(), 2);
    }
}
