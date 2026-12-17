use crate::item::ItemStack;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_gamedata::advancements::predicate::{
    Bounds, Condition, DamageEvent, DamagePredicate, DamageSourcePredicate, DamageView,
    DistancePredicate, EntityView, IdSet, ItemPredicate, LocationPredicate, MobEffectsPredicate,
    StateMatcher,
};

/// A trigger type: its index in [`TRIGGERS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TriggerKind(pub u8);

/// The trigger-specific conditions of a criterion (`TriggerInstance` without `player`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Data {
    /// No conditions besides `player` (`PlayerTrigger`, `StartRidingTrigger`, `impossible`).
    None,
    /// `inventory_changed`: occupied, full and empty slot bounds and the items.
    Inventory {
        slots: [Bounds; 3],
        items: Vec<ItemPredicate>,
    },
    /// `location` of the block triggers (`ItemUsedOnLocationTrigger`, ...).
    Location(Option<Box<Condition>>),
    /// `enter_block`, `slide_down_block`.
    EnterBlock {
        blocks: Option<IdSet>,
        state: Option<StateMatcher>,
    },
    /// `recipe_unlocked`, `recipe_crafted`, `crafter_recipe_crafted`.
    Recipes {
        recipes: IdSet,
        ingredients: Vec<ItemPredicate>,
    },
    /// `changed_dimension`.
    Dimension {
        from: Option<String>,
        to: Option<String>,
    },
    /// `consume_item`, `filled_bucket`, `used_totem`, `shot_crossbow`, `using_item`.
    Item(Option<Box<ItemPredicate>>),
    /// `KilledTrigger`: `player_killed_entity`, `entity_killed_player`,
    /// `kill_mob_near_sculk_catalyst`.
    Killed {
        entity: Option<Box<Condition>>,
        killing_blow: Option<Box<DamageSourcePredicate>>,
    },
    /// `player_hurt_entity`, `entity_hurt_player` (without `entity`).
    Hurt {
        damage: Option<Box<DamagePredicate>>,
        entity: Option<Box<Condition>>,
    },
    /// `enchanted_item`.
    Enchanted {
        item: Option<Box<ItemPredicate>>,
        levels: Bounds,
    },
    /// `brewed_potion`: the potion ids (an `effects` collection predicate never matches).
    Potion {
        potions: Option<IdSet>,
        supported: bool,
    },
    /// `construct_beacon` levels, `used_ender_eye` distance.
    Bounds(Bounds),
    /// `summoned_entity`, `tame_animal`: the entity.
    Entity(Option<Box<Condition>>),
    /// `bred_animals`.
    Bred {
        parent: Option<Box<Condition>>,
        partner: Option<Box<Condition>>,
        child: Option<Box<Condition>>,
    },
    /// `cured_zombie_villager`.
    Cured {
        zombie: Option<Box<Condition>>,
        villager: Option<Box<Condition>>,
    },
    /// `villager_trade`, `player_interacted_with_entity`, `player_sheared_equipment`,
    /// `thrown_item_picked_up_by_entity`, `thrown_item_picked_up_by_player`: an entity and an
    /// item.
    EntityItem {
        entity: Option<Box<Condition>>,
        item: Option<Box<ItemPredicate>>,
    },
    /// `item_durability_changed`.
    Durability {
        item: Option<Box<ItemPredicate>>,
        durability: Bounds,
        delta: Bounds,
    },
    /// `levitation`.
    Levitation {
        distance: Option<Box<DistancePredicate>>,
        duration: Bounds,
    },
    /// `effects_changed`.
    Effects {
        effects: Option<MobEffectsPredicate>,
        source: Option<Box<Condition>>,
    },
    /// `DistanceTrigger` and `fall_after_explosion` (with `cause`).
    Distance {
        start: Option<Box<LocationPredicate>>,
        distance: Option<Box<DistancePredicate>>,
        cause: Option<Box<Condition>>,
    },
    /// `fishing_rod_hooked`.
    Fishing {
        rod: Option<Box<ItemPredicate>>,
        entity: Option<Box<Condition>>,
        item: Option<Box<ItemPredicate>>,
    },
    /// `channeled_lightning`, `killed_by_arrow`.
    Victims {
        victims: Vec<Condition>,
        unique_types: Bounds,
        weapon: Option<Box<ItemPredicate>>,
    },
    /// `spear_mobs`.
    Count(Option<i64>),
    /// `bee_nest_destroyed`.
    BeeNest {
        blocks: Option<IdSet>,
        state: Option<StateMatcher>,
        item: Option<Box<ItemPredicate>>,
        bees: Bounds,
    },
    /// `target_hit`.
    Target {
        signal: Bounds,
        projectile: Option<Box<Condition>>,
    },
    /// `player_generates_container_loot`.
    Loot(IdSet),
    /// `lightning_strike`.
    Lightning {
        lightning: Option<Box<Condition>>,
        bystander: Option<Box<Condition>>,
    },
}

/// The conditions of one criterion.
#[derive(Clone, Debug, PartialEq)]
pub struct Conditions {
    pub(crate) player: Option<Box<Condition>>,
    pub(crate) data: Data,
}

/// An entity of an event (`EntityPredicate.createContext(player, entity)`), as it was then.
pub type Snapshot = Box<EntityView<'static>>;

/// A trigger with its data (the arguments of `CriterionTrigger.trigger`).
#[derive(Clone, Debug)]
pub enum Event {
    /// `tick`: every player tick.
    Tick,
    /// `location`: every 20 ticks.
    Location,
    /// A `PlayerTrigger` or `started_riding` without data: `slept_in_bed`,
    /// `hero_of_the_village`, `voluntary_exile`, `avoid_vibration`, `started_riding`.
    Player(TriggerKind),
    /// `inventory_changed` with the stack of the changed slot.
    InventoryChanged(ItemStack),
    /// `placed_block` at `pos` with the state there when it fired and the used stack.
    PlacedBlock(BlockPos, BlockState, ItemStack),
    /// `item_used_on_block` at `pos` with the state there when it fired (the old state for
    /// the triggers before a change, e.g. waxing) and the stack before its use.
    ItemUsedOnBlock(BlockPos, BlockState, ItemStack),
    /// `allay_drop_item_on_block` at `pos` with the state there and the dropped stack.
    AllayDropItemOnBlock(BlockPos, BlockState, ItemStack),
    /// `default_block_use` at `pos` with the state there when it fired.
    DefaultBlockUse(BlockPos, BlockState),
    /// `any_block_use` at `pos` with the state there when it fired and the held stack.
    AnyBlockUse(BlockPos, BlockState, ItemStack),
    /// `enter_block` with the state the player is inside.
    EnterBlock(BlockState),
    /// `slide_down_block` with the honey block state.
    SlideDownBlock(BlockState),
    /// `recipe_crafted` with the recipe id and the used ingredients.
    RecipeCrafted(String, Vec<ItemStack>),
    /// `crafter_recipe_crafted` with the recipe id and the used ingredients.
    CrafterRecipeCrafted(String, Vec<ItemStack>),
    /// `recipe_unlocked` with the recipe id.
    RecipeUnlocked(String),
    /// `changed_dimension` from, to.
    ChangedDimension(String, String),
    /// `consume_item`, `filled_bucket`, `used_totem`, `shot_crossbow`, `using_item` with the
    /// stack.
    Item(TriggerKind, ItemStack),
    /// `KilledTrigger` (`player_killed_entity`, `entity_killed_player`,
    /// `kill_mob_near_sculk_catalyst`): the other entity and the killing blow.
    Killed(TriggerKind, Snapshot, Box<DamageView>),
    /// `player_hurt_entity`: the victim and the damage.
    PlayerHurtEntity(Snapshot, Box<DamageEvent>),
    /// `entity_hurt_player`: the damage.
    EntityHurtPlayer(Box<DamageEvent>),
    /// `enchanted_item`: the stack and the spent levels.
    EnchantedItem(ItemStack, i32),
    /// `brewed_potion`: the potion id of the taken stack (`None` without one).
    BrewedPotion(Option<String>),
    /// `construct_beacon` with the beacon levels.
    ConstructBeacon(i32),
    /// `used_ender_eye` with the squared horizontal distance to the found structure.
    UsedEnderEye(f64),
    /// `summoned_entity`, `tame_animal`: the entity.
    Entity(TriggerKind, Snapshot),
    /// `bred_animals`: parent, partner and the child (if any).
    BredAnimals(Snapshot, Snapshot, Option<Snapshot>),
    /// `cured_zombie_villager`: the zombie and the villager.
    CuredZombieVillager(Snapshot, Snapshot),
    /// `villager_trade`, `player_interacted_with_entity`, `player_sheared_equipment`,
    /// `thrown_item_picked_up_by_entity`, `thrown_item_picked_up_by_player`: the entity (none
    /// for an item picked up by nobody known) and the stack.
    EntityItem(TriggerKind, Option<Snapshot>, ItemStack),
    /// `item_durability_changed`: the stack (before) and the new damage value.
    ItemDurabilityChanged(ItemStack, i32),
    /// `levitation`: where it started and how long it lasts.
    Levitation(Vec3, i32),
    /// `effects_changed` with the entity that caused the change.
    EffectsChanged(Option<Snapshot>),
    /// `nether_travel`, `fall_from_height`, `ride_entity_in_lava`: the start position.
    Distance(TriggerKind, Vec3),
    /// `fall_after_explosion`: the start position and the cause.
    FallAfterExplosion(Vec3, Option<Snapshot>),
    /// `fishing_rod_hooked`: the rod, the hooked entity (or the hook), the stack of a hooked
    /// item entity and the caught items.
    FishingRodHooked(ItemStack, Snapshot, Option<ItemStack>, Vec<ItemStack>),
    /// `channeled_lightning`: the struck entities.
    ChanneledLightning(Vec<EntityView<'static>>),
    /// `killed_by_arrow`: the victims, the number of their types and the weapon.
    KilledByArrow(Vec<EntityView<'static>>, i32, Option<ItemStack>),
    /// `spear_mobs`: how many mobs a spear hit.
    SpearMobs(i32),
    /// `bee_nest_destroyed`: the block, the tool and the bees inside.
    BeeNestDestroyed(BlockState, ItemStack, i32),
    /// `target_hit`: the projectile and the signal strength.
    TargetHit(Snapshot, i32),
    /// `player_generates_container_loot` with the loot table id.
    GenerateLoot(String),
    /// `lightning_strike`: the bolt and the entities around it.
    LightningStrike(Snapshot, Vec<EntityView<'static>>),
}
