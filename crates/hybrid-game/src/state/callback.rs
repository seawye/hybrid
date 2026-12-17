//! Types borrowed by stored callbacks. The concrete bindings live in the parent module.
use hybrid_world::entity::EntityId;

#[derive(Clone, Copy, Default, Debug)]
pub struct World;

pub trait WorldTypes: 'static {
    type Level;
    type Entities;
    type Survival;
    type Env<'a>: 'a;
    type MobContext;

    fn entities(level: &Self::Level) -> &Self::Entities;
}

/// What one mob tick works on.
pub struct Tick<'a, 'e: 'a, C: WorldTypes = World> {
    pub level: &'a C::Level,
    pub ents: &'a mut C::Entities,
    pub env: &'a mut C::Env<'e>,
    pub cx: &'a mut C::MobContext,
    pub id: EntityId,
}
