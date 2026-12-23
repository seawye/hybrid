//! The entity store (architecture 4.2 and 4.3).
//!
//! - [`EntityId`]: generational id within a world; stale ids fail lookups. [`NetworkId`] is
//!   Vanilla's separate server-wide `int` id.
//! - **Core columns** ([`CoreColumns`]): what every entity has, one dense column per field
//!   (SoA). Hot sweeps (tracking, physics broad phase, idle checks) read the columns directly.
//! - **Kind stores** ([`Dense`]): per-kind data, owned by the gameplay crate. The store keeps
//!   each entity's kind and its row in that kind store.
//! - **Tick order**: an insertion-ordered set (Vanilla's linked map); [`EntityStore::tick_cursor`]
//!   walks it in Vanilla's order.
//! - **Section index** ([`SectionIndex`]): entity ids per 16³ section in Vanilla's order,
//!   updated whenever an entity changes section.
//!
//! Mutations go through [`EntityMut`] so that the bounding box, the section index and the
//! dirty flags stay consistent with the columns.

mod dense;
pub(crate) use dense::push_grown;
mod locator;
mod sections;
mod store;
mod tick_order;

use std::sync::atomic::{AtomicI32, Ordering};

use hybrid_base::{Aabb, BlockPos, SectionPos, Vec3};
use hybrid_data::entity::{EntityTypeId, ids};

pub use dense::Dense;
pub use sections::{EntityClass, KindSet, SectionIndex};
pub use store::{EntityStore, Loc};

/// The synched data item of the shared flags (`Entity.DATA_SHARED_FLAGS_ID`).
pub const SHARED_FLAGS_ITEM: u8 = 0;
/// The synched data item of the pose (`Entity.DATA_POSE`).
pub const POSE_ITEM: u8 = 6;
pub use tick_order::TickCursor;

hybrid_base::define_slot_key!(
    /// A generational entity id within one world. Stale ids fail lookups; plugin handles map to
    /// it.
    pub struct EntityId;
);

/// Vanilla's network entity id: one server-wide `int` counter, separate from [`EntityId`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NetworkId(pub i32);

/// Allocates network ids like Vanilla's `Entity.ENTITY_COUNTER` (the first id is 1). One per
/// server, shared by all worlds.
#[derive(Debug, Default)]
pub struct NetworkIds(AtomicI32);

impl NetworkIds {
    /// A fresh counter.
    pub const fn new() -> NetworkIds {
        NetworkIds(AtomicI32::new(0))
    }

    /// A counter whose next id is `id`: an entity made again under the id it had (a plugin's
    /// fake entity whose data changed).
    pub const fn starting_at(id: i32) -> NetworkIds {
        NetworkIds(AtomicI32::new(id.wrapping_sub(1)))
    }

    /// The next id (`incrementAndGet`, wrapping like Java).
    pub fn next(&self) -> NetworkId {
        NetworkId(self.0.fetch_add(1, Ordering::Relaxed).wrapping_add(1))
    }

    /// Makes `last` the last id handed out, so the next is `last + 1` (`ENTITY_COUNTER.set`):
    /// a scenario's entities count on from the ids its prepared world keeps.
    pub fn continue_after(&self, last: i32) {
        self.0.store(last, Ordering::Relaxed);
    }

    /// The first of `count` consecutive ids (an entity with parts: the ender dragon's parts are
    /// numbered after it on the client).
    pub fn next_block(&self, count: i32) -> NetworkId {
        NetworkId(self.0.fetch_add(count, Ordering::Relaxed).wrapping_add(1))
    }
}

/// Boolean state of an entity in one word: engine flags in the low byte, Vanilla's shared
/// flags (synched data byte 0) in the second byte.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct EntityFlags(u32);

impl EntityFlags {
    /// No flags.
    pub const EMPTY: EntityFlags = EntityFlags(0);
    /// `onGround`.
    pub const ON_GROUND: EntityFlags = EntityFlags(1 << 0);
    /// `isNoGravity`.
    pub const NO_GRAVITY: EntityFlags = EntityFlags(1 << 1);
    /// `hasImpulse`: the velocity was changed from outside; the tracker sends it.
    pub const HAS_IMPULSE: EntityFlags = EntityFlags(1 << 2);
    /// `hurtMarked`: the velocity must be sent to viewers and the entity itself.
    pub const HURT_MARKED: EntityFlags = EntityFlags(1 << 3);
    /// Some synched entity data changed; the tracker sends it.
    pub const DATA_DIRTY: EntityFlags = EntityFlags(1 << 4);
    /// The entity rides another one.
    pub const PASSENGER: EntityFlags = EntityFlags(1 << 5);
    /// `getRequiresPrecisePosition`: movement is always sent as an absolute position.
    pub const PRECISE_POSITION: EntityFlags = EntityFlags(1 << 6);
    /// `Entity.permanentlyInvulnerable` (the `Invulnerable` tag).
    pub const INVULNERABLE: EntityFlags = EntityFlags(1 << 7);
    /// `Entity.hasGlowingTag` (the `Glowing` tag); [`EntityFlags::GLOWING`] is what clients
    /// see (the tag or the effect).
    pub const GLOWING_TAG: EntityFlags = EntityFlags(1 << 16);
    /// `isCustomNameVisible` (synched data 3).
    pub const NAME_VISIBLE: EntityFlags = EntityFlags(1 << 17);
    /// `Entity.hasVisualFire`: clients see the entity burn; it takes no damage from it.
    pub const VISUAL_FIRE: EntityFlags = EntityFlags(1 << 18);
    /// The tracker sends the movement as minecart steps (`NewMinecartBehavior`, the
    /// `minecart_improvements` experiment: `ServerEntity.handleMinecartPosRot`).
    pub const MINECART_STEPS: EntityFlags = EntityFlags(1 << 19);
    /// With [`EntityFlags::MINECART_STEPS`]: steps were recorded that are not sent yet
    /// (`NewMinecartBehavior.lerpSteps` is not empty).
    pub const PENDING_STEPS: EntityFlags = EntityFlags(1 << 20);
    /// `syncPacketPositionCodec` with `ClientboundEntityPositionSyncPacket` to the tracking
    /// players (a happy ghast's still timeout starting): the tracker sends the absolute
    /// position and moves its base there.
    pub const POSITION_SYNC: EntityFlags = EntityFlags(1 << 21);
    /// A player in spectator mode: only spectators track it (`ServerPlayer.broadcastToPlayer`).
    pub const SPECTATOR: EntityFlags = EntityFlags(1 << 22);
    /// A spectator whose camera is another entity: no one tracks it.
    pub const CAMERA_ELSEWHERE: EntityFlags = EntityFlags(1 << 23);
    /// A player told by a plugin to see some entities otherwise than by their default
    /// (`Player.hideEntity`): the tracker asks [`crate::tracking::TrackerInput::shown`].
    pub const VIEW_FILTERED: EntityFlags = EntityFlags(1 << 24);
    /// Hidden from players unless one is told to see it (`Entity.setVisibleByDefault(false)`).
    pub const HIDDEN_BY_DEFAULT: EntityFlags = EntityFlags(1 << 25);
    /// A plugin fixed the pose (Paper's `setPose(pose, true)`): [`EntityMut::set_pose`] keeps
    /// it, only [`EntityMut::set_fixed_pose`] changes it.
    pub const POSE_FIXED: EntityFlags = EntityFlags(1 << 26);
    /// A plugin locked the ticks it froze (Paper's `lockFreezeTicks`): powder snow neither
    /// adds to nor thaws them.
    pub const FREEZE_LOCKED: EntityFlags = EntityFlags(1 << 27);
    /// Attribute changes wait for the entity's next update by the tracker
    /// (`ServerEntity.sendDirtyEntityData` runs with its movement and data); the tracker
    /// reports when it came ([`crate::tracking::TrackerOutput::attributes_due`]).
    pub const ATTRIBUTES_DIRTY: EntityFlags = EntityFlags(1 << 28);
    /// A mob's movement speed attribute instance exists (`updateFrozenEffectMovementSpeedPenalty`
    /// creates it in the first `aiStep`): pairing sends it from then on.
    pub const SPEED_INSTANCE: EntityFlags = EntityFlags(1 << 29);
    /// `verticalCollision` of the last move (set for item entities, whose tracker reads it).
    pub const VERTICAL_COLLISION: EntityFlags = EntityFlags(1 << 30);
    /// `horizontalCollision` of the last move (set for item entities, whose tracker reads it).
    pub const HORIZONTAL_COLLISION: EntityFlags = EntityFlags(1 << 31);

    /// Shared flag `FLAG_ONFIRE`.
    pub const ON_FIRE: EntityFlags = EntityFlags(1 << 8);
    /// Shared flag `FLAG_SHIFT_KEY_DOWN` (sneaking).
    pub const CROUCHING: EntityFlags = EntityFlags(1 << 9);
    /// Shared flag `FLAG_SPRINTING`.
    pub const SPRINTING: EntityFlags = EntityFlags(1 << 11);
    /// Shared flag `FLAG_SWIMMING`.
    pub const SWIMMING: EntityFlags = EntityFlags(1 << 12);
    /// Shared flag `FLAG_INVISIBLE`.
    pub const INVISIBLE: EntityFlags = EntityFlags(1 << 13);
    /// Shared flag `FLAG_GLOWING`.
    pub const GLOWING: EntityFlags = EntityFlags(1 << 14);
    /// Shared flag `FLAG_FALL_FLYING`.
    pub const FALL_FLYING: EntityFlags = EntityFlags(1 << 15);

    const SHARED: u32 = 0xFF00;

    /// Whether all flags of `other` are set.
    #[inline]
    pub const fn contains(self, other: EntityFlags) -> bool {
        self.0 & other.0 == other.0
    }

    /// Sets or clears `flags`.
    #[inline]
    pub fn set(&mut self, flags: EntityFlags, on: bool) {
        if on {
            self.0 |= flags.0;
        } else {
            self.0 &= !flags.0;
        }
    }

    /// Vanilla's shared flags byte (`DATA_SHARED_FLAGS_ID`).
    #[inline]
    pub const fn shared_byte(self) -> u8 {
        ((self.0 & Self::SHARED) >> 8) as u8
    }

    /// Whether `flags` contains shared flags.
    #[inline]
    const fn has_shared(flags: EntityFlags) -> bool {
        flags.0 & Self::SHARED != 0
    }
}

impl std::ops::BitOr for EntityFlags {
    type Output = EntityFlags;

    fn bitor(self, rhs: EntityFlags) -> EntityFlags {
        EntityFlags(self.0 | rhs.0)
    }
}

/// Vanilla's `Pose`, in protocol order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Pose {
    #[default]
    Standing,
    FallFlying,
    Sleeping,
    Swimming,
    SpinAttack,
    Crouching,
    LongJumping,
    Dying,
    Croaking,
    UsingTongue,
    Sitting,
    Roaring,
    Sniffing,
    Emerging,
    Digging,
    Sliding,
    Shooting,
    Inhaling,
}

/// Rotation in degrees: `yRot`, `xRot` and the head's `yHeadRot` (0 for entities without a
/// head, like Vanilla's `Entity.getYHeadRot`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rotation {
    /// Yaw.
    pub y_rot: f32,
    /// Pitch.
    pub x_rot: f32,
    /// Head yaw.
    pub y_head_rot: f32,
}

/// `EntityDimensions`: width and height of the bounding box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dimensions {
    /// Width (X and Z).
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl Dimensions {
    /// The default dimensions of an entity type.
    pub fn of(kind: EntityTypeId) -> Dimensions {
        let info = kind.info();
        Dimensions {
            width: info.width,
            height: info.height,
        }
    }

    /// `makeBoundingBox(position)`: centred on X and Z, standing on `pos.y`.
    #[inline]
    pub fn bounding_box(self, pos: Vec3) -> Aabb {
        let half = f64::from(self.width / 2.0);
        let height = f64::from(self.height);
        Aabb::new(
            pos.x - half,
            pos.y,
            pos.z - half,
            pos.x + half,
            pos.y + height,
            pos.z + half,
        )
    }
}

/// The section of an entity at `pos` (`SectionPos.of(blockPosition())`).
#[inline]
fn section_of(pos: Vec3) -> SectionPos {
    BlockPos::containing(pos.x, pos.y, pos.z).section()
}

/// The class an entity of `kind` is indexed under.
#[inline]
fn class_of(kind: EntityTypeId) -> EntityClass {
    if kind == ids::PLAYER {
        EntityClass::Player
    } else {
        EntityClass::Other
    }
}

/// The core columns: one dense vector per field, indexed by row. Rows are not stable (removal
/// swaps the last row in); use [`EntityId`] to keep a reference.
#[derive(Debug, Default)]
pub struct CoreColumns {
    /// The id of each row.
    pub id: Vec<EntityId>,
    /// Network id.
    pub network_id: Vec<NetworkId>,
    /// UUID.
    pub uuid: Vec<u128>,
    /// Entity type.
    pub kind: Vec<EntityTypeId>,
    /// Row in the kind store of the entity's type.
    pub kind_row: Vec<u32>,
    /// Position.
    pub pos: Vec<Vec3>,
    /// Position at the start of the tick (`xo`, `yo`, `zo`).
    pub old_pos: Vec<Vec3>,
    /// Velocity (`deltaMovement`).
    pub velocity: Vec<Vec3>,
    /// Rotation.
    pub rot: Vec<Rotation>,
    /// Bounding box size.
    pub dims: Vec<Dimensions>,
    /// Bounding box.
    pub aabb: Vec<Aabb>,
    /// Flags.
    pub flags: Vec<EntityFlags>,
    /// Pose.
    pub pose: Vec<Pose>,
    /// Current section.
    pub section: Vec<SectionPos>,
    /// Where the entity was last seen in its section's list: a hint that spares moves within
    /// the section a search of the list (checked before use, refreshed when it is stale).
    pub section_slot: Vec<u32>,
    /// The place in the world's tick order ([`NO_SEQ`] while not ticking): entities tick in
    /// ascending `tick_seq`, the order Vanilla's `EntityTickList` adds them in.
    pub tick_seq: Vec<u64>,
}

/// The `tick_seq` of an entity that is not in the tick order.
pub const NO_SEQ: u64 = u64::MAX;

impl CoreColumns {
    /// `getYHeadRot` as clients get it: only living entities have a head, the others send 0
    /// (`Entity.getYHeadRot`).
    #[inline]
    pub fn head_rot(&self, row: usize) -> f32 {
        if self.kind[row].is_living() {
            self.rot[row].y_head_rot
        } else {
            0.0
        }
    }

    fn swap_remove(&mut self, row: usize) {
        self.id.swap_remove(row);
        self.network_id.swap_remove(row);
        self.uuid.swap_remove(row);
        self.kind.swap_remove(row);
        self.kind_row.swap_remove(row);
        self.pos.swap_remove(row);
        self.old_pos.swap_remove(row);
        self.velocity.swap_remove(row);
        self.rot.swap_remove(row);
        self.dims.swap_remove(row);
        self.aabb.swap_remove(row);
        self.flags.swap_remove(row);
        self.pose.swap_remove(row);
        self.section.swap_remove(row);
        self.section_slot.swap_remove(row);
        self.tick_seq.swap_remove(row);
    }

    fn shrink_to_fit(&mut self) {
        self.id.shrink_to_fit();
        self.network_id.shrink_to_fit();
        self.uuid.shrink_to_fit();
        self.kind.shrink_to_fit();
        self.kind_row.shrink_to_fit();
        self.pos.shrink_to_fit();
        self.old_pos.shrink_to_fit();
        self.velocity.shrink_to_fit();
        self.rot.shrink_to_fit();
        self.dims.shrink_to_fit();
        self.aabb.shrink_to_fit();
        self.flags.shrink_to_fit();
        self.pose.shrink_to_fit();
        self.section.shrink_to_fit();
        self.section_slot.shrink_to_fit();
        self.tick_seq.shrink_to_fit();
    }

    /// Number of rows.
    #[inline]
    pub fn len(&self) -> usize {
        self.id.len()
    }

    /// Whether there are no rows.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.id.is_empty()
    }
}

/// What a new entity starts with.
#[derive(Clone, Copy, Debug)]
pub struct NewEntity {
    /// Entity type.
    pub kind: EntityTypeId,
    /// Network id, from the server's [`NetworkIds`].
    pub network_id: NetworkId,
    /// UUID.
    pub uuid: u128,
    /// Position.
    pub pos: Vec3,
    /// Rotation.
    pub rot: Rotation,
    /// Velocity.
    pub velocity: Vec3,
    /// Flags.
    pub flags: EntityFlags,
}

impl NewEntity {
    /// An entity of `kind` at `pos` with everything else at its default.
    pub fn new(kind: EntityTypeId, network_id: NetworkId, uuid: u128, pos: Vec3) -> NewEntity {
        NewEntity {
            kind,
            network_id,
            uuid,
            pos,
            rot: Rotation::default(),
            velocity: Vec3::ZERO,
            flags: EntityFlags::EMPTY,
        }
    }
}

/// An entity that left the store: what its kind store and the tracker still need.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Removed {
    /// The (now stale) id.
    pub id: EntityId,
    /// Its network id.
    pub network_id: NetworkId,
    /// Its type.
    pub kind: EntityTypeId,
    /// Its row in the kind store; the caller removes that row.
    pub kind_row: u32,
    /// Its UUID.
    pub uuid: u128,
    /// Where it was last (the plugins' untrack event reads it).
    pub pos: Vec3,
    /// Its last rotation.
    pub rot: Rotation,
}

/// An entity that entered or left the level (Vanilla's `ServerLevel.EntityCallbacks`
/// `onTrackingStart` / `onTrackingEnd`), in the order it happened: the store logs every
/// spawn and despawn until [`EntityStore::clear_changes`], so the tracker pairs only what
/// changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LevelChange {
    /// The entity was added.
    Entered(EntityId),
    /// The entity was removed.
    Left(Removed),
}

/// Read access to one entity's core fields.
#[derive(Clone, Copy, Debug)]
pub struct EntityRef<'a> {
    core: &'a CoreColumns,
    row: usize,
}

impl EntityRef<'_> {
    /// Row in the columns (valid until the next removal).
    #[inline]
    pub fn row(&self) -> usize {
        self.row
    }

    /// Id.
    #[inline]
    pub fn id(&self) -> EntityId {
        self.core.id[self.row]
    }

    /// Network id.
    #[inline]
    pub fn network_id(&self) -> NetworkId {
        self.core.network_id[self.row]
    }

    /// UUID.
    #[inline]
    pub fn uuid(&self) -> u128 {
        self.core.uuid[self.row]
    }

    /// Entity type.
    #[inline]
    pub fn kind(&self) -> EntityTypeId {
        self.core.kind[self.row]
    }

    /// Row in the kind store.
    #[inline]
    pub fn kind_row(&self) -> u32 {
        self.core.kind_row[self.row]
    }

    /// Position.
    #[inline]
    pub fn pos(&self) -> Vec3 {
        self.core.pos[self.row]
    }

    /// Position at the start of the tick.
    #[inline]
    pub fn old_pos(&self) -> Vec3 {
        self.core.old_pos[self.row]
    }

    /// Velocity.
    #[inline]
    pub fn velocity(&self) -> Vec3 {
        self.core.velocity[self.row]
    }

    /// Rotation.
    #[inline]
    pub fn rot(&self) -> Rotation {
        self.core.rot[self.row]
    }

    /// Bounding box size.
    #[inline]
    pub fn dims(&self) -> Dimensions {
        self.core.dims[self.row]
    }

    /// Bounding box.
    #[inline]
    pub fn aabb(&self) -> Aabb {
        self.core.aabb[self.row]
    }

    /// Flags.
    #[inline]
    pub fn flags(&self) -> EntityFlags {
        self.core.flags[self.row]
    }

    /// Pose.
    #[inline]
    pub fn pose(&self) -> Pose {
        self.core.pose[self.row]
    }

    /// Current section.
    #[inline]
    pub fn section(&self) -> SectionPos {
        self.core.section[self.row]
    }
}

/// Write access to one entity. Keeps the bounding box, the section index and the dirty flags
/// consistent.
#[derive(Debug)]
pub struct EntityMut<'a> {
    store: &'a mut EntityStore,
    row: usize,
}

impl EntityMut<'_> {
    /// Exchanges the store this entity lives in with `other`, to lend the whole store to a
    /// reader for a moment (a plugin hook in the middle of the entity's tick). Swap back
    /// before the entity is used again.
    pub fn swap_store(&mut self, other: &mut EntityStore) {
        std::mem::swap(self.store, other);
    }

    #[inline]
    fn core(&mut self) -> &mut CoreColumns {
        &mut self.store.core
    }

    /// Read access.
    #[inline]
    pub fn as_ref(&self) -> EntityRef<'_> {
        EntityRef {
            core: &self.store.core,
            row: self.row,
        }
    }

    /// `setPos`: moves the entity, updates its bounding box and, on a section change, the
    /// section index.
    pub fn set_pos(&mut self, pos: Vec3) {
        let row = self.row;
        let core = &mut self.store.core;
        core.pos[row] = pos;
        let aabb = core.dims[row].bounding_box(pos);
        core.aabb[row] = aabb;
        let section = section_of(pos);
        let old = core.section[row];
        let id = core.id[row];
        if section == old {
            let slot = &mut core.section_slot[row];
            self.store.sections.set_box(section, id, aabb, slot);
        } else {
            core.section[row] = section;
            let kind = core.kind[row];
            let class = class_of(kind);
            let slot = self
                .store
                .sections
                .relocate(old, section, class, kind, id, aabb);
            self.store.core.section_slot[row] = slot;
            // `onMove`: ticking follows the status of the new section.
            let ticking = &self.store.ticking_chunks;
            let was = ticking.contains(&(old.x, old.z));
            let is = ticking.contains(&(section.x, section.z));
            if is && !was {
                self.store.start_ticking(id);
            } else if was && !is {
                self.store.stop_ticking(id);
            }
        }
    }

    /// `setOldPos`: remembers the current position as the start of the tick.
    #[inline]
    pub fn set_old_pos(&mut self) {
        let row = self.row;
        let core = self.core();
        core.old_pos[row] = core.pos[row];
    }

    /// Sets the velocity.
    #[inline]
    pub fn set_velocity(&mut self, velocity: Vec3) {
        let row = self.row;
        self.core().velocity[row] = velocity;
    }

    /// Sets the rotation.
    #[inline]
    pub fn set_rot(&mut self, rot: Rotation) {
        let row = self.row;
        self.core().rot[row] = rot;
    }

    /// Sets the bounding box size (`refreshDimensions`) and recomputes the box.
    pub fn set_dims(&mut self, dims: Dimensions) {
        let row = self.row;
        let core = &mut self.store.core;
        core.dims[row] = dims;
        let aabb = dims.bounding_box(core.pos[row]);
        core.aabb[row] = aabb;
        let (section, id) = (core.section[row], core.id[row]);
        let slot = &mut core.section_slot[row];
        self.store.sections.set_box(section, id, aabb, slot);
    }

    /// Sets a bounding box that is not centred on the position (`setBoundingBox` of
    /// block-attached entities); the next [`EntityMut::set_pos`] or
    /// [`EntityMut::set_dims`] recomputes it from the dimensions.
    #[inline]
    pub fn set_aabb(&mut self, aabb: Aabb) {
        let row = self.row;
        let core = &mut self.store.core;
        core.aabb[row] = aabb;
        let (section, id) = (core.section[row], core.id[row]);
        let slot = &mut core.section_slot[row];
        self.store.sections.set_box(section, id, aabb, slot);
    }

    /// Sets or clears flags. Changing a shared flag marks the synched data dirty.
    pub fn set_flags(&mut self, flags: EntityFlags, on: bool) {
        let row = self.row;
        let current = &mut self.core().flags[row];
        let before = *current;
        current.set(flags, on);
        if EntityFlags::has_shared(flags) && current.shared_byte() != before.shared_byte() {
            self.force_data_item(SHARED_FLAGS_ITEM);
        }
    }

    /// Sets the pose; a change marks the synched data dirty. A pose a plugin fixed stays.
    pub fn set_pose(&mut self, pose: Pose) {
        let row = self.row;
        if self.core().flags[row].contains(EntityFlags::POSE_FIXED) {
            return;
        }
        self.set_fixed_pose(pose);
    }

    /// Sets the pose also when it is fixed ([`EntityFlags::POSE_FIXED`]).
    pub fn set_fixed_pose(&mut self, pose: Pose) {
        let row = self.row;
        let core = self.core();
        if core.pose[row] != pose {
            core.pose[row] = pose;
            self.force_data_item(POSE_ITEM);
        }
    }

    /// Marks the synched data item `index` dirty: the next update sends it also when its value
    /// is back to the one sent last (a value set and reset, Vanilla's `set` with `forceDirty`).
    pub fn force_data_item(&mut self, index: u8) {
        let row = self.row;
        let id = self.store.core.id[row];
        self.core().flags[row].set(EntityFlags::DATA_DIRTY, true);
        if let Some(bit) = 1u64.checked_shl(u32::from(index)) {
            *self.store.forced_data.entry(id).or_default() |= bit;
        }
    }

    /// Marks synched data of the kind store as changed.
    #[inline]
    pub fn mark_data_dirty(&mut self) {
        let row = self.row;
        self.core().flags[row].set(EntityFlags::DATA_DIRTY, true);
    }
}
