//! `hybrid.entities`: entities (players too) on their owner: where they are, spawning and
//! removing them, properties, names, passengers, attributes, effects, persistent data.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Properties of entities for `get` and `set` (players too; the `PLAYER_*` ones only
        /// players). Flags are [`value_tag::BOOL`], counts [`value_tag::INT`], the others
        /// [`value_tag::FLOAT`] unless they say otherwise; `set` converts numbers.
        pub mod prop: u32 {
            /// Health of a living entity (0 kills it).
            HEALTH = 1,
            /// Its maximum health (read only; the `max_health` attribute).
            MAX_HEALTH = 2,
            /// Absorption hearts.
            ABSORPTION = 3,
            /// Ticks it still burns.
            FIRE_TICKS = 4,
            /// Ticks it froze in powder snow.
            FREEZE_TICKS = 5,
            /// Air supply in ticks.
            AIR = 6,
            /// Fall distance in blocks.
            FALL_DISTANCE = 7,
            /// Without gravity.
            NO_GRAVITY = 8,
            /// Silent.
            SILENT = 9,
            /// Glowing (the flag of its data, not the effect).
            GLOWING = 10,
            /// Invulnerable (except to creative players and the void).
            INVULNERABLE = 11,
            /// A mob without AI.
            NO_AI = 12,
            /// A mob that never despawns.
            PERSISTENT = 13,
            /// Its custom name is always shown.
            CUSTOM_NAME_VISIBLE = 14,
            /// Invisible (the shared flag, not the effect).
            INVISIBLE = 15,
            /// On the ground (read only).
            ON_GROUND = 16,
            /// The age of an animal or villager (negative: a baby).
            AGE = 17,
            /// Ticks it exists (read only for players).
            TICKS_LIVED = 18,
            /// Ticks before it may use a portal again.
            PORTAL_COOLDOWN = 19,
            /// Sneaking (the shared crouching flag; settable since 1.3, a player's client sets its
            /// own again with its next input).
            SNEAKING = 20,
            /// Sprinting (the shared flag; settable since 1.3, a player's client sets its own
            /// again with its next input).
            SPRINTING = 21,
            /// The entity's network id in packets (read only).
            NETWORK_ID = 22,
            /// The width of its bounding box in blocks, for its current pose and size (read
            /// only).
            WIDTH = 23,
            /// The height of its bounding box in blocks (read only).
            HEIGHT = 24,
            /// Its yaw (`yRot`) in degrees; setting it turns it in place without a teleport (a
            /// player's only on the server: its client keeps its own).
            YAW = 25,
            /// Its pitch (`xRot`) in degrees, -90 to 90.
            PITCH = 26,
            /// The yaw of its head (`yHeadRot`) in degrees.
            HEAD_YAW = 27,
            /// The yaw of a living entity's body (`yBodyRot`) in degrees.
            BODY_YAW = 28,
            /// Its pose (`Pose` in protocol order: 0 standing, 1 fall flying, 2 sleeping, 3
            /// swimming, 5 crouching, ...); set only for an NPC or a mannequin.
            POSE = 29,
            /// An NPC's Vanilla AI (its goals, target selection and kind-specific AI); its
            /// navigation and movement run either way. [`status::INVALID_ARGUMENT`] for an
            /// entity that is no NPC.
            NPC_AI = 30,
            /// Whether a mob follows a path of its navigation (read only).
            NAVIGATING = 31,
            /// Setting it makes a mob jump with its next AI tick; reads false.
            JUMP = 32,
            /// Whether a player NPC is shown in the tab list.
            NPC_LISTED = 33,
            /// The hand ([`hand`]) whose item a living entity uses now, -1 while it uses none
            /// (read only).
            ITEM_USE_HAND = 34,
            /// Ticks the item use still takes (0 while none goes on). Set (players): the use
            /// going on ends that many ticks from now.
            ITEM_USE_REMAINING = 35,
            /// Setting it to a hand ([`hand`]) starts using the item in that hand as
            /// `LivingEntity.startUsingItem` does (players; reads 0).
            ITEM_USE_START = 36,
            /// Setting it ends the item use as one of [`item_use_end`] says; mobs take only
            /// `STOP` (reads 0).
            ITEM_USE_END = 37,
            /// Ticks left in which hits only count by what they deal above the last one
            /// (`invulnerableTime`).
            NO_DAMAGE_TICKS = 38,
            /// Since 1.1. The damage of the last hit that counted in full (`lastHurt`): within
            /// [`prop::NO_DAMAGE_TICKS`] a hit counts only by what it deals above it.
            LAST_DAMAGE = 39,
            /// Since 1.1. The ticks of invulnerability a full hit gives (20 in Vanilla, not
            /// saved); hits count only above the last one while more than half of them are left.
            MAX_NO_DAMAGE_TICKS = 40,
            /// Since 1.1. Whether players see the entity unless one is told otherwise by
            /// `Players.set_entity_hidden` (not saved).
            VISIBLE_BY_DEFAULT = 41,
            /// Since 1.2. Whether a `Shearable` (sheep, mooshroom, snow golem, bogged, copper
            /// golem, sulfur cube) is ready to be sheared (`readyForShearing`; read only).
            READY_TO_SHEAR = 42,
            /// Since 1.3. Gliding (`setSharedFlag(7)`, fall flying): the next tick ends it
            /// unless the entity can glide, as in Vanilla.
            GLIDING = 43,
            /// Since 1.3. Swimming (`setSwimming`): the next tick ends it out of water, as in
            /// Vanilla.
            SWIMMING = 44,
            /// Since 1.4. Tame (`TamableAnimal.isTame`, `AbstractHorse.isTamed`): a tamable
            /// animal set wild loses its owner, a wolf gets its tame or wild health.
            TAMED = 45,
            /// Since 1.4. An axolotl playing dead (`DATA_PLAYING_DEAD`; its next tick sets it
            /// from its brain again, as in Vanilla).
            PLAYING_DEAD = 46,
            /// Since 1.4. The spell an evoker or illusioner casts (`IllagerSpell` id: 0 none,
            /// 1 summon vex, 2 fangs, 3 wololo, 4 disappear, 5 blindness).
            SPELL = 47,
            /// Since 1.4. A strider shivering out of warm blocks (`DATA_SUFFOCATING`).
            SHIVERING = 48,
            /// Since 1.4. A vex or ghast charging its attack (`isCharging`).
            CHARGING = 49,
            /// Since 1.4. The game time a neutral mob's anger ends (`anger_end_time`; -1 or a
            /// time not after the world's game time: not angry).
            ANGER_END = 50,
            /// Since 1.7. Whether a living entity collides (Paper's `LivingEntity.collides`): 0, it
            /// neither pushes nor is pushed. Not saved, as on Paper.
            COLLIDABLE = 51,
            /// Since 1.7. Whether a mob is aware (Paper's `Mob.aware`): 0, it runs no AI (goals,
            /// brain, navigation), only physics. Saved as Paper's `Bukkit.Aware`.
            AWARE = 52,
            /// Since 1.7. Whether a fireball's or primed TNT's explosion (a small fireball's hit)
            /// sets fire (`Explosive.isIncendiary`): 0 or 1; -1 (also to set) leaves it to
            /// Vanilla (`mobGriefing` for fireballs, no fire for TNT). Not saved, as on Paper.
            INCENDIARY = 53,
            /// Since 1.7. A living entity's maximum air in ticks (`getMaxAirSupply`, 300 for most
            /// types): the cap its air refills to. Saved as Paper's `Bukkit.MaxAirSupply`.
            MAX_AIR = 54,
            /// Since 1.7. A horse's or llama's maximum temper (Paper's `maxDomestication`, the
            /// type's 100 or 30 without one): the cap feeding raises the temper to and the bound
            /// of the taming roll. 1 or more; saved as Paper's `Bukkit.MaxDomestication`.
            MAX_DOMESTICATION = 55,
            /// Since 1.7. Whether mobs may pick a dropped item up (Paper's `canMobPickup`). Not
            /// saved, as on Paper.
            MOB_PICKUP = 56,
            /// Since 1.7. Whether an armor stand ticks (Paper's `ArmorStand.canTick`): 0, it
            /// neither moves nor falls, only dies. Saved as Paper's `Paper.CanTickOverride`.
            ARMOR_STAND_TICKS = 57,
            /// Since 1.7. Whether anything moves an armor stand (Paper's `ArmorStand.canMove`):
            /// 0, its own motion, pistons and pushes leave it in place. Not saved, as on Paper.
            ARMOR_STAND_MOVES = 58,
            /// Since 1.7. A plugin's maximum speed of a minecart in blocks per tick on dry land
            /// (Bukkit's `maxSpeed`; halved in water, the furnace minecart's share of it) or -1
            /// (to set: any negative value): Vanilla's (0.4, or the `max_minecart_speed` rule /
            /// 20 with the minecart experiment). Not saved.
            MINECART_MAX_SPEED = 59,
            /// Since 1.7. Whether an empty minecart slows down more than a ridden one (Bukkit's
            /// `slowWhenEmpty`, true in Vanilla). Not saved.
            MINECART_SLOW_WHEN_EMPTY = 60,
            /// Since 1.9. Whether the entity is saved with its chunk (Bukkit's
            /// `Entity.isPersistent`, 1 unless a plugin set it): 0, it is gone once its chunk
            /// unloads or the server stops. Players are saved either way. Not saved, as on Paper.
            SAVED = 61,
            /// Players: food level, 0 to 20.
            PLAYER_FOOD = 64,
            /// Players: saturation, 0 to the food level.
            PLAYER_SATURATION = 65,
            /// Players: exhaustion, 0 to 40.
            PLAYER_EXHAUSTION = 66,
            /// Players: experience level.
            PLAYER_XP_LEVEL = 67,
            /// Players: progress to the next level, 0 to 1.
            PLAYER_XP_PROGRESS = 68,
            /// Players: total experience points (read only).
            PLAYER_XP_TOTAL = 69,
            /// Players: game mode, one of [`game_mode`] (set: as `/gamemode`, with its event).
            PLAYER_GAME_MODE = 70,
            /// Players: flying now.
            PLAYER_FLYING = 71,
            /// Players: may fly (a game mode change sets it again; taking it away ends the
            /// flight).
            PLAYER_MAY_FLY = 72,
            /// Players: flying speed, -1 to 1 (Vanilla's default 0.05).
            PLAYER_FLY_SPEED = 73,
            /// Players: walking speed, -1 to 1 (Vanilla's default 0.1; set: the
            /// `movement_speed` base too).
            PLAYER_WALK_SPEED = 74,
            /// Players: the selected hotbar slot, 0 to 8.
            PLAYER_SELECTED_SLOT = 75,
            /// Players: ignored by the night skip: counts as sleeping while another player
            /// sleeps (not saved).
            PLAYER_SLEEPING_IGNORED = 76,
            /// Players: an own time, only sent to the player (not saved). Set: an own time that
            /// runs on with the world's, this many ticks ahead (0: the world's time again).
            /// Get: the offset, 0 without one.
            PLAYER_TIME = 77,
            /// Players: set: an own time that stands still at the world's day start plus this
            /// many ticks. Get: whether the own time stands still.
            PLAYER_TIME_FIXED = 78,
            /// Players: an own weather, only sent to the player (not saved): 0 the world's, 1
            /// clear, 2 downfall.
            PLAYER_WEATHER = 79,
            /// Since 1.3. Players: ticks per heal while saturated with a full food bar (Vanilla's
            /// 10, not saved; a respawn starts over at it).
            PLAYER_SATURATED_REGEN_RATE = 80,
            /// Since 1.3. Players: ticks per heal at a food level of 18 or more without
            /// saturation (Vanilla's 80, not saved).
            PLAYER_UNSATURATED_REGEN_RATE = 81,
            /// Since 1.3. Players: ticks per starvation hit at food level 0 (Vanilla's 80, not
            /// saved).
            PLAYER_STARVATION_RATE = 82,
            /// Since 1.7. Minecarts: the factor of the X motion off rails on the ground per tick
            /// (Bukkit's derailed velocity modifier, 0.5 in Vanilla). Not saved.
            MINECART_DERAILED_X = 96,
            /// Since 1.7. Minecarts: as [`prop::MINECART_DERAILED_X`] for Y.
            MINECART_DERAILED_Y = 97,
            /// Since 1.7. Minecarts: as [`prop::MINECART_DERAILED_X`] for Z.
            MINECART_DERAILED_Z = 98,
            /// Since 1.7. Minecarts: the factor of the X motion off rails in the air per tick
            /// (Bukkit's flying velocity modifier, the air drag 0.95 in Vanilla). Not saved.
            MINECART_FLYING_X = 99,
            /// Since 1.7. Minecarts: as [`prop::MINECART_FLYING_X`] for Y.
            MINECART_FLYING_Y = 100,
            /// Since 1.7. Minecarts: as [`prop::MINECART_FLYING_X`] for Z.
            MINECART_FLYING_Z = 101,
            /// Since 1.6. A fishing hook's state (`FishHookState` id: 0 flying, 1 hooked in an
            /// entity, 2 bobbing; read only).
            HOOK_STATE = 128,
            /// Since 1.6. Whether a fishing hook fishes in open water (`openWater`: treasure
            /// can bite; read only).
            HOOK_OPEN_WATER = 129,
            /// Since 1.6. The entity a fishing hook is hooked in (`hookedIn`), a
            /// [`value_tag::UUID`] (nil: none). Set: as `setHookedEntity`, an entity of the
            /// hook's world or nil; the hook's next tick follows it.
            HOOK_HOOKED = 130,
            /// Since 1.6. Ticks until a fish starts to swim to a bobbing hook
            /// (`timeUntilLured`).
            HOOK_LURE_TIME = 131,
            /// Since 1.6. Ticks until the fish that swims to the hook bites
            /// (`timeUntilHooked`).
            HOOK_BITE_TIME = 132,
            /// Since 1.6. Where an eye of ender flies (`target`), a [`value_tag::VEC3`];
            /// [`value_tag::NONE`] without one. Set: that target as it is, without the reset of
            /// [`prop::EYE_SIGNAL_TO`].
            EYE_TARGET = 133,
            /// Since 1.6. Setting a [`value_tag::VEC3`] sends an eye of ender there as
            /// `signalTo`: at most 12 blocks on and 8 up, its life starts over and it rolls
            /// again whether it drops (reads [`value_tag::NONE`]).
            EYE_SIGNAL_TO = 134,
            /// Since 1.6. Ticks an eye of ender flew (`life`): after 80 it drops or shatters.
            EYE_LIFE = 135,
            /// Since 1.6. Whether an eye of ender drops as an item at its end
            /// (`surviveAfterDeath`).
            EYE_DROP = 136,
            /// Since 1.6. A boat's status (`AbstractBoat.Status` id: 0 in water, 1 under water,
            /// 2 under flowing water, 3 on land, 4 in the air; -1 before its first tick; read
            /// only).
            BOAT_STATUS = 137,
            /// Since 1.8. Why the entity was added to its world (one of `spawn_reason` of the
            /// events, [`value_tag::INT`]; read only): recorded while a plugin is loaded and saved
            /// as Paper's `Paper.SpawnReason`; `DEFAULT` (0) when it is not known.
            SPAWN_REASON = 150,
            /// Since 1.8. Where the entity was added to its world (Paper's `getOrigin`), a
            /// [`value_tag::VEC3`]; [`value_tag::NONE`] when it is not known. Recorded with
            /// [`prop::SPAWN_REASON`], saved as Paper's `Paper.Origin`; read only.
            ORIGIN = 151,
            /// Since 1.8. The world of [`prop::ORIGIN`], a [`value_tag::UUID`] (Java's
            /// `UUID.nameUUIDFromBytes` of its dimension key); nil without an origin. Read only.
            ORIGIN_WORLD = 152,
            /// Since 1.8. Whether the entity moves through blocks without collisions
            /// (`Entity.noPhysics`). Mobs keep a plugin's value (not saved, as on Paper); Vanilla
            /// sets it anew each tick for items and players, as it does on Paper.
            NO_PHYSICS = 153,
            /// Since 1.8. The gravity of the entity's type (`getDefaultGravity`; living entities:
            /// the `gravity` attribute), a [`value_tag::FLOAT`]; read only.
            DEFAULT_GRAVITY = 154,
            /// Since 1.8. A living entity jumps (`LivingEntity.jumping`; its next tick may
            /// change it, as in Vanilla).
            JUMPING = 155,
            /// Since 1.8. A living entity's riptide spin (living flag 4, `isAutoSpinAttack`):
            /// set as Paper's `setRiptiding` (the flag only, not saved); a player's own spin
            /// reads true too.
            RIPTIDING = 156,
            /// Since 1.8. Ticks a living entity did nothing (`noActionTime`).
            NO_ACTION_TICKS = 157,
            /// Since 1.8. A mob's aggressive flag (`Mob.isAggressive`, mob data bit 4; its
            /// next tick may change it, as in Vanilla).
            AGGRESSIVE = 158,
            /// Since 1.8. The player a living entity was last hurt by (`lastHurtByPlayer`), a
            /// [`value_tag::UUID`] (nil: none). Set as Paper's `setKiller`: that player for 100
            /// ticks (a player of the entity's world), nil forgets it.
            KILLER = 159,
            /// Since 1.8. How far a mob turns its head per tick (`getHeadRotSpeed`); read only.
            HEAD_ROT_SPEED = 160,
            /// Since 1.8. How far a mob tilts its head (`getMaxHeadXRot`); read only.
            MAX_HEAD_PITCH = 161,
            /// Since 1.8. A panda eats (`Panda.eat`, `isEating`).
            PANDA_EATING = 162,
            /// Since 1.8. A panda lies on its back (`setOnBack`).
            PANDA_ON_BACK = 163,
            /// Since 1.8. A panda rolls (`roll`).
            PANDA_ROLLING = 164,
            /// Since 1.8. A panda sneezes (`sneeze`; false also resets the sneeze counter).
            PANDA_SNEEZING = 165,
            /// Since 1.8. A worried panda in a thunderstorm (`isScared`); read only.
            PANDA_SCARED = 166,
            /// Since 1.8. An enderman screams with its mouth open (`DATA_CREEPY`).
            ENDERMAN_SCREAMING = 167,
            /// Since 1.8. An enderman's `DATA_STARED_AT` (`hasBeenStaredAt`): the client plays
            /// the stare sound when it screams after it. The server plays its own stare sound,
            /// so only plugins set it.
            ENDERMAN_STARED_AT = 168,
            /// Since 1.8. A camel dashes (`DASH`).
            CAMEL_DASHING = 169,
            /// Since 1.8. An allay, piglin or parrot dances (`isDancing`; a parrot's party is
            /// only the client's, so it reads false as on Paper). Set: a piglin's `dancing`
            /// memory without expiry (false erases it), an allay dances without a jukebox until
            /// set false (Paper's `forceDancing`; false also forgets its jukebox).
            DANCING = 170,
            /// Since 1.8. Setting n gives a piglin the `dancing` memory for n ticks (Paper's
            /// `setDancing(duration)`; 0 or less erases it); reads 0.
            DANCE_TICKS = 171,
            /// Since 1.8. The jukebox an allay dances to (`jukeboxPos`), a [`value_tag::VEC3`]
            /// of the block; [`value_tag::NONE`] without one. Set: a block as
            /// `setJukeboxPlaying(pos, true)`; [`value_tag::NONE`] stops as
            /// `setJukeboxPlaying(null, false)`.
            ALLAY_JUKEBOX = 172,
            /// Since 1.8. A fishing hook's shortest wait for a fish in ticks (Paper's
            /// `minWaitTime`, 100): the lure countdown rolls between it and
            /// [`prop::HOOK_MAX_WAIT`]. Not saved, as on Paper.
            HOOK_MIN_WAIT = 173,
            /// Since 1.8. A fishing hook's longest wait in ticks (Paper's `maxWaitTime`, 600).
            HOOK_MAX_WAIT = 174,
            /// Since 1.8. The smallest angle a fish comes from in degrees (Paper's
            /// `minLureAngle`, 0), a [`value_tag::FLOAT`].
            HOOK_MIN_LURE_ANGLE = 175,
            /// Since 1.8. The largest angle a fish comes from in degrees (Paper's
            /// `maxLureAngle`, 360), a [`value_tag::FLOAT`].
            HOOK_MAX_LURE_ANGLE = 176,
            /// Since 1.8. Whether the Lure enchantment shortens the wait (Paper's `applyLure`,
            /// true).
            HOOK_APPLY_LURE = 177,
            /// Since 1.8. The player whose Channeling summoned a lightning bolt (`cause`), a
            /// [`value_tag::UUID`] (nil: none); settable since 1.12 (a player of the world or
            /// nil).
            LIGHTNING_CAUSE = 178,
            /// Since 1.8. The damage of a minecart or boat (`DATA_ID_DAMAGE`), a
            /// [`value_tag::FLOAT`]; it breaks at 40 when hit again.
            VEHICLE_DAMAGE = 179,
            /// Since 1.8. Players: ticks until the next experience orb (`takeXpDelay`).
            PLAYER_EXP_COOLDOWN = 180,
            /// Since 1.8. Players: milliseconds since the last action (`lastActionTime`, the
            /// `player-idle-timeout`); setting 0 resets it (`resetLastActionTime`).
            PLAYER_IDLE_MILLIS = 181,
            /// Since 1.8. Players: connected through a transfer from another server; read only.
            PLAYER_TRANSFERRED = 182,
            /// Since 1.8. Players: the score on the death screen (`Player.getScore`, saved as
            /// `Score`).
            PLAYER_DEATH_SCORE = 183,
            /// Since 1.8. Players: Paper's `flyingFallDamage`, -1 not set (Vanilla), 0 false,
            /// 1 true: a player that may fly takes fall damage too (not saved).
            PLAYER_FLYING_FALL_DAMAGE = 184,
            /// Since 1.8. Players: an own view distance, 2 to 32, or -1 for the world's (not
            /// saved). Chunks are sent within it and the client's own distance; the world's
            /// view distance still bounds what is loaded.
            PLAYER_VIEW_DISTANCE = 185,
            /// Since 1.8. Players: an own simulation distance, 2 to 32, or -1 for the world's
            /// (not saved). The client learns it; the server simulates the world's.
            PLAYER_SIMULATION_DISTANCE = 186,
            /// Since 1.8. Players: the fishing hook of the player (`fishing`), a
            /// [`value_tag::UUID`] (nil: none); read only.
            PLAYER_FISHING = 187,
            /// Since 1.8. The podium an ender dragon flies to (Paper's `getPodium`: a plugin's
            /// or its fight origin's), a [`value_tag::VEC3`] of the block. Set a block or
            /// [`value_tag::NONE`] for the fight origin's again (not saved).
            DRAGON_PODIUM = 188,
            /// Since 1.8. The player a villager or wandering trader trades with
            /// (`tradingPlayer`), a [`value_tag::UUID`] (nil: none); read only.
            TRADING_PLAYER = 189,
            /// Since 1.8. Whether a sulfur cube can explode (`canExplode`: an explosive block
            /// swallowed, alive, not primed); read only.
            CAN_EXPLODE = 190,
            /// Since 1.8. The entity keeps its pose (Paper's `setPose(pose, true)`): its own
            /// tick no longer changes it, and [`prop::POSE`] may be set for every entity while
            /// this is set. Not saved, as on Paper.
            POSE_FIXED = 191,
            /// Since 1.8. A fishing hook's shortest wait in ticks between a fish starting to
            /// swim to it and the bite (Paper's `minLureTime`, 20; not saved).
            HOOK_MIN_LURE_TIME = 192,
            /// Since 1.8. The longest of these waits (Paper's `maxLureTime`, 80).
            HOOK_MAX_LURE_TIME = 193,
            /// Since 1.10. The arrows stuck in a living entity's body (`getArrowCount`, synced to
            /// its viewers); one falls out after [`prop::ARROW_REMOVE_TIME`]. Not saved.
            ARROWS_IN_BODY = 194,
            /// Since 1.10. Ticks until the next arrow falls out (`removeArrowTime`; 0: the next
            /// tick sets `20 * (30 - count)`).
            ARROW_REMOVE_TIME = 195,
            /// Since 1.10. The bee stingers stuck in a living entity's body (`getStingerCount`).
            STINGERS_IN_BODY = 196,
            /// Since 1.10. Ticks until the next stinger falls out (`removeStingerTime`).
            STINGER_REMOVE_TIME = 197,
            /// Since 1.10. Paper's `lockFreezeTicks`: the game no longer changes the ticks the
            /// entity froze ([`prop::FREEZE_TICKS`]; powder snow neither adds nor thaws). Not
            /// saved, as on Paper.
            FREEZE_LOCKED = 198,
            /// Since 1.10. The factor the entity's motion keeps per tick in the air
            /// (`getAirDrag`; a living entity's with its `air_drag_modifier`); read only.
            AIR_DRAG = 199,
            /// Since 1.10. A pig's or strider's boost length in ticks (Bukkit's
            /// `Steerable.getBoostTicks`, 0 while not boosting). Setting it starts a boost of
            /// that length (0 ends one).
            BOOST_TICKS = 200,
            /// Since 1.10. The ticks the current boost of a pig or strider lasted
            /// (`getCurrentBoostTicks`, 0 while not boosting); 0 to [`prop::BOOST_TICKS`].
            CURRENT_BOOST_TICKS = 201,
            /// Since 1.10. Paper's `despawnInPeacefulOverride` of a mob: -1 none, 0 it stays, 1
            /// it despawns in peaceful. Not saved.
            DESPAWN_IN_PEACEFUL = 202,
            /// Since 1.10. Whether a mob despawns in peaceful (`shouldDespawnInPeaceful`, with
            /// [`prop::DESPAWN_IN_PEACEFUL`]); read only.
            DESPAWNS_IN_PEACEFUL = 203,
            /// Since 1.10. Paper's `shouldBurnInDay` of a mob (1 unless a plugin set it): 0, a
            /// mob of `#burn_in_daylight` no longer burns in the sun. Not saved.
            BURNS_IN_DAY = 204,
            /// Since 1.10. A living entity's sideways movement input (`xxa`), read only.
            MOVE_SIDEWAYS = 205,
            /// Since 1.10. Its upwards movement input (`yya`), read only.
            MOVE_UPWARDS = 206,
            /// Since 1.10. Its forwards movement input (`zza`), read only.
            MOVE_FORWARDS = 207,
            /// Since 1.10. Players: whether the player counts for mob spawning, despawning and
            /// spawners (Paper's `affectsSpawning`, 1 unless a plugin set it). Not saved.
            PLAYER_AFFECTS_SPAWNING = 208,
            /// Since 1.11. Paper's `frictionState`: -1 Vanilla's friction, 0 none (the
            /// horizontal motion keeps its speed on the ground and in the air), 1 always the
            /// ground friction of the block below, also in the air. Mobs and items follow it;
            /// for players it is only kept (their client moves them). Not saved.
            FRICTION_STATE = 209,
            /// Since 1.11. Players: `enchantmentSeed`, the seed of the enchanting table offers.
            PLAYER_ENCHANTMENT_SEED = 210,
            /// Since 1.11. Players: `seenCredits`, whether the player saw the credits of the End.
            PLAYER_SEEN_CREDITS = 211,
            /// Since 1.11. Players: the warning level of the warden spawn tracker (0 to 4).
            PLAYER_WARDEN_LEVEL = 212,
            /// Since 1.11. Players: the cooldown ticks of the warden spawn tracker.
            PLAYER_WARDEN_COOLDOWN = 213,
            /// Since 1.11. Players: the ticks since the last warning of the warden spawn tracker.
            PLAYER_WARDEN_SINCE_WARNING = 214,
            /// Since 1.11. A living entity's combat tracker: whether it is in combat
            /// (`inCombat`), read only. Mobs record damage only while plugins listen to damage
            /// events; armour stands never do (as in Vanilla).
            COMBAT_IN = 215,
            /// Since 1.11. Whether the combat tracker records damage (`takingDamage`), read only.
            COMBAT_TAKING_DAMAGE = 216,
            /// Since 1.11. The ticks of the current or last combat (`getCombatDuration`), read
            /// only.
            COMBAT_DURATION = 217,
            /// Since 1.11. The `tickCount` of the last recorded damage (`lastDamageTime`), read
            /// only.
            COMBAT_LAST_DAMAGE_TIME = 218,
            /// Since 1.12. A fox is interested in something (`isInterested`, its flag 8).
            FOX_INTERESTED = 219,
            /// Since 1.12. A fox pounces (`isPouncing`, its flag 16).
            FOX_LEAPING = 220,
            /// Since 1.12. A fox lies face down after a pounce (`isFaceplanted`, its flag 64).
            FOX_FACEPLANTED = 221,
            /// Since 1.12. A fox defends itself (`isDefending`, its flag 128).
            FOX_DEFENDING = 222,
            /// Since 1.12. A panda's unhappy counter (`getUnhappyCounter`, synced).
            PANDA_UNHAPPY_TICKS = 223,
            /// Since 1.12. A panda's sneeze counter (`getSneezeCounter`, synced).
            PANDA_SNEEZE_TICKS = 224,
            /// Since 1.12. A panda's eat counter (`getEatCounter`, synced).
            PANDA_EAT_TICKS = 225,
            /// Since 1.12. A cat lies down (`isLying`).
            CAT_LYING = 226,
            /// Since 1.12. A lying cat lifts its head (`isRelaxStateOne`).
            CAT_HEAD_UP = 227,
            /// Since 1.12. A wolf tilts its head, interested (`isInterested`).
            WOLF_INTERESTED = 228,
            /// Since 1.12. A wolf is wet (`isWet`, before it shakes); read only.
            WOLF_WET = 229,
            /// Since 1.12. A polar bear stands up (`isStanding`).
            POLAR_BEAR_STANDING = 230,
            /// Since 1.12. The llama this one follows in a caravan (`caravanHead`), a
            /// [`value_tag::UUID`] (nil: none). Set a llama to join its caravan
            /// (`joinCaravan`: it becomes that llama's tail), nil to leave (`leaveCaravan`).
            LLAMA_CARAVAN_HEAD = 231,
            /// Since 1.12. The llama following this one (`caravanTail`), a
            /// [`value_tag::UUID`] (nil: none); read only.
            LLAMA_CARAVAN_TAIL = 232,
            /// Since 1.12. A witch drinks a potion (`isDrinkingPotion`); read only.
            WITCH_DRINKING = 233,
            /// Since 1.12. The ticks a witch still drinks (`usingTime`).
            WITCH_POTION_TICKS = 234,
            /// Since 1.12. The sheep an evoker turns red (`wololoTarget`), a
            /// [`value_tag::UUID`] (nil: none).
            WOLOLO_TARGET = 235,
            /// Since 1.12. A raider celebrates (`isCelebrating`).
            RAIDER_CELEBRATING = 236,
            /// Since 1.12. The ticks a raider spent outside its raid (`ticksOutsideRaid`).
            RAIDER_TICKS_OUTSIDE_RAID = 237,
            /// Since 1.12. A piglin charges its crossbow (`isChargingCrossbow`).
            CHARGING_CROSSBOW = 238,
            /// Since 1.12. A bee rolls (`isRolling`, its flag 2); read only.
            BEE_ROLLING = 239,
            /// Since 1.12. The ticks since a bee stung (`timeSinceSting`).
            BEE_TIME_SINCE_STING = 240,
            /// Since 1.12. The treasure a dolphin leads to (`treasurePos`), a
            /// [`value_tag::VEC3`] of the block, [`value_tag::NONE`] without one.
            DOLPHIN_TREASURE = 241,
            /// Since 1.12. A turtle swims to its home beach (`isGoingHome`); read only.
            TURTLE_GOING_HOME = 242,
            /// Since 1.12. A turtle lays its eggs (`isLayingEgg`); read only.
            TURTLE_LAYING_EGG = 243,
            /// Since 1.12. Where a bat flies to (`targetPosition`), a [`value_tag::VEC3`] of
            /// the block, [`value_tag::NONE`] without one.
            BAT_TARGET = 244,
            /// Since 1.12. A sniffer's state (`Sniffer.State` id, 0 idling to 6 rising).
            /// Setting it runs `transitionTo`: its sound, a digging sniffer's seed timer.
            SNIFFER_STATE = 245,
            /// Since 1.12. The entity a frog's tongue reaches for (`DATA_TONGUE_TARGET`), a
            /// [`value_tag::UUID`] (nil: none).
            FROG_TONGUE_TARGET = 246,
            /// Since 1.12. How far a creeper's fuse burned (`swell`, 0 to its fuse).
            CREEPER_SWELL = 247,
            /// Since 1.12. A guardian swims with its spikes in (`isMoving`); read only.
            GUARDIAN_MOVING = 248,
            /// Since 1.12. The living entity a guardian's beam aims at
            /// (`getActiveAttackTarget`), a [`value_tag::UUID`] (nil: none).
            GUARDIAN_BEAM_TARGET = 249,
            /// Since 1.12. The target of a wither's centre head (`getAlternativeTarget(0)`),
            /// a [`value_tag::UUID`] (nil: none).
            WITHER_TARGET_CENTER = 250,
            /// Since 1.12. The target of its left head (`getAlternativeTarget(1)`).
            WITHER_TARGET_LEFT = 251,
            /// Since 1.12. The target of its right head (`getAlternativeTarget(2)`).
            WITHER_TARGET_RIGHT = 252,
            /// Since 1.12. A horse eats grass (`isEating`, its flag 16).
            HORSE_EATING = 253,
            /// Since 1.12. A horse rears up (`isStanding`, its flag 32; setting it stops
            /// eating as `setStanding` does).
            HORSE_REARING = 254,
            /// Since 1.12. A copper golem's state (`CopperGolemState` id: 0 idle, 1 getting
            /// an item, 2 getting none, 3 dropping an item, 4 dropping none).
            COPPER_GOLEM_STATE = 255,
            /// Since 1.12. A creaking is active (`isActive`); read only, see
            /// the action `CREAKING_ACTIVATE`.
            CREAKING_ACTIVE = 256,
            /// Since 1.12. The fish a schooling fish follows (`leader`), a
            /// [`value_tag::UUID`] (nil: none). Set a schooling fish to follow it
            /// (`startFollowing`, after leaving its old leader), nil to stop (`stopFollowing`).
            FISH_SCHOOL_LEADER = 257,
            /// Since 1.12. The size of the school a fish leads (`schoolSize`, 1 alone); read
            /// only.
            FISH_SCHOOL_SIZE = 258,
            /// Since 1.12. The largest school of its kind (`getMaxSchoolSize`); read only.
            FISH_MAX_SCHOOL_SIZE = 259,
            /// Since 1.12. A thrown trident's loyalty (`ID_LOYALTY`, 0 to 127): how fast it
            /// returns to its owner.
            TRIDENT_LOYALTY = 260,
            /// Since 1.12. A thrown trident glints (`ID_FOIL`).
            TRIDENT_GLINT = 261,
            /// Since 1.12. The flashes a lightning bolt has left after the current one
            /// (`flashes`).
            LIGHTNING_FLASHES = 262,
            /// Since 1.12. The ticks left of a lightning bolt's current flash (`life`).
            LIGHTNING_LIFE = 263,
            /// Since 1.12. A lightning bolt only shows (`visualOnly`: no fire, no damage); read
            /// only.
            LIGHTNING_VISUAL_ONLY = 264,
            /// Since 1.12. The living entity a firework rocket is attached to
            /// (`attachedToEntity`), a [`value_tag::UUID`] (nil: none). Set a living entity of
            /// the world to attach it (as the action `FIREWORK_ATTACH`), nil to detach it.
            FIREWORK_ATTACHED = 265,
            /// Since 1.12. The ticks of an ender dragon's death animation (`dragonDeathTime`);
            /// read only.
            DRAGON_DEATH_TICKS = 266,
            /// Since 1.12. The mob a vex serves (`owner`), a [`value_tag::UUID`] (nil: none).
            VEX_OWNER = 267,
            /// Since 1.13. How far a fishing hook may be from its owner before it goes, in
            /// blocks (Paper's `maxFishHookDistance`, 32 by default as Vanilla's
            /// `shouldStopFishing`). Not saved.
            HOOK_MAX_DISTANCE = 268,
            /// Since 1.13. Rain shortens a fishing hook's wait (Paper's `rainInfluenced`, on
            /// by default). Not saved.
            HOOK_RAIN_INFLUENCED = 269,
            /// Since 1.13. A covered sky lengthens a fishing hook's wait (Paper's
            /// `skyInfluenced`, on by default). Not saved.
            HOOK_SKY_INFLUENCED = 270,
            /// Since 1.13. The ticks a guardian's laser attack has run (its attack goal's
            /// `attackTime`); at the laser duration it hits. 0 while it has no attack.
            GUARDIAN_LASER_TICKS = 271,
            /// Since 1.13. The player whose insomnia spawned a phantom (Paper's
            /// `spawningEntity`, saved as `Paper.SpawningEntity`), a [`value_tag::UUID`]; read
            /// only.
            PHANTOM_SPAWNER = 272,
            /// Since 1.13. The ticks a skeleton has been in powder snow (`inPowderSnowTime`,
            /// -1 outside); read only.
            SKELETON_POWDER_SNOW_TICKS = 273,
            /// Since 1.13. The ticks until a sulfur cube explodes (`fuse`), -1 when it is not
            /// lit.
            SULFUR_CUBE_FUSE = 274,
            /// Since 1.13. A wandering trader drinks milk at daybreak (Paper's
            /// `canDrinkMilk`, on by default). Saved as `Paper.CanDrinkMilk`.
            TRADER_DRINKS_MILK = 275,
            /// Since 1.13. A wandering trader drinks invisibility at night (Paper's
            /// `canDrinkPotion`, on by default). Saved as `Paper.CanDrinkPotion`.
            TRADER_DRINKS_POTION = 276,
            /// Since 1.13. A wither may travel through portals (Paper's `canPortal`; Vanilla's
            /// withers do not). Not saved.
            WITHER_PORTALS = 277,
            /// Since 1.13. A plugin's override of a bee's rolling (Paper's `rollingOverride`):
            /// -1 none (Vanilla's), 0 never rolls, 1 always rolls. Not saved.
            BEE_ROLLING_OVERRIDE = 278,
            /// Since 1.13. A slime, magma cube or sulfur cube wanders and jumps around on its
            /// own (Paper's `canWander`, on by default). Saved as `Paper.canWander`.
            CUBE_WANDER = 279,
            /// Since 1.13. A falling block goes after 30 seconds, or 5 seconds out of the
            /// world (Paper's `autoExpire`, on by default). Not saved.
            FALLING_BLOCK_AUTO_EXPIRE = 280,
            /// Since 1.13. Why an experience orb was added ([`xp_orb_reason`]); read only.
            XP_ORB_REASON = 281,
            /// Since 1.13. The entity an experience orb comes from (the dead entity, the new
            /// baby), a [`value_tag::UUID`], nil for none; read only.
            XP_ORB_SOURCE = 282,
            /// Since 1.13. The entity that made an experience orb drop (the killer, the
            /// breeder, the player who smelted, broke, traded or fished), a
            /// [`value_tag::UUID`], nil for none; read only.
            XP_ORB_TRIGGER = 283,
            /// Since 1.13. Reserved: `canDig` searches a path, which a property read cannot;
            /// [`status::UNSUPPORTED`]. [`entity_action::SNIFFER_DIG_POSITION`] with `arg` 1
            /// answers it.
            SNIFFER_CAN_DIG = 284,
            /// Since 1.14. Where a player's camera last tilted from a hit (`Player.hurtDir`,
            /// degrees relative to its yaw, set by `ServerPlayer.indicateDamage`); 0 for other
            /// entities. Players: settable (Paper's `setHurtDirection`). Not saved.
            HURT_DIRECTION = 285,
            /// Since 1.18. Write true to remove only the arrow or cloud's custom potion color.
            CLEAR_POTION_COLOR = 286,
            /// Since 1.18. Write true to remove only the arrow or cloud's base potion.
            CLEAR_BASE_POTION = 287,
            /// Since 1.18. Write a memory key to forget its saved value.
            FORGET_MEMORY = 288,
            /// Since 1.18. UUID that ignited the creeper. Writing a UUID ignites it, nil for
            /// no source. Writing false extinguishes it and clears the source.
            CREEPER_IGNITER = 289,
            /// Since 1.22. Players: the entity a spectator player watches (`Camera`,
            /// `setSpectatorTarget`), a [`value_tag::UUID`] (nil: none, watching itself).
            PLAYER_SPECTATOR_TARGET = 290,
        }
        /// Since 1.13. Why an experience orb was added ([`prop::XP_ORB_REASON`]; Paper's
        /// `ExperienceOrb.SpawnReason`).
        pub mod xp_orb_reason: u32 {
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
        /// How [`prop::ITEM_USE_END`] ends an item use.
        pub mod item_use_end: u32 {
            /// `stopUsingItem`: the use stops without its effect.
            STOP = 0,
            /// `releaseUsingItem`, as when the client lets go: a drawn bow shoots, a trident is
            /// thrown.
            RELEASE = 1,
            /// `completeUsingItem`: the use finishes now, a consumable is consumed.
            COMPLETE = 2,
        }
        /// Since 1.2. Actions of [`Entities::act`]: what entities do that no property or data
        /// merge gives. Each says what it takes from [`ActionSpec`] and what it writes.
        pub mod entity_action: u32 {
            /// A creeper explodes at once as at the end of its fuse (`Creeper.explodeCreeper`).
            /// Writes true.
            CREEPER_EXPLODE = 1,
            /// A `Shearable` ready for it ([`prop::READY_TO_SHEAR`]) is sheared as by shears, its
            /// sounds in the sound source `arg` (`SoundSource` in protocol order: 0 master, 1
            /// music, 2 records, 3 weather, 4 blocks, 5 hostile, 6 neutral, 7 players, ...).
            /// Writes whether it was sheared.
            SHEAR = 2,
            /// A goat rams the entity `target` (its `ram_target` memory set to the target's
            /// position). Writes true.
            GOAT_RAM = 3,
            /// A villager restocks every offer (`Villager.restock`). Writes true.
            VILLAGER_RESTOCK = 4,
            /// A villager updates the demand of its offers (`updateDemand`). Writes true.
            VILLAGER_UPDATE_DEMAND = 5,
            /// A villager rises `arg` levels (`increaseMerchantCareer` per level: the offers of
            /// each new level added). [`status::INVALID_ARGUMENT`] when `arg` is below 1 or the
            /// level would pass 5. Writes true.
            VILLAGER_INCREASE_LEVEL = 6,
            /// A villager gets the offers of its current level `arg` times more
            /// (`updateTrades`). [`status::INVALID_ARGUMENT`] when `arg` is below 1. Writes true.
            VILLAGER_ADD_TRADES = 7,
            /// A villager shakes its head with a no (`setUnhappy`). Writes true.
            VILLAGER_SHAKE_HEAD = 8,
            /// A sleeping villager wakes up (`stopSleeping`). Writes whether it slept.
            VILLAGER_WAKE_UP = 9,
            /// A villager lies down in the bed at `pos` (`startSleeping`). Writes false when no
            /// free villager bed is there or it sleeps already.
            VILLAGER_SLEEP = 10,
            /// A villager turns into a zombie villager as one a zombie killed
            /// (`convertVillagerToZombieVillager`, on any difficulty). Writes the UUID of the
            /// zombie villager; [`status::ERROR`] when a plugin cancelled the conversion.
            VILLAGER_ZOMBIFY = 11,
            /// Since 1.7. A living entity collides with the entity `target` against its
            /// [`prop::COLLIDABLE`] (Paper's `collidableExemptions`, not saved): `arg` 1 adds
            /// `target`, 0 removes it, 2 removes all. Writes whether anything changed.
            COLLIDABLE_EXEMPT = 12,
            /// Since 1.6. A mob or boat is tied to the entity `target` as `setLeashedTo(target,
            /// true)`, after its old lead came off without a lead item (`removeLeash`); a nil
            /// `target` only takes the old lead off. Writes whether anything changed.
            LEASH = 32,
            /// Since 1.6. A player lies down in the bed at `pos` as `startSleepInBed`, the bed
            /// event included; `arg` 1 ignores the time of day and monsters nearby (Bukkit's
            /// `force`). Writes whether the player sleeps now.
            PLAYER_SLEEP = 33,
            /// Since 1.6. A sleeping player wakes up as `stopSleepInBed(true, arg == 1)` (`arg`
            /// 1 updates the world's sleeping players at once). Writes whether it slept.
            PLAYER_WAKE_UP = 34,
            /// Since 1.6. A fishing hook pulls the entity it is hooked in toward its owner
            /// (`pullEntity`). Writes whether it is hooked in one.
            HOOK_PULL = 35,
            /// Since 1.6. Writes where part `arg` of an ender dragon is (`EnderDragonPart`, 0
            /// head, 1 neck, 2 body, 3 to 5 tail, 6 and 7 wings), a [`value_tag::VEC3`]; its
            /// network id is the dragon's plus `arg` plus 1.
            DRAGON_PART = 36,
            /// Since 1.8. A warden notices a disturbance at `pos`
            /// (`WardenAi.setDisturbanceLocation`). Writes true.
            WARDEN_DISTURB = 40,
            /// Since 1.8. An enderman teleports to a random spot within 32 blocks
            /// (`EnderMan.teleport()`). Writes whether it moved.
            ENDERMAN_TELEPORT = 41,
            /// Since 1.8. An enderman teleports towards the entity `target`
            /// (`teleportTowards`). Writes whether it moved.
            ENDERMAN_TELEPORT_TOWARDS = 42,
            /// Since 1.8. A wind charge bursts where it is and goes, a TNT minecart explodes
            /// with its speed (Paper's `explode()`). Writes true.
            EXPLODE = 43,
            /// Since 1.8. A ranged mob attacks the entity `target` as its ranged attack goal
            /// does (`performRangedAttack`), `arg` the charge in thousandths (0 to 1000).
            /// Writes true.
            RANGED_ATTACK = 44,
            /// Since 1.8. Writes whether an entity sits on a player's shoulder `arg` (0 left,
            /// 1 right); its data is the player's `ShoulderEntityLeft` or `ShoulderEntityRight`
            /// in `nbt`.
            SHOULDER = 45,
            /// Since 1.8. Puts the entity `target` on the player's shoulder `arg` (saved as a
            /// passenger and removed from the world, as Bukkit's `setShoulderEntityLeft`); nil
            /// empties the shoulder. Writes whether anything changed.
            SET_SHOULDER = 46,
            /// Since 1.8. The entity on the player's shoulder `arg` comes back into the world
            /// above the player (`respawnEntityOnShoulder`) and leaves the shoulder. Writes its
            /// UUID, nil without one.
            RELEASE_SHOULDER = 47,
            /// Since 1.8. A player breaks the block at `pos` as with its tool in hand
            /// (`ServerPlayerGameMode.destroyBlock`, events and drops included) at its next
            /// tick. Writes whether a break was queued (a loaded block that is not air).
            BREAK_BLOCK = 48,
            /// Since 1.8. Sets a player's last death location (`lastDeathLocation`) to `pos` in
            /// the world whose UUID is `target` (as [`prop::ORIGIN_WORLD`]); nil forgets it.
            /// Writes true.
            SET_LAST_DEATH = 49,
            /// Since 1.8. A firework rocket attaches to the living entity `target` as one used
            /// while gliding (it pushes the glider). Writes true.
            FIREWORK_ATTACH = 50,
            /// Since 1.8. An allay duplicates (`duplicateAllay`, both get the duplication
            /// cooldown). Writes the new allay's UUID, nil when none was added.
            ALLAY_DUPLICATE = 51,
            /// Since 1.8. A painting or item frame after a change of its data (Paper's
            /// `setFacingDirection`, `setArt`): `arg` 1 first checks that it survives where it
            /// is. Writes whether it survives (true for `arg` 0); then its viewers get it anew.
            HANGING_REFRESH = 52,
            /// Since 1.8. Whether a living entity can use the equipment slot `arg`
            /// (`canUseSlot`: 0 main hand, 1 off hand, 2 feet, 3 legs, 4 chest, 5 head, 6 body,
            /// 7 saddle). Writes it.
            CAN_USE_SLOT = 53,
            /// Since 1.11. A player attacks the entity `target` with the item in its main hand
            /// as when the client attacks (`Player.attack`: strength, critical hits, sweeping,
            /// knockback, the damage events). Writes true.
            PLAYER_ATTACK = 54,
            /// Since 1.11. A player's attack strength starts charging anew
            /// (`resetAttackStrengthTicker`). Writes true.
            RESET_ATTACK_STRENGTH = 55,
            /// Since 1.11. The ticks a player floated without flying permission start anew
            /// (`aboveGroundTickCount`, Paper's `resetFlyingTicks`). Writes true.
            RESET_FLYING_TICKS = 56,
            /// Since 1.11. A player's warden spawn tracker warns once more
            /// (`WardenSpawnTracker.increaseWarningLevel`, nothing while on cooldown). Writes
            /// true.
            WARDEN_WARN = 57,
            /// Since 1.11. A player starts a riptide spin attack of `arg` ticks
            /// (`startAutoSpinAttack`); [`ActionSpec::data`] is an SNBT compound with `damage`
            /// (a float) and `item` (the item stack the spin attacks with). Writes true.
            RIPTIDE = 58,
            /// Since 1.11. Writes the experience a mob would drop now when killed by a player
            /// (`getExperienceReward`, with the random of its type).
            XP_REWARD = 59,
            /// Since 1.11. Writes whether a mob stands in daylight this tick as the sun burn
            /// check sees it (`isSunBurnTick`, its random included).
            IN_DAYLIGHT = 60,
            /// Since 1.11. The combat tracker of a living entity forgets its combat
            /// (`resetCombatState`). Writes true.
            COMBAT_RESET = 61,
            /// Since 1.11. Replaces the entries of a living entity's combat tracker with
            /// [`ActionSpec::data`], a list in the form of [`entity_action::COMBAT_ENTRIES`];
            /// `arg` 1 appends them instead, as `recordDamage` does. Writes true.
            COMBAT_SET_ENTRIES = 62,
            /// Since 1.11. Writes the index of the most significant fall among the combat
            /// entries (`getMostSignificantFall`), -1 for none.
            COMBAT_SIGNIFICANT_FALL = 63,
            /// Since 1.11. Replaces a player's post-processing shaders (`/posteffect`) with
            /// the keys in [`ActionSpec::data`], separated by `,`; the client gets the new
            /// list. Writes whether it changed.
            SET_POST_EFFECTS = 64,
            /// Since 1.12. An armadillo rolls up (`rollUp`) unless it is rolled up already.
            /// Writes whether it rolled up.
            ARMADILLO_ROLL_UP = 65,
            /// Since 1.12. A rolled up armadillo rolls out (`rollOut`). Writes whether it did.
            ARMADILLO_ROLL_OUT = 66,
            /// Since 1.12. A creaking turns active against the player `target` (`activate`).
            /// Writes true.
            CREAKING_ACTIVATE = 67,
            /// Since 1.12. A creaking turns inactive (`deactivate`). Writes true.
            CREAKING_DEACTIVATE = 68,
            /// Since 1.13, for `act_text`. The items a piglin barters with (`arg` 0) or picks
            /// up (`arg` 1) besides Vanilla's (Paper's `allowedBarterItems`,
            /// `interestItems`): their keys, separated by spaces.
            PIGLIN_ITEMS = 84,
            /// Since 1.13. Replaces those items of a piglin (`arg` 0 barter, 1 interest) by
            /// the item keys in `data`, separated by spaces (unknown keys are skipped). Saved
            /// as Paper's `Bukkit.BarterList` and `Bukkit.InterestList`. Writes true.
            PIGLIN_SET_ITEMS = 85,
            /// Since 1.13, for `act_text`. The positions a sniffer has explored
            /// (`SNIFFER_EXPLORED_POSITIONS`), one per line: the dimension key, x, y and z,
            /// separated by spaces.
            SNIFFER_EXPLORED = 86,
            /// Since 1.13. Adds `pos` of the sniffer's world to its explored positions (`arg`
            /// 1, `storeExploredPosition`) or removes it (`arg` 0). Writes whether it changed.
            SNIFFER_EXPLORE = 87,
            /// Since 1.13. With `arg` 0: where a sniffer could dig (`calculateDigPosition`), a
            /// [`value_tag::VEC3`] block position, none when nowhere. With `arg` 1: whether it
            /// can dig where its head is (`canDig`: a diggable block below, reachable, not in
            /// water, on the ground, not dug there yet), a [`value_tag::BOOL`]. Writes it.
            SNIFFER_DIG_POSITION = 88,
            /// Since 1.13. A sulfur cube that can explode lights its fuse as `primeTime`
            /// (`arg` 1 imminent: a short random fuse). Writes whether it was lit (false while
            /// it burns or when it cannot explode).
            SULFUR_CUBE_IGNITE = 89,
            /// Since 1.13. A sulfur cube swallows the item in `data` (SNBT of an item stack)
            /// as one handed to it (`equipItem`: it drops what it held, plays the sound).
            /// Writes false for a baby, an item it cannot swallow or the same item.
            SULFUR_CUBE_SWALLOW = 90,
            /// Since 1.13. A thrown splash or lingering potion breaks where it is
            /// (`onHit` without a hit entity, events included). Writes true.
            POTION_SPLASH = 91,
            /// Since 1.13. A witch drinks the potion in `data` (SNBT of an item stack) as when
            /// it starts drinking (its main hand, `usingTime` the item's use duration); empty
            /// `data` stops it drinking. Writes true.
            WITCH_DRINK = 92,
            /// Since 1.13. A TNT minecart explodes at once with the power `arg` in thousandths
            /// (`explode(source, power)`: the squared speed Vanilla passes). Writes true.
            EXPLODE_POWER = 93,
            /// Since 1.13. A projectile hits the entity `target` of its world now with its
            /// own entity hit (`onHit`, the hit event included). `data` may hold the hit
            /// location as three numbers `x y z` (a hit from that point); empty = where the
            /// projectile is. Writes whether it hit (false when the hit event was cancelled);
            /// [`status::INVALID_ARGUMENT`] for an entity that is no projectile or a target
            /// in another world.
            PROJECTILE_HIT = 94,
            /// Since 1.13. Whether a projectile could hit the entity `target`
            /// (`Projectile.canHitEntity`: alive, not a spectator, past its owner's box, not
            /// its owner's vehicle or passenger). Writes it.
            PROJECTILE_CAN_HIT = 95,
            /// Since 1.13. A fishing hook starts waiting anew (its `timeUntilLured`,
            /// `timeUntilHooked` and `nibble` reset, the next wait rolled with its lure).
            /// Writes true.
            HOOK_RESET = 96,
            /// Since 1.13. A fishing hook is reeled in by its owner with the rod in hand `arg`
            /// (0 main, 1 off hand) as `retrieve` (the fish event included). Writes the rod
            /// damage as an INT; [`status::INVALID_ARGUMENT`] when the owner holds no rod there.
            HOOK_RETRIEVE = 97,
            /// Since 1.11, for `act_text`. The entries of a living entity's combat tracker as
            /// an SNBT list of compounds: `type` (the damage type), `causing` and `direct`
            /// (UUIDs as int arrays, missing for none), `pos` (the source position as a double
            /// list, missing for none), `damage`, `fall_location` (the location's id, missing
            /// for none) and `fall_distance`.
            COMBAT_ENTRIES = 80,
            /// Since 1.11, for `act_text`. The death message of a living entity's combat
            /// tracker now (`getDeathMessage`) in JSON.
            COMBAT_DEATH_MESSAGE = 81,
            /// Since 1.11, for `act_text`. Where a living entity falls from now
            /// (`FallLocation.getCurrentFallLocation`): the location's id (`ladder`, `vines`,
            /// `weeping_vines`, `twisting_vines`, `scaffolding`, `other_climbable`, `water`),
            /// empty when it does not fall from anywhere special.
            COMBAT_FALL_LOCATION = 82,
            /// Since 1.11, for `act_text`. A player's post-processing shaders
            /// (`/posteffect`), their keys separated by `,`.
            POST_EFFECTS = 83,
        }
        /// Flags of [`EffectSpec::flags`].
        pub mod effect_flag: u32 {
            /// Ambient (as from a beacon).
            AMBIENT = 1,
            /// Without particles.
            HIDE_PARTICLES = 2,
            /// Without the icon in the inventory and HUD.
            HIDE_ICON = 4,
        }
        /// Attribute modifier operations, as `/attribute`.
        pub mod attribute_op: u32 {
            /// `add_value`.
            ADD_VALUE = 0,
            /// `add_multiplied_base`.
            ADD_MULTIPLIED_BASE = 1,
            /// `add_multiplied_total`.
            ADD_MULTIPLIED_TOTAL = 2,
        }
        /// What a teleport keeps (Vanilla's `Relative`, Bukkit's `TeleportFlag.Relative`), a sum
        /// of these. Since 1.23.
        pub mod teleport_flag: u32 {
            /// The client gets x as an offset from where it is; the destination is the same.
            POSITION_X = 1,
            /// As `POSITION_X`, for y.
            POSITION_Y = 2,
            /// As `POSITION_X`, for z.
            POSITION_Z = 4,
            /// The motion along x stays (else it ends).
            VELOCITY_X = 32,
            /// The motion along y stays.
            VELOCITY_Y = 64,
            /// The motion along z stays.
            VELOCITY_Z = 128,
            /// The motion that stays turns with the rotation.
            VELOCITY_ROTATION = 256,
            /// Since 1.24, only for `teleport_with`. A rider stays on its vehicle, which puts it
            /// back in its seat when it ticks (Vanilla's `ServerGamePacketListenerImpl.teleport`).
            VEHICLE = 512,
        }
        /// Limits of entity queries.
        pub mod entity_limits: u32 {
            /// The longest side of a box `in_box` takes, in blocks.
            MAX_BOX_SIDE = 2048,
        }
    }
    structs {
        /// Where `damage` comes from (Vanilla's `DamageSource`). Since 1.3.
        pub struct DamageSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The damage type (`minecraft:damage_type`); [`key::NONE`]: `minecraft:generic`.
            pub kind: Key,
            /// The responsible entity (`causingEntity`), nil for none.
            pub causing: Uuid,
            /// The entity that hit (`directEntity`), nil for none.
            pub direct: Uuid,
            /// Whether `pos` is set.
            pub has_pos: u32,
            /// Where it came from (`sourcePosition`), else the direct entity's position.
            pub pos: Vec3,
        }
        /// An entity to spawn (`spawn`).
        pub struct SpawnSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its type, e.g. the key of `minecraft:zombie`.
            pub kind: Key,
            /// Where.
            pub pos: Vec3,
            /// Yaw in degrees.
            pub yaw: f32,
            /// Pitch in degrees.
            pub pitch: f32,
            /// Data as `/summon` takes it (SNBT); empty for none.
            pub nbt: Str,
        }
        /// An entity as `in_box` reports it.
        pub struct EntityInfo {
            /// Its UUID.
            pub uuid: Uuid,
            /// Its position.
            pub pos: Vec3,
            /// Yaw in degrees.
            pub yaw: f32,
            /// Pitch in degrees.
            pub pitch: f32,
            /// Its type.
            pub kind: Key,
        }
        /// An attribute's base and its value with modifiers.
        pub struct AttributeValue {
            /// The base value.
            pub base: f64,
            /// The value with every modifier.
            pub value: f64,
        }
        /// An attribute modifier.
        pub struct AttributeModifier {
            /// Its id (`namespace:path`; without a namespace the plugin's id).
            pub id: Str,
            /// Its amount.
            pub amount: f64,
            /// One of [`attribute_op`].
            pub operation: u32,
        }
        /// An effect to give (`add_effect`).
        pub struct EffectSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The effect, e.g. the key of `minecraft:speed`.
            pub effect: Key,
            /// Duration in ticks (-1: infinite).
            pub duration_ticks: i32,
            /// Amplifier (0 is level I).
            pub amplifier: i32,
            /// Bits of [`effect_flag`].
            pub flags: u32,
        }
        /// Since 1.2. An action of an entity ([`Entities::act`]).
        pub struct ActionSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`entity_action`].
            pub action: u32,
            /// The number the action takes, 0 otherwise.
            pub arg: i64,
            /// The entity the action is aimed at, [`Uuid::NIL`] otherwise.
            pub target: Uuid,
            /// The block the action is aimed at.
            pub pos: BlockPos,
            /// Since 1.11. Text the action takes (SNBT), empty otherwise; read only when
            /// `size` covers it.
            pub data: Str,
        }
    }
}

output_by_pointer!(AttributeValue);

interface! {
    /// Entities on their owner.
    pub interface Entities = "hybrid.entities" (1, 26), export hybrid_entities {
        /// Where the entity is.
        fn location(ctx: Ctx, entity: Uuid) -> Location [read(entity)];
        /// Its type.
        fn kind(ctx: Ctx, entity: Uuid) -> Key [read(entity)];
        /// Teleports the entity (`teleport_with` without flags); players may go to another
        /// world, other entities only within theirs (`move_now` takes them to another).
        fn teleport(ctx: Ctx, entity: Uuid, to: In<Location>) [write(entity)];
        /// Sets the entity's motion in blocks per tick (at most 10 per axis).
        fn set_velocity(ctx: Ctx, entity: Uuid, velocity: Vec3) [write(entity)];
        /// Spawns an entity as `/summon` does; writes its UUID.
        fn spawn(ctx: Ctx, world: WorldHandle, spec: In<SpawnSpec>) -> Uuid [write(world)];
        /// Removes an entity (not a player).
        fn remove(ctx: Ctx, entity: Uuid) [write(entity)];
        /// The entities within a radius of a position, nearest first, of one type
        /// ([`key::NONE`]: any).
        fn near(ctx: Ctx, world: WorldHandle, center: Vec3, radius: f64, kind: Key) -> Each<Uuid> [read(world)];
        /// The entities whose bounding box intersects a box (each side at most
        /// [`entity_limits::MAX_BOX_SIDE`]), in the order of the world's entity sections, of
        /// one type ([`key::NONE`]: any).
        fn in_box(ctx: Ctx, world: WorldHandle, area: Aabb, kind: Key) -> Each<EntityInfo> [read(world)];
        /// A property ([`prop`]).
        fn get(ctx: Ctx, entity: Uuid, prop: u32) -> Value [read(entity)];
        /// Changes a property ([`prop`]).
        fn set(ctx: Ctx, entity: Uuid, prop: u32, value: In<Value>) [write(entity)];
        /// The custom name as JSON text; [`status::NOT_FOUND`] without one.
        fn name(ctx: Ctx, entity: Uuid) -> Str [read(entity)];
        /// Sets the custom name; an empty text removes it.
        fn set_name(ctx: Ctx, entity: Uuid, name: Text) [write(entity)];
        /// The passengers, first the controlling one.
        fn passengers(ctx: Ctx, entity: Uuid) -> Each<Uuid> [read(entity)];
        /// The vehicle; [`status::NOT_FOUND`] when it rides nothing.
        fn vehicle(ctx: Ctx, entity: Uuid) -> Uuid [read(entity)];
        /// Mounts the entity on a vehicle as `/ride mount` (it leaves its old vehicle); a
        /// player may be the vehicle too.
        fn mount(ctx: Ctx, entity: Uuid, vehicle: Uuid) [write(entity)];
        /// Dismounts the entity as `/ride dismount`.
        fn dismount(ctx: Ctx, entity: Uuid) [write(entity)];
        /// An attribute of a living entity, e.g. the key of `minecraft:movement_speed`.
        fn attribute(ctx: Ctx, entity: Uuid, attribute: Key) -> AttributeValue [read(entity)];
        /// Sets an attribute's base value as `/attribute ... base set`.
        fn set_attribute_base(ctx: Ctx, entity: Uuid, attribute: Key, base: f64) [write(entity)];
        /// The modifiers of an attribute, its own then those of a player's equipment.
        fn modifiers(ctx: Ctx, entity: Uuid, attribute: Key) -> Each<AttributeModifier> [read(entity)];
        /// Adds an attribute modifier as `/attribute ... modifier add`.
        fn add_modifier(ctx: Ctx, entity: Uuid, attribute: Key, modifier: In<AttributeModifier>) [write(entity)];
        /// Removes an attribute modifier by its id.
        fn remove_modifier(ctx: Ctx, entity: Uuid, attribute: Key, id: Str) [write(entity)];
        /// Gives a living entity an effect.
        fn add_effect(ctx: Ctx, entity: Uuid, effect: In<EffectSpec>) [write(entity)];
        /// Removes an effect ([`key::NONE`]: all).
        fn remove_effect(ctx: Ctx, entity: Uuid, effect: Key) [write(entity)];
        /// The entity's data as `/data get entity` shows it, as SNBT.
        fn nbt(ctx: Ctx, entity: Uuid) -> Str [read(entity)];
        /// Merges SNBT into the entity's data as `/data merge entity` (not players).
        fn merge_nbt(ctx: Ctx, entity: Uuid, snbt: Str) [write(entity)];
        /// A persistent data value (one element); [`status::NOT_FOUND`] when there is none.
        /// Keys are `namespace:path`; without a namespace the plugin's id. Saved with the
        /// entity.
        fn data(ctx: Ctx, entity: Uuid, key: Str) -> Each<DataValue> [read(entity)];
        /// Sets a persistent data value (at most [`data_limits::MAX_KEYS`] keys).
        fn set_data(ctx: Ctx, entity: Uuid, key: Str, value: In<DataValue>) [write(entity)];
        /// Removes a persistent data value; OK when there is none.
        fn remove_data(ctx: Ctx, entity: Uuid, key: Str) [write(entity)];
        /// The persistent data keys.
        fn data_keys(ctx: Ctx, entity: Uuid) -> Each<Str> [read(entity)];
        /// The players the entity is shown to.
        fn viewers(ctx: Ctx, entity: Uuid) -> Each<Uuid> [read(entity)];
        /// Since 1.1. Gives a living entity an attribute its type does not have
        /// (`Attributable.registerAttribute`) at the attribute's default; writes true, also
        /// when it has the attribute already. [`status::INVALID_ARGUMENT`] for a key that is no
        /// attribute.
        fn register_attribute(ctx: Ctx, entity: Uuid, attribute: Key) -> Bool [write(entity)];
        /// Since 1.2. The entity does an action ([`entity_action`]); writes what the action
        /// says. [`status::INVALID_ARGUMENT`] for an entity the action is not for.
        fn act(ctx: Ctx, entity: Uuid, spec: In<ActionSpec>) -> Value [write(entity)];
        /// Since 1.3. Hurts the entity as `hurtServer` (Bukkit's `Damageable.damage`): armour,
        /// effects, invulnerability and the hurt events as for any damage. Writes whether it
        /// was hurt. The causing and direct entities must be in the same world.
        fn damage(ctx: Ctx, entity: Uuid, amount: f32, source: In<DamageSpec>) -> Bool [write(entity)];
        /// Since 1.11. An action that writes a text (the `entity_action`s marked "for
        /// `act_text`"); [`status::INVALID_ARGUMENT`] for an entity the action is not for.
        fn act_text(ctx: Ctx, entity: Uuid, spec: In<ActionSpec>) -> Str [write(entity)];
        /// Since 1.15. `AttributeMap.getInstance` (Paper's `getAttribute`): creates the living
        /// entity's instance of an attribute its type has at its current base, if it has none;
        /// from then on the entity's saved data lists it (`attributes`). No events, nothing
        /// sent. [`status::NOT_FOUND`] for an attribute the type does not have.
        fn touch_attribute(ctx: Ctx, entity: Uuid, attribute: Key) [write(entity)];
        /// Since 1.16. The entity's motion in blocks per tick (`getDeltaMovement`, saved as
        /// `Motion`), without reading its whole data.
        fn velocity(ctx: Ctx, entity: Uuid) -> Vec3 [read(entity)];
        /// Since 1.17. Several properties of the entity in one call: `out[i]` is what `get`
        /// answers for `props[i]`, a value tagged [`value_tag::NONE`] where the entity has no
        /// such property. `out` holds as many entries as `props`.
        /// [`status::NOT_FOUND`] when the entity is gone.
        fn get_many(ctx: Ctx, entity: Uuid, props: Items<u32>, out: ItemsMut<Value>) [read(entity)];
        /// Since 1.17. `nbt` as binary NBT (an uncompressed compound with an empty name),
        /// without formatting text.
        fn nbt_bytes(ctx: Ctx, entity: Uuid) -> Bytes [read(entity)];
        /// Since 1.17. `merge_nbt` from binary NBT (an uncompressed compound with an empty
        /// name).
        fn merge_nbt_bytes(ctx: Ctx, entity: Uuid, nbt: Bytes) [write(entity)];
        /// Since 1.19. Drops count items from a player's inventory slot (0 through 42) as
        /// one item entity. The slot must still match expected. A refused spawn leaves the slot
        /// unchanged. Until 1.25 the item in the spawn data must match the requested part;
        /// since 1.26 it may be another one, which drops in place of the items taken, and a
        /// handler of the spawn may change it too.
        fn drop_slot(ctx: Ctx, player: Uuid, slot: u32, expected: ItemStack, count: u32, spec: In<SpawnSpec>) -> Uuid [write(player)];
        /// Since 1.20. Finalize a mob outside the world. The caller owns the returned
        /// handle until `spawn_prepared` or `discard_prepared`. No spawn event yet.
        fn prepare_mob(ctx: Ctx, world: WorldHandle, kind: Key, pos: Vec3) -> u64 [write(world)];
        /// Since 1.20. Consume the prepared mob before firing the spawn event. The spec
        /// must name the same kind and a UUID, and may supply additional data but no passengers.
        fn spawn_prepared(ctx: Ctx, world: WorldHandle, draft: u64, spec: In<SpawnSpec>) -> Uuid [write(world)];
        /// Since 1.20. Forget an unspawned mob.
        fn discard_prepared(plugin: PluginId, draft: u64) [global];
        /// Since 1.20. Read `HEALTH`, `MAX_HEALTH`, `INVISIBLE`, `PERSISTENT` or `SAVED` (flags as zero or one).
        fn prepared_property(plugin: PluginId, draft: u64, prop: u32) -> f64 [global];
        /// Since 1.20. Set HEALTH, INVISIBLE, PERSISTENT or SAVED.
        fn set_prepared_property(plugin: PluginId, draft: u64, prop: u32, value: f64) [global];
        /// Since 1.20. The base and effective value of an attribute of the mob.
        fn prepared_attribute(plugin: PluginId, draft: u64, attribute: Key) -> AttributeValue [global];
        /// Since 1.20. Set the base of an attribute the mob has.
        fn set_prepared_base(plugin: PluginId, draft: u64, attribute: Key, base: f64) [global];
        /// Since 1.20. Copy a slot (main hand, off hand, feet, legs, chest, head, body, saddle).
        fn prepared_slot(plugin: PluginId, draft: u64, slot: u32) -> ItemStack [global];
        /// Since 1.20. Replace a slot with a copy of the stack, or EMPTY to clear it.
        fn set_prepared_slot(plugin: PluginId, draft: u64, slot: u32, stack: ItemStack) [global];
        /// Since 1.20. Prepared fields as an SNBT compound for an entity snapshot.
        fn prepared_data(plugin: PluginId, draft: u64) -> Str [global];
        /// Since 1.21. `in_box` into `found` instead of one push per entity: writes the first
        /// entities into `found` and how many there are, more than `found` holds when it was
        /// too short (the caller asks again with room for all).
        fn in_box_into(ctx: Ctx, world: WorldHandle, area: Aabb, kind: Key, found: ItemsMut<EntityInfo>) -> u32 [read(world)];
        /// Since 1.21. Every entity of the world (`ServerLevel.getAllEntities`, without the
        /// ones being moved between worlds) of one type ([`key::NONE`]: any), as
        /// `in_box_into` writes them.
        fn all_into(ctx: Ctx, world: WorldHandle, kind: Key, found: ItemsMut<EntityInfo>) -> u32 [read(world)];
        /// Since 1.22. Watches the removal of `entity` (`watch` true) or stops watching it:
        /// when it is about to leave its world (removed, dead, unloaded, moved to another
        /// world) the server fires its `ENTITY_WORLD_CHANGE` event `REMOVE_FROM_WORLD` also
        /// while every handler of the kind rests (`events.set_armed`), and
        /// forgets the watch. A layer that keeps the last state of the entities it handed out
        /// reads it then. From any thread; a player's removal is never watched. While no entity
        /// is watched a removal costs one load.
        fn watch_removal(plugin: PluginId, entity: Uuid, watch: Bool) [host];
        /// Since 1.23. Teleports the entity within its world: it gets off its vehicle (unless
        /// `flags` keep it), what rides it comes along, and its motion and theirs end except for
        /// what `flags` ([`teleport_flag`]) keep. As for `teleport`, only a player's teleport
        /// fires an event.
        fn teleport_with(ctx: Ctx, entity: Uuid, to: In<Location>, flags: u32) [write(entity)];
        /// Since 1.23. Moves the entity (a player too) and what rides it to another loaded
        /// world before returning, with `flags` as for `teleport_with`. Where `players.move_now`
        /// may be called; [`status::DENIED`] when it cannot leave, which changes nothing. Its
        /// UUID stays, its network id changes.
        fn move_now(ctx: Ctx, entity: Uuid, to: In<Location>, flags: u32) [host];
        /// Since 1.25. Loads binary NBT (an uncompressed compound with an empty name) as the
        /// entity's whole data (`Entity.load`: what it leaves out gets its default), where
        /// `merge_nbt_bytes` keeps it. The entity keeps its UUID, its world and what it rides
        /// or carries, whatever the compound says; contents it replaces are gone, not dropped.
        /// Not players. [`status::INVALID_ARGUMENT`] for the `id` of another type, nothing
        /// changes then.
        fn load_nbt_bytes(ctx: Ctx, entity: Uuid, nbt: Bytes) [write(entity)];
    }
}

unit!(Entities);
