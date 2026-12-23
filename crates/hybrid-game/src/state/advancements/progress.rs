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
pub type GrantFn = dyn Fn(AwardEvents<'_>, &str, &str) -> bool + Send + Sync;

/// Where the plugin events of an award fire: the hooks of the player's world with the view
/// their handlers read (the world with the player in it); `None` where the awarding code has
/// neither.
pub type AwardEvents<'a> = Option<&'a dyn AwardWorld>;

/// The plugin events of an award in the player's world ([`AwardEvents`]).
pub trait AwardWorld {
    /// Paper's `PlayerAdvancementCriterionGrantEvent` of `player`: whether the criterion is
    /// granted (not cancelled).
    fn criterion_grant(&self, player: u128, advancement: &str, criterion: &str) -> bool;

    /// Paper's `PlayerAdvancementDoneEvent` of `player`, whose chat announcement is `message`
    /// (JSON, empty for none): the announcement a handler set instead, `None` when none did.
    fn advancement_done(
        &self,
        player: u128,
        advancement: &str,
        message: &str,
    ) -> Option<crate::event::NewText>;
}

/// Called when an award completes an advancement, right after its criterion (Paper's
/// `PlayerAdvancementDoneEvent` inside `PlayerAdvancements.award`): returns the chat
/// announcement as the plugins left it (`None`: none). The rewards follow with
/// [`PlayerAdvancements::take_completed_announced`].
#[derive(Clone)]
pub struct DoneGate(pub Arc<DoneFn>);

/// The function of a [`DoneGate`].
pub type DoneFn = dyn Fn(
        AwardEvents<'_>,
        &crate::state::advancements::Advancement,
    ) -> Option<hybrid_protocol::text::Component>
    + Send
    + Sync;

/// An advancement completed since the last [`PlayerAdvancements::take_completed_announced`]:
/// its index and, when a [`DoneGate`] ran at the completion, the announcement it decided.
pub type Completed = (u32, Option<Option<hybrid_protocol::text::Component>>);

/// What [`PlayerAdvancements::process`] left after an award that completed an advancement:
/// the other criteria the event met, then the events after it.
#[derive(Debug)]
pub(crate) struct Paused {
    pub(crate) awards: std::vec::IntoIter<(u32, u16)>,
    pub(crate) events: std::vec::IntoIter<Event>,
}

/// The unfinished criteria (advancement, criterion) of one trigger type, sorted: a list shared
/// with [`Advancements::fresh_listeners`] and the player's few differences to it, so an award
/// does not copy thousands of criteria per player.
#[derive(Clone, Debug, Default)]
pub(crate) struct Listeners {
    pub(crate) shared: Arc<Vec<(u32, u16)>>,
    /// Entries of `shared` the player no longer listens with, sorted.
    pub(crate) removed: Vec<(u32, u16)>,
    /// Entries the player listens with that `shared` lacks, sorted.
    pub(crate) added: Vec<(u32, u16)>,
}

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
    /// Unfinished criteria by trigger type (`activeTriggers`), each sorted.
    pub(crate) listeners: Vec<Listeners>,
    /// The most criteria each trigger type's `HashMap` held since it was made: its table size,
    /// which orders the awards of one trigger.
    pub(crate) listener_peak: Vec<usize>,
    /// Events fired by the game since the last [`process`](Self::process).
    pub(crate) events: Vec<Event>,
    /// Advancements completed since the last [`take_completed`](Self::take_completed).
    pub(crate) completed: Vec<Completed>,
    /// The inventory as the listener last saw it (`lastSlots` of its slots).
    pub(crate) seen_inventory: Vec<ItemStack>,
    /// The container id of the menu that was open then.
    pub(crate) seen_menu: Option<i32>,
    /// Damage and deaths of the player whose triggers need the world's entities
    /// ([`super::view::resolve_combat`]).
    pub combat: Vec<crate::state::advancements::view::PendingCombat>,
    /// `currentExplosionCause`: the view of what caused the last explosion that hit the
    /// player, kept until the player starts to fall.
    pub explosion_cause: Option<crate::state::advancements::trigger::Snapshot>,
    /// The plugins' say on granted criteria; `None` grants them all.
    pub grant_gate: Option<GrantGate>,
    /// The plugins' event of a completed advancement at the completion; `None`: it fires with
    /// the rewards.
    pub done_gate: Option<DoneGate>,
    /// What `process` left at completions whose rewards were due, the latest last.
    pub(crate) paused: Vec<Paused>,
}
