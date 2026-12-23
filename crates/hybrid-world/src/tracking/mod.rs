//! Entity tracking (architecture 11): which player sees which entity, and what changed.
//!
//! The `EntityTracker` slot pairs once per world tick before the entities tick and sends their
//! changes after they ticked. It reads the core columns and the viewers, and writes typed
//! updates ([`TrackerOutput`]): each update is one [`Message`] with the list of viewers that
//! must receive it. The tracker knows no
//! packets. The game encodes each message exactly once and hands the same encoded packet to
//! all its viewers ([`TrackerOutput::fan_out`]).
//!
//! The built-in implementation is [`ChunkTracker`].

mod chunk;

use std::fmt;

use hybrid_base::slot_map::SlotKey;
use hybrid_base::{ChunkPos, Vec3};
use hybrid_config::{CrowdRules, TrackingRules, VanillaOr};
use hybrid_data::entity::{ENTITY_TYPES, EntityTypeId, ids};

use crate::entity::{EntityId, EntityStore, NetworkId};

pub use chunk::{ChunkTracker, ChunkTrackerProvider};

/// The `entity-tracker` slot: one instance per world, owned by the world's thread. The
/// viewers of each entity are the level's ([`SeenBy`]): the tracker is the only one that
/// changes them, and gets them with each call that may.
pub trait EntityTracker: Send + Sync {
    /// Computes this tick's visibility changes (Vanilla's `ChunkMap.tick`, before the entities
    /// tick). `out` is empty on entry.
    fn update(&mut self, input: &TrackerInput<'_>, seen: &mut SeenBy, out: &mut TrackerOutput);

    /// Movement and data updates of the tracked entities (`ChunkMap.sendEntityChanges` →
    /// `ServerEntity.sendChanges`), after the entities ticked and the entities added since
    /// paired ([`EntityTracker::pair_changes`]). `out` is empty on entry.
    fn send_changes(&mut self, input: &TrackerInput<'_>, seen: &SeenBy, out: &mut TrackerOutput);

    /// Pairs the entities added since the last call with the viewers that see them and sends
    /// `Remove` for those removed since (`ChunkMap.addEntity` / `removeEntity` pair at once,
    /// while [`EntityTracker::update`] is Vanilla's `ChunkMap.tick` before the entities tick).
    /// Runs later in the same tick, over the changes only: no movement, no update count. A
    /// tracker without it pairs them at its next update.
    fn pair_changes(
        &mut self,
        input: &TrackerInput<'_>,
        seen: &mut SeenBy,
        out: &mut TrackerOutput,
    ) {
        let _ = (input, seen, out);
    }

    /// Whether [`EntityTracker::pair_changes`] pairs the store's change log
    /// ([`crate::entity::EntityStore::changes`]) and [`EntityTracker::adopt`] takes over
    /// entities paired at once. A tracker without it gets the changes with its next update,
    /// and the world pairs nothing at once.
    fn pairs_at_once(&self) -> bool {
        false
    }

    /// Takes over `id` (in the store, added since the last update) as paired with `seen_by`
    /// (players the tracker does not know as viewers get `Remove`): the world sent them its
    /// spawn [`EntityUpdate::Spawn`] `spawn` already
    /// (`ChunkMap.addEntity` pairs at once). Later updates start from what was sent. Only
    /// called when [`EntityTracker::pairs_at_once`].
    fn adopt(
        &mut self,
        input: &TrackerInput<'_>,
        seen: &mut SeenBy,
        (id, seen_by, spawn): (EntityId, &[EntityId], &EntityUpdate),
        out: &mut TrackerOutput,
    ) {
        let _ = (input, seen, id, seen_by, spawn, out);
    }

    /// The number of entities the tracker tracks, for the check that it tracks exactly the
    /// store's entities after it paired; `None` if it does not count them.
    fn tracked_count(&self) -> Option<usize> {
        None
    }

    /// Whether `entity` took part in the last update; one added since has no viewers yet.
    fn tracks(&self, entity: EntityId) -> bool {
        let _ = entity;
        true
    }

    /// The range in blocks within which players see entities of `kind` (0: never tracked).
    fn range(&self, kind: EntityTypeId) -> i32 {
        let _ = kind;
        0
    }

    /// Appends the network ids of the entities `viewer` saw at the last update. A player that
    /// leaves its level without a dimension change (a respawn) keeps its client's entities, so
    /// the server removes them first (`ChunkMap.removeEntity` → `TrackedEntity.removePlayer`).
    fn seen_of(&self, viewer: EntityId, out: &mut Vec<NetworkId>);

    /// Ends the pair of `entity` and `viewer` at once (Bukkit's `hideEntity`); its network id
    /// when the viewer saw it, for the `Remove` the caller sends. The next update pairs them
    /// again when the viewer may see it then.
    fn unpair(
        &mut self,
        seen: &mut SeenBy,
        entity: EntityId,
        viewer: EntityId,
    ) -> Option<NetworkId>;

    /// Gives back what the tracker keeps for its capacity (the world has been empty for a
    /// while); the next update must work as before.
    fn release_memory(&mut self) {}
}

/// Who may see whom (Bukkit's `Player.canSee`): what plugins told the viewer about the entity
/// (`showEntity`, `hideEntity`), else the entity's default (`setVisibleByDefault`). The tracker,
/// the tab list, the locator bar and the commands all ask this one rule.
#[inline]
pub fn may_see(told: Option<bool>, hidden_by_default: bool) -> bool {
    told.unwrap_or(!hidden_by_default)
}

/// The players each tracked entity is shown to (Vanilla's `TrackedEntity.seenBy`), by entity
/// index. The world's entities keep it, so whatever reads them reads it: the packets about an
/// entity to the players that track it (`sendToTrackingPlayers`: swings, item pickups,
/// equipment), and a plugin's `Entity.getTrackedBy` in the middle of a step. Only the world's
/// [`EntityTracker`] changes it, which gets it with its calls.
#[derive(Debug, Default)]
pub struct SeenBy {
    /// The tracked entity at each entity index, with its viewers.
    lists: Vec<Option<Seen>>,
}

/// The viewers of one tracked entity ([`SeenBy`]).
#[derive(Debug)]
struct Seen {
    id: EntityId,
    viewers: Vec<EntityId>,
}

impl SeenBy {
    /// The players that see `entity` as of the tracker's last pairing; empty for an entity it
    /// does not track (one added since its last pairing).
    pub fn get(&self, entity: EntityId) -> &[EntityId] {
        self.entry(entity).map_or(&[], |seen| &seen.viewers)
    }

    /// Whether the tracker tracks `entity`: it took part in the tracker's last pairing.
    pub fn tracks(&self, entity: EntityId) -> bool {
        self.entry(entity).is_some()
    }

    fn entry(&self, entity: EntityId) -> Option<&Seen> {
        self.lists
            .get(entity.raw().index() as usize)?
            .as_ref()
            .filter(|seen| seen.id == entity)
    }

    /// Starts the empty list of `entity`, with room for `capacity` viewers; the list of an
    /// entity before it at its index ends.
    pub(crate) fn start(&mut self, entity: EntityId, capacity: usize) {
        let i = entity.raw().index() as usize;
        if self.lists.len() <= i {
            self.lists.resize_with(i + 1, || None);
        }
        self.lists[i] = Some(Seen {
            id: entity,
            viewers: Vec::with_capacity(capacity),
        });
    }

    /// The list of `entity` to change; `None` when it has none.
    pub(crate) fn list_mut(&mut self, entity: EntityId) -> Option<&mut Vec<EntityId>> {
        self.lists
            .get_mut(entity.raw().index() as usize)?
            .as_mut()
            .filter(|seen| seen.id == entity)
            .map(|seen| &mut seen.viewers)
    }

    /// Ends the list of `entity` and gives back its viewers.
    pub(crate) fn end(&mut self, entity: EntityId) -> Vec<EntityId> {
        self.lists
            .get_mut(entity.raw().index() as usize)
            .and_then(|slot| slot.take_if(|seen| seen.id == entity))
            .map_or_else(Vec::new, |seen| seen.viewers)
    }

    /// Gives back the capacity of the indices past the last tracked entity.
    pub fn release_memory(&mut self) {
        while matches!(self.lists.last(), Some(None)) {
            self.lists.pop();
        }
        self.lists.shrink_to_fit();
    }
}

/// Creates the tracker of each world.
pub trait EntityTrackerProvider: Send + Sync {
    /// A tracker for one world.
    fn create(&self, settings: &TrackerSettings) -> Box<dyn EntityTracker>;
}

/// Tracking ranges of one world, resolved from the entity types and the rules.
#[derive(Clone, Debug)]
pub struct TrackerSettings {
    view_distance: i32,
    /// Effective range in blocks per entity type, already capped by the view distance.
    ranges: Box<[i32]>,
    max_range: i32,
    crowd: CrowdSettings,
    /// `performance.entity-tracking.move-rechecks-viewers`.
    move_rechecks_viewers: bool,
}

/// Crowd mode (`performance.crowd`) of one world's tracker.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CrowdSettings {
    /// Blocks within which players get every movement update; `None` = no tiers.
    pub near_radius: Option<u16>,
    /// Ticks between two movement updates of a far player.
    pub far_interval: u8,
    /// Players each viewer sees at most; `None` = all within range.
    pub max_visible_players: Option<u32>,
}

impl CrowdSettings {
    /// The settings of the rules.
    pub fn new(rules: &CrowdRules) -> CrowdSettings {
        CrowdSettings {
            near_radius: rules.near_radius.get(),
            far_interval: rules.far_interval,
            max_visible_players: rules.max_visible_players.get(),
        }
    }

    /// Whether any crowd rule is on.
    pub fn enabled(&self) -> bool {
        self.near_radius.is_some() || self.max_visible_players.is_some()
    }
}

impl TrackerSettings {
    /// Settings for a world with the server's view distance (chunks), Vanilla's
    /// `entity-broadcast-range-percentage` and the world's tracking rules.
    pub fn new(
        view_distance: i32,
        range_percentage: i32,
        rules: &TrackingRules,
    ) -> TrackerSettings {
        let view_distance = view_distance.clamp(2, 32);
        let cap = view_distance * 16;
        let ranges: Box<[i32]> = ENTITY_TYPES
            .iter()
            .zip(0u16..)
            .map(|(info, id)| {
                let rule = if EntityTypeId(id) == ids::PLAYER {
                    rules.player_range
                } else {
                    match info.category {
                        "monster" => rules.monster_range,
                        "misc" => rules.misc_range,
                        _ => rules.animal_range,
                    }
                };
                // `getScaledTrackingDistance(clientTrackingRange * 16)`.
                let vanilla = || {
                    let blocks = i32::try_from(info.tracking_range).unwrap_or(i32::MAX / 16) * 16;
                    range_percentage.wrapping_mul(blocks) / 100
                };
                // `ChunkMap.addEntity`: types without a client tracking range (markers) are
                // never tracked.
                if info.tracking_range == 0 {
                    return 0;
                }
                match rule {
                    VanillaOr::Value(blocks) => i32::from(blocks),
                    VanillaOr::Vanilla => vanilla(),
                }
                .min(cap)
            })
            .collect();
        let max_range = ranges.iter().copied().max().unwrap_or(0).max(0);
        TrackerSettings {
            view_distance,
            ranges,
            max_range,
            crowd: CrowdSettings::default(),
            move_rechecks_viewers: rules.move_rechecks_viewers,
        }
    }

    /// Whether a player's move checks again which players see it (`ChunkMap.move`).
    pub fn move_rechecks_viewers(&self) -> bool {
        self.move_rechecks_viewers
    }

    /// These settings with crowd mode.
    #[must_use]
    pub fn with_crowd(mut self, crowd: CrowdSettings) -> TrackerSettings {
        self.crowd = crowd;
        self
    }

    /// Crowd mode.
    pub fn crowd(&self) -> &CrowdSettings {
        &self.crowd
    }

    /// The server view distance in chunks.
    pub fn view_distance(&self) -> i32 {
        self.view_distance
    }

    /// The effective tracking range of `kind` in blocks.
    #[inline]
    pub fn range(&self, kind: EntityTypeId) -> i32 {
        self.ranges.get(usize::from(kind.0)).copied().unwrap_or(0)
    }

    /// The largest range of any entity type in blocks.
    pub fn max_range(&self) -> i32 {
        self.max_range
    }
}

/// The [`EntityUpdate::Spawn`] of `entity` as the tracker sends it to a new viewer of an
/// entity it has not sent anything of yet: Vanilla's `ServerEntity` starts from the position
/// the entity was added at (its tick's start position) and its velocity and rotation.
pub fn spawn_of(entity: &crate::entity::EntityRef<'_>) -> EntityUpdate {
    let rot = entity.rot();
    let head = if entity.kind().is_living() {
        rot.y_head_rot
    } else {
        0.0
    };
    EntityUpdate::Spawn {
        kind: entity.kind(),
        uuid: entity.uuid(),
        pos: entity.old_pos(),
        velocity: entity.velocity(),
        y_rot: hybrid_base::math::pack_degrees(rot.y_rot),
        x_rot: hybrid_base::math::pack_degrees(rot.x_rot),
        y_head_rot: hybrid_base::math::pack_degrees(head),
    }
}

/// A player that can see entities: an entity of this world with a chunk view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewer {
    /// The player's entity.
    pub entity: EntityId,
    /// Centre of the player's chunk view (`ChunkTrackingView`).
    pub view_center: ChunkPos,
    /// The player's effective view distance in chunks.
    pub view_distance: i32,
    /// Chebyshev distance from `view_center` below which every chunk was sent: the
    /// tracker asks `chunk_pending` only from there (0 = ask always).
    pub sent_radius: i32,
}

impl Viewer {
    /// `ChunkTrackingView.contains`: whether the chunk is inside the player's view.
    #[inline]
    pub fn sees_chunk(&self, chunk: ChunkPos) -> bool {
        let dx = i64::from(((chunk.x - self.view_center.x).abs() - 1).max(0));
        let dz = i64::from(((chunk.z - self.view_center.z).abs() - 1).max(0));
        let distance = i64::from(self.view_distance);
        dx * dx + dz * dz < distance * distance
    }
}

/// Runs `job(0)`, …, `job(n - 1)`, on several threads if it likes, and returns when all are
/// done. The server passes its compute pool; tests run inline.
pub type Fork<'a> = dyn Fn(usize, &(dyn Fn(usize) + Sync)) + Sync + 'a;

/// A [`Fork`] that runs the jobs one after another on the calling thread.
pub fn inline_fork(n: usize, job: &(dyn Fn(usize) + Sync)) {
    for i in 0..n {
        job(i);
    }
}

/// What a tracker update reads.
pub struct TrackerInput<'a> {
    /// The world's entities.
    pub entities: &'a EntityStore,
    /// The players of this world that see entities. Each must be an entity of `entities`.
    pub viewers: &'a [Viewer],
    /// Whether a chunk inside a viewer's view has not been sent to that viewer yet
    /// (Vanilla's `chunkSender.isPending`); entities there stay invisible.
    pub chunk_pending: &'a (dyn Fn(EntityId, ChunkPos) -> bool + Sync),
    /// Viewers whose client moves the server took since the last update (`ChunkMap.move`):
    /// every entity is checked against them again (`updatePlayer`), so entities in chunks
    /// sent since become visible. Only then: Vanilla pairs nothing when a chunk is sent.
    pub moved_viewers: &'a [EntityId],
    /// For a viewer with [`EntityFlags::VIEW_FILTERED`]: whether it is told to see (true) or
    /// not to see (false) the entity with this UUID, `None` to go by the entity's default
    /// ([`EntityFlags::HIDDEN_BY_DEFAULT`]).
    ///
    /// [`EntityFlags::VIEW_FILTERED`]: crate::entity::EntityFlags::VIEW_FILTERED
    /// [`EntityFlags::HIDDEN_BY_DEFAULT`]: crate::entity::EntityFlags::HIDDEN_BY_DEFAULT
    pub shown: &'a (dyn Fn(EntityId, u128) -> Option<bool> + Sync),
    /// Factor on every entity type's movement update interval (1 = Vanilla). Larger under
    /// overload (`performance.entity-tracking.overload-tick-millis`).
    pub update_scale: i32,
    /// Threads the read-only visibility checks may use, the calling one included
    /// (`performance.threads.tick-phases`; 1 = inline). The result does not depend on it.
    pub threads: usize,
    /// Where those checks run.
    pub fork: &'a Fork<'a>,
}

impl fmt::Debug for TrackerInput<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrackerInput")
            .field("entities", &self.entities.len())
            .field("viewers", &self.viewers.len())
            .finish_non_exhaustive()
    }
}

/// The one step of a living entity's move (`SteppedInterpolationTracker.getPositionPath`): the
/// ticks since its last update and `startImmediately` (`needsSync`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathStep {
    /// Ticks since the entity's last update.
    pub ticks: i32,
    /// The client drops the interpolation it runs.
    pub start_immediately: bool,
}

/// One change of an entity, as Vanilla's `ServerEntity` would send it. Angles are protocol
/// bytes (`Mth.packDegrees`), position deltas are in 1/4096 blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EntityUpdate {
    /// The viewers start seeing the entity: `add_entity` with these values plus the entity's
    /// pairing data (non-default synched data, equipment, attributes, passengers).
    Spawn {
        /// Entity type.
        kind: EntityTypeId,
        /// UUID.
        uuid: u128,
        /// Last sent position.
        pos: Vec3,
        /// Last sent velocity.
        velocity: Vec3,
        /// Last sent yaw.
        y_rot: i8,
        /// Last sent pitch.
        x_rot: i8,
        /// Last sent head yaw.
        y_head_rot: i8,
    },
    /// The viewers stop seeing the entity (`remove_entities`).
    Remove,
    /// Absolute position (`entity_position_sync`).
    Sync {
        /// Position.
        pos: Vec3,
        /// Velocity.
        velocity: Vec3,
        /// Yaw in degrees.
        y_rot: f32,
        /// Pitch in degrees.
        x_rot: f32,
        /// Head yaw in degrees.
        y_head_rot: f32,
        /// On ground.
        on_ground: bool,
        /// The path's step, if any.
        step: Option<PathStep>,
    },
    /// Relative move (`move_entity_pos`).
    Pos {
        /// X delta.
        dx: i16,
        /// Y delta.
        dy: i16,
        /// Z delta.
        dz: i16,
        /// On ground.
        on_ground: bool,
        /// The path's step, if any.
        step: Option<PathStep>,
    },
    /// Relative move and rotation (`move_entity_pos_rot`).
    PosRot {
        /// X delta.
        dx: i16,
        /// Y delta.
        dy: i16,
        /// Z delta.
        dz: i16,
        /// Yaw.
        y_rot: i8,
        /// Pitch.
        x_rot: i8,
        /// On ground.
        on_ground: bool,
        /// The path's step, if any.
        step: Option<PathStep>,
    },
    /// Rotation (`move_entity_rot`).
    Rot {
        /// Yaw.
        y_rot: i8,
        /// Pitch.
        x_rot: i8,
        /// On ground.
        on_ground: bool,
    },
    /// Head yaw (`rotate_head`).
    HeadRot(i8),
    /// Velocity (`set_entity_motion`) of `hurtMarked`.
    Motion(Vec3),
    /// Velocity of the movement tracking (`set_entity_motion`; bundled with
    /// `projectile_power` for `AbstractHurtingProjectile`s).
    TrackedMotion(Vec3),
    /// The dirty synched data (`set_entity_data`; attributes too for living entities). The
    /// encoder packs it from the entity's current state.
    Data,
    /// The attribute changes of the entity (`update_attributes` of `sendDirtyEntityData`),
    /// which the world keeps: to the entity itself and its viewers.
    Attributes,
    /// Minecart movement (`move_minecart_along_track`, `ServerEntity.handleMinecartPosRot`):
    /// with `pending` the steps the minecart recorded since the last one (the encoder reads
    /// them from the entity), else one step of weight 1 with these values.
    MinecartMove {
        /// Position.
        pos: Vec3,
        /// Velocity.
        velocity: Vec3,
        /// Yaw in degrees.
        y_rot: f32,
        /// Pitch in degrees.
        x_rot: f32,
        /// Whether the recorded steps are sent ([`EntityFlags::PENDING_STEPS`]).
        ///
        /// [`EntityFlags::PENDING_STEPS`]: crate::entity::EntityFlags::PENDING_STEPS
        pending: bool,
    },
}

/// One update of one entity and who receives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Message {
    /// The entity (stale for [`EntityUpdate::Remove`] after a despawn).
    pub entity: EntityId,
    /// Its network id.
    pub network_id: NetworkId,
    /// What changed.
    pub update: EntityUpdate,
    viewers_start: u32,
    /// [`SEEN_BY`]: the viewers are the tracker's list of the entity.
    viewers_len: u32,
}

/// The length of a [`ViewerSpan`] for the tracker's own viewer list of the message's entity
/// ([`TrackerOutput::seen_by_span`]).
const SEEN_BY: u32 = u32::MAX;

impl Message {
    /// A message without viewers, for code that sends it itself (a plugin's respawn of an
    /// entity for the players that see it).
    pub fn unaddressed(entity: EntityId, network_id: NetworkId, update: EntityUpdate) -> Message {
        Message {
            entity,
            network_id,
            update,
            viewers_start: 0,
            viewers_len: 0,
        }
    }
}

/// A range of viewers in a [`TrackerOutput`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewerSpan {
    start: u32,
    len: u32,
}

impl ViewerSpan {
    /// Whether the span holds no viewer.
    pub fn is_empty(self) -> bool {
        self.len == 0
    }
}

/// The result of one tracker update: messages in send order, with shared viewer lists.
#[derive(Debug, Default)]
pub struct TrackerOutput {
    messages: Vec<Message>,
    viewers: Vec<EntityId>,
    /// Minecarts whose recorded steps this update sent, with or without viewers
    /// (`lerpSteps.clear()`): the game clears them.
    steps_sent: Vec<EntityId>,
    /// Entities with [`crate::entity::EntityFlags::ATTRIBUTES_DIRTY`] this update sent
    /// movement or data of: their attribute changes go out now.
    attributes_due: Vec<EntityId>,
    /// Entities whose synched data this update sent to no viewer (`packDirty` clears the
    /// dirty values also without viewers): the game notes their values as sent, so a later
    /// change reaches viewers that paired in between.
    data_packed: Vec<EntityId>,
}

impl TrackerOutput {
    /// Empties the output and gives back its capacity.
    pub fn release_memory(&mut self) {
        self.messages = Vec::new();
        self.viewers = Vec::new();
        self.steps_sent = Vec::new();
        self.attributes_due = Vec::new();
        self.data_packed = Vec::new();
    }

    /// Empties the output, keeping its capacity.
    pub fn clear(&mut self) {
        self.messages.clear();
        self.viewers.clear();
        self.steps_sent.clear();
        self.attributes_due.clear();
        self.data_packed.clear();
    }

    /// Records that the pending minecart steps of `entity` went out.
    pub fn push_steps_sent(&mut self, entity: EntityId) {
        self.steps_sent.push(entity);
    }

    /// Records that the attribute changes of `entity` are due.
    pub fn push_attributes_due(&mut self, entity: EntityId) {
        self.attributes_due.push(entity);
    }

    /// Records that the synched data of `entity` went out to no viewer.
    pub fn push_data_packed(&mut self, entity: EntityId) {
        self.data_packed.push(entity);
    }

    /// The entities whose synched data this update sent to no viewer.
    pub fn data_packed(&self) -> &[EntityId] {
        &self.data_packed
    }

    /// The entities whose attribute changes go out with this update, in update order.
    pub fn attributes_due(&self) -> &[EntityId] {
        &self.attributes_due
    }

    /// The minecarts whose pending steps this update sent.
    pub fn steps_sent(&self) -> &[EntityId] {
        &self.steps_sent
    }

    /// Stores a viewer list; several messages can share it.
    #[allow(
        clippy::expect_used,
        reason = "u32 rows: four billion live entries exceed any memory first"
    )]
    pub fn push_viewers(&mut self, viewers: impl IntoIterator<Item = EntityId>) -> ViewerSpan {
        let start = self.viewers.len();
        self.viewers.extend(viewers);
        ViewerSpan {
            start: u32::try_from(start).expect("tracker output full"),
            len: u32::try_from(self.viewers.len() - start).expect("tracker output full"),
        }
    }

    /// [`Self::push_viewers`] for a list and, if given, one more viewer: one copy of the
    /// list's memory instead of one write per viewer.
    #[allow(
        clippy::expect_used,
        reason = "u32 rows: four billion live entries exceed any memory first"
    )]
    pub fn push_viewer_list(&mut self, viewers: &[EntityId], and: Option<EntityId>) -> ViewerSpan {
        let start = self.viewers.len();
        self.viewers.extend_from_slice(viewers);
        self.viewers.extend(and);
        ViewerSpan {
            start: u32::try_from(start).expect("tracker output full"),
            len: u32::try_from(self.viewers.len() - start).expect("tracker output full"),
        }
    }

    /// The viewers of an entity as the tracker keeps them ([`SeenBy`]), shared instead of
    /// copied: [`Self::viewers_of`] reads them from there. Only for output that is sent
    /// before the tracker's lists change again ([`EntityTracker::send_changes`]).
    pub fn seen_by_span(seen_by: &[EntityId]) -> ViewerSpan {
        if seen_by.is_empty() {
            ViewerSpan::default()
        } else {
            ViewerSpan {
                start: 0,
                len: SEEN_BY,
            }
        }
    }

    /// Adds a message for the viewers of `span`. Messages without viewers are dropped.
    pub fn push(
        &mut self,
        entity: EntityId,
        network_id: NetworkId,
        update: EntityUpdate,
        span: ViewerSpan,
    ) {
        if span.is_empty() {
            return;
        }
        self.messages.push(Message {
            entity,
            network_id,
            update,
            viewers_start: span.start,
            viewers_len: span.len,
        });
    }

    /// The messages in send order.
    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    /// The viewers of a message; `seen` are the viewers the tracker of this update left.
    pub fn viewers_of<'a>(&'a self, message: &Message, seen: &'a SeenBy) -> &'a [EntityId] {
        if message.viewers_len == SEEN_BY {
            return seen.get(message.entity);
        }
        let start = message.viewers_start as usize;
        self.viewers
            .get(start..start + message.viewers_len as usize)
            .unwrap_or(&[])
    }

    /// Takes `viewer` out of the viewers of the message at `index` (a spawn a plugin withheld
    /// from it, `PlayerTrackEntityEvent`); the tracker still counts it as a viewer. A message
    /// that shares the list keeps it.
    pub fn withhold(&mut self, index: usize, viewer: EntityId, seen: &SeenBy) {
        let Some(message) = self.messages.get(index) else {
            return;
        };
        if message.viewers_len == SEEN_BY {
            let entity = message.entity;
            let rest: Vec<EntityId> = seen
                .get(entity)
                .iter()
                .copied()
                .filter(|&v| v != viewer)
                .collect();
            let span = self.push_viewers(rest);
            if let Some(message) = self.messages.get_mut(index) {
                message.viewers_start = span.start;
                message.viewers_len = span.len;
            }
            return;
        }
        let (start, len) = (message.viewers_start as usize, message.viewers_len as usize);
        let Some(list) = self.viewers.get_mut(start..start + len) else {
            return;
        };
        let Some(at) = list.iter().position(|&v| v == viewer) else {
            return;
        };
        list.swap(at, len - 1);
        if let Some(message) = self.messages.get_mut(index) {
            message.viewers_len -= 1;
        }
    }
}
