//! The kinds of container menus (`MenuType`): their slots, titles and wire ids.

use crate::recipe::CookingKind;
use hybrid_data::names;

pub use crate::state::menu::container::kind::MenuKind;

impl MenuKind {
    /// The `minecraft:menu` registry id.
    pub fn type_id(self) -> i32 {
        if let MenuKind::Mount { .. } = self {
            return -1;
        }
        hybrid_data::registry::MENU
            .id(self.name())
            .map_or(0, i32::from)
    }

    /// The `minecraft:menu` key (`minecraft:mount` for mount inventories, which have none).
    pub fn name(self) -> &'static str {
        match self {
            MenuKind::Generic { rows } => match rows {
                1 => names::menu::GENERIC_9X1,
                2 => names::menu::GENERIC_9X2,
                3 => names::menu::GENERIC_9X3,
                4 => names::menu::GENERIC_9X4,
                5 => names::menu::GENERIC_9X5,
                _ => names::menu::GENERIC_9X6,
            },
            MenuKind::Jukebox => names::menu::JUKEBOX,
            MenuKind::Dispenser => names::menu::GENERIC_3X3,
            MenuKind::Hopper => names::menu::HOPPER,
            MenuKind::ShulkerBox => names::menu::SHULKER_BOX,
            MenuKind::Crafting => names::menu::CRAFTING,
            MenuKind::Furnace(CookingKind::Blasting) => names::menu::BLAST_FURNACE,
            MenuKind::Furnace(CookingKind::Smoking) => names::menu::SMOKER,
            MenuKind::Furnace(_) => names::menu::FURNACE,
            MenuKind::Stonecutter => names::menu::STONECUTTER,
            MenuKind::Anvil => names::menu::ANVIL,
            MenuKind::Grindstone => names::menu::GRINDSTONE,
            MenuKind::Smithing => names::menu::SMITHING,
            MenuKind::BrewingStand => names::menu::BREWING_STAND,
            MenuKind::Enchantment => names::menu::ENCHANTMENT,
            MenuKind::Loom => names::menu::LOOM,
            MenuKind::CartographyTable => names::menu::CARTOGRAPHY_TABLE,
            MenuKind::Crafter => names::menu::CRAFTER_3X3,
            MenuKind::Lectern => names::menu::LECTERN,
            MenuKind::Beacon => names::menu::BEACON,
            MenuKind::Merchant => names::menu::MERCHANT,
            MenuKind::Mount { .. } => "minecraft:mount",
        }
    }

    /// Slots before the player's inventory.
    pub fn container_slots(self) -> usize {
        match self {
            MenuKind::Generic { rows } => usize::from(rows) * 9,
            MenuKind::Jukebox => 27,
            MenuKind::Dispenser => 9,
            MenuKind::Hopper => 5,
            MenuKind::ShulkerBox => 27,
            MenuKind::Crafting => 10,
            MenuKind::Furnace(_) | MenuKind::Anvil | MenuKind::Grindstone => 3,
            MenuKind::Merchant => 3,
            MenuKind::Stonecutter | MenuKind::Enchantment => 2,
            MenuKind::Smithing | MenuKind::Loom => 4,
            MenuKind::BrewingStand => 5,
            MenuKind::CartographyTable => 3,
            MenuKind::Crafter => 9,
            MenuKind::Lectern | MenuKind::Beacon => 1,
            MenuKind::Mount { columns } => 2 + usize::from(columns) * 3,
        }
    }

    /// Whether the menu's own slots are a workstation's inputs and result.
    pub fn is_workstation(self) -> bool {
        matches!(
            self,
            MenuKind::Stonecutter
                | MenuKind::Anvil
                | MenuKind::Grindstone
                | MenuKind::Smithing
                | MenuKind::Enchantment
                | MenuKind::Loom
                | MenuKind::CartographyTable
        )
    }

    /// Number of data slots.
    pub fn data_count(self) -> usize {
        match self {
            MenuKind::Furnace(_) | MenuKind::BrewingStand => 4,
            MenuKind::Stonecutter
            | MenuKind::Anvil
            | MenuKind::Smithing
            | MenuKind::Loom
            | MenuKind::Lectern
            | MenuKind::Jukebox => 1,
            MenuKind::Enchantment | MenuKind::Crafter => 10,
            MenuKind::Beacon => 3,
            _ => 0,
        }
    }
}
