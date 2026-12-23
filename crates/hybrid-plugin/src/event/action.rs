//! Generated from the ABI's definition of the gameplay actions by `tests/generated.rs`: do not edit.

//! One event kind per gameplay action ([`gameplay_action`]) of an [`ActionEvent`]:
//! `load.on::<event::action::HangingPlace>()` handles only that action. Each says which
//! fields of the record it fills.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]

use hybrid_abi::events::{event, gameplay_action};

use super::{ActionEvent, EventKind};

/// Bukkit's `ExplosionPrimeEvent`: `entity` is about to explode; `amount` the
/// radius, `flags` 1 with fire (both changeable). Cancellable: no explosion.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum ExplosionPrime {}

impl EventKind for ExplosionPrime {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::EXPLOSION_PRIME
    }
}

/// `EntityTeleportEvent`: `entity` is about to teleport from `from` to `to`
/// (changeable). Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum EntityTeleport {}

impl EventKind for EntityTeleport {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ENTITY_TELEPORT
    }
}

/// `CreeperPowerEvent`: the creeper `entity` is about to be charged; `cause` one of
/// `power_cause`, `other` the lightning. Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum CreeperPower {}

impl EventKind for CreeperPower {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::CREEPER_POWER
    }
}

/// `SlimeSplitEvent`: the slime or magma cube `entity` is about to split into
/// `value` (changeable). Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum SlimeSplit {}

impl EventKind for SlimeSplit {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::SLIME_SPLIT
    }
}

/// `EntityEnterLoveModeEvent`: the animal `entity` fed by the player `other` (nil
/// for none) is about to be in love for `value` ticks (changeable). Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum EnterLoveMode {}

impl EventKind for EnterLoveMode {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ENTER_LOVE_MODE
    }
}

/// `PlayerShearEntityEvent`: the player `entity` is about to shear `other` with
/// `item` in hand `cause` (`players::hand`). Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum ShearEntity {}

impl EventKind for ShearEntity {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::SHEAR_ENTITY
    }
}

/// `PlayerLeashEntityEvent`: the player `other` is about to leash `entity` to the
/// `holder` (the player or a fence knot) with hand `cause`. Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum LeashEntity {}

impl EventKind for LeashEntity {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::LEASH_ENTITY
    }
}

/// `EntityUnleashEvent` (`PlayerUnleashEntityEvent` when `other` is a player):
/// `entity` is about to be unleashed for `cause` (`unleash_reason`); `flags` 1
/// when the lead drops (changeable). Cancellable only by players.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum UnleashEntity {}

impl EventKind for UnleashEntity {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::UNLEASH_ENTITY
    }
}

/// `ExpBottleEvent`: the bottle `entity` breaks and drops `value` experience
/// (changeable); `flags` 1 shows the effect (changeable); `other` the entity hit.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum ExpBottle {}

impl EventKind for ExpBottle {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::EXP_BOTTLE
    }
}

/// `FireworkExplodeEvent`: the firework `entity` is about to explode. Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum FireworkExplode {}

impl EventKind for FireworkExplode {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::FIREWORK_EXPLODE
    }
}

/// Paper's `PlayerPickupExperienceEvent`: the player `entity` is about to pick up
/// the orb `other`. Cancellable. Since 1.19: `value` is the pickup cooldown it gets
/// then, in ticks (Bukkit's `PlayerExpCooldownChangeEvent`; changeable).
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum PickupExperience {}

impl EventKind for PickupExperience {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::PICKUP_EXPERIENCE
    }
}

/// Paper's `PlayerArmorChangeEvent`: the armour of the player `entity` in slot
/// `cause` (`players::equipment_slot`) changed from `other_item` to `item`.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum ArmorChange {}

impl EventKind for ArmorChange {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ARMOR_CHANGE
    }
}

/// `PlayerItemCooldownEvent`: the player `entity` is about to get a cooldown of
/// `value` ticks (changeable) for the group `key` of `item`. Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum ItemCooldown {}

impl EventKind for ItemCooldown {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ITEM_COOLDOWN
    }
}

/// Paper's `EntityKnockbackEvent` family: `entity` is about to be pushed by `to`'s
/// position as a vector (changeable) for `cause` (`knockback_cause`) by `other`
/// (nil for none); `amount` the strength. Cancellable. Since 1.20: `amount` is the
/// strength after the knockback resistance and `from`'s position the velocity the
/// push starts from.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum Knockback {}

impl EventKind for Knockback {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::KNOCKBACK
    }
}

/// `EntityAirChangeEvent`: the air of `entity` is about to become `value`
/// (changeable). Cancellable.
///
/// Kind: `ENTITY_AIR_CHANGE`.
#[derive(Debug)]
pub enum AirChange {}

impl EventKind for AirChange {
    const KIND: u32 = event::ENTITY_AIR_CHANGE;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::AIR_CHANGE
    }
}

/// Paper's `PlayerElytraBoostEvent`: the player `entity` is about to boost with
/// the firework `item` from hand `cause`; `other` the firework entity, `flags` 1
/// consumes the item (changeable). Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum ElytraBoost {}

impl EventKind for ElytraBoost {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ELYTRA_BOOST
    }
}

/// `PlayerRiptideEvent`: the player `entity` used the trident `item` with Riptide;
/// `to`'s position is the velocity.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum Riptide {}

impl EventKind for Riptide {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::RIPTIDE
    }
}

/// `EntityBreakDoorEvent`: `entity` is about to break the door at `pos`.
/// Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum BreakDoor {}

impl EventKind for BreakDoor {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::BREAK_DOOR
    }
}

/// `SheepRegrowWoolEvent`: the sheep `entity` is about to regrow its wool.
/// Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum SheepRegrowWool {}

impl EventKind for SheepRegrowWool {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::SHEEP_REGROW_WOOL
    }
}

/// `BatToggleSleepEvent`: the bat `entity` is about to wake (`flags` 1: fall
/// asleep). Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum BatToggleSleep {}

impl EventKind for BatToggleSleep {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::BAT_TOGGLE_SLEEP
    }
}

/// Paper's `EntityAddToWorldEvent`: `entity` was added to the world.
///
/// Kind: `ENTITY_WORLD_CHANGE`.
#[derive(Debug)]
pub enum AddToWorld {}

impl EventKind for AddToWorld {
    const KIND: u32 = event::ENTITY_WORLD_CHANGE;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ADD_TO_WORLD
    }
}

/// Paper's `EntityRemoveFromWorldEvent` and `EntityRemoveEvent`: `entity` was
/// removed from the world for `cause` (`remove_cause`).
///
/// Kind: `ENTITY_WORLD_CHANGE`.
#[derive(Debug)]
pub enum RemoveFromWorld {}

impl EventKind for RemoveFromWorld {
    const KIND: u32 = event::ENTITY_WORLD_CHANGE;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::REMOVE_FROM_WORLD
    }
}

/// `EnderDragonChangePhaseEvent`: the dragon `entity` is about to change from phase
/// `extra` to `value` (changeable), both `dragon_phase` numbers. Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum DragonPhase {}

impl EventKind for DragonPhase {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::DRAGON_PHASE
    }
}

/// Paper's `PlayerNameEntityEvent`: the player `entity` is about to name `other`
/// with the name tag `item`. Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum NameEntity {}

impl EventKind for NameEntity {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::NAME_ENTITY
    }
}

/// Paper's `PlayerStopUsingItemEvent`: the player `entity` stopped using `item`
/// after `value` ticks.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum StopUsingItem {}

impl EventKind for StopUsingItem {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::STOP_USING_ITEM
    }
}

/// Paper's `EndermanEscapeEvent`: the enderman `entity` is about to teleport away
/// for `cause` (`escape_reason`). Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum EndermanEscape {}

impl EventKind for EndermanEscape {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ENDERMAN_ESCAPE
    }
}

/// Paper's `CreeperIgniteEvent`: the creeper `entity` is about to be ignited
/// (`flags` 1) or not. Cancellable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum CreeperIgnite {}

impl EventKind for CreeperIgnite {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::CREEPER_IGNITE
    }
}

/// Paper's `ThrownEggHatchEvent`: the egg `entity` hatches `value` chicks of type
/// `key` (`flags` 1 when it hatches); `value` and `flags` changeable.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum EggHatch {}

impl EventKind for EggHatch {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::EGG_HATCH
    }
}

/// Paper's `PlayerJumpEvent`: the player `entity` jumped from `from` to `to` (not
/// cancellable: the client has moved already).
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum PlayerJump {}

impl EventKind for PlayerJump {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::PLAYER_JUMP
    }
}

/// Since 1.10. Bukkit's `HangingPlaceEvent`: the player `other` (nil for none) is
/// about to place the hanging entity `entity` (an item frame, a painting, a leash
/// knot; not in the world yet) on the block `pos` at face `cause` (`Direction`
/// index; 6 for none, a knot) with `item` from hand `value` (`players::hand`).
/// Cancellable: nothing is placed and the item stays.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum HangingPlace {}

impl EventKind for HangingPlace {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::HANGING_PLACE
    }
}

/// Since 1.10. Bukkit's `HangingBreakEvent` (`HangingBreakByEntityEvent` when
/// `other` is set): the hanging entity `entity` is about to break for `cause`
/// (`hanging_cause`), removed by `other` (nil for none). Cancellable: it stays.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum HangingBreak {}

impl EventKind for HangingBreak {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::HANGING_BREAK
    }
}

/// Since 1.10. Bukkit's `EntityPlaceEvent`: the player `other` is about to place
/// `entity` (an armour stand, an end crystal, a boat, a minecart; not in the world
/// yet) against the block `pos` at face `cause` (`Direction` index) with `item`
/// from hand `value` (`players::hand`). Cancellable: nothing is placed and the
/// item stays.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum EntityPlace {}

impl EventKind for EntityPlace {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ENTITY_PLACE
    }
}

/// Since 1.10. Bukkit's `PlayerArmorStandManipulateEvent`: the player `entity` is
/// about to swap its `item` (hand `value`, `players::hand`) with the armour stand
/// `other`'s `other_item` in slot `cause` (`players::equipment_slot`).
/// Cancellable: nothing changes.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum ArmorStandManipulate {}

impl EventKind for ArmorStandManipulate {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ARMOR_STAND_MANIPULATE
    }
}

/// Since 1.10. Bukkit's `PlayerBucketEntityEvent`: the player `entity` is about to
/// put the mob `other` into a bucket: `item` the bucket it holds in hand `value`
/// (`players::hand`), `other_item` the filled bucket. Cancellable: nothing changes.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum BucketEntity {}

impl EventKind for BucketEntity {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::BUCKET_ENTITY
    }
}

/// Since 1.10. Paper's `PlayerOpenSignEvent`: the sign editor of the sign at `pos`
/// is about to open for the player `entity`, of its front (`value` 1) or back;
/// `cause` 0 a click on the sign, 1 the sign was just placed. Cancellable: no
/// editor opens.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum OpenSign {}

impl EventKind for OpenSign {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::OPEN_SIGN
    }
}

/// Since 1.10. Bukkit's `LingeringPotionSplashEvent`: the lingering potion `entity`
/// broke and made the area effect cloud `other` (`holder`: the entity it hit).
/// Cancellable: the cloud goes again.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum LingeringSplash {}

impl EventKind for LingeringSplash {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::LINGERING_SPLASH
    }
}

/// Since 1.11. Paper's `PlayerAttackEntityCooldownResetEvent`: the player `entity`
/// attacks `other` and its attack cooldown is about to start again; `amount` the
/// attack strength it attacked with (0 to 1). Cancellable: the cooldown goes on.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum AttackCooldownReset {}

impl EventKind for AttackCooldownReset {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ATTACK_COOLDOWN_RESET
    }
}

/// Since 1.11. Paper's `EntityLandEvent`: `entity` lands on the block `pos` after
/// falling `amount` blocks (changeable: the fall its landing counts, its damage).
/// Cancellable: the landing does nothing (no fall damage, no `fallOn` of the
/// block, no `hit_ground` game event); the fall distance is reset.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum EntityLand {}

impl EventKind for EntityLand {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ENTITY_LAND
    }
}

/// Since 1.11. Bukkit's `EntityPoseChangeEvent`: the pose of `entity` changed to
/// `value`, Vanilla's `Pose` id (0 standing, 5 crouching, 7 dying, ...). Players and
/// dying mobs.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum PoseChange {}

impl EventKind for PoseChange {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::POSE_CHANGE
    }
}

/// Since 1.16. Paper's `ClientTickEndEvent` (`CLIENT_TICK_END`): the client of the
/// player `entity` ended a tick.
///
/// Kind: `CLIENT_TICK_END`.
#[derive(Debug)]
pub enum ClientTickEnd {}

impl EventKind for ClientTickEnd {
    const KIND: u32 = event::CLIENT_TICK_END;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::CLIENT_TICK_END
    }
}

/// Since 1.16. Paper's `EntityMoveEvent` (`ENTITY_MOVE`): the mob `entity` moved or
/// turned in its tick from `from` to `to` (changeable: where it ends up).
/// Cancellable: it goes back to `from`.
///
/// Kind: `ENTITY_MOVE`.
#[derive(Debug)]
pub enum EntityMove {}

impl EventKind for EntityMove {
    const KIND: u32 = event::ENTITY_MOVE;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ENTITY_MOVE
    }
}

/// Since 1.16. Paper's `PlayerChunkLoadEvent` (`PLAYER_CHUNK_SEND`): the chunk at
/// `pos` (chunk coordinates in `x` and `z`) was sent to the player `entity`.
///
/// Kind: `PLAYER_CHUNK_SEND`.
#[derive(Debug)]
pub enum PlayerChunkLoad {}

impl EventKind for PlayerChunkLoad {
    const KIND: u32 = event::PLAYER_CHUNK_SEND;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::PLAYER_CHUNK_LOAD
    }
}

/// Since 1.16. Paper's `PlayerChunkUnloadEvent` (`PLAYER_CHUNK_SEND`): the player
/// `entity` was told to forget the chunk at `pos` (chunk coordinates in `x` and `z`).
///
/// Kind: `PLAYER_CHUNK_SEND`.
#[derive(Debug)]
pub enum PlayerChunkUnload {}

impl EventKind for PlayerChunkUnload {
    const KIND: u32 = event::PLAYER_CHUNK_SEND;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::PLAYER_CHUNK_UNLOAD
    }
}

/// Since 1.16. Paper's `EntityCollideWithEntityEvent` (`ENTITY_COLLIDE`): the mob
/// `entity` is about to push and be pushed by `other`. Cancellable: neither moves.
///
/// Kind: `ENTITY_COLLIDE`.
#[derive(Debug)]
pub enum EntityCollide {}

impl EventKind for EntityCollide {
    const KIND: u32 = event::ENTITY_COLLIDE;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ENTITY_COLLIDE
    }
}

/// Since 1.16. Paper's `EntityEffectTickEvent` (`ENTITY_EFFECT_TICK`): the effect
/// `key` with amplifier `value` is about to apply its tick to `entity` (healing,
/// poison damage, ...). Cancellable: this tick does nothing, the effect stays.
///
/// Kind: `ENTITY_EFFECT_TICK`.
#[derive(Debug)]
pub enum EffectTick {}

impl EventKind for EffectTick {
    const KIND: u32 = event::ENTITY_EFFECT_TICK;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::EFFECT_TICK
    }
}

/// Since 1.16. Paper's `EntityJumpEvent` (`ENTITY_JUMP`): the mob `entity` is about
/// to jump from the ground. Cancellable: it does not jump.
///
/// Kind: `ENTITY_JUMP`.
#[derive(Debug)]
pub enum EntityJump {}

impl EventKind for EntityJump {
    const KIND: u32 = event::ENTITY_JUMP;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ENTITY_JUMP
    }
}

/// Since 1.16. Paper's `EntityPathfindEvent` (`ENTITY_PATHFIND`): the mob `entity`
/// is about to search a path to the block `pos` (`other`: the entity it follows,
/// nil for none). Cancellable: it finds no path.
///
/// Kind: `ENTITY_PATHFIND`.
#[derive(Debug)]
pub enum EntityPathfind {}

impl EventKind for EntityPathfind {
    const KIND: u32 = event::ENTITY_PATHFIND;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ENTITY_PATHFIND
    }
}

/// Since 1.16. Bukkit's `PlayerVelocityEvent`: the velocity `to` (its position as a
/// vector, changeable) is about to be sent to the player `entity` after it was hurt
/// or pushed. Cancellable: the client keeps its own.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum PlayerVelocity {}

impl EventKind for PlayerVelocity {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::PLAYER_VELOCITY
    }
}

/// Since 1.16. Paper's `PlayerFailMoveEvent`: the move of the player `entity` from
/// `from` to `to` failed a check, `cause` 0 moved too quickly, 1 moved wrongly;
/// `flags` bit 0 lets it through, bit 1 logs the warning (both changeable); since
/// 1.47 the other bits of `fail_move_flag` say more about cause 1.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum FailMove {}

impl EventKind for FailMove {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::FAIL_MOVE
    }
}

/// Since 1.22. Paper's `EndermanAttackPlayerEvent` (`ENDERMAN_ATTACK_PLAYER`): the
/// enderman `entity` checks whether the player `other` stares at it
/// (`isBeingStaredBy`); `flags` bit 0 is set when Vanilla says it does.
/// Cancellable: the enderman takes it as not staring (a handler starts from a
/// cancelled event where bit 0 is clear).
///
/// Kind: `ENDERMAN_ATTACK_PLAYER`.
#[derive(Debug)]
pub enum EndermanAttackPlayer {}

impl EventKind for EndermanAttackPlayer {
    const KIND: u32 = event::ENDERMAN_ATTACK_PLAYER;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ENDERMAN_ATTACK_PLAYER
    }
}

/// Since 1.22. Paper's `EntityAttemptSpinAttackEvent`: the riptide spin of the
/// player `entity` is about to hit `other`. Cancellable: no attack, the spin goes
/// on.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum SpinAttack {}

impl EventKind for SpinAttack {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::SPIN_ATTACK
    }
}

/// Since 1.22. Paper's `EntityInsideBlockEvent` (`ENTITY_INSIDE_BLOCK`): the block at
/// `pos` is about to act on `entity` inside it (`entityInside`). Cancellable: it
/// does nothing to the entity this time. Since 1.24 for every block that acts on
/// entities inside it; the events of all blocks of an entity's way in a tick come
/// before the effects of any of them (Vanilla applies some at once, e.g. cactus
/// damage).
///
/// Kind: `ENTITY_INSIDE_BLOCK`.
#[derive(Debug)]
pub enum InsideBlock {}

impl EventKind for InsideBlock {
    const KIND: u32 = event::ENTITY_INSIDE_BLOCK;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::INSIDE_BLOCK
    }
}

/// Since 1.23. Paper's `SlimeSwimEvent` (`SLIME_PATHFIND`): the slime, magma cube or
/// sulfur cube `entity` in water or lava is about to swim up (its float goal starts or
/// goes on). Cancellable: it does not.
///
/// Kind: `SLIME_PATHFIND`.
#[derive(Debug)]
pub enum SlimeSwim {}

impl EventKind for SlimeSwim {
    const KIND: u32 = event::SLIME_PATHFIND;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::SLIME_SWIM
    }
}

/// Since 1.23. Paper's `SlimeTargetLivingEntityEvent` (`SLIME_PATHFIND`): the cube
/// `entity` is about to go for its target `other` (its attack goal starts or goes
/// on). Cancellable: it does not.
///
/// Kind: `SLIME_PATHFIND`.
#[derive(Debug)]
pub enum SlimeTarget {}

impl EventKind for SlimeTarget {
    const KIND: u32 = event::SLIME_PATHFIND;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::SLIME_TARGET
    }
}

/// Since 1.23. Paper's `SlimeWanderEvent` (`SLIME_PATHFIND`): the cube `entity` is
/// about to keep on jumping on its own (its goal starts or goes on). Cancellable: it
/// does not.
///
/// Kind: `SLIME_PATHFIND`.
#[derive(Debug)]
pub enum SlimeWander {}

impl EventKind for SlimeWander {
    const KIND: u32 = event::SLIME_PATHFIND;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::SLIME_WANDER
    }
}

/// Since 1.23. Paper's `SlimeChangeDirectionEvent` (`SLIME_PATHFIND`): the cube
/// `entity` chose the new direction `amount` (yaw in degrees, changeable).
/// Cancellable: it keeps its direction this tick.
///
/// Kind: `SLIME_PATHFIND`.
#[derive(Debug)]
pub enum SlimeChangeDirection {}

impl EventKind for SlimeChangeDirection {
    const KIND: u32 = event::SLIME_PATHFIND;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::SLIME_CHANGE_DIRECTION
    }
}

/// Since 1.23. Paper's `PlayerNaturallySpawnCreaturesEvent` (`PLAYER_NATURAL_SPAWN`):
/// natural spawning is about to pick the chunks around the player `entity`; `value`
/// is the radius in chunks (changeable, 0 to 127). Cancellable: the player's chunks
/// are left out.
///
/// Kind: `PLAYER_NATURAL_SPAWN`.
#[derive(Debug)]
pub enum PlayerNaturalSpawn {}

impl EventKind for PlayerNaturalSpawn {
    const KIND: u32 = event::PLAYER_NATURAL_SPAWN;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::PLAYER_NATURAL_SPAWN
    }
}

/// Since 1.23. Bukkit's `EntityInteractEvent`: the entity `entity` (no player) is
/// about to trigger the block at `pos` by touching it (a pressure plate, a tripwire,
/// farmland it tramples). Cancellable: it does not.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum EntityInteract {}

impl EventKind for EntityInteract {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ENTITY_INTERACT
    }
}

/// Since 1.37. Paper's `PlayerFlowerPotManipulateEvent`: the player `entity` is about
/// to place (`flags` 1) or take `item` in or out of the flower pot at `pos`.
/// Cancellable: nothing changes.
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum FlowerPotManipulate {}

impl EventKind for FlowerPotManipulate {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::FLOWER_POT_MANIPULATE
    }
}

/// Since 1.38. Bukkit's `ArrowBodyCountChangeEvent` (`setArrowCount`): the arrows stuck
/// in the body of the living `entity` are about to change from `extra` to `value`
/// (changeable, not negative): one fell out, or an arrow hit it. Cancellable: the
/// count stays (a falling-out starts its countdown again).
///
/// Kind: `GAMEPLAY_ACTION`.
#[derive(Debug)]
pub enum ArrowBodyCount {}

impl EventKind for ArrowBodyCount {
    const KIND: u32 = event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;

    fn accepts(event: &ActionEvent<'_>) -> bool {
        event.action() == gameplay_action::ARROW_BODY_COUNT
    }
}
