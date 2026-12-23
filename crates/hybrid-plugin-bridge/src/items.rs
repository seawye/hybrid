//! `hybrid.items` for plugins: item stack handles.
//!
//! The host keeps the stacks plugins hold in [`Stacks`]; a handle names a slot of one of its
//! shards and the slot's generation, so a released handle is refused even when its slot holds
//! another stack again. Plugins own the handles `create`, `copy` and the `from_*` functions
//! give out until they `release` them; [`item_stack::EMPTY`] is the empty stack and needs no
//! release.

use hybrid_data::names;
use hybrid_plugin_host::lockcheck::CheckedMutex;
use std::cell::Cell;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicUsize, Ordering};

use hybrid_abi::{DataValue, ItemStack as Handle, Key, item_stack, key, status};
use hybrid_game::item::ItemStack;
use hybrid_nbt::{Compound, Tag};
use hybrid_plugin_host::api::persistent;
use hybrid_plugin_host::api::{Caller, Error, ItemsGlobal, Result, keys};
use hybrid_protocol::components_nbt as conv;

use super::Services;

/// Shards of the store (a power of two): threads take stacks from different shards.
const SHARDS: usize = 16;
const SHARD_BITS: u32 = SHARDS.trailing_zeros();
/// Stacks one shard holds at most: plugins that never release their stacks cannot grow the
/// server's memory without bound.
const SHARD_SLOTS: usize = 1 << 16;
/// The largest count of a stack (a hundred stacks of 99, as `/give` takes).
pub const MAX_COUNT: u32 = 9900;

/// The item stacks plugins hold, by handle.
#[derive(Debug)]
pub struct Stacks {
    journal: Option<std::sync::Arc<hybrid_storage::journal::Journal>>,
    shards: [CheckedMutex<Shard>; SHARDS],
    next_shard: AtomicUsize,
    /// The containers of plugin menus (`inventories.create_container`).
    pub containers: super::inventories::Containers,
    /// The structure templates plugins hold (`structures.load`, `capture`, `find`).
    pub templates: super::structures::Templates,
    pub(super) drafts: super::prepared::Drafts,
    /// The server, for the events a level's own hooks fire ([`crate::WorldHooks`]).
    pub(super) frame: std::sync::OnceLock<std::sync::Weak<dyn super::PluginFrame>>,
}

#[derive(Debug, Default)]
struct Shard {
    slots: Vec<Slot>,
    free: Vec<u32>,
}

#[derive(Debug)]
struct Slot {
    generation: u32,
    stack: Option<ItemStack>,
}

impl Default for Stacks {
    fn default() -> Self {
        Self::new(None)
    }
}

impl Stacks {
    pub(super) fn new(journal: Option<std::sync::Arc<hybrid_storage::journal::Journal>>) -> Self {
        Stacks {
            journal,
            shards: std::array::from_fn(|_| CheckedMutex::new("items.shard", Shard::default())),
            next_shard: AtomicUsize::new(0),
            containers: super::inventories::Containers::default(),
            templates: super::structures::Templates::default(),
            drafts: super::prepared::Drafts::default(),
            frame: std::sync::OnceLock::new(),
        }
    }
}

thread_local! {
    /// The shard this thread puts new stacks into.
    static HOME: Cell<Option<usize>> = const { Cell::new(None) };
}

impl Stacks {
    // A plugin can debit and credit in separate calls, even with freshly created handles.
    // Keep each side out of local saves from its first write through the joint cut.
    pub(super) fn link_inventory(&self, world: u32) {
        if let Some(journal) = &self.journal
            && let Ok(id) = u16::try_from(world)
        {
            journal.link(id);
        }
    }

    fn home(&self) -> usize {
        HOME.get().unwrap_or_else(|| {
            let shard = self.next_shard.fetch_add(1, Ordering::Relaxed) % SHARDS;
            HOME.set(Some(shard));
            shard
        })
    }

    fn shard(&self, index: usize) -> hybrid_plugin_host::lockcheck::CheckedMutexGuard<'_, Shard> {
        self.shards[index % SHARDS]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// A handle of `stack`; the empty stack is [`item_stack::EMPTY`].
    pub fn insert(&self, stack: ItemStack) -> Result<Handle> {
        if stack.is_empty() {
            return Ok(item_stack::EMPTY);
        }
        let home = self.home();
        let mut shard = self.shard(home);
        let index = match shard.free.pop() {
            Some(index) => index,
            None if shard.slots.len() < SHARD_SLOTS => {
                shard.slots.push(Slot {
                    generation: 0,
                    stack: None,
                });
                u32::try_from(shard.slots.len() - 1).map_err(|_| Error::code(status::LIMIT))?
            }
            None => {
                return Err(Error::new(
                    status::LIMIT,
                    "too many item stacks are held; release the ones no longer needed",
                ));
            }
        };
        let slot = shard
            .slots
            .get_mut(index as usize)
            .ok_or_else(|| Error::code(status::ERROR))?;
        slot.generation = slot.generation.wrapping_add(1).max(1);
        slot.stack = Some(stack);
        let low = (u64::from(index) << SHARD_BITS) | home as u64;
        Ok((u64::from(slot.generation) << 32) | low)
    }

    /// Runs `f` with the stack of a handle (the empty stack for [`item_stack::EMPTY`]).
    pub fn with<R>(&self, handle: Handle, f: impl FnOnce(&mut ItemStack) -> R) -> Result<R> {
        if handle == item_stack::EMPTY {
            return Ok(f(&mut ItemStack::default()));
        }
        let (shard, index, generation) = parts(handle);
        let mut shard = self.shard(shard);
        match shard.slots.get_mut(index) {
            Some(Slot {
                generation: g,
                stack: Some(stack),
            }) if *g == generation => Ok(f(stack)),
            _ => Err(Error::not_found("unknown or released item stack")),
        }
    }

    /// A copy of the stack of a handle.
    pub fn get(&self, handle: Handle) -> Result<ItemStack> {
        self.with(handle, |stack| stack.clone())
    }

    /// Frees a handle.
    pub fn release(&self, handle: Handle) -> Result<()> {
        if handle == item_stack::EMPTY {
            return Ok(());
        }
        let (index_shard, index, generation) = parts(handle);
        let mut shard = self.shard(index_shard);
        match shard.slots.get_mut(index) {
            Some(slot) if slot.generation == generation && slot.stack.is_some() => {
                slot.stack = None;
                let index = u32::try_from(index).map_err(|_| Error::code(status::ERROR))?;
                shard.free.push(index);
                Ok(())
            }
            _ => Err(Error::not_found("unknown or released item stack")),
        }
    }
}

/// Shard, slot index and generation of a handle.
fn parts(handle: Handle) -> (usize, usize, u32) {
    let low = handle & 0xffff_ffff;
    let shard = usize::try_from(low & (SHARDS as u64 - 1)).unwrap_or(0);
    let index = usize::try_from(low >> SHARD_BITS).unwrap_or(usize::MAX);
    let generation = u32::try_from(handle >> 32).unwrap_or(0);
    (shard, index, generation)
}

/// A stack from its compound as `/give` and Vanilla's codec write it (`{}` and air: the empty
/// stack); [`status::INVALID_ARGUMENT`] for an unknown item.
pub fn stack_of(item: &Compound) -> Result<ItemStack> {
    if item.is_empty() || item.get("id").and_then(Tag::as_str) == Some(names::item::AIR) {
        return Ok(ItemStack::EMPTY);
    }
    let stack = hybrid_game::inventory::stack_from_nbt(item);
    if stack.is_empty() {
        return Err(Error::invalid("unknown item"));
    }
    Ok(stack)
}

/// Inputs above this length are checked for values that would be dropped: a string this long
/// has no binary form.
const CHECKED_LEN: usize = 65_535;

/// [`stack_of`] for `len` bytes of a plugin: a large item (a full container, a plugin's stored
/// items) reads whole or fails, so that a component that does not convert never leaves an
/// emptied container behind.
pub(super) fn plugin_stack(item: &Compound, len: usize) -> Result<ItemStack> {
    if len > CHECKED_LEN
        && let Some(components) = item.get("components").and_then(Tag::as_compound)
    {
        strict_patch(components)?;
    }
    stack_of(item)
}

/// The compound of a stack (`{}` for the empty stack).
pub fn compound_of(stack: &ItemStack) -> Compound {
    if stack.is_empty() {
        Compound::new()
    } else {
        hybrid_game::inventory::stack_to_nbt(stack)
    }
}

/// The persistent data of an item as Paper stores it: `components."minecraft:custom_data"
/// .PublicBukkitValues`.
const CUSTOM_DATA: &str = names::data_component_type::CUSTOM_DATA;
const PUBLIC_VALUES: &str = "PublicBukkitValues";

fn item_values(item: &Compound) -> Option<&Compound> {
    match item
        .get("components")?
        .as_compound()?
        .get(CUSTOM_DATA)?
        .as_compound()?
        .get(PUBLIC_VALUES)?
    {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}

/// Changes a stack's persistent data and drops empty containers again.
fn edit_values(stack: &mut ItemStack, f: impl FnOnce(&mut Compound) -> Result<()>) -> Result<()> {
    if stack.is_empty() {
        return Err(Error::invalid("the empty stack has no data"));
    }
    let mut item = hybrid_game::inventory::stack_to_nbt(stack);
    let mut components = match item.remove("components") {
        Some(Tag::Compound(c)) => c,
        _ => Compound::new(),
    };
    let mut custom = match components.remove(CUSTOM_DATA) {
        Some(Tag::Compound(c)) => c,
        _ => Compound::new(),
    };
    let mut values = match custom.remove(PUBLIC_VALUES) {
        Some(Tag::Compound(c)) => c,
        _ => Compound::new(),
    };
    f(&mut values)?;
    if !values.is_empty() {
        custom.insert(PUBLIC_VALUES.to_owned(), Tag::Compound(values));
    }
    if !custom.is_empty() {
        components.insert(CUSTOM_DATA.to_owned(), Tag::Compound(custom));
    }
    if !components.is_empty() {
        item.insert("components".to_owned(), Tag::Compound(components));
    }
    let count = stack.count;
    *stack = hybrid_game::inventory::stack_from_nbt(&item);
    stack.count = count;
    Ok(())
}

/// A persistent component type by name (transient components are no plugin data).
fn component_type(name: &str) -> Result<u16> {
    conv::type_by_name(name)
        .filter(|&t| !conv::is_transient(t))
        .ok_or_else(|| Error::invalid(format!("{name} is no persistent item component")))
}

/// `ItemStack.get(type)` (its patch over its type's defaults) in the persistent form; `None`
/// when the stack has no such component.
pub(super) fn component_of(stack: &ItemStack, name: &str) -> Result<Option<Tag>> {
    let type_id = component_type(name)?;
    if stack.patch().is_some_and(|p| p.is_removed(type_id)) {
        return Ok(None);
    }
    let wire = match stack.component(type_id) {
        Some(wire) => Some(std::borrow::Cow::Borrowed(wire)),
        None => hybrid_item::item_nbt::default_component(stack.item, type_id),
    };
    Ok(wire.and_then(|w| hybrid_item::item_nbt::component_to_nbt(type_id, &w)))
}

/// `ItemStack.set(type, value)` (the value read by the component's codec; a value equal to
/// the default leaves no patch entry) or `remove(type)` (a default is marked removed).
pub(super) fn set_component_of(
    stack: &mut ItemStack,
    name: &str,
    value: Option<&Tag>,
) -> Result<()> {
    let type_id = component_type(name)?;
    match value {
        Some(tag) => {
            let wire = hybrid_item::item_nbt::component_from_nbt(type_id, tag)
                .ok_or_else(|| Error::invalid(format!("not a valid {name}")))?;
            stack.set_component(type_id, wire);
        }
        None => stack.remove_component(type_id),
    }
    Ok(())
}

fn key_of(namespace: &str, key: &str) -> Result<String> {
    persistent::qualified_key(namespace, key)
        .ok_or_else(|| Error::invalid("the key is no resource location"))
}

fn checked_count(count: u32) -> Result<i32> {
    if count > MAX_COUNT {
        return Err(Error::invalid(format!("counts go up to {MAX_COUNT}")));
    }
    i32::try_from(count).map_err(|_| Error::invalid("count out of range"))
}

/// A plugin's SNBT compound (empty text: an empty compound) of any length: whatever the host
/// hands out it takes back.
pub(super) fn snbt_compound(snbt: &str) -> Result<Compound> {
    if snbt.trim().is_empty() {
        return Ok(Compound::new());
    }
    hybrid_nbt::snbt::parse_compound(snbt).map_err(|e| Error::invalid(format!("SNBT: {e}")))
}

impl ItemsGlobal for Services {
    fn create(&self, _caller: &Caller<'_>, kind: Key, count: u32) -> Result<Handle> {
        let name = keys::require(kind)?;
        let item = hybrid_data::item::ItemId::by_name(name)
            .ok_or_else(|| Error::not_found(format!("unknown item {name}")))?;
        self.stacks
            .insert(ItemStack::new(item.0, checked_count(count)?))
    }

    fn from_snbt(&self, _caller: &Caller<'_>, snbt: &str) -> Result<Handle> {
        self.stacks
            .insert(plugin_stack(&snbt_compound(snbt)?, snbt.len())?)
    }

    fn to_snbt(&self, _caller: &Caller<'_>, stack: Handle) -> Result<String> {
        let item = compound_of(&self.stacks.get(stack)?);
        Ok(hybrid_nbt::snbt::to_string(&Tag::Compound(item)))
    }

    fn from_nbt(&self, _caller: &Caller<'_>, nbt: &[u8]) -> Result<Handle> {
        self.stacks
            .insert(plugin_stack(&read_nbt(nbt)?, nbt.len())?)
    }

    fn to_nbt(&self, _caller: &Caller<'_>, stack: Handle) -> Result<Vec<u8>> {
        named_nbt(&compound_of(&self.stacks.get(stack)?))
    }

    fn copy(&self, _caller: &Caller<'_>, stack: Handle) -> Result<Handle> {
        self.stacks.insert(self.stacks.get(stack)?)
    }

    fn release(&self, _caller: &Caller<'_>, stack: Handle) -> Result<()> {
        self.stacks.release(stack)
    }

    fn kind(&self, _caller: &Caller<'_>, stack: Handle) -> Result<Key> {
        let item = self
            .stacks
            .with(stack, |s| (!s.is_empty()).then_some(s.item))?;
        match item {
            Some(item) => keys::intern(hybrid_data::item::ItemId(item).name()),
            None => Ok(key::NONE),
        }
    }

    fn count(&self, _caller: &Caller<'_>, stack: Handle) -> Result<u32> {
        self.stacks
            .with(stack, |s| u32::try_from(s.count.max(0)).unwrap_or(0))
    }

    fn set_count(&self, _caller: &Caller<'_>, stack: Handle, count: u32) -> Result<()> {
        let count = checked_count(count)?;
        if stack == item_stack::EMPTY {
            return Err(Error::invalid("the empty stack has no count"));
        }
        self.stacks.with(stack, |s| s.count = count)
    }

    fn same(&self, _caller: &Caller<'_>, a: Handle, b: Handle) -> Result<bool> {
        let a = self.stacks.get(a)?;
        self.stacks.with(b, |b| a.same_item_same_components(b))
    }

    fn component(&self, _caller: &Caller<'_>, stack: Handle, name: &str) -> Result<String> {
        let stack = self.stacks.get(stack)?;
        if stack.is_empty() {
            return Err(Error::not_found("the empty stack has no components"));
        }
        component_of(&stack, name)?
            .map(|tag| hybrid_nbt::snbt::to_string(&tag))
            .ok_or_else(|| Error::not_found("the stack has no such component"))
    }

    fn set_component(
        &self,
        _caller: &Caller<'_>,
        stack: Handle,
        name: &str,
        snbt: &str,
    ) -> Result<()> {
        let value = if snbt.trim().is_empty() {
            None
        } else {
            Some(hybrid_nbt::snbt::parse(snbt).map_err(|e| Error::invalid(format!("SNBT: {e}")))?)
        };
        self.stacks.with(stack, |s| {
            if s.is_empty() {
                return Err(Error::invalid("the empty stack has no components"));
            }
            set_component_of(s, name, value.as_ref())
        })?
    }

    fn data(
        &self,
        caller: &Caller<'_>,
        stack: Handle,
        key: &str,
        out: &mut dyn FnMut(&DataValue),
    ) -> Result<()> {
        let key = key_of(caller.id(), key)?;
        let item = compound_of(&self.stacks.get(stack)?);
        let tag = item_values(&item)
            .and_then(|v| v.get(&key))
            .ok_or_else(|| Error::not_found("no such data"))?;
        let (kind, bytes) = persistent::bytes_of(tag);
        out(&DataValue {
            kind,
            bytes: hybrid_abi::Bytes {
                ptr: bytes.as_ptr(),
                len: bytes.len(),
            },
        });
        Ok(())
    }

    fn set_data(
        &self,
        caller: &Caller<'_>,
        stack: Handle,
        key: &str,
        value: &DataValue,
    ) -> Result<()> {
        let key = key_of(caller.id(), key)?;
        let bytes = if value.bytes.len == 0 || value.bytes.ptr.is_null() {
            &[][..]
        } else {
            // SAFETY: the plugin passes `len` readable bytes, valid for the call.
            unsafe { value.bytes.as_slice() }
        };
        let tag =
            persistent::tag(value.kind, bytes).ok_or_else(|| Error::invalid("invalid value"))?;
        self.stacks.with(stack, |s| {
            edit_values(s, |values| {
                if values.get(&key).is_none()
                    && values.len() >= hybrid_abi::data_limits::MAX_KEYS as usize
                {
                    return Err(Error::new(status::LIMIT, "too many data keys"));
                }
                values.insert(key, tag);
                Ok(())
            })
        })?
    }

    fn remove_data(&self, caller: &Caller<'_>, stack: Handle, key: &str) -> Result<()> {
        let key = key_of(caller.id(), key)?;
        self.stacks.with(stack, |s| {
            if s.is_empty() {
                return Ok(());
            }
            edit_values(s, |values| {
                values.remove(&key);
                Ok(())
            })
        })?
    }

    fn data_keys(
        &self,
        _caller: &Caller<'_>,
        stack: Handle,
        out: &mut dyn FnMut(&hybrid_abi::Str),
    ) -> Result<()> {
        let item = compound_of(&self.stacks.get(stack)?);
        for (key, _) in item_values(&item).iter().flat_map(|v| v.iter()) {
            out(&hybrid_abi::Str::new(key));
        }
        Ok(())
    }

    fn enchant_with_levels(
        &self,
        _caller: &Caller<'_>,
        stack: Handle,
        levels: i32,
        treasure: bool,
        seed: i64,
    ) -> Result<Handle> {
        let item = self.stacks.get(stack)?;
        let data = self.game_data()?;
        let mut random = hybrid_base::random::LegacyRandom::new(seed);
        let enchanted = hybrid_game::enchant::enchant_with_levels(
            &data.enchanting,
            &mut random,
            &item,
            levels,
            treasure,
        );
        self.stacks.insert(enchanted)
    }

    fn damage_item(
        &self,
        _caller: &Caller<'_>,
        stack: Handle,
        amount: i32,
        infinite: bool,
    ) -> Result<Handle> {
        let game_data_arc = self.game_data().ok();
        let game_data = game_data_arc.as_deref();
        let mut item = self.stacks.get(stack)?;
        // `hurtAndBreak` draws from the level's random; any random gives Vanilla's odds.
        let seed = hybrid_platform::time::wall()
            .duration_since(hybrid_platform::time::UNIX_EPOCH)
            .map_or(0, |d| {
                i64::from(d.subsec_nanos()) ^ i64::try_from(d.as_secs()).unwrap_or(0)
            });
        let mut random = hybrid_base::random::LegacyRandom::new(seed);
        let change =
            hybrid_game::durability::change(game_data, &item, amount, infinite, &mut random);
        if change != 0 {
            let damage = hybrid_game::item::damage(&item).saturating_add(change);
            hybrid_game::durability::apply(&mut item, damage);
        }
        self.stacks.insert(item)
    }

    fn fuel_ticks(&self, _caller: &Caller<'_>, stack: Handle) -> Result<i32> {
        let item = self.stacks.get(stack)?;
        let data = self.game_data()?;
        Ok(data.recipes.fuel(&item, false).map_or(0, |f| f.burn_time))
    }

    fn components(&self, _caller: &Caller<'_>, stack: Handle) -> Result<Vec<u8>> {
        let components = self.stacks.with(stack, |s| {
            s.patch()
                .map(|p| hybrid_item::item_nbt::patch_to_nbt(p).0)
                .unwrap_or_default()
        })?;
        named_nbt(&components)
    }

    fn set_components(&self, _caller: &Caller<'_>, stack: Handle, nbt: &[u8]) -> Result<()> {
        let patch = strict_patch(&read_nbt(nbt)?)?;
        self.stacks.with(stack, |s| {
            if s.is_empty() {
                return Err(Error::invalid("the empty stack has no components"));
            }
            // Transient components (no persistent form) are no plugin data: they stay.
            let mut new = patch;
            if let Some(old) = s.patch() {
                for (t, v) in old.added.iter().filter(|(t, _)| conv::is_transient(*t)) {
                    new.set(*t, v.clone());
                }
            }
            s.patch = (!new.is_empty()).then(|| Box::new(new));
            s.normalize();
            Ok(())
        })?
    }

    fn reset_component(&self, _caller: &Caller<'_>, stack: Handle, name: &str) -> Result<()> {
        let type_id = component_type(name)?;
        self.stacks.with(stack, |s| {
            if s.is_empty() {
                return Err(Error::invalid("the empty stack has no components"));
            }
            if let Some(p) = s.patch.as_deref_mut() {
                p.unset(type_id);
                p.removed.retain(|&t| t != type_id);
                if p.is_empty() {
                    s.patch = None;
                }
            }
            Ok(())
        })?
    }

    fn wire_len(&self, _caller: &Caller<'_>, wire: &[u8]) -> Result<u32> {
        let mut r = hybrid_protocol::codec::Reader::new(wire);
        ItemStack::decode_plain(&mut r).map_err(|e| Error::invalid(format!("item stack: {e}")))?;
        u32::try_from(wire.len() - r.remaining()).map_err(|_| Error::invalid("item stack too long"))
    }

    fn from_wire(&self, _caller: &Caller<'_>, wire: &[u8]) -> Result<Handle> {
        let mut r = hybrid_protocol::codec::Reader::new(wire);
        let stack = ItemStack::decode_plain(&mut r)
            .map_err(|e| Error::invalid(format!("item stack: {e}")))?;
        if r.remaining() != 0 {
            return Err(Error::invalid("bytes after the item stack"));
        }
        self.stacks.insert(stack)
    }

    fn to_wire(&self, _caller: &Caller<'_>, stack: Handle) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        hybrid_protocol::codec::Encode::encode(&self.stacks.get(stack)?, &mut out);
        Ok(out)
    }
}

/// A compound as uncompressed binary NBT with an empty name.
pub(super) fn named_nbt(c: &Compound) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    hybrid_nbt::write::write_named("", c, &mut out)
        .map_err(|e| Error::new(status::ERROR, format!("NBT: {e}")))?;
    Ok(out)
}

/// Uncompressed binary NBT of a plugin: a named root compound. Its size alone bounds what is
/// read: whatever the host hands out it takes back.
pub(super) fn read_nbt(nbt: &[u8]) -> Result<Compound> {
    let mut input = nbt;
    let mut budget = hybrid_nbt::Budget::input(nbt.len());
    hybrid_nbt::read::read_named(&mut input, &mut budget)
        .map_err(|e| Error::invalid(format!("NBT: {e}")))
}

/// A persistent component patch (`DataComponentPatch.CODEC`) every entry of which reads.
pub(super) fn strict_patch(components: &Compound) -> Result<hybrid_protocol::item::ComponentPatch> {
    for (key, value) in components.iter() {
        let name = key.strip_prefix('!').unwrap_or(key);
        let type_id = component_type(name)?;
        if !key.starts_with('!')
            && hybrid_item::item_nbt::component_from_nbt(type_id, value).is_none()
        {
            return Err(Error::invalid(format!("not a valid {name}")));
        }
    }
    Ok(hybrid_item::item_nbt::patch_from_nbt(components))
}
