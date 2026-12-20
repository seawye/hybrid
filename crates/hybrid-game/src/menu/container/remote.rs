//! Menus spanning two worlds. The viewer keeps the cursor and payments. Only the common
//! phase, with both levels lent, installs the live target for a click or broadcast.
use super::{ContainerView, MenuKind, MenuRequest, Storage};
use crate::inventory::Drop;
use crate::menu::MenuSlots;
use crate::mob::fam::village::{self, merchant};
use crate::state::Level;
use hybrid_base::{BlockPos, Vec3};
use hybrid_protocol::sets::ServerboundPlay as Packet;
use hybrid_protocol::text::Component;
use hybrid_world::entity::EntityId;

/// Slot owner resolved under both world borrows.
#[derive(Clone, Copy, Debug)]
pub enum Owner {
    /// 36 storage or 27 ender slots.
    Player(u128, bool),
    /// A living merchant.
    Trader(u128),
    /// A block with optional second half and the identities captured at build.
    Block(BlockPos, Option<BlockPos>, [Option<u32>; 2]),
    /// Workstation slots owned by the session.
    Station(BlockPos),
}

/// A binding in the global phase. It contains no copy of either inventory.
#[derive(Debug)]
pub struct Binding {
    viewer: u128,
    session: u64,
    storage: Storage,
    identities: [Option<u32>; 2],
    spectator: bool,
}

pub(crate) fn trading(level: &Level, id: EntityId, viewer: u128, session: u64) -> bool {
    level.entities.mob(id).is_some_and(|m| {
        let trade = &village::state(m).merchant;
        m.is_alive() && trade.remote_trade == Some(session) && trade.trading_uuid == viewer
    })
}

fn request(level: &mut Level, owner: Owner, name: &str, title: Component) -> Option<MenuRequest> {
    let (storage, menu) = match owner {
        Owner::Player(uuid, ender) => {
            let id = level.entities.player_by_uuid(uuid)?;
            (
                Storage::Player(id, ender),
                MenuKind::Generic {
                    rows: if ender { 3 } else { 4 },
                },
            )
        }
        Owner::Block(pos, other, identity) => {
            let request = super::plugin::bound_request(level, None, name, title, pos)?;
            let expected = other.map_or(Storage::Block(pos), |b| Storage::Double(pos, b));
            return (request.storage == expected && super::opened_on(level, expected) == identity)
                .then_some(request);
        }
        Owner::Station(pos) => {
            let request = super::plugin::bound_request(level, None, name, title, pos)?;
            return (request.storage == Storage::Local).then_some(request);
        }
        Owner::Trader(uuid) => {
            let id = level.entities.store.by_uuid(uuid)?;
            let m = level.entities.mob(id)?;
            if !matches!(
                m.kind,
                crate::mob::Kind::Villager | crate::mob::Kind::WanderingTrader
            ) || !m.is_alive()
            {
                return None;
            }
            let trade = &village::state(m).merchant;
            if trade.trading_player.is_some() || trade.remote_trade.is_some() {
                return None;
            }
            merchant::offers_in_level(level, id)?;
            (Storage::Merchant(id), MenuKind::Merchant)
        }
    };
    Some(MenuRequest {
        player: None,
        storage,
        menu,
        title,
        pos: BlockPos::default(),
        block: hybrid_data::block::ids::AIR,
    })
}

/// Both worlds have been lent to the same global callback.
pub fn open(
    home: &mut Level,
    target: &mut Level,
    viewer: u128,
    owner: Owner,
    session: u64,
    name: &str,
    title: Component,
) -> Option<(i32, Binding)> {
    let player = home.entities.player_by_uuid(viewer)?;
    let request = request(target, owner, name, title)?;
    let storage = request.storage;
    let facts = merchant::player_facts(&home.entities, player)?;
    super::with_player(home, player, |inv, home, who, _, drops, sink| {
        super::close(inv, home, who, drops, Some(sink));
        if let Storage::Merchant(id) = storage {
            let m = target.entities.mob_mut(id)?;
            let trade = &mut village::state_mut(m).merchant;
            trade.remote_trade = Some(session);
            trade.trading_uuid = facts.0;
            trade.trading_hero = facts.1;
            merchant::update_special_prices(m);
        }
        let binding = Binding {
            viewer,
            session,
            storage,
            identities: super::opened_on(target, storage),
            spectator: who.spectator,
        };
        super::open_with(inv, target, request, who, drops, sink, None);
        let Some(menu) = inv.container.as_deref_mut() else {
            binding.release(target);
            return None;
        };
        menu.player = viewer;
        menu.session = session;
        menu.reachable = false;
        menu.storage = Storage::Local;
        menu.plugin = true;
        menu.remote = Some(Vec::new());
        Some((menu.state.container_id, binding))
    })
    .flatten()
}

impl Binding {
    /// The caller's session key, independent of the wrapping window id.
    pub fn matches(&self, viewer: u128, session: u64) -> bool {
        self.viewer == viewer && self.session == session
    }

    /// Drop only this session's ownership, including on loss of the viewer world.
    pub fn release(&self, target: &mut Level) {
        let positions = match self.storage {
            Storage::Merchant(id) => {
                if trading(target, id, self.viewer, self.session)
                    && let Some(m) = target.entities.mob_mut(id)
                {
                    village::state_mut(m).merchant.remote_trade = None;
                }
                return;
            }
            Storage::Block(a) => [Some(a), None],
            Storage::Double(a, b) => [Some(a), Some(b)],
            _ => return,
        };
        for (i, p) in positions.into_iter().enumerate() {
            if let Some(pos) = p
                && target.block_entity_identity(pos) == self.identities[i]
            {
                crate::block::container::stop_open(target, pos, self.spectator, None);
            }
        }
    }

    /// The home world lost the owner world. Return the viewer's own inputs once.
    pub fn end(&self, home: &mut Level) {
        if let Some(player) = home.entities.player_by_uuid(self.viewer)
            && super::open_container(home, player)
                .is_some_and(|m| m.remote.is_some() && m.session == self.session)
        {
            super::close_for(home, player);
        }
    }

    fn valid(&self, menu: &super::ContainerMenu, level: &Level) -> bool {
        match self.storage {
            Storage::Merchant(id) => trading(level, id, self.viewer, self.session),
            _ => super::menu_still_valid(menu, level, None, &|_| true, &|_| true),
        }
    }

    /// Dispatch queued actions in packet order, then park the session again. Returns
    /// false when the menu closed or the viewer left.
    pub fn tick(&self, home: &mut Level, target: &mut Level) -> bool {
        self.tick_guarded(home, target, || {})
    }

    /// Mark both owners before processing input, detaching storage or closing the menu.
    /// A broadcast alone does not move items between owners.
    pub fn tick_guarded(&self, home: &mut Level, target: &mut Level, link: impl FnOnce()) -> bool {
        let Some(player) = home.entities.player_by_uuid(self.viewer) else {
            return false;
        };
        let Some(pos) = home.entities.store.get(player).map(|p| p.pos()) else {
            return false;
        };
        let Some(p) = home.entities.player_mut(player) else {
            return false;
        };
        let sink = p.connection.sink.clone();
        let inv = &mut p.inventory;
        let Some(menu) = inv.container.as_mut().filter(|m| m.session == self.session) else {
            return false;
        };
        let Some(queue) = menu.remote.take() else {
            return false;
        };
        if menu.shared.is_none() && !(menu.kind == MenuKind::Beacon && menu.opened_on[0].is_none())
        {
            menu.storage = self.storage;
            menu.plugin = false;
        }
        let replaced = super::detached::changed(menu, target);
        let mut drops = Vec::new();
        let mut keep = self.valid(menu, target);
        if !queue.is_empty() || replaced || !keep {
            link();
        }
        if keep {
            let mode = p.game_mode;
            super::with_view(
                inv,
                target,
                pos,
                Some(&mut p.survival.xp),
                Some(&mut p.survival.random),
                |view| {
                    if view.menu.kind == MenuKind::Merchant {
                        view.flush_merchant(sink.as_ref());
                    }
                    for packet in queue {
                        if matches!(&packet, Packet::ContainerClose(c) if c.container_id == view.menu.state.container_id)
                        {
                            keep = false;
                            break;
                        }
                        if !replaced
                            && !super::detached::changed(view.menu, view.level)
                            && mode != hybrid_config::GameMode::Spectator
                            && p.survival.health > 0.0
                        {
                            if let Packet::PlaceRecipe(recipe) = packet {
                                place_recipe(
                                    view,
                                    &recipe,
                                    mode,
                                    &p.recipe_book,
                                    &mut drops,
                                    sink.as_ref(),
                                );
                            } else {
                                self.apply(view, packet, mode, &mut drops);
                            }
                        }
                        keep = self.valid(view.menu, view.level);
                        if !keep {
                            break;
                        }
                        crate::menu::send_all(view, sink.as_ref());
                    }
                    if keep {
                        view.flush_result_updates(sink.as_ref());
                        crate::menu::broadcast_changes(view, sink.as_ref());
                    }
                },
            );
        }
        if let Some(menu) = inv.container.as_mut() {
            menu.storage = Storage::Local;
            menu.plugin = true;
            menu.remote = Some(Vec::new());
        }
        for drop in drops {
            crate::block::drops::spawn_item(home, pos, drop.stack, Vec3::default(), 40, None);
        }
        if !keep {
            self.end(home);
        }
        keep
    }

    fn apply(
        &self,
        view: &mut ContainerView<'_>,
        packet: Packet,
        mode: hybrid_config::GameMode,
        drops: &mut Vec<Drop>,
    ) {
        let data = view.level.game_data_arc().cloned();
        let data = data.as_deref();
        let id = view.menu.state.container_id;
        let infinite = mode == hybrid_config::GameMode::Creative;
        view.menu.state.creative = infinite;
        view.menu.may_build = mode != hybrid_config::GameMode::Adventure;
        match packet {
            Packet::ContainerClick(p)
                if p.container_id == id && crate::menu::is_valid_slot_index(view, p.slot) =>
            {
                let hooks = view.level.hooks().cloned();
                if let Some(hooks) = hooks
                    && !view.click_events(data, &*hooks, self.viewer, p.slot, p.button, p.input)
                {
                    return;
                }
                if self.valid(view.menu, view.level)
                    && !super::detached::changed(view.menu, view.level)
                {
                    super::click(
                        data,
                        view,
                        p.slot,
                        p.button,
                        p.input,
                        crate::menu::ClickContext { infinite },
                        drops,
                    );
                }
            }
            Packet::ContainerButtonClick(p) if p.container_id == id => {
                view.button(data, p.button_id, drops);
            }
            Packet::ContainerSlotStateChanged(p) if p.container_id == id => {
                view.crafter_slot_state(p.slot_id, p.new_state);
            }
            Packet::SelectTrade(p) if view.menu.kind == MenuKind::Merchant => {
                view.merchant_select(data, p.item);
            }
            Packet::SetBeacon(p) if view.menu.kind == MenuKind::Beacon => {
                view.update_beacon(p.primary, p.secondary);
            }
            Packet::SelectBundleItem(p) => {
                let Ok(slot) = usize::try_from(p.slot_id) else {
                    return;
                };
                if slot >= view.slot_count() {
                    return;
                }
                let stack = view.item(slot);
                if let Some(mut contents) =
                    hybrid_item::bundle::Contents::of(stack, view.inv.bundle_selection)
                {
                    let index = view.level.hooks().map_or(p.selected_item_index, |hooks| {
                        crate::inventory_events::bundle_select(
                            &**hooks,
                            self.viewer,
                            p.slot_id,
                            stack,
                            contents.selected,
                            p.selected_item_index,
                        )
                    });
                    contents.toggle_selected(index);
                    view.inv.bundle_selection = (contents.selected >= 0)
                        .then(|| (hybrid_item::bundle::key(stack), contents.selected));
                }
            }
            Packet::RenameItem(p) if view.menu.kind == MenuKind::Anvil => {
                view.rename(data, &p.name);
            }
            _ => {}
        }
    }
}

fn place_recipe(
    view: &mut ContainerView<'_>,
    packet: &hybrid_protocol::packets::play::serverbound::PlaceRecipe,
    mode: hybrid_config::GameMode,
    book: &crate::recipe::book::PlayerRecipeBook,
    drops: &mut Vec<Drop>,
    sink: &dyn crate::sink::PacketSink,
) {
    if packet.container_id != view.menu.state.container_id {
        return;
    }
    let Some(data) = view.level.game_data_arc().cloned() else {
        return;
    };
    let recipes = &data.recipes;
    let Some(entry) = recipes
        .book
        .entry(packet.recipe)
        .filter(|e| book.contains(&e.id))
    else {
        return;
    };
    let mut max = packet.use_max_items;
    let kind = crate::hooks::EventKind::PlayerRecipeBookClick;
    if let Some(hooks) = view.level.hooks_for(kind)
        && let Some(event) = crate::gameplay_events::player_event(
            &*hooks,
            crate::hooks::HookWorld::of(view.level),
            kind,
            view.menu.player,
            |e| {
                e.key = entry.id.to_string();
                e.flags = u32::from(max);
            },
        )
    {
        if event.cancelled {
            return;
        }
        max = event.flags != 0;
    }
    let Some(placement) = recipes.placement(entry.recipe) else {
        return;
    };
    let Some((grid, matches)) =
        crate::menu::recipe_place::container_grid(view, &data, entry.recipe)
    else {
        return;
    };
    if crate::menu::recipe_place::place(
        Some(&data),
        view,
        &grid,
        &placement,
        matches,
        max,
        mode == hybrid_config::GameMode::Creative,
        drops,
    ) && let Some(display) = recipes.book.display(Some(&data), packet.recipe)
    {
        sink.send(
            &hybrid_protocol::packets::play::clientbound::PlaceGhostRecipe {
                container_id: packet.container_id,
                display,
            },
        );
    }
}
