//! `hybrid.loot` for plugins: rolling a loot table of the loaded data packs
//! (`LootTable.getRandomItems`) in a chest or an entity context, as Paper's `LootTable`.

use hybrid_abi::loot::{LootParams, loot_flag};
use hybrid_abi::{ItemStack as Handle, Key, WorldHandle};
use hybrid_base::Vec3;
use hybrid_base::random::LegacyRandom;
use hybrid_game::loot::{EntityLootContext, LootContext, LootEntities};
use hybrid_plugin_host::api::{Error, LootRead, Result, keys};

use super::{LevelView, PluginWorld, ReadWorld};

impl LootRead for PluginWorld<'_> {
    fn roll(
        &self,
        _world: WorldHandle,
        table: Key,
        params: &LootParams,
        out: &mut dyn FnMut(&Handle),
    ) -> Result<()> {
        let global = self.1;
        let name = keys::name(table).ok_or_else(|| Error::not_found("unknown loot table"))?;
        let data = global.parts().world.game();
        if !data.loot.contains(name) {
            return Err(Error::not_found("unknown loot table"));
        }
        if !params.origin.x.is_finite()
            || !params.origin.y.is_finite()
            || !params.origin.z.is_finite()
            || !params.luck.is_finite()
        {
            return Err(Error::invalid("the origin or the luck is not finite"));
        }
        let entities = self.entities()?;
        let level = self.level()?;
        let entity = |flag: u32, uuid: hybrid_abi::Uuid| {
            if params.flags & flag == 0 {
                return Ok(None);
            }
            entities
                .store
                .by_uuid(uuid.to_u128())
                .map(Some)
                .ok_or_else(|| Error::not_found("the entity is not in the world"))
        };
        let this = entity(loot_flag::ENTITY, params.entity)?;
        let killer = entity(loot_flag::KILLER, params.killer)?;
        let facts = |id| hybrid_game::mob::attack_facts(Some(&data), entities, id);
        // `ATTACKING_ENTITY` is the killer: its Looting counts.
        let killer_equipment = killer
            .map(|k| hybrid_game::mob::attack_equipment(entities, k))
            .unwrap_or_default();
        let killer_level = |name: &str| data.equipment_enchantment_level(&killer_equipment, name);
        let entity_context = this.and_then(facts).map(|this_facts| EntityLootContext {
            this: this_facts,
            attacker: killer.and_then(facts),
            direct_attacker: killer.and_then(facts),
            last_damage_player: killer.and_then(facts),
            source: None,
            types: &global.parts().world.level.damage_types,
            tags: &*data,
            attacker_enchantment_level: &killer_level,
            ids: LootEntities {
                attacker: killer,
                direct_attacker: killer,
                attacking_player: killer,
            },
        });
        let item_in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
        let holder_set = |registry: &str, entry: &str| data.holder_set(registry, entry);
        let origin = Vec3::new(params.origin.x, params.origin.y, params.origin.z);
        let ctx = LootContext {
            origin: Some(origin),
            this_entity: this,
            this_present: this.is_some(),
            luck: params.luck,
            item_in_tag: &item_in_tag,
            enchanting: Some(&data.enchanting),
            holder_set: &holder_set,
            entity: entity_context.as_ref(),
            weather: Some((level.is_raining(), level.is_thundering())),
            attacker: killer,
            direct_attacker: killer,
            attacking_player: killer,
            ..LootContext::empty()
        };
        let seed = if params.flags & loot_flag::SEED != 0 {
            params.seed
        } else {
            // `RandomSource.create()`: a seed of its own for every roll.
            hybrid_platform::time::wall()
                .duration_since(hybrid_platform::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos() as i64)
        };
        let mut rng = LegacyRandom::new(seed);
        let mut stacks = Vec::new();
        hybrid_command_exec::loot_world(global.loot(), level, entities, this, |world| {
            let ctx = LootContext {
                world: Some(world),
                ..ctx
            };
            data.loot
                .roll(Some(&data), name, &ctx, &mut rng, &mut stacks);
        });
        for stack in stacks {
            out(&global.plugin().item_stacks.insert(stack)?);
        }
        Ok(())
    }
}

impl LootRead for LevelView<'_> {
    fn roll(
        &self,
        _world: WorldHandle,
        _table: Key,
        _params: &LootParams,
        _out: &mut dyn FnMut(&Handle),
    ) -> Result<()> {
        Err(Error::from(hybrid_abi::status::WRONG_OWNER))
    }
}
