use crate::state::callback::{World, WorldTypes};
use hybrid_gamedata::loot::LootWorld;

/// The level's access to the server's [`LootWorld`] (installed by the server on each level,
/// like the command runner): game loot (block and mob drops, fishing, containers) reaches the
/// full predicates of data pack conditions through it.
pub trait LootAccess<C: WorldTypes = World>: Send + Sync {
    /// Runs `f` with the level as data pack conditions read it; `entities` are the level's
    /// (they may be taken out of it meanwhile), `this` the entity the predicates are tested
    /// for.
    fn with_world(
        &self,
        level: &C::Level,
        entities: &C::Entities,
        this: Option<hybrid_world::entity::EntityId>,
        f: &mut dyn FnMut(&dyn LootWorld),
    );
}
