//! Menus: [`Menu`] to open one, [`OpenMenu`] for the one a player has open, [`MenuTarget`]
//! for live menus over real holders, [`Offer`] for trades and [`LockedSlots`] for clicks.

use std::sync::atomic::{AtomicU64, Ordering};

use hybrid_abi::inventories::{
    AnvilState, MenuSpec, MerchantMenuInfo, MerchantOffer, SlotItem, holder,
};
use hybrid_abi::menu_targets::menu_owner;
use hybrid_abi::{self as abi, BlockPos, Uuid, WorldHandle};

use crate::container::{Container, holder_record, read_slots};
use crate::ctx::Ctx;
use crate::error::{ErrorCode, Result};
use crate::event::{ClickEvent, DragEvent, Event as _};
use crate::item::ItemStack;
use crate::key::Key;
use crate::raw;
use crate::text::Text;

/// A menu to open for a player ([`PlayerMut::open`](crate::PlayerMut::open)): a menu type, a
/// title and its stacks, a shared [`Container`], a workstation's block or a merchant's offers.
/// Clicks arrive as [`InventoryClick`](crate::event::InventoryClick) events marked as a plugin
/// menu ([`abi::events::menu_flag::PLUGIN`]); [`LockedSlots`] keeps slots as they are.
#[derive(Debug)]
pub struct Menu {
    kind: String,
    title: Text,
    items: Vec<(u32, ItemStack)>,
    container: u64,
    bound: Option<BlockPos>,
    offers: Option<Vec<Offer>>,
}

impl Menu {
    /// A menu of a type (`minecraft:generic_9x3`, `hopper`, `anvil`, ...) with a title.
    pub fn new(menu_type: &str, title: Text) -> Menu {
        Menu {
            kind: menu_type.to_owned(),
            title,
            items: Vec::new(),
            container: 0,
            bound: None,
            offers: None,
        }
    }

    /// A chest menu of `rows` rows of 9 slots (1 to 6, `minecraft:generic_9x<rows>`).
    pub fn chest(rows: u32, title: Text) -> Menu {
        Menu::new(&format!("minecraft:generic_9x{rows}"), title)
    }

    /// A menu showing the slots of a container, shared with every other menu over it; the
    /// menu type must have as many slots as the container.
    pub fn over(menu_type: &str, title: Text, container: &Container) -> Menu {
        let mut menu = Menu::new(menu_type, title);
        menu.container = container.handle();
        menu
    }

    /// A plugin's merchant (Bukkit's `Server.createMerchant`) trading the [`offer`](Self::offer)s:
    /// trades work as Vanilla's and count the offers' uses, without a villager's levels.
    pub fn merchant(title: Text) -> Menu {
        let mut menu = Menu::new("minecraft:merchant", title);
        menu.offers = Some(Vec::new());
        menu
    }

    /// Puts a stack into a slot (not with a container).
    #[must_use]
    pub fn set(mut self, slot: u32, stack: ItemStack) -> Menu {
        self.items.retain(|(s, _)| *s != slot);
        self.items.push((slot, stack));
        self
    }

    /// Binds a workstation menu (`anvil`, `crafting`, `enchantment`, ...) to its block in the
    /// player's world: it works as one the block opened (an anvil wears, the menu closes when
    /// the block is gone or the player walks away).
    #[must_use]
    pub fn bound_to(mut self, block: BlockPos) -> Menu {
        self.bound = Some(block);
        self
    }

    /// Adds a trade of a [`merchant`](Self::merchant).
    #[must_use]
    pub fn offer(mut self, offer: Offer) -> Menu {
        self.offers.get_or_insert_with(Vec::new).push(offer);
        self
    }

    pub(crate) fn open(&self, ctx: &Ctx<'_>, player: Uuid) -> Result<u32> {
        let items: Vec<SlotItem> = self
            .items
            .iter()
            .map(|(slot, stack)| SlotItem {
                slot: *slot,
                stack: stack.handle(),
            })
            .collect();
        let spec = MenuSpec {
            size: abi::size_of::<MenuSpec>(),
            menu_type: abi::Str::new(&self.kind),
            title: self.title.raw(),
            items: abi::Items::new(&items),
            container: self.container,
            bound: abi::Bool::from(self.bound.is_some()),
            block: self.bound.unwrap_or(BlockPos { x: 0, y: 0, z: 0 }),
            offers: if self.offers.is_some() {
                abi::Str::new("[]")
            } else {
                abi::Str::EMPTY
            },
        };
        let id = raw::inventories::open_menu(ctx, player, &spec)?;
        if let Some(offers) = self.offers.as_deref().filter(|o| !o.is_empty()) {
            let set = OpenMenu::new(ctx, player).set_offers(offers);
            if set.is_err() {
                let _ = raw::inventories::close_menu(ctx, player);
            }
            set?;
        }
        Ok(id)
    }
}

/// A trade of a merchant (Vanilla's `MerchantOffer`, Bukkit's `MerchantRecipe`): a price of
/// one or two stacks for a result. A price matches stacks of its item with the components the
/// price stack sets.
#[derive(Debug)]
pub struct Offer {
    /// The first price.
    pub buy: ItemStack,
    /// The second price.
    pub buy_b: Option<ItemStack>,
    /// What it sells.
    pub sell: ItemStack,
    /// How often it was traded since the merchant restocked.
    pub uses: i32,
    /// How often it can be traded before the merchant restocks.
    pub max_uses: i32,
    /// The experience a villager gains with a trade.
    pub xp: i32,
    /// How much demand and reputation change the first price.
    pub price_multiplier: f32,
    /// The demand, which raises the first price with the next restock.
    pub demand: i32,
    /// The price change of the player's reputation and effects.
    pub special_price: i32,
    /// Whether a trade drops experience orbs for the player.
    pub reward_exp: bool,
}

impl Offer {
    /// A trade of `buy` for `sell`, `max_uses` times, otherwise as Bukkit's
    /// `MerchantRecipe(result, maxUses)`: no experience, no price changes.
    pub fn new(buy: ItemStack, sell: ItemStack, max_uses: i32) -> Offer {
        Offer {
            buy,
            buy_b: None,
            sell,
            uses: 0,
            max_uses,
            xp: 0,
            price_multiplier: 0.0,
            demand: 0,
            special_price: 0,
            reward_exp: false,
        }
    }

    /// With a second price.
    #[must_use]
    pub fn and(mut self, buy_b: ItemStack) -> Offer {
        self.buy_b = Some(buy_b);
        self
    }

    fn raw(&self) -> MerchantOffer {
        MerchantOffer {
            size: abi::size_of::<MerchantOffer>(),
            uses: self.uses,
            buy: self.buy.handle(),
            buy_b: self
                .buy_b
                .as_ref()
                .map_or(abi::item_stack::EMPTY, ItemStack::handle),
            sell: self.sell.handle(),
            max_uses: self.max_uses,
            xp: self.xp,
            price_multiplier: self.price_multiplier,
            demand: self.demand,
            special_price: self.special_price,
            reward_exp: abi::Bool::from(self.reward_exp),
        }
    }

    /// Takes over the new handles of a record the host wrote.
    fn from_raw(raw: &MerchantOffer) -> Offer {
        Offer {
            buy: ItemStack::from_handle(raw.buy),
            buy_b: (raw.buy_b != abi::item_stack::EMPTY).then(|| ItemStack::from_handle(raw.buy_b)),
            sell: ItemStack::from_handle(raw.sell),
            uses: raw.uses,
            max_uses: raw.max_uses,
            xp: raw.xp,
            price_multiplier: raw.price_multiplier,
            demand: raw.demand,
            special_price: raw.special_price,
            reward_exp: raw.reward_exp != 0,
        }
    }
}

/// The offers of a merchant holder.
fn offers_of(ctx: &Ctx<'_>, kind: u32, entity: Uuid) -> Result<Vec<Offer>> {
    let mut out = Vec::new();
    raw::inventories::offers(ctx, &holder_record(kind, entity, 0), &mut |o| {
        out.push(Offer::from_raw(o));
    })?;
    Ok(out)
}

/// Replaces the offers of a merchant holder.
fn set_offers_of(ctx: &Ctx<'_>, kind: u32, entity: Uuid, offers: &[Offer]) -> Result<()> {
    let records: Vec<MerchantOffer> = offers.iter().map(Offer::raw).collect();
    raw::inventories::set_offers(ctx, &holder_record(kind, entity, 0), &records)
}

/// The offers of a villager or wandering trader on the context's owner (none before a player
/// first traded with it).
pub fn merchant_offers(ctx: &Ctx<'_>, merchant: Uuid) -> Result<Vec<Offer>> {
    offers_of(ctx, holder::ENTITY, merchant)
}

/// Replaces the offers of a villager or wandering trader; players trading with it see them at
/// once (at most 1024).
pub fn set_merchant_offers(ctx: &Ctx<'_>, merchant: Uuid, offers: &[Offer]) -> Result<()> {
    set_offers_of(ctx, holder::ENTITY, merchant, offers)
}

/// `Ok(None)` for `NotFound`.
fn found<T>(result: Result<T>) -> Result<Option<T>> {
    match result {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.code() == ErrorCode::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The menu a player on the context's owner has open (any menu, also one a block opened):
/// slots, cursor, title, data slots and the anvil, merchant and recipe of workstations
/// ([`PlayerMut::menu`](crate::PlayerMut::menu)).
#[derive(Clone, Copy, Debug)]
pub struct OpenMenu<'c> {
    ctx: &'c Ctx<'c>,
    player: Uuid,
}

impl<'c> OpenMenu<'c> {
    pub(crate) fn new(ctx: &'c Ctx<'c>, player: Uuid) -> Self {
        OpenMenu { ctx, player }
    }

    /// Its number of slots, the player's inventory below included.
    pub fn size(&self) -> Result<u32> {
        raw::inventories::holder_size(self.ctx, &self.holder())
    }

    /// A copy of the stack in a slot (numbered as click events number them).
    pub fn slot(&self, slot: u32) -> Result<ItemStack> {
        raw::inventories::menu_slot(self.ctx, self.player, slot).map(ItemStack::from_handle)
    }

    /// Puts a copy of a stack into a slot.
    pub fn set_slot(&self, slot: u32, stack: &ItemStack) -> Result<()> {
        raw::inventories::set_menu_slot(self.ctx, self.player, slot, stack.handle())
    }

    /// Copies of all its stacks in one call.
    pub fn contents(&self) -> Result<Vec<ItemStack>> {
        read_slots(self.ctx, &self.holder(), self.size()?)
    }

    /// Puts copies of `stacks` into the slots from `first` on in one call.
    pub fn set_contents<'s>(
        &self,
        first: u32,
        stacks: impl IntoIterator<Item = &'s ItemStack>,
    ) -> Result<()> {
        let handles: Vec<abi::ItemStack> = stacks.into_iter().map(ItemStack::handle).collect();
        raw::inventories::set_slots(self.ctx, &self.holder(), first, &handles)
    }

    /// A copy of the stack on the cursor (also in the player's own inventory).
    pub fn cursor(&self) -> Result<ItemStack> {
        raw::inventories::menu_cursor(self.ctx, self.player).map(ItemStack::from_handle)
    }

    /// Puts a copy of a stack on the cursor and sends it.
    pub fn set_cursor(&self, stack: &ItemStack) -> Result<()> {
        raw::inventories::set_menu_cursor(self.ctx, self.player, stack.handle())
    }

    /// Changes its title (Bukkit's `InventoryView.setTitle`): the screen opens again with it
    /// and keeps its slots and cursor.
    pub fn set_title(&self, title: &Text) -> Result<()> {
        raw::inventories::set_menu_title(self.ctx, self.player, title)
    }

    /// A data slot as its screen shows it (`ContainerData`: a furnace's times, an anvil's
    /// cost, an enchanting table's costs and seed, a beacon's levels and powers, ...).
    pub fn data(&self, index: u32) -> Result<i32> {
        raw::inventories::menu_data(self.ctx, self.player, index)
    }

    /// Changes a data slot as `ContainerData.set` does (a block's menu changes the block) and
    /// sends it with the next tick.
    pub fn set_data(&self, index: u32, value: i32) -> Result<()> {
        raw::inventories::set_menu_data(self.ctx, self.player, index, value)
    }

    /// Sends what changed now (`broadcastChanges`) instead of with the player's next tick.
    pub fn broadcast_changes(&self) -> Result<()> {
        raw::inventories::broadcast_changes(self.ctx, self.player)
    }

    /// Closes it.
    pub fn close(&self) -> Result<()> {
        raw::inventories::close_menu(self.ctx, self.player)
    }

    /// The name typed into an open anvil.
    pub fn anvil_text(&self) -> Result<String> {
        raw::inventories::anvil_text(self.ctx, self.player)
    }

    /// The fields of an open anvil: repair item count, the level cost from which it gives no
    /// result (40 in Vanilla), whether enchantments may exceed their maximum level.
    pub fn anvil(&self) -> Result<AnvilState> {
        raw::inventories::anvil(self.ctx, self.player)
    }

    /// Changes the fields of an open anvil; they count from its next result.
    pub fn set_anvil(&self, state: &AnvilState) -> Result<()> {
        let mut state = *state;
        state.size = abi::size_of::<AnvilState>();
        raw::inventories::set_anvil(self.ctx, self.player, &state)
    }

    /// The recipe the result of an open crafting table, smithing table or stonecutter comes
    /// from; `None` without one.
    pub fn recipe(&self) -> Result<Option<Key>> {
        found(raw::inventories::menu_recipe(self.ctx, self.player)).map(|k| k.map(Key::from_raw))
    }

    /// The merchant of an open merchant menu (its entity, [`Uuid::NIL`] for a plugin's, and
    /// the picked offer); `None` for another menu.
    pub fn merchant(&self) -> Result<Option<MerchantMenuInfo>> {
        found(raw::inventories::merchant(self.ctx, self.player))
    }

    /// The offers of an open merchant menu, uses counted as they are now.
    pub fn offers(&self) -> Result<Vec<Offer>> {
        offers_of(self.ctx, holder::MENU, self.player)
    }

    /// Replaces the offers of an open plugin merchant ([`Menu::merchant`]); the result slot is
    /// made again from them (at most 1024).
    pub fn set_offers(&self, offers: &[Offer]) -> Result<()> {
        set_offers_of(self.ctx, holder::MENU, self.player, offers)
    }

    fn holder(&self) -> abi::inventories::Holder {
        holder_record(holder::MENU, self.player, 0)
    }
}

/// The sessions of this plugin's live menus; 0 is none.
static SESSIONS: AtomicU64 = AtomicU64::new(1);

/// A live menu over a real holder, independent of the viewer (Bukkit's `openInventory` with a
/// block's, another player's or a merchant's inventory): its slots are the holder's, and it
/// closes when the holder is replaced. Each target gets its own session, so
/// [`close`](Self::close) closes only this menu, never a later one.
#[derive(Clone, Debug)]
pub struct MenuTarget {
    raw: abi::menu_targets::MenuTarget,
    name: String,
}

impl MenuTarget {
    fn of(kind: u32, world: WorldHandle, entity: Uuid, pos: BlockPos, name: &str) -> MenuTarget {
        MenuTarget {
            raw: abi::menu_targets::MenuTarget {
                size: abi::size_of::<abi::menu_targets::MenuTarget>(),
                kind,
                world,
                entity,
                pos,
                other: BlockPos { x: 0, y: 0, z: 0 },
                first: 0,
                second: 0,
                reachable: abi::Bool::from(false),
                session: SESSIONS.fetch_add(1, Ordering::Relaxed),
            },
            name: name.to_owned(),
        }
    }

    /// The inventory of the block entity at `pos` (a chest, barrel, furnace, ...) in a menu of
    /// `menu_type` (`minecraft:generic_9x3`, `furnace`, ...), as it is now: replaced later, the
    /// menu does not open or closes.
    pub fn block(
        ctx: &Ctx<'_>,
        world: WorldHandle,
        pos: BlockPos,
        menu_type: &str,
    ) -> Result<MenuTarget> {
        let mut target = MenuTarget::of(menu_owner::BLOCK, world, Uuid::NIL, pos, menu_type);
        target.raw.first = raw::menu_targets::identity(ctx, world, pos)?;
        Ok(target)
    }

    /// Both halves of a double chest in menu order (`first` on top), as a
    /// `minecraft:generic_9x6` menu.
    pub fn double_chest(
        ctx: &Ctx<'_>,
        world: WorldHandle,
        first: BlockPos,
        second: BlockPos,
    ) -> Result<MenuTarget> {
        let mut target = MenuTarget::of(
            menu_owner::DOUBLE,
            world,
            Uuid::NIL,
            first,
            "minecraft:generic_9x6",
        );
        target.raw.other = second;
        target.raw.first = raw::menu_targets::identity(ctx, world, first)?;
        target.raw.second = raw::menu_targets::identity(ctx, world, second)?;
        Ok(target)
    }

    /// The 36 storage slots of a player in the viewer's world.
    pub fn player(world: WorldHandle, owner: Uuid) -> MenuTarget {
        MenuTarget::of(
            menu_owner::PLAYER,
            world,
            owner,
            BlockPos { x: 0, y: 0, z: 0 },
            "",
        )
    }

    /// The ender chest of a player in the viewer's world.
    pub fn ender_chest(world: WorldHandle, owner: Uuid) -> MenuTarget {
        MenuTarget::of(
            menu_owner::ENDER,
            world,
            owner,
            BlockPos { x: 0, y: 0, z: 0 },
            "",
        )
    }

    /// The offers of a villager or wandering trader that trades with no one else.
    pub fn trader(world: WorldHandle, merchant: Uuid) -> MenuTarget {
        MenuTarget::of(
            menu_owner::TRADER,
            world,
            merchant,
            BlockPos { x: 0, y: 0, z: 0 },
            "",
        )
    }

    /// A workstation without a block entity inventory (`minecraft:anvil`, `crafting`, ...)
    /// at `pos`.
    pub fn station(world: WorldHandle, pos: BlockPos, menu_type: &str) -> MenuTarget {
        MenuTarget::of(menu_owner::STATION, world, Uuid::NIL, pos, menu_type)
    }

    /// Whether the viewer must stay within interaction range while it is open (default: no).
    #[must_use]
    pub fn reachable(mut self, reachable: bool) -> MenuTarget {
        self.raw.reachable = abi::Bool::from(reachable);
        self
    }

    /// Its session.
    pub fn session(&self) -> u64 {
        self.raw.session
    }

    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::menu_targets::MenuTarget {
        &self.raw
    }

    /// Opens it for a player on the context's owner, in the holder's world; the window id.
    pub fn open(&self, ctx: &Ctx<'_>, player: Uuid, title: &Text) -> Result<u32> {
        raw::menu_targets::open_target(ctx, player, &self.raw, &self.name, title)
    }

    /// Closes it if the player still has this session open; whether it closed.
    pub fn close(&self, ctx: &Ctx<'_>, player: Uuid) -> Result<bool> {
        raw::menu_targets::close_target(ctx, player, self.raw.session)
    }

    /// As [`open`](Self::open) for a viewer in another world, in a global callback that has
    /// both worlds lent.
    pub fn open_remote(&self, ctx: &Ctx<'_>, player: Uuid, title: &Text) -> Result<u32> {
        raw::menu_targets::open_remote(ctx, player, &self.raw, &self.name, title)
    }

    /// As [`close`](Self::close) for a menu of [`open_remote`](Self::open_remote).
    pub fn close_remote(&self, ctx: &Ctx<'_>, player: Uuid) -> Result<bool> {
        raw::menu_targets::close_remote(ctx, player, self.raw.session)
    }
}

/// Slots of a menu that clicks and drags must not change, for menus that show items as
/// buttons (Bukkit plugins cancel `InventoryClickEvent` for them). Slots are numbered as click
/// events number them: the menu's own `top` slots first, the player's inventory below them
/// (27 main slots, then the 9 hotbar slots). Up to 128 slots.
///
/// Call [`guard_click`](Self::guard_click) and [`guard_drag`](Self::guard_drag) only for the
/// plugin's own menu (check [`abi::events::menu_flag::PLUGIN`], the menu type or the title).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LockedSlots {
    top: u32,
    bits: u128,
}

impl LockedSlots {
    /// None locked yet, for a menu of `top` own slots.
    pub const fn new(top: u32) -> LockedSlots {
        LockedSlots { top, bits: 0 }
    }

    /// All `top` slots of the menu locked, the player's inventory free.
    pub const fn top(top: u32) -> LockedSlots {
        let bits = if top >= 128 {
            u128::MAX
        } else {
            (1u128 << top) - 1
        };
        LockedSlots { top, bits }
    }

    /// With a slot locked (slots from 128 on are ignored).
    #[must_use]
    pub const fn lock(mut self, slot: u32) -> LockedSlots {
        if slot < 128 {
            self.bits |= 1 << slot;
        }
        self
    }

    /// With a slot free again.
    #[must_use]
    pub const fn unlock(mut self, slot: u32) -> LockedSlots {
        if slot < 128 {
            self.bits &= !(1 << slot);
        }
        self
    }

    /// Whether a slot of a click event is locked (never [`abi::events::slot::OUTSIDE`]).
    pub const fn is_locked(&self, slot: i32) -> bool {
        slot >= 0 && slot < 128 && self.bits & (1 << slot) != 0
    }

    /// Whether any of the menu's own slots is locked.
    const fn top_locked(&self) -> bool {
        let top = if self.top >= 128 {
            u128::MAX
        } else {
            (1u128 << self.top) - 1
        };
        self.bits & top != 0
    }

    /// Whether any of the player's inventory slots below is locked.
    const fn bottom_locked(&self) -> bool {
        let below = if self.top >= 128 {
            0
        } else {
            u128::MAX << self.top
        };
        self.bits & below != 0
    }

    /// Whether a click could change a locked slot: one on a locked slot, a number key swap
    /// with a locked hotbar slot, a shift click towards a part with locked slots or a double
    /// click that collects from every slot.
    pub fn blocks_click(&self, slot: i32, click: u32, button: i32) -> bool {
        use abi::events::click;
        if self.is_locked(slot) {
            return true;
        }
        let in_top = u32::try_from(slot).is_ok_and(|s| s < self.top);
        match click {
            click::QUICK_MOVE if slot >= 0 => {
                if in_top {
                    self.bottom_locked()
                } else {
                    self.top_locked()
                }
            }
            click::PICKUP_ALL => self.bits != 0,
            click::SWAP => {
                (0..9).contains(&button) && {
                    let hotbar = i64::from(self.top) + 27 + i64::from(button);
                    i32::try_from(hotbar).is_ok_and(|s| self.is_locked(s))
                }
            }
            _ => false,
        }
    }

    /// Cancels a click that could change a locked slot ([`blocks_click`](Self::blocks_click));
    /// whether it cancelled.
    pub fn guard_click(&self, e: &mut ClickEvent<'_>) -> bool {
        let blocked = self.blocks_click(e.slot(), e.click(), e.button());
        if blocked {
            e.cancel();
        }
        blocked
    }

    /// Cancels a drag over a locked slot; whether it cancelled.
    pub fn guard_drag(&self, e: &mut DragEvent<'_>) -> bool {
        let blocked = e.slots().iter().any(|&s| self.is_locked(s));
        if blocked {
            e.cancel();
        }
        blocked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abi::events::click;

    #[test]
    fn locked_slots_block_every_click_that_changes_them() {
        let locked = LockedSlots::top(27);
        assert!(locked.blocks_click(13, click::PICKUP, 0));
        assert!(!locked.blocks_click(30, click::PICKUP, 0));
        assert!(!locked.blocks_click(abi::events::slot::OUTSIDE, click::THROW, 0));
        // Shift click from the inventory into the locked top, double click collecting.
        assert!(locked.blocks_click(30, click::QUICK_MOVE, 0));
        assert!(locked.blocks_click(30, click::PICKUP_ALL, 0));
        // Number keys in the free inventory are fine; onto a locked hotbar slot not.
        assert!(!locked.blocks_click(30, click::SWAP, 2));
        let hotbar = LockedSlots::new(27).lock(27 + 27 + 4);
        assert!(hotbar.blocks_click(5, click::SWAP, 4));
        assert!(!hotbar.blocks_click(5, click::SWAP, 3));
        assert!(hotbar.blocks_click(5, click::QUICK_MOVE, 0));
        assert!(!hotbar.blocks_click(40, click::QUICK_MOVE, 0));
        assert!(!LockedSlots::new(9).lock(3).unlock(3).is_locked(3));
        assert!(LockedSlots::top(200).is_locked(127));
    }
}
