//! Stored world data and the callback signatures it owns. Gameplay implements the operations.

pub(crate) mod acting;
pub(crate) mod advancements;
pub(crate) mod block;
pub(crate) mod callback;
pub(crate) mod context;
pub(crate) mod crossbow;
pub(crate) mod cut;
pub(crate) mod damage;
pub(crate) mod decoration;
pub(crate) mod effect;
pub(crate) mod enchant;
pub(crate) mod entities;
pub(crate) mod environment;
pub(crate) mod experience_orb;
pub(crate) mod fishing;
pub(crate) mod game_event;
pub(crate) mod hooks;
pub(crate) mod inventory;
pub(crate) mod item_entity;
pub(crate) mod level;
pub(crate) mod lightning;
pub(crate) mod locate;
pub(crate) mod loot;
pub(crate) mod map;
pub(crate) mod menu;
pub(crate) mod minecart;
pub(crate) mod mob;
pub(crate) mod motion;
pub(crate) mod npc;
pub(crate) mod player;
pub(crate) mod plugin_state;
pub(crate) mod portal;
pub(crate) mod presence;
pub(crate) mod profile;
pub(crate) mod raid;
pub(crate) mod survival;
pub(crate) mod trident;
pub(crate) mod using;
pub(crate) mod vehicle;

pub(crate) use entities::Entities;
pub(crate) use level::Level;
pub(crate) use mob::MobData;
pub(crate) use player::PlayerData;

impl callback::WorldTypes for callback::World {
    type Level = Level;
    type Entities = Entities;
    type Survival = survival::player::Survival;
    type Env<'a> = context::Env<'a>;
    type MobContext = context::MobContext;

    fn entities(level: &Level) -> &Entities {
        &level.entities
    }
}
