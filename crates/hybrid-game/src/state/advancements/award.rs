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
