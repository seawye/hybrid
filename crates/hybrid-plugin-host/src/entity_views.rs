//! How single viewers see real entities (`client.entity_view`): per viewer and entity network
//! id, the data values plugins show instead of the entity's own.
//!
//! The host applies them where the packets leave for one connection (the receiver stage of the
//! packet tap): a `set_entity_data` for a viewer with a view gets the view's values after its
//! own (the client applies the values of one packet in order, so the view's win) and the
//! view's flags over its shared flags; an `add_entity` gets a `set_entity_data` with the view
//! right after it, so the view survives the entity coming into range, respawns, world changes
//! and reconfigurations. Without any view the tap does not show these packets to the host.
//! When an entity leaves for good (its network id is not used again), the server drops its
//! views ([`EntityViews::forget_entities`]), found through an index by entity.
//!
//! State owner: global (the host), behind one lock; packet threads only read it.

use std::collections::{HashMap, HashSet};
use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, Ordering};

use hybrid_abi::client::client_limits;
use hybrid_abi::{Status, status};

use crate::lockcheck::CheckedRwLock;

/// What a plugin shows one viewer of an entity, made from its NBT by the server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntityView {
    /// Shared flag bits (data value 0) shown set.
    pub set: u8,
    /// Shared flag bits shown clear.
    pub clear: u8,
    /// Other data values as encoded in `set_entity_data` (index, serializer, value), without
    /// the terminator.
    pub items: Vec<u8>,
}

impl EntityView {
    /// Whether the view changes the shared flags.
    fn has_flags(&self) -> bool {
        self.set | self.clear != 0
    }

    /// Lays `later` over this view.
    fn overlay(&mut self, later: &EntityView) {
        self.set = (self.set & !later.clear) | later.set;
        self.clear = (self.clear & !later.set) | later.clear;
        self.items.extend_from_slice(&later.items);
    }
}

/// The views of one viewer on one entity.
#[derive(Debug, Default)]
struct Entry {
    /// By plugin, in the order they were first set.
    by_plugin: Vec<(String, EntityView)>,
    /// All of them laid over each other in that order.
    combined: EntityView,
}

impl Entry {
    fn combine(&mut self) {
        let mut combined = EntityView::default();
        for (_, view) in &self.by_plugin {
            combined.overlay(view);
        }
        self.combined = combined;
    }
}

/// The views, by viewer and by entity.
#[derive(Debug, Default)]
struct Table {
    /// By viewer, then entity network id.
    by_viewer: HashMap<u128, HashMap<i32, Entry>>,
    /// The viewers with a view, by entity network id.
    viewers_of: HashMap<i32, HashSet<u128>>,
}

impl Table {
    fn is_empty(&self) -> bool {
        self.by_viewer.is_empty()
    }

    /// Drops `viewer` from the viewers of `entity`.
    fn unindex(&mut self, viewer: u128, entity: i32) {
        if let Some(viewers) = self.viewers_of.get_mut(&entity) {
            viewers.remove(&viewer);
            if viewers.is_empty() {
                self.viewers_of.remove(&entity);
            }
        }
    }
}

/// The entity views of the server.
#[derive(Default)]
pub(crate) struct EntityViews {
    /// Whether any view exists: one load per packet the tap shows the host.
    pub(crate) active: AtomicBool,
    views: CheckedRwLock<Table>,
}

impl std::fmt::Debug for EntityViews {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntityViews").finish_non_exhaustive()
    }
}

/// The packet ids the views rewrite.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ViewIds {
    pub(crate) add_entity: i32,
    pub(crate) set_entity_data: i32,
}

/// Appends a `VarInt`.
fn write_varint(out: &mut Vec<u8>, value: i32) {
    let mut v = value.cast_unsigned();
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

impl EntityViews {
    /// Sets (`Some`) or removes (`None`) the view of `plugin`; whether the active state changed.
    /// [`status::LIMIT`] for a viewer with too many views.
    pub(crate) fn set(
        &self,
        plugin: &str,
        viewer: u128,
        entity: i32,
        view: Option<EntityView>,
    ) -> Result<bool, Status> {
        let mut views = self.views.write().unwrap_or_else(PoisonError::into_inner);
        let was_active = !views.is_empty();
        if let Some(view) = view {
            let of_viewer = views.by_viewer.entry(viewer).or_default();
            if !of_viewer.contains_key(&entity)
                && of_viewer.len() >= client_limits::MAX_ENTITY_VIEWS as usize
            {
                return Err(status::LIMIT);
            }
            let entry = of_viewer.entry(entity).or_default();
            match entry.by_plugin.iter_mut().find(|(p, _)| p == plugin) {
                Some((_, old)) => *old = view,
                None => entry.by_plugin.push((plugin.to_owned(), view)),
            }
            entry.combine();
            views.viewers_of.entry(entity).or_default().insert(viewer);
        } else {
            let mut gone = false;
            if let Some(of_viewer) = views.by_viewer.get_mut(&viewer) {
                if let Some(entry) = of_viewer.get_mut(&entity) {
                    entry.by_plugin.retain(|(p, _)| p != plugin);
                    entry.combine();
                    if entry.by_plugin.is_empty() {
                        of_viewer.remove(&entity);
                        gone = true;
                    }
                }
                if of_viewer.is_empty() {
                    views.by_viewer.remove(&viewer);
                }
            }
            if gone {
                views.unindex(viewer, entity);
            }
        }
        let active = !views.is_empty();
        self.active.store(active, Ordering::Release);
        Ok(active != was_active)
    }

    /// A viewer left: its views go. Whether the active state changed.
    pub(crate) fn forget_viewer(&self, viewer: u128) -> bool {
        if !self.active.load(Ordering::Acquire) {
            return false;
        }
        let mut views = self.views.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(of_viewer) = views.by_viewer.remove(&viewer) {
            for entity in of_viewer.into_keys() {
                views.unindex(viewer, entity);
            }
        }
        let active = !views.is_empty();
        self.active.store(active, Ordering::Release);
        !active
    }

    /// Entities left for good: their views go. Whether the active state changed. Nothing to
    /// write when none of them has a view.
    pub(crate) fn forget_entities(&self, entities: &[i32]) -> bool {
        if entities.is_empty() || !self.active.load(Ordering::Acquire) {
            return false;
        }
        {
            let views = self.views.read().unwrap_or_else(PoisonError::into_inner);
            if !entities.iter().any(|e| views.viewers_of.contains_key(e)) {
                return false;
            }
        }
        let mut views = self.views.write().unwrap_or_else(PoisonError::into_inner);
        for entity in entities {
            let Some(viewers) = views.viewers_of.remove(entity) else {
                continue;
            };
            for viewer in viewers {
                if let Some(of_viewer) = views.by_viewer.get_mut(&viewer) {
                    of_viewer.remove(entity);
                    if of_viewer.is_empty() {
                        views.by_viewer.remove(&viewer);
                    }
                }
            }
        }
        let active = !views.is_empty();
        self.active.store(active, Ordering::Release);
        !active
    }

    /// A plugin was disabled: its views go. Returns the (viewer, entity) pairs that had one and
    /// whether the active state changed.
    pub(crate) fn forget_plugin(&self, plugin: &str) -> (Vec<(u128, i32)>, bool) {
        if !self.active.load(Ordering::Acquire) {
            return (Vec::new(), false);
        }
        let mut views = self.views.write().unwrap_or_else(PoisonError::into_inner);
        let mut gone = Vec::new();
        for (&viewer, of_viewer) in &mut views.by_viewer {
            for (&entity, entry) in of_viewer.iter_mut() {
                let before = entry.by_plugin.len();
                entry.by_plugin.retain(|(p, _)| p != plugin);
                if entry.by_plugin.len() != before {
                    entry.combine();
                    gone.push((viewer, entity));
                }
            }
            of_viewer.retain(|_, entry| !entry.by_plugin.is_empty());
        }
        views.by_viewer.retain(|_, of_viewer| !of_viewer.is_empty());
        for &(viewer, entity) in &gone {
            if !views
                .by_viewer
                .get(&viewer)
                .is_some_and(|of_viewer| of_viewer.contains_key(&entity))
            {
                views.unindex(viewer, entity);
            }
        }
        let active = !views.is_empty();
        self.active.store(active, Ordering::Release);
        (gone, !active)
    }

    /// The combined view of a viewer on an entity.
    fn view(&self, viewer: u128, entity: i32) -> Option<EntityView> {
        let views = self.views.read().unwrap_or_else(PoisonError::into_inner);
        views
            .by_viewer
            .get(&viewer)?
            .get(&entity)
            .map(|entry| entry.combined.clone())
    }

    /// Applies the views to a clientbound play packet for `viewer`: a replaced
    /// `set_entity_data` body, or a `set_entity_data` pushed to `after` for an `add_entity`.
    pub(crate) fn apply(
        &self,
        ids: ViewIds,
        viewer: u128,
        body: &[u8],
        after: &mut Vec<Vec<u8>>,
    ) -> Option<Vec<u8>> {
        let (id, id_len) = super::packets::varint(body)?;
        let fields = body.get(id_len..)?;
        let (entity, entity_len) = super::packets::varint(fields)?;
        if id == ids.add_entity {
            let view = self.view(viewer, entity)?;
            after.push(data_body(ids.set_entity_data, entity, &view));
            None
        } else if id == ids.set_entity_data {
            let view = self.view(viewer, entity)?;
            // The values end with 0xFF; a body without it is left alone.
            let (&0xFF, head) = body.split_last()? else {
                return None;
            };
            let mut out = Vec::with_capacity(body.len() + view.items.len() + 3);
            out.extend_from_slice(head);
            let first = id_len + entity_len;
            // The shared flags are the first value when a packet has them.
            if view.has_flags()
                && out.get(first) == Some(&0)
                && out.get(first + 1) == Some(&0)
                && let Some(flags) = out.get_mut(first + 2)
            {
                *flags = (*flags & !view.clear) | view.set;
            }
            out.extend_from_slice(&view.items);
            out.push(0xFF);
            Some(out)
        } else {
            None
        }
    }
}

/// The `set_entity_data` body of a view for an entity that just spawned: an entity whose spawn
/// data has no shared flags has none set.
fn data_body(packet: i32, entity: i32, view: &EntityView) -> Vec<u8> {
    let mut out = Vec::with_capacity(view.items.len() + 16);
    write_varint(&mut out, packet);
    write_varint(&mut out, entity);
    if view.has_flags() {
        out.extend_from_slice(&[0, 0, view.set]);
    }
    out.extend_from_slice(&view.items);
    out.push(0xFF);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDS: ViewIds = ViewIds {
        add_entity: 1,
        set_entity_data: 2,
    };

    fn glowing_named() -> EntityView {
        EntityView {
            set: 0x40,
            clear: 0x20,
            items: vec![3, 8, 1],
        }
    }

    /// A viewer's view goes over the entity's own flags and values, comes with every spawn,
    /// leaves other viewers and entities alone and goes with its plugin.
    #[test]
    fn views_patch_data_and_follow_spawns() {
        let views = EntityViews::default();
        assert_eq!(views.set("a", 7, 5, Some(glowing_named())), Ok(true));
        assert!(views.active.load(Ordering::Relaxed));
        // Invisible and on fire (0x21) becomes glowing and on fire; the view's values follow.
        let data = [2, 5, 0, 0, 0x21, 2, 6, 0, 0xFF];
        let mut after = Vec::new();
        assert_eq!(
            views.apply(IDS, 7, &data, &mut after),
            Some(vec![2, 5, 0, 0, 0x41, 2, 6, 0, 3, 8, 1, 0xFF])
        );
        assert_eq!(views.apply(IDS, 8, &data, &mut after), None);
        assert_eq!(views.apply(IDS, 7, &[2, 6, 0xFF], &mut after), None);
        assert_eq!(after, Vec::<Vec<u8>>::new());
        assert_eq!(views.apply(IDS, 7, &[1, 5, 9, 9], &mut after), None);
        assert_eq!(after, vec![vec![2, 5, 0, 0, 0x40, 3, 8, 1, 0xFF]]);
        // A truncated body is left alone.
        assert_eq!(views.apply(IDS, 7, &[2, 5, 0, 0], &mut after), None);
        // Another plugin's view lays over it; disabling the first leaves the second.
        let shown = EntityView {
            set: 0x20,
            clear: 0,
            items: Vec::new(),
        };
        assert_eq!(views.set("b", 7, 5, Some(shown)), Ok(false));
        let mut after = Vec::new();
        views.apply(IDS, 7, &[1, 5], &mut after);
        assert_eq!(after, vec![vec![2, 5, 0, 0, 0x60, 3, 8, 1, 0xFF]]);
        assert_eq!(views.forget_plugin("a"), (vec![(7, 5)], false));
        assert_eq!(views.set("b", 7, 5, None), Ok(true));
        assert!(!views.active.load(Ordering::Relaxed));
    }

    #[test]
    fn a_viewer_holds_a_bounded_number_of_views() {
        let views = EntityViews::default();
        for entity in 0..client_limits::MAX_ENTITY_VIEWS {
            let entity = i32::try_from(entity).unwrap_or(i32::MAX);
            assert!(views.set("a", 1, entity, Some(glowing_named())).is_ok());
        }
        assert_eq!(
            views.set("a", 1, -1, Some(glowing_named())),
            Err(status::LIMIT)
        );
        assert!(views.set("a", 2, -1, Some(glowing_named())).is_ok());
        assert!(!views.forget_viewer(1));
        assert!(views.forget_viewer(2));
        assert!(
            views
                .views
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .viewers_of
                .is_empty()
        );
    }

    /// An entity that left for good takes its views of all viewers along (also from the
    /// limit), and only its own.
    #[test]
    fn views_go_with_their_entity() {
        let views = EntityViews::default();
        for viewer in [7, 8] {
            assert!(views.set("a", viewer, 5, Some(glowing_named())).is_ok());
            assert!(views.set("b", viewer, 6, Some(glowing_named())).is_ok());
        }
        assert!(!views.forget_entities(&[4, 5]));
        let mut after = Vec::new();
        assert_eq!(views.apply(IDS, 7, &[1, 5], &mut after), None);
        assert_eq!(views.apply(IDS, 8, &[1, 5], &mut after), None);
        assert_eq!(after, Vec::<Vec<u8>>::new());
        views.apply(IDS, 8, &[1, 6], &mut after);
        assert_eq!(after.len(), 1);
        // A plugin's removed views do not come back for a later entity removal.
        assert_eq!(views.forget_plugin("b").0.len(), 2);
        assert!(!views.forget_entities(&[6]));
        assert!(
            views
                .views
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .viewers_of
                .is_empty()
        );
        // A full viewer has room again once one of its entities is gone.
        for entity in 0..client_limits::MAX_ENTITY_VIEWS {
            let entity = i32::try_from(entity).unwrap_or(i32::MAX);
            assert!(views.set("a", 1, entity, Some(glowing_named())).is_ok());
        }
        assert_eq!(
            views.set("a", 1, -1, Some(glowing_named())),
            Err(status::LIMIT)
        );
        assert!(!views.forget_entities(&[0]));
        assert!(views.set("a", 1, -1, Some(glowing_named())).is_ok());
        let all: Vec<i32> = (-1..2000).collect();
        assert!(views.forget_entities(&all));
        assert!(!views.active.load(Ordering::Relaxed));
    }
}
