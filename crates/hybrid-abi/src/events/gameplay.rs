//! Event records of survival gameplay since 1.4: exhaustion, item durability, experience
//! levels, toggles, item entities and spawning; status effects and the actions of
//! entities ([`ActionEvent`]).

use crate::prelude::*;

decl! {
    types {}
    consts {
        /// Since 1.4. What makes a player exhausted ([`ExhaustionEvent::reason`]).
        pub mod exhaustion_reason: u32 {
            /// Anything else.
            UNKNOWN = 0,
            /// Mining a block.
            BLOCK_MINED = 1,
            /// The hunger effect.
            HUNGER_EFFECT = 2,
            /// Taking damage.
            DAMAGED = 3,
            /// Attacking.
            ATTACK = 4,
            /// A sprinting jump.
            JUMP_SPRINT = 5,
            /// A jump.
            JUMP = 6,
            /// Swimming.
            SWIM = 7,
            /// Walking under water.
            WALK_UNDERWATER = 8,
            /// Walking on water.
            WALK_ON_WATER = 9,
            /// Sneaking.
            CROUCH = 10,
            /// Walking.
            WALK = 11,
            /// Natural regeneration.
            REGEN = 12,
            /// Sprinting.
            SPRINT = 13,
        }
        /// Since 1.4. What [`EntityToggleEvent::toggle`] toggles.
        pub mod toggle_kind: u32 {
            /// Gliding with an elytra.
            GLIDE = 0,
            /// Swimming.
            SWIM = 1,
            /// Sitting (cats, wolves, parrots, foxes, pandas, camels).
            SIT = 2,
        }
        /// Since 1.4. What happens to a status effect ([`PotionEffectEvent::action`]).
        pub mod effect_action: u32 {
            /// It is added.
            ADDED = 0,
            /// An active one changes.
            CHANGED = 1,
            /// All effects are cleared (one event per effect).
            CLEARED = 2,
            /// It is removed.
            REMOVED = 3,
        }
        /// Since 1.4. Why a status effect changes ([`PotionEffectEvent::cause`]).
        pub mod effect_cause: u32 {
            /// Anything else.
            UNKNOWN = 0,
            /// An area effect cloud.
            AREA_EFFECT_CLOUD = 1,
            /// A tipped or spectral arrow.
            ARROW = 2,
            /// A mob's attack (cave spider, bee, wither skeleton, husk, stray, wither).
            ATTACK = 3,
            /// An axolotl helping a player.
            AXOLOTL = 4,
            /// A beacon.
            BEACON = 5,
            /// A command.
            COMMAND = 6,
            /// A conduit.
            CONDUIT = 7,
            /// A conversion (a zombie villager cured, a mob converted).
            CONVERSION = 8,
            /// A death (effects end).
            DEATH = 9,
            /// A dolphin's grace.
            DOLPHIN = 10,
            /// The effect ran out.
            EXPIRATION = 11,
            /// Food (stew, golden apple, honey bottle, ...).
            FOOD = 12,
            /// An illusioner's spell.
            ILLUSION = 13,
            /// Milk.
            MILK = 14,
            /// A potion drunk.
            POTION_DRINK = 15,
            /// A splash potion.
            POTION_SPLASH = 16,
            /// A spider spawned with an effect.
            SPIDER_SPAWN = 17,
            /// A totem of undying.
            TOTEM = 18,
            /// A turtle shell.
            TURTLE_HELMET = 19,
            /// A villager rewarded after a trade.
            VILLAGER_TRADE = 20,
            /// A warden's darkness.
            WARDEN = 21,
            /// A wither rose.
            WITHER_ROSE = 22,
            /// A nautilus.
            NAUTILUS = 23,
            /// A raid captain's omen.
            PATROL_CAPTAIN = 24,
            /// Since 1.16. A plugin's call.
            PLUGIN = 25,
        }
        /// Since 1.4. What an [`ActionEvent`] is; each names the fields it fills. The kind is
        /// `GAMEPLAY_ACTION` but for `AIR_CHANGE` (`ENTITY_AIR_CHANGE`) and `ADD_TO_WORLD` /
        /// `REMOVE_FROM_WORLD` (`ENTITY_WORLD_CHANGE`).
        pub mod gameplay_action: u32 {
            /// Bukkit's `ExplosionPrimeEvent`: `entity` is about to explode; `amount` the
            /// radius, `flags` 1 with fire (both changeable). Cancellable: no explosion.
            EXPLOSION_PRIME = 0,
            /// `EntityTeleportEvent`: `entity` is about to teleport from `from` to `to`
            /// (changeable). Cancellable.
            ENTITY_TELEPORT = 1,
            /// `CreeperPowerEvent`: the creeper `entity` is about to be charged; `cause` one of
            /// [`power_cause`], `other` the lightning. Cancellable.
            CREEPER_POWER = 2,
            /// `SlimeSplitEvent`: the slime or magma cube `entity` is about to split into
            /// `value` (changeable). Cancellable.
            SLIME_SPLIT = 3,
            /// `EntityEnterLoveModeEvent`: the animal `entity` fed by the player `other` (nil
            /// for none) is about to be in love for `value` ticks (changeable). Cancellable.
            ENTER_LOVE_MODE = 4,
            /// `PlayerShearEntityEvent`: the player `entity` is about to shear `other` with
            /// `item` in hand `cause` (`players::hand`). Cancellable.
            SHEAR_ENTITY = 5,
            /// `PlayerLeashEntityEvent`: the player `other` is about to leash `entity` to the
            /// `holder` (the player or a fence knot) with hand `cause`. Cancellable.
            LEASH_ENTITY = 6,
            /// `EntityUnleashEvent` (`PlayerUnleashEntityEvent` when `other` is a player):
            /// `entity` is about to be unleashed for `cause` ([`unleash_reason`]); `flags` 1
            /// when the lead drops (changeable). Cancellable only by players.
            UNLEASH_ENTITY = 7,
            /// `ExpBottleEvent`: the bottle `entity` breaks and drops `value` experience
            /// (changeable); `flags` 1 shows the effect (changeable); `other` the entity hit.
            EXP_BOTTLE = 8,
            /// `FireworkExplodeEvent`: the firework `entity` is about to explode. Cancellable.
            FIREWORK_EXPLODE = 9,
            /// Paper's `PlayerPickupExperienceEvent`: the player `entity` is about to pick up
            /// the orb `other`. Cancellable. Since 1.19: `value` is the pickup cooldown it gets
            /// then, in ticks (Bukkit's `PlayerExpCooldownChangeEvent`; changeable).
            PICKUP_EXPERIENCE = 10,
            /// Paper's `PlayerArmorChangeEvent`: the armour of the player `entity` in slot
            /// `cause` (`players::equipment_slot`) changed from `other_item` to `item`.
            ARMOR_CHANGE = 11,
            /// `PlayerItemCooldownEvent`: the player `entity` is about to get a cooldown of
            /// `value` ticks (changeable) for the group `key` of `item`. Cancellable.
            ITEM_COOLDOWN = 12,
            /// Paper's `EntityKnockbackEvent` family: `entity` is about to be pushed by `to`'s
            /// position as a vector (changeable) for `cause` ([`knockback_cause`]) by `other`
            /// (nil for none); `amount` the strength. Cancellable. Since 1.20: `amount` is the
            /// strength after the knockback resistance and `from`'s position the velocity the
            /// push starts from.
            KNOCKBACK = 13,
            /// `EntityAirChangeEvent`: the air of `entity` is about to become `value`
            /// (changeable). Cancellable.
            AIR_CHANGE = 14,
            /// Paper's `PlayerElytraBoostEvent`: the player `entity` is about to boost with
            /// the firework `item` from hand `cause`; `other` the firework entity, `flags` 1
            /// consumes the item (changeable). Cancellable.
            ELYTRA_BOOST = 15,
            /// `PlayerRiptideEvent`: the player `entity` used the trident `item` with Riptide;
            /// `to`'s position is the velocity.
            RIPTIDE = 16,
            /// `EntityBreakDoorEvent`: `entity` is about to break the door at `pos`.
            /// Cancellable.
            BREAK_DOOR = 17,
            /// `SheepRegrowWoolEvent`: the sheep `entity` is about to regrow its wool.
            /// Cancellable.
            SHEEP_REGROW_WOOL = 18,
            /// `BatToggleSleepEvent`: the bat `entity` is about to wake (`flags` 1: fall
            /// asleep). Cancellable.
            BAT_TOGGLE_SLEEP = 19,
            /// Paper's `EntityAddToWorldEvent`: `entity` was added to the world.
            ADD_TO_WORLD = 20,
            /// Paper's `EntityRemoveFromWorldEvent` and `EntityRemoveEvent`: `entity` was
            /// removed from the world for `cause` ([`remove_cause`]).
            REMOVE_FROM_WORLD = 21,
            /// `EnderDragonChangePhaseEvent`: the dragon `entity` is about to change from phase
            /// `extra` to `value` (changeable), both `dragon_phase` numbers. Cancellable.
            DRAGON_PHASE = 22,
            /// Paper's `PlayerNameEntityEvent`: the player `entity` is about to name `other`
            /// with the name tag `item`. Cancellable.
            NAME_ENTITY = 23,
            /// Paper's `PlayerStopUsingItemEvent`: the player `entity` stopped using `item`
            /// after `value` ticks.
            STOP_USING_ITEM = 24,
            /// Paper's `EndermanEscapeEvent`: the enderman `entity` is about to teleport away
            /// for `cause` ([`escape_reason`]). Cancellable.
            ENDERMAN_ESCAPE = 25,
            /// Paper's `CreeperIgniteEvent`: the creeper `entity` is about to be ignited
            /// (`flags` 1) or not. Cancellable.
            CREEPER_IGNITE = 26,
            /// Paper's `ThrownEggHatchEvent`: the egg `entity` hatches `value` chicks of type
            /// `key` (`flags` 1 when it hatches); `value` and `flags` changeable.
            EGG_HATCH = 27,
            /// Paper's `PlayerJumpEvent`: the player `entity` jumped from `from` to `to` (not
            /// cancellable: the client has moved already).
            PLAYER_JUMP = 28,
            /// Since 1.10. Bukkit's `HangingPlaceEvent`: the player `other` (nil for none) is
            /// about to place the hanging entity `entity` (an item frame, a painting, a leash
            /// knot; not in the world yet) on the block `pos` at face `cause` (`Direction`
            /// index; 6 for none, a knot) with `item` from hand `value` (`players::hand`).
            /// Cancellable: nothing is placed and the item stays.
            HANGING_PLACE = 29,
            /// Since 1.10. Bukkit's `HangingBreakEvent` (`HangingBreakByEntityEvent` when
            /// `other` is set): the hanging entity `entity` is about to break for `cause`
            /// ([`hanging_cause`]), removed by `other` (nil for none). Cancellable: it stays.
            HANGING_BREAK = 30,
            /// Since 1.10. Bukkit's `EntityPlaceEvent`: the player `other` is about to place
            /// `entity` (an armour stand, an end crystal, a boat, a minecart; not in the world
            /// yet) against the block `pos` at face `cause` (`Direction` index) with `item`
            /// from hand `value` (`players::hand`). Cancellable: nothing is placed and the
            /// item stays.
            ENTITY_PLACE = 31,
            /// Since 1.10. Bukkit's `PlayerArmorStandManipulateEvent`: the player `entity` is
            /// about to swap its `item` (hand `value`, `players::hand`) with the armour stand
            /// `other`'s `other_item` in slot `cause` (`players::equipment_slot`).
            /// Cancellable: nothing changes.
            ARMOR_STAND_MANIPULATE = 32,
            /// Since 1.10. Bukkit's `PlayerBucketEntityEvent`: the player `entity` is about to
            /// put the mob `other` into a bucket: `item` the bucket it holds in hand `value`
            /// (`players::hand`), `other_item` the filled bucket. Cancellable: nothing changes.
            BUCKET_ENTITY = 33,
            /// Since 1.10. Paper's `PlayerOpenSignEvent`: the sign editor of the sign at `pos`
            /// is about to open for the player `entity`, of its front (`value` 1) or back;
            /// `cause` 0 a click on the sign, 1 the sign was just placed. Cancellable: no
            /// editor opens.
            OPEN_SIGN = 34,
            /// Since 1.10. Bukkit's `LingeringPotionSplashEvent`: the lingering potion `entity`
            /// broke and made the area effect cloud `other` (`holder`: the entity it hit).
            /// Cancellable: the cloud goes again.
            LINGERING_SPLASH = 35,
            /// Since 1.11. Paper's `PlayerAttackEntityCooldownResetEvent`: the player `entity`
            /// attacks `other` and its attack cooldown is about to start again; `amount` the
            /// attack strength it attacked with (0 to 1). Cancellable: the cooldown goes on.
            ATTACK_COOLDOWN_RESET = 36,
            /// Since 1.11. Paper's `EntityLandEvent`: `entity` lands on the block `pos` after
            /// falling `amount` blocks (changeable: the fall its landing counts, its damage).
            /// Cancellable: the landing does nothing (no fall damage, no `fallOn` of the
            /// block, no `hit_ground` game event); the fall distance is reset.
            ENTITY_LAND = 37,
            /// Since 1.11. Bukkit's `EntityPoseChangeEvent`: the pose of `entity` changed to
            /// `value`, Vanilla's `Pose` id (0 standing, 5 crouching, 7 dying, ...). Players and
            /// dying mobs.
            POSE_CHANGE = 38,
            /// Since 1.16. Paper's `ClientTickEndEvent` (`CLIENT_TICK_END`): the client of the
            /// player `entity` ended a tick.
            CLIENT_TICK_END = 39,
            /// Since 1.16. Paper's `EntityMoveEvent` (`ENTITY_MOVE`): the mob `entity` moved or
            /// turned in its tick from `from` to `to` (changeable: where it ends up).
            /// Cancellable: it goes back to `from`.
            ENTITY_MOVE = 40,
            /// Since 1.16. Paper's `PlayerChunkLoadEvent` (`PLAYER_CHUNK_SEND`): the chunk at
            /// `pos` (chunk coordinates in `x` and `z`) was sent to the player `entity`.
            PLAYER_CHUNK_LOAD = 41,
            /// Since 1.16. Paper's `PlayerChunkUnloadEvent` (`PLAYER_CHUNK_SEND`): the player
            /// `entity` was told to forget the chunk at `pos` (chunk coordinates in `x` and `z`).
            PLAYER_CHUNK_UNLOAD = 42,
            /// Since 1.16. Paper's `EntityCollideWithEntityEvent` (`ENTITY_COLLIDE`): the mob
            /// `entity` is about to push and be pushed by `other`. Cancellable: neither moves.
            ENTITY_COLLIDE = 43,
            /// Since 1.16. Paper's `EntityEffectTickEvent` (`ENTITY_EFFECT_TICK`): the effect
            /// `key` with amplifier `value` is about to apply its tick to `entity` (healing,
            /// poison damage, ...). Cancellable: this tick does nothing, the effect stays.
            EFFECT_TICK = 44,
            /// Since 1.16. Paper's `EntityJumpEvent` (`ENTITY_JUMP`): the mob `entity` is about
            /// to jump from the ground. Cancellable: it does not jump.
            ENTITY_JUMP = 45,
            /// Since 1.16. Paper's `EntityPathfindEvent` (`ENTITY_PATHFIND`): the mob `entity`
            /// is about to search a path to the block `pos` (`other`: the entity it follows,
            /// nil for none). Cancellable: it finds no path.
            ENTITY_PATHFIND = 46,
            /// Since 1.16. Bukkit's `PlayerVelocityEvent`: the velocity `to` (its position as a
            /// vector, changeable) is about to be sent to the player `entity` after it was hurt
            /// or pushed. Cancellable: the client keeps its own.
            PLAYER_VELOCITY = 47,
            /// Since 1.16. Paper's `PlayerFailMoveEvent`: the move of the player `entity` from
            /// `from` to `to` failed a check, `cause` 0 moved too quickly, 1 moved wrongly;
            /// `flags` bit 0 lets it through, bit 1 logs the warning (both changeable); since
            /// 1.47 the other bits of [`fail_move_flag`] say more about cause 1.
            FAIL_MOVE = 48,
            /// Since 1.22. Paper's `EndermanAttackPlayerEvent` (`ENDERMAN_ATTACK_PLAYER`): the
            /// enderman `entity` checks whether the player `other` stares at it
            /// (`isBeingStaredBy`); `flags` bit 0 is set when Vanilla says it does.
            /// Cancellable: the enderman takes it as not staring (a handler starts from a
            /// cancelled event where bit 0 is clear).
            ENDERMAN_ATTACK_PLAYER = 49,
            /// Since 1.22. Paper's `EntityAttemptSpinAttackEvent`: the riptide spin of the
            /// player `entity` is about to hit `other`. Cancellable: no attack, the spin goes
            /// on.
            SPIN_ATTACK = 50,
            /// Since 1.22. Paper's `EntityInsideBlockEvent` (`ENTITY_INSIDE_BLOCK`): the block at
            /// `pos` is about to act on `entity` inside it (`entityInside`). Cancellable: it
            /// does nothing to the entity this time. Since 1.24 for every block that acts on
            /// entities inside it; the events of all blocks of an entity's way in a tick come
            /// before the effects of any of them (Vanilla applies some at once, e.g. cactus
            /// damage).
            INSIDE_BLOCK = 51,
            /// Since 1.23. Paper's `SlimeSwimEvent` (`SLIME_PATHFIND`): the slime, magma cube or
            /// sulfur cube `entity` in water or lava is about to swim up (its float goal starts or
            /// goes on). Cancellable: it does not.
            SLIME_SWIM = 52,
            /// Since 1.23. Paper's `SlimeTargetLivingEntityEvent` (`SLIME_PATHFIND`): the cube
            /// `entity` is about to go for its target `other` (its attack goal starts or goes
            /// on). Cancellable: it does not.
            SLIME_TARGET = 53,
            /// Since 1.23. Paper's `SlimeWanderEvent` (`SLIME_PATHFIND`): the cube `entity` is
            /// about to keep on jumping on its own (its goal starts or goes on). Cancellable: it
            /// does not.
            SLIME_WANDER = 54,
            /// Since 1.23. Paper's `SlimeChangeDirectionEvent` (`SLIME_PATHFIND`): the cube
            /// `entity` chose the new direction `amount` (yaw in degrees, changeable).
            /// Cancellable: it keeps its direction this tick.
            SLIME_CHANGE_DIRECTION = 55,
            /// Since 1.23. Paper's `PlayerNaturallySpawnCreaturesEvent` (`PLAYER_NATURAL_SPAWN`):
            /// natural spawning is about to pick the chunks around the player `entity`; `value`
            /// is the radius in chunks (changeable, 0 to 127). Cancellable: the player's chunks
            /// are left out.
            PLAYER_NATURAL_SPAWN = 56,
            /// Since 1.23. Bukkit's `EntityInteractEvent`: the entity `entity` (no player) is
            /// about to trigger the block at `pos` by touching it (a pressure plate, a tripwire,
            /// farmland it tramples). Cancellable: it does not.
            ENTITY_INTERACT = 57,
            /// Since 1.37. Paper's `PlayerFlowerPotManipulateEvent`: the player `entity` is about
            /// to place (`flags` 1) or take `item` in or out of the flower pot at `pos`.
            /// Cancellable: nothing changes.
            FLOWER_POT_MANIPULATE = 58,
            /// Since 1.38. Bukkit's `ArrowBodyCountChangeEvent` (`setArrowCount`): the arrows stuck
            /// in the body of the living `entity` are about to change from `extra` to `value`
            /// (changeable, not negative): one fell out, or an arrow hit it. Cancellable: the
            /// count stays (a falling-out starts its countdown again).
            ARROW_BODY_COUNT = 59,
        }
        /// Since 1.10. Why a hanging entity breaks ([`gameplay_action::HANGING_BREAK`]),
        /// Bukkit's `HangingBreakEvent.RemoveCause`.
        pub mod hanging_cause: u32 {
            /// Anything else (damage without an entity).
            DEFAULT = 0,
            /// An entity broke it.
            ENTITY = 1,
            /// An explosion.
            EXPLOSION = 2,
            /// A block took its place.
            OBSTRUCTION = 3,
            /// It lost its support.
            PHYSICS = 4,
        }
        /// Since 1.4. Why a creeper is charged ([`gameplay_action::CREEPER_POWER`]).
        pub mod power_cause: u32 {
            /// Lightning.
            LIGHTNING = 0,
            /// Set on otherwise.
            SET_ON = 1,
            /// Set off.
            SET_OFF = 2,
        }
        /// Since 1.4. Why a lead comes off ([`gameplay_action::UNLEASH_ENTITY`]).
        pub mod unleash_reason: u32 {
            /// The holder is gone.
            HOLDER_GONE = 0,
            /// A player took it off.
            PLAYER_UNLEASH = 1,
            /// Too far from the holder.
            DISTANCE = 2,
            /// The leashed entity is gone.
            LEASHED_GONE = 3,
            /// Anything else.
            UNKNOWN = 4,
        }
        /// Since 1.47. Flags of a failed move ([`gameplay_action::FAIL_MOVE`]).
        pub mod fail_move_flag: u32 {
            /// The move goes through (changeable).
            ALLOWED = 1,
            /// The warning is logged (changeable).
            WARN = 2,
            /// Paper's `CLIPPED_INTO_BLOCK`: the player would be in a block it was not in
            /// before. A move that was wrong too is reported twice, without this flag first.
            CLIPPED = 4,
            /// Paper's `MOVED_INTO_UNLOADED_CHUNK`: the client was not sent the chunk there yet.
            UNLOADED_CHUNK = 8,
        }
        /// Since 1.4. Why an entity is pushed ([`gameplay_action::KNOCKBACK`]).
        pub mod knockback_cause: u32 {
            /// Damage without an attacker.
            DAMAGE = 0,
            /// An entity's attack.
            ENTITY_ATTACK = 1,
            /// An explosion.
            EXPLOSION = 2,
            /// A blocking shield pushes back the attacker.
            SHIELD_BLOCK = 3,
            /// A sweep attack.
            SWEEP_ATTACK = 4,
            /// A push by an attack that is no damage (wind charge, mace smash).
            PUSH = 5,
            /// Anything else.
            UNKNOWN = 6,
        }
        /// Since 1.4. Why an entity leaves the world ([`gameplay_action::REMOVE_FROM_WORLD`]).
        pub mod remove_cause: u32 {
            /// It died.
            DEATH = 0,
            /// It despawned.
            DESPAWN = 1,
            /// It was dropped (into an item).
            DROP = 2,
            /// It entered a block (a bee into its hive).
            ENTER_BLOCK = 3,
            /// It exploded.
            EXPLODE = 4,
            /// It hit something (a projectile).
            HIT = 5,
            /// It merged into another.
            MERGE = 6,
            /// It fell out of the world.
            OUT_OF_WORLD = 7,
            /// It was picked up.
            PICKUP = 8,
            /// Its player left.
            PLAYER_QUIT = 9,
            /// A plugin removed it.
            PLUGIN = 10,
            /// It turned into another entity.
            TRANSFORMATION = 11,
            /// Its chunk unloaded.
            UNLOAD = 12,
            /// Anything else.
            DISCARD = 13,
        }
        /// Since 1.4. Why an enderman teleports away ([`gameplay_action::ENDERMAN_ESCAPE`]).
        pub mod escape_reason: u32 {
            /// It runs from its target.
            RUNAWAY = 0,
            /// Hit by a projectile or indirect damage.
            INDIRECT = 1,
            /// After a critical hit.
            CRITICAL_HIT = 2,
            /// Stared at.
            STARE = 3,
            /// In water or rain.
            DROWN = 4,
        }
    }
    structs {
        /// `ENTITY_EXHAUSTION`. Since 1.4.
        pub struct ExhaustionEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// One of [`exhaustion_reason`].
            pub reason: u32,
            /// The exhaustion; changeable.
            pub amount: f32,
        }
        /// `ITEM_DAMAGE`. Since 1.4.
        pub struct ItemDamageEvent {
            /// Header; cancellable: the item keeps its durability.
            pub header: EventHeader,
            /// The entity holding or wearing it.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The item.
            pub item: ItemStack,
            /// The damage after Unbreaking; changeable.
            pub damage: i32,
            /// The damage before Unbreaking.
            pub original: i32,
        }
        /// `ITEM_BREAK`. Since 1.4.
        pub struct EntityItemEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The item (before it broke).
            pub item: ItemStack,
        }
        /// `PLAYER_ITEM_MEND`. Since 1.4.
        pub struct ItemMendEvent {
            /// Header; cancellable: the experience goes to the player instead.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The item.
            pub item: ItemStack,
            /// The equipment slot, one of `players::equipment_slot`.
            pub slot: u32,
            /// The orb.
            pub orb: Uuid,
            /// The durability it repairs; changeable.
            pub repair: i32,
            /// The experience it uses for that.
            pub experience: i32,
        }
        /// `PLAYER_LEVEL_CHANGE`. Since 1.4.
        pub struct LevelChangeEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The level before.
            pub old_level: i32,
            /// The level now.
            pub new_level: i32,
        }
        /// `ENTITY_TOGGLE`. Since 1.4.
        pub struct EntityToggleEvent {
            /// Header; cancellable: nothing changes.
            pub header: EventHeader,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// One of [`toggle_kind`].
            pub toggle: u32,
            /// Whether it starts.
            pub on: Bool,
        }
        /// `ENTITY_MERGE`. Since 1.4.
        pub struct MergeEvent {
            /// Header; cancellable: both stay.
            pub header: EventHeader,
            /// The item or orb that merges into the other and goes.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The one that stays.
            pub target: Uuid,
        }
        /// `PRE_CREATURE_SPAWN`. Since 1.4.
        pub struct PreSpawnEvent {
            /// Header; cancellable: no mob is made.
            pub header: EventHeader,
            /// The mob's type.
            pub kind: Key,
            /// Where.
            pub at: Location,
            /// One of [`spawn_reason`](crate::events::spawn_reason).
            pub reason: u32,
            /// The spawner (`spawn_reason::SPAWNER` only).
            pub spawner: BlockPos,
            /// When cancelled: whether the spawner or the spawn cycle stops trying this tick;
            /// changeable.
            pub abort: Bool,
        }
        /// `ENTITY_POTION_EFFECT`. Since 1.4.
        pub struct PotionEffectEvent {
            /// Header; cancellable: nothing changes.
            pub header: EventHeader,
            /// The living entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The effect, e.g. the key of `minecraft:speed`.
            pub effect: Key,
            /// One of [`effect_action`].
            pub action: u32,
            /// One of [`effect_cause`].
            pub cause: u32,
            /// The entity that applies it ([`Uuid::NIL`] for none).
            pub source: Uuid,
            /// Whether there was an effect before; the `old_` fields are 0 otherwise.
            pub had_old: Bool,
            /// Its amplifier (0 is level I).
            pub old_amplifier: i32,
            /// Its duration in ticks (-1: infinite).
            pub old_duration: i32,
            /// Its bits of [`effect_flag`](crate::entities::effect_flag).
            pub old_flags: u32,
            /// Whether there is an effect after; the `new_` fields are 0 otherwise.
            pub has_new: Bool,
            /// Its amplifier.
            pub new_amplifier: i32,
            /// Its duration in ticks.
            pub new_duration: i32,
            /// Its bits of [`effect_flag`](crate::entities::effect_flag).
            pub new_flags: u32,
            /// [`effect_action::CHANGED`]: whether the new effect replaces the old one;
            /// changeable.
            pub replace: Bool,
        }
        /// `GAMEPLAY_ACTION`, `ENTITY_AIR_CHANGE`, `ENTITY_WORLD_CHANGE`. Since 1.4. One record for the smaller actions of entities;
        /// [`Self::action`] says which and which fields it fills (the others are empty).
        pub struct ActionEvent {
            /// Header; cancellable where the action says so.
            pub header: EventHeader,
            /// One of [`gameplay_action`].
            pub action: u32,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// A second entity ([`Uuid::NIL`] for none).
            pub other: Uuid,
            /// Its type.
            pub other_kind: Key,
            /// A third entity ([`Uuid::NIL`] for none).
            pub holder: Uuid,
            /// A code of the action.
            pub cause: u32,
            /// An identifier of the action.
            pub key: Key,
            /// An item.
            pub item: ItemStack,
            /// A second item.
            pub other_item: ItemStack,
            /// A block.
            pub pos: BlockPos,
            /// Where from.
            pub from: Location,
            /// Where to, or a vector as its position; changeable where the action says so.
            pub to: Location,
            /// A number; changeable where the action says so.
            pub amount: f64,
            /// An integer; changeable where the action says so.
            pub value: i32,
            /// A second integer.
            pub extra: i32,
            /// Flags; changeable where the action says so.
            pub flags: u32,
        }
    }
}
