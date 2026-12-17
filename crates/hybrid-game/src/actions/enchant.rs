use crate::particles::LevelParticles;
use crate::seeds::Seeds;
use crate::state::callback::Tick;
use crate::state::context::Env;
use crate::state::damage::DamageTypes;
use crate::state::{Entities, Level, PlayerData};
use crate::status::attribute::Modifiers;
use hybrid_base::Vec3;
use hybrid_gamedata::GameData;
use hybrid_gamedata::enchant::world::{
    EnchantAction, FloatProvider, ParticleSpawn, WorldEffect,
};
use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_world::entity::{EntityId, EntityMut};

pub(crate) trait EnchantActions {
    fn enchant_action(
        effect: &WorldEffect,
        level: i32,
        entity: EntityId,
        pos: Vec3,
        owner: Option<EntityId>,
        types: &DamageTypes,
    ) -> EnchantAction;
    fn enchant_apply(level: &mut Level, a: &EnchantAction) -> Option<EntityId>;
    fn enchant_sound(
        seeds: &Seeds,
        ents: &mut Entities,
        sounds: &[String],
        volume: &FloatProvider,
        pitch: &FloatProvider,
        level: i32,
        entity: EntityId,
    ) -> Option<(String, SoundSource, f32, f32)>;
    fn spawn_particles(
        seeds: &Seeds,
        ents: &mut Entities,
        effect: &ParticleSpawn,
        entity: EntityId,
        pos: Vec3,
    ) -> Option<LevelParticles>;
}

pub(crate) trait LocationEffects {
    fn base_tick(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) -> bool;
    fn location_modifiers(data: Option<&GameData>, player: &PlayerData, out: &mut Modifiers);
    fn mob_changed_block(t: &mut Tick<'_, '_>);
    fn mob_equipment_changes(t: &mut Tick<'_, '_>);
    fn mob_tick_effects(t: &mut Tick<'_, '_>);
    fn on_changed_block(
        entity: &mut EntityMut<'_>,
        player: &mut PlayerData,
        env: &mut Env<'_>,
    ) -> bool;
}
