//! Block breaking and placing, item use and dropping (Vanilla's `ServerPlayerGameMode` and the
//! matching handlers of `ServerGamePacketListenerImpl`).

use hybrid_base::jcast;
use hybrid_data::block::property::{EYE, LIT, WATERLOGGED};
use hybrid_data::names;

use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_config::GameMode;
use hybrid_data::block::{BlockKind, BlockState};
use hybrid_protocol::codec::Reader;
use hybrid_protocol::components::ids;
use hybrid_protocol::packets::play::clientbound::BlockUpdate;
use hybrid_protocol::packets::play::serverbound::Hand;

use super::sink::PacketSink;
use crate::advancements::trigger::{Event, TriggerKind};
use crate::block::place::BlockReader;
use crate::inventory::{Drop, PlayerInventory};
use crate::item::{self, ItemStack};
use crate::level::update;
use crate::player::world::PlayLevel;
use crate::stats::{Stat, custom};

mod block_effects;
mod creative;
mod dig_events;
pub(crate) mod item_use;

pub(crate) use item_use::{flush_equips, on_equip_item};
mod wear;
use wear::hurt_and_break;

mod breaking;
mod drops;
mod placing;
mod use_on;
pub use drops::*;

use crate::hooks::stat_events;
pub use hybrid_gamedata::GameData;

/// The acting player.
#[derive(Clone, Copy, Debug)]
pub struct Actor {
    /// Entity id in the world (`None` in tests without a world).
    pub entity: Option<hybrid_world::entity::EntityId>,
    /// Before the first base tick, equipment changes are silent.
    pub first_tick: bool,
    /// Entity network id.
    pub network_id: i32,
    /// UUID.
    pub uuid: u128,
    /// Feet position.
    pub pos: Vec3,
    /// Eye height of the current pose.
    pub eye_height: f64,
    /// Yaw.
    pub y_rot: f32,
    /// Pitch.
    pub x_rot: f32,
    /// On ground.
    pub on_ground: bool,
    /// Sneaking (`isSecondaryUseActive`).
    pub sneaking: bool,
    /// Game mode.
    pub game_mode: GameMode,
    /// `getAbilities()`.
    pub abilities: crate::survival::player::Abilities,
    /// Operator permission level (0–4).
    pub permission_level: u8,
    /// Whether the player's eyes are in water.
    pub eyes_in_water: bool,
    /// `MobEffectUtil.getDigSpeedAmplification` when Haste or Conduit Power is active.
    pub dig_speed: Option<i32>,
    /// The amplifier of Mining Fatigue, if active.
    pub mining_fatigue: Option<i32>,
    /// The player's respawn position if it is in this world.
    pub respawn_here: Option<BlockPos>,
    /// The player holds the lead of some mob (`FenceBlock.useWithoutItem` binds them).
    pub leads_mobs: bool,
    /// `blockInteractionRange()` and `entityInteractionRange()` (see [`interaction_ranges`]).
    pub ranges: (f64, f64),
    /// The player's own mining attribute base values and modifiers, if any ([`own_mining`]).
    pub own_mining: Option<OwnMining>,
    /// `Player.getLuck()` (the `luck` attribute).
    pub luck: f32,
    /// `isDeadOrDying`: health 0 (on the death screen).
    pub dead: bool,
}

/// The mining attributes [`destroy_progress`] reads, in the order of [`OwnMining`].
pub(super) const MINING_ATTRIBUTES: [&str; 3] = [
    names::attribute::MINING_EFFICIENCY,
    names::attribute::BLOCK_BREAK_SPEED,
    names::attribute::SUBMERGED_MINING_SPEED,
];

/// Per mining attribute (`mining_efficiency`, `block_break_speed`, `submerged_mining_speed`):
/// the own base value (if set) and the sums of the own modifiers by operation (add value,
/// add multiplied base, the product of the multiplied totals).
pub type OwnMining = [(Option<f64>, f64, f64, f64); 3];

/// The [`OwnMining`] of a player's own attribute modifiers (`AttributeMap` without the
/// equipment), `None` when none of the mining attributes has a base value or modifier.
pub fn own_mining(own: &crate::effect::attribute::Modifiers) -> Option<OwnMining> {
    use crate::effect::Operation;
    if own.is_empty() {
        return None;
    }
    let mut out: OwnMining = [(None, 0.0, 0.0, 1.0); 3];
    let mut any = false;
    for (slot, name) in out.iter_mut().zip(MINING_ATTRIBUTES) {
        let Some(attribute) = item::attribute_id(name)
            .and_then(|id| u8::try_from(id).ok())
            .map(crate::effect::attribute::Attribute)
        else {
            continue;
        };
        slot.0 = own.base(attribute);
        any |= slot.0.is_some();
        for m in own.of(attribute) {
            any = true;
            match m.operation {
                Operation::AddValue => slot.1 += m.amount,
                Operation::AddMultipliedBase => slot.2 += m.amount,
                Operation::AddMultipliedTotal => slot.3 *= 1.0 + m.amount,
            }
        }
    }
    any.then_some(out)
}

/// The `block_interaction_range` (base 4.5) and `entity_interaction_range` (base 3) of a
/// player: its equipment's modifiers and the creative mode ones (+0.5 / +2,
/// `Player.updatePlayerAttributes`).
pub fn interaction_ranges(
    data: Option<&hybrid_gamedata::GameData>,
    inventory: &PlayerInventory,
    game_mode: GameMode,
) -> (f64, f64) {
    let creative = game_mode == GameMode::Creative;
    let range = |name: &str, base: f64, bonus: f64| {
        let mut modifiers = Vec::new();
        for slot in super::encode::EQUIPMENT_SLOTS {
            item::attribute_modifiers(data, inventory.equipment(slot), slot, name, &mut modifiers);
        }
        if creative {
            modifiers.push((0, bonus));
        }
        item::attribute_value(base, &modifiers, 0.0, 64.0)
    };
    (
        range(names::attribute::BLOCK_INTERACTION_RANGE, 4.5, 0.5),
        range(names::attribute::ENTITY_INTERACTION_RANGE, 3.0, 2.0),
    )
}

impl Actor {
    fn creative(&self) -> bool {
        self.game_mode == GameMode::Creative
    }

    fn eye(&self) -> Vec3 {
        Vec3::new(self.pos.x, self.pos.y + self.eye_height, self.pos.z)
    }

    /// `blockInteractionRange`.
    fn block_range(&self) -> f64 {
        self.ranges.0
    }

    /// `isWithinBlockInteractionRange(pos, buffer)`.
    pub fn within_block_range(&self, pos: BlockPos, buffer: f64) -> bool {
        let max = self.block_range() + buffer;
        aabb_distance_sqr(&Aabb::of_block(pos), self.eye()) < max * max
    }

    /// `isWithinEntityInteractionRange(box, buffer)`.
    pub fn within_entity_range(&self, aabb: &Aabb, buffer: f64) -> bool {
        let max = self.ranges.1 + buffer;
        aabb_distance_sqr(aabb, self.eye()) < max * max
    }
}

/// `AABB.distanceToSqr(Vec3)`.
fn aabb_distance_sqr(b: &Aabb, p: Vec3) -> f64 {
    let dx = (b.min_x - p.x).max(p.x - b.max_x).max(0.0);
    let dy = (b.min_y - p.y).max(p.y - b.max_y).max(0.0);
    let dz = (b.min_z - p.z).max(p.z - b.max_z).max(0.0);
    dx * dx + dy * dy + dz * dz
}

/// What a play handler needs besides the connection.
pub struct PlayContext<'a> {
    /// The world.
    pub level: &'a mut dyn PlayLevel,
    /// The player's inventory.
    pub inventory: &'a mut PlayerInventory,
    /// The player's survival data, also lent to synchronous event handlers.
    pub survival: Option<&'a mut crate::survival::Survival>,
    /// The player's recipe book (`None` in tests).
    pub recipe_book: Option<&'a mut crate::recipe::book::PlayerRecipeBook>,
    /// The player.
    pub actor: Actor,
    /// Gameplay data.
    pub data: &'a GameData,
    /// Whether a block is protected around the spawn for this player.
    pub spawn_protected: &'a dyn Fn(BlockPos) -> bool,
    /// Stacks the player drops this tick.
    pub drops: &'a mut Vec<Drop>,
    /// Hand swings and how they show.
    pub swings: &'a mut Vec<(Hand, Swing)>,
    /// Plugin hooks (block breaking and placing).
    pub hooks: &'a dyn crate::hooks::GameHooks,
    /// The player's statistics (`None` in tests).
    pub stats: Option<std::cell::RefCell<&'a mut crate::stats::StatsCounter>>,
    /// The player's advancements (`None` in tests).
    pub advancements: Option<&'a mut crate::advancements::PlayerAdvancements>,
    /// The connection fields available to plugins during this action.
    pub connection: Option<crate::hooks::LentConnection>,
    /// Where menu handlers teleported the player during this action: its entity is there, the
    /// packet handler tells the connection ([`super::acting::apply_moves`]).
    pub moved: Vec<crate::hooks::Place>,
}

pub(crate) struct PacketMotion<'a> {
    pub movement: &'a mut super::Movement,
    pub body: &'a mut super::Body,
    pub sink: &'a dyn PacketSink,
}

impl<'a> PlayContext<'a> {
    /// `CRAFT_PREPARE` of the player's 2 × 2 crafting result computed since the last flush,
    /// its handlers reading the player's world ([`Self::hook_world`]).
    pub fn craft_prepare_event(&mut self) {
        let new = self.inventory.craft_prepared(
            Some(self.data),
            self.hooks,
            self.hook_world(),
            self.actor.uuid,
        );
        if let Some(new) = new {
            self.inventory.set_craft_prepared(new);
        }
    }

    /// What plugins may read during the hooks of this player's action: the level and the
    /// player's own inventory (out of the level while its packets are handled).
    pub fn hook_world(&self) -> crate::hooks::HookWorld<'_> {
        self.level
            .hook_world()
            .with_player(self.actor.uuid, self.inventory)
            .with_attributes(self.survival.as_deref().zip(self.connection).map(
                |(survival, connection)| {
                    crate::hooks::LentAttributes {
                        uuid: self.actor.uuid,
                        own: &survival.effects.modifiers,
                        equipment: &survival.equipment_modifiers,
                        survival,
                        game_mode: self.actor.game_mode,
                        selected: self.inventory.selected,
                        on_ground: Some(self.actor.on_ground),
                        connection,
                        stats: self
                            .stats
                            .as_ref()
                            .map(|s| -> &dyn crate::hooks::LentStats { s }),
                    }
                },
            ))
    }

    /// Runs `f` with the player's living data in its level, where the handlers of the level's
    /// and the open menu's events read and change it ([`super::acting`]): `f` has no
    /// [`Self::survival`], [`Self::stats`] and [`Self::recipe_book`] then. Without a listener
    /// `f` runs as it is.
    pub(crate) fn acting<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let hooks = self.hooks;
        let wanted = self
            .level
            .level_mut()
            .is_some_and(|level| super::acting::wanted(level, hooks));
        let (true, Some(entity), Some(connection)) = (wanted, self.actor.entity, self.connection)
        else {
            return f(self);
        };
        let Some(survival) = self.survival.take() else {
            return f(self);
        };
        let mut living = super::acting::Living {
            entity,
            uuid: self.actor.uuid,
            survival,
            stats: self.stats.take().map(std::cell::RefCell::into_inner),
            recipe_book: self.recipe_book.take(),
            game_mode: self.actor.game_mode,
            selected: self.inventory.selected,
            on_ground: Some(self.actor.on_ground),
            connection,
        };
        if let Some(level) = self.level.level_mut() {
            living.lend(level);
        }
        let result = f(self);
        let changed = self.level.level_mut().and_then(|level| living.back(level));
        self.survival = Some(living.survival);
        self.stats = living.stats.map(std::cell::RefCell::new);
        self.recipe_book = living.recipe_book;
        if let Some(changed) = changed {
            self.handlers_changed(changed);
        }
        result
    }

    /// [`Self::acting`] for what works on the level alone: its events' handlers read the
    /// player's inventory there too.
    pub(crate) fn lend_level<R>(&mut self, f: impl FnOnce(&mut dyn PlayLevel) -> R) -> R {
        self.acting(|ctx| {
            let lent = ctx.level.level_mut().is_some_and(|level| {
                crate::hooks::acting::lend_inventory(ctx.inventory, level, false)
            });
            let result = f(ctx.level);
            if lent && let Some(level) = ctx.level.level_mut() {
                crate::hooks::acting::return_inventory(ctx.inventory, level);
            }
            result
        })
    }

    fn handlers_changed(&mut self, changed: super::acting::Changed) {
        self.connection = Some(changed.connection);
        self.actor.game_mode = changed.game_mode;
        if let Some(survival) = self.survival.as_deref() {
            self.actor.abilities = survival.abilities;
        }
        if let Some(place) = changed.moved.last() {
            self.actor.pos = place.vec();
            self.actor.y_rot = place.yaw;
            self.actor.x_rot = place.pitch;
            self.level.actor_moved(self.actor.pos);
        }
        self.moved.extend(changed.moved);
    }

    pub(super) fn player_event(
        &mut self,
        kind: crate::hooks::EventKind,
        fill: impl FnOnce(&Self, &mut crate::hooks::Event),
    ) -> Option<crate::hooks::Event> {
        self.player_event_in_packet(kind, None, fill)
    }

    /// [`Self::player_event`] of a packet whose handler also lends the player's `motion`.
    pub(super) fn player_event_in_packet(
        &mut self,
        kind: crate::hooks::EventKind,
        motion: Option<PacketMotion<'_>>,
        fill: impl FnOnce(&Self, &mut crate::hooks::Event),
    ) -> Option<crate::hooks::Event> {
        if !self.hooks.wants(kind) {
            return None;
        }
        let mut event = crate::hooks::Event {
            entity: self.actor.uuid,
            entity_type: names::entity_type::PLAYER.to_owned(),
            ..crate::hooks::Event::new(kind)
        };
        fill(self, &mut event);
        match motion {
            Some(motion) => self.event_play(&mut event, motion),
            None => self.lend_event(&mut event),
        }
        Some(event)
    }

    /// The player's level and its entity there.
    fn entity_in_level(&self) -> Option<(&crate::level::Level, hybrid_world::entity::EntityId)> {
        Some((self.level.level()?, self.actor.entity?))
    }

    fn loan(&mut self) -> breaking::PlayLoan<'_, 'a> {
        breaking::PlayLoan {
            ctx: self,
            active: Vec::new(),
            motion: None,
        }
    }

    pub(super) fn lend_event(&mut self, event: &mut crate::hooks::Event) {
        let hooks = self.hooks;
        hooks.event_play(&mut self.loan(), event);
    }

    fn allow_place(
        &mut self,
        target: BlockPos,
        state: BlockState,
        placed: &crate::hooks::BlockPlaced<'_>,
    ) -> bool {
        if !self.hooks.wants(crate::hooks::EventKind::BlockPlace) {
            return true;
        }
        let player = self.actor.uuid;
        let hooks = self.hooks;
        hooks.block_place(&mut self.loan(), player, target, state, placed)
    }

    pub(super) fn event_play(&mut self, event: &mut crate::hooks::Event, motion: PacketMotion<'_>) {
        self.hooks.event_play(
            &mut breaking::PlayLoan {
                ctx: self,
                active: Vec::new(),
                motion: Some(motion),
            },
            event,
        );
    }

    /// `PLAYER_INTERACT` of this player's action with the item in `hand`: `false` when a
    /// plugin cancelled it. The level is lent writable to the handlers
    /// ([`crate::hooks::LentPlay`]), so their block writes apply at once and they read them
    /// back; the action after it reads the world live.
    pub fn interact_event(
        &mut self,
        action: u32,
        hand: Hand,
        block: Option<crate::hooks::InteractBlock>,
    ) -> bool {
        self.interact_in_packet(action, hand, block, None)
    }

    pub(super) fn interact_in_packet(
        &mut self,
        action: u32,
        hand: Hand,
        block: Option<crate::hooks::InteractBlock>,
        motion: Option<PacketMotion<'_>>,
    ) -> bool {
        if !self.hooks.wants(crate::hooks::EventKind::PlayerInteract) {
            return true;
        }
        let item = match hand {
            Hand::MainHand => self.inventory.selected_item(),
            Hand::OffHand => &self.inventory.offhand,
        };
        let player = self.actor.uuid;
        let item = item.clone();
        let hooks = self.hooks;
        hooks.player_interact_level(
            &mut breaking::PlayLoan {
                ctx: self,
                active: Vec::new(),
                motion,
            },
            player,
            action,
            hand_index(hand),
            &item,
            block,
        )
    }

    /// `ServerPlayer.awardStat`.
    /// Bukkit's `PlayerStatisticIncrementEvent` fires at once, as Paper fires it.
    pub fn award_stat(&mut self, stat: Stat, count: i32) {
        let Some(stats) = self.stats.as_mut().map(std::cell::RefCell::get_mut) else {
            return;
        };
        stats.award(stat, count);
        let Some(mut events) = stats.prepare_new(stat_events::listened(self.hooks)) else {
            return;
        };
        stat_events::fire_events(&mut events, self.actor.uuid, |ev| self.lend_event(ev));
        if let Some(stats) = self.stats.as_mut().map(std::cell::RefCell::get_mut) {
            stats.apply_new(events);
        }
    }

    /// Paper's `PlayerInventorySlotChangeEvent` of the inventory's changes at once (the
    /// container listener of a menu that opened or the client closed).
    pub fn slot_changes(&mut self) {
        let kind = crate::hooks::EventKind::InventorySlotChange;
        if self.advancements.is_some() && self.hooks.wants(kind) {
            let mut changes = match self.advancements.as_deref_mut() {
                Some(advancements) => advancements.inventory_changes(self.inventory),
                None => return,
            };
            let world = self.hook_world();
            crate::advancements::fire_slot_changes(
                self.hooks,
                world,
                self.actor.uuid,
                self.inventory,
                &mut changes,
            );
            if let Some(advancements) = self.advancements.as_deref_mut() {
                advancements.inventory_changed(self.inventory, &changes);
            }
        }
    }

    /// `causeFoodExhaustion` with Bukkit's reason (`exhaustion_reason`): `EntityExhaustionEvent`
    /// fires at once, as Paper fires it.
    pub fn exhaust(&mut self, reason: u32, amount: f32) {
        if self.actor.creative() || self.survival.is_none() {
            return;
        }
        let amount = crate::gameplay_events::exhaustion(
            self.hooks,
            self.hook_world(),
            self.actor.uuid,
            reason,
            amount,
        );
        if let (Some(amount), Some(s)) = (amount, self.survival.as_deref_mut()) {
            s.food.add_exhaustion(amount);
        }
    }

    /// Fires a criterion trigger of the player.
    pub fn trigger(&mut self, event: Event) {
        if let Some(advancements) = self.advancements.as_deref_mut() {
            advancements.trigger(event);
        }
    }

    /// Fires the block trigger `kind` at `pos` that `make` builds from the state there now:
    /// Vanilla's location triggers read `getBlockState(pos)` when they fire, before the rest
    /// of the use changes the block (waxing, stripping). Nothing is read or built when no
    /// criterion listens.
    pub fn trigger_at(
        &mut self,
        kind: TriggerKind,
        pos: BlockPos,
        make: impl FnOnce(BlockState) -> Event,
    ) {
        if let Some(advancements) = self.advancements.as_deref_mut() {
            let level = &*self.level;
            advancements.trigger_with(kind, || make(level.block(pos)));
        }
    }
}

impl std::fmt::Debug for PlayContext<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayContext")
            .field("actor", &self.actor)
            .finish_non_exhaustive()
    }
}

/// `Direction.BY_ID` with `WRAP`.
pub fn direction_wrapped(v: i32) -> Direction {
    Direction::ALL
        .get(usize::try_from(v.rem_euclid(6)).unwrap_or(0))
        .copied()
        .unwrap_or(Direction::Down)
}

fn relative(pos: BlockPos, d: Direction) -> BlockPos {
    let [x, y, z] = d.normal();
    BlockPos::new(
        pos.x.wrapping_add(x),
        pos.y.wrapping_add(y),
        pos.z.wrapping_add(z),
    )
}

/// `ServerPlayer.sendSpawnProtectionMessage`. A hand as plugins number it (0 main, 1 off).
fn hand_index(hand: Hand) -> u32 {
    match hand {
        Hand::MainHand => 0,
        Hand::OffHand => 1,
    }
}

/// The item id of the stack in a hand, e.g. `minecraft:stick`.
fn held<'a>(ctx: &'a PlayContext<'_>, hand: Hand) -> &'a ItemStack {
    match hand {
        Hand::MainHand => ctx.inventory.selected_item(),
        Hand::OffHand => &ctx.inventory.offhand,
    }
}

/// `wasBlockPlacementAttempt`: a block item or a bucket with a fluid, not on cooldown.
fn was_block_placement_attempt(ctx: &PlayContext<'_>, stack: &ItemStack) -> bool {
    // `BucketItem` with a fluid: water and lava, and the mob buckets (water).
    use hybrid_data::item::ids as i;
    if stack.is_empty() {
        return false;
    }
    let id = item::item_id(stack);
    let bucket = [
        i::WATER_BUCKET,
        i::LAVA_BUCKET,
        i::PUFFERFISH_BUCKET,
        i::SALMON_BUCKET,
        i::COD_BUCKET,
        i::TROPICAL_FISH_BUCKET,
        i::AXOLOTL_BUCKET,
        i::TADPOLE_BUCKET,
    ]
    .contains(&id);
    (id.block().is_some() || bucket)
        && !ctx
            .survival
            .as_deref()
            .is_some_and(|s| s.cooldowns.is_on_cooldown(stack))
}

/// `ServerPlayer.sendBuildLimitMessage`.
fn build_limit_message(sink: &dyn PacketSink, too_high: bool, limit: i32) {
    use hybrid_protocol::text::{Arg, Color, Component, NamedColor};
    let key = if too_high {
        "build.tooHigh"
    } else {
        "build.tooLow"
    };
    sink.send(&hybrid_protocol::packets::play::clientbound::SystemChat {
        content: Component::translatable_args(key, vec![Arg::Int(limit)])
            .color(Color::Named(NamedColor::Red)),
        overlay: true,
    });
}

/// `ClientboundBlockUpdatePacket(level, pos)`, not for a block Anti-Xray hides.
pub(crate) fn block_update(sink: &dyn PacketSink, level: &dyn PlayLevel, pos: BlockPos) {
    if level.level().is_some_and(|l| l.hides_block(pos)) {
        return;
    }
    sink.send(&BlockUpdate {
        pos,
        state: i32::from(level.block(pos).0),
    });
}

/// Blocks only operators in creative may break or use (`GameMasterBlock`).
fn is_game_master_block(state: BlockState) -> bool {
    crate::block::technical::is_game_master_block(state)
}

/// Blocks whose `useWithoutItem`/`useItemOn` consume a click (doors, levers, containers, …).
/// Their interactions are not implemented yet; the click is consumed so no block is placed
/// against them, and the client's prediction is corrected by the block updates.
fn has_use_action(state: BlockState) -> bool {
    matches!(
        state.block().info().kind,
        BlockKind::DoorBlock
            | BlockKind::TrapDoorBlock
            | BlockKind::FenceGateBlock
            | BlockKind::ButtonBlock
            | BlockKind::LeverBlock
            | BlockKind::ChestBlock
            | BlockKind::TrappedChestBlock
            | BlockKind::CopperChestBlock
            | BlockKind::WeatheringCopperChestBlock
            | BlockKind::EnderChestBlock
            | BlockKind::BarrelBlock
            | BlockKind::ShulkerBoxBlock
            | BlockKind::FurnaceBlock
            | BlockKind::BlastFurnaceBlock
            | BlockKind::SmokerBlock
            | BlockKind::CraftingTableBlock
            | BlockKind::CrafterBlock
            | BlockKind::AnvilBlock
            | BlockKind::NoteBlock
            | BlockKind::RepeaterBlock
            | BlockKind::ComparatorBlock
            | BlockKind::DispenserBlock
            | BlockKind::DropperBlock
            | BlockKind::HopperBlock
            | BlockKind::EnchantingTableBlock
            | BlockKind::BrewingStandBlock
            | BlockKind::LoomBlock
            | BlockKind::CartographyTableBlock
            | BlockKind::GrindstoneBlock
            | BlockKind::StonecutterBlock
            | BlockKind::SmithingTableBlock
            | BlockKind::BeaconBlock
            | BlockKind::LecternBlock
            | BlockKind::DaylightDetectorBlock
            | BlockKind::CakeBlock
            | BlockKind::BellBlock
    )
}

/// Block access for the placement rules.
struct LevelReader<'a>(&'a dyn PlayLevel);

impl BlockReader for LevelReader<'_> {
    fn state(&self, pos: BlockPos) -> BlockState {
        self.0.block(pos)
    }

    fn min_y(&self) -> i32 {
        self.0.min_y()
    }

    fn max_y(&self) -> i32 {
        self.0.max_y().saturating_add(1)
    }

    fn level_neighbor_signal(&self, pos: BlockPos) -> Option<bool> {
        self.0.level().map(|level| level.has_neighbor_signal(pos))
    }

    fn within_border(&self, pos: BlockPos) -> bool {
        self.0.within_border(pos)
    }

    fn level(&self) -> Option<&crate::state::Level> {
        self.0.level()
    }
}

/// How a hand swing shows (`LivingEntity.swing`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swing {
    /// A use (`SwingAnimation.DEFAULT`) the client predicted: the others see it.
    Use,
    /// A use whose result swings on the server only (`SUCCESS_SERVER`): the player sees it
    /// too (`sendToTrackingPlayersAndSelf`).
    UseServer,
    /// Dropping an item swings the main hand without resetting attack strength.
    Drop,
    /// A punch with the main hand's `attack_animation`.
    Attack,
}

impl Swing {
    /// Start a packet swing and return the animation to send if it started.
    pub fn start(self, player: &mut super::PlayerData) -> Option<(i32, i32)> {
        let animation = if self == Self::Attack {
            item::attack_animation(player.inventory.selected_item())
        } else {
            (1, 6)
        };
        if !crate::survival::start_swing(&mut player.survival, animation.1) {
            return None;
        }
        // ServerPlayer.swingAndResetAttackStrength only resets for a swing that starts.
        if matches!(self, Self::Use | Self::UseServer) {
            player.survival.attack_ticker = 0;
        }
        Some(animation)
    }
}

pub use crate::state::player::play::Digging;

/// `getDestroyProgress` of `state` for the actor.
fn destroy_progress(ctx: &PlayContext<'_>, state: BlockState) -> f32 {
    super::mining::destroy_progress(&ctx.actor, ctx.inventory, ctx.data, state)
}

/// `getAttributeValue(name)` of a player whose attribute `name` has the base value `base`:
/// the modifiers of its equipment and of their enchantments (`minecraft:attributes`).
pub fn equipment_attribute(
    data: Option<&hybrid_gamedata::GameData>,
    inventory: &PlayerInventory,
    name: &str,
    base: f64,
) -> f64 {
    let mut modifiers = Vec::new();
    for slot in super::encode::EQUIPMENT_SLOTS {
        item::attribute_modifiers(data, inventory.equipment(slot), slot, name, &mut modifiers);
    }
    let attribute = item::attribute_id(name)
        .and_then(|id| u8::try_from(id).ok())
        .map(crate::effect::attribute::Attribute);
    let value = item::attribute_value(base, &modifiers, f64::MIN, f64::MAX);
    attribute.map_or(value, |a| a.sanitize(value))
}

/// A player's dig between two ticks, relative to its game ticks: the target of the last start,
/// its face, the ticks since that start, whether it still runs (no stop or abort yet), the
/// crack stage last sent, and a delayed destroy with the ticks since its dig started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DigState {
    /// `destroyPos`.
    pub pos: BlockPos,
    /// `destroyDirection`.
    pub face: u8,
    /// `gameTicks - destroyProgressStart`.
    pub elapsed: i32,
    /// `isDestroyingBlock`.
    pub active: bool,
    /// `lastSentState`.
    pub crack: i32,
    /// `delayedDestroyPos` and `gameTicks - delayedTickStart` while `hasDelayedDestroy`.
    pub delayed: Option<(BlockPos, i32)>,
}

/// Ticks beyond the dig time seen so far within which a delayed destroy must complete under
/// the fast-break check (network jitter between the start and the stop packet).
const FAST_BREAK_GRACE_TICKS: i32 = 20;

/// `(int)(progress * 10.0F)`.
fn crack_state(progress: f32) -> i32 {
    let v = progress * 10.0;
    if v.is_nan() {
        0
    } else {
        #[allow(
            clippy::as_conversions,
            reason = "saturating float-to-int like Java's `(int)`"
        )]
        let i = jcast::f2i(v);
        i
    }
}

impl Digging {
    /// The state of a joining player (`ackBlockChangesUpTo = -1`).
    pub fn new() -> Digging {
        Digging {
            ack_up_to: -1,
            last_sent_state: -1,
            ..Digging::default()
        }
    }

    /// The dig a session checkpoint keeps: the last start's target and its delayed destroy,
    /// if any.
    pub fn dig_state(&self) -> Option<DigState> {
        let pos = self.destroy_pos?;
        Some(DigState {
            pos,
            face: self.destroy_direction,
            elapsed: self.game_ticks.wrapping_sub(self.destroy_progress_start),
            active: self.is_destroying,
            crack: self.last_sent_state,
            delayed: self.has_delayed_destroy.then(|| {
                (
                    self.delayed_destroy_pos,
                    self.game_ticks.wrapping_sub(self.delayed_tick_start),
                )
            }),
        })
    }

    /// Resume a session dig without repeating the hit, its effects or the packet ack.
    #[cfg(feature = "test-support")]
    pub fn resume_dig(&mut self, dig: &DigState) {
        self.is_destroying = dig.active;
        self.destroy_pos = Some(dig.pos);
        self.destroy_direction = dig.face % 6;
        self.destroy_progress_start = self.game_ticks.wrapping_sub(dig.elapsed);
        self.last_sent_state = dig.crack;
        if let Some((pos, elapsed)) = dig.delayed {
            self.has_delayed_destroy = true;
            self.delayed_destroy_pos = pos;
            self.delayed_tick_start = self.game_ticks.wrapping_sub(elapsed);
        }
    }

    /// A new `ServerPlayerGameMode` (a respawned player): no dig in progress or delayed.
    pub fn reset_game_mode(&mut self) {
        *self = Digging {
            fast_break_check: self.fast_break_check,
            delayed_break_check: self.delayed_break_check,
            ack_up_to: self.ack_up_to,
            drop_spam: self.drop_spam,
            warnings: std::mem::take(&mut self.warnings),
            ..Digging::new()
        };
    }
}

/// `ANY_BLOCK_USE` after a use that consumed the click, with the stack now in the hand.
/// `ANY_BLOCK_USE` with the stack object the use started with (`before`: its item): what the
/// use left of it in the hand, or an empty stack when the hand holds another item now (the
/// used stack was used up and replaced, e.g. a filled bottle).
fn any_block_use(ctx: &mut PlayContext<'_>, hand: Hand, pos: BlockPos, before: u16) {
    let held = match hand {
        Hand::MainHand => ctx.inventory.selected_item().clone(),
        Hand::OffHand => ctx.inventory.offhand.clone(),
    };
    let held = if !held.is_empty() && held.item == before {
        held
    } else {
        ItemStack::EMPTY
    };
    ctx.trigger_at(TriggerKind::ANY_BLOCK_USE, pos, |state| {
        Event::AnyBlockUse(pos, state, held)
    });
}

/// `ItemStack.applyAfterUseComponentSideEffects` of a successful item interaction on a block:
/// the `use_remainder` of a stack the use shrank (it replaces an emptied stack, else goes to
/// the inventory or is dropped) and the `use_cooldown`.
fn after_item_use(
    ctx: &mut PlayContext<'_>,
    hand: Hand,
    before: &ItemStack,
    sink: &dyn PacketSink,
) {
    if !ctx.actor.creative()
        && let Some(remainder) = hybrid_item::consumable::use_remainder(before)
    {
        let slot = match hand {
            Hand::MainHand => ctx.inventory.selected_item_mut(),
            Hand::OffHand => Some(&mut ctx.inventory.offhand),
        };
        let mut extra = None;
        if let Some(slot) = slot {
            // `usedStack.getCount() < stackCountBeforeUsing`.
            if slot.is_empty() || slot.count < before.count {
                if slot.is_empty() {
                    *slot = remainder;
                } else {
                    extra = Some(remainder);
                }
            }
        }
        // `handleExtraItemsCreatedOnUse`: `inventory.add`, else `drop(extra, false)`.
        if let Some(mut rest) = extra
            && !ctx.inventory.add(None, &mut rest, false)
            && !rest.is_empty()
        {
            ctx.drops.push(Drop {
                stack: rest,
                thrown: false,
            });
        }
    }
    if let Some(s) = ctx.survival.as_deref_mut() {
        s.cooldowns.apply_use_cooldown(before, sink);
    }
}

/// The statistic a block awards when it opens its menu (`getOpenChestStat`,
/// `INTERACT_WITH_*`, `INSPECT_*`).
fn open_stat(block: hybrid_data::block::BlockId) -> Option<Stat> {
    let name = block.name().strip_prefix("minecraft:").unwrap_or("");
    Some(match name {
        "trapped_chest" => custom::TRIGGER_TRAPPED_CHEST,
        "ender_chest" => custom::OPEN_ENDERCHEST,
        "barrel" => custom::OPEN_BARREL,
        "dispenser" => custom::INSPECT_DISPENSER,
        "dropper" => custom::INSPECT_DROPPER,
        "hopper" => custom::INSPECT_HOPPER,
        "crafting_table" => custom::INTERACT_WITH_CRAFTING_TABLE,
        "furnace" => custom::INTERACT_WITH_FURNACE,
        "blast_furnace" => custom::INTERACT_WITH_BLAST_FURNACE,
        "smoker" => custom::INTERACT_WITH_SMOKER,
        "stonecutter" => custom::INTERACT_WITH_STONECUTTER,
        "anvil" | "chipped_anvil" | "damaged_anvil" => custom::INTERACT_WITH_ANVIL,
        "grindstone" => custom::INTERACT_WITH_GRINDSTONE,
        "smithing_table" => custom::INTERACT_WITH_SMITHING_TABLE,
        "brewing_stand" => custom::INTERACT_WITH_BREWINGSTAND,
        "cartography_table" => custom::INTERACT_WITH_CARTOGRAPHY_TABLE,
        "loom" => custom::INTERACT_WITH_LOOM,
        "beacon" => custom::INTERACT_WITH_BEACON,
        "lectern" => custom::INTERACT_WITH_LECTERN,
        _ if name.ends_with("shulker_box") => custom::OPEN_SHULKER_BOX,
        _ if name == "chest" || name.ends_with("copper_chest") => custom::OPEN_CHEST,
        _ => return None,
    })
}

/// Whether the menu a block asked for can roll its loot now.
fn menu_loot_ready(
    ctx: &mut PlayContext<'_>,
    request: &crate::state::menu::container::MenuRequest,
) -> bool {
    // With the player in its level, as [`open_menu`] rolls it.
    ctx.acting(|ctx| {
        ctx.level.level_mut().is_none_or(|level| {
            crate::menu::container::loot_ready(level, request.storage, request.player)
        })
    })
}

/// `ServerPlayer.openMenu` for a menu a block asked for.
fn open_menu(
    ctx: &mut PlayContext<'_>,
    request: crate::state::menu::container::MenuRequest,
    sink: &dyn PacketSink,
) {
    let who = crate::menu::container::Opener {
        spectator: ctx.actor.game_mode == GameMode::Spectator,
        infinite: ctx.actor.creative(),
        disconnected: false,
    };
    // Spectators open menus without using the block, so without its statistic.
    let stat = open_stat(request.block).filter(|_| !who.spectator);
    ctx.acting(|ctx| {
        if let Some(level) = ctx.level.level_mut() {
            crate::menu::container::open(ctx.inventory, level, request, who, ctx.drops, sink);
        }
    });
    if ctx.inventory.container.is_some() {
        ctx.slot_changes();
    }
    // As Paper: a menu a plugin kept shut awards nothing.
    if let Some(stat) = stat.filter(|_| ctx.inventory.container.is_some()) {
        ctx.award_stat(stat, 1);
    }
}

/// `CampfireBlock.canLight`, `CandleBlock.canLight` and `CandleCakeBlock.canLight`: an unlit
/// (and, for campfires and candles, dry) one.
fn can_light(state: BlockState) -> bool {
    let blocks = &hybrid_block::tags().blocks;
    let unlit = state.get(LIT) == Some(false);
    let dry = state.get(WATERLOGGED) == Some(false);
    if blocks.campfires.contains(state) || blocks.candles.contains(state) {
        unlit && dry
    } else {
        blocks.candle_cakes.contains(state) && unlit
    }
}

/// `EnderEyeItem.useOn`: an eye into an empty End portal frame.
/// `denied`: a plugin cancelled the change.
fn use_ender_eye(ctx: &mut PlayContext<'_>, hand: Hand, pos: BlockPos, denied: &mut bool) -> bool {
    let state = ctx.level.block(pos);
    if state.block() != hybrid_data::block::ids::END_PORTAL_FRAME || state.get(EYE) != Some(false) {
        return false;
    }
    let filled = state.with(EYE, true).unwrap_or(state);
    if !item_use::may_change(ctx, pos, filled) {
        *denied = true;
        return false;
    }
    // `Block.pushEntitiesUp`: entities on the frame move onto the eye.
    if let Some(level) = ctx.level.level_mut() {
        let (x, y, z) = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
        crate::block::contact::push_entities_up_from(
            level,
            hybrid_base::Aabb::new(x + 0.25, y + 0.8125, z + 0.25, x + 0.75, y + 1.0, z + 0.75),
        );
    }
    ctx.level.set_block(pos, filled, update::CLIENTS);
    if !ctx.actor.creative() {
        let slot = match hand {
            Hand::MainHand => ctx.inventory.selected_item_mut(),
            Hand::OffHand => Some(&mut ctx.inventory.offhand),
        };
        if let Some(slot) = slot {
            slot.shrink(1);
        }
    }
    // The comparators, the eye's particles and sound (1503), then the portal.
    ctx.level.end_portal_frame_filled(pos);
    true
}

/// `blockActionRestricted`: spectators never, adventure players only with a main hand item
/// whose `can_break` matches the block.
fn block_action_restricted(ctx: &PlayContext<'_>, pos: BlockPos) -> bool {
    match ctx.actor.game_mode {
        GameMode::Spectator => true,
        GameMode::Adventure => {
            let tool = ctx.inventory.selected_item();
            tool.is_empty() || !item_use::can_break(ctx, tool, pos)
        }
        _ => false,
    }
}

/// `BlockItem.updateBlockStateFromTag`: the `block_state` component sets properties.
pub(crate) fn apply_block_state_component(
    stack: &ItemStack,
    state: BlockState,
) -> Option<BlockState> {
    let data = stack.component(ids::BLOCK_STATE)?;
    let mut r = Reader::new(data);
    let n = r.varint().ok()?;
    let mut out = state;
    for _ in 0..n.clamp(0, 64) {
        let key = r.string(32767).ok()?;
        let value = r.string(32767).ok()?;
        if let Some(s) = out.with_by_name(key, value) {
            out = s;
        }
    }
    (out != state).then_some(out)
}

/// `DoublePlantBlock` and its subclasses (tall flowers, tall grass, large fern, tall seagrass,
/// small dripleaf, pitcher crop).
fn is_double_plant(state: BlockState) -> bool {
    use hybrid_data::block::BlockKind;
    matches!(
        state.block().info().kind,
        BlockKind::DoublePlantBlock
            | BlockKind::TallFlowerBlock
            | BlockKind::TallSeagrassBlock
            | BlockKind::SmallDripleafBlock
            | BlockKind::PitcherCropBlock
    )
}

#[cfg(test)]
#[path = "play_tests.rs"]
mod tests;

/// The Vanilla game event ids.
fn events_ids() -> &'static crate::game_events::GameEvents {
    crate::game_events::events()
}
