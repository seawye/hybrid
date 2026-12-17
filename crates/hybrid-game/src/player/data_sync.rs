//! `SynchedEntityData.packDirty`: a `set_entity_data` after a change carries only the values
//! that changed since the entity's last one, the first one those that differ from their
//! defaults (an entity's values are dirty from the moment it is created until they are sent).
//!
//! The values sent last are kept per entity as their encoding (every value, with the start of
//! each item); an entity gets an entry only once its data changed, and entries of entities
//! that are gone are dropped when the table has grown to twice the live entities.

use crate::entity_data::STARTS;

use std::sync::Arc;

use hybrid_base::hash::FxHashMap;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::SetEntityData;
use hybrid_protocol::types::RawBytes;
use hybrid_world::entity::EntityId;

use super::encode::entity_data;
use crate::state::Entities;

/// The values of an entity as last sent: every item's encoding and where each one starts.
#[derive(Debug)]
struct Sent {
    items: Box<[u8]>,
    starts: Box<[u32]>,
}

impl Sent {
    /// The items as `(index, encoding)`.
    fn iter(&self) -> impl Iterator<Item = (u8, &[u8])> {
        let ends = self.starts.iter().skip(1).copied().chain(std::iter::once(
            u32::try_from(self.items.len()).unwrap_or(u32::MAX),
        ));
        self.starts.iter().zip(ends).filter_map(|(&start, end)| {
            let item = self
                .items
                .get(usize::try_from(start).ok()?..usize::try_from(end).ok()?)?;
            Some((*item.first()?, item))
        })
    }
}

/// Every value of an entity (without the terminator) and the start of each item.
fn all_items(entities: &Entities, id: EntityId) -> Option<Sent> {
    let entity = entities.store.get(id)?;
    STARTS.with_borrow_mut(|s| *s = Some(Vec::new()));
    let mut items = entity_data(&entity, entities, true).unwrap_or_default();
    let starts = STARTS.with_borrow_mut(Option::take).unwrap_or_default();
    items.pop();
    Some(Sent {
        items: items.into_boxed_slice(),
        starts: starts.into_boxed_slice(),
    })
}

/// What was sent of one entity's synched data, while it travels between worlds.
#[derive(Debug)]
pub struct SentData(Sent);

/// What was sent of the entities' synched data ([module docs](self)).
#[derive(Debug, Default)]
pub struct DataSync {
    sent: FxHashMap<EntityId, Sent>,
}

impl DataSync {
    /// Takes what was sent of the entity's values (a player that leaves for another world).
    pub fn take(&mut self, id: EntityId) -> Option<SentData> {
        self.sent.remove(&id).map(SentData)
    }

    /// Gives the entity what was sent of its values elsewhere: a player that came from another
    /// world stays the same `ServerPlayer`, its values dirty only if they were not sent there.
    pub fn restore(&mut self, id: EntityId, sent: SentData) {
        self.sent.insert(id, sent.0);
    }

    /// Notes the entity's values as sent although no one saw them (an update without viewers):
    /// a later change is compared with these, not with what was sent before or the defaults.
    pub fn packed(&mut self, entities: &Entities, id: EntityId) {
        if let Some(now) = all_items(entities, id) {
            self.note(entities, id, now);
        }
    }

    /// Keeps `now` as the values sent of `id`.
    fn note(&mut self, entities: &Entities, id: EntityId, now: Sent) {
        if self.sent.len() >= entities.store.len().saturating_mul(2).saturating_add(64) {
            self.sent.retain(|&id, _| entities.store.get(id).is_some());
        }
        self.sent.insert(id, now);
    }

    /// The `set_entity_data` of an entity whose data changed: the values that differ from
    /// those sent last (from their defaults the first time); `None` when none does.
    pub fn changes(
        &mut self,
        entities: &Entities,
        id: EntityId,
        network_id: i32,
    ) -> Option<Arc<SharedPacket>> {
        let items = self.changed_items(entities, id)?;
        Some(SharedPacket::of(&SetEntityData {
            entity_id: network_id,
            items: RawBytes(items),
        }))
    }

    /// The items of [`Self::changes`] with their terminator.
    fn changed_items(&mut self, entities: &Entities, id: EntityId) -> Option<Vec<u8>> {
        let now = all_items(entities, id)?;
        let items = match self.sent.get(&id) {
            None => {
                let entity = entities.store.get(id)?;
                entity_data(&entity, entities, false)
            }
            Some(before) => {
                let mut out = Vec::new();
                for (index, item) in now.iter() {
                    if !before.iter().any(|(i, old)| i == index && old == item) {
                        out.extend_from_slice(item);
                    }
                }
                (!out.is_empty()).then(|| {
                    out.push(0xFF);
                    out
                })
            }
        };
        self.note(entities, id, now);
        items
    }
}

#[cfg(test)]
mod tests {
    use hybrid_base::Vec3;
    use hybrid_world::entity::{NetworkId, NewEntity};

    use super::*;
    use crate::mob::fam::wildlife::st_mut;
    use crate::mob::{Kind, MobData};

    /// A bat's resting flag going back to its default reaches the viewers that paired while it
    /// rested: its values count as sent also when its updates went to no one, whether it was
    /// never seen before or seen flying earlier.
    #[test]
    fn values_sent_to_no_viewer_are_the_base_of_later_changes() {
        let mut ents = Entities::new();
        let new = NewEntity::new(
            Kind::Bat.type_id(),
            NetworkId(1),
            0,
            Vec3::new(0.5, 64.0, 0.5),
        );
        let bat = ents.spawn_mob(new, MobData::new(Kind::Bat, 1));
        let set_resting = |ents: &mut Entities, on: bool| {
            if let Some(m) = ents.mob_mut(bat) {
                st_mut(m).resting = on;
            }
        };
        let woke = Some(vec![16, 0, 0, 0xFF]);
        let mut sync = DataSync::default();
        // Created resting, its first update without viewers; a viewer pairs, it wakes.
        sync.packed(&ents, bat);
        set_resting(&mut ents, false);
        assert_eq!(sync.changed_items(&ents, bat), woke);
        // Its viewers leave, it rests unseen; another viewer pairs, it wakes again.
        set_resting(&mut ents, true);
        sync.packed(&ents, bat);
        set_resting(&mut ents, false);
        assert_eq!(sync.changed_items(&ents, bat), woke);
        assert_eq!(sync.changed_items(&ents, bat), None);
    }

    #[test]
    fn sent_items_split_at_their_starts() {
        let sent = Sent {
            items: vec![0, 0, 7, 9, 3, 1, 2, 3, 4].into_boxed_slice(),
            starts: vec![0, 3, 4].into_boxed_slice(),
        };
        let items: Vec<_> = sent.iter().collect();
        assert_eq!(
            items,
            vec![
                (0, &[0u8, 0, 7][..]),
                (9, &[9][..]),
                (3, &[3, 1, 2, 3, 4][..])
            ]
        );
    }
}
