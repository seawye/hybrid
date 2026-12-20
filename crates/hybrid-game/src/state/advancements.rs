use crate::state::advancements::trigger::{Conditions, TriggerKind};
use hybrid_protocol::text::Component;
use std::collections::HashMap;

/// `AdvancementType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    Task,
    Challenge,
    Goal,
}

/// `DisplayInfo`.
#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    pub title: Component,
    pub description: Component,
    /// Icon item id and count (component changes of icons are not kept).
    pub icon: (u16, i32),
    pub background: Option<String>,
    pub frame: Frame,
    pub show_toast: bool,
    pub announce_to_chat: bool,
    pub hidden: bool,
}

/// `AdvancementRewards`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rewards {
    pub experience: i32,
    /// Loot table ids.
    pub loot: Vec<String>,
    /// Recipe ids.
    pub recipes: Vec<String>,
    /// The function id.
    pub function: Option<String>,
}

/// A named criterion.
#[derive(Clone, Debug, PartialEq)]
pub struct Criterion {
    pub name: String,
    pub trigger: TriggerKind,
    pub conditions: Conditions,
}

/// An advancement with its place in the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Advancement {
    pub id: String,
    /// The parent's index; `None` for roots and advancements outside the tree.
    pub parent: Option<u32>,
    /// Boxed: most advancements (the recipe ones) have none.
    pub display: Option<Box<Display>>,
    pub rewards: Rewards,
    /// The criteria, sorted by name.
    pub criteria: Vec<Criterion>,
    /// `AdvancementRequirements`: all lists, any criterion (index) of each list.
    pub requirements: Vec<Vec<u16>>,
    pub sends_telemetry_event: bool,
    /// Whether it is in the tree (its parents exist).
    pub in_tree: bool,
    /// Children in insertion order.
    pub children: Vec<u32>,
    pub(crate) parent_id: Option<String>,
    pub(crate) x: f32,
    pub(crate) y: f32,
}

/// The advancements of the data packs (`ServerAdvancementManager` with its tree).
#[derive(Debug, Default)]
pub struct Advancements {
    pub(crate) list: Vec<Advancement>,
    pub(crate) by_id: HashMap<String, u32>,
    /// Indices in tree insertion order.
    pub(crate) tree_order: Vec<u32>,
    /// The files that failed to parse (registry loading errors: the caller fails the load).
    pub(crate) errors: Vec<hybrid_gamedata::registry_errors::ElementError>,
    /// The listeners of a player without progress, made at the first load: players whose
    /// listeners of a trigger are these share them instead of holding a copy each.
    pub(crate) fresh_listeners: std::sync::OnceLock<Vec<progress::Listeners>>,
}
pub(crate) mod award;
pub(crate) mod progress;
pub(crate) mod tracking;
pub(crate) mod trigger;
pub(crate) mod view;
