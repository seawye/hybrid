//! Worlds lent to plugin callbacks of the global owner (`enable`, global tasks): between ticks
//! no world ticks, so the server thread may borrow every world. In parallel mode each world
//! thread hands its world over and waits until it gets it back.

use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender, TryRecvError};

use hybrid_abi::{Status, status};
use hybrid_game::menu::remote::Ticked;
use hybrid_handover::{Owned, PollingWait, Wait, Waker};
use hybrid_plugin_host::{GlobalWorlds, WorldCreator};

mod fake_players;
pub(in crate::server) mod input;
mod joint_input;
mod persistence;

use super::{Server, ServerMsg, WorldMsg, Worlds};
use crate::global::Global;
use crate::plugins::PluginWorld;
use crate::world::{ServerWorld, WorldId};

/// A world a world thread lent to the server thread: the world itself moves over, and dropping
/// the value sends it back to its thread, which waits for it.
pub(super) struct LentWorld {
    /// Taken on unload or when returning the world.
    world: Option<Box<ServerWorld>>,
    id: WorldId,
    /// `None` once dropped: the thread ends when the world does not come back.
    back: Option<Sender<Box<ServerWorld>>>,
    /// Wakes the world's thread, which waits for the world or the end of `back`.
    owner: Waker,
}

impl LentWorld {
    fn world(&mut self) -> Option<&mut ServerWorld> {
        self.world.as_deref_mut()
    }
}

impl Drop for LentWorld {
    fn drop(&mut self) {
        let back = self.back.take();
        if let (Some(world), Some(back)) = (self.world.take(), &back) {
            // The thread waits for it; it is gone only when that thread is.
            let _ = back.send(world);
        }
        // Also without the world (unloaded): the thread would notice only at its next poll, a
        // second later, while the unload joins it.
        drop(back);
        self.owner.wake();
    }
}

/// Lends `world` until the server thread drops the [`LentWorld`] sent through `reply`, then
/// returns it. Runs on the world's thread between its messages. `None` only if the lent world
/// was removed by the server while lent.
pub(super) fn lend(
    world: Box<ServerWorld>,
    reply: Sender<LentWorld>,
    idle: impl FnOnce(),
) -> Option<Box<ServerWorld>> {
    let (back, wait) = mpsc::channel();
    let lent = LentWorld {
        id: world.id(),
        world: Some(world),
        back: Some(back),
        owner: hybrid_handover::waker(),
    };
    match reply.send(lent) {
        Ok(()) => {
            // The server counts replies until every sender is gone.
            drop(reply);
            idle();
        }
        // Not sent: dropping it sends the world straight back.
        Err(unsent) => drop(unsent),
    }
    hybrid_handover::owner_wait(Wait::Lent, || match wait.try_recv() {
        Ok(world) => Some(Some(world)),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(None),
    })
}

/// The worlds of a server for one batch of global callbacks.
pub(crate) struct LentWorlds<'a> {
    server: &'a mut Server,
    global: Arc<Global>,
    /// Parallel mode: the worlds the threads lent, by world index.
    lent: Vec<Option<LentWorld>>,
    lent_all: bool,
    /// This thread owns the worlds it has (H): its calls on them never wait for themselves.
    owned: Vec<Owned>,
}

impl<'a> LentWorlds<'a> {
    pub(crate) fn new(server: &'a mut Server) -> LentWorlds<'a> {
        let global = Arc::clone(&server.global);
        let owned = match &server.worlds {
            Worlds::Sequential(worlds) => {
                crate::plugins::own_worlds(&global, worlds.iter().flatten())
            }
            Worlds::Parallel(_) => Vec::new(),
        };
        LentWorlds {
            server,
            global,
            lent: Vec::new(),
            lent_all: false,
            owned,
        }
    }

    /// Runs `f` while this thread holds the world `id` whole (borrowed from its thread in
    /// parallel mode): calls of `f` on it run at once.
    pub(super) fn holding(&mut self, id: WorldId, f: &mut dyn FnMut()) {
        self.borrow_threads(Some(id));
        GlobalWorlds::hold(self, f);
    }

    /// The worlds this thread has.
    fn worlds_here(&mut self) -> Vec<&mut ServerWorld> {
        match &mut self.server.worlds {
            Worlds::Sequential(worlds) => worlds.iter_mut().flatten().collect(),
            Worlds::Parallel(_) => self
                .lent
                .iter_mut()
                .flatten()
                .filter_map(LentWorld::world)
                .collect(),
        }
    }

    /// Asks the threads of `ids` (all when `None`) for their worlds and waits for them.
    fn borrow_threads(&mut self, only: Option<WorldId>) {
        let Worlds::Parallel(threads) = &self.server.worlds else {
            return;
        };
        let (reply, replies) = mpsc::channel();
        for (index, thread) in threads.iter().enumerate() {
            let Some(thread) = thread else {
                continue;
            };
            if only.is_some_and(|id| id.index() != index) {
                continue;
            }
            let _ = thread.sender.send(WorldMsg::Lend(reply.clone()));
        }
        drop(reply);
        // Ends when every thread replied or dropped its message (a stopped thread).
        loop {
            let lent = match replies.try_recv() {
                Ok(lent) => lent,
                Err(TryRecvError::Disconnected) => break,
                Err(TryRecvError::Empty) => match self.wait_reply(&replies) {
                    Some(lent) => lent,
                    None => break,
                },
            };
            self.owned.extend(crate::plugins::own_worlds(
                &self.global,
                lent.world.as_deref().into_iter(),
            ));
            let index = lent.id.index();
            if self.lent.len() <= index {
                self.lent.resize_with(index + 1, || None);
            }
            if let Some(slot) = self.lent.get_mut(index) {
                *slot = Some(lent);
            }
        }
    }

    /// The next world a thread lends, `None` once all have: meanwhile the worlds here are
    /// lent to the threads that wait for them, one of which may be a world thread still busy
    /// with a task before it gets to the lend.
    fn wait_reply(&mut self, replies: &mpsc::Receiver<LentWorld>) -> Option<LentWorld> {
        let mut reply = None;
        GlobalWorlds::hold(self, &mut || {
            let mut wait = PollingWait::new(Wait::Barrier);
            reply = loop {
                wait.serve();
                match replies.recv_timeout(std::time::Duration::from_millis(1)) {
                    Ok(lent) => break Some(lent),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break None,
                }
            };
        });
        reply
    }

    /// Opens an extra world now; its `WORLD_LOAD` event waits for the next global phase (the
    /// plugin that opens it is in a call).
    fn open_now(&mut self, creator: &WorldCreator<'_>, create: bool) -> Result<u32, Status> {
        let spec = crate::worlds::WorldSpec::from_creator(creator)?;
        let key = crate::worlds::dimension_key(&spec.name).map_err(|_| status::INVALID_ARGUMENT)?;
        if !create {
            let dir = &self.server.dir;
            let saved = crate::worlds::world_folder(
                dir,
                &self.server.config.properties.level_name,
                &spec.name,
                &key,
            )
            .and_then(|folder| crate::worlds::saved_world(&folder.path, &key, spec.environment))
            .map_err(|e| {
                log::warn!("Cannot load the world {}: {e}", spec.name);
                status::INVALID_ARGUMENT
            })?;
            if saved.is_none() {
                return Err(status::NOT_FOUND);
            }
        }
        let was_loaded = self
            .global
            .world
            .dimensions
            .world(&key)
            .is_some_and(|w| self.global.world.dimensions.is_loaded(w));
        // Opening may move the worlds this callback opened (sequential mode).
        hybrid_handover::withdraw();
        let id = self.open_holding_lent(&spec, create).map_err(|e| {
            log::error!("Cannot load the world {}: {e}", spec.name);
            status::ERROR
        })?;
        if !was_loaded {
            let generation = self.global.world.dimensions.generation(id);
            let _ = self
                .server
                .sender
                .send(ServerMsg::Global(Box::new(move |server| {
                    let dims = &server.global.world.dimensions;
                    if dims.is_loaded(id) && dims.generation(id) == generation {
                        server.announce_world(id);
                    }
                })));
            if self.lent_all {
                self.borrow_threads(Some(id));
            }
        }
        Ok(u32::from(id.0))
    }
}

impl Server {
    /// Counts the server tick that starts now ([`Global::server_tick`]).
    pub(super) fn count_tick(&mut self) {
        self.tick_count += 1;
        let tick = &self.global.server_tick;
        tick.store(self.tick_count, std::sync::atomic::Ordering::Relaxed);
    }

    /// The hand-over steps of the players that leave their world ([`LentWorlds::travel`]):
    /// after the world phase (portals, and destinations whose chunks came meanwhile) and in the
    /// global phase (commands and plugin tasks between the ticks). Nothing while no departure
    /// exists.
    pub(super) fn travel_step(&mut self) {
        if self.global.departures.pending() {
            LentWorlds::new(self).travel();
        }
    }
}

impl LentWorlds<'_> {
    /// Opens the world of `spec` while this thread holds the worlds the threads lent it
    /// (parallel mode): the plugin calls of the new world's events (its generator's
    /// `WorldInitEvent`, its spawn chunks' loads) reach them at once. Opening never uses them.
    fn open_holding_lent(
        &mut self,
        spec: &crate::worlds::WorldSpec,
        create: bool,
    ) -> Result<WorldId, crate::server::StartError> {
        let server = &mut *self.server;
        if matches!(server.worlds, Worlds::Sequential(_)) {
            return server.open_world_unannounced(spec, create);
        }
        let mut held: Vec<&mut ServerWorld> = self
            .lent
            .iter_mut()
            .flatten()
            .filter_map(LentWorld::world)
            .collect();
        let mut opened = None;
        crate::plugins::hold_worlds(&self.global, &mut held, false, &mut || {
            opened = Some(server.open_world_unannounced(spec, create));
        });
        opened.unwrap_or_else(|| {
            Err(crate::server::StartError::Io(
                "the world was not opened".into(),
            ))
        })
    }

    /// The overworld and the other worlds by world index (`None` at the overworld's), once
    /// the threads lent them ([`GlobalWorlds::lend`]); `None` in sequential mode or without an
    /// overworld.
    pub(super) fn overworld_and_others(
        &mut self,
    ) -> Option<(&mut ServerWorld, crate::world::idle::IdleWorlds<'_>)> {
        let mut worlds = self
            .lent
            .iter_mut()
            .map(|slot| slot.as_mut().and_then(LentWorld::world));
        let overworld = worlds.next().flatten()?;
        let others = crate::world::idle::IdleWorlds::of(std::iter::once(None).chain(worlds));
        Some((overworld, others))
    }

    /// Runs `f` with the world of `entity` and the one `to` names, another one.
    fn move_to_world(
        &mut self,
        entity: u128,
        to: &hybrid_abi::Location,
        f: impl FnOnce(&Global, &mut ServerWorld, &mut ServerWorld) -> Result<(), Status>,
    ) -> Result<(), Status> {
        let home = self.entity_world(entity).ok_or(status::NOT_FOUND)?;
        if home == to.world.index {
            return Err(status::INVALID_ARGUMENT);
        }
        let target = self.handle(to.world.index).ok_or(status::NOT_FOUND)?;
        if target.generation != to.world.generation {
            return Err(status::NOT_FOUND);
        }
        let global = Arc::clone(&self.global);
        let (a, b, others) = self
            .pair_and_idle(home as usize, target.index as usize)
            .ok_or(status::NOT_FOUND)?;
        crate::world::idle::with_registered(&others, || f(&global, a, b))
    }
}

impl GlobalWorlds for LentWorlds<'_> {
    fn lend(&mut self) {
        if !self.lent_all {
            self.lent_all = true;
            self.borrow_threads(None);
        }
    }

    fn with_world(
        &mut self,
        world: u32,
        f: &mut dyn FnMut(&mut dyn hybrid_plugin_host::api::World) -> Status,
    ) -> Status {
        let Ok(index) = usize::try_from(world) else {
            return status::NOT_FOUND;
        };
        self.visit_world_framed(index, |world, frame| f(&mut PluginWorld(world, frame)))
            .unwrap_or(status::NOT_FOUND)
    }

    fn save_now(&mut self, world: hybrid_abi::WorldHandle, flush: bool) -> Result<(), Status> {
        self.save_checked(world, flush, false)
    }

    fn unload_now(&mut self, world: hybrid_abi::WorldHandle, save: bool) -> Result<(), Status> {
        self.unload_checked(world, save)
    }

    fn change_mode(
        &mut self,
        player: u128,
        value: &hybrid_abi::Value,
    ) -> Option<Result<(), Status>> {
        Some(self.set_mode(player, value))
    }

    fn move_player_now(&mut self, player: u128, to: &hybrid_abi::Location) -> Result<(), Status> {
        self.move_to_world(player, to, |global, a, b| {
            a.move_player_now(global, player, b, to, 0)
        })
    }

    fn move_entity_now(
        &mut self,
        entity: u128,
        to: &hybrid_abi::Location,
        flags: u32,
    ) -> Result<(), Status> {
        let relatives = hybrid_plugin_bridge::teleport_relatives(flags).map_err(|e| e.code)?;
        self.move_to_world(entity, to, |global, a, b| {
            if a.entities().player_by_uuid(entity).is_some() {
                a.move_player_now(global, entity, b, to, relatives)
            } else {
                a.move_entity_now(global, entity, b, to, relatives)
            }
        })
    }

    fn save_players_now(&mut self) -> Result<(), Status> {
        self.save_sessions()
    }

    fn place_fake(&mut self, player: &hybrid_plugin_host::FakePlayer) -> Result<(), Status> {
        self.place_fake_now(player)
    }

    fn remove_fake(&mut self, player: u128) -> Result<(), Status> {
        self.remove_fake_now(player)
    }

    fn take_fake_packet(&mut self, player: u128) -> Result<Option<Vec<u8>>, Status> {
        self.take_fake_packet_now(player)
    }

    fn close_remote(&mut self, player: u128, session: u64) -> bool {
        let Some(i) = self
            .server
            .remote_menus
            .iter()
            .position(|m| m.binding.matches(player, session))
        else {
            return false;
        };
        let entry = self.server.remote_menus.swap_remove(i);
        let a = self
            .handle(entry.home.index)
            .is_some_and(|h| h.generation == entry.home.generation);
        let b = self
            .handle(entry.target.index)
            .is_some_and(|h| h.generation == entry.target.generation);
        let (home, target) = self.pair(entry.home.index as usize, entry.target.index as usize);
        if let Some(home) = home.filter(|_| a) {
            entry.binding.end(home.level_mut());
        }
        if let Some(target) = target.filter(|_| b) {
            entry.binding.release(target.level_mut());
        }
        true
    }

    fn open_remote(
        &mut self,
        player: u128,
        spec: &hybrid_abi::menu_targets::MenuTarget,
        name: &str,
        title: hybrid_plugin_host::Text<'_>,
    ) -> Result<u32, Status> {
        use hybrid_abi::menu_targets::menu_owner;
        use hybrid_game::menu::remote::{Owner, open};
        if spec.reachable != 0 {
            return Err(status::DENIED);
        }
        if self
            .server
            .remote_menus
            .iter()
            .any(|m| m.binding.matches(player, spec.session))
        {
            return Err(status::INVALID_ARGUMENT);
        }
        let index = self.entity_world(player).ok_or(status::NOT_FOUND)?;
        let home = self.handle(index).ok_or(status::NOT_FOUND)?;
        let target = spec.world;
        if index == target.index
            || self
                .handle(target.index)
                .is_none_or(|h| h.generation != target.generation)
        {
            return Err(status::WRONG_OWNER);
        }
        let at = |p: hybrid_abi::BlockPos| hybrid_base::BlockPos::new(p.x, p.y, p.z);
        let owner = match spec.kind {
            menu_owner::PLAYER | menu_owner::ENDER => {
                Owner::Player(spec.entity.to_u128(), spec.kind == menu_owner::ENDER)
            }
            menu_owner::TRADER => Owner::Trader(spec.entity.to_u128()),
            menu_owner::BLOCK => Owner::Block(at(spec.pos), None, [Some(spec.first), None]),
            menu_owner::DOUBLE => Owner::Block(
                at(spec.pos),
                Some(at(spec.other)),
                [Some(spec.first), Some(spec.second)],
            ),
            menu_owner::STATION => Owner::Station(at(spec.pos)),
            menu_owner::ENTITY => Owner::Entity(spec.entity.to_u128()),
            _ => return Err(status::INVALID_ARGUMENT),
        };
        let (Some(a), Some(b)) = self.pair(index as usize, target.index as usize) else {
            return Err(status::NOT_FOUND);
        };
        let (id, binding) = open(
            a.level_mut(),
            b.level_mut(),
            player,
            owner,
            spec.session,
            name,
            crate::plugins::component(title),
        )
        .ok_or(status::DENIED)?;
        self.server.remote_menus.push(RemoteMenu {
            home,
            target,
            binding,
        });
        u32::try_from(id).map_err(|_| status::ERROR)
    }

    fn open_world(&mut self, creator: &WorldCreator<'_>, create: bool) -> Result<u32, Status> {
        self.open_now(creator, create)
    }

    fn hold(&mut self, f: &mut dyn FnMut()) {
        let global = Arc::clone(&self.global);
        crate::plugins::hold_worlds(&global, &mut self.worlds_here(), false, f);
    }

    fn open(&mut self, f: &mut dyn FnMut()) {
        let global = Arc::clone(&self.global);
        crate::plugins::open_worlds(&global, &mut self.worlds_here(), f);
    }

    fn entity_world(&mut self, entity: u128) -> Option<u32> {
        (0..self.global.world.dimensions.len()).find_map(|index| {
            let world = u32::try_from(index).ok()?;
            let mut found = false;
            self.with_world(world, &mut |w| {
                found = w.owns(&hybrid_plugin_host::api::Subject::Entity(
                    hybrid_abi::Uuid::from_u128(entity),
                ));
                status::OK
            });
            found.then_some(world)
        })
    }

    fn travelling(&mut self, entity: u128) -> bool {
        self.global.returning.contains(entity)
            || self.worlds_here().iter().any(|w| w.awaits_entity(entity))
    }
}

/// Only the owner identities outlive the joint borrow. No world reference escapes.
pub(super) struct RemoteMenu {
    home: hybrid_abi::WorldHandle,
    target: hybrid_abi::WorldHandle,
    binding: hybrid_game::menu::remote::Binding,
}

impl LentWorlds<'_> {
    pub(super) fn world(&mut self, index: usize) -> Option<&mut ServerWorld> {
        match &mut self.server.worlds {
            Worlds::Sequential(worlds) => worlds.get_mut(index).and_then(Option::as_mut),
            Worlds::Parallel(_) => self
                .lent
                .get_mut(index)
                .and_then(Option::as_mut)
                .and_then(LentWorld::world),
        }
    }

    pub(super) fn menu_clicks(&mut self) {
        use hybrid_abi::events::event;
        use hybrid_game::menu::shared_click;
        while let Ok((index, player)) = self.server.menu_clicks.try_recv() {
            self.lend();
            let Some(world) = self.world(index as usize) else {
                continue;
            };
            let action = shared_click::take(world.level_mut(), player);
            let mut cursor = None;
            let allowed = action.is_some_and(|action| {
                let mut e = hybrid_plugin_host::GameEvent {
                    kind: match action.kind {
                        hybrid_game::hooks::EventKind::InventoryDrag => event::INVENTORY_DRAG,
                        hybrid_game::hooks::EventKind::InventoryClose => event::INVENTORY_CLOSE,
                        _ => event::INVENTORY_CLICK,
                    },
                    pos: [action.pos.x, action.pos.y, action.pos.z],
                    world: index,
                    entity: player,
                    key: &action.key,
                    item: &action.item,
                    other_item: &action.other_item,
                    text: &action.text,
                    value: action.value,
                    extra: action.extra,
                    flags: action.flags,
                    cause: action.cause,
                    ..Default::default()
                };
                let host = self.global.plugin.plugins.clone();
                let allowed = host.menu_event(self, &mut e) && !e.cancelled;
                cursor = e
                    .item_out
                    .as_deref()
                    .and_then(hybrid_game::hooks::parse_item);
                allowed
            });
            if let Some(world) = self.world(index as usize) {
                shared_click::finish(world.level_mut(), player, allowed, cursor);
            }
        }
    }

    fn handle(&mut self, index: u32) -> Option<hybrid_abi::WorldHandle> {
        let mut handle = None;
        self.with_world(index, &mut |w| {
            handle = Some(w.handle());
            status::OK
        });
        handle
    }

    fn link_pair(global: &Global, home: usize, target: usize) {
        if let Some(j) = global.world.level.writer().journal()
            && let (Ok(a), Ok(b)) = (u16::try_from(home), u16::try_from(target))
        {
            j.link(a);
            j.link(b);
        }
    }

    fn pair(
        &mut self,
        home: usize,
        target: usize,
    ) -> (Option<&mut ServerWorld>, Option<&mut ServerWorld>) {
        Self::link_pair(&self.global, home, target);
        self.borrow_pair(home, target)
    }

    /// [`Self::pair`] and the other worlds this thread has, idle meanwhile: the plugin calls of
    /// the pair's events reach them at once.
    fn pair_and_idle(
        &mut self,
        home: usize,
        target: usize,
    ) -> Option<(
        &mut ServerWorld,
        &mut ServerWorld,
        crate::world::idle::IdleWorlds<'_>,
    )> {
        Self::link_pair(&self.global, home, target);
        let mut worlds = self.worlds_by_index();
        let a = worlds.get_mut(home)?.take()?;
        let b = worlds.get_mut(target)?.take()?;
        Some((a, b, crate::world::idle::IdleWorlds::of(worlds.into_iter())))
    }

    /// The worlds this thread has, by world index.
    fn worlds_by_index(&mut self) -> Vec<Option<&mut ServerWorld>> {
        match &mut self.server.worlds {
            Worlds::Sequential(worlds) => worlds.iter_mut().map(Option::as_mut).collect(),
            Worlds::Parallel(_) => self
                .lent
                .iter_mut()
                .map(|slot| slot.as_mut().and_then(LentWorld::world))
                .collect(),
        }
    }

    fn borrow_pair(
        &mut self,
        home: usize,
        target: usize,
    ) -> (Option<&mut ServerWorld>, Option<&mut ServerWorld>) {
        match &mut self.server.worlds {
            Worlds::Sequential(worlds) => {
                let Ok([a, b]) = worlds.get_disjoint_mut([home, target]) else {
                    return (None, None);
                };
                (a.as_mut(), b.as_mut())
            }
            Worlds::Parallel(_) => {
                let Ok([a, b]) = self.lent.get_disjoint_mut([home, target]) else {
                    return (None, None);
                };
                (
                    a.as_mut().and_then(LentWorld::world),
                    b.as_mut().and_then(LentWorld::world),
                )
            }
        }
    }

    /// The hand-over steps of the departures waiting in every world
    /// ([`crate::world::travel::step`]): each with its two worlds at hand and the other worlds
    /// idle meanwhile, so the plugin calls of the step's events reach every world.
    pub(super) fn travel(&mut self) {
        use crate::world::travel::step::{Pair, step};
        self.lend();
        let global = Arc::clone(&self.global);
        let mut worlds = self.worlds_by_index();
        debug_assert_eq!(
            worlds
                .iter()
                .flatten()
                .map(|w| w.departure_count())
                .sum::<usize>(),
            global.departures.count(),
            "every departure is in its world"
        );
        let mut waiting: Vec<Vec<crate::world::travel::Departure>> = worlds
            .iter_mut()
            .map(|w| w.as_mut().map(|w| w.take_departures()).unwrap_or_default())
            .collect();
        drop(worlds);
        for (source, departures) in waiting.iter_mut().enumerate() {
            let mut left: std::collections::VecDeque<_> = std::mem::take(departures).into();
            while let Some(departure) = left.pop_front() {
                let to = departure.target();
                let target = to.index();
                let mut worlds = self.worlds_by_index();
                let kept = if target == source {
                    let Some(world) = worlds.get_mut(source).and_then(Option::take) else {
                        continue;
                    };
                    let others = crate::world::idle::IdleWorlds::of(worlds.into_iter());
                    crate::world::idle::with_registered(&others, || {
                        step(&global, Pair::One(world), departure)
                    })
                } else {
                    let Some(a) = worlds.get_mut(source).and_then(Option::take) else {
                        continue;
                    };
                    // A target gone meanwhile drops the departure: its player stays.
                    let Some(b) = worlds.get_mut(target).and_then(Option::take) else {
                        a.target_gone(&departure);
                        continue;
                    };
                    let others = crate::world::idle::IdleWorlds::of(worlds.into_iter());
                    crate::world::idle::with_registered(&others, || {
                        step(
                            &global,
                            Pair::Two {
                                source: a,
                                target: b,
                            },
                            departure,
                        )
                    })
                };
                match kept {
                    // A plugin sent the respawn to another world: its step runs with that one.
                    Some(departure) if departure.target() != to => left.push_back(departure),
                    Some(departure) => {
                        if let Some(Some(world)) = self.worlds_by_index().get_mut(source) {
                            world.keep_departure(departure);
                        }
                    }
                    None => {}
                }
            }
        }
    }

    /// Ticks the remote menus (a viewer in one world, the storage in another) with the other
    /// worlds idle meanwhile: the plugin calls of the menus' events reach every world the tick
    /// does not use at once, the storage's world too while the menu closes.
    pub(super) fn tick_menus(&mut self) {
        self.lend();
        let mut menus = std::mem::take(&mut self.server.remote_menus);
        let global = Arc::clone(&self.global);
        menus.retain(|entry| {
            let a = self
                .handle(entry.home.index)
                .is_some_and(|h| h.generation == entry.home.generation);
            let b = self
                .handle(entry.target.index)
                .is_some_and(|h| h.generation == entry.target.generation);
            let home_id = entry.home.index as usize;
            let target_id = entry.target.index as usize;
            if home_id == target_id {
                return false;
            }
            let mut worlds = self.worlds_by_index();
            let home = worlds.get_mut(home_id).and_then(Option::take).filter(|_| a);
            if !b && let Some(target) = worlds.get_mut(target_id) {
                *target = None;
            }
            let others = crate::world::idle::IdleWorlds::of(worlds.into_iter());
            let Some(home) = home else {
                others.with(target_id, |target| {
                    entry.binding.release(target.level_mut());
                });
                return false;
            };
            if !others.has(target_id) {
                entry.binding.end(home.level_mut());
                return false;
            }
            crate::world::idle::with_registered(&others, || {
                let link = || Self::link_pair(&global, home_id, target_id);
                let ticked = others.with(target_id, |target| {
                    entry
                        .binding
                        .tick_input(home.level_mut(), target.level_mut(), link)
                });
                match ticked {
                    Some(Ticked::Open) => return true,
                    Some(Ticked::Close { by_client }) => {
                        entry.binding.close_in(home.level_mut(), by_client);
                    }
                    Some(Ticked::Ended) | None => {}
                }
                others.with(target_id, |target| {
                    entry.binding.release(target.level_mut());
                });
                false
            })
        });
        self.server.remote_menus = menus;
    }
}
