//! Statistics, criterion triggers and recipe unlocks that block and menu code awards to a
//! player whose data it cannot reach (the player handlers hold it, or the code only knows the
//! player's id): queued on the level or the inventory and applied by the server after the
//! players' tick.

use crate::state::PlayerData;

pub use crate::state::advancements::award::Award;

impl Award {
    /// The recipes it unlocks, for their `PlayerRecipeDiscoverEvent`s.
    pub fn recipes(&self) -> Vec<String> {
        match self {
            Award::Recipes(ids) => ids.clone(),
            _ => Vec::new(),
        }
    }

    /// Applies the award to the player (`events`: what Bukkit's `PlayerRecipeDiscoverEvent`s
    /// decided).
    pub fn apply(
        self,
        data: Option<&hybrid_gamedata::GameData>,
        player: &mut PlayerData,
        events: Option<&crate::state::advancements::award::Discoveries>,
    ) {
        match self {
            Award::Stat(stat, count) => player.stats.award(stat, count),
            Award::Trigger(event) => player.advancements.trigger(event),
            Award::Recipes(ids) => {
                let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
                player.unlock_recipes(data, events, &ids);
            }
        }
    }
}
