use hybrid_gamedata::trading::MerchantOffers;

/// The merchant part of a merchant menu (`MerchantContainer` and the menu's flags).
#[derive(Clone, Debug, Default)]
pub struct MerchantMenu {
    /// `selectionHint`: the offer the player picked.
    pub selection_hint: i32,
    /// `activeOffer`: the index of the matching offer.
    pub active_offer: Option<usize>,
    /// `futureXp`.
    pub future_xp: i32,
    /// `MerchantResultSlot.removeCount`.
    pub remove_count: i32,
    /// The offers changed: send them again (`sendMerchantOffers`).
    pub send_offers: bool,
    /// The merchant changed its offers: `updateSellItem` before the next sync.
    pub update_sell: bool,
    /// A plugin's merchant: its offers live here (`None` for a merchant mob's menu).
    pub own: Option<Box<MerchantOffers>>,
    /// The outcome of the `PLAYER_TRADE` of a quick move of the result (reward experience,
    /// increase uses), for its `onTake`.
    pub trade: Option<(bool, bool)>,
}
