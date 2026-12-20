//! `SynchedEntityData.packDirty`: a `set_entity_data` after a change carries the values that
//! changed since the entity's last one and those set in between (a value set and reset,
//! [`hybrid_world::entity::EntityMut::force_data_item`]); the first one those that differ
//! from their defaults (an entity's values are dirty from the moment it is created until they
//! are sent).
//!
//! The values sent last are kept per entity as their encoding (every value, with the start of
//! each item); an entity gets an entry once its data changed or a viewer paired with it, and
//! entries of entities that are gone are dropped when the table has grown to twice the live
//! entities. A viewer that pairs gets the values of that moment: they become the base of the
//! next update, and the items its viewers knew otherwise are sent with it whatever they are
//! then (Vanilla's tracker sends the dirty items after the pairing, ours after the tick).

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
    /// Items the next update sends whatever their value, as a bit per index: what a viewer
    /// that paired since saw otherwise than the others.
    pending: u64,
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

    /// Whether the item `index` holds `item`.
    fn holds(&self, index: u8, item: &[u8]) -> bool {
        self.iter().any(|(i, old)| i == index && old == item)
    }

    /// The items as a bit per index.
    fn mask(&self) -> u64 {
        self.iter().fold(0, |m, (i, _)| m | bit(i))
    }
}

/// The bit of item `index` in a mask (none past 63).
fn bit(index: u8) -> u64 {
    1u64.checked_shl(u32::from(index)).unwrap_or(0)
}

/// Every value of an entity (without the terminator) and the start of each item.
fn all_items(entities: &Entities, id: EntityId) -> Option<Sent> {
    items_of(entities, id, true)
}

/// The values of an entity, all or those that differ from their defaults (without the
/// terminator), and the start of each item.
fn items_of(entities: &Entities, id: EntityId, all: bool) -> Option<Sent> {
    let entity = entities.store.get(id)?;
    STARTS.with_borrow_mut(|s| *s = Some(Vec::new()));
    let mut items = entity_data(&entity, entities, all).unwrap_or_default();
    let starts = STARTS.with_borrow_mut(Option::take).unwrap_or_default();
    items.pop();
    Some(Sent {
        items: items.into_boxed_slice(),
        starts: starts.into_boxed_slice(),
        pending: 0,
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

    /// A viewer paired with the entity and got its values of now (`sendPairingData`): an
    /// entity without an entry has them as its base, those that differ from their defaults
    /// dirty since it was created; of one with an entry, the items that changed since its
    /// last update go with the next one whatever they are then.
    pub fn paired(&mut self, entities: &Entities, id: EntityId) {
        let Some(mut now) = all_items(entities, id) else {
            return;
        };
        if let Some(before) = self.sent.get_mut(&id) {
            for (index, item) in now.iter() {
                if !before.holds(index, item) {
                    before.pending |= bit(index);
                }
            }
            return;
        }
        now.pending = items_of(entities, id, false).map_or(0, |n| n.mask());
        self.note(entities, id, now);
    }

    /// Keeps `now` as the values sent of `id`.
    fn note(&mut self, entities: &Entities, id: EntityId, now: Sent) {
        if self.sent.len() >= entities.store.len().saturating_mul(2).saturating_add(64) {
            self.sent.retain(|&id, _| entities.store.get(id).is_some());
        }
        self.sent.insert(id, now);
    }

    /// The `set_entity_data` of an entity whose data changed: the values that differ from
    /// those sent last (from their defaults the first time) and those set since; `None` when
    /// there are none.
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
        let forced = entities.store.forced_data(id);
        let before = self.sent.get(&id);
        let fresh = match before {
            None => items_of(entities, id, false),
            Some(_) => None,
        };
        let mut out = Vec::new();
        for (index, item) in now.iter() {
            let dirty = forced & bit(index) != 0
                || match (before, &fresh) {
                    (Some(before), _) => {
                        before.pending & bit(index) != 0 || !before.holds(index, item)
                    }
                    (None, Some(fresh)) => fresh.iter().any(|(i, _)| i == index),
                    (None, None) => false,
                };
            if dirty {
                out.extend_from_slice(item);
            }
        }
        self.note(entities, id, now);
        (!out.is_empty()).then(|| {
            out.push(0xFF);
            out
        })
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
        ents.store.clear_forced_data();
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

    /// A bat that paired resting and wakes before its first update: the viewers hear it woke
    /// although that is its default; one whose viewer paired while it rested between two
    /// updates hears it too, although it is awake again as it was at the last update.
    #[test]
    fn a_bat_paired_resting_hears_it_woke() {
        let mut ents = Entities::new();
        let new = NewEntity::new(
            Kind::Bat.type_id(),
            NetworkId(1),
            0,
            Vec3::new(0.5, 64.0, 0.5),
        );
        let bat = ents.spawn_mob(new, MobData::new(Kind::Bat, 1));
        ents.store.clear_forced_data();
        let set_resting = |ents: &mut Entities, on: bool| {
            if let Some(m) = ents.mob_mut(bat) {
                st_mut(m).resting = on;
            }
        };
        let woke =
            |items: Option<Vec<u8>>| items.is_some_and(|i| i.windows(3).any(|w| w == [16, 0, 0]));
        let mut sync = DataSync::default();
        // Loaded resting and paired at once; it wakes before its first update.
        sync.paired(&ents, bat);
        set_resting(&mut ents, false);
        assert!(woke(sync.changed_items(&ents, bat)));
        assert_eq!(sync.changed_items(&ents, bat), None);
        // It rests, a viewer pairs before the update, it wakes again.
        set_resting(&mut ents, true);
        sync.paired(&ents, bat);
        set_resting(&mut ents, false);
        assert_eq!(sync.changed_items(&ents, bat), Some(vec![16, 0, 0, 0xFF]));
        assert_eq!(sync.changed_items(&ents, bat), None);
    }

    /// `stopFallFlying` after a refused `START_FALL_FLYING`: the player hears its shared flags
    /// again although they did not change (the client set the gliding flag itself).
    #[test]
    fn a_refused_glide_start_sends_the_shared_flags() {
        let mut world = crate::level::tests::flat_level();
        let pos = Vec3::new(0.5, -60.0, 0.5);
        let mode = hybrid_config::GameMode::Survival;
        let player = crate::block::spawner_tests::add_player(&mut world, pos, mode);
        let mut sync = DataSync::default();
        sync.packed(&world.entities, player);
        world.entities.store.clear_forced_data();
        let flags = world
            .entities
            .store
            .get(player)
            .map(|e| e.flags().shared_byte());
        crate::elytra::start_fall_flying(&mut world.entities, None, player);
        let items = sync.changed_items(&world.entities, player);
        assert_eq!(items, flags.map(|f| vec![0, 0, f, 0xFF]));
        world.entities.store.clear_forced_data();
        assert_eq!(sync.changed_items(&world.entities, player), None);
    }

    #[test]
    fn sent_items_split_at_their_starts() {
        let sent = Sent {
            items: vec![0, 0, 7, 9, 3, 1, 2, 3, 4].into_boxed_slice(),
            starts: vec![0, 3, 4].into_boxed_slice(),
            pending: 0,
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
