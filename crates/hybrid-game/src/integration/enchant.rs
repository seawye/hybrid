use crate::actions::{EnchantActions, Game, LocationEffects};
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

impl EnchantActions for Game {
    #[inline(always)]
    fn enchant_action(
        effect: &WorldEffect,
        level: i32,
        entity: EntityId,
        pos: Vec3,
        owner: Option<EntityId>,
        types: &DamageTypes,
    ) -> EnchantAction {
        crate::enchant::world::action(effect, level, entity, pos, owner, types)
    }
    #[inline(always)]
    fn enchant_apply(level: &mut Level, a: &EnchantAction) -> Option<EntityId> {
        crate::enchant::world::apply(level, a)
    }
    #[inline(always)]
    fn enchant_sound(
        seeds: &Seeds,
        ents: &mut Entities,
        sounds: &[String],
        volume: &FloatProvider,
        pitch: &FloatProvider,
        level: i32,
        entity: EntityId,
    ) -> Option<(String, SoundSource, f32, f32)> {
        crate::enchant::world::sound(seeds, ents, sounds, volume, pitch, level, entity)
    }
    #[inline(always)]
    fn spawn_particles(
        seeds: &Seeds,
        ents: &mut Entities,
        effect: &ParticleSpawn,
        entity: EntityId,
        pos: Vec3,
    ) -> Option<LevelParticles> {
        crate::enchant::world::spawn_particles(seeds, ents, effect, entity, pos)
    }
}

impl LocationEffects for Game {
    #[inline(always)]
    fn base_tick(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) -> bool {
        crate::enchant::location::base_tick(entity, player, env)
    }
    #[inline(always)]
    fn location_modifiers(data: Option<&GameData>, player: &PlayerData, out: &mut Modifiers) {
        crate::enchant::location::location_modifiers(data, player, out);
    }
    #[inline(always)]
    fn mob_changed_block(t: &mut Tick<'_, '_>) {
        crate::enchant::location::mob_changed_block(t);
    }
    #[inline(always)]
    fn mob_equipment_changes(t: &mut Tick<'_, '_>) {
        crate::enchant::location::mob_equipment_changes(t);
    }
    #[inline(always)]
    fn mob_tick_effects(t: &mut Tick<'_, '_>) {
        crate::enchant::location::mob_tick_effects(t);
    }
    #[inline(always)]
    fn on_changed_block(
        entity: &mut EntityMut<'_>,
        player: &mut PlayerData,
        env: &mut Env<'_>,
    ) -> bool {
        crate::enchant::location::on_changed_block(entity, player, env)
    }
}
