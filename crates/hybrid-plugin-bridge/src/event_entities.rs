//! The entities a plugin callback inside the game reaches: those its event lends or its level
//! holds, and the writes on them.

use hybrid_abi::Uuid;
use hybrid_game::entities::Entities;
use hybrid_game::hooks::DamageWorld;
use hybrid_nbt::{Compound, Tag};
use hybrid_plugin_host::api::{Error, Result};
use hybrid_world::entity::EntityId;

use super::{LevelView, ReadWorld, entity_ops, player_props};

impl LevelView<'_> {
    /// The item entity `entity` a block drop event announces: nothing else holds it before it
    /// joins the world, so its handlers change all of it at once. Not in a spawn event, which
    /// has the entity's plugin data out.
    pub(super) fn waiting_item(&mut self, entity: Uuid) -> Option<(&mut Entities, EntityId)> {
        if self.entity_data.is_some() {
            return None;
        }
        let entities = if self.level_mut.is_some() {
            &mut *self.level_mut.as_deref_mut()?.entities
        } else {
            self.event_entities().ok()?
        };
        let id = entities.store.by_uuid(entity.to_u128())?;
        (entities.unadded.contains(&id) && entities.item(id).is_some()).then_some((entities, id))
    }

    pub(super) fn merge_event_nbt(&mut self, entity: Uuid, nbt: &Compound) -> Result<()> {
        let (seeds, data) = (crate::seeds_of(self), crate::game_data_of(self));
        if let Some((entities, id)) = self.waiting_item(entity) {
            return entity_ops::merge_nbt_into(entities, id, &seeds, data.as_deref(), nbt)
                .map_err(Error::code);
        }
        if nbt.len() != 1 {
            return Err(Error::wrong_owner());
        }
        let uuid = entity.to_u128();
        if let Some(tag) = nbt.get("respawn") {
            let respawn = entity_ops::respawn_config(tag).map_err(Error::code)?;
            let survival = if self.lent_play(uuid).is_some() {
                self.acting_player(uuid)?
                    .survival_mut()
                    .ok_or_else(Error::wrong_owner)?
            } else {
                let entities = self.event_entities()?;
                let id = player_props::any_entity(entities, uuid).map_err(Error::code)?;
                &mut entities
                    .player_mut(id)
                    .ok_or_else(Error::wrong_owner)?
                    .survival
            };
            survival.respawn = respawn;
            return Ok(());
        }
        let Some(Tag::List(tags)) = nbt.get("Tags") else {
            return Err(Error::wrong_owner());
        };
        let entities = self.event_entities()?;
        let id = player_props::any_entity(entities, uuid).map_err(Error::code)?;
        entity_ops::set_tags(entities, id, tags).map_err(Error::code)
    }

    pub(super) fn event_level(&mut self) -> Result<&mut hybrid_game::level::Level> {
        let level = match (&mut self.peers, &mut self.damage) {
            (Some(level), _) => Some(&mut **level),
            (None, Some(DamageWorld::Level(level))) => Some(&mut **level),
            _ => match (&mut self.play, &mut self.lent) {
                (Some(play), _) => play.level_mut(),
                (None, Some((_, lent))) => lent.play_mut().and_then(|play| play.level_mut()),
                (None, None) => None,
            },
        };
        level.ok_or_else(Error::wrong_owner)
    }

    pub(super) fn event_entities(&mut self) -> Result<&mut Entities> {
        if self.peers.is_none() {
            if self.lent_entities.is_some() {
                let lent = self.lent_entities.as_deref_mut();
                return lent.ok_or_else(Error::wrong_owner);
            }
            if matches!(self.damage, Some(DamageWorld::Split(..))) {
                return match &mut self.damage {
                    Some(DamageWorld::Split(_, entities)) => Ok(entities),
                    _ => Err(Error::wrong_owner()),
                };
            }
        }
        Ok(&mut *self.event_level()?.entities)
    }
}
