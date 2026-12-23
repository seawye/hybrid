//! `hybrid.data` for plugins: server rules, registries, tags, data packs and the
//! static facts of block, item and entity types.

use hybrid_abi::data::{
    AttributeInfo, BlockStateInfo, BlockTypeInfo, EntityTypeInfo, ItemTypeInfo, block_state_flag,
    block_type_flag, entity_type_flag, item_type_flag, mob_category, push_reaction,
};
use hybrid_abi::{BlockState, Key, Str, status};
use hybrid_config::{RuleSet as _, ServerRules, WorldRules};
use hybrid_data::block::{BlockId, BlockKind, PushReaction, flags, ids};
use hybrid_data::item::{ItemId, Rarity};
use hybrid_plugin_host::PluginHost;
use hybrid_plugin_host::api::{Caller, DataGlobal, Error, Result, keys};

use super::Services;

/// The size of a record as its `size` field.
fn size_of_record<T>() -> u32 {
    u32::try_from(size_of::<T>()).unwrap_or(u32::MAX)
}

impl Services {
    fn loaded_packs(&self) -> Result<std::sync::Arc<hybrid_datapack::LoadedPacks>> {
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        global
            .parts()
            .systems
            .packs
            .loaded()
            .cloned()
            .ok_or_else(|| Error::new(status::WRONG_PHASE, "the data packs are not loaded yet"))
    }
}

/// The [`block_type_flag`]s of a block type (its default state).
fn block_flags(block: BlockId) -> u32 {
    let info = block.info();
    let state = block.default_state();
    let falls = matches!(
        info.kind,
        BlockKind::ColoredFallingBlock
            | BlockKind::ConcretePowderBlock
            | BlockKind::AnvilBlock
            | BlockKind::DragonEggBlock
            | BlockKind::BrushableBlock
            | BlockKind::PointedDripstoneBlock
    );
    [
        (state.is_air(), block_type_flag::AIR),
        (
            state.has(flags::SOLID) && block != ids::COBWEB && block != ids::BAMBOO_SAPLING,
            block_type_flag::SOLID,
        ),
        (
            state.has(flags::REDSTONE_CONDUCTOR),
            block_type_flag::OCCLUDING,
        ),
        (
            state.has(flags::IGNITED_BY_LAVA),
            block_type_flag::FLAMMABLE,
        ),
        (
            hybrid_game::block::ignite_odds(state) > 0,
            block_type_flag::BURNABLE,
        ),
        (falls, block_type_flag::GRAVITY),
        (info.block_entity != u16::MAX, block_type_flag::BLOCK_ENTITY),
        (state.has(flags::REPLACEABLE), block_type_flag::REPLACEABLE),
        (state.has(flags::LIQUID), block_type_flag::LIQUID),
        (info.item != u16::MAX, block_type_flag::ITEM),
        (collides(info), block_type_flag::COLLISION),
        (info.interactable, block_type_flag::INTERACTABLE),
    ]
    .into_iter()
    .filter(|&(on, _)| on)
    .fold(0, |f, (_, flag)| f | flag)
}

/// Whether a block collides in some state: Vanilla's `hasCollision`, which empties the collision
/// shape of every state of a block without it.
fn collides(info: &hybrid_data::block::BlockInfo) -> bool {
    (info.first_state..info.first_state.saturating_add(info.state_count)).any(|s| {
        !hybrid_data::block::BlockState(s)
            .collision_shape()
            .is_empty()
    })
}

/// Whether a rule holds a password or a shared key.
fn is_secret(rule: &str) -> bool {
    ServerRules::RULES
        .iter()
        .chain(WorldRules::RULES)
        .any(|info| info.secret && info.key == rule)
}

impl DataGlobal for Services {
    fn server_rule(&self, caller: &Caller<'_>, name: &str) -> Result<String> {
        if caller.sandboxed() && is_secret(name) {
            return Err(Error::new(
                status::DENIED,
                format!("{name} is a secret: a sandboxed plugin does not read it"),
            ));
        }
        self.rules
            .get(name)
            .cloned()
            .ok_or_else(|| Error::not_found(format!("no rule {name}")))
    }

    fn registry_entries(
        &self,
        _caller: &Caller<'_>,
        registry: &str,
        out: &mut dyn FnMut(&Str),
    ) -> Result<()> {
        if let Some(r) = hybrid_data::registry::Registry::by_name(registry) {
            for e in r.entries {
                out(&Str::new(e));
            }
            return Ok(());
        }
        let packs = self.loaded_packs()?;
        let registry = packs
            .registry(registry)
            .ok_or_else(|| Error::not_found(format!("no registry {registry}")))?;
        registry
            .entries()
            .iter()
            .for_each(|e| out(&Str::new(&e.id)));
        Ok(())
    }

    fn registry_entry(&self, _caller: &Caller<'_>, registry: &str, entry: &str) -> Result<String> {
        let packs = self.loaded_packs()?;
        packs
            .registry(registry)
            .and_then(|r| r.entries().iter().find(|e| e.id == entry))
            .map(|e| e.json.get().to_owned())
            .or_else(|| super::builtin_entries::entry(registry, entry))
            .ok_or_else(|| Error::not_found(format!("no entry {entry} in {registry}")))
    }

    fn registry_tags(
        &self,
        _caller: &Caller<'_>,
        registry: &str,
        out: &mut dyn FnMut(&Str),
    ) -> Result<()> {
        let packs = self.loaded_packs()?;
        let tags = packs
            .tags(registry)
            .ok_or_else(|| Error::not_found(format!("no tags of {registry}")))?;
        for t in tags.keys() {
            out(&Str::new(t));
        }
        Ok(())
    }

    fn tag_entries(
        &self,
        _caller: &Caller<'_>,
        registry: &str,
        tag: &str,
        out: &mut dyn FnMut(&Str),
    ) -> Result<()> {
        let packs = self.loaded_packs()?;
        let entries = packs
            .tags(registry)
            .and_then(|tags| tags.get(tag))
            .ok_or_else(|| Error::not_found(format!("no tag {tag} of {registry}")))?;
        for e in entries {
            out(&Str::new(e));
        }
        Ok(())
    }

    fn data_pack_dir(&self, _caller: &Caller<'_>) -> Result<String> {
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        let repo = global.parts().systems.packs.repository();
        Ok(repo.folder().to_string_lossy().into_owned())
    }

    fn data_packs(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&Str)) -> Result<()> {
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        // Copied first: the plugin's sink may call back into the server.
        let selected = global
            .parts()
            .systems
            .packs
            .repository()
            .selected()
            .to_vec();
        for p in &selected {
            out(&Str::new(p));
        }
        Ok(())
    }

    fn block_type(&self, _caller: &Caller<'_>, block: Key) -> Result<BlockTypeInfo> {
        let name = keys::require(block)?;
        let block =
            BlockId::by_name(name).ok_or_else(|| Error::not_found(format!("no block {name}")))?;
        let info = block.info();
        Ok(BlockTypeInfo {
            size: size_of_record::<BlockTypeInfo>(),
            default_state: u32::from(block.default_state().0),
            state_count: u32::from(info.state_count),
            flags: block_flags(block),
            hardness: info.hardness,
            blast_resistance: info.blast_resistance,
            friction: info.friction,
            speed_factor: info.speed_factor,
            jump_factor: info.jump_factor,
            first_state: u32::from(info.first_state),
        })
    }

    fn item_type(&self, _caller: &Caller<'_>, item: Key) -> Result<ItemTypeInfo> {
        let name = keys::require(item)?;
        let item =
            ItemId::by_name(name).ok_or_else(|| Error::not_found(format!("no item {name}")))?;
        let info = item.info();
        let flags = [
            (info.food.is_some(), item_type_flag::EDIBLE),
            (!info.jukebox_song.is_empty(), item_type_flag::RECORD),
            (!info.compostable.is_empty(), item_type_flag::COMPOSTABLE),
        ]
        .into_iter()
        .filter(|&(on, _)| on)
        .fold(0, |f, (_, flag)| f | flag);
        Ok(ItemTypeInfo {
            size: size_of_record::<ItemTypeInfo>(),
            max_stack_size: u32::from(info.max_stack_size),
            max_damage: u32::from(info.max_damage),
            block_state: item
                .block()
                .map_or(u32::MAX, |b| u32::from(b.default_state().0)),
            flags,
            rarity: match info.rarity {
                Rarity::Common => 0,
                Rarity::Uncommon => 1,
                Rarity::Rare => 2,
                Rarity::Epic => 3,
            },
            equip_slot: if info.equip_slot == 255 {
                u32::MAX
            } else {
                u32::from(info.equip_slot)
            },
        })
    }

    fn block_state_info(&self, _caller: &Caller<'_>, state: BlockState) -> Result<BlockStateInfo> {
        let state = super::blocks::plugin_state(state)
            .ok_or_else(|| Error::invalid("unknown block state id"))?;
        let misc = state.misc();
        let sound = state.block().sound();
        let sound_key = |id: u16| {
            hybrid_data::registry::SOUND_EVENT
                .name(id)
                .map_or(Ok(hybrid_abi::key::NONE), keys::intern)
        };
        let flags = [
            (flags::RANDOM_TICKS, block_state_flag::RANDOM_TICKS),
            (
                flags::REQUIRES_CORRECT_TOOL,
                block_state_flag::REQUIRES_TOOL,
            ),
            (flags::CAN_OCCLUDE, block_state_flag::OCCLUDING),
            (flags::SIGNAL_SOURCE, block_state_flag::SIGNAL_SOURCE),
            (flags::ANALOG_OUTPUT, block_state_flag::ANALOG_OUTPUT),
            (
                flags::REDSTONE_CONDUCTOR,
                block_state_flag::REDSTONE_CONDUCTOR,
            ),
        ]
        .into_iter()
        .filter(|&(own, _)| state.has(own))
        .fold(0, |f, (_, flag)| f | flag);
        Ok(BlockStateInfo {
            size: size_of_record::<BlockStateInfo>(),
            flags,
            light_emission: u32::from(state.light_emission()),
            map_color: u32::from(misc.map_color),
            push_reaction: match misc.push_reaction {
                PushReaction::PushPull => push_reaction::NORMAL,
                PushReaction::Popped => push_reaction::DESTROY,
                PushReaction::Immoveable => push_reaction::BLOCK,
                PushReaction::Push => push_reaction::PUSH_ONLY,
            },
            destroy_speed: misc.destroy_speed,
            sound_volume: sound.volume,
            sound_pitch: sound.pitch,
            break_sound: sound_key(sound.break_sound)?,
            step_sound: sound_key(sound.step_sound)?,
            place_sound: sound_key(sound.place_sound)?,
            hit_sound: sound_key(sound.hit_sound)?,
            fall_sound: sound_key(sound.fall_sound)?,
        })
    }

    fn entity_type(&self, _caller: &Caller<'_>, kind: Key) -> Result<EntityTypeInfo> {
        let name = keys::require(kind)?;
        let kind = hybrid_data::entity::EntityTypeId::by_name(name)
            .ok_or_else(|| Error::not_found(format!("no entity type {name}")))?;
        let info = kind.info();
        let category = match info.category {
            "monster" => mob_category::MONSTER,
            "creature" => mob_category::CREATURE,
            "ambient" => mob_category::AMBIENT,
            "axolotls" => mob_category::AXOLOTLS,
            "underground_water_creature" => mob_category::UNDERGROUND_WATER_CREATURE,
            "water_creature" => mob_category::WATER_CREATURE,
            "water_ambient" => mob_category::WATER_AMBIENT,
            _ => mob_category::MISC,
        };
        let flags = [
            (info.fire_immune, entity_type_flag::FIRE_IMMUNE),
            (info.summonable, entity_type_flag::SUMMONABLE),
            (info.fixed_size, entity_type_flag::FIXED_SIZE),
            (info.can_spawn_far_from_player, entity_type_flag::SPAWNS_FAR),
        ]
        .into_iter()
        .filter(|&(on, _)| on)
        .fold(0, |f, (_, flag)| f | flag);
        Ok(EntityTypeInfo {
            size: size_of_record::<EntityTypeInfo>(),
            category,
            flags,
            width: info.width,
            height: info.height,
            eye_height: info.eye_height,
        })
    }

    fn attribute(&self, _caller: &Caller<'_>, attribute: Key) -> Result<AttributeInfo> {
        use hybrid_game::effect::attribute::Attribute;
        let name = keys::require(attribute)?;
        let attribute = Attribute::by_name(name)
            .ok_or_else(|| Error::not_found(format!("no attribute {name}")))?;
        let (min, max) = attribute.range();
        Ok(AttributeInfo {
            size: size_of_record::<AttributeInfo>(),
            syncable: u32::from(attribute.syncable()),
            default_value: attribute.default_value(),
            min,
            max,
        })
    }
}

/// The plugins' changes of registry entries (`modify_registry`) for the data pack loader;
/// `None` when no plugin changes any (the loader then does nothing extra).
pub fn registry_changes(host: &PluginHost) -> Option<RegistryChanges<'_>> {
    host.modifies_registries().then_some(RegistryChanges(host))
}

/// [`hybrid_datapack::RegistryModifier`] over the plugin host.
#[derive(Debug)]
pub struct RegistryChanges<'a>(&'a PluginHost);

impl hybrid_datapack::RegistryModifier for RegistryChanges<'_> {
    fn wants(&self, registry: &str) -> bool {
        self.0.modifies_registry(registry)
    }

    fn modify(&self, registry: &str, id: &str, json: &str) -> Option<String> {
        self.0.modify_registry_entry(registry, id, json)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn passwords_and_shared_keys_are_secret() {
        for rule in ["proxy.velocity-secret", "proxy.bungeeguard-tokens"] {
            assert!(super::is_secret(rule), "{rule}");
        }
        assert!(!super::is_secret("network.compression-threshold"));
    }
}
