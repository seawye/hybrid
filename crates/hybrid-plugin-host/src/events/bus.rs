//! Subscriptions and their dispatch.
//!
//! A subscription lands in the list of its event (built-in events by their kind, plugin events
//! by the index of their name), sorted by priority and load order. The lists are published as
//! an immutable snapshot ([`ArcSwap`]): a dispatch takes no lock. A dispatch lets the event
//! build its record once ([`Fire`]), runs the handlers on it in priority order and takes the
//! changes back.
//!
//! A handler is armed or rests (`events.set_armed`): a built-in kind is wanted while one of its
//! handlers is armed. The bus owns that state; a dispatch still calls every handler of its kind.

use crate::lockcheck::{CheckedMutex, CheckedRwLock};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, PoisonError};

use arc_swap::ArcSwap;
use hybrid_abi as abi;
use hybrid_abi::events::{self as ev, event};

use crate::api::events::convert::Conv;
use crate::context::CallCtx;
use crate::user::UserData;
use crate::{Inner, Plugin};

/// The kinds of the built-in events lie below this (`area << 8 | index`); each has a bit in the
/// subscription mask.
const MASK_BITS: u32 = 0x1000;

/// The most plugin event names.
const MAX_CUSTOM: usize = 1 << 16;

/// An event subscription.
#[derive(Clone, Debug)]
pub(crate) struct Subscriber {
    pub(crate) plugin: u32,
    /// Cached plugin handle to avoid `Inner::plugins` RwLock + `Arc::clone` on every event call.
    pub(crate) plugin_ref: Option<Arc<Plugin>>,
    pub(crate) priority: i32,
    /// [`ev::subscribe_flag`] bits.
    pub(crate) flags: u32,
    pub(crate) callback: ev::EventFn,
    pub(crate) user: Arc<UserData>,
    /// The handler's id for `events.unsubscribe`.
    pub(crate) id: u64,
    /// Whether the handler makes its kind wanted (`events.set_armed`); shared by the snapshots.
    pub(crate) armed: Arc<AtomicBool>,
}

/// Where a subscription is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    /// A built-in event, by its kind.
    Kind(usize),
    /// A plugin event, by the index of its name.
    Custom(usize),
}

impl Slot {
    /// The slot of a built-in event kind; `None` for a kind beyond the mask.
    pub(crate) fn of(kind: u32) -> Option<Slot> {
        (kind < MASK_BITS).then_some(Slot::Kind(kind as usize))
    }

    /// The mask bit that tells whether the slot has subscribers (built-in events only).
    fn mask_bit(self) -> Option<u32> {
        match self {
            Slot::Kind(kind) => u32::try_from(kind).ok(),
            Slot::Custom(_) => None,
        }
    }
}

/// The published subscriptions.
#[derive(Debug, Default)]
struct Table {
    kinds: Vec<Arc<[Subscriber]>>,
    custom: Vec<Arc<[Subscriber]>>,
}

impl Table {
    fn list(&self, slot: Slot) -> Option<&Arc<[Subscriber]>> {
        match slot {
            Slot::Kind(i) => self.kinds.get(i),
            Slot::Custom(i) => self.custom.get(i),
        }
        .filter(|l| !l.is_empty())
    }

    fn list_mut(&mut self, slot: Slot) -> &mut Arc<[Subscriber]> {
        let (lists, i) = match slot {
            Slot::Kind(i) => (&mut self.kinds, i),
            Slot::Custom(i) => (&mut self.custom, i),
        };
        if lists.len() <= i {
            lists.resize_with(i + 1, || Arc::from([]));
        }
        &mut lists[i]
    }
}

/// Bit `kind` is set when the built-in event kind has subscribers.
#[derive(Debug)]
struct Mask([AtomicU64; (MASK_BITS / 64) as usize]);

impl Default for Mask {
    fn default() -> Self {
        Mask(std::array::from_fn(|_| AtomicU64::new(0)))
    }
}

#[derive(Debug, Default)]
pub(crate) struct Events {
    /// The kinds with handlers.
    mask: Mask,
    /// The kinds with an armed handler: [`Events::wants`]. Written under `writer`.
    armed: Mask,
    /// The subscriptions; writers replace the snapshot under `writer`.
    table: ArcSwap<Table>,
    writer: CheckedMutex<()>,
    /// Names of the plugin events; index `i` is kind `FIRST_CUSTOM + i`.
    custom: CheckedRwLock<Vec<String>>,
    /// The last handler id handed out.
    next_id: AtomicU64,
    /// Entities whose removal event plugins want while no handler is armed.
    pub(crate) removal_watch: super::removal_watch::RemovalWatch,
    /// Suppresses server list player names while a ping handler plugin is reloading or stopping.
    pub(crate) ping_names: super::ping_names::PingNames,
}

impl Events {
    /// Whether a handler of the built-in `kind` is armed: hook points build the event only then.
    #[inline]
    pub(crate) fn wants(&self, kind: u32) -> bool {
        self.armed
            .0
            .get((kind / 64) as usize)
            .is_some_and(|m| m.load(Ordering::Acquire) & (1 << (kind % 64)) != 0)
    }

    /// The built-in kinds [`Self::wants`] is true for.
    pub(crate) fn wanted(&self) -> impl Iterator<Item = u32> + '_ {
        self.armed.0.iter().zip(0u32..).flat_map(|(word, at)| {
            let mut bits = word.load(Ordering::Acquire);
            std::iter::from_fn(move || {
                let bit = (bits != 0).then(|| bits.trailing_zeros())?;
                bits &= bits - 1;
                Some(at * 64 + bit)
            })
        })
    }

    /// Whether any plugin listens to any event (armed or not: a resting handler may be armed
    /// at any time).
    pub(crate) fn any(&self) -> bool {
        self.mask.0.iter().any(|m| m.load(Ordering::Relaxed) != 0)
    }

    /// Runs `f` with the subscribers of `slot`, holding the lock-free snapshot guard without
    /// cloning the `Arc<[Subscriber]>` refcount.
    #[inline]
    pub(crate) fn with_list<R>(&self, slot: Slot, f: impl FnOnce(&[Subscriber]) -> R) -> Option<R> {
        let table = self.table.load();
        table.list(slot).map(|list| f(list))
    }

    /// The index of a plugin event name, registered on first use (`limit` names at most).
    fn custom_index(&self, name: &str, limit: usize) -> Option<usize> {
        if let Some(i) = self.custom_index_of(name) {
            return (i < limit).then_some(i);
        }
        let mut custom = self.custom.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(i) = custom.iter().position(|n| n == name) {
            return (i < limit).then_some(i);
        }
        if custom.len() >= limit {
            return None;
        }
        custom.push(name.to_owned());
        Some(custom.len() - 1)
    }

    fn custom_index_of(&self, name: &str) -> Option<usize> {
        self.custom
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .position(|n| n == name)
    }

    /// The kind of a plugin event name, registered on first use.
    pub(crate) fn custom_kind(&self, name: &str) -> Option<u32> {
        let i = self.custom_index(name, MAX_CUSTOM)?;
        u32::try_from(i).ok().map(|i| event::FIRST_CUSTOM + i)
    }

    /// The slot of an already registered plugin event name.
    pub(crate) fn custom_slot_of(&self, name: &str) -> Option<Slot> {
        self.custom_index_of(name).map(Slot::Custom)
    }

    /// The name of a registered plugin event.
    pub(crate) fn custom_name(&self, index: usize) -> Option<String> {
        self.custom
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(index)
            .cloned()
    }

    /// Adds a subscription; its handler id.
    pub(crate) fn add(
        &self,
        plugin: &Arc<Plugin>,
        spec: &ev::SubscribeSpec,
    ) -> crate::api::Result<u64> {
        let slot = if spec.kind >= event::FIRST_CUSTOM {
            let i = usize::try_from(spec.kind - event::FIRST_CUSTOM)
                .ok()
                .filter(|&i| self.custom_name(i).is_some());
            Slot::Custom(i.ok_or_else(|| {
                crate::api::Error::not_found("no plugin event of that kind (events.kind_of)")
            })?)
        } else {
            Slot::of(spec.kind)
                .filter(|_| abi::meta::event_record(spec.kind).is_some())
                .ok_or_else(|| crate::api::Error::not_found("unknown event kind"))?
        };
        if !valid_flags(spec.flags) {
            return Err(crate::api::Error::invalid("unknown subscribe flags"));
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        self.insert(
            slot,
            Subscriber {
                plugin: plugin.local,
                plugin_ref: Some(Arc::clone(plugin)),
                priority: spec.priority,
                flags: spec.flags,
                callback: spec.run,
                user: Arc::new(UserData::new(
                    plugin,
                    spec.user,
                    spec.drop,
                    "dropping an event handler's data",
                )),
                id,
                armed: Arc::new(AtomicBool::new(true)),
            },
        );
        Ok(id)
    }

    /// `events.set_armed`: arms or rests a handler of a plugin; whether it exists. The kind's
    /// wanted bit is set again under the writer lock, so the last call wins.
    pub(crate) fn set_armed(&self, plugin: u32, id: u64, on: bool) -> bool {
        let _writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        let table = self.table.load();
        let kinds = table
            .kinds
            .iter()
            .enumerate()
            .map(|(i, l)| (Slot::Kind(i), l));
        let custom = table
            .custom
            .iter()
            .enumerate()
            .map(|(i, l)| (Slot::Custom(i), l));
        for (slot, list) in kinds.chain(custom) {
            let Some(handler) = list.iter().find(|s| s.plugin == plugin && s.id == id) else {
                continue;
            };
            handler.armed.store(on, Ordering::Relaxed);
            if let Some(bit) = slot.mask_bit() {
                let armed = list.iter().any(|s| s.armed.load(Ordering::Relaxed));
                self.armed.set(bit, armed);
            }
            return true;
        }
        false
    }

    fn insert(&self, slot: Slot, subscriber: Subscriber) {
        let _writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        let mut table = Table::clone_of(&self.table.load());
        let list = table.list_mut(slot);
        let mut subscribers = list.to_vec();
        // After every subscriber with a lower or equal priority, and among equal priorities
        // after earlier plugins.
        let key = (subscriber.priority, subscriber.plugin);
        let at = subscribers
            .iter()
            .position(|s| (s.priority, s.plugin) > key)
            .unwrap_or(subscribers.len());
        subscribers.insert(at, subscriber);
        *list = subscribers.into();
        self.table.store(Arc::new(table));
        if let Some(bit) = slot.mask_bit() {
            self.mask.set(bit, true);
            self.armed.set(bit, true);
        }
    }

    /// Removes a plugin's subscriptions (failed load, development reload).
    pub(crate) fn remove_plugin(&self, _inner: &Inner, plugin: u32) {
        self.retain(|_, s| s.plugin != plugin);
        self.removal_watch.drop_plugin(plugin);
    }

    /// Removes a handler of a plugin; whether it existed.
    pub(crate) fn remove_id(&self, plugin: u32, id: u64) -> bool {
        let mut found = false;
        self.retain(|_, s| {
            let hit = s.plugin == plugin && s.id == id;
            found |= hit;
            !hit
        });
        found
    }

    fn retain(&self, mut keep: impl FnMut(Slot, &Subscriber) -> bool) {
        let writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        let mut table = Table::clone_of(&self.table.load());
        for (lists, wrap) in [
            (&mut table.kinds, Slot::Kind as fn(usize) -> Slot),
            (&mut table.custom, Slot::Custom),
        ] {
            for (i, list) in lists.iter_mut().enumerate() {
                if list.iter().any(|s| !keep(wrap(i), s)) {
                    *list = list.iter().filter(|s| keep(wrap(i), s)).cloned().collect();
                }
            }
        }
        // The new masks are built aside and each word stored once: a reader never sees a kind
        // that keeps (armed) subscribers cleared.
        let mut mask = [0u64; (MASK_BITS / 64) as usize];
        let mut armed = mask;
        for (i, list) in table.kinds.iter().enumerate() {
            let Ok(bit) = u32::try_from(i) else { continue };
            let word = (bit / 64) as usize;
            if !list.is_empty()
                && let Some(w) = mask.get_mut(word)
            {
                *w |= 1 << (bit % 64);
            }
            if list.iter().any(|s| s.armed.load(Ordering::Relaxed))
                && let Some(w) = armed.get_mut(word)
            {
                *w |= 1 << (bit % 64);
            }
        }
        for (m, word) in self.mask.0.iter().zip(mask) {
            m.store(word, Ordering::Relaxed);
        }
        for (m, word) in self.armed.0.iter().zip(armed) {
            m.store(word, Ordering::Release);
        }
        let old = self.table.swap(Arc::new(table));
        drop(writer);
        // The removed handlers' data is dropped through their plugins outside the lock (a
        // plugin's drop may unsubscribe).
        drop(old);
    }
}

impl Mask {
    /// Sets or clears the bit of a built-in kind.
    fn set(&self, kind: u32, on: bool) {
        if let Some(m) = self.0.get((kind / 64) as usize) {
            let bit = 1 << (kind % 64);
            if on {
                m.fetch_or(bit, Ordering::Release);
            } else {
                m.fetch_and(!bit, Ordering::Release);
            }
        }
    }
}

impl Table {
    fn clone_of(table: &Table) -> Table {
        Table {
            kinds: table.kinds.clone(),
            custom: table.custom.clone(),
        }
    }
}

fn valid_flags(flags: u32) -> bool {
    use ev::subscribe_flag::{
        BATCH, BATCH_ONCE, CONCURRENT, IGNORE_CANCELLED, NESTED, NOT_SOLE, SOLE,
    };
    let known = IGNORE_CANCELLED | NESTED | CONCURRENT | BATCH | BATCH_ONCE | SOLE | NOT_SOLE;
    let sole_conflicts = IGNORE_CANCELLED | NOT_SOLE | BATCH;
    flags & !known == 0 && (flags & SOLE == 0 || flags & sole_conflicts == 0)
}

/// Whether a handler with `flags` runs where it `may_take` the rest of its dispatch or not
/// ([`ev::subscribe_flag::SOLE`], [`ev::subscribe_flag::NOT_SOLE`]).
fn runs_here(flags: u32, may_take: bool) -> bool {
    if flags & ev::subscribe_flag::SOLE != 0 {
        may_take
    } else if flags & ev::subscribe_flag::NOT_SOLE != 0 {
        !may_take
    } else {
        true
    }
}

/// The handlers of one run: called with the run's record.
pub(crate) type Handlers<'a> = &'a mut dyn FnMut(*mut abi::EventHeader);

/// An event: builds its record, runs the handlers on it and takes back what they changed
/// (`cancelled` too); `conv` converts names, states, worlds and items.
pub(crate) trait Fire {
    fn fire(&mut self, cancelled: &mut bool, conv: &mut Conv, handlers: Handlers<'_>);
}

impl<F: FnMut(&mut bool, &mut Conv, Handlers<'_>)> Fire for F {
    fn fire(&mut self, cancelled: &mut bool, conv: &mut Conv, handlers: Handlers<'_>) {
        self(cancelled, conv, handlers);
    }
}

/// Builds a record with `header`, runs the handlers on it and takes back `cancelled`; evaluates
/// to the record.
///
/// The record is laid out field by field in zeroed memory: its padding stays zero, so a change
/// of its bytes by the handlers counts as a change ([`note_out_write`], [`Inner::fire`]).
macro_rules! record {
    ($handlers:expr, $cancelled:expr, $kind:expr, $($ty:ident)::+ { $($field:ident $(: $value:expr)?),* $(,)? }) => {{
        let init = $($ty)::+ {
            header: hybrid_abi::EventHeader {
                #[allow(clippy::cast_possible_truncation, reason = "event records are small")]
                size: size_of::<$($ty)::+>() as u32,
                kind: $kind,
                cancelled: u32::from(*$cancelled),
            },
            $($field $(: $value)?),*
        };
        let mut slot = std::mem::MaybeUninit::<$($ty)::+>::uninit();
        let ptr = slot.as_mut_ptr();
        // SAFETY: `ptr` points to the slot, zeroed where it lies (`MaybeUninit::zeroed` returns
        // it by value, which loses the padding); every field is written before the bytes are
        // read or the handlers run and no field type has padding of its own, so all bytes are
        // initialised, and the record is plain data: its bitwise copy `before` is initialised
        // as well. The byte views do not outlive the comparison.
        let record = unsafe {
            ptr.write_bytes(0, 1);
            (&raw mut (*ptr).header).write(init.header);
            $((&raw mut (*ptr).$field).write(init.$field);)*
            let mut before = std::mem::MaybeUninit::<$($ty)::+>::uninit();
            std::ptr::copy_nonoverlapping(ptr.cast_const(), before.as_mut_ptr(), 1);
            ($handlers)(ptr.cast());
            let size = size_of::<$($ty)::+>();
            if std::slice::from_raw_parts(ptr.cast::<u8>(), size)
                != std::slice::from_raw_parts(before.as_ptr().cast::<u8>(), size)
            {
                $crate::events::bus::note_out_write();
            }
            slot.assume_init()
        };
        *$cancelled = record.header.cancelled != 0;
        record
    }};
}

pub(crate) use record;

pub(super) enum Scope<'a> {
    Local(Option<&'a mut dyn crate::api::World>),
    Global(&'a mut dyn crate::GlobalWorlds),
}

impl Inner {
    /// Delivers an event to the subscribers of its slot (`kind` for logs and crash
    /// attribution) except those of plugin `except`, in priority order; returns whether it
    /// ended cancelled.
    pub(crate) fn fire(
        &self,
        slot: Slot,
        kind: u32,
        world: Option<&mut dyn crate::api::World>,
        except: Option<u32>,
        cancelled: bool,
        event: &mut dyn Fire,
    ) -> bool {
        self.events
            .with_list(slot, |list| {
                self.fire_list(list, kind, Scope::Local(world), except, cancelled, event)
            })
            .unwrap_or(cancelled)
    }

    /// Delivers a batch record of `kind` ([`ev::subscribe_flag::BATCH`]) to the subscribers of
    /// `slot` when all of them are of one plugin and take batches; whether it did (`false`:
    /// nothing ran, the caller fires single events).
    pub(crate) fn fire_batch(
        &self,
        slot: Slot,
        kind: u32,
        world: Option<&mut dyn crate::api::World>,
        event: &mut dyn Fire,
    ) -> bool {
        self.events
            .with_list(slot, |list| {
                let Some(takers) = batch_takers(list.iter().map(|s| (s.plugin, s.flags))) else {
                    return false;
                };
                self.fire_list(
                    &list[..takers],
                    kind,
                    Scope::Local(world),
                    None,
                    false,
                    event,
                );
                true
            })
            .unwrap_or(false)
    }

    /// [`Inner::fire`] to the subscribers in `list`.
    pub(super) fn fire_list(
        &self,
        list: &[Subscriber],
        kind: u32,
        mut scope: Scope<'_>,
        except: Option<u32>,
        cancelled: bool,
        event: &mut dyn Fire,
    ) -> bool {
        let mut cancelled = cancelled;
        let Some(first) = list.first() else {
            return cancelled;
        };
        let here = match &mut scope {
            Scope::Local(world) => world.as_deref_mut().map(|w| w.handle()),
            Scope::Global(_) => None,
        };
        let mut conv = Conv::new(self, first.plugin, here);
        let mut handlers = |header: *mut abi::EventHeader| {
            // A handler of a nested dispatch must not see or end the outer one's take.
            let outer = TAKE.replace(Take::Closed);
            let sole = sole_from(list, except);
            for (i, subscriber) in list.iter().enumerate() {
                let may_take = i >= sole;
                if Some(subscriber.plugin) == except || !runs_here(subscriber.flags, may_take) {
                    continue;
                }
                if self.call_handler(kind, subscriber, &mut scope, header, may_take)
                    || subscriber.flags & ev::subscribe_flag::SOLE != 0
                {
                    break;
                }
            }
            TAKE.set(outer);
        };
        let before = cancelled;
        let out_writes = OUT_WRITES.with(Cell::get);
        event.fire(&mut cancelled, &mut conv, &mut handlers);
        if OUT_WRITES.with(Cell::get) != out_writes || cancelled != before {
            self.event_changes.fetch_add(1, Ordering::Relaxed);
        }
        cancelled
    }

    /// Runs one handler; whether it took the rest of the dispatch (`events.take_stages`,
    /// allowed when `last_plugin`: no other plugin's handler comes after it).
    fn call_handler(
        &self,
        kind: u32,
        subscriber: &Subscriber,
        scope: &mut Scope<'_>,
        header: *mut abi::EventHeader,
        last_plugin: bool,
    ) -> bool {
        let plugin_owned;
        let plugin: &Plugin = match subscriber.plugin_ref.as_deref() {
            Some(p) if !p.removed.load(Ordering::Relaxed) => p,
            Some(_) => return false,
            None => {
                let Some(p) = self.plugin(subscriber.plugin) else {
                    return false;
                };
                plugin_owned = p;
                &plugin_owned
            }
        };
        // SAFETY: `header` points to the live record of this dispatch.
        let cancelled = unsafe { (*header).cancelled };
        if cancelled != 0 && subscriber.flags & ev::subscribe_flag::IGNORE_CANCELLED != 0 {
            return false;
        }
        let mut ctx = match scope {
            Scope::Local(world) => CallCtx::new(crate::context::reborrow(world), plugin),
            Scope::Global(worlds) => {
                let mut ctx = CallCtx::event(*worlds, plugin);
                // Every world is lent and no player is borrowed: handlers may move players
                // between worlds at once.
                ctx.allow_transfer = matches!(
                    kind,
                    ev::event::PLAYER_GAME_MODE_CHANGE
                        | ev::event::PLAYER_CHAT
                        | ev::event::PLAYER_COMMAND
                        | ev::event::PLAYER_PLUGIN_MESSAGE
                        | ev::event::PLAYER_JOIN
                        | ev::event::PLAYER_LEAVE
                );
                ctx
            }
        };
        TAKE.set(if last_plugin {
            Take::Open(std::ptr::from_mut(&mut ctx).addr())
        } else {
            Take::Closed
        });
        let nested = subscriber.flags & ev::subscribe_flag::NESTED != 0;
        // Events on no owner may run without a serialized plugin's lock when it asks for it.
        let ownerless = matches!(
            kind,
            event::PLAYER_PRE_LOGIN
                | event::PLAYER_CONFIGURE
                | event::STRUCTURE_GENERATE
                | event::VOICE_CONNECTED
                | event::VOICE_DISCONNECTED
                | event::VOICE_SPEAK
        );
        let locked = !ownerless || subscriber.flags & ev::subscribe_flag::CONCURRENT == 0;
        let result = plugin.call_event(kind, nested, locked, &mut ctx, |ctx| {
            // SAFETY: the plugin's handler and user data live as long as its library (the data
            // as long as this snapshot); the record and context are valid for the call.
            unsafe { (subscriber.callback)(subscriber.user.ptr(), ctx.as_raw(), header) }
        });
        let outcome = if subscriber.priority >= abi::priority::MONITOR {
            // Monitors observe the outcome; they cannot change it.
            Some(cancelled)
        } else {
            plugin.fails_closed(result, kind).then_some(1)
        };
        if let Some(cancelled) = outcome {
            // SAFETY: as above.
            unsafe { (*header).cancelled = cancelled };
        }
        TAKE.replace(Take::Closed) == Take::Taken
    }
}

/// Whether the handler running on this thread may take the rest of its dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Take {
    /// No handler runs, or another plugin's handler comes after it.
    Closed,
    /// The handler with the context at this address may take the rest.
    Open(usize),
    /// It did: the dispatch ends after it.
    Taken,
}

/// How many of the subscribers (`(plugin, flags)` in priority order) a batch goes to: all, or
/// only the first with [`ev::subscribe_flag::BATCH_ONCE`]; `None` unless there are any, all of
/// one plugin and with [`ev::subscribe_flag::BATCH`].
fn batch_takers(mut subscribers: impl ExactSizeIterator<Item = (u32, u32)>) -> Option<usize> {
    let len = subscribers.len();
    let (plugin, flags) = subscribers.next()?;
    let batch = |f: u32| f & ev::subscribe_flag::BATCH != 0;
    if !batch(flags) || !subscribers.all(|(p, f)| p == plugin && batch(f)) {
        return None;
    }
    Some(if flags & ev::subscribe_flag::BATCH_ONCE != 0 {
        1
    } else {
        len
    })
}

/// The first index of `list` from which every handler still to run (`except`'s run not) is of
/// one plugin.
fn sole_from(list: &[Subscriber], except: Option<u32>) -> usize {
    let mut last = None;
    for (i, s) in list.iter().enumerate().rev() {
        if Some(s.plugin) == except {
            continue;
        }
        match last {
            None => last = Some(s.plugin),
            Some(p) if p != s.plugin => return i + 1,
            Some(_) => {}
        }
    }
    0
}

/// `events.take_stages`: ends the dispatch after the running handler with context `ctx` when
/// no other plugin's handler comes after it; whether it did.
pub(crate) fn take_stages(ctx: abi::Ctx) -> bool {
    TAKE.with(|take| {
        let open = take.get() == Take::Open(ctx.addr());
        if open {
            take.set(Take::Taken);
        }
        open
    })
}

thread_local! {
    /// The running handler's right to take the rest of its dispatch ([`take_stages`]).
    static TAKE: Cell<Take> = const { Cell::new(Take::Closed) };
    /// Changes of handlers to event records and writes into out records that change the
    /// simulation (items, command text) on this thread, to find events whose handlers changed
    /// something.
    static OUT_WRITES: Cell<u64> = const { Cell::new(0) };
}

/// A handler's event state on its thread ([`take_stages`], the changes it made), which a call
/// handed to the holder of the plugin's lock takes along (`Plugin::enter`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct CallState {
    take: Take,
    writes: u64,
}

impl CallState {
    /// This thread's state, for a call it hands to another thread.
    pub(crate) fn current() -> CallState {
        CallState {
            take: TAKE.get(),
            writes: 0,
        }
    }

    /// Takes over the state the call left on the other thread.
    pub(crate) fn resume(self) {
        TAKE.set(self.take);
        OUT_WRITES.with(|w| w.set(w.get().wrapping_add(self.writes)));
    }
}

/// Runs `f` with `state` as this thread's (a call another thread handed to it), and gives back
/// the state `f` left; this thread's own state stays as it was.
pub(crate) fn with_call_state<R>(state: CallState, f: impl FnOnce() -> R) -> (R, CallState) {
    let take = TAKE.replace(state.take);
    let writes = OUT_WRITES.get();
    let result = f();
    let after = CallState {
        take: TAKE.replace(take),
        writes: OUT_WRITES.get().wrapping_sub(writes),
    };
    OUT_WRITES.set(writes);
    (result, after)
}

/// Notes a handler's change of an event record or write into an out record that changes the
/// simulation.
pub(crate) fn note_out_write() {
    OUT_WRITES.with(|w| w.set(w.get().wrapping_add(1)));
}

impl crate::PluginHost {
    /// A count that grows with every plugin call that may have changed a world or a player
    /// (`[write]` functions and the `[global]` and `[host]` functions of
    /// [`crate::api::effects::CHANGES`]), every run of a plugin's generator or populator, every event whose handlers changed whether it is cancelled, a
    /// field of its record or an out record that changes the simulation (packet listeners
    /// need none: sessions record serverbound packets as the server got them, after them);
    /// it may also shrink (a reloaded plugin starts again from 0). For session recordings.
    pub fn interventions(&self) -> u64 {
        let plugins = self
            .inner
            .plugins
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        plugins
            .iter()
            .map(|p| p.writes.load(Ordering::Relaxed))
            .fold(
                self.inner.event_changes.load(Ordering::Relaxed),
                u64::wrapping_add,
            )
    }
}

#[cfg(test)]
mod tests {
    /// A batch goes to every handler of its one plugin, or to the first only with `BATCH_ONCE`;
    /// to none with a handler of another plugin or one without `BATCH`.
    /// Of a plugin's `SOLE` and `NOT_SOLE` handlers exactly one runs: the `SOLE` one where no
    /// other plugin's handler comes after it; `SOLE` takes no flag it contradicts.
    #[test]
    fn sole_and_not_sole_handlers_split_the_dispatches() {
        use hybrid_abi::events::subscribe_flag::{BATCH, IGNORE_CANCELLED, NESTED, NOT_SOLE, SOLE};
        for may_take in [false, true] {
            assert_eq!(super::runs_here(NESTED | SOLE, may_take), may_take);
            assert_eq!(super::runs_here(NESTED | NOT_SOLE, may_take), !may_take);
            assert!(super::runs_here(NESTED, may_take));
        }
        assert!(super::valid_flags(NESTED | SOLE) && super::valid_flags(NESTED | NOT_SOLE));
        for conflict in [IGNORE_CANCELLED, NOT_SOLE, BATCH] {
            assert!(!super::valid_flags(SOLE | conflict));
        }
    }

    #[test]
    fn batches_go_to_the_first_handler_with_batch_once() {
        use hybrid_abi::events::subscribe_flag::{BATCH, BATCH_ONCE, NESTED};
        let takers = |s: &[(u32, u32)]| super::batch_takers(s.iter().copied());
        let once = BATCH | BATCH_ONCE | NESTED;
        assert_eq!(takers(&[]), None);
        assert_eq!(takers(&[(1, BATCH); 6]), Some(6));
        assert_eq!(takers(&[(1, once); 6]), Some(1));
        assert_eq!(takers(&[(1, once), (2, once)]), None);
        assert_eq!(takers(&[(1, once), (1, NESTED)]), None);
        assert_eq!(takers(&[(1, NESTED), (1, once)]), None);
    }

    /// A kind is wanted while one of its handlers is armed; a resting handler keeps it
    /// subscribed (`any`), and an unknown handle or another plugin's changes nothing.
    #[test]
    fn a_kind_is_wanted_while_one_of_its_handlers_is_armed() {
        use super::{Events, Slot, Subscriber};
        use hybrid_abi::events::event::{ENTITY_DAMAGE, ENTITY_TARGET};
        extern "C" fn run(
            _: *mut std::ffi::c_void,
            _: hybrid_abi::Ctx,
            _: *mut hybrid_abi::EventHeader,
        ) -> hybrid_abi::Status {
            hybrid_abi::status::OK
        }
        let events = Events::default();
        let add = |plugin, id, kind| {
            let slot = Slot::of(kind).expect("a built-in kind");
            events.insert(
                slot,
                Subscriber {
                    plugin,
                    plugin_ref: None,
                    priority: 0,
                    flags: 0,
                    callback: run,
                    user: std::sync::Arc::new(crate::user::UserData::none()),
                    id,
                    armed: std::sync::Arc::new(true.into()),
                },
            );
        };
        add(1, 1, ENTITY_DAMAGE);
        add(1, 2, ENTITY_DAMAGE);
        add(2, 3, ENTITY_TARGET);
        assert!(events.wants(ENTITY_DAMAGE) && events.wants(ENTITY_TARGET));
        assert!(events.set_armed(1, 1, false));
        assert!(events.wants(ENTITY_DAMAGE), "handler 2 is armed");
        assert!(!events.set_armed(2, 2, false), "another plugin's handle");
        assert!(!events.set_armed(1, 9, false), "no such handle");
        assert!(events.set_armed(1, 2, false));
        assert!(!events.wants(ENTITY_DAMAGE));
        assert!(events.wants(ENTITY_TARGET) && events.any());
        assert!(events.set_armed(2, 3, false));
        assert!(!events.wants(ENTITY_TARGET));
        assert!(events.any(), "resting handlers are still subscribed");
        // Removing a resting handler keeps the others resting; a new handler is armed.
        assert!(events.remove_id(1, 1));
        assert!(!events.wants(ENTITY_DAMAGE));
        add(3, 4, ENTITY_DAMAGE);
        assert!(events.wants(ENTITY_DAMAGE));
        assert!(events.remove_id(3, 4));
        assert!(!events.wants(ENTITY_DAMAGE));
        assert!(events.set_armed(1, 2, true));
        assert!(events.wants(ENTITY_DAMAGE));
        assert!(events.remove_id(1, 2) && events.remove_id(2, 3));
        assert!(!events.any());
    }

    /// Every built-in event kind has a bit in the subscription mask.
    #[test]
    fn every_kind_is_below_the_mask() {
        for r in hybrid_abi::meta::EVENT_RECORDS {
            assert!(r.kind < super::MASK_BITS, "kind {:#x}", r.kind);
        }
    }
}
