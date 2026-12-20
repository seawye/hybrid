//! Worlds lent to plugin callbacks of the global owner (`enable`, global tasks): between ticks
//! no world ticks, so the server thread may borrow every world. In parallel mode each world
//! thread hands its world over and waits until it gets it back.

use std::sync::Arc;
use std::sync::mpsc::{self, Sender};

use hybrid_abi::{Status, status};
use hybrid_plugin_host::{GlobalWorlds, WorldCreator};

mod input;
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
    back: Sender<Box<ServerWorld>>,
}

impl LentWorld {
    fn world(&mut self) -> Option<&mut ServerWorld> {
        self.world.as_deref_mut()
    }
}

impl Drop for LentWorld {
    fn drop(&mut self) {
        if let Some(world) = self.world.take() {
            // The thread waits for it; it is gone only when that thread is.
            let _ = self.back.send(world);
        }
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
        back,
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
    wait.recv().ok()
}

/// The worlds of a server for one batch of global callbacks.
pub(crate) struct LentWorlds<'a> {
    server: &'a mut Server,
    global: Arc<Global>,
    /// Parallel mode: the worlds the threads lent, by world index.
    lent: Vec<Option<LentWorld>>,
    lent_all: bool,
}

impl<'a> LentWorlds<'a> {
    pub(crate) fn new(server: &'a mut Server) -> LentWorlds<'a> {
        let global = Arc::clone(&server.global);
        LentWorlds {
            server,
            global,
            lent: Vec::new(),
            lent_all: false,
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
        for lent in replies {
            let index = lent.id.index();
            if self.lent.len() <= index {
                self.lent.resize_with(index + 1, || None);
            }
            if let Some(slot) = self.lent.get_mut(index) {
                *slot = Some(lent);
            }
        }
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
        let id = self
            .server
            .open_world_unannounced(&spec, create)
            .map_err(|e| {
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

impl LentWorlds<'_> {
    /// The overworld and the levels of the other worlds by world index (`None` at the
    /// overworld's), once the threads lent them ([`GlobalWorlds::lend`]); `None` in sequential
    /// mode or without an overworld.
    pub(super) fn overworld_and_others(
        &mut self,
    ) -> Option<(&mut ServerWorld, crate::commands::OtherLevels<'_>)> {
        let mut worlds = self
            .lent
            .iter_mut()
            .map(|slot| slot.as_mut().and_then(LentWorld::world));
        let overworld = worlds.next().flatten()?;
        let others = std::iter::once(None)
            .chain(worlds.map(|w| w.map(ServerWorld::level_mut)))
            .collect();
        Some((overworld, others))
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

    fn move_player_now(
        &mut self,
        player: u128,
        to: &hybrid_abi::Location,
    ) -> Result<(), Status> {
        let home = self.entity_world(player).ok_or(status::NOT_FOUND)?;
        if home == to.world.index {
            return Err(status::INVALID_ARGUMENT);
        }
        let target = self.handle(to.world.index).ok_or(status::NOT_FOUND)?;
        if target.generation != to.world.generation {
            return Err(status::NOT_FOUND);
        }
        let global = Arc::clone(&self.global);
        let (Some(a), Some(b)) = self.pair(home as usize, target.index as usize) else {
            return Err(status::NOT_FOUND);
        };
        a.move_player_now(&global, player, b, to)
    }

    fn save_players_now(&mut self) -> Result<(), Status> {
        self.save_sessions()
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
                host.menu_event(self, &mut e) && !e.cancelled
            });
            if let Some(world) = self.world(index as usize) {
                shared_click::finish(world.level_mut(), player, allowed);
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
            let (home, target) = self.borrow_pair(home_id, target_id);
            match (home.filter(|_| a), target.filter(|_| b)) {
                (Some(home), Some(target)) => {
                    let link = || Self::link_pair(&global, home_id, target_id);
                    if entry
                        .binding
                        .tick_guarded(home.level_mut(), target.level_mut(), link)
                    {
                        return true;
                    }
                    entry.binding.release(target.level_mut());
                }
                (Some(home), None) => entry.binding.end(home.level_mut()),
                (None, Some(target)) => entry.binding.release(target.level_mut()),
                (None, None) => {}
            }
            false
        });
        self.server.remote_menus = menus;
    }
}
