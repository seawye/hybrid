//! The player kind: what a player entity holds besides its core columns, its connection, the
//! play packet handlers, movement validation and chunk sending.

// SEC-07: packet handler modules of the game deny the lints of the input-handling crates.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions
)]

pub(crate) mod acting;
pub(crate) mod actor;
use crate::state::player::admin;
use hybrid_data::names;
pub(crate) mod chat;
pub(crate) mod chorus;
pub(crate) mod chunks;
pub(crate) mod connection;
pub(crate) mod data_sync;
pub(crate) mod dropping;
pub(crate) use crate::edge;
pub(crate) mod encode;
pub(crate) mod floating;
pub(crate) mod item_use;
pub(crate) mod items;
pub(crate) mod join;
pub(crate) mod language;
pub(crate) mod mining;
pub(crate) mod movement;
pub(crate) mod play;
pub(crate) use crate::sink;
pub(crate) mod spectator;
pub mod using;
pub(crate) mod world;

pub use acting::Acting;
pub use actor::player_actor;
pub use chat::{
    ChainError, ChatInbox, ChatMessage, ChatSettings, MessageBody, MessageChain, ServicesKeys,
    is_chat_message_illegal, now_millis,
};
pub use chorus::apply_pending_teleports;
pub use connection::RESUME_ROUNDS;
pub use connection::input_class;
pub use data_sync::{DataSync, SentData};
pub use dropping::{Dropped, after_drop_event, drop_event, drop_in_level, take_back_drop};
pub use encode::{EQUIPMENT_SLOTS, all_entity_data, encode_update, encode_update_with, pose_id};
pub use floating::{float_tick, may_fly};
pub use item_use::{
    attack_entity, hurt_vehicle, is_on_cooldown, use_item, use_item_on, uses_entities_on_block,
};
pub use items::Instrument;
pub(crate) use join::change_game_mode;
pub use join::{
    InfoEntry, LevelInfo, LevelPackets, display_name, game_mode_name, in_range_of_ground,
    joined_message, left_message, player_info_add, player_info_remove, send_abilities,
    send_level_info, send_login, send_spawn_position, set_game_mode, spawn_info, team_display_name,
};
pub use language::install_language;
pub use mining::{destroy_progress, progress_with};
pub use movement::{MovesAhead, rotate_delta, teleport_event, teleport_within_world};
pub use play::{
    Actor, DigState, PlayContext, Swing, block_pos_of, direction_wrapped, interaction_ranges,
    own_mining, throw_item, throw_item_event, throw_motion,
};
pub use spectator::{set_camera, spectate, tick as spectator_tick};
pub use world::{PlayLevel, SoundSource};

pub use chunks::{ChunkSource, PlayerChunks};
pub use connection::{
    AdminRequest, AttackPose, ChatContext, ChatRequest, Connection, EntityAction, Handled, HeldAt,
    PlayerChatState, PlayerState, RecordedPlay, SignedCommand, VehicleInput, client_options,
    client_options_event, effective_view_distance,
};
pub use movement::{Body, Kick, MoveContext, MoveRequest, Movement};
pub use sink::PacketSink;

pub use crate::player_size::{dimensions, eye_height, player_eye_height, scaled_dimensions};
use hybrid_base::ChunkPos;
use hybrid_config::GameMode;
pub use hybrid_protocol::packets::common::ChatVisibility;
#[cfg(test)]
use hybrid_world::entity::Pose;

pub use crate::state::player::{ChunkView, ClientInformation, MainHand, PlayerData};
pub use crate::state::profile::{GameProfile, ProfileProperty};

impl Default for ClientInformation {
    /// Vanilla's `ClientInformation.createDefault()`.
    fn default() -> Self {
        ClientInformation {
            language: "en_us".to_owned(),
            view_distance: 2,
            model_customisation: 0,
            main_hand: MainHand::Right,
            allows_listing: false,
            chat_visibility: ChatVisibility::Full,
            chat_colors: true,
            text_filtering: false,
            particle_status: hybrid_protocol::packets::common::ParticleStatus::All,
        }
    }
}

/// A sink that drops everything ([`PlayerData::placeholder`]).
pub(crate) struct NoSink;

impl sink::PacketSink for NoSink {
    fn send_body(&self, _: Vec<u8>) -> bool {
        false
    }
    fn send_shared(&self, _: &std::sync::Arc<hybrid_protocol::SharedPacket>) -> bool {
        false
    }
    fn close(&self) {}
    fn is_closed(&self) -> bool {
        true
    }
    fn latency_ms(&self) -> u32 {
        0
    }
}

impl PlayerData {
    /// `isSpectator()` as the world around the player sees it: mobs, block triggers,
    /// vibrations and other entities ignore a spectator.
    #[inline]
    pub fn unseen(&self) -> bool {
        self.game_mode == GameMode::Spectator
    }

    /// Takes the world actions of the player's moves.
    pub fn take_world_actions(&mut self) -> impl Iterator<Item = crate::mob::WorldAction> + '_ {
        self.survival.world_actions.drain(..)
    }

    /// [`PlayerData::unseen`] or in creative mode (`NO_CREATIVE_OR_SPECTATOR` negated).
    #[inline]
    pub fn unseen_or_creative(&self) -> bool {
        self.game_mode == GameMode::Creative || self.unseen()
    }

    /// Publish hand changes for concurrent packet callbacks at the same time as the
    /// owner changes item use, including forced stops.
    pub(crate) fn set_using_item(&mut self, item: Option<using::UsingItem>) {
        self.survival.using_item = item;
        self.connection.presence.item_use.store(
            using::living_flags(item),
            std::sync::atomic::Ordering::Release,
        );
    }

    /// `restoreFrom` after a death, with `keep_rule` the `keepInventory` game rule (a plugin's
    /// choice at death wins, spectators always keep). Without keeping, the new player starts
    /// empty (no `transferInventoryXpAndScore`), also of what reached the inventory on the
    /// death screen.
    pub fn restore_after_death(&mut self, keep_rule: bool) {
        self.clear_unkept_inventory(keep_rule);
        self.restore_all_but_inventory(keep_rule);
    }

    fn keeps_inventory(&self, keep_rule: bool) -> bool {
        self.survival.keep_inventory_override.unwrap_or(keep_rule)
            || self.game_mode == GameMode::Spectator
    }

    /// The first half of [`Self::restore_after_death`]: empties the inventory unless the
    /// player keeps it. Plugins may fill it again before the second half.
    pub fn clear_unkept_inventory(&mut self, keep_rule: bool) {
        if !self.keeps_inventory(keep_rule) {
            let inventory = &mut self.inventory;
            inventory.items.fill(crate::item::ItemStack::EMPTY);
            inventory.armor.fill(crate::item::ItemStack::EMPTY);
            inventory.offhand = crate::item::ItemStack::EMPTY;
            inventory.body = crate::item::ItemStack::EMPTY;
            inventory.saddle = crate::item::ItemStack::EMPTY;
        }
    }

    /// The second half of [`Self::restore_after_death`].
    pub fn restore_all_but_inventory(&mut self, keep_rule: bool) {
        self.survival = self.survival.respawned(self.keeps_inventory(keep_rule));
        self.set_using_item(None);
    }

    /// The data of no player, to hold a player's row while its own data is out (see
    /// [`crate::survival::player::PlayerLend`]); nobody reads it.
    pub fn placeholder() -> PlayerData {
        let (_tx, inbound) = hybrid_protocol::inbound_queue(1);
        PlayerData {
            profile: GameProfile::default(),
            game_mode: GameMode::Survival,
            previous_game_mode: None,
            client: ClientInformation::default(),
            chunk_view: ChunkView {
                center: ChunkPos::new(0, 0),
                view_distance: 0,
            },
            connection: Connection::new(
                std::sync::Arc::new(NoSink),
                inbound,
                hybrid_base::Vec3::ZERO,
                true,
                true,
                &chat::ChatSettings::default(),
                std::sync::Arc::default(),
            ),
            inventory: crate::inventory::PlayerInventory::default(),
            last_equipment: std::array::from_fn(|_| crate::item::ItemStack::EMPTY),
            survival: crate::survival::player::Survival::default(),
            recipe_book: crate::recipe::book::PlayerRecipeBook::default(),
            post_effects: Vec::new(),
            stats: crate::stats::StatsCounter::default(),
            advancements: crate::advancements::PlayerAdvancements::load(
                std::sync::Arc::default(),
                None,
            ),
        }
    }

    /// `ServerPlayer.awardRecipes`: unlocks recipes (by id, e.g. `minecraft:torch`) and tells
    /// the client; the number of newly unlocked recipe displays. Unknown and special recipes
    /// are skipped. With `events`, what Bukkit's `PlayerRecipeDiscoverEvent`s of the recipes
    /// decided ([`recipe_discoveries`]; cancelled: it stays locked; it may hide the toast).
    pub fn unlock_recipes(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        events: Option<&Discoveries>,
        ids: &[&str],
    ) -> usize {
        let Some(data) = game_data else {
            return 0;
        };
        unlock_recipes(
            &mut self.recipe_book,
            &mut self.advancements,
            self.connection.sink.as_ref(),
            data,
            events,
            ids,
        )
    }

    /// Its attributes, survival data and connection fields for the view of an event while it
    /// is out of its world ([`crate::hooks::HookWorld::attributes`]).
    pub fn lent_attributes(&self, uuid: u128) -> crate::hooks::LentAttributes<'_> {
        lent_attributes(
            uuid,
            self.game_mode,
            &self.survival,
            &self.inventory,
            &self.connection,
        )
    }

    /// Whether an equipment slot's stack changed since the last [`Self::equipment_changes`].
    pub fn equipment_changed(&self) -> bool {
        (self.last_equipment.iter().zip(encode::EQUIPMENT_SLOTS))
            .any(|(last, slot)| !crate::item::matches(last, self.inventory.equipment(slot)))
    }

    /// `LivingEntity.detectEquipmentUpdates`: the equipment slots (ordinals) whose stack
    /// changed since the last call, with the new stack. With `events` (where plugins listen),
    /// Paper's `PlayerArmorChangeEvent` for each changed armour slot and then its
    /// `EntityEquipmentChangedEvent` of all of them go there, for
    /// [`EquipmentEvents::fire`].
    pub fn equipment_changes(
        &mut self,
        events: Option<(&dyn crate::hooks::GameHooks, &mut EquipmentEvents)>,
    ) -> Vec<(u8, crate::item::ItemStack)> {
        use crate::item::EquipmentSlot;
        let mut changed = Vec::new();
        let listened = crate::hooks::EventKind::EquipmentChange;
        let (wants_changed, mut events) = match events {
            Some((hooks, events)) => (hooks.wants(listened), Some(events)),
            None => (false, None),
        };
        for (last, slot) in self.last_equipment.iter_mut().zip(encode::EQUIPMENT_SLOTS) {
            let now = self.inventory.equipment(slot);
            if crate::item::matches(last, now) {
                continue;
            }
            let old = std::mem::replace(last, now.clone());
            // The inventory menu's slot of the armour piece.
            let menu_slot = match slot {
                EquipmentSlot::Head => 5,
                EquipmentSlot::Chest => 6,
                EquipmentSlot::Legs => 7,
                EquipmentSlot::Feet => 8,
                _ => -1,
            };
            if let Some(events) = events.as_deref_mut() {
                if menu_slot >= 0 {
                    events.armor.push((menu_slot, old.clone(), now.clone()));
                }
                if wants_changed {
                    events.changed.push((slot.ordinal(), old, now.clone()));
                }
            }
            changed.push((slot.ordinal(), now.clone()));
        }
        changed
    }

    /// `ServerPlayer.resetRecipes`: locks recipes and tells the client; the number of removed
    /// recipe displays.
    pub fn lock_recipes(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        ids: &[&str],
    ) -> usize {
        let Some(data) = game_data else {
            return 0;
        };
        lock_recipes(
            &mut self.recipe_book,
            self.connection.sink.as_ref(),
            data,
            ids,
        )
    }
}

/// The equipment events of [`PlayerData::equipment_changes`], fired after it in a world whose
/// handlers read the player: Paper fires them once `lastArmorItems` changed, which plugins do
/// not read, so they see the same state.
#[derive(Debug, Default)]
pub struct EquipmentEvents {
    /// Paper's `PlayerArmorChangeEvent`s: the inventory menu's slot, the stack before and now.
    armor: Vec<(i32, crate::item::ItemStack, crate::item::ItemStack)>,
    /// The slots of its `EntityEquipmentChangedEvent`.
    changed: Vec<crate::inventory_events::EquipmentChange>,
}

impl EquipmentEvents {
    /// Whether there is nothing to fire.
    pub fn is_empty(&self) -> bool {
        self.armor.is_empty() && self.changed.is_empty()
    }

    /// Fires them for the player `uuid`, its handlers reading `world`.
    pub fn fire(
        &self,
        hooks: &dyn crate::hooks::GameHooks,
        world: crate::hooks::HookWorld<'_>,
        uuid: u128,
    ) {
        let kind = crate::hooks::EventKind::ArmorChange;
        for (slot, old, now) in &self.armor {
            crate::inventory_events::slot_change(hooks, world, kind, uuid, *slot, old, now);
        }
        if !self.changed.is_empty() {
            let player = names::entity_type::PLAYER;
            crate::inventory_events::equipment_changed(hooks, world, uuid, player, &self.changed);
        }
    }
}

pub fn unlock_recipes(
    book: &mut crate::recipe::book::PlayerRecipeBook,
    advancements: &mut crate::advancements::PlayerAdvancements,
    sink: &dyn PacketSink,
    data: &hybrid_gamedata::GameData,
    events: Option<&Discoveries>,
    ids: &[&str],
) -> usize {
    let before: Vec<bool> = ids.iter().map(|id| book.contains(id)).collect();
    let discover = |id: &str, notify: bool| events.map_or(Some(notify), |d| d.of(id, notify));
    let (n, packet) = book.unlock(Some(data), &data.recipes.book, ids, discover);
    if let Some(packet) = packet {
        sink.send(&packet);
    }
    // `CriteriaTriggers.RECIPE_UNLOCKED` of every newly known recipe.
    for (id, known) in ids.iter().zip(before) {
        if !known && book.contains(id) {
            advancements.trigger(crate::state::advancements::trigger::Event::RecipeUnlocked(
                (*id).to_owned(),
            ));
        }
    }
    n
}

fn lock_recipes(
    book: &mut crate::recipe::book::PlayerRecipeBook,
    sink: &dyn PacketSink,
    data: &hybrid_gamedata::GameData,
    ids: &[&str],
) -> usize {
    let (n, packet) = book.lock(&data.recipes.book, ids);
    if let Some(packet) = packet {
        sink.send(&packet);
    }
    n
}

pub use crate::state::advancements::award::Discoveries;

/// Bukkit's `PlayerRecipeDiscoverEvent` of each recipe of `ids` the player `uuid` (its book:
/// `known`) does not know yet, in order, its handlers reading `world` with the player in it:
/// for [`PlayerData::unlock_recipes`]. Paper fires each one just before its recipe is added; here
/// the book reads as before the whole unlock.
pub fn recipe_discoveries(
    hooks: &dyn crate::hooks::GameHooks,
    world: crate::hooks::HookWorld<'_>,
    uuid: u128,
    known: &crate::recipe::book::PlayerRecipeBook,
    data: &hybrid_gamedata::GameData,
    ids: &[&str],
) -> Discoveries {
    let book = &data.recipes.book;
    let mut found = Discoveries::default();
    for &id in ids {
        if known.contains(id) || !book.contains(id) || found.0.contains_key(id) {
            continue;
        }
        let notify =
            crate::inventory_events::recipe_discover(hooks, world, uuid, id, book.notifies(id));
        found.0.insert(Box::from(id), notify);
    }
    found
}

/// What the events of a player's changes read: the world with the player in it.
pub trait EventWorld {
    /// The entities, with the player.
    fn entities(&self) -> &crate::state::Entities;
    /// The entities to change the player.
    fn entities_mut(&mut self) -> &mut crate::state::Entities;
    /// The view of the handlers.
    fn hook_world(&self) -> crate::hooks::HookWorld<'_>;
}

impl EventWorld for crate::state::Level {
    fn entities(&self) -> &crate::state::Entities {
        &self.entities
    }

    fn entities_mut(&mut self) -> &mut crate::state::Entities {
        &mut self.entities
    }

    fn hook_world(&self) -> crate::hooks::HookWorld<'_> {
        crate::hooks::HookWorld::of(self)
    }
}

impl EventWorld for crate::state::Entities {
    fn entities(&self) -> &crate::state::Entities {
        self
    }

    fn entities_mut(&mut self) -> &mut crate::state::Entities {
        self
    }

    fn hook_world(&self) -> crate::hooks::HookWorld<'_> {
        crate::hooks::HookWorld::entities(self)
    }
}

/// Runs `f` on the player `id` of `world` after Bukkit's `PlayerRecipeDiscoverEvent`s of
/// unlocking `recipes` fired with the player in the world where a plugin listens
/// ([`recipe_discoveries`]): `f` unlocks with them. `None` without such a player.
pub fn with_recipe_events<W: EventWorld + ?Sized, R>(
    world: &mut W,
    id: hybrid_world::entity::EntityId,
    game_data: Option<&hybrid_gamedata::GameData>,
    recipes: &[&str],
    f: impl FnOnce(&mut PlayerData, Option<&Discoveries>) -> R,
) -> Option<R> {
    let found = discoveries_of(&*world, id, game_data, recipes);
    let player = world.entities_mut().player_mut(id)?;
    Some(f(player, found.as_ref()))
}

/// [`recipe_discoveries`] of the player `id` of `world`, `None` where no plugin listens.
fn discoveries_of<W: EventWorld + ?Sized>(
    world: &W,
    id: hybrid_world::entity::EntityId,
    game_data: Option<&hybrid_gamedata::GameData>,
    recipes: &[&str],
) -> Option<Discoveries> {
    let entities = world.entities();
    if recipes.is_empty() {
        return None;
    }
    let hooks = entities.hooks_for(crate::hooks::EventKind::RecipeDiscover)?;
    let (data, uuid) = (game_data?, entities.store.get(id)?.uuid());
    let known = &entities.player(id)?.recipe_book;
    let hooks = plain_hooks(&*hooks);
    Some(recipe_discoveries(
        hooks,
        world.hook_world(),
        uuid,
        known,
        data,
        recipes,
    ))
}

/// `check_inventory` of the player `id` of `world`; where a plugin listens, Paper's
/// `PlayerInventorySlotChangeEvent`s fire after the check with the player in the world.
pub fn check_inventory_in<W: EventWorld + ?Sized>(
    world: &mut W,
    id: hybrid_world::entity::EntityId,
) {
    let hooks = world
        .entities()
        .hooks_for(crate::hooks::EventKind::InventorySlotChange);
    let Some(p) = world.entities_mut().player_mut(id) else {
        return;
    };
    let Some(hooks) = hooks else {
        p.advancements.check_inventory(&p.inventory, None);
        return;
    };
    let mut changes = p.advancements.inventory_changes(&p.inventory);
    if changes.is_empty() {
        return;
    }
    let entities = world.entities();
    if let (Some(e), Some(p)) = (entities.store.get(id), entities.player(id)) {
        let uuid = e.uuid();
        let view = world.hook_world().with_player(uuid, &p.inventory);
        crate::advancements::fire_slot_changes(
            plain_hooks(&*hooks),
            view,
            uuid,
            &p.inventory,
            &mut changes,
        );
    }
    if let Some(p) = world.entities_mut().player_mut(id) {
        p.advancements.inventory_changed(&p.inventory, &changes);
    }
}

/// [`PlayerData::lent_attributes`] of a player's parts.
pub fn lent_attributes<'a>(
    uuid: u128,
    game_mode: GameMode,
    survival: &'a crate::state::survival::player::Survival,
    inventory: &crate::inventory::PlayerInventory,
    connection: &Connection,
) -> crate::hooks::LentAttributes<'a> {
    crate::hooks::LentAttributes {
        uuid,
        own: &survival.effects.modifiers,
        equipment: &survival.equipment_modifiers,
        survival,
        game_mode,
        selected: inventory.selected,
        on_ground: None,
        connection: crate::hooks::LentConnection::new(connection, survival.flying),
        stats: None,
    }
}

/// `check_inventory` of a player (`uuid`, its `inventory` and `advancements`) while it is out
/// of its world: Paper's `PlayerInventorySlotChangeEvent`s fire after the check, their handlers
/// reading `world` with the player's inventory and `attributes` lent.
pub fn check_inventory_lent(
    advancements: &mut crate::advancements::PlayerAdvancements,
    inventory: &crate::inventory::PlayerInventory,
    (uuid, attributes): (u128, crate::hooks::LentAttributes<'_>),
    hooks: &dyn crate::hooks::GameHooks,
    world: crate::hooks::HookWorld<'_>,
) {
    let mut changes = advancements.inventory_changes(inventory);
    if changes.is_empty() {
        return;
    }
    let view = world
        .with_player(uuid, inventory)
        .with_attributes(Some(attributes));
    crate::advancements::fire_slot_changes(hooks, view, uuid, inventory, &mut changes);
    advancements.inventory_changed(inventory, &changes);
}

/// `containerMenu.broadcastChanges` of a player: sends the changed slots, then the inventory's
/// container listener (`slotChanged`) checks `inventory_changed` at once and fires
/// `INVENTORY_SLOT_CHANGE`. With a container open, the inventory menu is not the
/// `containerMenu`: the open menu's broadcast in the player's tick sends the change.
pub fn sync_inventory(entities: &mut crate::state::Entities, id: hybrid_world::entity::EntityId) {
    if entities
        .player(id)
        .is_some_and(|p| p.inventory.container.is_none())
    {
        send_inventory(entities, id);
    }
    check_inventory_in(entities, id);
}

/// The slot packets of what a plugin put into a player's inventory, as Paper's
/// `CraftInventoryPlayer.setItem` sends them: the inventory's container listener
/// (`INVENTORY_SLOT_CHANGE`) notices the change in the player's next tick.
pub fn send_inventory(entities: &mut crate::state::Entities, id: hybrid_world::entity::EntityId) {
    if let Some(p) = entities.player_mut(id) {
        let sink = std::sync::Arc::clone(&p.connection.sink);
        p.inventory.broadcast_changes(sink.as_ref());
    }
}

/// The hooks without the `Send` bound.
fn plain_hooks(h: &(dyn crate::hooks::GameHooks + Send)) -> &dyn crate::hooks::GameHooks {
    h
}

pub use crate::gameplay_events::player_event;
/// What a player picks with a middle click: a block or an entity.
#[derive(Debug, Clone, Copy)]
pub enum Picked {
    /// The block at the position (`PLAYER_PICK_BLOCK`).
    Block(hybrid_base::BlockPos),
    /// The entity of the UUID and its type (`PLAYER_PICK_ENTITY`).
    Entity(u128, hybrid_data::entity::EntityTypeId),
}

/// Paper's `PlayerPickBlockEvent` and `PlayerPickEntityEvent` (`tryPickItem`) of `player`
/// picking `stack` into the `slots` of [`crate::inventory::PlayerInventory::pick_slots`]: the
/// slots to use as the handlers left them, `None` when cancelled. Without a listener the slots
/// as they are, after one check.
#[allow(clippy::too_many_arguments, reason = "the event's fields")]
pub fn pick_event(
    hooks: &dyn crate::hooks::GameHooks,
    player: u128,
    picked: Picked,
    stack: &crate::item::ItemStack,
    include_data: bool,
    slots: (usize, Option<usize>),
    dispatch: impl FnOnce(&mut crate::hooks::Event),
) -> Option<(usize, Option<usize>)> {
    let kind = match picked {
        Picked::Block(_) => crate::hooks::EventKind::PlayerPickBlock,
        Picked::Entity(..) => crate::hooks::EventKind::PlayerPickEntity,
    };
    if !hooks.wants(kind) {
        return Some(slots);
    }
    let mut event = crate::hooks::Event {
        entity: player,
        entity_type: names::entity_type::PLAYER.to_owned(),
        player,
        item: crate::hooks::item_snbt(stack),
        flags: u32::from(include_data),
        value: i64::try_from(slots.0).unwrap_or(0),
        extra: slots.1.and_then(|s| i64::try_from(s).ok()).unwrap_or(-1),
        ..crate::hooks::Event::new(kind)
    };
    match picked {
        Picked::Block(pos) => event.pos = pos,
        Picked::Entity(uuid, kind) => {
            event.other = uuid;
            kind.name().clone_into(&mut event.other_type);
        }
    }
    dispatch(&mut event);
    if event.cancelled {
        return None;
    }
    let target = usize::try_from(event.value).unwrap_or(usize::MAX);
    Some((target, usize::try_from(event.extra).ok()))
}

/// Paper's `PlayerLocaleChangeEvent` (`ServerPlayer.updateOptions`): the client reported
/// another language than before (`PLAYER_LOCALE_CHANGE`).
pub fn locale_change(
    level: &crate::state::Level,
    player: u128,
    before: &ClientInformation,
    state: &PlayerState,
) {
    let kind = crate::hooks::EventKind::PlayerLocaleChange;
    if let Some(client) = &state.client
        && client.language != before.language
        && let Some(hooks) = level.hooks_for(kind)
    {
        let world = crate::hooks::HookWorld::of(level);
        player_event(&*hooks, world, kind, player, |e| {
            e.key.clone_from(&client.language);
        });
    }
}

#[cfg(feature = "embedding")]
pub use language::retire;

#[cfg(test)]
mod eye_tests {
    use super::*;

    /// `getEyeHeight` scales with `minecraft:scale` instead of falling into a smaller pose's
    /// eye height; sleeping and dying keep their fixed eyes (#479).
    #[test]
    fn eye_height_follows_pose_and_scale() {
        assert_eq!(eye_height(Pose::Standing, 1.0), f64::from(1.62f32));
        assert_eq!(eye_height(Pose::Standing, 0.5), f64::from(1.62f32 * 0.5));
        assert_eq!(eye_height(Pose::Crouching, 2.0), f64::from(1.27f32 * 2.0));
        assert_eq!(eye_height(Pose::Swimming, 0.25), f64::from(0.4f32 * 0.25));
        assert_eq!(eye_height(Pose::Sleeping, 3.0), f64::from(0.2f32));
        assert_eq!(eye_height(Pose::Dying, 0.5), f64::from(1.62f32));
    }
}
