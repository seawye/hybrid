use crate::event::{Death, Dying, Event, FishCatch, GoalAction, GoalMob, PhysicsEntry, codes};
use crate::event::{EventKind, item_snbt};
use crate::state::callback::{World, WorldTypes};
use hybrid_base::BlockPos;
use hybrid_data::block::BlockState;
use hybrid_data::names;

/// The state a damage site can release while listeners run.
pub enum DamageWorld<'a, C: WorldTypes = World> {
    /// Outside a tick the caller can put all entities back and release the level.
    Level(&'a mut C::Level),
    /// During simulation the blocks are shared and only the entities are exclusive.
    Split(Option<&'a C::Level>, &'a mut C::Entities),
    /// No exclusive access at this site.
    Read(HookWorld<'a, C>),
}

/// What plugins may read of the event's world while a hook runs: its blocks and its entities,
/// as far as the hook site can lend them (entities may be taken out of the level while mobs
/// tick). The server answers plugin reads from it; writes wait as before.
pub struct HookWorld<'a, C: WorldTypes = World> {
    /// The level (blocks, block entities, biomes; its entities unless [`Self::entities`] is set).
    pub level: Option<&'a C::Level>,
    /// The entities, when they are not (only) in `level`.
    pub entities: Option<&'a C::Entities>,
    /// The acting player (UUID) and its inventory, which is out of the level while its own
    /// packets are handled: plugins read its slots from here.
    pub player: Option<(u128, &'a crate::state::inventory::PlayerInventory)>,
    /// The acting player's attribute modifiers, out of the level with it while its own packets
    /// are handled: plugins read its attributes from here.
    pub attributes: Option<LentAttributes<'a, C>>,
    /// The entity of the event while the site holds its current values outside the store (its
    /// tick writes them back afterwards): plugins read its place and motion from here.
    pub held: Option<&'a HeldEntity>,
}

/// The current place and motion of an entity a hook site holds outside the store during its
/// event ([`HookWorld::held`]); the store has the values from before the site's step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldEntity {
    /// Its UUID.
    pub uuid: u128,
    /// Its position.
    pub pos: hybrid_base::Vec3,
    /// Its motion.
    pub velocity: hybrid_base::Vec3,
}

impl<C: WorldTypes> Copy for HookWorld<'_, C> {}

impl<C: WorldTypes> Clone for HookWorld<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: WorldTypes> Default for HookWorld<'_, C> {
    fn default() -> Self {
        Self {
            level: None,
            entities: None,
            player: None,
            attributes: None,
            held: None,
        }
    }
}

/// A player's own attribute modifiers (effects, plugins) and its equipment's, lent to the
/// hooks of its own actions.
#[derive(Debug)]
pub struct LentAttributes<'a, C: WorldTypes = World> {
    /// The player's UUID.
    pub uuid: u128,
    /// Its own modifiers and attribute bases.
    pub own: &'a hybrid_item::effect::attribute::Modifiers,
    /// The modifiers of its equipment.
    pub equipment: &'a hybrid_item::effect::attribute::Modifiers,
    /// Current survival data, including food, experience and the respawn point.
    pub survival: &'a C::Survival,
    /// Current game mode.
    pub game_mode: hybrid_config::GameMode,
    /// Currently selected hotbar slot.
    pub selected: usize,
    /// Whether its packets left it on the ground; `None`: as its entity has it.
    pub on_ground: Option<bool>,
    /// Connection fields lent by the packet handler.
    pub connection: LentConnection,
    /// The acting player's live statistics while handling its packets.
    pub stats: Option<&'a dyn LentStats>,
}

impl<C: WorldTypes> Copy for LentAttributes<'_, C> {}

impl<C: WorldTypes> Clone for LentAttributes<'_, C> {
    fn clone(&self) -> Self {
        *self
    }
}

/// The acting player's connection fields while the connection handles its own packets.
#[derive(Clone, Copy, Debug)]
pub struct LentConnection {
    /// Last accepted movement keys.
    pub input: hybrid_protocol::packets::play::serverbound::Input,
    /// Current flight state, including changes in this packet batch.
    pub flying: bool,
    /// Teleport awaiting confirmation.
    pub teleport: Option<i32>,
    /// The id of the connection's last teleport: the next one follows it.
    pub next_teleport: i32,
    /// Whether the client has loaded the world.
    pub loaded: bool,
    /// Personal view distance override.
    pub view_distance: Option<u8>,
    /// Personal simulation distance override.
    pub simulation_distance: Option<u8>,
}

/// Access to the statistics held by a play handler during a synchronous plugin call.
pub trait LentStats: std::fmt::Debug {
    fn get(&self, stat: crate::stats::Stat) -> i32;
    fn set(&self, stat: crate::stats::Stat, value: i32);
}

/// How a player places a block ([`GameHooks::block_place`]).
#[derive(Clone, Copy, Debug)]
pub struct BlockPlaced<'a> {
    /// The block it is placed against.
    pub against: BlockPos,
    /// The hand (0 main, 1 off).
    pub hand: u32,
    /// The item placed, before it is used up.
    pub item: &'a crate::item::ItemStack,
}

/// The acting player's inventory and open menu, lent to the plugins of its own click
/// ([`GameHooks::event_lent`]): their reads see the live stacks and their writes change them
/// at once, before the click goes on (as on Paper).
pub trait LentMenu<C: WorldTypes = World> {
    /// The player's inventory.
    fn inventory(&self) -> &crate::state::inventory::PlayerInventory;
    /// The player's inventory, to change.
    fn inventory_mut(&mut self) -> &mut crate::state::inventory::PlayerInventory;
    /// The slots of the open menu (the inventory menu when no container is open).
    fn slots(&self) -> &dyn crate::state::inventory::MenuSlots;
    /// The slots of the open menu, to change.
    fn slots_mut(&mut self) -> &mut dyn crate::state::inventory::MenuSlots;
    /// A plugin merchant's offers, including uses, while its menu is outside the inventory.
    fn own_offers(&self) -> Option<&hybrid_gamedata::trading::MerchantOffers> {
        None
    }
    /// The owner and pane of a second player's storage shown by the menu.
    fn storage_owner(&self) -> Option<(u128, bool)> {
        None
    }

    /// The player's level, when the lent menu holds it (an open container's view): what the
    /// handlers read of the world besides [`HookWorld`].
    fn level(&self) -> Option<&C::Level> {
        None
    }
    /// The player's level to change, when the lent menu holds it: plugin block, block entity
    /// and block container writes inside the click apply at once. The click re-checks the
    /// menu afterwards when they did ([`crate::state::Level::plugin_writes`]).
    fn level_mut(&mut self) -> Option<&mut C::Level> {
        None
    }

    /// The acting player itself, while its living data is in the lent level
    /// (`Entities::acting`).
    fn play(&self) -> Option<&dyn LentPlay<C>> {
        None
    }
    /// The acting player itself, to change.
    fn play_mut(&mut self) -> Option<&mut dyn LentPlay<C>> {
        None
    }
}

/// Exclusive access to the acting player while a synchronous action is suspended.
pub trait LentPlay<C: WorldTypes = World> {
    /// The current view, including the inventory outside the level.
    fn world(&self) -> HookWorld<'_, C>;
    /// The world of this player.
    fn level_mut(&mut self) -> Option<&mut C::Level>;
    /// The inventory of the acting player.
    fn inventory_mut(&mut self) -> &mut crate::state::inventory::PlayerInventory;
    /// Joint access for a drop that removes the stack only if it can spawn.
    fn level_and_inventory(
        &mut self,
    ) -> Option<(&mut C::Level, &mut crate::state::inventory::PlayerInventory)>;
    /// The acting player's survival data for immediate property updates.
    fn survival_mut(&mut self) -> Option<&mut C::Survival>;
    /// `addEffect` of a plugin on the acting player, whose effect event's handlers read it.
    /// `None` without its survival data.
    fn add_effect(&mut self, new: hybrid_item::effect::EffectInstance) -> Option<bool>;
    /// Runs `f` with the entities visible to the event handlers of the acting player's changes
    /// and its survival data; `false` without them.
    fn with_survival(&mut self, f: &mut dyn FnMut(&C::Entities, &mut C::Survival)) -> bool;
    /// Move the packet's player and start the confirmation handshake immediately.
    fn teleport(&mut self, to: crate::event::Place) -> bool;
    /// Set both flight flags on the acting player and the suspended packet's view.
    /// Return `false` without changing either when this hook cannot update both.
    fn set_flight(&mut self, _mayfly: bool, _flying: bool) -> bool {
        false
    }
    /// Whether [`Self::set_game_mode`] changes the mode here.
    fn sets_game_mode(&self) -> bool {
        false
    }
    /// `ServerPlayer.setGameMode`, sent through `sink`; `broadcast` runs where Vanilla updates
    /// the tab list. A spectator's `stopRiding` and `stopUsingItem` are not done here. `false`
    /// where the change has to wait for the player's world.
    fn set_game_mode(
        &mut self,
        _mode: hybrid_config::GameMode,
        _sink: &dyn crate::sink::PacketSink,
        _broadcast: &mut dyn FnMut(),
    ) -> bool {
        false
    }
    /// Change the acting player's recipe book and notify the client.
    fn discover(&mut self, key: &str, unlock: bool) -> Option<bool>;
    /// Visit the recipes known by the acting player.
    fn known_recipes(&self, out: &mut dyn FnMut(&str));
    /// Break a loaded block once as `player`, without starting a dig or advancing time: the
    /// acting player, or another one whose data is in the level. `None` when it is not there.
    fn break_block(&mut self, player: u128, pos: BlockPos) -> Option<bool>;
}

/// What the handlers of an event may change through a [`LentLevel`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LentWrites {
    /// The caller has released the whole level, including the entities and players.
    WorldAndEntities,
    /// Blocks, block entities, block containers and the plugin data of loaded chunks. The
    /// site re-validates its running action when [`crate::state::Level::plugin_writes`] moved.
    World,
    /// Only the plugin data of loaded chunks (`Chunk.getPersistentDataContainer`), which the
    /// game never reads: the site's running action needs no re-validation, so any site that
    /// holds the level exclusively may lend it this way (block change and fluid flow events).
    /// Block writes stay `WRONG_OWNER`.
    PluginData,
}

/// A level a hook site lends writable to the handlers of one event
/// ([`GameHooks::event_level`]): plugin writes within
/// [`Self::writes`] apply at once, as on Paper. The site owns the level for the event and,
/// lending [`LentWrites::World`], re-validates its running action afterwards when
/// [`crate::state::Level::plugin_writes`] moved; nested events stay read-only.
pub struct LentLevel<'a, C: WorldTypes = World> {
    /// The level.
    pub level: &'a mut C::Level,
    /// What the handlers may change.
    pub writes: LentWrites,
    /// The acting player (UUID) and its inventory, out of the level while its own packets are
    /// handled: read only.
    pub player: Option<(u128, &'a crate::state::inventory::PlayerInventory)>,
    /// The acting player's attribute modifiers, out of the level with it.
    pub attributes: Option<LentAttributes<'a, C>>,
}

/// A plugin goal of one mob, run by the mob's goal selector like a Vanilla goal. Each call
/// gets the mob's tick (`t.id` is the mob): a goal with a context lends it to the plugin.
pub trait PluginGoal<C: WorldTypes = World>: Send + Sync + std::fmt::Debug {
    /// Priority (lower runs first).
    fn priority(&self) -> i32;
    /// `Goal.Flag` bits it controls ([`codes::goal_flag`]).
    fn flags(&self) -> u32;
    /// It belongs to the target selector.
    fn is_target(&self) -> bool;
    /// Its key (Paper's `GoalKey`) as `namespace:path`.
    fn key(&self) -> &str;
    /// Whether it should start.
    fn can_use(&self, t: &mut crate::state::callback::Tick<'_, '_, C>, mob: &GoalMob) -> bool;
    /// Whether it should go on.
    fn can_continue(&self, t: &mut crate::state::callback::Tick<'_, '_, C>, mob: &GoalMob) -> bool;
    /// It starts.
    fn start(&self, t: &mut crate::state::callback::Tick<'_, '_, C>, mob: &GoalMob);
    /// It stops.
    fn stop(&self, t: &mut crate::state::callback::Tick<'_, '_, C>, mob: &GoalMob);
    /// One tick.
    fn tick(&self, t: &mut crate::state::callback::Tick<'_, '_, C>, mob: &GoalMob) -> GoalAction;
}

/// What reduces a hit after the plugins' damage event (`LivingEntity.hurtServer` and
/// `actuallyHurt`), as the entity is when the event fires: the inputs of Bukkit's damage
/// modifiers. Only filled where a plugin listens; the damage type decides which of them apply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageReductions {
    /// Its enchantments' damage protection against the hit (`getDamageProtection`); 0 where the
    /// damage type bypasses enchantments or effects.
    pub protection: f32,
    /// `getArmorValue`.
    pub armor: f32,
    /// `ARMOR_TOUGHNESS`.
    pub toughness: f32,
    /// The amplifier of its Resistance effect, -1 for none.
    pub resistance: i32,
    /// `getAbsorptionAmount`.
    pub absorption: f32,
    /// Something on its head (`#damages_helmet` takes a quarter off).
    pub helmet: bool,
}

impl Default for DamageReductions {
    /// None of them: no armour, no Resistance.
    fn default() -> Self {
        DamageReductions {
            protection: 0.0,
            armor: 0.0,
            toughness: 0.0,
            resistance: -1,
            absorption: 0.0,
            helmet: false,
        }
    }
}

/// Game events the server forwards to plugins.
pub trait GameHooks<C: WorldTypes = World>: Sync {
    /// Whether a plugin listens to an event kind of [`Event`]. With no plugin at all the
    /// level holds no hooks, so this is only asked when plugins are loaded.
    fn wants(&self, _kind: EventKind) -> bool {
        false
    }

    /// Whether a plugin watches the removal of the entity `uuid`: its `REMOVE_FROM_WORLD`
    /// action is fired also when no plugin listens to [`EventKind::EntityWorldChange`].
    fn watches_removal(&self, _uuid: u128) -> bool {
        false
    }

    /// The flag the level's apply points check ([`crate::level::Level::plugin_safe_point`]):
    /// set while plugin writes wait for the world. Asked once when the hooks are installed.
    fn safe_point_flag(&self) -> Option<std::sync::Arc<std::sync::atomic::AtomicBool>> {
        None
    }

    /// The flag the world's phase boundaries check ([`crate::level::Level::plugin_phase_due`]):
    /// set while plugin writes wait for the whole world. Asked once when the hooks are installed.
    fn phase_flag(&self) -> Option<std::sync::Arc<std::sync::atomic::AtomicBool>> {
        None
    }

    /// An apply point of the world (`docs/architecture/plugin-world-access.md`): a step ended
    /// and `level` is the whole level again, writable; the writes plugins queued during the
    /// step apply now, except those to `held`, an entity the step still holds out of the level
    /// (the player whose packets are handled).
    fn safe_point(&self, _level: &mut C::Level, _held: Option<u128>) {}

    /// Runs `run`, a turn of a synchronous chunk load of `level`: it runs a chunk job on this
    /// thread or answers the threads that run them. Generator code in these jobs (generators,
    /// populators, structure events) reaches `level` meanwhile, in the middle of the step that
    /// loads, as far as it is loaded; what it writes waits for the next apply point.
    fn while_loading(&self, _level: &mut C::Level, run: &mut dyn FnMut()) {
        run();
    }

    /// Fires an event of the generic kinds; the handlers' changes are written back.
    fn event(&self, _world: HookWorld<'_, C>, _event: &mut Event) {}

    /// Fires an event with exclusive access to the world's live entities.
    fn event_entities(
        &self,
        level: Option<&C::Level>,
        entities: &mut C::Entities,
        event: &mut Event,
    ) {
        self.event(
            HookWorld {
                level,
                entities: Some(entities),
                ..HookWorld::default()
            },
            event,
        );
    }

    /// Fires a spawn, vehicle creation or launch event with the new entity's plugin data.
    fn event_spawn(
        &self,
        world: HookWorld<'_, C>,
        event: &mut Event,
        _data: &mut hybrid_nbt::Compound,
    ) {
        self.event(world, event);
    }

    /// Fires the `BLOCK_PHYSICS` events of one block change's neighbours (`entries`, in the
    /// order of their single events; `source` the state of the block that changed) in one
    /// call when the plugins take them as a batch, writing each outcome to its `cancelled`.
    /// `false` when they do not: nothing was fired, the caller fires the single events.
    fn physics_batch(
        &self,
        _world: HookWorld<'_, C>,
        _source: BlockState,
        _entries: &mut [PhysicsEntry],
    ) -> bool {
        false
    }

    /// [`Self::event`] of the player `player`'s own click: its inventory and open menu are
    /// lent to the handlers ([`LentMenu`]).
    fn event_lent(
        &self,
        world: HookWorld<'_, C>,
        event: &mut Event,
        _player: u128,
        _lent: &mut dyn LentMenu<C>,
    ) {
        self.event(world, event);
    }

    /// [`Self::event`] with the level lent writable ([`LentLevel`]). The default lends it
    /// read-only, as [`Self::event`].
    fn event_level(&self, lent: &mut LentLevel<'_, C>, event: &mut Event) {
        self.event(lent.hook_world(), event);
    }

    /// Record a transfer through shared slots under their lock. Must not invoke plugins.
    fn shared_inventory_changed(&self) {}

    /// Notify the global owner of a click parked on this player's shared plugin menu.
    fn queue_menu_click(&self, _player: u128) -> bool {
        false
    }

    /// How many changes plugins deferred on this thread so far (writes they could not make
    /// inside an event): a player's packet after which it changed ends the player's packets
    /// of the tick, so the next one sees the change.
    fn deferred_writes(&self) -> u64 {
        0
    }

    /// Whether writes of plugins to `player` wait for the end of its packets: a packet that
    /// changes its stacks or menu waits for them, so it does not act on what they replace.
    fn writes_wait(&self, _player: u128) -> bool {
        false
    }

    /// Paper's `PlayerAdvancementDoneEvent` of `player` completing `advancement`, whose chat
    /// announcement is `message` (JSON, empty for none): the announcement a handler set
    /// instead, `None` when none did.
    fn advancement_done(
        &self,
        _world: HookWorld<'_, C>,
        _player: u128,
        _advancement: &str,
        _message: &str,
    ) -> Option<crate::event::NewText> {
        None
    }

    /// Fires `event` when a plugin listens to its kind: whether it goes on (not cancelled).
    fn cancellable(&self, world: HookWorld<'_, C>, mut event: Event) -> bool {
        if !self.wants(event.kind) {
            return true;
        }
        self.event(world, &mut event);
        !event.cancelled
    }

    /// An entity is about to take `amount` damage of `damage_type` (e.g. `minecraft:fall`)
    /// from `attacker` (the responsible entity) and `direct` (e.g. its projectile);
    /// `reductions` are what reduces it afterwards. Returns the damage to apply, or `None` to
    /// cancel it.
    #[allow(clippy::too_many_arguments, reason = "one parameter per field")]
    fn entity_damage(
        &self,
        _world: DamageWorld<'_, C>,
        _entity: u128,
        _entity_type: &str,
        _damage_type: &str,
        amount: f32,
        _reductions: &DamageReductions,
        _attacker: Option<u128>,
        _direct: Option<u128>,
    ) -> Option<f32> {
        Some(amount)
    }

    /// A player action with its live world and inventory.
    fn event_play(&self, lent: &mut dyn LentPlay<C>, event: &mut Event) {
        self.event(lent.world(), event);
    }

    /// A player is about to place `state` at `pos` as `placed` says. `false` cancels it.
    fn block_place(
        &self,
        _play: &mut dyn LentPlay<C>,
        _player: u128,
        _pos: BlockPos,
        _state: BlockState,
        _placed: &BlockPlaced<'_>,
    ) -> bool {
        true
    }

    /// A player is about to throw or shoot a projectile of `projectile_type` (e.g.
    /// `minecraft:snowball`; Paper's `PlayerLaunchProjectileEvent`). `false` cancels it: the
    /// item stays.
    fn projectile_launch(
        &self,
        world: HookWorld<'_, C>,
        shooter: u128,
        projectile_type: &str,
    ) -> bool {
        self.cancellable(
            world,
            Event {
                entity: shooter,
                entity_type: names::entity_type::PLAYER.to_owned(),
                key: projectile_type.to_owned(),
                ..Event::new(EventKind::PlayerLaunchProjectile)
            },
        )
    }

    /// `entity` is about to die of damage a totem of undying (`death_protection`) can save
    /// from (Paper's `EntityResurrectEvent`); `cancelled` (no totem in a hand) when nothing
    /// saves it unless a plugin allows it. `false` lets it die.
    fn entity_resurrect(
        &self,
        world: HookWorld<'_, C>,
        entity: u128,
        entity_type: &str,
        cancelled: bool,
    ) -> bool {
        if !self.wants(EventKind::EntityResurrect) {
            return !cancelled;
        }
        let mut event = Event {
            entity,
            entity_type: entity_type.to_owned(),
            cancelled,
            ..Event::new(EventKind::EntityResurrect)
        };
        self.event(world, &mut event);
        !event.cancelled
    }

    /// A fishing rod action of `player` (Paper's `PlayerFishEvent`): `state` is `fishing`
    /// (the cast), `caught_entity`, `caught_fish`, `in_ground` or `reel_in`. `false` cancels
    /// it: no cast, or the bobber stays without pulling or loot. `catch` tells the bobber, the
    /// catch, the hand and the experience of a fish (changeable).
    fn player_fish(
        &self,
        world: HookWorld<'_, C>,
        player: u128,
        state: &str,
        catch: &mut FishCatch,
    ) -> bool {
        use codes::fish_state;
        let cause = match state {
            "caught_entity" => fish_state::CAUGHT_ENTITY,
            "caught_fish" => fish_state::CAUGHT_FISH,
            "in_ground" => fish_state::IN_GROUND,
            "reel_in" => fish_state::REEL_IN,
            _ => fish_state::FISHING,
        };
        if !self.wants(EventKind::PlayerFish) {
            return true;
        }
        let mut ev = Event {
            entity: player,
            entity_type: names::entity_type::PLAYER.to_owned(),
            cause,
            other: catch.hook,
            source: catch.caught,
            flags: catch.hand,
            value: i64::from(catch.experience),
            item: catch.item.as_ref().map(item_snbt).unwrap_or_default(),
            ..Event::new(EventKind::PlayerFish)
        };
        self.event(world, &mut ev);
        catch.experience = i32::try_from(ev.value.clamp(0, i64::from(i32::MAX))).unwrap_or(0);
        !ev.cancelled
    }

    /// `player` is about to dye the sheep `sheep` with the dye colour `color` (e.g. `lime`;
    /// Paper's `SheepDyeWoolEvent`). `false` cancels it: the dye stays.
    fn sheep_dye_wool(
        &self,
        world: HookWorld<'_, C>,
        sheep: u128,
        color: &str,
        player: u128,
    ) -> bool {
        self.cancellable(
            world,
            Event {
                entity: sheep,
                entity_type: names::entity_type::SHEEP.to_owned(),
                player,
                key: color.to_owned(),
                ..Event::new(EventKind::SheepDyeWool)
            },
        )
    }

    /// `entity` of `from_type` is about to turn into `to_type` (e.g. `minecraft:pig` into
    /// `minecraft:zombified_piglin`) for `reason` (`lightning`; Paper's
    /// `EntityTransformEvent`). `false` cancels it: the entity stays what it is.
    fn entity_transform(
        &self,
        world: HookWorld<'_, C>,
        entity: u128,
        from_type: &str,
        to_type: &str,
        reason: &str,
    ) -> bool {
        use codes::transform_reason;
        let cause = match reason {
            "lightning" => transform_reason::LIGHTNING,
            _ => transform_reason::UNKNOWN,
        };
        self.cancellable(
            world,
            Event {
                entity,
                entity_type: from_type.to_owned(),
                key: to_type.to_owned(),
                cause,
                ..Event::new(EventKind::EntityTransform)
            },
        )
    }

    /// A player is about to fall asleep in the bed `state` whose head is at `pos`. `false`
    /// cancels it (the respawn point a bed sets is already set).
    fn bed_enter(&self, _player: u128, _pos: BlockPos, _state: BlockState) -> bool {
        true
    }

    /// A player left the bed `state` at `pos` (woke up, was woken or left it).
    fn bed_leave(&self, _player: u128, _pos: BlockPos, _state: BlockState) {}

    /// A bed or respawn anchor (`state` at `pos`) is about to become the player's respawn
    /// point. `false` cancels it.
    fn spawn_change(&self, _player: u128, _pos: BlockPos, _state: BlockState) -> bool {
        true
    }

    /// A player died of `damage_type`, caused by `killer` when known; hooks may change its
    /// death message and whether it keeps its inventory. The site lends its world as for the
    /// damage event: the rest of the death reads what handlers change at once (Paper's
    /// `setKiller` in `PlayerDeathEvent` gives the kill credit).
    fn player_death(
        &self,
        _world: DamageWorld<'_, C>,
        _player: u128,
        _damage_type: &str,
        _killer: Option<u128>,
        _death: &mut Death,
    ) {
    }

    /// A mob or armor stand is about to die; hooks may cancel it and change what the death does.
    /// `entities` are lent as for [`Self::event_entities`].
    fn entity_dying(
        &self,
        _level: Option<&C::Level>,
        _entities: &mut C::Entities,
        _dying: &mut Dying,
    ) {
    }

    /// A mob of `entity_type` died of `damage_type`, caused by `killer` when known.
    fn entity_death(
        &self,
        _world: HookWorld<'_, C>,
        _entity: u128,
        _entity_type: &str,
        _damage_type: &str,
        _killer: Option<u128>,
    ) {
    }

    /// A player uses `item` in `hand` (0 main, 1 off) on a block (position, clicked face as
    /// `Direction` index, state, where the cursor is on it for a use) or in the air; `action` is one of [`codes::interact`]
    /// (left clicks on blocks and in the air, steps on pressure plates, tripwire and farmland
    /// too). `false` cancels it.
    fn player_interact(
        &self,
        _world: HookWorld<'_, C>,
        _player: u128,
        _action: u32,
        _hand: u32,
        _item: &crate::item::ItemStack,
        _block: Option<InteractBlock>,
    ) -> bool {
        true
    }

    /// [`Self::player_interact`] with the level and player lent writable ([`LentPlay`]). The default
    /// lends it read-only.
    fn player_interact_level(
        &self,
        lent: &mut dyn LentPlay<C>,
        player: u128,
        action: u32,
        hand: u32,
        item: &crate::item::ItemStack,
        block: Option<InteractBlock>,
    ) -> bool {
        self.player_interact(lent.world(), player, action, hand, item, block)
    }

    /// A structure search is about to run (`STRUCTURES_LOCATE`, Paper's
    /// `StructuresLocateEvent`); the handlers' changes are written back. Sites go through
    /// [`crate::level::locate::search_with_event`].
    fn structures_locate(
        &self,
        _world: HookWorld<'_, C>,
        _locate: &mut crate::state::locate::StructuresLocate,
    ) {
    }
}

/// The block of [`GameHooks::player_interact`]: its position, the clicked face as `Direction`
/// index, its state and, for a use on it, where the cursor is on it (relative to its corner).
pub type InteractBlock = (BlockPos, u32, BlockState, Option<hybrid_base::Vec3>);

impl<C: WorldTypes> LentLevel<'_, C> {
    /// The read-only view of it (what [`GameHooks::event`] gets).
    pub fn hook_world(&self) -> HookWorld<'_, C> {
        HookWorld {
            level: Some(self.level),
            entities: Some(C::entities(self.level)),
            player: self.player,
            attributes: self.attributes,
            held: None,
        }
    }
}
