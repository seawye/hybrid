use crate::Packet;
use crate::codec::{Decode, Encode, Reader, Result, write_len, write_varint};
use crate::item::ItemStack;
use crate::types::BlockPos;

/// `open_book`: the client opens the written book in `hand`.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Play, dir = Clientbound, name = "open_book")]
pub struct OpenBook {
    pub hand: super::serverbound::Hand,
}

/// One map decoration (`MapDecoration`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapDecoration {
    /// `minecraft:map_decoration_type` id.
    pub kind: i32,
    pub x: i8,
    pub y: i8,
    /// 0–15.
    pub rot: i8,
    pub name: Option<crate::text::Component>,
}

impl Encode for MapDecoration {
    fn encode(&self, out: &mut Vec<u8>) {
        write_varint(out, self.kind);
        self.x.encode(out);
        self.y.encode(out);
        self.rot.encode(out);
        self.name.encode(out);
    }
}

impl Decode for MapDecoration {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let kind = r.varint()?;
        let x = r.i8()?;
        let y = r.i8()?;
        let rot = r.i8()? & 15;
        let name = if bool::decode(r)? {
            Some(crate::codec::DecodeLimited::decode_limited(r, 2_097_152)?)
        } else {
            None
        };
        Ok(MapDecoration {
            kind,
            x,
            y,
            rot,
            name,
        })
    }
}

/// A changed rectangle of map colours (`MapPatch`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapPatch {
    pub start_x: u8,
    pub start_y: u8,
    pub width: u8,
    pub height: u8,
    /// `width * height` colours, column `x` first: `colors[x + y * width]`.
    pub colors: Vec<u8>,
}

/// `map_item_data`: colours and decorations of map `map_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapItemData {
    pub map_id: i32,
    pub scale: i8,
    pub locked: bool,
    pub decorations: Option<Vec<MapDecoration>>,
    pub patch: Option<MapPatch>,
}

impl Encode for MapItemData {
    fn encode(&self, out: &mut Vec<u8>) {
        write_varint(out, self.map_id);
        self.scale.encode(out);
        self.locked.encode(out);
        match &self.decorations {
            Some(list) => {
                out.push(1);
                write_len(out, list.len());
                for d in list {
                    d.encode(out);
                }
            }
            None => out.push(0),
        }
        match &self.patch {
            Some(p) if p.width > 0 => {
                out.extend_from_slice(&[p.width, p.height, p.start_x, p.start_y]);
                write_len(out, p.colors.len());
                out.extend_from_slice(&p.colors);
            }
            _ => out.push(0),
        }
    }
}

impl Decode for MapItemData {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let map_id = r.varint()?;
        let scale = r.i8()?;
        let locked = bool::decode(r)?;
        let decorations = if bool::decode(r)? {
            let n = r.len_prefix("map decorations", 1 << 16, 5)?;
            let mut list = Vec::with_capacity(n);
            for _ in 0..n {
                list.push(MapDecoration::decode(r)?);
            }
            Some(list)
        } else {
            None
        };
        let width = r.u8()?;
        let patch = if width > 0 {
            let height = r.u8()?;
            let start_x = r.u8()?;
            let start_y = r.u8()?;
            let n = r.len_prefix("map colors", 128 * 128, 1)?;
            Some(MapPatch {
                start_x,
                start_y,
                width,
                height,
                colors: r.take(n)?.to_vec(),
            })
        } else {
            None
        };
        Ok(MapItemData {
            map_id,
            scale,
            locked,
            decorations,
            patch,
        })
    }
}

manual_packet!(
    MapItemData,
    Clientbound,
    clientbound,
    MAP_ITEM_DATA,
    "map_item_data",
    Default
);

/// `block_changed_ack`: block changes of the client's predictions up to `sequence` are
/// settled.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Play, dir = Clientbound, name = "block_changed_ack")]
pub struct BlockChangedAck {
    #[field(varint)]
    pub sequence: i32,
}

/// `block_update`.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Play, dir = Clientbound, name = "block_update")]
pub struct BlockUpdate {
    pub pos: BlockPos,
    #[field(varint, registry = crate::value::BLOCK_STATE)]
    pub state: i32,
}

/// `add_transient_block`: a block the client shows at once where a falling block landed
/// (`FallingBlockEntity.tick`).
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Play, dir = Clientbound, name = "add_transient_block")]
pub struct AddTransientBlock {
    pub pos: BlockPos,
    #[field(varint)]
    pub state: i32,
}

/// `block_destruction`: crack progress 0–9 of a block a player digs; other values remove
/// it.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Play, dir = Clientbound, name = "block_destruction")]
pub struct BlockDestruction {
    #[field(varint)]
    pub id: i32,
    pub pos: BlockPos,
    pub progress: u8,
}

/// `level_event` (`LevelEvent` ids, e.g. 2001 block break particles and sound).
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Play, dir = Clientbound, name = "level_event")]
pub struct LevelEvent {
    pub event: i32,
    pub pos: BlockPos,
    pub data: i32,
    pub global: bool,
}

/// `open_screen`: opens a menu.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Play, dir = Clientbound, name = "open_screen")]
pub struct OpenScreen {
    #[field(varint)]
    pub container_id: i32,
    /// `minecraft:menu` id.
    #[field(varint)]
    pub menu: i32,
    #[field(max_len = 2_097_152)]
    pub title: crate::text::Component,
}

/// `mount_screen_open`: opens the inventory menu of a horse, llama, camel or nautilus.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Play, dir = Clientbound, name = "mount_screen_open")]
pub struct MountScreenOpen {
    #[field(varint)]
    pub container_id: i32,
    /// Chest columns (three rows each).
    #[field(varint)]
    pub inventory_columns: i32,
    pub entity_id: i32,
}

/// `open_sign_editor`: the client opens the editor of one side of a sign.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSignEditor {
    pub pos: BlockPos,
    pub front: bool,
}

impl Encode for OpenSignEditor {
    fn encode(&self, out: &mut Vec<u8>) {
        self.pos.encode(out);
        write_varint(out, i32::from(self.front));
    }
}

impl Decode for OpenSignEditor {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(OpenSignEditor {
            pos: BlockPos::decode(r)?,
            front: r.varint()? == 1,
        })
    }
}

manual_packet!(
    OpenSignEditor,
    Clientbound,
    clientbound,
    OPEN_SIGN_EDITOR,
    "open_sign_editor",
    Default
);

/// `container_set_data`: a data slot of a menu (progress bars, costs, selections).
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Play, dir = Clientbound, name = "container_set_data")]
pub struct ContainerSetData {
    #[field(varint)]
    pub container_id: i32,
    pub id: i16,
    pub value: i16,
}

/// `container_close`: the server closes the open menu.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Play, dir = Clientbound, name = "container_close")]
pub struct ContainerCloseClientbound {
    #[field(varint)]
    pub container_id: i32,
}

/// `block_entity_data`: the client-visible data of a block entity as network NBT (one
/// compound tag, already encoded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockEntityData {
    pub pos: BlockPos,
    /// `minecraft:block_entity_type` id.
    pub kind: i32,
    /// The compound in network NBT (`TRUSTED_COMPOUND_TAG`).
    pub nbt: Vec<u8>,
}

impl Encode for BlockEntityData {
    fn encode(&self, out: &mut Vec<u8>) {
        self.pos.encode(out);
        write_varint(out, self.kind);
        out.extend_from_slice(&self.nbt);
    }
}

impl Decode for BlockEntityData {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let pos = BlockPos::decode(r)?;
        let kind = r.varint()?;
        Ok(BlockEntityData {
            pos,
            kind,
            nbt: r.take_rest().to_vec(),
        })
    }
}

manual_packet!(
    BlockEntityData,
    Clientbound,
    clientbound,
    BLOCK_ENTITY_DATA,
    "block_entity_data",
    Default
);

/// One stonecutter entry of `update_recipes`: the input items and the result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StonecutterEntry {
    /// The items the recipe takes (an `Ingredient`).
    pub input: crate::recipe_display::ItemSet,
    /// The result (`SlotDisplay.ItemStackSlotDisplay` of an `ItemStackTemplate`).
    pub result: ItemStack,
}

/// `update_recipes`: the recipe property sets (furnace inputs, smithing slots, brewing)
/// and the stonecutter recipes the client shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateRecipes {
    /// Property set id (e.g. `minecraft:furnace_input`) → item ids.
    pub item_sets: Vec<(String, Vec<i32>)>,
    /// Stonecutter recipes in recipe id order.
    pub stonecutter: Vec<StonecutterEntry>,
}

/// `minecraft:slot_display` id of `item_stack`.
const SLOT_DISPLAY_ITEM_STACK: i32 = 5;

impl Encode for UpdateRecipes {
    fn encode(&self, out: &mut Vec<u8>) {
        write_len(out, self.item_sets.len());
        for (key, items) in &self.item_sets {
            key.encode(out);
            write_len(out, items.len());
            for item in items {
                write_varint(out, *item);
            }
        }
        write_len(out, self.stonecutter.len());
        for entry in &self.stonecutter {
            crate::recipe_display::encode_holder_set(out, &entry.input);
            write_varint(out, SLOT_DISPLAY_ITEM_STACK);
            // `ItemStackTemplate`: item, count, component patch.
            let mut stack = Vec::new();
            entry.result.encode(&mut stack);
            let mut r = Reader::new(&stack);
            let count = r.varint().unwrap_or(1);
            let item = r.varint().unwrap_or(0);
            write_varint(out, item);
            write_varint(out, count);
            out.extend_from_slice(r.take_rest());
        }
    }
}

impl Decode for UpdateRecipes {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        // Only the test client reads it; the contents are skipped.
        r.take_rest();
        Ok(UpdateRecipes::default())
    }
}

manual_packet!(
    UpdateRecipes,
    Clientbound,
    clientbound,
    UPDATE_RECIPES,
    "update_recipes",
    Default
);

/// `recipe_book_add`: recipe displays the player knows, with their flags
/// (`FLAG_NOTIFICATION` 1, `FLAG_HIGHLIGHT` 2).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RecipeBookAdd {
    pub entries: Vec<(crate::recipe_display::RecipeDisplayEntry, u8)>,
    /// Replaces the client's whole book (the initial book).
    pub replace: bool,
}

impl Encode for RecipeBookAdd {
    fn encode(&self, out: &mut Vec<u8>) {
        write_len(out, self.entries.len());
        for (entry, flags) in &self.entries {
            entry.encode(out);
            out.push(*flags);
        }
        out.push(u8::from(self.replace));
    }
}

impl Decode for RecipeBookAdd {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let n = r.len_prefix("recipe book entries", 65_536, 3)?;
        let mut entries = Vec::with_capacity(n);
        for _ in 0..n {
            let entry = crate::recipe_display::RecipeDisplayEntry::decode(r)?;
            entries.push((entry, r.u8()?));
        }
        Ok(RecipeBookAdd {
            entries,
            replace: bool::decode(r)?,
        })
    }
}

manual_packet!(
    RecipeBookAdd,
    Clientbound,
    clientbound,
    RECIPE_BOOK_ADD,
    "recipe_book_add",
    Default
);

/// `recipe_book_remove`: `RecipeDisplayId`s.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RecipeBookRemove {
    pub ids: Vec<i32>,
}

impl Encode for RecipeBookRemove {
    fn encode(&self, out: &mut Vec<u8>) {
        write_len(out, self.ids.len());
        for id in &self.ids {
            write_varint(out, *id);
        }
    }
}

impl Decode for RecipeBookRemove {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let n = r.len_prefix("recipe ids", 1 << 16, 1)?;
        let mut ids = Vec::with_capacity(n);
        for _ in 0..n {
            ids.push(r.varint()?);
        }
        Ok(RecipeBookRemove { ids })
    }
}

manual_packet!(
    RecipeBookRemove,
    Clientbound,
    clientbound,
    RECIPE_BOOK_REMOVE,
    "recipe_book_remove",
    Default
);

/// `recipe_book_settings`: open and filtering per book type (crafting, furnace, blast
/// furnace, smoker).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RecipeBookSettings {
    pub types: [(bool, bool); 4],
}

impl Encode for RecipeBookSettings {
    fn encode(&self, out: &mut Vec<u8>) {
        for (open, filtering) in self.types {
            out.push(u8::from(open));
            out.push(u8::from(filtering));
        }
    }
}

impl Decode for RecipeBookSettings {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mut types = [(false, false); 4];
        for t in &mut types {
            *t = (bool::decode(r)?, bool::decode(r)?);
        }
        Ok(RecipeBookSettings { types })
    }
}

manual_packet!(
    RecipeBookSettings,
    Clientbound,
    clientbound,
    RECIPE_BOOK_SETTINGS,
    "recipe_book_settings",
    Default
);

/// `place_ghost_recipe`: the recipe the player lacks items for, shown as ghost items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceGhostRecipe {
    pub container_id: i32,
    pub display: crate::recipe_display::RecipeDisplay,
}

impl Encode for PlaceGhostRecipe {
    fn encode(&self, out: &mut Vec<u8>) {
        write_varint(out, self.container_id);
        self.display.encode(out);
    }
}

impl Decode for PlaceGhostRecipe {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let container_id = r.varint()?;
        r.take_rest();
        Ok(PlaceGhostRecipe {
            container_id,
            display: crate::recipe_display::RecipeDisplay::Stonecutter {
                input: crate::recipe_display::SlotDisplay::Empty,
                result: crate::recipe_display::SlotDisplay::Empty,
                station: crate::recipe_display::SlotDisplay::Empty,
            },
        })
    }
}

manual_packet!(
    PlaceGhostRecipe,
    Clientbound,
    clientbound,
    PLACE_GHOST_RECIPE,
    "place_ghost_recipe",
    Default
);

/// `set_held_slot`.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Play, dir = Clientbound, name = "set_held_slot")]
pub struct SetHeldSlot {
    #[field(varint)]
    pub slot: i32,
}

/// `take_item_entity`: the pickup animation.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Play, dir = Clientbound, name = "take_item_entity")]
pub struct TakeItemEntity {
    #[field(varint)]
    pub item_id: i32,
    #[field(varint)]
    pub player_id: i32,
    #[field(varint)]
    pub amount: i32,
}

/// `swing_animation`: an entity swings a hand.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Play, dir = Clientbound, name = "swing_animation")]
pub struct SwingAnimation {
    #[field(varint)]
    pub entity_id: i32,
    pub hand: super::serverbound::Hand,
    /// `SwingAnimationType` id: 0 none, 1 whack, 2 stab.
    #[field(varint)]
    pub kind: i32,
    #[field(varint)]
    pub duration: i32,
}

/// `section_blocks_update`: several block changes of one section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionBlocksUpdate {
    /// `SectionPos.asLong`.
    pub section: i64,
    /// `state id << 12 | x << 8 | z << 4 | y` (section-relative).
    pub changes: Vec<i64>,
}

impl Encode for SectionBlocksUpdate {
    fn encode(&self, out: &mut Vec<u8>) {
        self.section.encode(out);
        write_len(out, self.changes.len());
        for c in &self.changes {
            crate::codec::write_varlong(out, *c);
        }
    }
}

impl Decode for SectionBlocksUpdate {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let section = r.i64()?;
        let n = r.len_prefix("section block changes", 4096, 1)?;
        let mut changes = Vec::with_capacity(n);
        for _ in 0..n {
            changes.push(r.varlong()?);
        }
        Ok(SectionBlocksUpdate { section, changes })
    }
}

manual_packet!(
    SectionBlocksUpdate,
    Clientbound,
    clientbound,
    SECTION_BLOCKS_UPDATE,
    "section_blocks_update",
    Default
);

/// `container_set_content`: all slots of a menu and the carried stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerSetContent {
    pub container_id: i32,
    pub state_id: i32,
    pub items: Vec<ItemStack>,
    pub carried: ItemStack,
}

impl Encode for ContainerSetContent {
    fn encode(&self, out: &mut Vec<u8>) {
        write_varint(out, self.container_id);
        write_varint(out, self.state_id);
        write_len(out, self.items.len());
        for item in &self.items {
            item.encode(out);
        }
        self.carried.encode(out);
    }
}

impl Decode for ContainerSetContent {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let container_id = r.varint()?;
        let state_id = r.varint()?;
        let n = r.len_prefix("container items", 256, 1)?;
        let mut items = Vec::with_capacity(n);
        for _ in 0..n {
            items.push(ItemStack::decode_plain(r)?);
        }
        let carried = ItemStack::decode_plain(r)?;
        Ok(ContainerSetContent {
            container_id,
            state_id,
            items,
            carried,
        })
    }
}

manual_packet!(
    ContainerSetContent,
    Clientbound,
    clientbound,
    CONTAINER_SET_CONTENT,
    "container_set_content",
    Default
);

/// `container_set_slot`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerSetSlot {
    pub container_id: i32,
    pub state_id: i32,
    pub slot: i16,
    pub item: ItemStack,
}

impl Encode for ContainerSetSlot {
    fn encode(&self, out: &mut Vec<u8>) {
        write_varint(out, self.container_id);
        write_varint(out, self.state_id);
        self.slot.encode(out);
        self.item.encode(out);
    }
}

impl Decode for ContainerSetSlot {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(ContainerSetSlot {
            container_id: r.varint()?,
            state_id: r.varint()?,
            slot: r.i16()?,
            item: ItemStack::decode_plain(r)?,
        })
    }
}

manual_packet!(
    ContainerSetSlot,
    Clientbound,
    clientbound,
    CONTAINER_SET_SLOT,
    "container_set_slot",
    Default
);

/// `set_cursor_item`: the stack carried by the mouse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetCursorItem {
    pub item: ItemStack,
}

impl Encode for SetCursorItem {
    fn encode(&self, out: &mut Vec<u8>) {
        self.item.encode(out);
    }
}

impl Decode for SetCursorItem {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(SetCursorItem {
            item: ItemStack::decode_plain(r)?,
        })
    }
}

manual_packet!(
    SetCursorItem,
    Clientbound,
    clientbound,
    SET_CURSOR_ITEM,
    "set_cursor_item",
    Default
);

/// `set_player_inventory`: one slot of the player's inventory (`Inventory` index).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetPlayerInventory {
    pub slot: i32,
    pub item: ItemStack,
}

impl Encode for SetPlayerInventory {
    fn encode(&self, out: &mut Vec<u8>) {
        write_varint(out, self.slot);
        self.item.encode(out);
    }
}

impl Decode for SetPlayerInventory {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(SetPlayerInventory {
            slot: r.varint()?,
            item: ItemStack::decode_plain(r)?,
        })
    }
}

manual_packet!(
    SetPlayerInventory,
    Clientbound,
    clientbound,
    SET_PLAYER_INVENTORY,
    "set_player_inventory",
    Default
);

/// `set_equipment`: what an entity wears and holds (`EquipmentSlot` ordinal per entry).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetEquipment {
    pub entity_id: i32,
    pub slots: Vec<(u8, ItemStack)>,
}

impl Encode for SetEquipment {
    fn encode(&self, out: &mut Vec<u8>) {
        write_varint(out, self.entity_id);
        let last = self.slots.len().saturating_sub(1);
        for (i, (slot, item)) in self.slots.iter().enumerate() {
            out.push(if i < last { slot | 0x80 } else { *slot });
            item.encode(out);
        }
    }
}

impl Decode for SetEquipment {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let entity_id = r.varint()?;
        let mut slots = Vec::new();
        loop {
            let b = r.u8()?;
            slots.push((b & 0x7F, ItemStack::decode_plain(r)?));
            if b & 0x80 == 0 || slots.len() >= 8 {
                break;
            }
        }
        Ok(SetEquipment { entity_id, slots })
    }
}

manual_packet!(
    SetEquipment,
    Clientbound,
    clientbound,
    SET_EQUIPMENT,
    "set_equipment",
    Default
);

/// `ItemCost` on the wire: item, count and the exact components (`TypedDataComponent`s,
/// values in their stream codec).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeCost {
    pub item: u16,
    pub count: i32,
    pub components: Vec<(u16, Box<[u8]>)>,
}

impl Encode for TradeCost {
    fn encode(&self, out: &mut Vec<u8>) {
        write_varint(out, i32::from(self.item));
        write_varint(out, self.count);
        write_len(out, self.components.len());
        for (t, value) in &self.components {
            write_varint(out, i32::from(*t));
            out.extend_from_slice(value);
        }
    }
}

impl Decode for TradeCost {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let item =
            u16::try_from(r.varint()?).map_err(|_| crate::codec::Error::Invalid("item id"))?;
        let count = r.varint()?;
        let n = r.len_prefix("trade cost components", 256, 1)?;
        let mut components = Vec::with_capacity(n);
        for _ in 0..n {
            let t = u16::try_from(r.varint()?)
                .map_err(|_| crate::codec::Error::Invalid("component type"))?;
            let len = crate::components::value_len(t, r.rest())?;
            components.push((t, r.take(len)?.into()));
        }
        Ok(TradeCost {
            item,
            count,
            components,
        })
    }
}

/// `MerchantOffer.STREAM_CODEC`.
#[derive(Debug, Clone, PartialEq)]
pub struct TradeOffer {
    pub cost_a: TradeCost,
    pub result: ItemStack,
    pub cost_b: Option<TradeCost>,
    pub out_of_stock: bool,
    pub uses: i32,
    pub max_uses: i32,
    pub xp: i32,
    pub special_price: i32,
    pub price_multiplier: f32,
    pub demand: i32,
}

impl Encode for TradeOffer {
    fn encode(&self, out: &mut Vec<u8>) {
        self.cost_a.encode(out);
        self.result.encode(out);
        match &self.cost_b {
            Some(b) => {
                out.push(1);
                b.encode(out);
            }
            None => out.push(0),
        }
        out.push(u8::from(self.out_of_stock));
        for v in [self.uses, self.max_uses, self.xp, self.special_price] {
            out.extend_from_slice(&v.to_be_bytes());
        }
        out.extend_from_slice(&self.price_multiplier.to_be_bytes());
        out.extend_from_slice(&self.demand.to_be_bytes());
    }
}

impl Decode for TradeOffer {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let cost_a = TradeCost::decode(r)?;
        let result = ItemStack::decode_plain(r)?;
        let cost_b = if bool::decode(r)? {
            Some(TradeCost::decode(r)?)
        } else {
            None
        };
        Ok(TradeOffer {
            cost_a,
            result,
            cost_b,
            out_of_stock: bool::decode(r)?,
            uses: r.i32()?,
            max_uses: r.i32()?,
            xp: r.i32()?,
            special_price: r.i32()?,
            price_multiplier: r.f32()?,
            demand: r.i32()?,
        })
    }
}

/// `merchant_offers`: the offers of the open merchant menu.
#[derive(Debug, Clone, PartialEq)]
pub struct MerchantOffers {
    pub container_id: i32,
    pub offers: Vec<TradeOffer>,
    pub villager_level: i32,
    pub villager_xp: i32,
    pub show_progress: bool,
    pub can_restock: bool,
}

impl Encode for MerchantOffers {
    fn encode(&self, out: &mut Vec<u8>) {
        write_varint(out, self.container_id);
        write_len(out, self.offers.len());
        for o in &self.offers {
            o.encode(out);
        }
        write_varint(out, self.villager_level);
        write_varint(out, self.villager_xp);
        out.push(u8::from(self.show_progress));
        out.push(u8::from(self.can_restock));
    }
}

impl Decode for MerchantOffers {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let container_id = r.varint()?;
        let n = r.len_prefix("merchant offers", 4096, 1)?;
        let mut offers = Vec::with_capacity(n);
        for _ in 0..n {
            offers.push(TradeOffer::decode(r)?);
        }
        Ok(MerchantOffers {
            container_id,
            offers,
            villager_level: r.varint()?,
            villager_xp: r.varint()?,
            show_progress: bool::decode(r)?,
            can_restock: bool::decode(r)?,
        })
    }
}

manual_packet!(
    MerchantOffers,
    Clientbound,
    clientbound,
    MERCHANT_OFFERS,
    "merchant_offers",
    Default
);
