//! W, write-behind: the writes a plugin makes to its own world inside a hook that lends the
//! world read-only (`docs/architecture/plugin-world-access.md`, "W").
//!
//! Each world owns one [`WriteBehind`] (the bridge keeps it in the world's slot). A `[write]`
//! call the hook's view cannot make at once is queued there with its arguments copied
//! ([`keep`]) and answered at once; the world applies the queue at its next apply point, where
//! its owner holds the whole world again and no borrow of the step is alive ([`WriteBehind::apply`]).
//! Until then reads of the same world see the queued writes ([`overlay`]).
//!
//! A taking write (an entity removed, an inventory slot replaced) records what it takes
//! ([`Take`]) and that subject's stamp when it is called; when the rest of the step changed the
//! subject before the apply point, the write fails and so does every later write of the same
//! callback, with one error line naming the plugin: a plugin never hands out something for a
//! subject the game consumed first.

pub mod keep;
pub mod overlay;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hybrid_abi::{self as abi, BlockPos, Uuid, WorldHandle};

use super::{Result, Subject, World};
use crate::lockcheck::CheckedMutex;
use keep::CallArgs;

pub use overlay::{Aspect, Seen};

/// A queued write: the bridge's write function with its own copies of the arguments. It lends
/// them to each run, so a write a world could not make (`WRONG_OWNER`) runs again later.
pub type QueuedWrite = Box<dyn FnMut(&mut dyn World) -> Result<()> + Send>;

/// What a taking write takes, checked when it is applied ([`super::Owned::stamp`]).
#[derive(Clone, Debug)]
pub enum Take {
    /// An entity, by its identity and generation.
    Entity(Uuid),
    /// A named slot of an entity's inventory.
    Slot(Uuid, String),
    /// `count` slots of a holder from `first`.
    Slots(abi::inventories::Holder, u32, u32),
    /// A block.
    Block(WorldHandle, BlockPos),
}

/// One queued write.
struct Write {
    /// Its place in the order of the world's writes.
    seq: u64,
    /// What it writes to.
    subject: Subject,
    /// The plugin that made it.
    plugin: abi::PluginId,
    /// The callback that made it: a failed take drops the callback's later writes.
    callback: u64,
    /// What it takes and the stamp the subject had when the plugin made the write.
    take: Option<(Take, u64)>,
    /// What it changes, with the stamp each had when the plugin made the write (`None` when a
    /// queued write changed it before, or the world cannot tell): the game changing one later in
    /// its step wins, as it would after the write on Paper.
    guard: Vec<(Aspect, Option<u64>)>,
    apply: QueuedWrite,
}

/// The queue and its overlay, under the lock of [`WriteBehind`].
#[derive(Default)]
struct PluginWrites {
    writes: Vec<Write>,
    overlay: overlay::Overlay,
    /// Entities a queued spawn adds: writes to them wait for the spawn.
    drafts: rustc_hash::FxHashSet<u128>,
    /// The order number of the next write.
    next: u64,
}

/// One world's plugin writes waiting for its next apply point. The world owns it; any thread
/// that holds the world (its owner, or a caller the owner lends it to) queues into it.
pub struct WriteBehind {
    /// Whether a write waits: what reads check before they look at the overlay.
    pending: AtomicBool,
    /// The world's flag of due apply points, set with each queued write.
    due: Arc<AtomicBool>,
    queue: CheckedMutex<PluginWrites>,
}

impl WriteBehind {
    /// The queue of a world whose apply points check `due`.
    pub fn new(due: Arc<AtomicBool>) -> WriteBehind {
        WriteBehind {
            pending: AtomicBool::new(false),
            due,
            queue: CheckedMutex::new("the plugin writes of a world", PluginWrites::default()),
        }
    }
}

impl std::fmt::Debug for WriteBehind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WriteBehind")
            .field("pending", &self.is_pending())
            .finish_non_exhaustive()
    }
}

/// At most this many rounds per apply point: writes that events of applied writes queue again
/// apply in the next round; a plugin that answers every write with another one stops here.
const MAX_ROUNDS: usize = 64;

impl WriteBehind {
    /// Whether writes wait for the apply point.
    pub fn is_pending(&self) -> bool {
        self.pending.load(Ordering::Relaxed)
    }

    /// Whether a write to the entity waits.
    pub fn waits_for(&self, entity: u128) -> bool {
        self.is_pending()
            && self
                .lock()
                .writes
                .iter()
                .any(|w| matches!(w.subject, Subject::Entity(e) if e.to_u128() == entity))
    }

    fn lock(&self) -> crate::lockcheck::CheckedMutexGuard<'_, PluginWrites> {
        self.queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Queues a write of the calling plugin's running callback. `take` is checked against
    /// its stamp when it applies; `seen` is what reads of the world see until then.
    pub fn push(
        &self,
        subject: Subject,
        take: Option<(Take, u64)>,
        seen: Vec<(Aspect, Seen)>,
        apply: QueuedWrite,
    ) {
        self.push_guarded(subject, take, Vec::new(), seen, apply);
    }

    fn push_guarded(
        &self,
        subject: Subject,
        take: Option<(Take, u64)>,
        guard: Vec<(Aspect, Option<u64>)>,
        seen: Vec<(Aspect, Seen)>,
        apply: QueuedWrite,
    ) {
        let (plugin, callback) = crate::context::calling_callback().unwrap_or((0, 0));
        let mut queue = self.lock();
        let seq = queue.next;
        queue.next += 1;
        for (aspect, seen) in seen {
            queue.overlay.set(aspect, seen, seq);
        }
        queue.writes.push(Write {
            seq,
            subject,
            plugin,
            callback,
            take,
            guard,
            apply,
        });
        self.pending.store(true, Ordering::Relaxed);
        self.due.store(true, Ordering::Relaxed);
    }

    /// Queues a write the calling context's view of its own world, `world`, cannot make now (it
    /// answered `WRONG_OWNER`). A write that changes nothing (each aspect it changes has its
    /// value already, in the world or by a queued write) is not queued, as on Paper it changes
    /// nothing. Else it is queued with the stamps of what it changes ([`Write::guard`]) and of
    /// what it takes, unless a queued write changed that already. `WRONG_OWNER` stays the answer
    /// when a take cannot be checked (the view cannot read it).
    pub fn queue(
        &self,
        world: &dyn World,
        subject: Subject,
        (take, seen, write): Queued,
    ) -> super::Result<()> {
        use abi::entities::prop;
        // The first property is the setter; any following flight flags are its effects,
        // not preconditions. Re-applying the current mode must not reset custom flight.
        let mode = matches!(
            seen.first(),
            Some((Aspect::Prop(_, prop::PLAYER_GAME_MODE), _))
        );
        // A queued mode can be cancelled, so explicit flight writes after it must still run.
        let after_mode = matches!(seen.first(), Some((Aspect::Prop(id, prop::PLAYER_MAY_FLY | prop::PLAYER_FLYING), _))
            if self.changed(&Aspect::Prop(*id, prop::PLAYER_GAME_MODE)));
        let mut unchanged = !seen.is_empty() && !after_mode;
        let mut guard = Vec::with_capacity(seen.len());
        for (index, (aspect, value)) in seen.iter().enumerate() {
            if mode && index != 0 {
                guard.push((aspect.clone(), None));
                continue;
            }
            let target = overlay::seen_stamp(world, value);
            // An aspect a queued write changed has that write's value, and no stamp of the
            // world's: that write's guard covers it.
            let (now, base) = if let Some(queued) =
                self.seen(aspect, |queued| overlay::seen_stamp(world, queued))
            {
                (queued, None)
            } else {
                let now = overlay::aspect_stamp(world, aspect);
                (now, now)
            };
            unchanged &= target.is_some() && now == target;
            // An entity the game moves after its removal is gone all the same: only its take
            // (another or no entity by then) stops a removal.
            if !matches!(value, Seen::Removed) {
                guard.push((aspect.clone(), base));
            }
        }
        if unchanged {
            return Ok(());
        }
        let take = match take {
            // A queued write before it took over the subject, or a queued spawn adds it.
            Some(take) if !self.changed(&take.aspect()) && !self.is_draft(&subject) => {
                let stamp = world.stamp(&take).ok_or_else(super::Error::wrong_owner)?;
                Some((take, stamp))
            }
            _ => None,
        };
        self.push_guarded(subject, take, guard, seen, write);
        Ok(())
    }

    /// What reads see of `aspect` until the queued writes apply; `None` when no queued write
    /// changed it.
    pub fn seen<R>(&self, aspect: &Aspect, f: impl FnOnce(&Seen) -> R) -> Option<R> {
        if !self.is_pending() {
            return None;
        }
        self.lock().overlay.get(aspect).map(f)
    }

    /// Notes an entity a queued spawn adds (its draft): writes to it wait for the spawn.
    pub fn add_draft(&self, entity: Uuid) {
        self.lock().drafts.insert(entity.to_u128());
    }

    /// Whether `subject` is an entity a queued spawn adds.
    pub fn is_draft(&self, subject: &super::Subject) -> bool {
        match subject {
            super::Subject::Entity(uuid) if self.is_pending() => {
                self.lock().drafts.contains(&uuid.to_u128())
            }
            _ => false,
        }
    }

    /// Whether a queued write already changed `aspect` (a later take of it is covered by that
    /// write's own check).
    pub fn changed(&self, aspect: &Aspect) -> bool {
        self.seen(aspect, |_| ()).is_some()
    }

    /// Applies the queued writes in the order the plugins made them, on `world`, which its
    /// owner lends writable: events the writes fire run there as their own events. On a world
    /// that is not `whole` (the level of a step, without the world's ports), a write it cannot
    /// make (`WRONG_OWNER`) stays queued with every write after them, in order, for an apply
    /// point with the whole world. So do the writes to `held`, an entity the step still holds
    /// out of the world (the player whose packets are handled), and every write after them.
    pub fn apply(&self, world: &mut dyn World, whole: bool, held: Option<u128>) {
        for _ in 0..MAX_ROUNDS {
            if !self.is_pending() {
                return;
            }
            // Reads during the writes (in the events they fire) read the world they change.
            let writes = {
                let mut queue = self.lock();
                self.pending.store(false, Ordering::Relaxed);
                std::mem::take(&mut queue.writes)
            };
            let rest = apply_writes(writes, world, whole, held);
            let stop = rest.is_some();
            let mut queue = self.lock();
            if let Some(mut rest) = rest {
                rest.append(&mut queue.writes);
                queue.writes = rest;
            }
            // What reads see stays only for the writes that still wait.
            if let Some(first) = queue.writes.first().map(|w| w.seq) {
                queue.overlay.retain_from(first);
                self.pending.store(true, Ordering::Relaxed);
            } else {
                queue.overlay.clear();
                queue.drafts.clear();
            }
            if stop {
                return;
            }
        }
        let mut queue = self.lock();
        let dropped = std::mem::take(&mut queue.writes).len();
        queue.overlay.clear();
        queue.drafts.clear();
        self.pending.store(false, Ordering::Relaxed);
        log::error!(
            "Plugins kept answering their own writes in events; {dropped} writes were dropped"
        );
    }
}

/// Applies `writes` on `world`; the writes from the first one `world` cannot make on, when there
/// is one.
fn apply_writes(
    writes: Vec<Write>,
    world: &mut dyn World,
    whole: bool,
    held: Option<u128>,
) -> Option<Vec<Write>> {
    let mut failed: Vec<u64> = Vec::new();
    // What the writes applied so far changed (their own changes are no game change), and what
    // the game changed before a dropped write (later writes of it lose to the game as well).
    let mut written = rustc_hash::FxHashSet::default();
    let mut lost = rustc_hash::FxHashSet::default();
    let mut writes = writes.into_iter();
    while let Some(mut write) = writes.next() {
        if failed.contains(&write.callback) {
            continue;
        }
        if matches!(write.subject, Subject::Entity(e) if Some(e.to_u128()) == held) {
            return Some(kept(write, writes, &*world, &written));
        }
        if let Some((take, stamp)) = &write.take
            && world.stamp(take) != Some(*stamp)
        {
            failed.push(write.callback);
            log::error!(
                "Plugin {}: an event changed {take:?} in the world before the plugin's write \
                 applied; the write and the rest of the plugin's writes of that event were \
                 dropped",
                plugin_name(write.plugin)
            );
            continue;
        }
        if let Some(aspect) = game_changed(&write.guard, &*world, &written, &lost) {
            log::debug!(
                "Plugin {}: the game changed {aspect:?} after the plugin's write in an event; \
                 the write was dropped, the game's change stays",
                plugin_name(write.plugin)
            );
            lost.extend(write.guard.iter().map(|(a, _)| a.clone()));
            continue;
        }
        let result = {
            let _calling = crate::context::Calling::new(write.plugin, write.callback);
            (write.apply)(world)
        };
        match result {
            Ok(()) => written.extend(write.guard.iter().map(|(a, _)| a.clone())),
            Err(e) if e.code == abi::status::WRONG_OWNER && !whole => {
                // Only a world with its ports makes it: it and every later write wait.
                return Some(kept(write, writes, &*world, &written));
            }
            Err(e) => log::warn!(
                "Plugin {}: a write made in an event failed at the end of the step: {}",
                plugin_name(write.plugin),
                e.message()
            ),
        }
    }
    None
}

/// The writes that wait, from `first` on. What the applied writes changed (`written`) is
/// their own change, not the game's: the waiting writes take it as their stamp.
fn kept(
    first: Write,
    rest: impl Iterator<Item = Write>,
    world: &dyn World,
    written: &rustc_hash::FxHashSet<Aspect>,
) -> Vec<Write> {
    let mut kept: Vec<Write> = std::iter::once(first).chain(rest).collect();
    if !written.is_empty() {
        for (aspect, base) in kept.iter_mut().flat_map(|w| w.guard.iter_mut()) {
            if base.is_some() && written.contains(aspect) {
                *base = overlay::aspect_stamp(world, aspect);
            }
        }
    }
    kept
}

/// The first aspect of a write's `guard` the game changed since the write was made: its stamp
/// differs now, unless a write applied before changed it (`written`), or the game changed it
/// before an earlier write of it (`lost`). An aspect the world cannot stamp now counts as
/// unchanged.
fn game_changed<'a>(
    guard: &'a [(Aspect, Option<u64>)],
    world: &dyn World,
    written: &rustc_hash::FxHashSet<Aspect>,
    lost: &rustc_hash::FxHashSet<Aspect>,
) -> Option<&'a Aspect> {
    guard.iter().find_map(|(aspect, base)| {
        let changed = lost.contains(aspect)
            || (!written.contains(aspect)
                && base.is_some()
                && overlay::aspect_stamp(world, aspect).is_some_and(|now| Some(now) != *base));
        changed.then_some(aspect)
    })
}

/// The id of a plugin for a log line.
fn plugin_name(plugin: abi::PluginId) -> String {
    crate::Inner::resolve(plugin).map_or_else(|| format!("#{plugin}"), |(_, p)| p.id().to_owned())
}

impl Take {
    /// The aspect a queued write of the same subject changes: a take of an aspect a queued
    /// write changed already is checked by that write.
    fn aspect(&self) -> Aspect {
        match self {
            Take::Entity(uuid) => Aspect::Location(uuid.to_u128()),
            Take::Slot(holder, name) => Aspect::Slot(holder.to_u128(), name.clone()),
            Take::Slots(holder, first, _) => Aspect::HolderSlot(holder.into(), *first),
            Take::Block(_, pos) => Aspect::block(*pos),
        }
    }
}

/// What the `[write]` call `$f` of trait `$w` with arguments `($p…)` takes (an
/// `Option<Take>`): the writes that can hand out something the rest of the step consumes.
macro_rules! take {
    (EntitiesWrite remove ($entity:ident)) => {
        Some($crate::api::write_behind::Take::Entity($entity))
    };
    (InventoriesWrite set_slot ($holder:ident, $slot:ident, $stack:ident)) => {
        Some($crate::api::write_behind::Take::Slot(
            $holder,
            $slot.to_owned(),
        ))
    };
    (InventoriesWrite set_slots ($holder:ident, $first:ident, $stacks:ident)) => {
        Some($crate::api::write_behind::Take::Slots(
            *$holder,
            $first,
            u32::try_from($stacks.len()).unwrap_or(u32::MAX),
        ))
    };
    (InventoriesWrite set_slot_contents ($holder:ident, $first:ident, $contents:ident)) => {
        Some($crate::api::write_behind::Take::Slots(
            *$holder,
            $first,
            u32::try_from($contents.len()).unwrap_or(u32::MAX),
        ))
    };
    ($w:ident $f:ident $p:tt) => {
        None::<$crate::api::write_behind::Take>
    };
}

pub(crate) use take;

/// What the queue function of a `[write]` call makes: what it takes, what reads see until it
/// applies, and the write.
pub type Queued = (Option<Take>, Vec<(Aspect, Seen)>, QueuedWrite);

/// Runs a `[write]` function that adds an entity and answers its UUID, as
/// [`crate::api::write_or_queue`]. Queued, the entity is a draft until its write applies:
/// `queue` answers its UUID, and writes to it wait for the write that adds it.
pub(crate) fn draft_or_queue(
    raw: abi::Ctx,
    subject: Subject,
    f: impl FnMut(&mut dyn World) -> Result<Uuid>,
    queue: impl FnOnce(&CallArgs, &dyn World) -> Result<(Uuid, Option<Take>, QueuedWrite)>,
) -> Result<Uuid> {
    let mut answer = None;
    super::write_or_queue(
        raw,
        subject,
        f,
        |args, w| {
            let (entity, take, write) = queue(args, w)?;
            let behind = w.write_behind().ok_or_else(super::Error::wrong_owner)?;
            behind.add_draft(entity);
            Ok((entity, (take, Vec::new(), write)))
        },
        |entity| {
            answer = Some(entity);
            Ok(())
        },
    )?;
    answer.ok_or_else(super::Error::wrong_owner)
}
