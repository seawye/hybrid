use crate::item::ItemStack;
use crate::state::advancements::Advancements;
use crate::state::advancements::trigger::Event;
use hybrid_base::hash::FxHashMap;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Asked before a criterion is granted (Paper's `PlayerAdvancementCriterionGrantEvent`) with
/// the advancement's id and the criterion's name; `false` keeps the criterion open.
#[derive(Clone)]
pub struct GrantGate(pub Arc<GrantFn>);

/// The function of a [`GrantGate`].
pub type GrantFn = dyn Fn(&str, &str) -> bool + Send + Sync;

/// A player's advancement progress.
#[derive(Debug)]
pub struct PlayerAdvancements {
    pub(crate) set: Arc<Advancements>,
    /// Obtained times (epoch milliseconds) of the criteria of advancements with progress.
    pub(crate) progress: FxHashMap<u32, Box<[Option<i64>]>>,
    pub(crate) visible: Vec<bool>,
    pub(crate) changed: BTreeSet<u32>,
    pub(crate) roots_to_update: BTreeSet<u32>,
    pub(crate) first_packet: bool,
    pub(crate) selected_tab: Option<u32>,
    /// Unfinished criteria by trigger type (`activeTriggers`).
    pub(crate) listeners: Vec<BTreeSet<(u32, u16)>>,
    /// The most criteria each trigger type's `HashMap` held since it was made: its table size,
    /// which orders the awards of one trigger.
    pub(crate) listener_peak: Vec<usize>,
    /// Events fired by the game since the last [`process`](Self::process).
    pub(crate) events: Vec<Event>,
    /// Advancements completed since the last [`take_completed`](Self::take_completed).
    pub(crate) completed: Vec<u32>,
    /// The inventory as the listener last saw it (`lastSlots` of its slots).
    pub(crate) seen_inventory: Vec<ItemStack>,
    /// Damage and deaths of the player whose triggers need the world's entities
    /// ([`super::view::resolve_combat`]).
    pub combat: Vec<crate::state::advancements::view::PendingCombat>,
    /// `currentExplosionCause`: the view of what caused the last explosion that hit the
    /// player, kept until the player starts to fall.
    pub explosion_cause: Option<crate::state::advancements::trigger::Snapshot>,
    /// The plugins' say on granted criteria; `None` grants them all.
    pub grant_gate: Option<GrantGate>,
}
