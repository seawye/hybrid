//! A region has one owner for terrain, entities and POI. Even an empty file
//! records that ownership after the last deletion, including through compaction.

use super::{IoPool, RegionStore, StoreSettings};
use crate::{AnvilCodec, Compression, KeepUnreadable, OwnCodec, WorldFormat, upgrade::Upgrades};
use hybrid_base::{ChunkPos, hash::FxHashMap};
use hybrid_chunk::store::{ChunkStoreProvider, DimensionId};
use hybrid_chunk::{
    ProtoChunk,
    slots::WorldInfo,
    store::{ChunkCodec, ChunkStore, Decoded, RecordMeta},
};
use hybrid_platform::fs;
use std::{io, path::Path, sync::Arc};

#[derive(Default)]
pub(super) struct Routes {
    anvil: FxHashMap<(i32, i32), Option<String>>,
}

impl Routes {
    pub(super) fn format(&self, region: (i32, i32), default: WorldFormat) -> WorldFormat {
        if self.anvil.contains_key(&region) {
            WorldFormat::Anvil
        } else {
            default
        }
    }

    pub(super) fn check(&self, region: (i32, i32)) -> io::Result<()> {
        if let Some(Some(reason)) = self.anvil.get(&region) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, reason.clone()));
        }
        Ok(())
    }

    fn scan(dir: &Path, persist: bool) -> io::Result<Self> {
        let mut routes = Self::default();
        let ledger = dir.join(INVENTORY);
        let previous = match crate::files::read_limited(&ledger, crate::files::MAX_FILE) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let mut files = std::collections::BTreeSet::new();
        for folder in ["region", "entities", "poi"] {
            let folder = dir.join(folder);
            let entries = match fs::read_dir(&folder) {
                Ok(entries) => entries,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            for entry in entries {
                let path = entry?.path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let mut parts = name.split('.');
                let (Some(kind), Some(x), Some(z), Some(ext), None) = (
                    parts.next(),
                    parts.next(),
                    parts.next(),
                    parts.next(),
                    parts.next(),
                ) else {
                    continue;
                };
                let (Ok(x), Ok(z)) = (x.parse::<i32>(), z.parse::<i32>()) else {
                    continue;
                };
                let region = match (kind, ext) {
                    ("r", "mca" | "vwr") => (x, z),
                    ("c", "mcc") => ChunkPos::new(x, z).region(),
                    _ => continue,
                };
                if name != format!("{kind}.{x}.{z}.{ext}") {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("noncanonical region path {}", path.display()),
                    ));
                }
                if kind == "r" {
                    files.insert((
                        region,
                        path.strip_prefix(dir)
                            .map_err(io::Error::other)?
                            .to_path_buf(),
                    ));
                }
                if ext == "vwr" {
                    continue;
                }
                let (rx, rz) = region;
                let conflict = routes.anvil.entry(region).or_default();
                if conflict.is_some() {
                    continue;
                }
                if ext == "mcc" && !folder.join(format!("r.{rx}.{rz}.mca")).try_exists()? {
                    *conflict = Some(format!("{} has no region file", path.display()));
                }
                for stream in ["region", "entities", "poi"] {
                    let vwr = dir.join(stream).join(format!("r.{rx}.{rz}.vwr"));
                    if vwr.try_exists()? {
                        *conflict = Some(format!(
                            "conflicting region sources {} and {}; restore a consistent backup",
                            path.display(),
                            vwr.display()
                        ));
                        break;
                    }
                }
            }
        }
        if let Some(bytes) = &previous {
            let old: Inventory = serde_json::from_slice(bytes)?;
            for (region, path) in old.difference(&files) {
                routes
                    .anvil
                    .entry(*region)
                    .or_default()
                    .get_or_insert_with(|| {
                        format!(
                            "{} is missing from mixed storage; restore a consistent backup",
                            dir.join(path).display()
                        )
                    });
            }
            files.extend(old);
        }
        for reason in routes.anvil.values().flatten() {
            log::error!("{reason}");
        }
        if persist && !routes.anvil.is_empty() {
            let bytes = serde_json::to_vec(&files)?;
            if previous.as_ref() != Some(&bytes) {
                crate::files::write_atomic(&ledger, &bytes, false)?;
                crate::files::sync_parent(&ledger)?;
            }
        }
        Ok(routes)
    }
}

type Inventory = std::collections::BTreeSet<((i32, i32), std::path::PathBuf)>;
pub(crate) const INVENTORY: &str = "hybrid-regions.json";

pub(crate) fn check_groups(dir: &Path) -> io::Result<()> {
    let routes = Routes::scan(dir, false)?;
    for &region in routes.anvil.keys() {
        routes.check(region)?;
    }
    Ok(())
}

/// Provider of [`RegionStore`]s on one [`IoPool`].
#[derive(Clone, Debug)]
pub struct RegionStoreProvider {
    /// The world format of the files.
    pub format: WorldFormat,
    /// The IO threads.
    pub pool: IoPool,
    /// Settings of every store.
    pub settings: StoreSettings,
}

impl ChunkStoreProvider for RegionStoreProvider {
    fn create(&self, world: &WorldInfo, _: DimensionId) -> io::Result<Arc<dyn ChunkStore>> {
        Ok(Arc::new(RegionStore::new(
            world.dir.clone(),
            self.format,
            self.settings,
            self.pool.clone(),
        )))
    }
}

type StoragePair = (Arc<dyn ChunkStore>, Arc<dyn ChunkCodec>);

impl RegionStoreProvider {
    /// One inventory for file and codec selection. A decode error locks
    /// the same position in the raw store, even after eviction or unload.
    pub fn paired(
        &self,
        world: &WorldInfo,
        compression: Compression,
        level: i32,
        upgrades: Arc<Upgrades>,
    ) -> io::Result<StoragePair> {
        self.paired_with_writer(world, compression, level, upgrades, None)
    }

    /// Connect both built-in stores to the same recovery journal.
    pub fn paired_with_writer(
        &self,
        world: &WorldInfo,
        compression: Compression,
        level: i32,
        upgrades: Arc<Upgrades>,
        writer: Option<&crate::writer::FileWriter>,
    ) -> io::Result<StoragePair> {
        let routes = if self.format == WorldFormat::Hybrid {
            Routes::scan(&world.dir, true)?
        } else {
            Routes::default()
        };
        let mixed = self.format == WorldFormat::Hybrid && !routes.anvil.is_empty();
        let routes = mixed.then(|| Arc::new(routes));
        let mut store = RegionStore::with_routes(
            world.dir.clone(),
            self.format,
            self.settings,
            self.pool.clone(),
            routes.clone(),
        );
        if let Some(writer) = writer {
            store.staging =
                crate::journal::Staging::new(store.clone(), writer, &world.dir, &world.dimension)?;
        }
        let dir = world.dir.join("unreadable");
        let blocked = Arc::clone(&store.inner.blocked);
        let content = crate::content::WorldContent::for_dimension(world)?;
        let anvil = || {
            let mut codec = AnvilCodec::new(world, compression);
            codec.codec.content = content.clone();
            codec
        };
        let own = || {
            let mut codec = OwnCodec::new(world, level).with_upgrades(upgrades);
            codec.content = content.clone();
            codec
        };
        let codec: Arc<dyn ChunkCodec> = match (routes, self.format) {
            (Some(routes), _) => Arc::new(
                KeepUnreadable::new(
                    MixedCodec {
                        routes,
                        anvil: anvil(),
                        own: own(),
                    },
                    dir,
                )
                .guard(blocked),
            ),
            (None, WorldFormat::Anvil) => {
                Arc::new(KeepUnreadable::new(anvil(), dir).guard(blocked))
            }
            (None, WorldFormat::Hybrid) => Arc::new(KeepUnreadable::new(own(), dir).guard(blocked)),
        };
        Ok((Arc::new(store), codec))
    }
}

struct MixedCodec {
    routes: Arc<Routes>,
    anvil: AnvilCodec,
    own: OwnCodec,
}

impl MixedCodec {
    fn at(&self, pos: ChunkPos) -> io::Result<&dyn ChunkCodec> {
        self.routes.check(pos.region())?;
        Ok(
            match self.routes.format(pos.region(), WorldFormat::Hybrid) {
                WorldFormat::Anvil => &self.anvil,
                WorldFormat::Hybrid => &self.own,
            },
        )
    }
}

impl ChunkCodec for MixedCodec {
    fn decode(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        record: &[u8],
    ) -> io::Result<Decoded<ProtoChunk>> {
        self.at(pos)?.decode(pos, meta, record)
    }
    fn encode(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        self.at(chunk.pos)?.encode(chunk)
    }
    fn decode_entities(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        record: &[u8],
    ) -> io::Result<Decoded<Vec<Arc<[u8]>>>> {
        self.at(pos)?.decode_entities(pos, meta, record)
    }
    fn encode_entities(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        self.at(chunk.pos)?.encode_entities(chunk)
    }
    fn decode_poi(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        record: &[u8],
    ) -> io::Result<Decoded<Option<Arc<[u8]>>>> {
        self.at(pos)?.decode_poi(pos, meta, record)
    }
    fn encode_poi(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        self.at(chunk.pos)?.encode_poi(chunk)
    }
    fn chunks_per_job(&self) -> usize {
        self.anvil.chunks_per_job()
    }
}
