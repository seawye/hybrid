use crate::state::advancements::trigger::Event;
use crate::stats::Stat;

/// `player.awardStat(stat, count)`, `CriteriaTriggers.X.trigger(player, ...)` or
/// `player.awardRecipes(recipes)`.
#[derive(Clone, Debug)]
pub enum Award {
    Stat(Stat, i32),
    Trigger(Event),
    Recipes(Vec<String>),
}

/// What Bukkit's `PlayerRecipeDiscoverEvent`s of an unlock decided (the player's
/// `recipe_discoveries`): per recipe whether it unlocks (`None`: cancelled) and shows its toast.
#[derive(Debug, Default)]
pub struct Discoveries(pub(crate) hybrid_base::hash::FxHashMap<Box<str>, Option<bool>>);

impl Discoveries {
    /// The decision for recipe `id` whose toast shows by default as `notify`.
    pub(crate) fn of(&self, id: &str, notify: bool) -> Option<bool> {
        self.0.get(id).copied().unwrap_or(Some(notify))
    }
}
