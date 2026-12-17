//! Game events and their listeners (`GameEvent`, `GameEventDispatcher`,
//! `EuclideanGameEventListenerRegistry`): what vibration listeners (sculk sensors, later
//! wardens, allays and shriekers) hear.
//!
//! [`Level::game_event`] posts an event at a position: every listener registered in a section
//! within the event's notification radius whose own radius reaches the event handles it, in
//! Vanilla's order (section X, then Z, then Y, then registration order). Listeners are
//! registered per section of their position; block entity listeners are registered and
//! unregistered by the block entity store as the block entities come and go.
//!
//! Vanilla posts game events from many places; the ones that exist here are noted at their
//! call sites. Code that implements the following must post them with [`Level::game_event_at`]
//! or [`Level::game_event`] like Vanilla does:
//! - placing and breaking blocks by players and entities (`block_place`, `block_destroy`, with
//!   the affected state; `BlockItem.place`, `ServerPlayerGameMode.destroyBlock`,
//!   `Level.destroyBlock`),
//! - levers, buttons, pressure plates, tripwire hooks, doors, trapdoors, fence gates, lecterns,
//!   containers (`block_activate`/`block_deactivate`, `block_open`/`block_close`,
//!   `container_open`/`container_close`, `block_change`),
//! - entities: `step`, `swim`, `flap`, `hit_ground`, `splash`, `projectile_*`, `entity_*`,
//!   `eat`, `drink`, `equip`, `teleport`, `explode`, `prime_fuse`, `fluid_place/pickup`,
//!   `lightning_strike`, `item_interact_*`, `elytra_glide`, `shear`.

use crate::actions::{Game, MobActions, MobBoss, MobMount};

use hybrid_base::{BlockPos, ChunkPos, SectionPos, Vec3};
use hybrid_data::registry::GAME_EVENT;
use hybrid_world::entity::EntityId;

use super::Level;

pub use crate::output::GameEventContext;

pub use crate::game_events::{events, frequency, notification_radius};
pub use crate::state::game_event::{EntityListener, GameEventListeners, Listener};

impl Listener {
    fn radius(self) -> i32 {
        match self {
            Listener::Block { radius, .. } | Listener::Entity { radius, .. } => radius,
        }
    }

    /// The section the listener is registered in.
    fn section(self) -> SectionPos {
        match self {
            Listener::Block { pos, .. } => pos.section(),
            Listener::Entity { section, .. } => section,
        }
    }
}

impl GameEventListeners {
    /// `register(listener)`: appended to its section's list.
    pub fn register(&mut self, listener: Listener) {
        let list = self.sections.entry(listener.section()).or_default();
        if !list.contains(&listener) {
            list.push(listener);
        }
    }

    /// `unregister(listener)`; an emptied section list goes.
    pub fn unregister(&mut self, listener: Listener) {
        let section = listener.section();
        if let Some(list) = self.sections.get_mut(&section) {
            list.retain(|l| *l != listener);
            if list.is_empty() {
                self.sections.remove(&section);
            }
        }
    }

    /// Number of registered listeners.
    pub fn len(&self) -> usize {
        self.sections.values().map(Vec::len).sum()
    }

    /// Whether no listener is registered.
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }
}

pub(crate) use crate::game_events::{containing, dist_sqr};

impl Level {
    /// The game event listeners.
    pub fn game_event_listeners(&mut self) -> &mut GameEventListeners {
        &mut self.block_entities.listeners
    }

    /// Registers the dynamic listeners of the entities that entered since the last call
    /// (`onTrackingStart` → `updateDynamicGameEventListener`): before any game event goes
    /// out, so a warden hears the events of its own spawn.
    #[inline]
    pub(crate) fn register_entered_listeners(&mut self) {
        if !self.entities.has_entered_listeners() {
            return;
        }
        let listeners = &mut self.block_entities.listeners;
        for (remove, add) in self.entities.take_entered_listeners() {
            if let Some(old) = remove {
                listeners.unregister(old);
            }
            listeners.register(add);
        }
    }

    /// `gameEvent(sourceEntity, event, pos)`: an event at the centre of a block.
    pub fn game_event_at(&mut self, source: Option<EntityId>, event: u16, pos: BlockPos) {
        self.game_event(event, center(pos), GameEventContext::of(source));
    }

    /// `gameEvent(event, pos, context)` at the centre of a block.
    pub fn game_event_block(&mut self, event: u16, pos: BlockPos, context: GameEventContext) {
        self.game_event(event, center(pos), context);
    }

    /// `ServerLevel.gameEvent(event, position, context)` (`GameEventDispatcher.post`).
    pub fn game_event(&mut self, event: u16, position: Vec3, context: GameEventContext) {
        let mut radius = notification_radius(event);
        // `GENERIC_GAME_EVENT` (Bukkit's `GenericGameEvent`): cancelled, nothing hears it; a
        // plugin may change how far it reaches.
        if let Some(ev) = crate::block::hook_events::fire(
            self,
            crate::hooks::EventKind::GenericGameEvent,
            |base| crate::hooks::Event {
                key: GAME_EVENT.name(event).unwrap_or_default().to_owned(),
                to: crate::hooks::Place::at(position),
                pos: containing(position),
                entity: crate::block::hook_events::uuid(self, context.source),
                value: i64::from(radius),
                ..base
            },
        ) {
            if ev.cancelled {
                return;
            }
            radius = i32::try_from(ev.value.clamp(0, 256)).unwrap_or(radius);
        }
        self.register_entered_listeners();
        if self.block_entities.listeners.is_empty() {
            return;
        }
        let center = containing(position);
        let (min_x, min_y, min_z) = (
            (center.x - radius) >> 4,
            (center.y - radius) >> 4,
            (center.z - radius) >> 4,
        );
        let (max_x, max_y, max_z) = (
            (center.x + radius) >> 4,
            (center.y + radius) >> 4,
            (center.z + radius) >> 4,
        );
        let mut found = std::mem::take(&mut self.block_entities.listeners.scratch);
        found.clear();
        let mut stale = Vec::new();
        for x in min_x..=max_x {
            for z in min_z..=max_z {
                if self.chunks.chunk(ChunkPos::new(x, z)).is_none() {
                    continue;
                }
                for y in min_y..=max_y {
                    let Some(list) = self
                        .block_entities
                        .listeners
                        .sections
                        .get(&SectionPos::new(x, y, z))
                    else {
                        continue;
                    };
                    // `getPostableListenerPosition`.
                    for &l in list {
                        let Some(position) = self.listener_position(l) else {
                            // An entity listener whose entity is gone.
                            stale.push(l);
                            continue;
                        };
                        let r = f64::from(l.radius());
                        if dist_sqr(containing(position), center) <= r * r {
                            found.push(l);
                        }
                    }
                }
            }
        }
        for listener in stale {
            self.block_entities.listeners.unregister(listener);
        }
        for &listener in &found {
            self.handle_game_event(listener, event, context, position);
        }
        found.clear();
        self.block_entities.listeners.scratch = found;
    }

    /// `listener.handleGameEvent(level, event, context, sourcePosition)`.
    fn handle_game_event(
        &mut self,
        listener: Listener,
        event: u16,
        context: GameEventContext,
        source: Vec3,
    ) {
        match listener {
            Listener::Block { pos, .. } => match self.block_entities.get(pos) {
                Some(super::BlockEntity::SculkSensor(_) | super::BlockEntity::SculkShrieker(_))
                    if self.game_event_refused(pos, event, context) => {}
                Some(super::BlockEntity::SculkSensor(_)) => {
                    crate::block::sculk::handle_game_event(self, pos, event, context, source);
                }
                Some(super::BlockEntity::SculkShrieker(_)) => {
                    crate::block::sculk_shrieker::handle_game_event(
                        self, pos, event, context, source,
                    );
                }
                // Catalysts hear deaths through `sculk_catalyst::on_mob_death`.
                _ => {}
            },
            Listener::Entity { id, kind, .. } => match self.entities.mob(id).map(|m| m.kind) {
                Some(crate::mob_kind::Kind::Warden) => {
                    Game::warden_handle_game_event(self, id, event, context, source);
                }
                Some(crate::mob_kind::Kind::Allay) => {
                    Game::allay_handle_game_event(self, id, kind, event, context, source);
                }
                _ => {}
            },
        }
    }

    /// Bukkit's `BlockReceiveGameEvent` (`BLOCK_RECEIVE_GAME_EVENT`) of a sculk sensor or
    /// shrieker at `pos`: whether a handler cancelled its reception of `event`.
    fn game_event_refused(&self, pos: BlockPos, event: u16, context: GameEventContext) -> bool {
        let kind = crate::hooks::EventKind::BlockReceiveGameEvent;
        let Some(hooks) = self.hooks_for(kind) else {
            return false;
        };
        let source = context
            .source
            .and_then(|s| self.entities.store.get(s))
            .map_or(0, |e| e.uuid());
        let mut e = crate::hooks::Event {
            pos,
            key: GAME_EVENT.name(event).unwrap_or_default().to_owned(),
            other: source,
            ..crate::hooks::Event::new(kind)
        };
        hooks.event(crate::hooks::HookWorld::of(self), &mut e);
        e.cancelled
    }

    /// The listener's position (`PositionSource.getPosition`): a block entity's centre, an
    /// entity's eyes; `None` for an entity that is gone.
    pub fn listener_position(&self, listener: Listener) -> Option<Vec3> {
        match listener {
            Listener::Block { pos, .. } => Some(center(pos)),
            Listener::Entity { id, .. } => {
                let e = self.entities.store.get(id)?;
                let p = e.pos();
                let m = self.entities.mob(id)?;
                let eye = match m.kind {
                    crate::mob_kind::Kind::Warden => Game::listener_eye_height(self, id)?,
                    crate::mob_kind::Kind::Allay => Game::eye_height(m),
                    _ => return None,
                };
                Some(Vec3::new(p.x, p.y + eye, p.z))
            }
        }
    }

    /// The block entity listeners whose own radius reaches `position`, in the sections within
    /// the notification `radius`, whose block entity matches `select`, nearest first
    /// (`DeliveryMode.BY_DISTANCE`), into `out`.
    pub fn block_listeners_near(
        &self,
        position: Vec3,
        radius: i32,
        select: impl Fn(&super::BlockEntity) -> bool,
        out: &mut Vec<(BlockPos, f64)>,
    ) {
        out.clear();
        let center = containing(position);
        for x in (center.x - radius) >> 4..=(center.x + radius) >> 4 {
            for z in (center.z - radius) >> 4..=(center.z + radius) >> 4 {
                for y in (center.y - radius) >> 4..=(center.y + radius) >> 4 {
                    let Some(list) = self
                        .block_entities
                        .listeners
                        .sections
                        .get(&SectionPos::new(x, y, z))
                    else {
                        continue;
                    };
                    for &l in list {
                        let Listener::Block { pos, radius: r } = l else {
                            continue;
                        };
                        let r = f64::from(r);
                        let d = dist_sqr(pos, center);
                        if d <= r * r && self.block_entities.get(pos).is_some_and(&select) {
                            out.push((pos, center_of(pos).distance_to_sqr(position)));
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| a.1.total_cmp(&b.1));
    }
}

fn center_of(pos: BlockPos) -> Vec3 {
    center(pos)
}

pub(crate) use crate::game_events::center;
