//! The acting player's living data, in its level while the handlers of its own events run.
//!
//! While a player's packets are handled its [`PlayerData`] is out of the level, and the
//! handlers of a menu or block event get only the level and the player's inventory. The
//! handler of the packet moves the rest (health, food, experience, statistics, recipes) into
//! [`Entities::acting`](crate::state::Entities) for such an event: every view of the level then
//! reads it live and the menu's handlers change it at once. Afterwards it moves back, so there
//! is never a second copy. Only while a plugin listens
//! ([`wanted`]).

use std::sync::{Mutex, PoisonError};

use hybrid_base::Vec3;
use hybrid_config::GameMode;
use hybrid_world::entity::{EntityFlags, EntityId, Rotation};

use super::{Body, Movement, PlayerData};
use crate::hooks::acting::{ActingMenu, with_inventory};
use crate::hooks::{EventKind, GameHooks, HookWorld, LentAttributes, LentConnection, Place};
use crate::inventory::PlayerInventory;
use crate::level::Level;
use crate::recipe::book::PlayerRecipeBook;
use crate::sink::PacketSink;
pub use crate::state::acting::Acting;
use crate::stats::StatsCounter;
use crate::survival::Survival;

/// The events whose handlers read the acting player from the level, or change it through the
/// menu their event lends.
const EVENTS: [EventKind; 48] = [
    EventKind::InventoryOpen,
    EventKind::InventoryClose,
    EventKind::InventoryClick,
    EventKind::InventoryDrag,
    EventKind::MenuLock,
    EventKind::CraftItem,
    EventKind::CraftPrepare,
    EventKind::AnvilPrepare,
    EventKind::AnvilDamage,
    EventKind::PrepareResult,
    EventKind::EnchantPrepare,
    EventKind::EnchantItem,
    EventKind::TradeResultUpdate,
    EventKind::TradeSelect,
    EventKind::PlayerTrade,
    EventKind::FurnaceExtract,
    EventKind::MenuSelect,
    EventKind::BeaconEffect,
    EventKind::LecternTake,
    EventKind::LecternInsert,
    EventKind::LecternPage,
    EventKind::GenericGameEvent,
    EventKind::BlockReceiveGameEvent,
    EventKind::GameplayAction,
    EventKind::SignChange,
    EventKind::EntityPotionEffect,
    EventKind::EntitySpawn,
    EventKind::EntityWorldChange,
    EventKind::EntityChangeBlock,
    EventKind::LootGenerate,
    EventKind::BlockPhysics,
    EventKind::BlockRedstone,
    EventKind::BlockForm,
    EventKind::BlockFade,
    EventKind::BlockIgnite,
    EventKind::BlockFertilize,
    EventKind::StructureGrow,
    EventKind::CauldronLevelChange,
    EventKind::CampfireStart,
    EventKind::CompostItem,
    EventKind::NotePlay,
    EventKind::BellRing,
    EventKind::TntPrime,
    EventKind::PortalCreate,
    EventKind::PlayerHarvestBlock,
    EventKind::PlayerExpChange,
    EventKind::PlayerItemMend,
    EventKind::PlayerDropItem,
];

/// Whether a plugin listens to an event the acting player's data is lent for. Not while
/// another player's is there.
pub(crate) fn wanted(level: &Level, hooks: &dyn GameHooks) -> bool {
    level.entities.acting.is_none() && EVENTS.iter().any(|&kind| hooks.wants(kind))
}

/// The parts of a player [`Living::lend`] moves into its level and [`Living::back`] moves
/// back.
pub(crate) struct Living<'a> {
    pub entity: EntityId,
    pub uuid: u128,
    pub survival: &'a mut Survival,
    pub stats: Option<&'a mut StatsCounter>,
    pub recipe_book: Option<&'a mut PlayerRecipeBook>,
    pub game_mode: GameMode,
    pub selected: usize,
    pub on_ground: Option<bool>,
    pub connection: LentConnection,
}

/// What the handlers changed besides the data that moved back.
pub(crate) struct Changed {
    pub game_mode: GameMode,
    pub connection: LentConnection,
    pub moved: Vec<Place>,
}

impl Living<'_> {
    /// Moves the data into `level`, where [`wanted`] answered `true`, until [`Self::back`].
    pub(crate) fn lend(&mut self, level: &mut Level) {
        level.entities.acting = Some(Box::new(Acting {
            entity: self.entity,
            uuid: self.uuid,
            survival: std::mem::take(self.survival),
            stats: self
                .stats
                .as_deref_mut()
                .map(|s| Mutex::new(std::mem::take(s))),
            recipe_book: self.recipe_book.as_deref_mut().map(std::mem::take),
            inventory: None,
            menu_out: false,
            game_mode: self.game_mode,
            selected: self.selected,
            on_ground: self.on_ground,
            connection: self.connection,
            moved: Vec::new(),
        }));
    }

    /// Moves the data back.
    pub(crate) fn back(&mut self, level: &mut Level) -> Option<Changed> {
        let acting = *level.entities.acting.take()?;
        *self.survival = acting.survival;
        if let (Some(to), Some(stats)) = (self.stats.as_deref_mut(), acting.stats) {
            *to = stats.into_inner().unwrap_or_else(PoisonError::into_inner);
        }
        if let (Some(to), Some(book)) = (self.recipe_book.as_deref_mut(), acting.recipe_book) {
            *to = book;
        }
        Some(Changed {
            game_mode: acting.game_mode,
            connection: acting.connection,
            moved: acting.moved,
        })
    }
}

impl PlayerData {
    /// Runs `f` with this player's living data in its `level` for the plugins' handlers. The
    /// data is not in `self` meanwhile: `f` uses only the rest (inventory, connection).
    pub fn acting<R>(
        &mut self,
        level: &mut Level,
        id: EntityId,
        f: impl FnOnce(&mut Self, &mut Level) -> R,
    ) -> R {
        let hooks = level.hooks().cloned();
        let (Some(hooks), Some(uuid)) = (hooks, level.entities.store.get(id).map(|e| e.uuid()))
        else {
            return f(self, level);
        };
        if !wanted(level, &*hooks) {
            return f(self, level);
        }
        let connection = LentConnection::new(&self.connection, self.survival.flying);
        self.living(id, uuid, connection).lend(level);
        let result = f(self, level);
        if let Some(changed) = self.living(id, uuid, connection).back(level) {
            if changed.game_mode != self.game_mode {
                self.game_mode_changed(changed.game_mode);
            }
            if !changed.moved.is_empty()
                && let Some(entity) = level.entities.store.get(id)
            {
                let mut body = body_of(&entity);
                let sink = std::sync::Arc::clone(&self.connection.sink);
                apply_moves(
                    changed.moved,
                    &mut self.connection.movement,
                    &mut body,
                    sink.as_ref(),
                );
            }
        }
        result
    }

    /// [`Self::acting`] for events that lend nothing themselves: their handlers read this
    /// player, with its inventory, in `level`.
    pub fn lend_to<R>(
        &mut self,
        level: &mut Level,
        id: EntityId,
        f: impl FnOnce(&mut Level) -> R,
    ) -> R {
        self.acting(level, id, |p, level| {
            with_inventory(&mut p.inventory, level, false, f)
        })
    }

    fn living(&mut self, entity: EntityId, uuid: u128, connection: LentConnection) -> Living<'_> {
        Living {
            entity,
            uuid,
            selected: self.inventory.selected,
            survival: &mut self.survival,
            stats: Some(&mut self.stats),
            recipe_book: Some(&mut self.recipe_book),
            game_mode: self.game_mode,
            on_ground: None,
            connection,
        }
    }

    /// Takes over the game mode a handler set on the lent data (its abilities and packets are
    /// done, [`crate::hooks::LentPlay::set_game_mode`]).
    pub fn game_mode_changed(&mut self, mode: GameMode) {
        self.previous_game_mode = Some(self.game_mode);
        self.game_mode = mode;
        self.connection.movement.dropped_position_ticks = 0;
    }
}

fn body_of(entity: &hybrid_world::entity::EntityRef<'_>) -> Body {
    let (flags, rot) = (entity.flags(), entity.rot());
    Body {
        pos: entity.pos(),
        velocity: entity.velocity(),
        y_rot: rot.y_rot,
        x_rot: rot.x_rot,
        on_ground: flags.contains(EntityFlags::ON_GROUND),
        horizontal_collision: false,
        fall_flying: flags.contains(EntityFlags::FALL_FLYING),
    }
}

/// `ServerGamePacketListenerImpl.teleport` of the places the handlers teleported the player to
/// (its entity stands at the last one).
pub(crate) fn apply_moves(
    moved: Vec<Place>,
    movement: &mut Movement,
    body: &mut Body,
    sink: &dyn PacketSink,
) {
    for place in moved {
        movement.teleport(body, place.vec(), place.yaw, place.pitch, sink);
        movement.reset_position(body.pos);
        movement.floating.reset_ticks();
        body.on_ground = !body.fall_flying;
    }
}

impl<T: ActingMenu> crate::hooks::LentPlay for T {
    fn world(&self) -> HookWorld<'_> {
        let (level, inventory) = ActingMenu::world(self);
        let world = HookWorld::of(level);
        let Some(acting) = level.entities.acting.as_deref() else {
            return world;
        };
        world
            .with_player(acting.uuid, inventory)
            .with_attributes(Some(LentAttributes {
                selected: inventory.selected,
                ..acting.attributes()
            }))
    }

    fn level_mut(&mut self) -> Option<&mut Level> {
        Some(self.world_mut().0)
    }

    fn inventory_mut(&mut self) -> &mut PlayerInventory {
        self.world_mut().1
    }

    fn level_and_inventory(&mut self) -> Option<(&mut Level, &mut PlayerInventory)> {
        Some(self.world_mut())
    }

    fn survival_mut(&mut self) -> Option<&mut Survival> {
        let acting = self.world_mut().0.entities.acting.as_deref_mut()?;
        Some(&mut acting.survival)
    }

    fn add_effect(&mut self, new: crate::effect::EffectInstance) -> Option<bool> {
        let (level, inventory) = self.world_mut();
        let id = level.entities.acting.as_deref()?.entity;
        Some(with_inventory(inventory, level, T::MENU_OUT, |level| {
            add_effect(level, id, new)
        }))
    }

    fn with_survival(&mut self, f: &mut dyn FnMut(&crate::state::Entities, &mut Survival)) -> bool {
        // Nested events read no survival data then, rather than an empty one.
        let level = self.world_mut().0;
        let Some(mut acting) = level.entities.acting.take() else {
            return false;
        };
        f(&level.entities, &mut acting.survival);
        level.entities.acting = Some(acting);
        true
    }

    fn teleport(&mut self, to: Place) -> bool {
        let world = crate::hooks::LentPlay::world(self);
        let (Some(level), Some(attributes)) = (world.level, world.attributes) else {
            return false;
        };
        let Some(id) = level.entities.player_by_uuid(attributes.uuid) else {
            return false;
        };
        let hooks = level.hooks_for(EventKind::PlayerTeleport);
        let hooks = hooks.as_deref().map(|h| -> &dyn GameHooks { h });
        let cause = crate::hooks::codes::teleport_cause::PLUGIN;
        let Some(place) = super::teleport_event(hooks, world, id, cause, to) else {
            return false;
        };
        place.world.is_none() && self.world_mut().0.move_acting(id, &place)
    }

    fn set_flight(&mut self, mayfly: bool, flying: bool) -> bool {
        let Some(acting) = self.world_mut().0.entities.acting.as_deref_mut() else {
            return false;
        };
        acting.survival.abilities.mayfly = mayfly;
        acting.survival.flying = flying;
        acting.connection.flying = flying;
        true
    }

    fn sets_game_mode(&self) -> bool {
        ActingMenu::world(self).0.entities.acting.is_some()
    }

    fn set_game_mode(
        &mut self,
        mode: GameMode,
        sink: &dyn PacketSink,
        broadcast: &mut dyn FnMut(),
    ) -> bool {
        let level = self.world_mut().0;
        let Some(id) = level.entities.acting.as_deref().map(|a| a.entity) else {
            return false;
        };
        let near_ground = mode != GameMode::Spectator && super::in_range_of_ground(level, id);
        let Some(acting) = level.entities.acting.as_deref_mut() else {
            return false;
        };
        acting.survival.flying = acting.connection.flying;
        super::change_game_mode(&mut acting.survival, sink, mode, near_ground, || {
            broadcast();
        });
        acting.connection.flying = acting.survival.flying;
        acting.game_mode = mode;
        true
    }

    fn discover(&mut self, _key: &str, _unlock: bool) -> Option<bool> {
        None
    }

    fn known_recipes(&self, out: &mut dyn FnMut(&str)) {
        let level = ActingMenu::world(self).0;
        if let Some(book) = level
            .entities
            .acting
            .as_deref()
            .and_then(|a| a.recipe_book.as_ref())
        {
            book.known().for_each(out);
        }
    }

    fn break_block(&mut self, _player: u128, _pos: hybrid_base::BlockPos) -> Option<bool> {
        None
    }
}

/// `addEffect` of a plugin on the player whose living data is in `level`.
pub(crate) fn add_effect(
    level: &mut Level,
    id: EntityId,
    new: crate::effect::EffectInstance,
) -> bool {
    let data = level.game_data_arc().cloned();
    crate::effect::add_queued_by_plugin(data.as_deref(), &mut level.entities, id, new)
}

impl Level {
    /// Moves the acting player `id` to `place` now; its connection follows ([`apply_moves`]).
    fn move_acting(&mut self, id: EntityId, place: &Place) -> bool {
        let Some((pos, yaw, pitch)) = super::movement::checked_place(place) else {
            return false;
        };
        let entities = &mut *self.entities;
        let (Some(acting), Some(mut entity)) =
            (entities.acting.as_deref_mut(), entities.store.get_mut(id))
        else {
            return false;
        };
        entity.set_pos(pos);
        entity.set_rot(Rotation {
            y_rot: yaw,
            x_rot: pitch,
            y_head_rot: yaw,
        });
        entity.set_old_pos();
        entity.set_velocity(Vec3::ZERO);
        let connection = &mut acting.connection;
        connection.next_teleport = super::movement::next_teleport(connection.next_teleport);
        connection.teleport = Some(connection.next_teleport);
        acting.survival.teleported();
        acting.moved.push(Place {
            world: None,
            pos: [pos.x, pos.y, pos.z],
            yaw,
            pitch,
        });
        true
    }
}

/// The player's own inventory menu with its level, for the events of its clicks and its close.
pub(crate) struct OwnMenu<'a> {
    pub inventory: &'a mut PlayerInventory,
    pub level: &'a mut Level,
}

impl ActingMenu for OwnMenu<'_> {
    const MENU_OUT: bool = false;

    fn world(&self) -> (&Level, &PlayerInventory) {
        (self.level, self.inventory)
    }

    fn world_mut(&mut self) -> (&mut Level, &mut PlayerInventory) {
        (self.level, self.inventory)
    }
}

impl crate::hooks::LentMenu for OwnMenu<'_> {
    fn inventory(&self) -> &PlayerInventory {
        self.inventory
    }

    fn inventory_mut(&mut self) -> &mut PlayerInventory {
        self.inventory
    }

    fn slots(&self) -> &dyn crate::menu::MenuSlots {
        self.inventory
    }

    fn slots_mut(&mut self) -> &mut dyn crate::menu::MenuSlots {
        self.inventory
    }

    fn level(&self) -> Option<&Level> {
        Some(self.level)
    }

    fn level_mut(&mut self) -> Option<&mut Level> {
        Some(self.level)
    }

    fn play(&self) -> Option<&dyn crate::hooks::LentPlay> {
        self.level.entities.acting.is_some().then_some(self)
    }

    fn play_mut(&mut self) -> Option<&mut dyn crate::hooks::LentPlay> {
        self.level.entities.acting.is_some().then_some(self)
    }
}
