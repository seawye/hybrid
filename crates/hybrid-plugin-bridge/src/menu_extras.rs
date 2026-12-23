//! `hybrid.inventories` 1.3 for plugins: workstation menus bound to their block, plugin
//! merchants (Bukkit's `Server.createMerchant` and `openMerchant`) and what plugins read of an
//! open menu (the recipe of its result, the merchant and the picked offer).

use hybrid_abi::inventories::MerchantMenuInfo;
use hybrid_abi::{BlockPos as AbiPos, Key, Uuid};
use hybrid_data::names;
use hybrid_game::hooks::LentMenu;
use hybrid_game::menu;
use hybrid_gamedata::trading::MerchantOffers;
use hybrid_nbt::Tag;
use hybrid_plugin_host::api::{Error, Result, keys};

use super::{PluginWorld, ReadWorld};

/// The longest offers text of a plugin merchant in bytes.
const MAX_OFFERS_TEXT: usize = 1 << 20;
/// The most offers of a plugin merchant.
const MAX_OFFERS: usize = 1024;

fn player(w: &impl ReadWorld, uuid: Uuid) -> Result<hybrid_world::entity::EntityId> {
    w.entities()?
        .player_by_uuid(uuid.to_u128())
        .ok_or_else(|| Error::not_found("no such player in this world"))
}

/// The recipe of the result of the player's open crafting table, smithing table or stonecutter.
pub(super) fn menu_recipe(w: &impl ReadWorld, uuid: Uuid) -> Result<Key> {
    let id = player(w, uuid)?;
    let recipe = menu::menu_recipe(w.level()?, id)
        .ok_or_else(|| Error::not_found("the open menu shows no recipe's result"))?;
    keys::intern(&recipe)
}

/// The player's open merchant menu.
pub(super) fn merchant(w: &impl ReadWorld, uuid: Uuid) -> Result<MerchantMenuInfo> {
    let id = player(w, uuid)?;
    let level = w.level()?;
    let (entity, selected) = menu::merchant_menu(level, id)
        .ok_or_else(|| Error::not_found("the player has no open merchant menu"))?;
    let entity = entity
        .and_then(|e| level.entities.store.get(e))
        .map_or(0, |e| e.uuid());
    Ok(MerchantMenuInfo {
        size: hybrid_abi::size_of::<MerchantMenuInfo>(),
        entity: Uuid::from_u128(entity),
        selected,
    })
}

/// The offers of the player's open plugin merchant as an SNBT list.
pub(super) fn menu_offers(w: &impl ReadWorld, uuid: Uuid) -> Result<String> {
    let id = player(w, uuid)?;
    let offers = menu::own_offers(w.level()?, id)
        .ok_or_else(|| Error::not_found("the player has no open plugin merchant"))?;
    Ok(offers_text(&offers))
}

pub(super) fn lent_offers(menu: &dyn LentMenu) -> Result<&MerchantOffers> {
    menu.own_offers()
        .ok_or_else(|| Error::not_found("the player has no open plugin merchant"))
}

pub(super) fn offers_text(offers: &MerchantOffers) -> String {
    let list: Vec<Tag> = offers
        .0
        .iter()
        .map(|o| Tag::Compound(hybrid_gamedata::trading::nbt::offer_to_nbt(o)))
        .collect();
    hybrid_nbt::snbt::to_string(&Tag::List(hybrid_nbt::List(list)))
}

/// Opens a menu bound to live storage or a workstation at `pos` of the player's world.
pub(super) fn open_bound(
    w: &mut PluginWorld<'_>,
    uuid: u128,
    menu_type: &str,
    title: hybrid_protocol::text::Component,
    pos: AbiPos,
) -> Result<u32> {
    let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
    let level = w.0.level_mut();
    if menu_type != names::block::ENDER_CHEST && level.loaded_block(at).is_none() {
        return Err(Error::invalid("the menu's block is not loaded"));
    }
    let id = level
        .entities
        .player_by_uuid(uuid)
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    let container = menu::open_bound(level, id, menu_type, title, at, 0)
        .ok_or_else(|| Error::not_found("the menu did not open"))?;
    u32::try_from(container).map_err(|_| Error::invalid("no container id"))
}

/// Opens a plugin merchant over the offers of an SNBT list.
pub(super) fn open_merchant(
    w: &mut PluginWorld<'_>,
    uuid: u128,
    title: hybrid_protocol::text::Component,
    offers: &str,
) -> Result<u32> {
    if offers.len() > MAX_OFFERS_TEXT {
        return Err(Error::invalid("the offers are too long"));
    }
    let Ok(Tag::List(list)) = hybrid_nbt::snbt::parse(offers) else {
        return Err(Error::invalid("the offers are no SNBT list"));
    };
    if list.0.len() > MAX_OFFERS {
        return Err(Error::invalid("too many offers"));
    }
    let mut parsed = hybrid_gamedata::trading::MerchantOffers::default();
    for tag in &list.0 {
        let offer = tag
            .as_compound()
            .and_then(hybrid_gamedata::trading::nbt::offer_from_nbt)
            .ok_or_else(|| Error::invalid("an offer is no merchant offer"))?;
        parsed.0.push(offer);
    }
    let level = w.0.level_mut();
    let id = level
        .entities
        .player_by_uuid(uuid)
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    let container = menu::open_merchant(level, id, title, parsed)
        .ok_or_else(|| Error::not_found("the player cannot open a menu now"))?;
    u32::try_from(container).map_err(|_| Error::invalid("no container id"))
}
