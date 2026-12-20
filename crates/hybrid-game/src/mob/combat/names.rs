//! Names of mobs and damage sources for death messages and events: custom names, type name
//! keys and the attacker of a damage source.

use crate::actions::{DecorationActions, Game};

use hybrid_protocol::text::{Component, HoverEvent};
use hybrid_world::entity::EntityId;

use crate::state::Entities;
use crate::state::context::Env;
use crate::state::damage::DamageSource;
use crate::survival::combat::{AttackerName, SourceNames};

/// `getDisplayName` of a mob without team: its custom name, else its type's name.
pub(crate) fn mob_name(m: &crate::state::MobData) -> Component {
    if let Some(name) = m.custom_name.as_deref().and_then(nbt_name) {
        return name;
    }
    Component::translatable(type_name_key(m), vec![])
}

/// The translation key of `getTypeName`: a villager's profession, else the type's.
pub fn type_name_key(m: &crate::state::MobData) -> String {
    crate::mob::fam::village::villager::type_name_key(m)
        .unwrap_or_else(|| m.kind.translation_key().to_owned())
}

/// [`type_name_key`] of a mob whose type name is not its type's (villagers), for the command
/// layer.
pub fn own_type_name_key(ents: &Entities, id: EntityId) -> Option<String> {
    ents.mob(id)
        .and_then(crate::mob::fam::village::villager::type_name_key)
}

/// `Entity.getCustomName` of any entity: a mob's, a decoration's, a boat's or a minecart's.
pub fn custom_name_of(ents: &Entities, id: EntityId) -> Option<Component> {
    ents.mob(id)
        .and_then(|m| m.custom_name.as_deref())
        .or_else(|| Game::custom_name(ents, id))
        .or_else(|| ents.boat(id).and_then(|b| b.custom_name.as_deref()))
        .or_else(|| ents.minecart(id).and_then(|m| m.custom_name.as_deref()))
        .and_then(nbt_name)
}

/// A custom name as network NBT.
fn nbt_name(bytes: &[u8]) -> Option<Component> {
    let mut input = bytes;
    let mut budget = hybrid_nbt::Budget::file();
    match hybrid_nbt::read::read_network(&mut input, &mut budget) {
        Ok(Some(tag)) => Some(Component::from_nbt(&tag)),
        _ => None,
    }
}

/// `Entity.getDisplayName` (entities that are no players without their team) with the
/// custom-named item in a living entity's main hand, for death messages.
pub fn attacker_name(ents: &Entities, env: &Env<'_>, id: EntityId) -> Option<AttackerName> {
    let e = ents.store.get(id)?;
    if let Some(p) = ents.player(id) {
        return Some(AttackerName {
            name: (env.display_name)(&p.profile.name, e.uuid()),
            item: custom_named_item(p.inventory.selected_item()),
        });
    }
    let type_name = e.kind().name();
    let custom = ents
        .mob(id)
        .and_then(|m| m.custom_name.as_deref())
        .or_else(|| Game::custom_name(ents, id))
        .and_then(nbt_name);
    // `getName`: the custom name, else the type's name.
    let name = custom.unwrap_or_else(|| {
        Component::translatable(format!("entity.{}", type_name.replace(':', ".")), vec![])
    });
    let display = name
        .clone()
        .hover(HoverEvent::ShowEntity {
            id: type_name.to_owned(),
            uuid: e.uuid(),
            name: Some(name),
        })
        .insertion(hybrid_protocol::types::Uuid(e.uuid()).to_string());
    let item = ents
        .mob(id)
        .and_then(|m| custom_named_item(m.equipment.get(crate::item::EquipmentSlot::MainHand)));
    Some(AttackerName {
        name: display,
        item,
    })
}

/// `ItemStack.getDisplayName` of a stack with a custom name (death messages name only those).
pub(crate) fn custom_named_item(stack: &crate::item::ItemStack) -> Option<Component> {
    (!stack.is_empty()
        && stack
            .component(hybrid_protocol::components::ids::CUSTOM_NAME)
            .is_some())
    .then(|| hybrid_item::item_name::display_name(stack, None))
}

/// The names of a damage source's entities for the death message of a player.
pub fn source_names(ents: &Entities, env: &Env<'_>, source: &DamageSource) -> SourceNames {
    let name = |id: Option<EntityId>| id.and_then(|id| attacker_name(ents, env, id));
    let network_id = |id: Option<EntityId>| {
        id.and_then(|id| ents.store.get(id))
            .map(|e| e.network_id().0)
    };
    let uuid = |id: Option<EntityId>| id.and_then(|id| ents.store.get(id)).map(|e| e.uuid());
    let life = |id: Option<EntityId>| {
        id.and_then(|id| Some((ents.store.get(id)?, ents.player(id)?)))
            .map_or(0, |(e, p)| {
                crate::state::presence::life(e.network_id().0, p.connection.presence.lives())
            })
    };
    // A projectile's owner in another world: `getDisplayName` by its name.
    let remote = source.remote.filter(|_| source.cause.is_none());
    let remote_name = remote.and_then(|r| {
        let name = ents.elsewhere.name(r.uuid)?;
        Some(AttackerName {
            name: (env.display_name)(&name, r.uuid),
            item: None,
        })
    });
    let remote_life = remote.map_or(0, |r| r.life);
    let responsible = name(source.responsible_player).map(|a| a.name);
    SourceNames {
        responsible: responsible
            .or_else(|| remote_name.as_ref().map(|a| a.name.clone()))
            .map(Box::new),
        cause: name(source.cause).or(remote_name).map(Box::new),
        direct: name(source.direct).map(|a| Box::new(a.name)),
        cause_id: network_id(source.cause),
        direct_id: network_id(source.direct),
        cause_uuid: uuid(source.cause).or(remote.map(|r| r.uuid)),
        responsible_uuid: uuid(source.responsible_player).or(remote.map(|r| r.uuid)),
        lives: (
            life(source.cause).max(remote_life),
            life(source.responsible_player).max(remote_life),
        ),
    }
}
