//! Metadata: values a plugin keeps on entities ([`EntityMeta`]) and blocks ([`BlockMeta`])
//! while the server runs (Bukkit's `Metadatable`), not saved. A map clears itself: an
//! entity's value goes when the entity is gone for good, a world's block values when the
//! world unloads. Any owner may use a map at once; values are kept per subject, not per owner,
//! so an entity keeps its value when it moves to another world.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::ffi::c_void;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};

use hybrid_abi::events::{SubscribeSpec, gameplay_action, remove_cause};
use hybrid_abi::{self as abi, BlockPos, EventHeader, Status, Uuid, WorldHandle, status};

use crate::entry::{Handover, Mode, drop_box, guard};
use crate::error::Result;
use crate::event::{self, Event, EventKind};
use crate::load::{Load, Priority};
use crate::raw;

const SHARDS: usize = 16;

/// A map split into locked shards, so that owners on different threads seldom wait.
struct Shards<K, V> {
    shards: [Mutex<HashMap<K, V>>; SHARDS],
}

impl<K: Hash + Eq, V> Shards<K, V> {
    fn new() -> Self {
        Shards {
            shards: std::array::from_fn(|_| Mutex::new(HashMap::new())),
        }
    }

    fn with<R>(&self, key: &K, f: impl FnOnce(&mut HashMap<K, V>) -> R) -> R {
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        // The modulo keeps the index below `SHARDS`.
        #[allow(
            clippy::cast_possible_truncation,
            reason = "reduced modulo SHARDS first"
        )]
        let shard = &self.shards[(hasher.finish() % SHARDS as u64) as usize];
        f(&mut shard.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn each(&self, mut f: impl FnMut(&mut HashMap<K, V>)) {
        for shard in &self.shards {
            f(&mut shard.lock().unwrap_or_else(PoisonError::into_inner));
        }
    }
}

/// Whether an entity removed for `cause` is gone for good: not unloaded or moved to another
/// world (`UNLOAD`), not a player who left (`PLAYER_QUIT`, Bukkit keeps players' values) and
/// not a bee in its hive (`ENTER_BLOCK`), which come back with their UUID.
fn gone_for_good(cause: u32) -> bool {
    !matches!(
        cause,
        remove_cause::UNLOAD | remove_cause::PLAYER_QUIT | remove_cause::ENTER_BLOCK
    )
}

/// Values of type `T` on entities (players too), by UUID.
///
/// ```no_run
/// # use hybrid_plugin::prelude::*;
/// # use hybrid_plugin::EntityMeta;
/// struct P { frozen: EntityMeta<u32> }
/// # impl Plugin for P {
/// fn load(load: &mut Load<Self>) -> Result<Self> {
///     Ok(P { frozen: EntityMeta::new(load)? })
/// }
/// # }
/// ```
pub struct EntityMeta<T> {
    values: Arc<Shards<u128, T>>,
}

impl<T> std::fmt::Debug for EntityMeta<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntityMeta").finish_non_exhaustive()
    }
}

impl<T: Send + 'static> EntityMeta<T> {
    /// An empty map, cleared of entities removed for good (it handles
    /// [`event::EntityWorldChange`] once per added or removed entity).
    pub fn new<P: Send + 'static, M: Mode<P>>(_load: &mut Load<P, M>) -> Result<EntityMeta<T>> {
        let values = Arc::new(Shards::new());
        let weak = Arc::downgrade(&values);
        subscribe::<event::EntityWorldChange>(move |e| {
            if e.action() == gameplay_action::REMOVE_FROM_WORLD
                && gone_for_good(e.cause())
                && let Some(values) = weak.upgrade()
            {
                let key = e.entity().to_u128();
                values.with(&key, |m| m.remove(&key));
            }
        })?;
        Ok(EntityMeta { values })
    }

    /// Sets an entity's value; the old one.
    pub fn set(&self, entity: Uuid, value: T) -> Option<T> {
        let key = entity.to_u128();
        self.values.with(&key, |m| m.insert(key, value))
    }

    /// Removes an entity's value.
    pub fn remove(&self, entity: Uuid) -> Option<T> {
        let key = entity.to_u128();
        self.values.with(&key, |m| m.remove(&key))
    }

    /// Whether an entity has a value.
    pub fn contains(&self, entity: Uuid) -> bool {
        let key = entity.to_u128();
        self.values.with(&key, |m| m.contains_key(&key))
    }

    /// Runs `f` with an entity's value (`None` without one).
    pub fn with<R>(&self, entity: Uuid, f: impl FnOnce(Option<&mut T>) -> R) -> R {
        let key = entity.to_u128();
        self.values.with(&key, |m| f(m.get_mut(&key)))
    }

    /// A copy of an entity's value.
    pub fn get(&self, entity: Uuid) -> Option<T>
    where
        T: Clone,
    {
        self.with(entity, |v| v.map(|v| T::clone(v)))
    }

    /// Removes every value.
    pub fn clear(&self) {
        self.values.each(HashMap::clear);
    }
}

/// A block of a world as a key.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct BlockKey {
    world: (u32, u32),
    pos: (i32, i32, i32),
}

impl BlockKey {
    fn new(world: WorldHandle, pos: BlockPos) -> Self {
        BlockKey {
            world: (world.index, world.generation),
            pos: (pos.x, pos.y, pos.z),
        }
    }
}

/// Values of type `T` on blocks, by world and position; a world's values go when it unloads.
/// A value stays when its block changes, as on Bukkit.
pub struct BlockMeta<T> {
    values: Arc<Shards<BlockKey, T>>,
}

impl<T> std::fmt::Debug for BlockMeta<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlockMeta").finish_non_exhaustive()
    }
}

impl<T: Send + 'static> BlockMeta<T> {
    /// An empty map, cleared of the blocks of unloaded worlds (it handles
    /// [`event::WorldUnload`]).
    pub fn new<P: Send + 'static, M: Mode<P>>(_load: &mut Load<P, M>) -> Result<BlockMeta<T>> {
        let values: Arc<Shards<BlockKey, T>> = Arc::new(Shards::new());
        let weak = Arc::downgrade(&values);
        subscribe::<event::WorldUnload>(move |e| {
            if !e.is_cancelled()
                && let Some(values) = weak.upgrade()
            {
                let world = e.world();
                let world = (world.index, world.generation);
                values.each(|m| m.retain(|k, _| k.world != world));
            }
        })?;
        Ok(BlockMeta { values })
    }

    /// Sets a block's value; the old one.
    pub fn set(&self, world: WorldHandle, pos: BlockPos, value: T) -> Option<T> {
        let key = BlockKey::new(world, pos);
        self.values.with(&key, |m| m.insert(key, value))
    }

    /// Removes a block's value.
    pub fn remove(&self, world: WorldHandle, pos: BlockPos) -> Option<T> {
        let key = BlockKey::new(world, pos);
        self.values.with(&key, |m| m.remove(&key))
    }

    /// Whether a block has a value.
    pub fn contains(&self, world: WorldHandle, pos: BlockPos) -> bool {
        let key = BlockKey::new(world, pos);
        self.values.with(&key, |m| m.contains_key(&key))
    }

    /// Runs `f` with a block's value (`None` without one).
    pub fn with<R>(
        &self,
        world: WorldHandle,
        pos: BlockPos,
        f: impl FnOnce(Option<&mut T>) -> R,
    ) -> R {
        let key = BlockKey::new(world, pos);
        self.values.with(&key, |m| f(m.get_mut(&key)))
    }

    /// A copy of a block's value.
    pub fn get(&self, world: WorldHandle, pos: BlockPos) -> Option<T>
    where
        T: Clone,
    {
        self.with(world, pos, |v| v.map(|v| T::clone(v)))
    }

    /// Removes every value.
    pub fn clear(&self) {
        self.values.each(HashMap::clear);
    }
}

/// Subscribes a handler that needs no plugin state: it runs at `MONITOR` after the outcome,
/// also for events of the plugin's own calls.
fn subscribe<E: EventKind>(handler: impl Fn(&E::Event<'_>) + Send + Sync + 'static) -> Result<()> {
    fn spec<E: EventKind, F: Fn(&E::Event<'_>) + Send + Sync + 'static>(
        user: &Handover<F>,
    ) -> SubscribeSpec {
        SubscribeSpec {
            size: abi::size_of::<SubscribeSpec>(),
            kind: E::KIND,
            priority: Priority::MONITOR,
            flags: abi::events::subscribe_flag::NESTED,
            run: run::<E, F>,
            drop: Some(drop_box::<F>),
            user: user.user(),
        }
    }
    let user = Handover::new(handler);
    let spec = spec::<E, _>(&user);
    user.settle(raw::events::subscribe(&spec)).map(|_| ())
}

unsafe extern "C" fn run<E, F>(
    user: *mut c_void,
    _ctx: abi::Ctx,
    header: *mut EventHeader,
) -> Status
where
    E: EventKind,
    F: Fn(&E::Event<'_>) + Send + Sync + 'static,
{
    guard(|| {
        // SAFETY: the host passes the header of the record of the subscribed kind, valid and
        // exclusive for the call; `user` is the handler leaked in `subscribe`.
        let (handler, header) = unsafe { (&*user.cast::<F>(), header.as_mut()) };
        let Some(header) = header else {
            return status::INVALID_ARGUMENT;
        };
        if (header.size as usize) < size_of::<<E::Event<'_> as Event<'_>>::Raw>() {
            return status::INVALID_ARGUMENT;
        }
        // SAFETY: checked: the record is at least as large as the SDK's record of this kind;
        // the host lends it and what it points to for the call.
        let (raw, lent) = unsafe {
            (
                &mut *std::ptr::from_mut(header).cast::<<E::Event<'_> as Event<'_>>::Raw>(),
                crate::event::Lent::new(),
            )
        };
        handler(&<E::Event<'_> as Event<'_>>::wrap(raw, lent));
        status::OK
    })
}
