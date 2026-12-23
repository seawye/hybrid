use crate::item::ItemStack;

use hybrid_protocol::packets::play::serverbound::HashedStack;

/// Most items of one slot in a container (`Container.DEFAULT_MAX_STACK_SIZE`).
pub const CONTAINER_MAX: i32 = 99;

/// What the player's state allows in a click.
#[derive(Clone, Copy, Debug)]
pub struct ClickContext {
    /// `hasInfiniteMaterials` (creative).
    pub infinite: bool,
}

/// What the client last saw in a slot (`RemoteSlot`).
#[derive(Clone, Debug, Default)]
pub(crate) enum Remote {
    /// Unknown: always differs.
    #[default]
    Placeholder,
    /// A stack the server sent.
    Stack(ItemStack),
    /// The client's prediction from a click (boxed: the slots of every menu of every player
    /// are compared each tick, so the common variants stay small).
    Hashed(Box<HashedStack>),
}

/// Hashes of component values for comparing client predictions, kept like Vanilla's
/// per-player cache (`ServerPlayer` hash generator, 256 entries): a value is hashed once, not
/// per slot, tick or menu. The player's inventory menu has it and shares it with the menus the
/// player opens. The values are known by a fingerprint: large ones cost little to look up and
/// are not kept.
#[derive(Debug, Default)]
pub(crate) struct ComponentHashes {
    pub(crate) by_value: hybrid_base::hash::SeededHashMap<ValueKey, Option<i32>>,
}

/// The type of a component value, its length and its Fx hash. Two values that share a key only
/// make the player's own client keep a wrong picture of its slot.
pub(crate) type ValueKey = (u16, usize, u64);

/// The state of one menu besides its slots: the carried stack, the quick craft (drag) in
/// progress and what the client last saw.
#[derive(Clone, Debug)]
pub struct MenuState {
    /// `containerId`: 0 for the inventory menu, 1–100 for container menus.
    pub container_id: i32,
    /// Stack on the mouse cursor.
    pub carried: ItemStack,
    pub(crate) state_id: i32,
    pub(crate) remote: Vec<Remote>,
    pub(crate) remote_carried: Remote,
    pub(crate) remote_data: Vec<i32>,
    pub(crate) quickcraft_status: i32,
    pub(crate) quickcraft_type: i32,
    pub(crate) quickcraft_slots: Vec<usize>,
    /// What a plugin put on the cursor in place of the rest of the drag that ends now.
    pub(crate) quickcraft_cursor: Option<ItemStack>,
    /// `suppressRemoteUpdates` (while a recipe is placed).
    pub suppress_remote: bool,
    /// Whether the player has infinite materials (creative), as of the last click.
    pub creative: bool,
    /// Bundle sounds of the last clicks, for the players around.
    pub sounds: Vec<hybrid_item::bundle::Sound>,
    pub(crate) hashes: std::sync::Arc<std::sync::Mutex<ComponentHashes>>,
}

pub(crate) mod container;
pub(crate) mod merchant;
