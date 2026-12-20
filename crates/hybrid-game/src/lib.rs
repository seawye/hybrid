//! Gameplay: the Vanilla level tick, block behaviours, entities, physics, items, inventories and players.
//!
//! - [`state`]: world data, entity stores and callback contracts shared by the mechanics.
//! - [`advancements`] and [`stats`]: advancements and statistics of the players.
//! - [`block`]: block behaviours: fluids, falling blocks, growth and spreading; placement rules.
//! - [`level`]: the game state of a world and Vanilla's level operations (`setBlock`, neighbour
//!   and shape updates, scheduled and random ticks).
//! - [`entities`]: the entities of a world, the core store plus one kind store per kind.
//! - [`player`]: the player kind, its connection and packet handlers.
//! - [`survival`]: health, damage, hunger, death, clocks, weather and game rules.
//! - [`mob`]: mobs and animals: physics, path finding, goals, combat and spawning.

#![forbid(unsafe_code)]
#![allow(
    clippy::unnecessary_wraps,
    clippy::trivially_copy_pass_by_ref,
    clippy::ref_option,
    clippy::unnecessary_box_returns,
    clippy::struct_field_names,
    clippy::enum_variant_names,
    clippy::option_option,
    clippy::unused_self,
    reason = "clippy spares exported API from these lints, and every module was public until the \
              facade; the kinds' and behaviours' functions keep the signatures their dispatch shares"
)]

pub mod advancements;
pub mod block;
mod block_types;
pub mod blocking;
pub mod book;
pub mod boss_bar;
pub mod carried;
mod cooldowns;
pub mod crossbow;
pub mod decoration;
pub mod durability;
pub mod effect;
pub mod elytra;
pub mod enchant;
pub mod entities;
pub mod equip;
mod event;
pub mod experience_orb;
pub mod firework;
pub mod fishing;
mod game_events;
pub mod gameplay_actions;
pub mod gameplay_events;
pub mod hook_events;
pub mod hooks;
pub mod inventory;
pub mod inventory_events;
pub mod item;
pub mod item_entity;
pub mod item_obfuscation;
pub mod level;
pub mod lightning;
mod locate;
pub mod loot;
pub mod map;
pub mod menu;
pub mod minecart;
pub mod mob;
mod mob_kind;
pub mod npc;
mod output;
pub mod player;
pub mod plugin_state;
pub mod poi;
pub mod portal;
pub mod presence;
pub mod raid;
pub mod random_sequences;
pub mod recipe;
pub mod riding;
mod rules;
pub mod scoreboard;
pub mod seeds;
mod sink;
mod slots;
pub mod spear;
mod state;
pub mod stats;
mod status;
pub mod survival;
pub mod tags;
pub mod totem;
pub mod trident;
pub mod vehicle;

mod actions;
mod bed_rules;
mod clipping;
mod contact_blocks;
mod contact_inside;
mod edge;
mod entity_data;
mod entity_nbt;
pub mod entity_view;
mod integration;
mod level_view;
mod nearby;
mod particles;
mod physics;
mod place_area;
mod player_size;
mod signal;
mod spawn_data;
mod update;
