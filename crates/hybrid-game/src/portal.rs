//! Travelling through portals: a player's portal state (`PortalProcessor` and the portal
//! cooldown), where a nether portal leads (`NetherPortalBlock.getPortalDestination` with the
//! `PortalForcer`'s search and creation of exit portals), the End's arrival platform and its exit
//! portal (`EndPlatformFeature`, `EndPodiumFeature`).
//!
//! The functions here work on one level each: the world a player leaves computes what it knows
//! (the entry portal), the world it arrives in finds or builds the exit. The server moves the
//! player between the two.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::{BlockPos, ChunkPos, Direction, Vec3};
use hybrid_block::{HorizontalAxis, StateExt, relative_n};
use hybrid_chunk::HeightmapKind;
use hybrid_data::block::property::{AXIS, FACING};
use hybrid_data::block::{BlockState, ids};
use hybrid_data::names;
use hybrid_nbt::{Compound, Tag};

use hybrid_data::entity::ids as entity_ids;
use hybrid_world::entity::EntityId;

use crate::state::Entities;
use crate::state::Level;

use crate::state::portal::Process;
pub use crate::state::portal::{PearlArrival, PortalKind, PortalState, TravelRequest};

pub use crate::state::portal::PLAYER_PORTAL_COOLDOWN;

/// `Entity.getDimensionChangingDelay` of every other entity.
pub const ENTITY_PORTAL_COOLDOWN: i32 = 300;

/// `PortalForcer.TICKET_RADIUS`: chunks kept loaded around an exit portal after arrival.
pub const PORTAL_TICKET_RADIUS: i32 = 3;

/// `ServerLevel.END_SPAWN_POINT`: where players arrive in the End.
pub const END_SPAWN_POINT: BlockPos = BlockPos::new(100, 50, 0);

impl PortalState {
    /// `setAsInsidePortal(portal, pos)` of a player.
    pub fn set_inside(&mut self, kind: PortalKind, pos: BlockPos) {
        self.set_inside_with(kind, pos, PLAYER_PORTAL_COOLDOWN);
    }

    /// `setAsInsidePortal(portal, pos)` of an entity whose cooldown is `delay`
    /// (`getDimensionChangingDelay`).
    pub fn set_inside_with(&mut self, kind: PortalKind, pos: BlockPos, delay: i32) {
        if self.cooldown > 0 {
            self.cooldown = delay;
            return;
        }
        match &mut self.process {
            Some(p) if p.kind == kind => {
                if !p.inside_this_tick {
                    p.entry = pos;
                    p.inside_this_tick = true;
                }
            }
            _ => {
                self.process = Some(Process {
                    kind,
                    entry: pos,
                    time: 0,
                    inside_this_tick: true,
                });
            }
        }
    }

    /// `handlePortal` up to the destination: the portal kind and entry block when the player
    /// teleports this tick. `can_use` is `canUsePortal`, `transition_time` the portal's
    /// `getPortalTransitionTime` for this player. A player changing dimension keeps its
    /// cooldown (`ServerPlayer.processPortalCooldown`).
    pub fn handle(
        &mut self,
        can_use: bool,
        transition_time: impl FnOnce(PortalKind) -> i32,
        changing_dimension: bool,
    ) -> Option<(PortalKind, BlockPos)> {
        if !changing_dimension && self.cooldown > 0 {
            self.cooldown -= 1;
        }
        self.process(can_use, transition_time, PLAYER_PORTAL_COOLDOWN)
    }

    /// [`Self::handle`] of an entity whose cooldown is `delay`.
    pub fn handle_with(
        &mut self,
        can_use: bool,
        transition_time: impl FnOnce(PortalKind) -> i32,
        delay: i32,
    ) -> Option<(PortalKind, BlockPos)> {
        if self.cooldown > 0 {
            self.cooldown -= 1;
        }
        self.process(can_use, transition_time, delay)
    }

    /// `handlePortal` after `processPortalCooldown`.
    fn process(
        &mut self,
        can_use: bool,
        transition_time: impl FnOnce(PortalKind) -> i32,
        delay: i32,
    ) -> Option<(PortalKind, BlockPos)> {
        let p = self.process.as_mut()?;
        // `processPortalTeleportation`.
        let teleport = if p.inside_this_tick {
            p.inside_this_tick = false;
            can_use && {
                let time = p.time;
                p.time += 1;
                time >= transition_time(p.kind)
            }
        } else {
            p.time = (p.time - 4).max(0);
            false
        };
        if teleport {
            self.cooldown = delay;
            return Some((p.kind, p.entry));
        }
        if p.time <= 0 {
            self.process = None;
        }
        None
    }

    /// Whether nothing is left to track: no cooldown and no portal.
    pub fn is_idle(&self) -> bool {
        self.cooldown <= 0 && self.process.is_none()
    }

    /// Reads `PortalCooldown`, `seenCredits` and `entered_nether_pos` of a player data file.
    pub fn load(data: &Compound) -> PortalState {
        let entered_nether_pos = match data.get("entered_nether_pos") {
            Some(Tag::List(list)) => match list.0.as_slice() {
                [Tag::Double(x), Tag::Double(y), Tag::Double(z)] => Some(Vec3::new(*x, *y, *z)),
                _ => None,
            },
            _ => None,
        };
        PortalState {
            entered_nether_pos,
            cooldown: match data.get("PortalCooldown") {
                Some(Tag::Int(v)) => *v,
                _ => 0,
            },
            process: None,
            seen_credits: data.get_bool_or("seenCredits", false),
            won_game: false,
            departing: false,
        }
    }

    /// Writes `PortalCooldown`, `seenCredits` and `entered_nether_pos`.
    pub fn save(&self, out: &mut Compound) {
        out.insert("PortalCooldown", Tag::Int(self.cooldown));
        out.insert("seenCredits", Tag::Byte(i8::from(self.seen_credits)));
        match self.entered_nether_pos {
            Some(v) => {
                out.insert(
                    "entered_nether_pos",
                    Tag::List(hybrid_nbt::List(vec![
                        Tag::Double(v.x),
                        Tag::Double(v.y),
                        Tag::Double(v.z),
                    ])),
                );
            }
            None => {
                out.remove("entered_nether_pos");
            }
        }
    }
}

/// `canUsePortal(false)` of an entity besides players: not riding, alive, and not one of the
/// kinds that never use portals (the ender dragon, the wither, fishing bobbers). Vehicles take
/// their passengers, players too, along (`teleportCrossDimension`).
pub fn can_use_portal(ents: &Entities, id: EntityId) -> bool {
    let Some(e) = ents.store.get(id) else {
        return false;
    };
    let kind = e.kind();
    // Paper's `canPortal` lets a wither through.
    let wither_stays =
        kind == entity_ids::WITHER && ents.paper(id).is_none_or(|p| !p.more.wither_portals);
    if kind == entity_ids::ENDER_DRAGON || wither_stays || kind == entity_ids::FISHING_BOBBER {
        return false;
    }
    // `ThrowableProjectile.canUsePortal` ignores riding.
    let throwable = ents.missile(id).is_some_and(|d| d.kind.is_throwable());
    if !throwable && ents.vehicle_of(id).is_some() {
        return false;
    }
    if let Some(m) = ents.mob(id) {
        // `LivingEntity.canUsePortal`: not while sleeping; `Creaking`: not while bound to a
        // creaking heart.
        return m.is_alive()
            && e.pose() != hybrid_world::entity::Pose::Sleeping
            && !(m.kind == crate::mob::Kind::Creaking
                && crate::mob::fam::mount::creaking::heart_bound(m));
    }
    if let Some(d) = ents.missile(id) {
        return !d.removed;
    }
    true
}

/// The event code of a portal kind.
fn kind_code(kind: PortalKind) -> u32 {
    use crate::hooks::codes::portal_kind;
    match kind {
        PortalKind::Nether => portal_kind::NETHER,
        PortalKind::End => portal_kind::END,
        PortalKind::Gateway => portal_kind::END_GATEWAY,
    }
}

/// Fires `ENTITY_PORTAL_ENTER` (Bukkit's `EntityPortalEnterEvent`, an entity inside the portal
/// block `pos`) or `ENTITY_PORTAL_READY` (Paper's `EntityPortalReadyEvent`): whether it goes on.
pub fn portal_event(
    hooks: &dyn crate::hooks::GameHooks,
    world: crate::hooks::HookWorld<'_>,
    slot: crate::hooks::EventKind,
    entity: u128,
    kind: PortalKind,
    pos: BlockPos,
    at: Vec3,
) -> bool {
    if !hooks.wants(slot) {
        return true;
    }
    let block = Vec3::new(f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
    let mut ev = crate::hooks::Event {
        entity,
        cause: kind_code(kind),
        pos,
        from: crate::hooks::Place::at(at),
        to: crate::hooks::Place::at(block),
        ..crate::hooks::Event::new(slot)
    };
    hooks.event(world, &mut ev);
    !ev.cancelled
}

/// `ENTITY_PORTAL_READY` (Paper's `EntityPortalReadyEvent`) of a player about to use the
/// portal `kind` at `entry`: whether it goes on (only nether portals ask; cancelled, it stays).
pub fn ready(
    hooks: &dyn crate::hooks::GameHooks,
    world: crate::hooks::HookWorld<'_>,
    entity: u128,
    kind: PortalKind,
    entry: BlockPos,
    at: Vec3,
) -> bool {
    let slot = crate::hooks::EventKind::EntityPortalReady;
    kind != PortalKind::Nether || portal_event(hooks, world, slot, entity, kind, entry, at)
}

/// `INSIDE_BLOCK` (Paper's `EntityInsideBlockEvent`), then `ENTITY_PORTAL_ENTER` (Bukkit's
/// `EntityPortalEnterEvent`) of a player inside `portals`, once for each of its portal blocks
/// of a kind (`each`: nether, End, gateway; empty for the first block alone): a kind whose
/// events were all cancelled is dropped (the portal ignores the player).
pub fn entered(
    hooks: &dyn crate::hooks::GameHooks,
    world: crate::hooks::HookWorld<'_>,
    entity: u128,
    at: Vec3,
    portals: &mut crate::survival::blocks::InsidePortals,
    each: &[Vec<BlockPos>; 3],
) {
    crate::gameplay_actions::veto_portals(
        hooks,
        world,
        entity,
        names::entity_type::PLAYER,
        portals,
    );
    let slot = crate::hooks::EventKind::EntityPortalEnter;
    if !hooks.wants(slot) {
        return;
    }
    let [nether, end, gateway] = each;
    let allowed = |kind, pos: Option<BlockPos>, all: &[BlockPos]| {
        enter_each(pos, all, |p| {
            portal_event(hooks, world, slot, entity, kind, p, at)
        })
    };
    portals.nether = allowed(PortalKind::Nether, portals.nether, nether);
    portals.end = allowed(PortalKind::End, portals.end, end);
    portals.gateway = allowed(PortalKind::Gateway, portals.gateway, gateway);
}

/// `ENTITY_PORTAL_ENTER` for every portal block of a kind an entity touches (`all`, else
/// `first` alone), as `entityInside` runs for each: the first block plugins let it enter,
/// `None` without `first` (no such portal, or `INSIDE_BLOCK` cancelled) or when all were
/// cancelled.
fn enter_each(
    first: Option<BlockPos>,
    all: &[BlockPos],
    mut allowed: impl FnMut(BlockPos) -> bool,
) -> Option<BlockPos> {
    let first = first?;
    let all = if all.is_empty() {
        std::slice::from_ref(&first)
    } else {
        all
    };
    let mut entered = None;
    for &pos in all {
        if allowed(pos) && entered.is_none() {
            entered = Some(pos);
        }
    }
    entered
}

/// [`portal_event`] for an entity of `ents`.
fn entity_portal_event(
    level: &Level,
    ents: &Entities,
    slot: crate::hooks::EventKind,
    id: EntityId,
    kind: PortalKind,
    pos: BlockPos,
) -> bool {
    let Some(hooks) = ents.hooks_for(slot) else {
        return true;
    };
    let Some(e) = ents.store.get(id) else {
        return true;
    };
    let world = crate::hooks::HookWorld::split(level, ents);
    portal_event(&*hooks, world, slot, e.uuid(), kind, pos, e.pos())
}

/// `entityInside` of the portal blocks for an entity besides players on its way this tick (the
/// box from its old to its new position): a nether or end portal it touches
/// (`NetherPortalBlock`, `EndPortalBlock`), then the first End gateway it touches unless the
/// gateway cools down or took an entity this tick already (`taken`; their cooldowns start
/// after the entities' tick, [`crate::block::portal::trigger_gateway_cooldown`]).
pub fn enter_portals(level: &Level, ents: &mut Entities, id: EntityId, taken: &mut Vec<BlockPos>) {
    let Some(e) = ents.store.get(id) else {
        return;
    };
    let now = e.aabb();
    let d = e.old_pos() - e.pos();
    let last = now.offset(d.x, d.y, d.z);
    let swept = hybrid_base::Aabb {
        min_x: now.min_x.min(last.min_x),
        min_y: now.min_y.min(last.min_y),
        min_z: now.min_z.min(last.min_z),
        max_x: now.max_x.max(last.max_x),
        max_y: now.max_y.max(last.max_y),
        max_z: now.max_z.max(last.max_z),
    };
    // No portal block in the sections: the reads are left out, what they do to the chunk
    // cache is kept (#422).
    let mut inside = if crate::survival::blocks::portal_may_be_in(&level.chunks.view(), swept) {
        crate::survival::blocks::inside_portals(&LevelBlocks(level), swept)
    } else {
        let (min, max) = crate::survival::blocks::portal_cells(swept);
        level.chunks.note_box_reads(min, max, true);
        crate::survival::blocks::InsidePortals::default()
    };
    if inside != crate::survival::blocks::InsidePortals::default() {
        crate::gameplay_actions::veto_portals_of(level, ents, id, &mut inside);
    }
    let enter = crate::hooks::EventKind::EntityPortalEnter;
    let listens =
        (inside.nether.is_some() || inside.end.is_some()) && ents.hooks_for(enter).is_some();
    let each = |kind, first: Option<BlockPos>| {
        if listens && first.is_some() {
            crate::survival::blocks::portal_blocks(&LevelBlocks(level), swept, kind)
        } else {
            Vec::new()
        }
    };
    for (kind, pos) in [
        (PortalKind::Nether, inside.nether),
        (PortalKind::End, inside.end),
    ] {
        let all = each(kind, pos);
        if let Some(pos) = pos
            && can_use_portal(ents, id)
            && let Some(pos) = enter_each(Some(pos), &all, |p| {
                entity_portal_event(level, ents, enter, id, kind, p)
            })
            && let Some(kinds) = ents.kinds_of_mut(id)
        {
            kinds
                .portals
                .entry(id)
                .or_default()
                .set_inside_with(kind, pos, ENTITY_PORTAL_COOLDOWN);
        }
    }
    let Some(pos) = inside
        .gateway
        .filter(|_| level.block_entities.has_gateways())
    else {
        return;
    };
    let ready = crate::block::portal::gateway(level, pos).is_some_and(|g| !g.is_cooling_down())
        && !taken.contains(&pos);
    if !ready
        || !can_use_portal(ents, id)
        || !entity_portal_event(level, ents, enter, id, PortalKind::Gateway, pos)
    {
        return;
    }
    taken.push(pos);
    if let Some(kinds) = ents.kinds_of_mut(id) {
        kinds.portals.entry(id).or_default().set_inside_with(
            PortalKind::Gateway,
            pos,
            ENTITY_PORTAL_COOLDOWN,
        );
    }
}

/// The nether and end portal part of `applyEffectsFromBlocks(from, to)` after a piston moved
/// an entity besides players (`moveEntityByPiston`): `swept` is the box it covered.
pub fn enter_pushed(level: &mut Level, id: EntityId, swept: hybrid_base::Aabb) {
    // No portal block in the sections: the reads are left out, what they do to the chunk
    // cache is kept (#422).
    let mut inside = if crate::survival::blocks::portal_may_be_in(&level.chunks.view(), swept) {
        crate::survival::blocks::inside_portals(&LevelBlocks(level), swept)
    } else {
        let (min, max) = crate::survival::blocks::portal_cells(swept);
        level.chunks.note_box_reads(min, max, true);
        crate::survival::blocks::InsidePortals::default()
    };
    if inside != crate::survival::blocks::InsidePortals::default() {
        let level: &Level = level;
        crate::gameplay_actions::veto_portals_of(level, &level.entities, id, &mut inside);
    }
    for (kind, pos) in [
        (PortalKind::Nether, inside.nether),
        (PortalKind::End, inside.end),
    ] {
        if let Some(pos) = pos
            && can_use_portal(&level.entities, id)
            && let Some(kinds) = level.entities.kinds_of_mut(id)
        {
            kinds
                .portals
                .entry(id)
                .or_default()
                .set_inside_with(kind, pos, ENTITY_PORTAL_COOLDOWN);
        }
    }
}

/// `handlePortal` of an entity besides players: the portal it goes through now, if any (every
/// portal takes it at once: `getPortalTransitionTime` is 0 for entities besides players).
pub fn handle_portal(ents: &mut Entities, id: EntityId) -> Option<(PortalKind, BlockPos)> {
    if !ents
        .kinds_of(id)
        .is_some_and(|p| p.portals.contains_key(&id))
    {
        return None;
    }
    let can_use = can_use_portal(ents, id);
    let state = ents.kinds_of_mut(id).and_then(|p| p.portals.get_mut(&id))?;
    let teleport = state.handle_with(can_use, |_| 0, ENTITY_PORTAL_COOLDOWN);
    if state.is_idle() {
        ents.kinds_of_mut(id).and_then(|p| p.portals.remove(&id));
    }
    teleport
}

/// `handlePortal` with the teleport of an entity besides players: through the gateway it is
/// in, when the gateway's exit is known and loaded, else a [`TravelRequest::Gateway`]; through
/// a nether or end portal a [`TravelRequest::Portal`]. Returns whether the entity leaves this
/// world: the rest of its tick does not run (Vanilla removes it inside `handlePortal`).
#[must_use]
pub fn tick_portal(
    level: &Level,
    ents: &mut Entities,
    id: EntityId,
    in_end: bool,
    travel: &mut Vec<TravelRequest>,
) -> bool {
    let Some((kind, entry)) = handle_portal(ents, id) else {
        return false;
    };
    if kind == PortalKind::Nether
        && !entity_portal_event(
            level,
            ents,
            crate::hooks::EventKind::EntityPortalReady,
            id,
            kind,
            entry,
        )
    {
        return false;
    }
    if kind != PortalKind::Gateway {
        travel.push(TravelRequest::Portal {
            entity: id,
            kind,
            entry,
            removed_here: false,
        });
        return true;
    }
    match crate::block::portal::gateway_exit_now(level, entry, in_end) {
        crate::block::portal::GatewayExit::At(exit) => {
            let pos = teleport_through_gateway(ents, id, exit);
            travel.push(TravelRequest::PortalTicket(BlockPos::containing(
                pos.x, pos.y, pos.z,
            )));
        }
        crate::block::portal::GatewayExit::Wait => {
            travel.push(TravelRequest::Gateway { entity: id, entry });
        }
        crate::block::portal::GatewayExit::Nowhere => {}
    }
    false
}

/// The teleport of an entity besides players through a gateway to `exit`
/// (`EndGatewayBlock.getPortalDestination`, `teleportSameDimension`): to the exit's bottom
/// centre; ender pearls stop and face south (no relatives), the others keep their motion and
/// rotation. Returns the new position.
pub fn teleport_through_gateway(ents: &mut Entities, id: EntityId, exit: BlockPos) -> Vec3 {
    let pos = Vec3::new(
        f64::from(exit.x) + 0.5,
        f64::from(exit.y),
        f64::from(exit.z) + 0.5,
    );
    let pearl = ents
        .missile(id)
        .is_some_and(|d| d.kind == crate::mob::missile::MissileKind::EnderPearl);
    if let Some(mut e) = ents.store.get_mut(id) {
        e.set_pos(pos);
        if pearl {
            e.set_velocity(Vec3::ZERO);
            e.set_rot(hybrid_world::entity::Rotation::default());
        }
        e.set_old_pos();
    }
    pos
}

/// Blocks of a level for [`crate::survival::blocks::inside_portals`].
struct LevelBlocks<'a>(&'a Level);

impl crate::state::survival::blocks::BlockAccess for LevelBlocks<'_> {
    fn block_state(&self, pos: BlockPos) -> Option<BlockState> {
        self.0.is_loaded(pos).then(|| self.0.block(pos))
    }
}

// --- Nether portals ----------------------------------------------------------------------

/// `BlockUtil.FoundRectangle`: a rectangle of blocks in a vertical plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoundRectangle {
    /// `minCorner`.
    pub min_corner: BlockPos,
    /// `axis1Size`: the horizontal size.
    pub width: i32,
    /// `axis2Size`: the height.
    pub height: i32,
}

fn negative(axis: HorizontalAxis) -> Direction {
    match axis {
        HorizontalAxis::X => Direction::West,
        HorizontalAxis::Z => Direction::North,
    }
}

/// `BlockUtil.getLimit`.
fn limit(test: &impl Fn(BlockPos) -> bool, from: BlockPos, direction: Direction, max: i32) -> i32 {
    let mut n = 0;
    while n < max && test(relative_n(from, direction, n + 1)) {
        n += 1;
    }
    n
}

/// `BlockUtil.getMaxRectangleLocation`: the largest rectangle under a histogram as (start,
/// end inclusive, height).
fn max_rectangle(columns: &[i32]) -> (i32, i32, i32) {
    let (mut max_start, mut max_end, mut max_height) = (0_i32, 0_i32, 0_i32);
    let mut stack: Vec<usize> = vec![0];
    for column in 1..=columns.len() {
        let height = columns.get(column).copied().unwrap_or(0);
        while let Some(&top) = stack.last() {
            let stack_height = columns[top];
            if height >= stack_height {
                stack.push(column);
                break;
            }
            stack.pop();
            let start = stack.last().map_or(0, |&t| t as i32 + 1);
            if stack_height * (column as i32 - start) > max_height * (max_end - max_start) {
                max_end = column as i32;
                max_start = start;
                max_height = stack_height;
            }
        }
        if stack.is_empty() {
            stack.push(column);
        }
    }
    (max_start, max_end - 1, max_height)
}

/// `BlockUtil.getLargestRectangleAround(center, axis, 21, Y, 21, test)`: the largest
/// rectangle of blocks passing `test` in the vertical plane of `axis` through `center`.
pub fn largest_rectangle_around(
    center: BlockPos,
    axis: HorizontalAxis,
    test: impl Fn(BlockPos) -> bool,
) -> FoundRectangle {
    const LIMIT: i32 = 21;
    let neg1 = negative(axis);
    let pos1 = neg1.opposite();
    let negative1 = limit(&test, center, neg1, LIMIT);
    let positive1 = limit(&test, center, pos1, LIMIT);
    let center1 = negative1 as usize;
    let len = (negative1 + 1 + positive1) as usize;
    let mut bounds = vec![(0_i32, 0_i32); len];
    bounds[center1] = (
        limit(&test, center, Direction::Down, LIMIT),
        limit(&test, center, Direction::Up, LIMIT),
    );
    let center2 = bounds[center1].0;
    for i in 1..=center1 {
        let last = bounds[center1 - (i - 1)];
        let from = relative_n(center, neg1, i as i32);
        bounds[center1 - i] = (
            limit(&test, from, Direction::Down, last.0),
            limit(&test, from, Direction::Up, last.1),
        );
    }
    for i in 1..=positive1 as usize {
        let last = bounds[center1 + i - 1];
        let from = relative_n(center, pos1, i as i32);
        bounds[center1 + i] = (
            limit(&test, from, Direction::Down, last.0),
            limit(&test, from, Direction::Up, last.1),
        );
    }
    let (mut min1, mut min2, mut size1, mut size2) = (0_i32, 0_i32, 0_i32, 0_i32);
    let mut columns = vec![0_i32; len];
    for i2 in (0..=center2).rev() {
        for (column, &(down, up)) in columns.iter_mut().zip(&bounds) {
            let (lo, hi) = (center2 - down, center2 + up);
            *column = if i2 >= lo && i2 <= hi { hi + 1 - i2 } else { 0 };
        }
        let (start, end, height) = max_rectangle(&columns);
        let new1 = 1 + end - start;
        if new1 * height > size1 * size2 {
            min1 = start;
            min2 = i2;
            size1 = new1;
            size2 = height;
        }
    }
    let corner = relative_n(center, pos1, min1 - center1 as i32).offset(0, min2 - center2, 0);
    FoundRectangle {
        min_corner: corner,
        width: size1,
        height: size2,
    }
}

/// The nether portal a player leaves through: its axis and where in it the player stands
/// (`getDimensionTransitionFromExit`, source side).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntryPortal {
    /// The entry portal's axis.
    pub axis: HorizontalAxis,
    /// `getRelativePortalPosition`: right (0–1), up (0–1) and forward offset.
    pub offset: Vec3,
}

/// `PortalShape.getRelativePosition` for an entity of `width` × `height` at `pos`.
pub fn relative_position(
    rect: &FoundRectangle,
    axis: HorizontalAxis,
    pos: Vec3,
    width: f32,
    height: f32,
) -> Vec3 {
    let coord = |v: Vec3, axis: HorizontalAxis| match axis {
        HorizontalAxis::X => v.x,
        HorizontalAxis::Z => v.z,
    };
    // `(double) axis1Size - width`: a double subtraction.
    let free_width = f64::from(rect.width) - f64::from(width);
    let free_height = f64::from(rect.height) - f64::from(height);
    let bottom = rect.min_corner;
    let right = if free_width > 0.0 {
        let start = f64::from(axis.coord(bottom)) + f64::from(width) / 2.0;
        ((coord(pos, axis) - start) / free_width).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let up = if free_height > 0.0 {
        ((pos.y - f64::from(bottom.y)) / free_height).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let forward_axis = axis.other();
    let forward = coord(pos, forward_axis) - (f64::from(forward_axis.coord(bottom)) + 0.5);
    Vec3::new(right, up, forward)
}

/// The entry portal at `entry` for an entity at `pos`: the largest rectangle of the same
/// portal state around it, or the default offset if the block is no longer a portal.
pub fn entry_portal(
    level: &Level,
    entry: BlockPos,
    pos: Vec3,
    width: f32,
    height: f32,
) -> EntryPortal {
    let state = level.block(entry);
    match HorizontalAxis::of(state) {
        Some(axis) => {
            let rect = largest_rectangle_around(entry, axis, |p| level.block(p) == state);
            EntryPortal {
                axis,
                offset: relative_position(&rect, axis, pos, width, height),
            }
        }
        None => EntryPortal {
            axis: HorizontalAxis::X,
            offset: Vec3::new(0.5, 0.0, 0.0),
        },
    }
}

/// `createDimensionTransition`: where an entity of `width` × `height` arrives in the exit
/// portal `exit` (whose blocks have `exit_axis`) and the yaw it turns by.
pub fn exit_position(
    exit: &FoundRectangle,
    exit_axis: HorizontalAxis,
    entry: &EntryPortal,
    width: f32,
    height: f32,
) -> (Vec3, f32) {
    let rotation = if entry.axis == exit_axis { 0.0 } else { 90.0 };
    // `width - dimensions.width()` with the double `width`.
    let right =
        f64::from(width) / 2.0 + (f64::from(exit.width) - f64::from(width)) * entry.offset.x;
    let up = (f64::from(exit.height) - f64::from(height)) * entry.offset.y;
    let forward = 0.5 + entry.offset.z;
    let b = exit.min_corner;
    let x_aligned = exit_axis == HorizontalAxis::X;
    let pos = Vec3::new(
        f64::from(b.x) + if x_aligned { right } else { forward },
        f64::from(b.y) + up,
        f64::from(b.z) + if x_aligned { forward } else { right },
    );
    (pos, rotation)
}

/// `getPortalDestination`'s first guess: the entity's position scaled by
/// `DimensionType.getTeleportationScale` (the coordinate scale of the old dimension over the
/// new one), clamped to the world border.
#[cfg(test)]
fn scaled_exit(
    border: &crate::state::level::border::WorldBorder,
    pos: Vec3,
    scale: f64,
) -> BlockPos {
    border.clamp_to_bounds(pos.x * scale, pos.y, pos.z * scale)
}

/// `PortalForcer`'s search radius: 16 blocks into the Nether, 128 out of it.
pub fn search_radius(to_nether: bool) -> i32 {
    if to_nether { 16 } else { 128 }
}

/// The chunk radius around the scaled exit that must be loaded before the exit is searched
/// and built: the search (`ensureLoadedAndValid`) and the frame candidates of `createPortal`.
pub fn search_chunk_radius(to_nether: bool) -> i32 {
    (search_radius(to_nether) / 16).max(PORTAL_TICKET_RADIUS)
}

/// `PortalForcer.findClosestPortalPosition`: the portal block closest to `approx` within the
/// square of `radius` (lowest first among equally close ones) in loaded chunks.
pub fn find_closest_portal(level: &Level, approx: BlockPos, radius: i32) -> Option<BlockPos> {
    let center = approx.chunk();
    let chunks = radius.div_euclid(16) + 1;
    let portal = ids::NETHER_PORTAL;
    let mut best: Option<(f64, BlockPos)> = None;
    for cx in center.x - chunks..=center.x + chunks {
        for cz in center.z - chunks..=center.z + chunks {
            let Some(chunk) = level.chunks.chunk(ChunkPos::new(cx, cz)) else {
                continue;
            };
            let min_y = chunk.chunk.min_y();
            for (index, section) in chunk.chunk.sections().iter().enumerate() {
                if !section
                    .blocks()
                    .may_contain(|v| BlockState(v).block() == portal)
                {
                    continue;
                }
                let base_y = min_y + index as i32 * 16;
                for y in 0..16 {
                    for z in 0..16 {
                        for x in 0..16 {
                            if BlockState(section.block(x, y, z)).block() != portal {
                                continue;
                            }
                            let pos = BlockPos::new(
                                cx * 16 + x as i32,
                                base_y + y as i32,
                                cz * 16 + z as i32,
                            );
                            if (pos.x - approx.x).abs() > radius
                                || (pos.z - approx.z).abs() > radius
                                || !level.border.is_block_within_bounds(pos)
                            {
                                continue;
                            }
                            let dist = pos.dist_sqr(approx);
                            let closer =
                                best.is_none_or(|(d, b)| dist < d || (dist == d && pos.y < b.y));
                            if closer {
                                best = Some((dist, pos));
                            }
                        }
                    }
                }
            }
        }
    }
    best.map(|(_, pos)| pos)
}

/// `BlockPos.spiralAround(center, radius, first, second)`.
fn spiral_around(
    center: BlockPos,
    radius: i32,
    first: Direction,
    second: Direction,
) -> impl Iterator<Item = BlockPos> {
    let directions = [first, second, first.opposite(), second.opposite()];
    let legs = 4 * radius;
    let mut last = center.relative(second);
    let (mut leg, mut leg_size, mut leg_index) = (-1_i32, 0_i32, 0_i32);
    std::iter::from_fn(move || {
        let cursor = last.relative(directions[((leg + 4) % 4) as usize]);
        last = cursor;
        if leg_index >= leg_size {
            if leg >= legs {
                return None;
            }
            leg += 1;
            leg_index = 0;
            leg_size = leg / 2 + 1;
        }
        leg_index += 1;
        Some(cursor)
    })
}

/// `Direction.getClockWise` of a horizontal direction.
fn clockwise(direction: Direction) -> Direction {
    match direction {
        Direction::North => Direction::East,
        Direction::East => Direction::South,
        Direction::South => Direction::West,
        Direction::West => Direction::North,
        other => other,
    }
}

/// `level.getHeight(type, x, z)`: the first free block row of a column.
pub fn height_at(level: &Level, kind: HeightmapKind, x: i32, z: i32) -> i32 {
    let Some(chunk) = level.chunks.chunk(BlockPos::new(x, 0, z).chunk()) else {
        return level.min_y();
    };
    let Some(map) = chunk.chunk.heightmaps().get(kind) else {
        return level.min_y();
    };
    let relative = map.get((x & 15) as u32, (z & 15) as u32) as i32;
    relative + chunk.chunk.min_y()
}

/// `canPortalReplaceBlock`.
fn can_portal_replace(level: &Level, pos: BlockPos) -> bool {
    let state = level.block(pos);
    crate::block_types::can_be_replaced(state) && state.fluid_state().is_empty()
}

/// `canHostFrame`.
fn can_host_frame(level: &Level, origin: BlockPos, direction: Direction, offset: i32) -> bool {
    let side = clockwise(direction);
    let [dx, _, dz] = direction.normal();
    let [sx, _, sz] = side.normal();
    for width in -1..3 {
        for height in -1..4 {
            let pos = origin.offset(dx * width + sx * offset, height, dz * width + sz * offset);
            if height < 0 && !crate::block_types::is_solid(level.block(pos)) {
                return false;
            }
            if height >= 0 && !can_portal_replace(level, pos) {
                return false;
            }
        }
    }
    true
}

/// `PortalForcer.createPortal`: builds an exit portal of `axis` near `origin` (on the closest
/// spot that hosts a whole frame, else a partial one, else on a platform at a clamped height)
/// and returns its inside. `logical_height` is the dimension type's.
pub fn create_portal(
    level: &mut Level,
    origin: BlockPos,
    axis: HorizontalAxis,
    logical_height: i32,
) -> Option<FoundRectangle> {
    create_portal_by(level, origin, axis, logical_height, 0, None)
}

/// The blocks `PortalForcer.createPortal` sets for an exit at `corner` (with its platform when
/// no spot hosts a frame), each once in the order of its last change, as Paper's
/// `BlockStateListPopulator` lists them in `PortalCreateEvent`.
fn exit_portal_blocks(
    platform: bool,
    corner: BlockPos,
    direction: Direction,
    portal: BlockState,
) -> Vec<(BlockPos, BlockState)> {
    let obsidian = ids::OBSIDIAN.default_state();
    let [dx, _, dz] = direction.normal();
    let mut out: Vec<(BlockPos, BlockState)> = Vec::with_capacity(44);
    let mut set = |pos: BlockPos, state: BlockState| {
        out.retain(|(p, _)| *p != pos);
        out.push((pos, state));
    };
    if platform {
        let [sx, _, sz] = clockwise(direction).normal();
        for side in -1..2 {
            for width in 0..2 {
                for height in -1..3 {
                    let state = if height < 0 {
                        obsidian
                    } else {
                        BlockState::AIR
                    };
                    set(
                        corner.offset(dx * width + sx * side, height, dz * width + sz * side),
                        state,
                    );
                }
            }
        }
    }
    for width in -1..3 {
        for height in -1..4 {
            if width == -1 || width == 2 || height == -1 || height == 3 {
                set(corner.offset(dx * width, height, dz * width), obsidian);
            }
        }
    }
    for width in 0..2 {
        for height in 0..3 {
            set(corner.offset(dx * width, height, dz * width), portal);
        }
    }
    out
}

/// [`create_portal`] for the travel of `entity` (0 for none), which plugins may cancel
/// (`PORTAL_CREATE`, Bukkit's `PortalCreateEvent`): then nothing is built and `None` returned.
/// A travelling player's `inventory`, out of every world, is readable during the event.
pub fn create_portal_by(
    level: &mut Level,
    origin: BlockPos,
    axis: HorizontalAxis,
    logical_height: i32,
    entity: u128,
    inventory: Option<&crate::state::inventory::PlayerInventory>,
) -> Option<FoundRectangle> {
    let direction = axis.positive();
    let [dx, _, dz] = direction.normal();
    let min_y = level.min_y();
    let max_placeable = level.max_y().min(min_y + logical_height - 1);
    let mut full: Option<(f64, BlockPos)> = None;
    let mut partial: Option<(f64, BlockPos)> = None;
    for column in spiral_around(origin, 16, Direction::East, Direction::South) {
        let height = max_placeable.min(height_at(
            level,
            HeightmapKind::MotionBlocking,
            column.x,
            column.z,
        ));
        if !level.border.is_block_within_bounds(column)
            || !level
                .border
                .is_block_within_bounds(column.relative(direction))
        {
            continue;
        }
        let mut y = height;
        while y >= min_y {
            let at = BlockPos::new(column.x, y, column.z);
            if can_portal_replace(level, at) {
                let first_empty = y;
                while y > min_y
                    && can_portal_replace(level, BlockPos::new(column.x, y - 1, column.z))
                {
                    y -= 1;
                }
                if y + 4 <= max_placeable {
                    let delta = first_empty - y;
                    if delta <= 0 || delta >= 3 {
                        let candidate = BlockPos::new(column.x, y, column.z);
                        if can_host_frame(level, candidate, direction, 0) {
                            let distance = origin.dist_sqr(candidate);
                            if can_host_frame(level, candidate, direction, -1)
                                && can_host_frame(level, candidate, direction, 1)
                                && full.is_none_or(|(d, _)| d > distance)
                            {
                                full = Some((distance, candidate));
                            }
                            if full.is_none() && partial.is_none_or(|(d, _)| d > distance) {
                                partial = Some((distance, candidate));
                            }
                        }
                    }
                }
            }
            y -= 1;
        }
    }
    let obsidian = ids::OBSIDIAN.default_state();
    let found = full.or(partial).map(|(_, pos)| pos);
    let corner = if let Some(pos) = found {
        pos
    } else {
        let min_start = (min_y + 1).max(70);
        let max_start = max_placeable - 9;
        if max_start < min_start {
            return None;
        }
        level.border.clamp_to_bounds(
            f64::from(origin.x - dx),
            f64::from(origin.y.clamp(min_start, max_start)),
            f64::from(origin.z - dz),
        )
    };
    if let Some(hooks) = level.hooks_for(crate::hooks::EventKind::PortalCreate) {
        let portal = ids::NETHER_PORTAL.default_state().set(AXIS, axis.axis());
        let blocks = exit_portal_blocks(found.is_none(), corner, direction, portal);
        let mut ev = crate::hooks::Event {
            pos: corner,
            entity,
            text: crate::block::portal::blocks_text(&blocks),
            ..crate::hooks::Event::new(crate::hooks::EventKind::PortalCreate)
        };
        let world = crate::hooks::HookWorld::of(level);
        let world = match inventory {
            Some(inventory) => world.with_player(entity, inventory),
            None => world,
        };
        hooks.event(world, &mut ev);
        if ev.cancelled {
            return None;
        }
    }
    let corner = if let Some(pos) = found {
        pos
    } else {
        let start = corner;
        let [sx, _, sz] = clockwise(direction).normal();
        for side in -1..2 {
            for width in 0..2 {
                for height in -1..3 {
                    let state = if height < 0 {
                        obsidian
                    } else {
                        BlockState::AIR
                    };
                    let pos = start.offset(dx * width + sx * side, height, dz * width + sz * side);
                    level.set_block_and_update(pos, state);
                }
            }
        }
        start
    };
    for width in -1..3 {
        for height in -1..4 {
            if width == -1 || width == 2 || height == -1 || height == 3 {
                level.set_block_and_update(corner.offset(dx * width, height, dz * width), obsidian);
            }
        }
    }
    let portal = ids::NETHER_PORTAL.default_state().set(AXIS, axis.axis());
    for width in 0..2 {
        for height in 0..3 {
            level.set_block(
                corner.offset(dx * width, height, dz * width),
                portal,
                crate::level::update::CLIENTS | crate::level::update::KNOWN_SHAPE,
            );
        }
    }
    Some(FoundRectangle {
        min_corner: corner,
        width: 2,
        height: 3,
    })
}

// --- The End -----------------------------------------------------------------------------

/// `EndPlatformFeature.createEndPlatform(level, origin, true)`: a 5 × 5 obsidian floor at
/// `origin.y - 1` with three rows of air above; what was in the way drops.
pub fn create_end_platform(level: &mut Level, origin: BlockPos) {
    for dz in -2..=2 {
        for dx in -2..=2 {
            for dy in -1..3 {
                let pos = origin.offset(dx, dy, dz);
                let block = if dy == -1 { ids::OBSIDIAN } else { ids::AIR };
                if level.block(pos).block() != block {
                    level.destroy_block(pos, true, None);
                    level.set_block_and_update(pos, block.default_state());
                }
            }
        }
    }
}

/// `EndPodiumFeature(active)` at `origin` on the live level: the bedrock exit portal frame,
/// filled with end portal blocks when `active` (what was there drops).
pub fn place_exit_portal(level: &mut Level, origin: BlockPos, active: bool) {
    let bedrock = ids::BEDROCK.default_state();
    let set_or_drop = |level: &mut Level, pos: BlockPos, state: BlockState| {
        if active {
            if level.block(pos).block() != state.block() {
                level.destroy_block(pos, true, None);
                level.set_block_and_update(pos, state);
            }
        } else {
            level.set_block_and_update(pos, state);
        }
    };
    // `BlockPos.betweenClosed`: x fastest, then y, then z.
    for z in origin.z - 4..=origin.z + 4 {
        for y in origin.y - 1..=origin.y + 32 {
            for x in origin.x - 4..=origin.x + 4 {
                let pos = BlockPos::new(x, y, z);
                let dist = pos.dist_sqr(origin);
                let inside_rim = dist < 2.5 * 2.5;
                if !inside_rim && dist >= 3.5 * 3.5 {
                    continue;
                }
                if y < origin.y {
                    if inside_rim {
                        level.set_block_and_update(pos, bedrock);
                    } else {
                        set_or_drop(level, pos, ids::END_STONE.default_state());
                    }
                } else if y > origin.y {
                    set_or_drop(level, pos, BlockState::AIR);
                } else if !inside_rim {
                    level.set_block_and_update(pos, bedrock);
                } else if active {
                    set_or_drop(level, pos, ids::END_PORTAL.default_state());
                } else {
                    level.set_block_and_update(pos, BlockState::AIR);
                }
            }
        }
    }
    for y in 0..4 {
        level.set_block_and_update(origin.offset(0, y, 0), bedrock);
    }
    let pillar = origin.offset(0, 2, 0);
    for facing in [
        Direction::North,
        Direction::East,
        Direction::South,
        Direction::West,
    ] {
        let torch = ids::WALL_TORCH.default_state().set(FACING, facing);
        level.set_block_and_update(pillar.relative(facing), torch);
    }
}

/// `EnderDragonFight.spawnExitPortal`'s location: below the top of the column at 0, 0, down
/// through bedrock to y 63, at least one above the bottom.
pub fn exit_portal_location(level: &Level) -> BlockPos {
    let top = height_at(level, HeightmapKind::MotionBlockingNoLeaves, 0, 0);
    let mut pos = BlockPos::new(0, top - 1, 0);
    while level.block(pos).is(ids::BEDROCK) && pos.y > 63 {
        pos = pos.offset(0, -1, 0);
    }
    BlockPos::new(pos.x, pos.y.max(level.min_y() + 1), pos.z)
}

/// Whether an exit portal frame (`EnderDragonFight.exitPortalPattern`) is centred at `center`:
/// the bedrock pillar, the ring with the rim and the bedrock base below.
pub fn is_exit_portal_at(level: &Level, center: BlockPos) -> bool {
    const BASE: [&str; 7] = [
        "       ", "  ###  ", " ##### ", " ##### ", " ##### ", "  ###  ", "       ",
    ];
    const RING: [&str; 7] = [
        "  ###  ", " #   # ", "#     #", "#  #  #", "#     #", " #   # ", "  ###  ",
    ];
    let bedrock =
        |dx: i32, dy: i32, dz: i32| level.block(center.offset(dx, dy, dz)).is(ids::BEDROCK);
    let layer = |rows: &[&str; 7], dy: i32| {
        rows.iter().zip(-3..).all(|(row, dz)| {
            row.bytes()
                .zip(-3..)
                .all(|(c, dx)| c != b'#' || bedrock(dx, dy, dz))
        })
    };
    (1..=3).all(|dy| bedrock(0, dy, 0)) && layer(&RING, 0) && layer(&BASE, -1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coordinates_scale_by_eight_between_overworld_and_nether() {
        // Overworld (scale 1) to Nether (scale 8): 1 / 8.
        let into = scaled_exit(
            &crate::state::level::border::WorldBorder::default(),
            Vec3::new(100.7, 64.0, -35.2),
            1.0 / 8.0,
        );
        assert_eq!(into, BlockPos::new(12, 64, -5));
        // Back: 8.
        let out = scaled_exit(
            &crate::state::level::border::WorldBorder::default(),
            Vec3::new(12.5, 70.0, -4.4),
            8.0,
        );
        assert_eq!(out, BlockPos::new(100, 70, -36));
        // Clamped to the world border.
        let far = scaled_exit(
            &crate::state::level::border::WorldBorder::default(),
            Vec3::new(4_000_000.0, 80.0, -4_000_000.0),
            8.0,
        );
        assert_eq!(far, BlockPos::new(29_999_983, 80, -29_999_984));
    }

    #[test]
    fn created_portal_lists_every_block_in_last_change_order() {
        let corner = BlockPos::new(10, 64, 5);
        let portal = ids::NETHER_PORTAL.default_state();
        let obsidian = ids::OBSIDIAN.default_state();
        let with = exit_portal_blocks(true, corner, Direction::East, portal);
        // 24 platform blocks + 14 frame + 6 portal, overlaps listed once at their last change.
        assert_eq!(with.len(), 36);
        let [sx, _, sz] = clockwise(Direction::East).normal();
        assert_eq!(with[0], (corner.offset(-sx, -1, -sz), obsidian));
        assert!(with[30..].iter().all(|(_, s)| *s == portal));
        assert_eq!(with[29], (corner.offset(2, 3, 0), obsidian));
        let without = exit_portal_blocks(false, corner, Direction::East, portal);
        assert_eq!(without.len(), 20);
        assert_eq!(without[0], (corner.offset(-1, -1, 0), obsidian));
    }

    #[test]
    fn largest_rectangle_finds_the_portal_inside() {
        // A 3 × 4 portal (x 10..=12, y 64..=67) at z 5; the entry block is in the middle.
        let inside = |p: BlockPos| (10..=12).contains(&p.x) && (64..=67).contains(&p.y) && p.z == 5;
        let rect = largest_rectangle_around(BlockPos::new(11, 66, 5), HorizontalAxis::X, inside);
        assert_eq!(
            rect,
            FoundRectangle {
                min_corner: BlockPos::new(10, 64, 5),
                width: 3,
                height: 4,
            }
        );
    }

    #[test]
    fn players_keep_their_place_in_the_portal() {
        let entry_rect = FoundRectangle {
            min_corner: BlockPos::new(0, 64, 0),
            width: 2,
            height: 3,
        };
        // A player at the right edge, standing on the bottom, centred in depth.
        let offset = relative_position(
            &entry_rect,
            HorizontalAxis::X,
            Vec3::new(1.7, 64.0, 0.5),
            0.6,
            1.8,
        );
        assert!((offset.x - 1.0).abs() < 1e-9 && offset.y == 0.0 && offset.z == 0.0);
        let entry = EntryPortal {
            axis: HorizontalAxis::X,
            offset,
        };
        let exit = FoundRectangle {
            min_corner: BlockPos::new(-20, 70, 8),
            width: 2,
            height: 3,
        };
        let (pos, yaw) = exit_position(&exit, HorizontalAxis::Z, &entry, 0.6, 1.8);
        // Turned by 90 degrees into a Z portal: right is along z, forward along x.
        assert_eq!(yaw, 90.0);
        assert!((pos.x - -19.5).abs() < 1e-9);
        assert!((pos.y - 70.0).abs() < 1e-9);
        assert!((pos.z - (8.0 + 0.3 + 1.4)).abs() < 1e-6);
    }

    #[test]
    fn portal_processor_waits_then_cools_down() {
        let mut state = PortalState::default();
        let pos = BlockPos::new(1, 2, 3);
        for tick in 0..=3 {
            state.set_inside(PortalKind::Nether, pos);
            let teleport = state.handle(true, |_| 3, false);
            assert_eq!(teleport.is_some(), tick == 3, "tick {tick}");
        }
        assert_eq!(state.cooldown, PLAYER_PORTAL_COOLDOWN);
        // Standing in the portal during the cooldown keeps it up.
        state.set_inside(PortalKind::Nether, pos);
        assert_eq!(state.handle(true, |_| 0, false), None);
        assert_eq!(state.cooldown, PLAYER_PORTAL_COOLDOWN - 1);
    }

    #[test]
    fn spiral_starts_at_the_centre_and_walks_outwards() {
        let first: Vec<BlockPos> =
            spiral_around(BlockPos::new(0, 0, 0), 1, Direction::East, Direction::South)
                .take(4)
                .collect();
        assert_eq!(
            first,
            vec![
                BlockPos::new(0, 0, 0),
                BlockPos::new(1, 0, 0),
                BlockPos::new(1, 0, 1),
                BlockPos::new(0, 0, 1),
            ]
        );
        assert_eq!(
            spiral_around(
                BlockPos::new(0, 0, 0),
                16,
                Direction::East,
                Direction::South
            )
            .count(),
            33 * 33
        );
    }
}
