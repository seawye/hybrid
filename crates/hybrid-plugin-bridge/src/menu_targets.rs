//! Typed live menu targets. Validate both halves before opening, and match the actual
//! session on close, even after the protocol window id has wrapped.
use hybrid_abi::menu_targets::{MenuTarget, menu_owner};
use hybrid_abi::{BlockPos, ItemStack, Uuid, WorldHandle, status};
use hybrid_game::hooks::codes::menu_flag;
use hybrid_game::menu::{self, Storage};
use hybrid_plugin_host::api::{Error, MenuTargetsRead, MenuTargetsWrite, Owned, Result, Subject};

use super::{LevelView, PluginWorld, ReadWorld};

fn at(pos: BlockPos) -> hybrid_base::BlockPos {
    hybrid_base::BlockPos::new(pos.x, pos.y, pos.z)
}

fn identity(w: &impl ReadWorld, pos: BlockPos) -> Result<u32> {
    w.level()?
        .block_entity_identity(at(pos))
        .ok_or_else(|| Error::not_found("missing block entity"))
}

fn unlocks(w: &impl ReadWorld, pos: BlockPos, item: &hybrid_game::item::ItemStack) -> Result<bool> {
    let level = w.level()?;
    let pos = at(pos);
    if level.loaded_block(pos).is_none() {
        return Err(Error::code(status::NOT_LOADED));
    }
    Ok(hybrid_game::block::unlocks(level, pos, item))
}

/// The block a target names still holds the block entity it was captured with.
fn block_there(level: &hybrid_game::level::Level, target: &MenuTarget) -> bool {
    let (pos, other) = (at(target.pos), at(target.other));
    level.block_entity_identity(pos) == Some(target.first)
        && (target.kind != menu_owner::DOUBLE
            || level.block_entity_identity(other) == Some(target.second)
                && level.loaded_block(pos).is_some_and(|s| {
                    hybrid_game::block::double_chest_partner(level, s, pos) == Some(other)
                }))
}

impl MenuTargetsRead for PluginWorld<'_> {
    fn identity(&self, _world: WorldHandle, pos: BlockPos) -> Result<u32> {
        identity(self, pos)
    }

    fn unlocks(&self, _world: WorldHandle, pos: BlockPos, item: ItemStack) -> Result<bool> {
        unlocks(self, pos, &self.1.plugin().item_stacks.get(item)?)
    }
}
impl MenuTargetsRead for LevelView<'_> {
    fn identity(&self, _world: WorldHandle, pos: BlockPos) -> Result<u32> {
        identity(self, pos)
    }

    fn unlocks(&self, _world: WorldHandle, pos: BlockPos, item: ItemStack) -> Result<bool> {
        unlocks(self, pos, &self.stacks.get(item)?)
    }
}
impl MenuTargetsWrite for LevelView<'_> {}

impl MenuTargetsWrite for PluginWorld<'_> {
    fn open_target(
        &mut self,
        player: Uuid,
        target: &MenuTarget,
        name: &str,
        title: hybrid_plugin_host::Text<'_>,
    ) -> Result<u32> {
        if target.size < hybrid_abi::size_of::<MenuTarget>()
            || target.session == 0
            || title.as_str().len() > super::inventories::MAX_TITLE
        {
            return Err(Error::invalid("invalid menu target or title"));
        }
        if !self.owns(&Subject::World(target.world)) {
            return Err(Error::code(status::WRONG_OWNER));
        }
        let title = super::component(title);
        let level = self.0.level_mut();
        let viewer = level
            .entities
            .player_by_uuid(player.to_u128())
            .ok_or_else(|| Error::not_found("missing viewer"))?;
        let owner = target.entity.to_u128();
        let pos = at(target.pos);
        let expected = match target.kind {
            menu_owner::PLAYER | menu_owner::ENDER => {
                let other = level
                    .entities
                    .player_by_uuid(owner)
                    .ok_or_else(|| Error::not_found("missing storage owner"))?;
                let ender = target.kind == menu_owner::ENDER;
                menu::open_player_storage(level, viewer, other, ender, title)
                    .ok_or_else(|| Error::not_found("storage not available"))?;
                if ender && other == viewer {
                    Storage::Ender(hybrid_base::BlockPos::default())
                } else {
                    Storage::Player(other, ender)
                }
            }
            menu_owner::TRADER => {
                let id = level
                    .entities
                    .store
                    .by_uuid(owner)
                    .ok_or_else(|| Error::not_found("missing trader"))?;
                hybrid_game::mob::open_named_trade(level, id, viewer, false, Some(title))
                    .map_err(|_| Error::code(status::DENIED))?;
                Storage::Merchant(id)
            }
            menu_owner::ENTITY | menu_owner::MOUNT => {
                let id = level
                    .entities
                    .store
                    .by_uuid(owner)
                    .ok_or_else(|| Error::not_found("missing menu owner"))?;
                let mount = target.kind == menu_owner::MOUNT;
                menu::open_entity(level, viewer, id, mount, title)
                    .ok_or_else(|| Error::not_found("missing menu provider"))?;
                if mount {
                    Storage::Mount(id)
                } else {
                    Storage::Entity(id)
                }
            }
            menu_owner::BLOCK | menu_owner::DOUBLE | menu_owner::STATION => {
                let other = at(target.other);
                if target.kind != menu_owner::STATION && !block_there(level, target) {
                    return Err(Error::not_found("menu owner replaced"));
                }
                let storage = match target.kind {
                    menu_owner::STATION => Storage::Local,
                    menu_owner::DOUBLE => Storage::Double(pos, other),
                    _ => Storage::Block(pos),
                };
                menu::open_bound(level, viewer, name, title, pos, target.session)
                    .ok_or_else(|| Error::not_found("missing menu provider"))?;
                storage
            }
            _ => return Err(Error::invalid("unknown live menu owner")),
        };
        let menu = level
            .entities
            .player_mut(viewer)
            .and_then(|p| p.inventory.container.as_mut())
            .ok_or_else(|| Error::not_found("no open menu"))?;
        if menu.storage != expected
            || matches!(expected, Storage::Block(_) | Storage::Double(..))
                && menu.opened_on[0] != Some(target.first)
            || matches!(expected, Storage::Double(..)) && menu.opened_on[1] != Some(target.second)
        {
            menu::close_for_as(level, viewer, menu_flag::UNUSABLE);
            return Err(Error::not_found("menu binding changed"));
        }
        menu.session = target.session;
        menu.reachable = target.reachable != 0;
        u32::try_from(menu.state.container_id).map_err(|_| Error::invalid("invalid menu id"))
    }

    fn prepare_target(&mut self, player: Uuid, target: &MenuTarget, name: &str) -> Result<bool> {
        if target.size < hybrid_abi::size_of::<MenuTarget>() || target.session == 0 {
            return Err(Error::invalid("invalid menu target"));
        }
        if !self.owns(&Subject::World(target.world)) {
            return Err(Error::code(status::WRONG_OWNER));
        }
        if !matches!(target.kind, menu_owner::BLOCK | menu_owner::DOUBLE) {
            return Ok(true);
        }
        let level = self.0.level_mut();
        let viewer = level
            .entities
            .player_by_uuid(player.to_u128())
            .ok_or_else(|| Error::not_found("missing viewer"))?;
        if !block_there(level, target) {
            return Err(Error::not_found("menu owner replaced"));
        }
        menu::prepare_bound(level, viewer, name, at(target.pos), target.session)
            .ok_or_else(|| Error::not_found("missing menu provider"))
    }

    fn close_target(&mut self, player: Uuid, session: u64) -> Result<bool> {
        let level = self.0.level_mut();
        let id = level
            .entities
            .player_by_uuid(player.to_u128())
            .ok_or_else(|| Error::not_found("missing viewer"))?;
        Ok(session != 0
            && menu::open_container(level, id).is_some_and(|m| m.session == session)
            && menu::close_for(level, id))
    }
}

impl hybrid_plugin_host::api::MenuStorageWrite for LevelView<'_> {}

impl hybrid_plugin_host::api::MenuStorageWrite for PluginWorld<'_> {
    fn restore(&mut self, player: Uuid, handle: hybrid_abi::ItemStack) -> Result<bool> {
        let stack = self.1.plugin().item_stacks.get(handle)?;
        let level = self.0.level_mut();
        let id = level
            .entities
            .player_by_uuid(player.to_u128())
            .ok_or_else(|| Error::not_found("missing viewer"))?;
        let p = level
            .entities
            .player_mut(id)
            .ok_or_else(|| Error::not_found("missing inventory"))?;
        if !p.inventory.restore_deposit(stack) {
            return Ok(false);
        }
        hybrid_game::player::send_inventory(&mut level.entities, id);
        self.link_inventory();
        Ok(true)
    }

    fn restore_saved(
        &mut self,
        player: Uuid,
        stack: hybrid_abi::ItemStack,
        receipt: Uuid,
    ) -> Result<bool> {
        let stack = self.1.plugin().item_stacks.get(stack)?;
        if stack.is_empty() {
            return Err(Error::invalid("empty deposit"));
        }
        self.0
            .restore_saved(player.to_u128(), stack, receipt.to_u128())
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::WouldBlock {
                    return Error::new(status::DENIED, "retry after a joint world save");
                }
                log::error!("Failed to commit a saved menu return: {e}");
                Error::new(status::ERROR, "cannot commit menu return")
            })
    }

    fn attach(&mut self, player: Uuid, session: u64, first: u64, second: u64) -> Result<()> {
        let stores = &self.1.plugin().item_stacks.containers;
        let first = stores.get(first)?;
        let second = (second != 0).then(|| stores.get(second)).transpose()?;
        let level = self.0.level_mut();
        let viewer = level
            .entities
            .player_by_uuid(player.to_u128())
            .ok_or_else(|| Error::not_found("missing viewer"))?;
        let menu = level
            .entities
            .player_mut(viewer)
            .and_then(|p| p.inventory.container.as_mut())
            .ok_or_else(|| Error::not_found("missing session"))?;
        if !menu.attach_storage(session, first, second) {
            return Err(Error::invalid("invalid fallback storage"));
        }
        Ok(())
    }
}

impl hybrid_plugin_host::api::MenuStorageGlobal for super::Services {
    fn track(&self, _caller: &hybrid_plugin_host::api::Caller<'_>, container: u64) -> Result<()> {
        self.stacks.containers.get(container)?.track();
        Ok(())
    }

    fn deposits(
        &self,
        _caller: &hybrid_plugin_host::api::Caller<'_>,
        container: u64,
    ) -> Result<String> {
        use std::fmt::Write;
        let shared = self.stacks.containers.get(container)?;
        if std::sync::Arc::strong_count(&shared) != 2 {
            return Err(Error::code(status::WRONG_PHASE));
        }
        let mut lines = String::new();
        for (slot, owner, count) in shared.deposits() {
            let _ = writeln!(lines, "{slot} {count} {owner:032x}");
        }
        Ok(lines)
    }
}
