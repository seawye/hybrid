//! Hooks the server installs into the game so plugins can observe and change game events
//! (block breaking and placing, damage, deaths, item use, thrown projectiles, totems, fishing,
//! sheep dyeing, entity transformation, item drops of mobs). Each method has a no-op default; the server checks
//! for listeners before it does any work, so an unused hook costs one virtual call.
//!
//! The event kinds without a hook method of their own go through one generic [`Event`]: a hook site asks
//! [`Level::hooks_for`](crate::state::Level::hooks_for) (no plugins: a `None` check; with
//! plugins: one bit of the subscription mask), builds the event only then, fires it with
//! [`GameHooks::event`] and applies what the kind allows.

pub use crate::event::codes;

pub(crate) mod stat_events;

pub use stat_events::{StatEventsExt, listened};

pub use crate::event::{
    Death, Event, EventKind, FishCatch, GoalAction, GoalMob, MAX_DROPS, MAX_EXPERIENCE,
    MAX_EXPLOSION_RADIUS, NewText, PhysicsEntry, Place, drops_out, experience_value, ids_text,
    item_snbt, items_snbt, parse_ids, parse_item, parse_items, parse_positions, positions_text,
};

use crate::state::Entities;
use crate::state::Level;

pub use crate::state::hooks::{
    BlockPlaced, DamageWorld, GameHooks, HookWorld, InteractBlock, LentAttributes, LentConnection,
    LentLevel, LentMenu, LentPlay, LentStats, LentWrites, PluginGoal,
};

impl LentStats for std::cell::RefCell<&mut crate::stats::StatsCounter> {
    fn get(&self, stat: crate::stats::Stat) -> i32 {
        self.borrow().get(stat)
    }

    fn set(&self, stat: crate::stats::Stat, value: i32) {
        self.borrow_mut().set_by_plugin(stat, value);
    }
}

impl std::fmt::Debug for DamageWorld<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.read().fmt(f)
    }
}

impl DamageWorld<'_> {
    /// The live world for handlers that only read.
    pub fn read(&self) -> HookWorld<'_> {
        match self {
            Self::Level(level) => HookWorld::of(level),
            Self::Split(Some(level), entities) => HookWorld::split(level, entities),
            Self::Split(None, entities) => HookWorld::entities(entities),
            Self::Read(world) => *world,
        }
    }
}

impl<'a> HookWorld<'a> {
    /// Nothing to read.
    pub const NONE: HookWorld<'static> = HookWorld {
        level: None,
        entities: None,
        player: None,
        attributes: None,
    };

    /// A whole level.
    pub fn of(level: &'a Level) -> Self {
        HookWorld {
            level: Some(level),
            entities: Some(&level.entities),
            player: None,
            attributes: None,
        }
    }

    /// A level whose entities are lent out to `entities`.
    pub fn split(level: &'a Level, entities: &'a Entities) -> Self {
        HookWorld {
            level: Some(level),
            entities: Some(entities),
            player: None,
            attributes: None,
        }
    }

    /// Only entities.
    pub fn entities(entities: &'a Entities) -> Self {
        HookWorld {
            level: None,
            entities: Some(entities),
            player: None,
            attributes: None,
        }
    }
}

impl<'a> HookWorld<'a> {
    /// With the acting player's inventory readable.
    #[must_use]
    pub fn with_player(
        mut self,
        uuid: u128,
        inventory: &'a crate::state::inventory::PlayerInventory,
    ) -> Self {
        self.player = Some((uuid, inventory));
        self
    }

    /// With the acting player's attributes readable.
    #[must_use]
    pub fn with_attributes(mut self, attributes: Option<LentAttributes<'a>>) -> Self {
        self.attributes = attributes;
        self
    }
}

impl std::fmt::Debug for LentLevel<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LentLevel")
            .field("writes", &self.writes)
            .field("player", &self.player.map(|(uuid, _)| uuid))
            .finish_non_exhaustive()
    }
}

impl<'a> LentLevel<'a> {
    /// A whole level, no acting player.
    pub fn of(level: &'a mut Level) -> Self {
        LentLevel {
            level,
            writes: LentWrites::World,
            player: None,
            attributes: None,
        }
    }

    /// An action that can resume by looking up its entity again after the callback.
    pub fn with_entities(level: &'a mut Level) -> Self {
        LentLevel {
            writes: LentWrites::WorldAndEntities,
            ..Self::of(level)
        }
    }

    /// A level whose chunk plugin data alone the handlers change ([`LentWrites::PluginData`]),
    /// no acting player.
    pub fn plugin_data(level: &'a mut Level) -> Self {
        LentLevel {
            writes: LentWrites::PluginData,
            ..Self::of(level)
        }
    }
}

impl std::fmt::Debug for HookWorld<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HookWorld")
            .field("level", &self.level.is_some())
            .field("entities", &self.entities.is_some())
            .field("player", &self.player.map(|(uuid, _)| uuid))
            .finish()
    }
}

/// No hooks (tests, worlds without plugins).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoHooks;

impl GameHooks for NoHooks {}
