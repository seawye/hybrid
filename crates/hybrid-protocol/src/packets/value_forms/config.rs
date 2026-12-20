//! Value forms of the handshake and configuration types and of the packets both configuration
//! and play send.

use hybrid_nbt::{Compound, List, Tag};

use super::compound;
use crate::codec::{Error, Result};
use crate::packets::common::{
    ClientInfo, RegistryTags, ReportDetail, ServerLink, ServerLinkLabel, TagEntries,
};
use crate::packets::configuration::clientbound::RegistryEntry;
use crate::packets::handshake::Intent;
use crate::packets::play::clientbound::ServerData;
use crate::text::Component;
use crate::types::{Identifier, KnownPack, StringPair, VarIntList};
use crate::value::{
    Names, PacketValue, get, put, registry_from_tag, registry_to_tag, variant_of, variant_tag,
};

crate::value_enum!(Intent {
    Status,
    Login,
    Transfer
});
crate::value_struct!(ClientInfo {
    language,
    view_distance,
    chat_visibility,
    chat_colors,
    model_customisation,
    main_hand,
    text_filtering,
    allows_listing,
    particle_status
});
crate::value_struct!(KnownPack {
    namespace,
    id,
    version
});
crate::value_struct!(RegistryEntry { id, data });
crate::value_struct!(ReportDetail { key, value });
crate::value_struct!(StringPair { key, value });
crate::value_packet!(ServerData { motd, icon });

/// The tags of one registry: `{registry, tags: [{name, entries: [entry names]}]}`; an entry the
/// registry does not name stays its id.
impl PacketValue for RegistryTags {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let registry = self.registry.as_str();
        let tags = self.tags.iter().map(|t| {
            let entries = t
                .entries
                .0
                .iter()
                .map(|&id| registry_to_tag(registry, i64::from(id), names));
            Tag::Compound(
                Compound::new()
                    .with("name", t.name.to_tag(names))
                    .with("entries", List(entries.collect())),
            )
        });
        Tag::Compound(
            Compound::new()
                .with("registry", registry)
                .with("tags", List(tags.collect())),
        )
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        let registry: Identifier = get(c, "registry", "missing field registry", names)?;
        let Some(Tag::List(list)) = c.get("tags") else {
            return Err(Error::Invalid("missing field tags"));
        };
        let mut tags = Vec::with_capacity(list.0.len());
        for t in &list.0 {
            let t = compound(t)?;
            let entries = match t.get("entries") {
                Some(Tag::List(l)) => {
                    l.0.iter()
                        .map(|e| {
                            let id = registry_from_tag(registry.as_str(), e, names)?;
                            i32::try_from(id).map_err(|_| Error::Invalid("tag entry id"))
                        })
                        .collect::<Result<Vec<_>>>()?
                }
                Some(other) => Vec::<i32>::from_tag(other, names)?,
                None => return Err(Error::Invalid("missing field entries")),
            };
            tags.push(TagEntries {
                name: get(t, "name", "missing field name", names)?,
                entries: VarIntList(entries),
            });
        }
        Ok(Self { registry, tags })
    }
}

/// `ServerLinks.KnownLinkType` in id order.
const KNOWN_LINKS: &[&str] = &[
    "BugReport",
    "CommunityGuidelines",
    "Support",
    "Status",
    "Feedback",
    "Community",
    "Website",
    "Forums",
    "News",
    "Announcements",
];

/// `{known: bug_report, url}` for a known link type, `{label: text, url}` for custom text.
impl PacketValue for ServerLink {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let mut c = Compound::new();
        match &self.label {
            ServerLinkLabel::Known(id) => c.insert("known", variant_tag(KNOWN_LINKS, *id)),
            ServerLinkLabel::Custom(text) => c.insert("label", text.to_tag(names)),
        }
        put(&mut c, "url", &self.url, names);
        Tag::Compound(c)
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        let label = match (c.get("known"), c.get("label")) {
            (Some(known), _) => {
                let id = variant_of(known, KNOWN_LINKS)
                    .and_then(|i| i32::try_from(i).ok())
                    .ok_or(Error::Invalid("server link type"))?;
                ServerLinkLabel::Known(id)
            }
            (None, Some(text)) => {
                ServerLinkLabel::Custom(Box::new(Component::from_tag(text, names)?))
            }
            (None, None) => return Err(Error::Invalid("missing field known or label")),
        };
        Ok(Self {
            label,
            url: get(c, "url", "missing field url", names)?,
        })
    }
}
