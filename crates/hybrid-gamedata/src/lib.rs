//! The game data of a server and its evaluation: the typed tags, loot tables, predicates,
//! recipes, enchantments, advancement predicates, trades, environment attributes, statistics and
//! the other dynamic registries the simulation reads ([`GameData`]).
//!
//! Nothing here holds a level: evaluation reads the world through small traits
//! ([`loot::LootWorld`], [`advancements::predicate::World`], [`tags::TagSource`]), which the game
//! implements.

pub mod advancements;
pub mod archetypes;
pub mod banner;
pub mod enchant;
pub mod environment;
pub mod explosion;
mod game_data;
pub mod instrument;
pub mod int_provider;
pub mod jukebox_song;
pub mod loot;
pub mod particle_options;
pub mod predicate;
pub mod recipe;
pub mod registry_errors;
pub mod spawn_data;
pub mod stats;
pub mod tags;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
pub mod trading;
pub mod transformer;
pub mod trial_spawner;
pub mod variants;

pub use game_data::GameData;
