use crate::item::{EquipmentSlot, ItemStack};
use hybrid_protocol::codec::{Encode, write_varint};
use std::cell::RefCell;
thread_local! {
    /// The start of each item while [`all_items`] encodes on this thread.
    pub(crate) static STARTS: RefCell<Option<Vec<u32>>> = const { RefCell::new(None) };
}

/// Notes the start of an item at the end of `out` while [`all_items`] collects them.
#[inline]
pub(crate) fn mark_item(out: &[u8]) {
    STARTS.with_borrow_mut(|starts| {
        if let Some(starts) = starts {
            starts.push(u32::try_from(out.len()).unwrap_or(u32::MAX));
        }
    });
}

/// Appends one data item.
pub fn item(out: &mut Vec<u8>, id: u8, serializer: i32, value: impl FnOnce(&mut Vec<u8>)) {
    #[cfg(test)]
    crate::player::encode::layout_tests::record(id, serializer);
    mark_item(out);
    out.push(id);
    write_varint(out, serializer);
    value(out);
}

/// Entity data serializer ids (`EntityDataSerializers` registration order of 26.3).
#[allow(
    dead_code,
    reason = "the full serializer table of the protocol; not every id is written yet"
)]
pub(crate) mod serializer {
    pub const BYTE: i32 = 0;
    pub const INT: i32 = 1;
    pub const LONG: i32 = 2;
    pub const FLOAT: i32 = 3;
    pub const STRING: i32 = 4;
    pub const COMPONENT: i32 = 5;
    pub const OPTIONAL_COMPONENT: i32 = 6;
    pub const ITEM_STACK: i32 = 7;
    pub const BOOLEAN: i32 = 8;
    pub const ROTATIONS: i32 = 9;
    pub const BLOCK_POS: i32 = 10;
    pub const OPTIONAL_BLOCK_POS: i32 = 11;
    pub const DIRECTION: i32 = 12;
    pub const OPTIONAL_LIVING_ENTITY_REFERENCE: i32 = 13;
    pub const BLOCK_STATE: i32 = 14;
    pub const OPTIONAL_BLOCK_STATE: i32 = 15;
    pub const PARTICLE: i32 = 16;
    pub const PARTICLES: i32 = 17;
    pub const VILLAGER_DATA: i32 = 18;
    pub const OPTIONAL_UNSIGNED_INT: i32 = 19;
    pub const POSE: i32 = 20;
    pub const CAT_VARIANT: i32 = 21;
    pub const CAT_SOUND_VARIANT: i32 = 22;
    pub const COW_VARIANT: i32 = 23;
    pub const COW_SOUND_VARIANT: i32 = 24;
    pub const WOLF_VARIANT: i32 = 25;
    pub const WOLF_SOUND_VARIANT: i32 = 26;
    pub const FROG_VARIANT: i32 = 27;
    pub const PIG_VARIANT: i32 = 28;
    pub const PIG_SOUND_VARIANT: i32 = 29;
    pub const CHICKEN_VARIANT: i32 = 30;
    pub const CHICKEN_SOUND_VARIANT: i32 = 31;
    pub const ZOMBIE_NAUTILUS_VARIANT: i32 = 32;
    pub const OPTIONAL_GLOBAL_POS: i32 = 33;
    pub const PAINTING_VARIANT: i32 = 34;
    pub const SNIFFER_STATE: i32 = 35;
    pub const ARMADILLO_STATE: i32 = 36;
    pub const COPPER_GOLEM_STATE: i32 = 37;
    pub const WEATHERING_COPPER_STATE: i32 = 38;
    pub const VECTOR3: i32 = 39;
    pub const QUATERNION: i32 = 40;
    pub const RESOLVABLE_PROFILE: i32 = 41;
    pub const HUMANOID_ARM: i32 = 42;
    pub const DYE_COLOR: i32 = 43;
}

/// Writes synched data items of a mob kind: every value (`all`, updates) or only those that
/// differ from their defaults (pairing).
#[derive(Debug)]
pub struct DataWriter<'a> {
    pub(crate) out: &'a mut Vec<u8>,
    pub(crate) all: bool,
    /// The entity is a player NPC that clients see as a player ([`crate::npc`]).
    pub(crate) as_player: bool,
}

impl<'a> DataWriter<'a> {
    /// Whether the entity is a player NPC that clients see as a player.
    pub fn as_player(&self) -> bool {
        self.as_player
    }

    /// The buffer and whether every value is written (encoders of their own).
    pub fn parts(&mut self) -> (&mut Vec<u8>, bool) {
        (self.out, self.all)
    }

    /// A writer appending to `out` (`all`: every value, else only non-default ones).
    pub fn new(out: &'a mut Vec<u8>, all: bool) -> DataWriter<'a> {
        DataWriter {
            out,
            all,
            as_player: false,
        }
    }

    /// A writer of every value into `out` (tests of the kind encoders).
    #[cfg(test)]
    pub fn all_for_test(out: &'a mut Vec<u8>) -> DataWriter<'a> {
        DataWriter {
            out,
            all: true,
            as_player: false,
        }
    }

    /// An item with a custom encoding; `is_default` skips it when pairing.
    pub fn raw(
        &mut self,
        id: u8,
        serializer: i32,
        is_default: bool,
        value: impl FnOnce(&mut Vec<u8>),
    ) {
        if self.all || !is_default {
            item(self.out, id, serializer, value);
        }
    }

    pub fn byte(&mut self, id: u8, v: u8, default: u8) {
        self.raw(id, serializer::BYTE, v == default, |o| o.push(v));
    }

    pub fn boolean(&mut self, id: u8, v: bool, default: bool) {
        self.raw(id, serializer::BOOLEAN, v == default, |o| {
            o.push(u8::from(v));
        });
    }

    /// An `INT` (var int) item.
    pub fn int(&mut self, id: u8, v: i32, default: i32) {
        self.varint(id, serializer::INT, v, default);
    }

    /// A var int item of any serializer (registry holders, enums, `INT`).
    pub fn varint(&mut self, id: u8, serializer: i32, v: i32, default: i32) {
        self.raw(id, serializer, v == default, |o| write_varint(o, v));
    }

    pub fn float(&mut self, id: u8, v: f32, default: f32) {
        #[allow(
            clippy::float_cmp,
            reason = "an exact default check, like Vanilla's `equals`"
        )]
        let is_default = v == default;
        self.raw(id, serializer::FLOAT, is_default, |o| {
            o.extend_from_slice(&v.to_be_bytes());
        });
    }

    /// An `ITEM_STACK` item.
    pub fn stack(&mut self, id: u8, v: &ItemStack) {
        self.raw(id, serializer::ITEM_STACK, v.is_empty(), |o| v.encode(o));
    }

    /// An `OPTIONAL_BLOCK_POS` item.
    pub fn optional_block_pos(&mut self, id: u8, v: Option<hybrid_base::BlockPos>) {
        self.raw(id, serializer::OPTIONAL_BLOCK_POS, v.is_none(), |o| {
            o.push(u8::from(v.is_some()));
            if let Some(p) = v {
                o.extend_from_slice(&p.as_long().to_be_bytes());
            }
        });
    }

    /// An `OPTIONAL_LIVING_ENTITY_REFERENCE` item (a UUID).
    pub fn optional_uuid(&mut self, id: u8, v: Option<u128>) {
        self.raw(
            id,
            serializer::OPTIONAL_LIVING_ENTITY_REFERENCE,
            v.is_none(),
            |o| {
                o.push(u8::from(v.is_some()));
                if let Some(u) = v {
                    o.extend_from_slice(&u.to_be_bytes());
                }
            },
        );
    }
}

/// The equipment slots of a player in Vanilla order.
pub const EQUIPMENT_SLOTS: [EquipmentSlot; 6] = [
    EquipmentSlot::MainHand,
    EquipmentSlot::OffHand,
    EquipmentSlot::Feet,
    EquipmentSlot::Legs,
    EquipmentSlot::Chest,
    EquipmentSlot::Head,
];
