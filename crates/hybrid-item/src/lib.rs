//! Items as values: item stacks and their data components, item NBT, consumables, status
//! effect and potion data, damage types and the typed tags of the data packs.
//!
//! Nothing here reads a level: the rules that need the loaded data packs take a
//! [`tags::TagSource`] (the game data implements it); what items do in the world is
//! `hybrid_game`'s.

pub mod bundle;
pub mod components;
pub mod consumable;
pub mod damage;
pub mod effect;
pub mod item;
pub mod item_name;
pub mod item_nbt;
pub mod tags;

pub use item::{EquipmentSlot, ItemStack};
pub use tags::{GameTags, RegistryTags, TagSource};
