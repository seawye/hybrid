//! A synchronous plugin call owns one world. Its cut may only include the records
//! of that world, and only while it is independent of every other owner.
use super::{Arc, FxHashMap, Group, Journal, Key, Log, Ordering, fs, invalid, io, lock, path};

#[derive(Default)]
pub(super) struct Links {
    sequence: u64,
    worlds: FxHashMap<u16, u64>,
}

/// Keeps a group open until the receiving owner has placed the travelling inventory.
#[derive(Debug)]
pub struct Transit(Arc<Journal>);

impl Drop for Transit {
    fn drop(&mut self) {
        self.0.travel.fetch_sub(1, Ordering::Release);
    }
}

impl Journal {
    /// Mark both owners before moving an inventory across world boundaries.
    pub fn link(&self, world: u16) {
        let mut links = lock(&self.dependencies);
        links.sequence += 1;
        let sequence = links.sequence;
        links.worlds.insert(world, sequence);
    }

    /// Keep a transfer queued between owners out of a save point.
    pub fn travelling(self: &Arc<Self>, source: u16, target: u16) -> Transit {
        if source != target {
            self.link(source);
            self.link(target);
        }
        self.travel.fetch_add(1, Ordering::AcqRel);
        Transit(self.clone())
    }

    /// No consistent cut exists while a traveller is between worlds.
    pub fn in_transit(&self) -> bool {
        self.travel.load(Ordering::Acquire) != 0
    }

    pub(crate) fn sequence(&self) -> u64 {
        lock(&self.dependencies).sequence
    }

    pub(crate) fn committed(&self, sequence: u64) {
        lock(&self.dependencies).worlds.retain(|_, s| *s > sequence);
    }

    /// A refusal schedules a common cut, never the requested operation.
    pub fn independent(&self, world: u16) -> io::Result<()> {
        if lock(&self.dependencies).worlds.contains_key(&world) {
            self.request();
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "retry after a joint world save",
            ));
        }
        Ok(())
    }

    /// Copy the local records alone into a sealed log. Unrelated owners can still
    /// be ticking, and their partial snapshots must stay in the open group.
    pub(crate) fn publish_local(
        &self,
        world: u16,
        dimension: &str,
        allow_empty: bool,
    ) -> io::Result<()> {
        let _guard = lock(&self.publishing);
        self.independent(world)?;
        let p = path(&self.level);
        let mut sealed = lock(&self.sealed);
        if self.failed.load(Ordering::Acquire) || sealed.is_some() || p.try_exists()? {
            return Err(invalid());
        }
        let mut open = lock(&self.open);
        let Some(log) = &open.log else {
            return if allow_empty { Ok(()) } else { Err(invalid()) };
        };
        let tmp = p.with_extension("local.tmp");
        if tmp.try_exists()? {
            fs::remove_file(&tmp)?;
        }
        let mut local = Log::create(&tmp)?;
        for (k, b) in &log.entries {
            let include = match k {
                Key::Player(id) => open.owners.get(id).is_some_and(|s| s == dimension),
                Key::Region(dir, ..) => open
                    .stores
                    .get(dir)
                    .is_some_and(|s| s.dimension == dimension),
            };
            if include {
                local.put(k.clone(), b.meta, &b.read()?)?;
            }
        }
        if local.entries.is_empty() {
            drop(local);
            fs::remove_file(&tmp)?;
            return if allow_empty { Ok(()) } else { Err(invalid()) };
        }
        local.seal()?;
        self.independent(world)?;
        fs::rename(&tmp, &p)?;
        let mut group = Group::default();
        for (k, b) in &mut local.entries {
            if let Key::Player(id) = k {
                open.owners.remove(id);
            }
            if let Key::Region(dir, ..) = k {
                let stage = open.stores.get(dir).ok_or_else(invalid)?;
                group.stores.insert(dir.clone(), stage.clone());
            }
            // Keep the original blob identity until the read-through index retires it.
            *b = open
                .log
                .as_mut()
                .and_then(|l| l.entries.remove(k))
                .ok_or_else(invalid)?;
        }
        open.stores.retain(|_, stage| stage.dimension != dimension);
        group.log = Some(local);
        *sealed = Some(group);
        drop(open);
        self.install(&p, sealed.as_ref().ok_or_else(invalid)?)?;
        *sealed = None;
        let mut open = lock(&self.open);
        if open.log.as_ref().is_some_and(|log| log.entries.is_empty())
            && fs::remove_file(p.with_extension("tmp")).is_ok()
        {
            open.log = None;
            self.staged.store(false, Ordering::Release);
        }
        Ok(())
    }
}
