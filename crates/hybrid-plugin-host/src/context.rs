//! The context a callback gets: what it may touch, and the checks that a context pointer a
//! plugin passes back belongs to a callback of this thread that still runs.

use std::cell::RefCell;

use hybrid_abi as abi;

use crate::{GlobalWorlds, Plugin};

/// What a callback may touch: when the call runs on a world's owner, that world; when it runs
/// on the global owner, every loaded world.
pub(crate) struct CallCtx<'w, 'p> {
    pub(crate) region: Option<abi::BlockPos>,
    pub(crate) filter: Option<crate::api::RegionFilter>,
    pub(crate) world: Option<&'w mut dyn crate::api::World>,
    /// Every loaded world, for a callback of the global owner.
    pub(crate) worlds: Option<&'w mut dyn GlobalWorlds>,
    exclusive: bool,
    pub(crate) allow_transfer: bool,
    /// The plugin called.
    pub(crate) plugin: &'p Plugin,
}

impl<'w, 'p> CallCtx<'w, 'p> {
    pub(crate) fn new(world: Option<&'w mut dyn crate::api::World>, plugin: &'p Plugin) -> Self {
        CallCtx {
            region: None,
            filter: None,
            world,
            worlds: None,
            exclusive: false,
            allow_transfer: false,
            plugin,
        }
    }

    /// A context of the global owner, with every loaded world.
    pub(crate) fn global(worlds: &'w mut dyn GlobalWorlds, plugin: &'p Plugin) -> Self {
        CallCtx {
            region: None,
            filter: None,
            world: None,
            worlds: Some(worlds),
            exclusive: true,
            allow_transfer: false,
            plugin,
        }
    }

    /// The context of a plugin's `enable` or `disable`: the exclusive owner with every world
    /// for plugins that ask for it, the global owner without worlds otherwise.
    pub(crate) fn lifecycle(worlds: &'w mut dyn GlobalWorlds, plugin: &'p Plugin) -> Self {
        if plugin.info.exclusive_lifecycle() {
            CallCtx::global(worlds, plugin)
        } else {
            CallCtx {
                region: None,
                filter: None,
                world: None,
                worlds: None,
                exclusive: false,
                allow_transfer: false,
                plugin,
            }
        }
    }

    pub(crate) fn event(worlds: &'w mut dyn GlobalWorlds, plugin: &'p Plugin) -> Self {
        let mut ctx = Self::global(worlds, plugin);
        ctx.exclusive = false;
        ctx
    }

    pub(crate) fn exclusive(&mut self) -> crate::api::Result<&mut (dyn GlobalWorlds + 'w)> {
        if !self.exclusive || self.world.is_some() || IN_USE.with_borrow(|held| held.len() != 1) {
            return Err(crate::api::Error::wrong_owner());
        }
        self.worlds
            .as_deref_mut()
            .ok_or_else(crate::api::Error::wrong_owner)
    }

    /// The pointer handed to the plugin; valid until `self` is dropped, which host functions
    /// check ([`ctx`]).
    pub(crate) fn as_raw(&mut self) -> *mut abi::Context {
        let raw = std::ptr::from_mut(self);
        LIVE.with_borrow_mut(|live| live.push(raw.addr()));
        raw.cast()
    }
}

impl Drop for CallCtx<'_, '_> {
    fn drop(&mut self) {
        let addr = std::ptr::from_mut(self).addr();
        LIVE.with_borrow_mut(|live| {
            if let Some(i) = live.iter().rposition(|&a| a == addr) {
                live.swap_remove(i);
            }
        });
    }
}

thread_local! {
    /// The contexts handed to callbacks of this thread that are still running ([`ctx`]).
    static LIVE: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    /// The contexts host functions of this thread hold right now ([`ctx`]), with the plugin
    /// each belongs to.
    static IN_USE: RefCell<Vec<(usize, abi::PluginId)>> = const { RefCell::new(Vec::new()) };
}

/// The plugin whose context the innermost host function of this thread holds: the caller of
/// an owner-bound function.
pub(crate) fn calling_plugin() -> Option<abi::PluginId> {
    IN_USE.with_borrow(|held| held.last().map(|&(_, plugin)| plugin))
}

/// A context a host function holds; [`ctx`] refuses it to others until dropped.
pub(crate) struct CtxRef<'a> {
    ctx: &'a mut CallCtx<'a, 'a>,
}

impl<'a> std::ops::Deref for CtxRef<'a> {
    type Target = CallCtx<'a, 'a>;

    fn deref(&self) -> &Self::Target {
        self.ctx
    }
}

impl std::ops::DerefMut for CtxRef<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.ctx
    }
}

impl Drop for CtxRef<'_> {
    fn drop(&mut self) {
        let addr = std::ptr::from_mut(&mut *self.ctx).addr();
        IN_USE.with_borrow_mut(|held| {
            if let Some(i) = held.iter().rposition(|&(a, _)| a == addr) {
                held.remove(i);
            }
        });
    }
}

/// The context of the current callback; `None` for null and for a context a host function
/// of this thread holds already (an outer call's context used inside a nested handler, see
/// [`abi::subscribe_flag::NESTED`]): that would be a second mutable borrow of its world.
///
/// # Safety
///
/// `raw` must be null or come from [`CallCtx::as_raw`] of a context that is still borrowed by
/// a running callback of this thread.
pub(crate) unsafe fn ctx<'a>(raw: *mut abi::Context) -> Option<CtxRef<'a>> {
    let addr = raw.addr();
    if raw.is_null()
        || !LIVE.with_borrow(|live| live.contains(&addr))
        || IN_USE.with_borrow(|held| held.iter().any(|&(a, _)| a == addr))
    {
        return None;
    }
    // SAFETY: guaranteed by the caller; no host function of this thread holds it.
    let ctx = unsafe { raw.cast::<CallCtx<'a, 'a>>().as_mut() }?;
    IN_USE.with_borrow_mut(|held| held.push((addr, ctx.plugin.abi_id)));
    Some(CtxRef { ctx })
}

/// Reborrows an optional world for one call.
pub(crate) fn reborrow<'s>(
    world: &'s mut Option<&mut dyn crate::api::World>,
) -> Option<&'s mut dyn crate::api::World> {
    match world {
        Some(w) => Some(&mut **w),
        None => None,
    }
}

/// Access to the other, idle worlds during the server's input phase.
pub trait PlayerWorlds {
    /// Visits the idle world holding a player or serving a world read.
    fn visit(
        &mut self,
        subject: &crate::api::Subject,
        visitor: &mut dyn FnMut(&mut dyn crate::api::World),
    );
}

thread_local! {
    static PEERS: RefCell<*mut ()> = const { RefCell::new(std::ptr::null_mut()) };
}

/// Lends only the other worlds for the duration of a synchronous call. The game
/// hooks run deep inside packet handling and cannot carry the server's borrows.
pub fn with_player_worlds<R>(mut peers: &mut dyn PlayerWorlds, f: impl FnOnce() -> R) -> R {
    struct Restore(*mut ());
    impl Drop for Restore {
        fn drop(&mut self) {
            PEERS.replace(self.0);
        }
    }
    let _restore = Restore(PEERS.replace(std::ptr::from_mut(&mut peers).cast()));
    f()
}

pub(crate) fn visit_peer(
    subject: &crate::api::Subject,
    visitor: &mut dyn FnMut(&mut dyn crate::api::World),
) {
    PEERS.with(|cell| {
        let Ok(slot) = cell.try_borrow_mut() else {
            return;
        };
        if !slot.is_null() {
            // SAFETY: with_player_worlds installs the address of its live local
            // reference on this thread only and restores it even on unwind.
            // The mutable borrow of the slot excludes reentrant access.
            let peers = unsafe { &mut *slot.cast::<&mut dyn PlayerWorlds>() };
            peers.visit(subject, visitor);
        }
    });
}
