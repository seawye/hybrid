//! The codes the game writes into its hook events ([`Event::cause`](super::Event::cause),
//! [`Event::flags`](super::Event::flags) and the action records) and into the plugin goal API.
//! The game owns these values; a plugin bridge maps them to its own (the plugin ABI's bridge uses
//! the same values and guards that they stay the same).

/// Declares code groups as modules of `u32` constants and lists every code in [`ALL`], so no
/// code can be left out.
macro_rules! codes {
    ($( $(#[$gdoc:meta])* pub mod $group:ident { $( $(#[$doc:meta])* $name:ident = $value:expr, )* } )*) => {
        $(
            $(#[$gdoc])*
            pub mod $group {
                $( $(#[$doc])* pub const $name: u32 = $value; )*
            }
        )*

        /// Every code: its group, its name and its value.
        pub const ALL: &[(&str, &str, u32)] = &[
            $( $( (stringify!($group), stringify!($name), $group::$name), )* )*
        ];
    };
}

codes! {
    /// Hands.
    pub mod hand {
        /// The main hand.
        MAIN = 0,
        /// The off hand.
        OFF = 1,
    }

    /// What a plugin goal's tick does (`GoalAction::actions`).
    pub mod goal_action {
        /// Walk to `move_to` at `speed` (the navigation's path finding).
        MOVE = 1,
        /// Look at `look_at`.
        LOOK = 2,
        /// Jump.
        JUMP = 4,
        /// Target `target` (`Uuid::NIL` forgets the target).
        TARGET = 8,
        /// Stop moving.
        STOP = 16,
    }

    /// Which Vanilla goals `clear_goals` removes.
    pub mod goal_clear {
        /// The goal selector's goals.
        GOALS = 1,
        /// The target selector's goals.
        TARGETS = 2,
    }

    /// What a plugin goal controls (`GoalSpec::flags`), Vanilla's `Goal.Flag`.
    pub mod goal_flag {
        /// Movement.
        MOVE = 1,
        /// Looking.
        LOOK = 2,
        /// Jumping.
        JUMP = 4,
        /// The target (target selector goals).
        TARGET = 8,
    }

    /// Bits of `MoveQuery::flags`, `MoveResult::flags` and of the event `PLAYER_MOVE`.
    pub mod move_flag {
        /// Query: the box stands on the ground, so it may step up. Result: the movement ends
        /// on the ground. Event: the client says so.
        ON_GROUND = 1,
        /// Result: the movement was cut along X.
        COLLIDED_X = 2,
        /// Result: the movement was cut along Y.
        COLLIDED_Y = 4,
        /// Result: the movement was cut along Z.
        COLLIDED_Z = 8,
        /// Result: cut along X or Z. Event: the client says so.
        HORIZONTAL_COLLISION = 16,
    }

    /// Flags of an explosion (`explode`, the event `ENTITY_EXPLODE`).
    pub mod explode_flag {
        /// It breaks blocks.
        BREAK_BLOCKS = 1,
        /// It sets fire.
        FIRE = 2,
    }

    /// Flags of `EffectSpec::flags`.
    pub mod effect_flag {
        /// Ambient (as from a beacon).
        AMBIENT = 1,
        /// Without particles.
        HIDE_PARTICLES = 2,
        /// Without the icon in the inventory and HUD.
        HIDE_ICON = 4,
    }

    /// Since 1.13. Why an experience orb was added (`prop::XP_ORB_REASON`; Paper's
    /// `ExperienceOrb.SpawnReason`).
    pub mod xp_orb_reason {
        /// Not known (another way, or added by a command or plugin).
        UNKNOWN = 0,
        /// A player died.
        PLAYER_DEATH = 1,
        /// Another living entity died.
        ENTITY_DEATH = 2,
        /// Taken from a furnace, smoker or blast furnace.
        FURNACE = 3,
        /// Animals bred.
        BREED = 4,
        /// A trade with a villager or wandering trader.
        VILLAGER_TRADE = 5,
        /// A catch on a fishing rod.
        FISHING = 6,
        /// A block broken.
        BLOCK_BREAK = 7,
        /// A bottle o' enchanting broke.
        EXP_BOTTLE = 8,
        /// An item taken from a grindstone.
        GRINDSTONE = 9,
    }

    /// What `AttributeChangeEvent::change` changes.
    pub mod attribute_change {
        /// The base value is set.
        BASE = 0,
        /// A modifier is added.
        MODIFIER_ADD = 1,
        /// A modifier is removed.
        MODIFIER_REMOVE = 2,
    }

    /// Why a cauldron changes (`CauldronEvent::reason`).
    pub mod cauldron_reason {
        /// Anything else.
        UNKNOWN = 0,
        /// A bucket was filled from it.
        BUCKET_FILL = 1,
        /// A bucket was emptied into it.
        BUCKET_EMPTY = 2,
        /// A bottle was filled from it.
        BOTTLE_FILL = 3,
        /// A bottle was emptied into it.
        BOTTLE_EMPTY = 4,
        /// A banner was washed.
        BANNER_WASH = 5,
        /// Dyed armor was washed.
        ARMOR_WASH = 6,
        /// A shulker box was washed.
        SHULKER_WASH = 7,
        /// A burning entity was put out.
        EXTINGUISH = 8,
        /// Its content evaporated.
        EVAPORATE = 9,
        /// Rain, snow or dripstone filled it.
        NATURAL_FILL = 10,
    }

    /// Click types of menus (`ClickEvent::click`), Vanilla's ids.
    pub mod click {
        /// Picks up or puts down (left or right click).
        PICKUP = 0,
        /// Shift click.
        QUICK_MOVE = 1,
        /// A number key or the off-hand key (`button` the hotbar slot, 40 the off hand).
        SWAP = 2,
        /// Middle click (creative).
        CLONE = 3,
        /// Drops (Q, with control the stack).
        THROW = 4,
        /// A drag step.
        QUICK_CRAFT = 5,
        /// Double click: collects the stack.
        PICKUP_ALL = 6,
    }

    /// What sets an entity on fire (`CombustEvent::cause`).
    pub mod combust_cause {
        /// Neither a block nor an entity (sunlight, lightning).
        OTHER = 0,
        /// An entity (`CombustEvent::combuster`): Fire Aspect, burning arrows,
        /// fireballs.
        ENTITY = 1,
        /// A block (`CombustEvent::pos`): fire, lava, campfires, magma-like blocks.
        BLOCK = 2,
    }

    /// Since 1.4. What happens to a status effect (`PotionEffectEvent::action`).
    pub mod effect_action {
        /// It is added.
        ADDED = 0,
        /// An active one changes.
        CHANGED = 1,
        /// All effects are cleared (one event per effect).
        CLEARED = 2,
        /// It is removed.
        REMOVED = 3,
    }

    /// Since 1.4. Why a status effect changes (`PotionEffectEvent::cause`).
    pub mod effect_cause {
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

    /// Since 1.4. Why an enderman teleports away (`gameplay_action::ENDERMAN_ESCAPE`).
    pub mod escape_reason {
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

    /// Since 1.4. What makes a player exhausted (`ExhaustionEvent::reason`).
    pub mod exhaustion_reason {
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

    /// What a player does with a fishing rod (`FishEvent::state`).
    pub mod fish_state {
        /// The rod is cast.
        FISHING = 0,
        /// The bobber pulls a hooked entity.
        CAUGHT_ENTITY = 1,
        /// A fish (or other fishing loot) is caught.
        CAUGHT_FISH = 2,
        /// The bobber is reeled in from the ground.
        IN_GROUND = 3,
        /// The bobber is reeled in with nothing.
        REEL_IN = 4,
    }

    /// Since 1.4. What an `ActionEvent` is; each names the fields it fills. The kind is
    /// `GAMEPLAY_ACTION` but for `AIR_CHANGE` (`ENTITY_AIR_CHANGE`) and `ADD_TO_WORLD` /
    /// `REMOVE_FROM_WORLD` (`ENTITY_WORLD_CHANGE`).
    pub mod gameplay_action {
        /// Bukkit's `ExplosionPrimeEvent`: `entity` is about to explode; `amount` the
        /// radius, `flags` 1 with fire (both changeable). Cancellable: no explosion.
        EXPLOSION_PRIME = 0,
        /// `EntityTeleportEvent`: `entity` is about to teleport from `from` to `to`
        /// (changeable). Cancellable.
        ENTITY_TELEPORT = 1,
        /// `CreeperPowerEvent`: the creeper `entity` is about to be charged; `cause` one of
        /// `power_cause`, `other` the lightning. Cancellable.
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
        /// `entity` is about to be unleashed for `cause` (`unleash_reason`); `flags` 1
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
        /// position as a vector (changeable) for `cause` (`knockback_cause`) by `other`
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
        /// removed from the world for `cause` (`remove_cause`).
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
        /// for `cause` (`escape_reason`). Cancellable.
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
        /// (`hanging_cause`), removed by `other` (nil for none). Cancellable: it stays.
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
        /// 1.47 the other bits of [`fail_move_flag`](super::fail_move_flag) say more about cause 1.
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

    /// Since 1.10. Why a hanging entity breaks (`gameplay_action::HANGING_BREAK`),
    /// Bukkit's `HangingBreakEvent.RemoveCause`.
    pub mod hanging_cause {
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

    /// Which menu prepares its result (`CraftPrepareEvent::flags`).
    pub mod craft_prepare {
        /// A crafter's.
        CRAFTER = 1,
        /// The crafter's menu is being built.
        OPENING = 2,
    }

    /// Which container a hopper looks for (`HopperSearchEvent::flags`).
    pub mod hopper_search {
        /// The container it pushes into (else the one it pulls from).
        DESTINATION = 1,
        /// A container was found; a handler clears it for none.
        FOUND = 2,
    }

    /// What set a block on fire (`IgniteEvent::cause`).
    pub mod ignite_cause {
        /// Anything else.
        UNKNOWN = 0,
        /// Flint and steel or a fire charge used by a player.
        FLINT_AND_STEEL = 1,
        /// Lava.
        LAVA = 2,
        /// Lightning.
        LIGHTNING = 3,
        /// Fire spreading.
        SPREAD = 4,
        /// A fireball.
        FIREBALL = 5,
        /// An explosion.
        EXPLOSION = 6,
        /// A burning projectile.
        ARROW = 7,
    }

    /// The keys a player holds (`InputEvent::keys`), as the client's `player_input`
    /// reports them. Since 1.3.
    pub mod input_key {
        /// Forward.
        FORWARD = 1,
        /// Backward.
        BACKWARD = 2,
        /// Left.
        LEFT = 4,
        /// Right.
        RIGHT = 8,
        /// Jump.
        JUMP = 16,
        /// Sneak.
        SNEAK = 32,
        /// Sprint.
        SPRINT = 64,
    }

    /// What a player does (`InteractEvent::action`).
    pub mod interact {
        /// Uses the item on a block (right click on a block).
        USE_ON_BLOCK = 0,
        /// Uses the item in the air (right click).
        USE_ITEM = 1,
        /// Hits a block (left click, start of breaking it).
        LEFT_CLICK_BLOCK = 2,
        /// Swings in the air (left click).
        LEFT_CLICK_AIR = 3,
        /// Steps on a pressure plate, tripwire or farmland (the item is empty).
        PHYSICAL = 4,
    }

    /// What a player does with an item frame (`ItemFrameChangeEvent::action`). Since 1.30.
    pub mod item_frame_action {
        /// Puts an item into the empty frame.
        PLACE = 0,
        /// Takes the item out (hits the frame).
        REMOVE = 1,
        /// Turns the item.
        ROTATE = 2,
    }

    /// Since 1.4. Why an entity is pushed (`gameplay_action::KNOCKBACK`).
    pub mod knockback_cause {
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

    /// What caused lightning (`LightningEvent::cause`).
    pub mod lightning_cause {
        /// Anything else.
        UNKNOWN = 0,
        /// A thunderstorm.
        WEATHER = 1,
        /// A trident with channeling.
        TRIDENT = 2,
        /// A command.
        COMMAND = 3,
        /// A skeleton trap.
        TRAP = 4,
        /// A plugin.
        CUSTOM = 5,
    }

    /// Flags of menu events.
    pub mod menu_flag {
        /// The menu was opened by a plugin (`inventories.open_menu`).
        PLUGIN = 1,
        /// Since 1.11. `INVENTORY_CLOSE`: the player closed it itself (its client); without
        /// it the server closed it.
        CLIENT = 2,
        /// Since 1.48. `INVENTORY_CLOSE`: another menu opens for the player.
        REPLACED = 4,
        /// Since 1.48. `INVENTORY_CLOSE`: the player goes to another world.
        WORLD_LEFT = 8,
        /// Since 1.48. `INVENTORY_CLOSE`: the player leaves the server or respawns.
        PLAYER_LEFT = 16,
        /// Since 1.48. `INVENTORY_CLOSE`: the menu cannot stay open: its block, entity or world is
        /// gone or out of reach, or the player is dead.
        UNUSABLE = 32,
    }

    /// Portals (`PortalEvent::portal`).
    pub mod portal_kind {
        /// A nether portal.
        NETHER = 0,
        /// An end portal.
        END = 1,
        /// An end gateway.
        END_GATEWAY = 2,
    }

    /// Since 1.4. Why a creeper is charged (`gameplay_action::CREEPER_POWER`).
    pub mod power_cause {
        /// Lightning.
        LIGHTNING = 0,
        /// Set on otherwise.
        SET_ON = 1,
        /// Set off.
        SET_OFF = 2,
    }

    /// Why a raid stopped (`RaidEvent::reason` of `RAID_STOP`).
    pub mod raid_stop_reason {
        /// The difficulty became peaceful.
        PEACE = 0,
        /// It ran out of time.
        TIMEOUT = 1,
        /// It was won or lost.
        FINISHED = 2,
        /// Its raiders could not spawn.
        UNSPAWNABLE = 3,
        /// Its center is no village any more.
        NOT_IN_VILLAGE = 4,
    }

    /// Why a living entity regains health (`RegainHealthEvent::reason`).
    pub mod regain_reason {
        /// Natural regeneration on peaceful.
        REGEN = 0,
        /// Natural regeneration of a fed player.
        SATIATED = 1,
        /// Eating (a tamed animal fed).
        EATING = 2,
        /// An end crystal heals the ender dragon.
        ENDER_CRYSTAL = 3,
        /// Instant Health (or Instant Damage on the undead).
        MAGIC = 4,
        /// The Regeneration effect.
        MAGIC_REGEN = 5,
        /// A wither charging up after it was built.
        WITHER_SPAWN = 6,
        /// A wither's skull killed something.
        WITHER = 7,
        /// Anything else (golems repaired, plugins).
        CUSTOM = 8,
    }

    /// Since 1.4. Why an entity leaves the world (`gameplay_action::REMOVE_FROM_WORLD`).
    pub mod remove_cause {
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

    /// Resource pack statuses (`ResourcePackEvent::status`), Vanilla's action ids.
    pub mod resource_pack_status {
        /// Loaded.
        SUCCESSFULLY_LOADED = 0,
        /// The player declined it.
        DECLINED = 1,
        /// The download failed.
        FAILED_DOWNLOAD = 2,
        /// The player accepted it.
        ACCEPTED = 3,
        /// Downloaded.
        DOWNLOADED = 4,
        /// The URL is invalid.
        INVALID_URL = 5,
        /// Reloading failed.
        FAILED_RELOAD = 6,
        /// The client discarded it.
        DISCARDED = 7,
    }

    /// Why an entity spawns (`EntitySpawnEvent::reason`): Vanilla's `EntitySpawnReason`
    /// from 1 on.
    pub mod spawn_reason {
        /// Entities without a Vanilla reason (items, projectiles, experience orbs,
        /// lightning).
        DEFAULT = 0,
        /// Natural spawning.
        NATURAL = 1,
        /// World generation.
        CHUNK_GENERATION = 2,
        /// A monster spawner.
        SPAWNER = 3,
        /// A structure being placed.
        STRUCTURE = 4,
        /// Breeding.
        BREEDING = 5,
        /// Summoned by a mob.
        MOB_SUMMONED = 6,
        /// A jockey's rider.
        JOCKEY = 7,
        /// An event (cat and phantom spawning, wandering traders).
        EVENT = 8,
        /// A conversion.
        CONVERSION = 9,
        /// Zombie reinforcements.
        REINFORCEMENT = 10,
        /// Triggered (golems built, ...).
        TRIGGERED = 11,
        /// Emptied from a bucket.
        BUCKET = 12,
        /// A spawn egg or another spawning item.
        SPAWN_ITEM_USE = 13,
        /// `/summon`.
        COMMAND = 14,
        /// A dispenser.
        DISPENSER = 15,
        /// A patrol.
        PATROL = 16,
        /// A trial spawner.
        TRIAL_SPAWNER = 17,
        /// Arrived from another world.
        DIMENSION_TRAVEL = 18,
        /// A plugin.
        PLUGIN = 19,
    }

    /// Why a mob changes its target (`EntityTargetEvent::reason`).
    pub mod target_reason {
        /// Anything else.
        UNKNOWN = 0,
        /// The nearest player.
        CLOSEST_PLAYER = 1,
        /// The nearest entity of a kind it hunts.
        CLOSEST_ENTITY = 2,
        /// It was hurt by the target.
        RETALIATE = 3,
        /// Its owner was hurt by or hurt the target.
        OWNER = 4,
        /// It defends a village.
        DEFEND_VILLAGE = 5,
        /// It forgets its target (lost, dead or out of reach).
        FORGET = 6,
        /// Anger (memories, neutral mobs, raids).
        ANGER = 7,
        /// A plugin.
        PLUGIN = 8,
    }

    /// Flags of a failed move (`gameplay_action::FAIL_MOVE`).
    pub mod fail_move_flag {
        /// The move goes through (changeable).
        ALLOWED = 1,
        /// The warning is logged (changeable).
        WARN = 2,
        /// Paper's `CLIPPED_INTO_BLOCK`: the player would be in a block it was not in before.
        CLIPPED = 4,
        /// Paper's `MOVED_INTO_UNLOADED_CHUNK`: the client was not sent the chunk there yet.
        UNLOADED_CHUNK = 8,
    }

    /// Why a player is teleported (`PlayerTeleportEvent::cause`).
    pub mod teleport_cause {
        /// Anything else.
        UNKNOWN = 0,
        /// `/tp`, `/teleport`, `/spreadplayers` and similar commands.
        COMMAND = 1,
        /// A plugin.
        PLUGIN = 2,
        /// An ender pearl.
        ENDER_PEARL = 3,
        /// A chorus fruit or another consumable that teleports.
        CONSUMABLE = 4,
        /// A spectator teleports to an entity.
        SPECTATE = 5,
        /// An end gateway.
        END_GATEWAY = 6,
        /// Dismounting a vehicle.
        DISMOUNT = 7,
        /// A nether portal.
        NETHER_PORTAL = 8,
        /// An end portal.
        END_PORTAL = 9,
    }

    /// What primed TNT (`TntPrimeEvent::cause`).
    pub mod tnt_cause {
        /// Fire or lava next to it, or a burning projectile's fire.
        FIRE = 0,
        /// Redstone power.
        REDSTONE = 1,
        /// A player (flint and steel, fire charge).
        PLAYER = 2,
        /// An explosion.
        EXPLOSION = 3,
        /// A burning projectile.
        PROJECTILE = 4,
        /// An unstable TNT block was broken.
        BLOCK_BREAK = 5,
        /// A dispenser placed it primed.
        DISPENSER = 6,
    }

    /// Since 1.4. What `EntityToggleEvent::toggle` toggles.
    pub mod toggle_kind {
        /// Gliding with an elytra.
        GLIDE = 0,
        /// Swimming.
        SWIM = 1,
        /// Sitting (cats, wolves, parrots, foxes, pandas, camels).
        SIT = 2,
    }

    /// Why an entity turns into another (`TransformEvent::reason`).
    pub mod transform_reason {
        /// Anything else.
        UNKNOWN = 0,
        /// A zombie villager is cured.
        CURED = 1,
        /// A villager is killed by a zombie and becomes a zombie villager.
        INFECTION = 2,
        /// A zombie drowns, or a husk turns into a zombie.
        DROWNED = 3,
        /// A skeleton freezes into a stray.
        FROZEN = 4,
        /// Struck by lightning.
        LIGHTNING = 5,
        /// A piglin or hoglin zombifies in the overworld.
        PIGLIN_ZOMBIFIED = 6,
        /// A mooshroom is sheared.
        SHEARED = 7,
        /// A slime or magma cube splits.
        SPLIT = 8,
        /// A tadpole grows up.
        METAMORPHOSIS = 9,
    }

    /// Since 1.4. Why a lead comes off (`gameplay_action::UNLEASH_ENTITY`).
    pub mod unleash_reason {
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

    /// Flags of `VehicleCollisionEvent::flags`.
    pub mod vehicle_collision {
        /// The vehicle does not pick the entity up; changeable.
        NO_PICKUP = 1,
        /// The vehicle and the entity do not push each other; changeable.
        NO_COLLISION = 2,
    }
}
