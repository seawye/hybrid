//! Play packets of block interaction, inventories and items.

/// Implements [`Packet`](crate::Packet) for a struct with hand-written codecs.
macro_rules! manual_packet {
    ($ty:ident, $dir:ident, $module:ident, $id:ident, $name:literal, $bucket:ident) => {
        impl crate::Packet for $ty {
            const ID: i32 = crate::ids::play::$module::$id;
            const NAME: &'static str = $name;
            const STATE: crate::State = crate::State::Play;
            const DIRECTION: crate::Direction = crate::Direction::$dir;
            const COST: u16 = 1;
            const BUCKET: crate::Bucket = crate::Bucket::$bucket;
        }
    };
}

/// Serverbound packets.
pub mod serverbound {
    use crate::Packet;
    use crate::codec::{Decode, Encode, Reader, Result, write_len, write_varint};
    use crate::item::ItemStack;
    use crate::types::BlockPos;

    /// `InteractionHand`; unknown ids decode as the main hand (`OutOfBoundsStrategy.ZERO`).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub enum Hand {
        #[default]
        MainHand,
        OffHand,
    }

    impl Encode for Hand {
        fn encode(&self, out: &mut Vec<u8>) {
            write_varint(out, i32::from(*self == Hand::OffHand));
        }
    }

    impl Decode for Hand {
        fn decode(r: &mut Reader<'_>) -> Result<Self> {
            Ok(if r.varint()? == 1 {
                Hand::OffHand
            } else {
                Hand::MainHand
            })
        }
    }

    crate::varint_enum! {
        /// Action of `player_action` (`ServerboundPlayerActionPacket.Action`).
        pub enum DigAction {
            StartDestroyBlock,
            ChangeDestroyDirection,
            AbortDestroyBlock,
            StopDestroyBlock,
            DropAllItems,
            DropItem,
            ReleaseUseItem,
            CancelUseItem,
            SwapItemWithOffhand,
            Stab,
        }
    }

    /// `player_action`: digging, dropping and hand actions. `direction` is the raw byte; the
    /// handler maps it like `Direction.from3DDataValue`.
    #[derive(Debug, Clone, PartialEq, Eq, Packet)]
    #[packet(state = Play, dir = Serverbound, name = "player_action", bucket = "interact")]
    pub struct PlayerActionPacket {
        pub action: DigAction,
        pub pos: BlockPos,
        pub direction: u8,
        #[field(varint)]
        pub sequence: i32,
    }

    /// `use_item_on`: a click on a block. `face` is the raw `Direction` id (wrapped by the
    /// handler); the cursor is relative to the block and checked by the handler.
    #[derive(Debug, Clone, PartialEq, Packet)]
    #[packet(state = Play, dir = Serverbound, name = "use_item_on", bucket = "interact")]
    pub struct UseItemOn {
        pub hand: Hand,
        pub pos: BlockPos,
        #[field(varint)]
        pub face: i32,
        pub cursor_x: f32,
        pub cursor_y: f32,
        pub cursor_z: f32,
        pub inside: bool,
        pub world_border_hit: bool,
        #[field(varint)]
        pub sequence: i32,
    }

    /// `use_item`: a click into the air.
    #[derive(Debug, Clone, PartialEq, Packet)]
    #[packet(state = Play, dir = Serverbound, name = "use_item", bucket = "interact")]
    pub struct UseItem {
        pub hand: Hand,
        #[field(varint)]
        pub sequence: i32,
        pub y_rot: f32,
        pub x_rot: f32,
    }

    /// `set_carried_item`: the selected hotbar slot.
    #[derive(Debug, Clone, PartialEq, Eq, Packet)]
    #[packet(state = Play, dir = Serverbound, name = "set_carried_item", bucket = "inventory")]
    pub struct SetCarriedItem {
        pub slot: i16,
    }

    /// `punch`: the player swung its main hand at nothing.
    #[derive(Debug, Clone, PartialEq, Eq, Packet)]
    #[packet(state = Play, dir = Serverbound, name = "punch", bucket = "interact")]
    pub struct Punch;

    /// `pick_item_from_block`: middle click on a block.
    #[derive(Debug, Clone, PartialEq, Eq, Packet)]
    #[packet(state = Play, dir = Serverbound, name = "pick_item_from_block", bucket = "inventory")]
    pub struct PickItemFromBlock {
        pub pos: BlockPos,
        pub include_data: bool,
    }

    /// `container_close`.
    #[derive(Debug, Clone, PartialEq, Eq, Packet)]
    #[packet(state = Play, dir = Serverbound, name = "container_close", bucket = "inventory")]
    pub struct ContainerClose {
        #[field(varint)]
        pub container_id: i32,
    }

    /// `container_button_click`: a button of a menu (enchanting options, stonecutter and loom
    /// entries, lectern pages).
    #[derive(Debug, Clone, PartialEq, Eq, Packet)]
    #[packet(state = Play, dir = Serverbound, name = "container_button_click", bucket = "inventory")]
    pub struct ContainerButtonClick {
        #[field(varint)]
        pub container_id: i32,
        #[field(varint)]
        pub button_id: i32,
    }

    /// `container_slot_state_changed`: a crafter slot was enabled or disabled.
    #[derive(Debug, Clone, PartialEq, Eq, Packet)]
    #[packet(
        state = Play,
        dir = Serverbound,
        name = "container_slot_state_changed",
        bucket = "inventory"
    )]
    pub struct ContainerSlotStateChanged {
        #[field(varint)]
        pub slot_id: i32,
        #[field(varint)]
        pub container_id: i32,
        pub new_state: bool,
    }

    /// `sign_update`: the four lines of one side of a sign. `front` is `SignTextSlot` (0 back,
    /// 1 front).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SignUpdate {
        pub pos: BlockPos,
        pub lines: [String; 4],
        pub front: bool,
    }

    impl Encode for SignUpdate {
        fn encode(&self, out: &mut Vec<u8>) {
            self.pos.encode(out);
            for line in &self.lines {
                line.encode(out);
            }
            write_varint(out, i32::from(self.front));
        }
    }

    impl Decode for SignUpdate {
        fn decode(r: &mut Reader<'_>) -> Result<Self> {
            let pos = BlockPos::decode(r)?;
            let mut lines: [String; 4] = Default::default();
            for line in &mut lines {
                r.string(384)?.clone_into(line);
            }
            // `ByteBufCodecs.idMapper`: unknown ids are the first value (back).
            let front = r.varint()? == 1;
            Ok(SignUpdate { pos, lines, front })
        }
    }

    manual_packet!(
        SignUpdate,
        Serverbound,
        serverbound,
        SIGN_UPDATE,
        "sign_update",
        Interact
    );

    /// `set_beacon`: the powers picked in the beacon menu (`mob_effect` registry ids).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SetBeacon {
        pub primary: Option<i32>,
        pub secondary: Option<i32>,
    }

    impl Encode for SetBeacon {
        fn encode(&self, out: &mut Vec<u8>) {
            for effect in [self.primary, self.secondary] {
                match effect {
                    Some(id) => {
                        out.push(1);
                        write_varint(out, id);
                    }
                    None => out.push(0),
                }
            }
        }
    }

    impl Decode for SetBeacon {
        fn decode(r: &mut Reader<'_>) -> Result<Self> {
            let effect = |r: &mut Reader<'_>| -> Result<Option<i32>> {
                Ok(if bool::decode(r)? {
                    Some(r.varint()?)
                } else {
                    None
                })
            };
            let primary = effect(r)?;
            let secondary = effect(r)?;
            Ok(SetBeacon { primary, secondary })
        }
    }

    manual_packet!(
        SetBeacon,
        Serverbound,
        serverbound,
        SET_BEACON,
        "set_beacon",
        Inventory
    );

    /// `select_trade`: the offer picked in the merchant menu.
    #[derive(Debug, Clone, PartialEq, Eq, Packet)]
    #[packet(state = Play, dir = Serverbound, name = "select_trade", bucket = "inventory")]
    pub struct SelectTrade {
        #[field(varint)]
        pub item: i32,
    }

    /// `rename_item`: the anvil's name field.
    #[derive(Debug, Clone, PartialEq, Eq, Packet)]
    #[packet(state = Play, dir = Serverbound, name = "rename_item", bucket = "inventory")]
    pub struct RenameItem {
        #[field(max_len = 32767)]
        pub name: String,
    }

    /// `place_recipe`: a recipe clicked in the recipe book.
    #[derive(Debug, Clone, PartialEq, Eq, Packet)]
    #[packet(state = Play, dir = Serverbound, name = "place_recipe", bucket = "inventory")]
    pub struct PlaceRecipe {
        #[field(varint)]
        pub container_id: i32,
        /// `RecipeDisplayId`.
        #[field(varint)]
        pub recipe: i32,
        pub use_max_items: bool,
    }

    /// `recipe_book_seen_recipe`.
    #[derive(Debug, Clone, PartialEq, Eq, Packet)]
    #[packet(state = Play, dir = Serverbound, name = "recipe_book_seen_recipe", bucket = "inventory")]
    pub struct RecipeBookSeenRecipe {
        #[field(varint)]
        pub recipe: i32,
    }

    /// `recipe_book_change_settings`.
    #[derive(Debug, Clone, PartialEq, Eq, Packet)]
    #[packet(
        state = Play,
        dir = Serverbound,
        name = "recipe_book_change_settings",
        bucket = "inventory"
    )]
    pub struct RecipeBookChangeSettings {
        /// `RecipeBookType` id: 0 crafting, 1 furnace, 2 blast furnace, 3 smoker.
        #[field(varint)]
        pub book_type: i32,
        pub open: bool,
        pub filtering: bool,
    }

    /// `set_creative_mode_slot`: a stack from the creative inventory. The stack is decoded with
    /// the untrusted codec and every component value is validated
    /// ([`ItemStack::decode_untrusted`]) against the installed registries.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SetCreativeModeSlot {
        pub slot: i16,
        pub item: ItemStack,
    }

    impl Encode for SetCreativeModeSlot {
        fn encode(&self, out: &mut Vec<u8>) {
            self.slot.encode(out);
            self.item.encode_untrusted(out);
        }
    }

    impl Decode for SetCreativeModeSlot {
        fn decode(r: &mut Reader<'_>) -> Result<Self> {
            let slot = r.i16()?;
            let item = ItemStack::decode_untrusted(r, &crate::item::InstalledRegistries)?;
            Ok(SetCreativeModeSlot { slot, item })
        }
    }

    manual_packet!(
        SetCreativeModeSlot,
        Serverbound,
        serverbound,
        SET_CREATIVE_MODE_SLOT,
        "set_creative_mode_slot",
        Inventory
    );

    /// `ContainerInput`; unknown ids decode as `Pickup` (`OutOfBoundsStrategy.ZERO`).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum ContainerInput {
        Pickup,
        QuickMove,
        Swap,
        Clone,
        Throw,
        QuickCraft,
        PickupAll,
    }

    impl ContainerInput {
        const ALL: [ContainerInput; 7] = [
            ContainerInput::Pickup,
            ContainerInput::QuickMove,
            ContainerInput::Swap,
            ContainerInput::Clone,
            ContainerInput::Throw,
            ContainerInput::QuickCraft,
            ContainerInput::PickupAll,
        ];

        fn id(self) -> i32 {
            Self::ALL
                .iter()
                .position(|c| *c == self)
                .and_then(|i| i32::try_from(i).ok())
                .unwrap_or(0)
        }
    }

    /// The client's view of a stack (`HashedStack`): item, count and component hashes.
    #[derive(Debug, Clone, PartialEq, Eq, Default)]
    pub struct HashedStack {
        /// `None` for the empty stack.
        pub item: Option<HashedItem>,
    }

    /// A non-empty `HashedStack`.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct HashedItem {
        pub item: i32,
        pub count: i32,
        /// Added components with their hash.
        pub added: Vec<(i32, i32)>,
        pub removed: Vec<i32>,
    }

    /// Most component entries of a hashed stack (`HashedPatchMap`).
    const MAX_HASHED_COMPONENTS: usize = 256;

    impl Encode for HashedStack {
        fn encode(&self, out: &mut Vec<u8>) {
            match &self.item {
                None => out.push(0),
                Some(h) => {
                    out.push(1);
                    write_varint(out, h.item);
                    write_varint(out, h.count);
                    write_len(out, h.added.len());
                    for (t, hash) in &h.added {
                        write_varint(out, *t);
                        hash.encode(out);
                    }
                    write_len(out, h.removed.len());
                    for t in &h.removed {
                        write_varint(out, *t);
                    }
                }
            }
        }
    }

    impl Decode for HashedStack {
        fn decode(r: &mut Reader<'_>) -> Result<Self> {
            if !bool::decode(r)? {
                return Ok(HashedStack::default());
            }
            let item = r.varint()?;
            let count = r.varint()?;
            let n = r.len_prefix("hashed components", MAX_HASHED_COMPONENTS, 5)?;
            let mut added = Vec::with_capacity(n);
            for _ in 0..n {
                added.push((r.varint()?, r.i32()?));
            }
            let n = r.len_prefix("removed hashed components", MAX_HASHED_COMPONENTS, 1)?;
            let mut removed = Vec::with_capacity(n);
            for _ in 0..n {
                removed.push(r.varint()?);
            }
            Ok(HashedStack {
                item: Some(HashedItem {
                    item,
                    count,
                    added,
                    removed,
                }),
            })
        }
    }

    /// `container_click`.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ContainerClick {
        pub container_id: i32,
        pub state_id: i32,
        pub slot: i16,
        pub button: i8,
        pub input: ContainerInput,
        /// The client's predicted changes (at most 128).
        pub changed: Vec<(i16, HashedStack)>,
        pub carried: HashedStack,
    }

    /// Most changed slots of one click (`ServerboundContainerClickPacket.MAX_SLOT_COUNT`).
    const MAX_CHANGED_SLOTS: usize = 128;

    impl Encode for ContainerClick {
        fn encode(&self, out: &mut Vec<u8>) {
            write_varint(out, self.container_id);
            write_varint(out, self.state_id);
            self.slot.encode(out);
            self.button.encode(out);
            write_varint(out, self.input.id());
            write_len(out, self.changed.len());
            for (slot, stack) in &self.changed {
                slot.encode(out);
                stack.encode(out);
            }
            self.carried.encode(out);
        }
    }

    impl Decode for ContainerClick {
        fn decode(r: &mut Reader<'_>) -> Result<Self> {
            let container_id = r.varint()?;
            let state_id = r.varint()?;
            let slot = r.i16()?;
            let button = r.i8()?;
            let input = usize::try_from(r.varint()?)
                .ok()
                .and_then(|i| ContainerInput::ALL.get(i).copied())
                .unwrap_or(ContainerInput::Pickup);
            let n = r.len_prefix("changed slots", MAX_CHANGED_SLOTS, 3)?;
            let mut changed: Vec<(i16, HashedStack)> = Vec::with_capacity(n);
            for _ in 0..n {
                let slot = r.i16()?;
                let stack = HashedStack::decode(r)?;
                // A map: a later entry replaces an earlier one.
                changed.retain(|(s, _)| *s != slot);
                changed.push((slot, stack));
            }
            let carried = HashedStack::decode(r)?;
            Ok(ContainerClick {
                container_id,
                state_id,
                slot,
                button,
                input,
                changed,
                carried,
            })
        }
    }

    manual_packet!(
        ContainerClick,
        Serverbound,
        serverbound,
        CONTAINER_CLICK,
        "container_click",
        Inventory
    );

    /// `edit_book`: the pages of the writable book in a hotbar slot (or 40, the offhand),
    /// signed with `title` when present.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct EditBook {
        #[allow(missing_docs, reason = "the inventory slot, named by the field")]
        pub slot: i32,
        /// At most 100 pages of at most 1024 characters.
        pub pages: Vec<String>,
        /// At most 32 characters.
        pub title: Option<String>,
    }

    impl Encode for EditBook {
        fn encode(&self, out: &mut Vec<u8>) {
            write_varint(out, self.slot);
            write_len(out, self.pages.len());
            for page in &self.pages {
                page.encode(out);
            }
            self.title.encode(out);
        }
    }

    impl Decode for EditBook {
        fn decode(r: &mut Reader<'_>) -> Result<Self> {
            let slot = r.varint()?;
            let n = r.len_prefix("book pages", 100, 1)?;
            let mut pages = Vec::with_capacity(n);
            for _ in 0..n {
                pages.push(r.string(1024)?.to_owned());
            }
            let title = if bool::decode(r)? {
                Some(r.string(32)?.to_owned())
            } else {
                None
            };
            Ok(EditBook { slot, pages, title })
        }
    }

    manual_packet!(
        EditBook,
        Serverbound,
        serverbound,
        EDIT_BOOK,
        "edit_book",
        Inventory
    );

    /// `bundle_item_selected`: the item of the bundle in menu slot `slot_id` the client
    /// selected (`-1` for none).
    #[derive(Debug, Clone, PartialEq, Eq, Packet)]
    #[packet(state = Play, dir = Serverbound, name = "bundle_item_selected", bucket = "inventory")]
    pub struct SelectBundleItem {
        #[field(varint)]
        pub slot_id: i32,
        #[field(varint)]
        pub selected_item_index: i32,
    }

    /// `pick_item_from_entity`: middle click on an entity.
    #[derive(Debug, Clone, PartialEq, Eq, Packet)]
    #[packet(state = Play, dir = Serverbound, name = "pick_item_from_entity", bucket = "inventory")]
    pub struct PickItemFromEntity {
        #[field(varint)]
        pub id: i32,
        pub include_data: bool,
    }
}

/// Clientbound packets.
pub mod clientbound;
