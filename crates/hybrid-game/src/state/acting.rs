//! The acting player's living data while it is in its level (`Entities::acting`); the packet
//! handlers move it there and back (`crate::player::acting`).

use std::sync::{Mutex, PoisonError};

use hybrid_config::GameMode;
use hybrid_world::entity::EntityId;

use crate::event::Place;
use crate::recipe::book::PlayerRecipeBook;
use crate::state::hooks::{LentAttributes, LentConnection, LentStats};
use crate::state::inventory::PlayerInventory;
use crate::state::survival::player::Survival;
use crate::stats::StatsCounter;

/// The living data of the player whose own action runs ([`crate::state::Entities`]).
#[derive(Debug)]
pub struct Acting {
    pub(crate) entity: EntityId,
    pub(crate) uuid: u128,
    pub(crate) survival: Survival,
    pub(crate) stats: Option<Mutex<StatsCounter>>,
    pub(crate) recipe_book: Option<PlayerRecipeBook>,
    /// The inventory, where the event's site does not lend it itself.
    pub(crate) inventory: Option<PlayerInventory>,
    /// Whether that inventory's open menu is with the event's site.
    pub(crate) menu_out: bool,
    pub(crate) game_mode: GameMode,
    pub(crate) selected: usize,
    pub(crate) on_ground: Option<bool>,
    pub(crate) connection: LentConnection,
    /// Where the handlers teleported the player: its entity is there already, its connection
    /// follows (`apply_moves`).
    pub(crate) moved: Vec<Place>,
}

impl LentStats for Mutex<StatsCounter> {
    fn get(&self, stat: crate::stats::Stat) -> i32 {
        self.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(stat)
    }

    fn set(&self, stat: crate::stats::Stat, value: i32) {
        self.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .set_by_plugin(stat, value);
    }
}

impl Acting {
    pub(crate) fn attributes(&self) -> LentAttributes<'_> {
        LentAttributes {
            uuid: self.uuid,
            own: &self.survival.effects.modifiers,
            equipment: &self.survival.equipment_modifiers,
            survival: &self.survival,
            game_mode: self.game_mode,
            selected: self
                .inventory
                .as_ref()
                .map_or(self.selected, |inventory| inventory.selected),
            on_ground: self.on_ground,
            connection: self.connection,
            stats: self.stats.as_ref().map(|s| -> &dyn LentStats { s }),
        }
    }

    /// The inventory, where it is here (`with_inventory`).
    pub(crate) fn player(&self) -> Option<(u128, &PlayerInventory)> {
        self.inventory.as_ref().map(|i| (self.uuid, i))
    }

    /// The game mode now: a handler may have changed it.
    pub(crate) fn game_mode(&self) -> GameMode {
        self.game_mode
    }
}
