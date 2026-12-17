//! Synchronous calls back into higher gameplay layers. Only integration implements these
//! contracts. The receiver is a type, so calls carry no runtime dispatch or world state.

pub(crate) struct Game;
mod block;
pub(crate) use block::BlockActions;
mod crossbow;
pub(crate) use crossbow::CrossbowActions;
mod decoration;
pub(crate) use decoration::{ArmorStand, DecorationActions};
mod effect;
pub(crate) use effect::{EffectActions, ThrownEffects};
mod elytra;
pub(crate) use elytra::ElytraActions;
mod enchant;
pub(crate) use enchant::{EnchantActions, LocationEffects};
mod experience_orb;
pub(crate) use experience_orb::ExperienceOrbActions;
mod firework;
pub(crate) use firework::FireworkActions;
mod fishing;
pub(crate) use fishing::FishingActions;
mod item_entity;
pub(crate) use item_entity::ItemEntityActions;
mod level;
pub(crate) use level::{BlockNbt, LevelActions};
mod lightning;
pub(crate) use lightning::LightningActions;
mod menu;
pub(crate) use menu::MenuActions;
mod minecart;
pub(crate) use minecart::MinecartActions;
mod mob;
pub(crate) use mob::{
    MobActions, MobAnimal, MobBoss, MobBrainy, MobCombat, MobCompanion, MobFamily, MobIllager,
    MobKinds, MobLiving, MobMissile, MobMount, MobNbt, MobProjectile, MobShear, MobUndead,
    MobVillage, MobWildlife, Spawn,
};
mod player;
pub(crate) use player::{PlayerActions, PlayerUse};
mod portal;
pub(crate) use portal::PortalActions;
mod raid;
pub(crate) use raid::RaidActions;
mod riding;
pub(crate) use riding::RidingActions;
mod spear;
pub(crate) use spear::SpearActions;
mod trident;
pub(crate) use trident::TridentActions;
mod vehicle;
pub(crate) use vehicle::VehicleActions;
