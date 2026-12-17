//! The voice groups players create and join.

use std::collections::HashMap;

use super::wire::{GroupInfo, GroupKind};

/// A group.
#[derive(Clone, Debug)]
pub(crate) struct Group {
    pub(crate) name: String,
    pub(crate) password: Option<String>,
    pub(crate) kind: GroupKind,
}

impl Group {
    pub(crate) fn info(&self, id: u128) -> GroupInfo<'_> {
        GroupInfo {
            id,
            name: &self.name,
            has_password: self.password.is_some(),
            persistent: false,
            hidden: false,
            kind: self.kind,
        }
    }
}

/// The groups by id. A group lives as long as it has members.
#[derive(Debug, Default)]
pub(crate) struct Groups(HashMap<u128, Group>);

impl Groups {
    pub(crate) fn get(&self, id: u128) -> Option<&Group> {
        self.0.get(&id)
    }

    pub(crate) fn kind(&self, id: u128) -> GroupKind {
        self.0.get(&id).map_or(GroupKind::Normal, |g| g.kind)
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (u128, &Group)> {
        self.0.iter().map(|(id, g)| (*id, g))
    }

    /// Adds a group under a new random id.
    pub(crate) fn create(&mut self, group: Group) -> u128 {
        let mut id = random_uuid();
        while self.0.contains_key(&id) {
            id = random_uuid();
        }
        self.0.insert(id, group);
        id
    }

    /// Removes the groups no member is left in (`members` holds every player's group): their
    /// ids.
    pub(crate) fn remove_empty<I: Iterator<Item = Option<u128>> + Clone>(
        &mut self,
        members: &I,
    ) -> Vec<u128> {
        let empty: Vec<u128> = self
            .0
            .keys()
            .filter(|id| !members.clone().any(|g| g == Some(**id)))
            .copied()
            .collect();
        for id in &empty {
            self.0.remove(id);
        }
        empty
    }
}

/// A version 4 UUID, as Java's `UUID.randomUUID`.
fn random_uuid() -> u128 {
    let mut b: [u8; 16] = super::rand_bytes().unwrap_or_default();
    if let Some(v) = b.get_mut(6) {
        *v = (*v & 0x0F) | 0x40;
    }
    if let Some(v) = b.get_mut(8) {
        *v = (*v & 0x3F) | 0x80;
    }
    u128::from_be_bytes(b)
}
