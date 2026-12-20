//! Value forms of the chat types: signatures, last-seen updates, filter masks, chat types.

use hybrid_data::names;
use hybrid_nbt::Tag;

use super::{compound, kind, typed};
use crate::chat::{
    ArgumentSignature, ChatSessionData, ChatTypeBound, FilterMask, LastSeenUpdate,
    MessageSignature, PackedSignature, SIGNATURE_BYTES,
};
use crate::codec::{Error, Result};
use crate::packets::play::clientbound::{CustomChatCompletions, Suggestion};
use crate::types::BitSet;
use crate::value::{Names, PacketValue, bytes_tag, get, tag_bytes};

/// A signature: a byte array of [`SIGNATURE_BYTES`] bytes.
impl PacketValue for MessageSignature {
    fn to_tag(&self, _: Names<'_>) -> Tag {
        bytes_tag(&self.0[..])
    }

    fn from_tag(tag: &Tag, _: Names<'_>) -> Result<Self> {
        let bytes: [u8; SIGNATURE_BYTES] = tag_bytes(tag)?
            .try_into()
            .map_err(|_| Error::Invalid("a signature has 256 bytes"))?;
        Ok(Self(Box::new(bytes)))
    }
}

/// A packed signature: the index into the last-seen cache as an int, or the signature itself.
impl PacketValue for PackedSignature {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        match self {
            Self::Id(id) => Tag::Int(*id),
            Self::Full(s) => s.to_tag(names),
        }
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        match tag {
            Tag::ByteArray(_) | Tag::List(_) => {
                MessageSignature::from_tag(tag, names).map(Self::Full)
            }
            _ => i32::from_tag(tag, names).map(Self::Id),
        }
    }
}

crate::value_struct!(LastSeenUpdate {
    offset,
    acknowledged,
    checksum
});
crate::value_struct!(ArgumentSignature { name, signature });
crate::value_struct!(ChatSessionData {
    session_id,
    expires_at,
    public_key,
    key_signature
});
crate::value_struct!(ChatTypeBound {
    chat_type = names::registry::CHAT_TYPE,
    name,
    target_name
});
crate::value_struct!(Suggestion { text, tooltip });
crate::value_packet!(CustomChatCompletions { action, entries });

/// `{type: pass_through | fully_filtered}`, or `{type: partially_filtered, mask}` with the
/// filtered characters as a bit set.
impl PacketValue for FilterMask {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        Tag::Compound(match self {
            Self::PassThrough => typed("pass_through"),
            Self::FullyFiltered => typed("fully_filtered"),
            Self::PartiallyFiltered(mask) => {
                typed("partially_filtered").with("mask", mask.to_tag(names))
            }
        })
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        match kind(c)? {
            "pass_through" => Ok(Self::PassThrough),
            "fully_filtered" => Ok(Self::FullyFiltered),
            "partially_filtered" => Ok(Self::PartiallyFiltered(get::<BitSet>(
                c,
                "mask",
                "missing field mask",
                names,
            )?)),
            _ => Err(Error::Invalid("filter mask type")),
        }
    }
}
