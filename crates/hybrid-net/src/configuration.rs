//! Pre-encoded data of the configuration phase. Registries, feature flags and known packs are
//! immutable during a server run, so they are encoded once and shared by every connection; the
//! tags are encoded again when `/reload` changes them.

use hybrid_datapack::LoadedPacks;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::frame::encode_body;
use hybrid_protocol::packets::common::{RegistryTags, TagEntries};
use hybrid_protocol::packets::configuration::clientbound::{
    RegistryData, RegistryEntry, SelectKnownPacks, UpdateEnabledFeatures, UpdateTags,
};
use hybrid_protocol::types::{Identifier, KnownPack, RawNbt, VarIntList};
use std::sync::Arc;

/// Everything the configuration phase sends besides per-connection packets.
#[derive(Debug, Clone)]
pub struct ConfigurationData {
    sync: Option<(
        hybrid_protocol::packets::configuration::serverbound::CustomPayload,
        Arc<SharedPacket>,
    )>,
    pub(crate) offered_packs: Vec<KnownPack>,
    pub(crate) features: Arc<SharedPacket>,
    pub(crate) select_known_packs: Arc<SharedPacket>,
    /// Registry data without entry contents, for clients that have the offered packs.
    pub(crate) registries_known: Vec<Arc<SharedPacket>>,
    /// Registry data with entry contents.
    pub(crate) registries_full: Vec<Arc<SharedPacket>>,
    pub(crate) tags: Arc<SharedPacket>,
}

impl ConfigurationData {
    /// Encodes the configuration data from already built packets.
    pub fn new(
        offered_packs: Vec<KnownPack>,
        features: Vec<Identifier>,
        registries_known: &[RegistryData],
        registries_full: &[RegistryData],
        tags: &UpdateTags,
    ) -> Self {
        let shared = |body: Vec<u8>| Arc::new(SharedPacket::new(body));
        Self {
            sync: None,
            select_known_packs: shared(encode_body(&SelectKnownPacks {
                packs: offered_packs.clone(),
            })),
            offered_packs,
            features: shared(encode_body(&UpdateEnabledFeatures { features })),
            registries_known: registries_known
                .iter()
                .map(|r| shared(encode_body(r)))
                .collect(),
            registries_full: registries_full
                .iter()
                .map(|r| shared(encode_body(r)))
                .collect(),
            tags: shared(encode_body(tags)),
        }
    }

    /// Offer a single snapshot to clients requesting this exact Hybrid registry.
    /// Replaces any previous snapshot. Vanilla registry packets stay unchanged.
    pub fn with_content_registry(
        mut self,
        registry: &hybrid_data::content::ContentRegistry,
    ) -> hybrid_protocol::Result<Self> {
        use hybrid_protocol::registry_sync;
        let request = registry_sync::request(registry.base())?;
        let packet = registry_sync::response(registry)?;
        self.sync = Some((request, Arc::new(SharedPacket::new(encode_body(&packet)))));
        Ok(self)
    }

    pub(crate) fn registry_response(
        &self,
        request: &hybrid_protocol::packets::configuration::serverbound::CustomPayload,
    ) -> Option<&Arc<SharedPacket>> {
        let (expected, packet) = self.sync.as_ref()?;
        (request == expected).then_some(packet)
    }

    /// The same data with other tags (`/reload`).
    #[must_use]
    pub fn with_tags(&self, tags: &UpdateTags) -> Self {
        Self {
            tags: Arc::new(SharedPacket::new(encode_body(tags))),
            ..self.clone()
        }
    }

    /// Builds the data from loaded data packs: every synchronised registry in Vanilla's order
    /// and the tags of all registries the client knows. The known packs among the loaded packs
    /// are offered (`select_known_packs`); clients that have them all get the entries of those
    /// packs without contents (`RegistrySynchronization.packRegistries`).
    pub fn from_packs(packs: &LoadedPacks, features: &[&str]) -> Self {
        Self::from_packs_with(packs, features, &[])
    }

    /// [`from_packs`](Self::from_packs) with server-defined entries appended to their
    /// registries after the packs' entries, always with their contents (no client knows them):
    /// `(registry, id, contents)`. An id the packs already have is not added again.
    pub fn from_packs_with(
        packs: &LoadedPacks,
        features: &[&str],
        extra: &[(&str, &str, &serde_json::Value)],
    ) -> Self {
        use hybrid_data::dynamic_registries::SYNCHRONIZED;
        let mut known = Vec::new();
        let mut full = Vec::new();
        for &name in &SYNCHRONIZED {
            let registry = Identifier::vanilla(name.trim_start_matches("minecraft:"));
            let entries = packs
                .registry(name)
                .map(hybrid_datapack::DynamicRegistry::entries)
                .unwrap_or_default();
            let mut known_entries = Vec::with_capacity(entries.len());
            let mut full_entries = Vec::with_capacity(entries.len());
            for e in entries {
                let Ok(id) = Identifier::new(&e.id) else {
                    continue;
                };
                let data = serde_json::from_str::<serde_json::Value>(e.json.get())
                    .ok()
                    .map(|v| {
                        let mut bytes = Vec::new();
                        // Registry contents come from our own packs; a string too long for NBT
                        // degrades to an empty compound.
                        if hybrid_nbt::write::write_network(
                            &hybrid_nbt::json::to_nbt(&v),
                            &mut bytes,
                        )
                        .is_err()
                        {
                            bytes = vec![10, 0];
                        }
                        RawNbt(bytes)
                    });
                known_entries.push(RegistryEntry {
                    id: id.clone(),
                    data: if e.known { None } else { data.clone() },
                });
                full_entries.push(RegistryEntry { id, data });
            }
            for &(_, id, contents) in extra.iter().filter(|e| e.0 == name) {
                let Ok(id) = Identifier::new(id) else {
                    continue;
                };
                if full_entries.iter().any(|e| e.id == id) {
                    continue;
                }
                let mut bytes = Vec::new();
                if hybrid_nbt::write::write_network(&hybrid_nbt::json::to_nbt(contents), &mut bytes)
                    .is_err()
                {
                    bytes = vec![10, 0];
                }
                let data = Some(RawNbt(bytes));
                known_entries.push(RegistryEntry {
                    id: id.clone(),
                    data: data.clone(),
                });
                full_entries.push(RegistryEntry { id, data });
            }
            known.push(RegistryData {
                registry: registry.clone(),
                entries: known_entries,
            });
            full.push(RegistryData {
                registry,
                entries: full_entries,
            });
        }

        let offered = packs
            .known_packs()
            .into_iter()
            .map(|id| KnownPack {
                namespace: "minecraft".into(),
                id: id.into(),
                version: hybrid_protocol::VERSION_ID.into(),
            })
            .collect();
        let features = features
            .iter()
            .filter_map(|f| Identifier::new(f).ok())
            .collect();
        Self::new(
            offered,
            features,
            &known,
            &full,
            &UpdateTags {
                registries: network_tags(packs),
            },
        )
    }
}

/// The tags of every registry the client knows (`TagNetworkSerialization.serializeTagsToNetwork`),
/// for `update_tags` in configuration and play.
pub fn network_tags(packs: &LoadedPacks) -> Vec<RegistryTags> {
    use hybrid_data::dynamic_registries::{SYNCHRONIZED, WORLD};
    let mut tags = Vec::new();
    for registry in packs.tagged_registries() {
        let networked = SYNCHRONIZED.contains(&registry) || !WORLD.contains(&registry);
        let (true, Ok(registry_id), Some(registry_tags)) =
            (networked, Identifier::new(registry), packs.tags(registry))
        else {
            continue;
        };
        let entries: Vec<TagEntries> = registry_tags
            .keys()
            .filter_map(|tag| {
                let ids = packs.tag_ids(registry, tag).ok()?;
                Some(TagEntries {
                    name: Identifier::new(tag).ok()?,
                    entries: VarIntList(
                        ids.into_iter()
                            .filter_map(|i| i32::try_from(i).ok())
                            .collect(),
                    ),
                })
            })
            .collect();
        tags.push(RegistryTags {
            registry: registry_id,
            tags: entries,
        });
    }
    tags
}

#[cfg(test)]
mod sync_tests {
    use super::*;
    use hybrid_data::content::ContentRegistry;
    use hybrid_data::registry::{BLOCK, ITEM};
    use hybrid_protocol::registry_sync::request;

    #[test]
    fn server_requires_explicit_snapshot_and_exact_request() {
        let tags = UpdateTags { registries: vec![] };
        let data = ConfigurationData::new(vec![], vec![], &[], &[], &tags);
        let mut query = request(&BLOCK).unwrap();
        assert!(data.registry_response(&query).is_none());
        let registry = ContentRegistry::restore(&BLOCK, ["mod:ore"]).unwrap();
        let enabled = data
            .with_content_registry(&registry)
            .unwrap()
            .with_tags(&tags);
        assert!(enabled.registry_response(&query).is_some());
        assert!(
            enabled
                .registry_response(&request(&ITEM).unwrap())
                .is_none()
        );
        query.data.0.push(1);
        assert!(enabled.registry_response(&query).is_none());
    }
}
