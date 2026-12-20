//! Values of event records from what the server fires: keys, block states, worlds and
//! item stacks. Item stacks made for a dispatch are released when it ends.

use std::cell::OnceCell;
use std::ffi::c_void;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;

use hybrid_abi::{
    self as abi, BlockState, ItemStack, Items, ItemsOut, Key, WorldHandle, block_state, item_stack,
    key,
};
use hybrid_nbt::Tag;

use crate::api::{BlocksGlobal, Caller, ItemsGlobal, Result, WorldsGlobal, keys};
use crate::{Inner, Plugin};

/// The server and the plugin conversions are made for, when both exist.
type Resolved = (Option<Arc<dyn crate::ServerHost>>, Option<Arc<Plugin>>);

/// Converts values for the records of one dispatch, on behalf of the first listening
/// plugin.
pub(crate) struct Conv<'a> {
    inner: &'a Inner,
    /// The local id of the plugin the conversions are made for.
    plugin: u32,
    /// The server and that plugin, looked up at the first conversion that needs them: most
    /// dispatches convert nothing through the server.
    resolved: OnceCell<Resolved>,
    here: Option<WorldHandle>,
    worlds: Option<Vec<WorldHandle>>,
    made: Vec<ItemStack>,
}

impl<'a> Conv<'a> {
    /// A converter for a dispatch in world `here` (when the dispatch has a world).
    pub(crate) fn new(inner: &'a Inner, plugin: u32, here: Option<WorldHandle>) -> Conv<'a> {
        Conv {
            inner,
            plugin,
            resolved: OnceCell::new(),
            here,
            worlds: None,
            made: Vec::new(),
        }
    }

    fn resolved(&self) -> &Resolved {
        self.resolved
            .get_or_init(|| (self.inner.server().cloned(), self.inner.plugin(self.plugin)))
    }

    fn with<R>(
        &self,
        f: impl FnOnce(&dyn crate::api::Server, &Caller<'_>) -> Result<R>,
    ) -> Option<R> {
        let (server, plugin) = self.resolved();
        let (server, plugin) = (server.as_ref()?, plugin.as_ref()?);
        f(server.api(), &Caller::new(plugin)).ok()
    }

    /// The key of a name; [`key::NONE`] for none.
    pub(crate) fn key(name: &str) -> Key {
        if name.is_empty() {
            return key::NONE;
        }
        keys::intern(name).unwrap_or(key::NONE)
    }

    /// The block state the server gave as one (`id`), else that of its text.
    pub(crate) fn state_or(&self, id: Option<u32>, text: &str) -> BlockState {
        id.unwrap_or_else(|| self.state(text))
    }

    /// The block state of its text; [`block_state::NONE`] for none.
    pub(crate) fn state(&self, text: &str) -> BlockState {
        if text.is_empty() {
            return block_state::NONE;
        }
        self.with(|server, caller| BlocksGlobal::parse_state(server, caller, text))
            .unwrap_or(block_state::NONE)
    }

    /// A stack made from SNBT for this dispatch; [`item_stack::EMPTY`] for none.
    pub(crate) fn item(&mut self, snbt: &str) -> ItemStack {
        if snbt.is_empty() {
            return item_stack::EMPTY;
        }
        let stack = self
            .with(|server, caller| ItemsGlobal::from_snbt(server, caller, snbt))
            .unwrap_or(item_stack::EMPTY);
        if stack != item_stack::EMPTY {
            self.made.push(stack);
        }
        stack
    }

    /// A stack of one item of a type (`minecraft:air` or empty for none) made for this
    /// dispatch.
    pub(crate) fn item_of(&mut self, item: &str) -> ItemStack {
        let kind = Conv::key(item);
        if kind == key::NONE || item == "minecraft:air" || item == "air" {
            return item_stack::EMPTY;
        }
        let stack = self
            .with(|server, caller| ItemsGlobal::create(server, caller, kind, 1))
            .unwrap_or(item_stack::EMPTY);
        if stack != item_stack::EMPTY {
            self.made.push(stack);
        }
        stack
    }

    /// The SNBT of a stack.
    pub(crate) fn snbt(&self, stack: ItemStack) -> Option<String> {
        if stack == item_stack::EMPTY {
            return None;
        }
        self.with(|server, caller| ItemsGlobal::to_snbt(server, caller, stack))
    }

    /// The stacks of an SNBT list made for this dispatch.
    pub(crate) fn items(&mut self, snbt: &str) -> Vec<ItemStack> {
        let Ok(Tag::List(list)) = hybrid_nbt::snbt::parse(snbt) else {
            return Vec::new();
        };
        list.0
            .iter()
            .map(|tag| self.item(&hybrid_nbt::snbt::to_string(tag)))
            .filter(|&s| s != item_stack::EMPTY)
            .collect()
    }

    /// The handle of a world index.
    pub(crate) fn world(&mut self, index: u32) -> WorldHandle {
        if let Some(here) = self.here.filter(|h| h.index == index) {
            return here;
        }
        if self.worlds.is_none() {
            let mut all = Vec::new();
            self.with(|server, caller| {
                WorldsGlobal::list(server, caller, &mut |w: &WorldHandle| all.push(*w))
            });
            self.worlds = Some(all);
        }
        self.worlds
            .iter()
            .flatten()
            .find(|w| w.index == index)
            .copied()
            .unwrap_or(WorldHandle {
                index,
                generation: 0,
            })
    }

    /// A location as the ABI records it.
    pub(crate) fn location(&mut self, l: crate::Location) -> abi::Location {
        let [x, y, z] = l.pos;
        abi::Location {
            world: self.world(l.world),
            pos: abi::Vec3 { x, y, z },
            yaw: l.yaw,
            pitch: l.pitch,
        }
    }

    /// A slot for handlers that replace a list of stacks, read back as an SNBT list.
    pub(crate) fn items_slot(&self) -> ItemsSlot {
        let (server, plugin) = self.resolved();
        let mut data = Box::new(ItemsData {
            server: server.clone(),
            plugin: plugin.clone(),
            value: None,
        });
        ItemsSlot {
            record: ItemsOut {
                #[allow(clippy::cast_possible_truncation, reason = "a small record")]
                size: size_of::<ItemsOut>() as u32,
                state: std::ptr::from_mut::<ItemsData>(&mut *data).cast(),
                set: set_items,
            },
            data,
        }
    }
}

/// A host location from one of the ABI.
pub(crate) fn from_location(l: abi::Location) -> crate::Location {
    crate::Location {
        world: l.world.index,
        pos: [l.pos.x, l.pos.y, l.pos.z],
        yaw: l.yaw,
        pitch: l.pitch,
    }
}

impl Drop for Conv<'_> {
    fn drop(&mut self) {
        let made = std::mem::take(&mut self.made);
        for stack in made {
            self.with(|server, caller| ItemsGlobal::release(server, caller, stack));
        }
    }
}

struct ItemsData {
    server: Option<Arc<dyn crate::ServerHost>>,
    plugin: Option<Arc<Plugin>>,
    value: Option<String>,
}

/// Collects the stacks a handler sets through an [`ItemsOut`], as an SNBT list.
pub(crate) struct ItemsSlot {
    record: ItemsOut,
    data: Box<ItemsData>,
}

impl ItemsSlot {
    /// The record handed to plugins.
    pub(crate) fn record(&self) -> *const ItemsOut {
        &raw const self.record
    }

    /// The stacks the handlers set last, as an SNBT list.
    pub(crate) fn take(self) -> Option<String> {
        let ItemsSlot { record, data } = self;
        let _ = record;
        data.value
    }
}

/// [`abi::ItemsSetFn`] of an [`ItemsSlot`]: the stacks are read during the call.
unsafe extern "C" fn set_items(state: *mut c_void, items: Items<ItemStack>) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the host passes its own slot as state for the dispatch.
        let Some(data) = (unsafe { state.cast::<ItemsData>().as_mut() }) else {
            return;
        };
        crate::events::bus::note_out_write();
        let (Some(server), Some(plugin)) = (data.server.as_ref(), data.plugin.as_ref()) else {
            return;
        };
        let caller = Caller::new(plugin);
        // SAFETY: the plugin passes `len` stacks valid for the call.
        let stacks = unsafe { items.as_slice() };
        let mut list = String::from("[");
        for &stack in stacks {
            let Ok(snbt) = ItemsGlobal::to_snbt(server.api(), &caller, stack) else {
                return;
            };
            if list.len() > 1 {
                list.push(',');
            }
            list.push_str(&snbt);
        }
        list.push(']');
        data.value = Some(list);
    }));
}
