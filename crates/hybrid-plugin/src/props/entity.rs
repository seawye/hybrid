//! Generated from the ABI's definition of the entity properties by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]

#[allow(unused_imports, reason = "only some properties take them")]
use hybrid_abi::{Uuid, Vec3};
use hybrid_abi::entities::prop;

use crate::entity::EntityMut;

crate::props::prop_methods! {
    impl EntityMut;
    /// Health of a living entity (0 kills it).
    get health: f64 = prop::HEALTH;
    /// Sets [`health`](Self::health).
    set set_health: f64 = prop::HEALTH;
    /// Its maximum health (read only; the `max_health` attribute).
    get max_health: f64 = prop::MAX_HEALTH;
    /// Absorption hearts.
    get absorption: f64 = prop::ABSORPTION;
    /// Sets [`absorption`](Self::absorption).
    set set_absorption: f64 = prop::ABSORPTION;
    /// Ticks it still burns.
    get fire_ticks: i64 = prop::FIRE_TICKS;
    /// Sets [`fire_ticks`](Self::fire_ticks).
    set set_fire_ticks: i64 = prop::FIRE_TICKS;
    /// Ticks it froze in powder snow.
    get freeze_ticks: i64 = prop::FREEZE_TICKS;
    /// Sets [`freeze_ticks`](Self::freeze_ticks).
    set set_freeze_ticks: i64 = prop::FREEZE_TICKS;
    /// Air supply in ticks.
    get air: i64 = prop::AIR;
    /// Sets [`air`](Self::air).
    set set_air: i64 = prop::AIR;
    /// Fall distance in blocks.
    get fall_distance: f64 = prop::FALL_DISTANCE;
    /// Sets [`fall_distance`](Self::fall_distance).
    set set_fall_distance: f64 = prop::FALL_DISTANCE;
    /// Without gravity.
    get no_gravity: bool = prop::NO_GRAVITY;
    /// Sets [`no_gravity`](Self::no_gravity).
    set set_no_gravity: bool = prop::NO_GRAVITY;
    /// Silent.
    get silent: bool = prop::SILENT;
    /// Sets [`silent`](Self::silent).
    set set_silent: bool = prop::SILENT;
    /// Glowing (the flag of its data, not the effect).
    get glowing: bool = prop::GLOWING;
    /// Sets [`glowing`](Self::glowing).
    set set_glowing: bool = prop::GLOWING;
    /// Invulnerable (except to creative players and the void).
    get invulnerable: bool = prop::INVULNERABLE;
    /// Sets [`invulnerable`](Self::invulnerable).
    set set_invulnerable: bool = prop::INVULNERABLE;
    /// A mob without AI.
    get no_ai: bool = prop::NO_AI;
    /// Sets [`no_ai`](Self::no_ai).
    set set_no_ai: bool = prop::NO_AI;
    /// A mob that never despawns.
    get persistent: bool = prop::PERSISTENT;
    /// Sets [`persistent`](Self::persistent).
    set set_persistent: bool = prop::PERSISTENT;
    /// Its custom name is always shown.
    get custom_name_visible: bool = prop::CUSTOM_NAME_VISIBLE;
    /// Sets [`custom_name_visible`](Self::custom_name_visible).
    set set_custom_name_visible: bool = prop::CUSTOM_NAME_VISIBLE;
    /// Invisible (the shared flag, not the effect).
    get invisible: bool = prop::INVISIBLE;
    /// Sets [`invisible`](Self::invisible).
    set set_invisible: bool = prop::INVISIBLE;
    /// On the ground (read only).
    get on_ground: bool = prop::ON_GROUND;
    /// The age of an animal or villager (negative: a baby).
    get age: i64 = prop::AGE;
    /// Sets [`age`](Self::age).
    set set_age: i64 = prop::AGE;
    /// Ticks it exists (read only for players).
    get ticks_lived: i64 = prop::TICKS_LIVED;
    /// Sets [`ticks_lived`](Self::ticks_lived).
    set set_ticks_lived: i64 = prop::TICKS_LIVED;
    /// Ticks before it may use a portal again.
    get portal_cooldown: i64 = prop::PORTAL_COOLDOWN;
    /// Sets [`portal_cooldown`](Self::portal_cooldown).
    set set_portal_cooldown: i64 = prop::PORTAL_COOLDOWN;
    /// Sneaking (the shared crouching flag; settable since 1.3, a player's client sets its
    /// own again with its next input).
    get sneaking: bool = prop::SNEAKING;
    /// Sets [`sneaking`](Self::sneaking).
    set set_sneaking: bool = prop::SNEAKING;
    /// Sprinting (the shared flag; settable since 1.3, a player's client sets its own
    /// again with its next input).
    get sprinting: bool = prop::SPRINTING;
    /// Sets [`sprinting`](Self::sprinting).
    set set_sprinting: bool = prop::SPRINTING;
    /// The entity's network id in packets (read only).
    get network_id: i64 = prop::NETWORK_ID;
    /// The width of its bounding box in blocks, for its current pose and size (read
    /// only).
    get width: f64 = prop::WIDTH;
    /// The height of its bounding box in blocks (read only).
    get height: f64 = prop::HEIGHT;
    /// Its yaw (`yRot`) in degrees; setting it turns it in place without a teleport (a
    /// player's only on the server: its client keeps its own).
    get yaw: f64 = prop::YAW;
    /// Sets [`yaw`](Self::yaw).
    set set_yaw: f64 = prop::YAW;
    /// Its pitch (`xRot`) in degrees, -90 to 90.
    get pitch: f64 = prop::PITCH;
    /// Sets [`pitch`](Self::pitch).
    set set_pitch: f64 = prop::PITCH;
    /// The yaw of its head (`yHeadRot`) in degrees.
    get head_yaw: f64 = prop::HEAD_YAW;
    /// Sets [`head_yaw`](Self::head_yaw).
    set set_head_yaw: f64 = prop::HEAD_YAW;
    /// The yaw of a living entity's body (`yBodyRot`) in degrees.
    get body_yaw: f64 = prop::BODY_YAW;
    /// Sets [`body_yaw`](Self::body_yaw).
    set set_body_yaw: f64 = prop::BODY_YAW;
    /// Its pose (`Pose` in protocol order: 0 standing, 1 fall flying, 2 sleeping, 3
    /// swimming, 5 crouching, ...); set only for an NPC or a mannequin.
    get pose: i64 = prop::POSE;
    /// Sets [`pose`](Self::pose).
    set set_pose: i64 = prop::POSE;
    /// An NPC's Vanilla AI (its goals, target selection and kind-specific AI); its
    /// navigation and movement run either way. `status::INVALID_ARGUMENT` for an
    /// entity that is no NPC.
    get npc_ai: bool = prop::NPC_AI;
    /// Sets [`npc_ai`](Self::npc_ai).
    set set_npc_ai: bool = prop::NPC_AI;
    /// Whether a mob follows a path of its navigation (read only).
    get navigating: bool = prop::NAVIGATING;
    /// Setting it makes a mob jump with its next AI tick; reads false.
    set set_jump: bool = prop::JUMP;
    /// Whether a player NPC is shown in the tab list.
    get npc_listed: bool = prop::NPC_LISTED;
    /// Sets [`npc_listed`](Self::npc_listed).
    set set_npc_listed: bool = prop::NPC_LISTED;
    /// The hand (`hand`) whose item a living entity uses now, -1 while it uses none
    /// (read only).
    get item_use_hand: i64 = prop::ITEM_USE_HAND;
    /// Ticks the item use still takes (0 while none goes on). Set (players): the use
    /// going on ends that many ticks from now.
    get item_use_remaining: i64 = prop::ITEM_USE_REMAINING;
    /// Sets [`item_use_remaining`](Self::item_use_remaining).
    set set_item_use_remaining: i64 = prop::ITEM_USE_REMAINING;
    /// Setting it to a hand (`hand`) starts using the item in that hand as
    /// `LivingEntity.startUsingItem` does (players; reads 0).
    set set_item_use_start: i64 = prop::ITEM_USE_START;
    /// Setting it ends the item use as one of `item_use_end` says; mobs take only
    /// `STOP` (reads 0).
    set set_item_use_end: i64 = prop::ITEM_USE_END;
    /// Ticks left in which hits only count by what they deal above the last one
    /// (`invulnerableTime`).
    get no_damage_ticks: i64 = prop::NO_DAMAGE_TICKS;
    /// Sets [`no_damage_ticks`](Self::no_damage_ticks).
    set set_no_damage_ticks: i64 = prop::NO_DAMAGE_TICKS;
    /// Since 1.1. The damage of the last hit that counted in full (`lastHurt`): within
    /// `prop::NO_DAMAGE_TICKS` a hit counts only by what it deals above it.
    get last_damage: f64 = prop::LAST_DAMAGE;
    /// Sets [`last_damage`](Self::last_damage).
    set set_last_damage: f64 = prop::LAST_DAMAGE;
    /// Since 1.1. The ticks of invulnerability a full hit gives (20 in Vanilla, not
    /// saved); hits count only above the last one while more than half of them are left.
    get max_no_damage_ticks: i64 = prop::MAX_NO_DAMAGE_TICKS;
    /// Sets [`max_no_damage_ticks`](Self::max_no_damage_ticks).
    set set_max_no_damage_ticks: i64 = prop::MAX_NO_DAMAGE_TICKS;
    /// Since 1.1. Whether players see the entity unless one is told otherwise by
    /// `Players.set_entity_hidden` (not saved).
    get visible_by_default: bool = prop::VISIBLE_BY_DEFAULT;
    /// Sets [`visible_by_default`](Self::visible_by_default).
    set set_visible_by_default: bool = prop::VISIBLE_BY_DEFAULT;
    /// Since 1.2. Whether a `Shearable` (sheep, mooshroom, snow golem, bogged, copper
    /// golem, sulfur cube) is ready to be sheared (`readyForShearing`; read only).
    get ready_to_shear: bool = prop::READY_TO_SHEAR;
    /// Since 1.3. Gliding (`setSharedFlag(7)`, fall flying): the next tick ends it
    /// unless the entity can glide, as in Vanilla.
    get gliding: bool = prop::GLIDING;
    /// Sets [`gliding`](Self::gliding).
    set set_gliding: bool = prop::GLIDING;
    /// Since 1.3. Swimming (`setSwimming`): the next tick ends it out of water, as in
    /// Vanilla.
    get swimming: bool = prop::SWIMMING;
    /// Sets [`swimming`](Self::swimming).
    set set_swimming: bool = prop::SWIMMING;
    /// Since 1.4. Tame (`TamableAnimal.isTame`, `AbstractHorse.isTamed`): a tamable
    /// animal set wild loses its owner, a wolf gets its tame or wild health.
    get tamed: bool = prop::TAMED;
    /// Sets [`tamed`](Self::tamed).
    set set_tamed: bool = prop::TAMED;
    /// Since 1.4. An axolotl playing dead (`DATA_PLAYING_DEAD`; its next tick sets it
    /// from its brain again, as in Vanilla).
    get playing_dead: bool = prop::PLAYING_DEAD;
    /// Sets [`playing_dead`](Self::playing_dead).
    set set_playing_dead: bool = prop::PLAYING_DEAD;
    /// Since 1.4. The spell an evoker or illusioner casts (`IllagerSpell` id: 0 none,
    /// 1 summon vex, 2 fangs, 3 wololo, 4 disappear, 5 blindness).
    get spell: i64 = prop::SPELL;
    /// Sets [`spell`](Self::spell).
    set set_spell: i64 = prop::SPELL;
    /// Since 1.4. A strider shivering out of warm blocks (`DATA_SUFFOCATING`).
    get shivering: bool = prop::SHIVERING;
    /// Sets [`shivering`](Self::shivering).
    set set_shivering: bool = prop::SHIVERING;
    /// Since 1.4. A vex or ghast charging its attack (`isCharging`).
    get charging: bool = prop::CHARGING;
    /// Sets [`charging`](Self::charging).
    set set_charging: bool = prop::CHARGING;
    /// Since 1.4. The game time a neutral mob's anger ends (`anger_end_time`; -1 or a
    /// time not after the world's game time: not angry).
    get anger_end: i64 = prop::ANGER_END;
    /// Sets [`anger_end`](Self::anger_end).
    set set_anger_end: i64 = prop::ANGER_END;
    /// Since 1.7. Whether a living entity collides (Paper's `LivingEntity.collides`): 0, it
    /// neither pushes nor is pushed. Not saved, as on Paper.
    get collidable: bool = prop::COLLIDABLE;
    /// Sets [`collidable`](Self::collidable).
    set set_collidable: bool = prop::COLLIDABLE;
    /// Since 1.7. Whether a mob is aware (Paper's `Mob.aware`): 0, it runs no AI (goals,
    /// brain, navigation), only physics. Saved as Paper's `Bukkit.Aware`.
    get aware: bool = prop::AWARE;
    /// Sets [`aware`](Self::aware).
    set set_aware: bool = prop::AWARE;
    /// Since 1.7. Whether a fireball's or primed TNT's explosion (a small fireball's hit)
    /// sets fire (`Explosive.isIncendiary`): 0 or 1; -1 (also to set) leaves it to
    /// Vanilla (`mobGriefing` for fireballs, no fire for TNT). Not saved, as on Paper.
    get incendiary: bool = prop::INCENDIARY;
    /// Sets [`incendiary`](Self::incendiary).
    set set_incendiary: bool = prop::INCENDIARY;
    /// Since 1.7. A living entity's maximum air in ticks (`getMaxAirSupply`, 300 for most
    /// types): the cap its air refills to. Saved as Paper's `Bukkit.MaxAirSupply`.
    get max_air: i64 = prop::MAX_AIR;
    /// Sets [`max_air`](Self::max_air).
    set set_max_air: i64 = prop::MAX_AIR;
    /// Since 1.7. A horse's or llama's maximum temper (Paper's `maxDomestication`, the
    /// type's 100 or 30 without one): the cap feeding raises the temper to and the bound
    /// of the taming roll. 1 or more; saved as Paper's `Bukkit.MaxDomestication`.
    get max_domestication: i64 = prop::MAX_DOMESTICATION;
    /// Sets [`max_domestication`](Self::max_domestication).
    set set_max_domestication: i64 = prop::MAX_DOMESTICATION;
    /// Since 1.7. Whether mobs may pick a dropped item up (Paper's `canMobPickup`). Not
    /// saved, as on Paper.
    get mob_pickup: bool = prop::MOB_PICKUP;
    /// Sets [`mob_pickup`](Self::mob_pickup).
    set set_mob_pickup: bool = prop::MOB_PICKUP;
    /// Since 1.7. Whether an armor stand ticks (Paper's `ArmorStand.canTick`): 0, it
    /// neither moves nor falls, only dies. Saved as Paper's `Paper.CanTickOverride`.
    get armor_stand_ticks: bool = prop::ARMOR_STAND_TICKS;
    /// Sets [`armor_stand_ticks`](Self::armor_stand_ticks).
    set set_armor_stand_ticks: bool = prop::ARMOR_STAND_TICKS;
    /// Since 1.7. Whether anything moves an armor stand (Paper's `ArmorStand.canMove`):
    /// 0, its own motion, pistons and pushes leave it in place. Not saved, as on Paper.
    get armor_stand_moves: bool = prop::ARMOR_STAND_MOVES;
    /// Sets [`armor_stand_moves`](Self::armor_stand_moves).
    set set_armor_stand_moves: bool = prop::ARMOR_STAND_MOVES;
    /// Since 1.7. A plugin's maximum speed of a minecart in blocks per tick on dry land
    /// (Bukkit's `maxSpeed`; halved in water, the furnace minecart's share of it) or -1
    /// (to set: any negative value): Vanilla's (0.4, or the `max_minecart_speed` rule /
    /// 20 with the minecart experiment). Not saved.
    get minecart_max_speed: f64 = prop::MINECART_MAX_SPEED;
    /// Sets [`minecart_max_speed`](Self::minecart_max_speed).
    set set_minecart_max_speed: f64 = prop::MINECART_MAX_SPEED;
    /// Since 1.7. Whether an empty minecart slows down more than a ridden one (Bukkit's
    /// `slowWhenEmpty`, true in Vanilla). Not saved.
    get minecart_slow_when_empty: bool = prop::MINECART_SLOW_WHEN_EMPTY;
    /// Sets [`minecart_slow_when_empty`](Self::minecart_slow_when_empty).
    set set_minecart_slow_when_empty: bool = prop::MINECART_SLOW_WHEN_EMPTY;
    /// Since 1.9. Whether the entity is saved with its chunk (Bukkit's
    /// `Entity.isPersistent`, 1 unless a plugin set it): 0, it is gone once its chunk
    /// unloads or the server stops. Players are saved either way. Not saved, as on Paper.
    get saved: bool = prop::SAVED;
    /// Sets [`saved`](Self::saved).
    set set_saved: bool = prop::SAVED;
    /// Since 1.7. Minecarts: the factor of the X motion off rails on the ground per tick
    /// (Bukkit's derailed velocity modifier, 0.5 in Vanilla). Not saved.
    get minecart_derailed_x: f64 = prop::MINECART_DERAILED_X;
    /// Sets [`minecart_derailed_x`](Self::minecart_derailed_x).
    set set_minecart_derailed_x: f64 = prop::MINECART_DERAILED_X;
    /// Since 1.7. Minecarts: as `prop::MINECART_DERAILED_X` for Y.
    get minecart_derailed_y: f64 = prop::MINECART_DERAILED_Y;
    /// Sets [`minecart_derailed_y`](Self::minecart_derailed_y).
    set set_minecart_derailed_y: f64 = prop::MINECART_DERAILED_Y;
    /// Since 1.7. Minecarts: as `prop::MINECART_DERAILED_X` for Z.
    get minecart_derailed_z: f64 = prop::MINECART_DERAILED_Z;
    /// Sets [`minecart_derailed_z`](Self::minecart_derailed_z).
    set set_minecart_derailed_z: f64 = prop::MINECART_DERAILED_Z;
    /// Since 1.7. Minecarts: the factor of the X motion off rails in the air per tick
    /// (Bukkit's flying velocity modifier, the air drag 0.95 in Vanilla). Not saved.
    get minecart_flying_x: f64 = prop::MINECART_FLYING_X;
    /// Sets [`minecart_flying_x`](Self::minecart_flying_x).
    set set_minecart_flying_x: f64 = prop::MINECART_FLYING_X;
    /// Since 1.7. Minecarts: as `prop::MINECART_FLYING_X` for Y.
    get minecart_flying_y: f64 = prop::MINECART_FLYING_Y;
    /// Sets [`minecart_flying_y`](Self::minecart_flying_y).
    set set_minecart_flying_y: f64 = prop::MINECART_FLYING_Y;
    /// Since 1.7. Minecarts: as `prop::MINECART_FLYING_X` for Z.
    get minecart_flying_z: f64 = prop::MINECART_FLYING_Z;
    /// Sets [`minecart_flying_z`](Self::minecart_flying_z).
    set set_minecart_flying_z: f64 = prop::MINECART_FLYING_Z;
    /// Since 1.6. A fishing hook's state (`FishHookState` id: 0 flying, 1 hooked in an
    /// entity, 2 bobbing; read only).
    get hook_state: i64 = prop::HOOK_STATE;
    /// Since 1.6. Whether a fishing hook fishes in open water (`openWater`: treasure
    /// can bite; read only).
    get hook_open_water: bool = prop::HOOK_OPEN_WATER;
    /// Since 1.6. The entity a fishing hook is hooked in (`hookedIn`), a
    /// `value_tag::UUID` (nil: none). Set: as `setHookedEntity`, an entity of the
    /// hook's world or nil; the hook's next tick follows it.
    get hook_hooked: Option<Uuid> = prop::HOOK_HOOKED;
    /// Sets [`hook_hooked`](Self::hook_hooked).
    set set_hook_hooked: Option<Uuid> = prop::HOOK_HOOKED;
    /// Since 1.6. Ticks until a fish starts to swim to a bobbing hook
    /// (`timeUntilLured`).
    get hook_lure_time: i64 = prop::HOOK_LURE_TIME;
    /// Sets [`hook_lure_time`](Self::hook_lure_time).
    set set_hook_lure_time: i64 = prop::HOOK_LURE_TIME;
    /// Since 1.6. Ticks until the fish that swims to the hook bites
    /// (`timeUntilHooked`).
    get hook_bite_time: i64 = prop::HOOK_BITE_TIME;
    /// Sets [`hook_bite_time`](Self::hook_bite_time).
    set set_hook_bite_time: i64 = prop::HOOK_BITE_TIME;
    /// Since 1.6. Where an eye of ender flies (`target`), a `value_tag::VEC3`;
    /// `value_tag::NONE` without one. Set: that target as it is, without the reset of
    /// `prop::EYE_SIGNAL_TO`.
    get eye_target: Option<Vec3> = prop::EYE_TARGET;
    /// Sets [`eye_target`](Self::eye_target).
    set set_eye_target: Option<Vec3> = prop::EYE_TARGET;
    /// Since 1.6. Setting a `value_tag::VEC3` sends an eye of ender there as
    /// `signalTo`: at most 12 blocks on and 8 up, its life starts over and it rolls
    /// again whether it drops (reads `value_tag::NONE`).
    set set_eye_signal_to: Option<Vec3> = prop::EYE_SIGNAL_TO;
    /// Since 1.6. Ticks an eye of ender flew (`life`): after 80 it drops or shatters.
    get eye_life: i64 = prop::EYE_LIFE;
    /// Sets [`eye_life`](Self::eye_life).
    set set_eye_life: i64 = prop::EYE_LIFE;
    /// Since 1.6. Whether an eye of ender drops as an item at its end
    /// (`surviveAfterDeath`).
    get eye_drop: bool = prop::EYE_DROP;
    /// Sets [`eye_drop`](Self::eye_drop).
    set set_eye_drop: bool = prop::EYE_DROP;
    /// Since 1.6. A boat's status (`AbstractBoat.Status` id: 0 in water, 1 under water,
    /// 2 under flowing water, 3 on land, 4 in the air; -1 before its first tick; read
    /// only).
    get boat_status: i64 = prop::BOAT_STATUS;
    /// Since 1.8. Why the entity was added to its world (one of `spawn_reason` of the
    /// events, `value_tag::INT`; read only): recorded while a plugin is loaded and saved
    /// as Paper's `Paper.SpawnReason`; `DEFAULT` (0) when it is not known.
    get spawn_reason: i64 = prop::SPAWN_REASON;
    /// Since 1.8. Where the entity was added to its world (Paper's `getOrigin`), a
    /// `value_tag::VEC3`; `value_tag::NONE` when it is not known. Recorded with
    /// `prop::SPAWN_REASON`, saved as Paper's `Paper.Origin`; read only.
    get origin: Option<Vec3> = prop::ORIGIN;
    /// Since 1.8. The world of `prop::ORIGIN`, a `value_tag::UUID` (Java's
    /// `UUID.nameUUIDFromBytes` of its dimension key); nil without an origin. Read only.
    get origin_world: Option<Uuid> = prop::ORIGIN_WORLD;
    /// Since 1.8. Whether the entity moves through blocks without collisions
    /// (`Entity.noPhysics`). Mobs keep a plugin's value (not saved, as on Paper); Vanilla
    /// sets it anew each tick for items and players, as it does on Paper.
    get no_physics: bool = prop::NO_PHYSICS;
    /// Sets [`no_physics`](Self::no_physics).
    set set_no_physics: bool = prop::NO_PHYSICS;
    /// Since 1.8. The gravity of the entity's type (`getDefaultGravity`; living entities:
    /// the `gravity` attribute), a `value_tag::FLOAT`; read only.
    get default_gravity: f64 = prop::DEFAULT_GRAVITY;
    /// Since 1.8. A living entity jumps (`LivingEntity.jumping`; its next tick may
    /// change it, as in Vanilla).
    get jumping: bool = prop::JUMPING;
    /// Sets [`jumping`](Self::jumping).
    set set_jumping: bool = prop::JUMPING;
    /// Since 1.8. A living entity's riptide spin (living flag 4, `isAutoSpinAttack`):
    /// set as Paper's `setRiptiding` (the flag only, not saved); a player's own spin
    /// reads true too.
    get riptiding: bool = prop::RIPTIDING;
    /// Sets [`riptiding`](Self::riptiding).
    set set_riptiding: bool = prop::RIPTIDING;
    /// Since 1.8. Ticks a living entity did nothing (`noActionTime`).
    get no_action_ticks: i64 = prop::NO_ACTION_TICKS;
    /// Sets [`no_action_ticks`](Self::no_action_ticks).
    set set_no_action_ticks: i64 = prop::NO_ACTION_TICKS;
    /// Since 1.8. A mob's aggressive flag (`Mob.isAggressive`, mob data bit 4; its
    /// next tick may change it, as in Vanilla).
    get aggressive: bool = prop::AGGRESSIVE;
    /// Sets [`aggressive`](Self::aggressive).
    set set_aggressive: bool = prop::AGGRESSIVE;
    /// Since 1.8. The player a living entity was last hurt by (`lastHurtByPlayer`), a
    /// `value_tag::UUID` (nil: none). Set as Paper's `setKiller`: that player for 100
    /// ticks (a player of the entity's world), nil forgets it.
    get killer: Option<Uuid> = prop::KILLER;
    /// Sets [`killer`](Self::killer).
    set set_killer: Option<Uuid> = prop::KILLER;
    /// Since 1.8. How far a mob turns its head per tick (`getHeadRotSpeed`); read only.
    get head_rot_speed: i64 = prop::HEAD_ROT_SPEED;
    /// Since 1.8. How far a mob tilts its head (`getMaxHeadXRot`); read only.
    get max_head_pitch: i64 = prop::MAX_HEAD_PITCH;
    /// Since 1.8. A panda eats (`Panda.eat`, `isEating`).
    get panda_eating: bool = prop::PANDA_EATING;
    /// Sets [`panda_eating`](Self::panda_eating).
    set set_panda_eating: bool = prop::PANDA_EATING;
    /// Since 1.8. A panda lies on its back (`setOnBack`).
    get panda_on_back: bool = prop::PANDA_ON_BACK;
    /// Sets [`panda_on_back`](Self::panda_on_back).
    set set_panda_on_back: bool = prop::PANDA_ON_BACK;
    /// Since 1.8. A panda rolls (`roll`).
    get panda_rolling: bool = prop::PANDA_ROLLING;
    /// Sets [`panda_rolling`](Self::panda_rolling).
    set set_panda_rolling: bool = prop::PANDA_ROLLING;
    /// Since 1.8. A panda sneezes (`sneeze`; false also resets the sneeze counter).
    get panda_sneezing: bool = prop::PANDA_SNEEZING;
    /// Sets [`panda_sneezing`](Self::panda_sneezing).
    set set_panda_sneezing: bool = prop::PANDA_SNEEZING;
    /// Since 1.8. A worried panda in a thunderstorm (`isScared`); read only.
    get panda_scared: bool = prop::PANDA_SCARED;
    /// Since 1.8. An enderman screams with its mouth open (`DATA_CREEPY`).
    get enderman_screaming: bool = prop::ENDERMAN_SCREAMING;
    /// Sets [`enderman_screaming`](Self::enderman_screaming).
    set set_enderman_screaming: bool = prop::ENDERMAN_SCREAMING;
    /// Since 1.8. An enderman's `DATA_STARED_AT` (`hasBeenStaredAt`): the client plays
    /// the stare sound when it screams after it. The server plays its own stare sound,
    /// so only plugins set it.
    get enderman_stared_at: bool = prop::ENDERMAN_STARED_AT;
    /// Sets [`enderman_stared_at`](Self::enderman_stared_at).
    set set_enderman_stared_at: bool = prop::ENDERMAN_STARED_AT;
    /// Since 1.8. A camel dashes (`DASH`).
    get camel_dashing: bool = prop::CAMEL_DASHING;
    /// Sets [`camel_dashing`](Self::camel_dashing).
    set set_camel_dashing: bool = prop::CAMEL_DASHING;
    /// Since 1.8. An allay, piglin or parrot dances (`isDancing`; a parrot's party is
    /// only the client's, so it reads false as on Paper). Set: a piglin's `dancing`
    /// memory without expiry (false erases it), an allay dances without a jukebox until
    /// set false (Paper's `forceDancing`; false also forgets its jukebox).
    get dancing: bool = prop::DANCING;
    /// Sets [`dancing`](Self::dancing).
    set set_dancing: bool = prop::DANCING;
    /// Since 1.8. Setting n gives a piglin the `dancing` memory for n ticks (Paper's
    /// `setDancing(duration)`; 0 or less erases it); reads 0.
    set set_dance_ticks: i64 = prop::DANCE_TICKS;
    /// Since 1.8. The jukebox an allay dances to (`jukeboxPos`), a `value_tag::VEC3`
    /// of the block; `value_tag::NONE` without one. Set: a block as
    /// `setJukeboxPlaying(pos, true)`; `value_tag::NONE` stops as
    /// `setJukeboxPlaying(null, false)`.
    get allay_jukebox: Option<Vec3> = prop::ALLAY_JUKEBOX;
    /// Sets [`allay_jukebox`](Self::allay_jukebox).
    set set_allay_jukebox: Option<Vec3> = prop::ALLAY_JUKEBOX;
    /// Since 1.8. A fishing hook's shortest wait for a fish in ticks (Paper's
    /// `minWaitTime`, 100): the lure countdown rolls between it and
    /// `prop::HOOK_MAX_WAIT`. Not saved, as on Paper.
    get hook_min_wait: i64 = prop::HOOK_MIN_WAIT;
    /// Sets [`hook_min_wait`](Self::hook_min_wait).
    set set_hook_min_wait: i64 = prop::HOOK_MIN_WAIT;
    /// Since 1.8. A fishing hook's longest wait in ticks (Paper's `maxWaitTime`, 600).
    get hook_max_wait: i64 = prop::HOOK_MAX_WAIT;
    /// Sets [`hook_max_wait`](Self::hook_max_wait).
    set set_hook_max_wait: i64 = prop::HOOK_MAX_WAIT;
    /// Since 1.8. The smallest angle a fish comes from in degrees (Paper's
    /// `minLureAngle`, 0), a `value_tag::FLOAT`.
    get hook_min_lure_angle: f64 = prop::HOOK_MIN_LURE_ANGLE;
    /// Sets [`hook_min_lure_angle`](Self::hook_min_lure_angle).
    set set_hook_min_lure_angle: f64 = prop::HOOK_MIN_LURE_ANGLE;
    /// Since 1.8. The largest angle a fish comes from in degrees (Paper's
    /// `maxLureAngle`, 360), a `value_tag::FLOAT`.
    get hook_max_lure_angle: f64 = prop::HOOK_MAX_LURE_ANGLE;
    /// Sets [`hook_max_lure_angle`](Self::hook_max_lure_angle).
    set set_hook_max_lure_angle: f64 = prop::HOOK_MAX_LURE_ANGLE;
    /// Since 1.8. Whether the Lure enchantment shortens the wait (Paper's `applyLure`,
    /// true).
    get hook_apply_lure: bool = prop::HOOK_APPLY_LURE;
    /// Sets [`hook_apply_lure`](Self::hook_apply_lure).
    set set_hook_apply_lure: bool = prop::HOOK_APPLY_LURE;
    /// Since 1.8. The player whose Channeling summoned a lightning bolt (`cause`), a
    /// `value_tag::UUID` (nil: none); settable since 1.12 (a player of the world or
    /// nil).
    get lightning_cause: Option<Uuid> = prop::LIGHTNING_CAUSE;
    /// Sets [`lightning_cause`](Self::lightning_cause).
    set set_lightning_cause: Option<Uuid> = prop::LIGHTNING_CAUSE;
    /// Since 1.8. The damage of a minecart or boat (`DATA_ID_DAMAGE`), a
    /// `value_tag::FLOAT`; it breaks at 40 when hit again.
    get vehicle_damage: f64 = prop::VEHICLE_DAMAGE;
    /// Sets [`vehicle_damage`](Self::vehicle_damage).
    set set_vehicle_damage: f64 = prop::VEHICLE_DAMAGE;
    /// Since 1.8. The podium an ender dragon flies to (Paper's `getPodium`: a plugin's
    /// or its fight origin's), a `value_tag::VEC3` of the block. Set a block or
    /// `value_tag::NONE` for the fight origin's again (not saved).
    get dragon_podium: Option<Vec3> = prop::DRAGON_PODIUM;
    /// Sets [`dragon_podium`](Self::dragon_podium).
    set set_dragon_podium: Option<Vec3> = prop::DRAGON_PODIUM;
    /// Since 1.8. The player a villager or wandering trader trades with
    /// (`tradingPlayer`), a `value_tag::UUID` (nil: none); read only.
    get trading_player: Option<Uuid> = prop::TRADING_PLAYER;
    /// Since 1.8. Whether a sulfur cube can explode (`canExplode`: an explosive block
    /// swallowed, alive, not primed); read only.
    get can_explode: bool = prop::CAN_EXPLODE;
    /// Since 1.8. The entity keeps its pose (Paper's `setPose(pose, true)`): its own
    /// tick no longer changes it, and `prop::POSE` may be set for every entity while
    /// this is set. Not saved, as on Paper.
    get pose_fixed: bool = prop::POSE_FIXED;
    /// Sets [`pose_fixed`](Self::pose_fixed).
    set set_pose_fixed: bool = prop::POSE_FIXED;
    /// Since 1.8. A fishing hook's shortest wait in ticks between a fish starting to
    /// swim to it and the bite (Paper's `minLureTime`, 20; not saved).
    get hook_min_lure_time: i64 = prop::HOOK_MIN_LURE_TIME;
    /// Sets [`hook_min_lure_time`](Self::hook_min_lure_time).
    set set_hook_min_lure_time: i64 = prop::HOOK_MIN_LURE_TIME;
    /// Since 1.8. The longest of these waits (Paper's `maxLureTime`, 80).
    get hook_max_lure_time: i64 = prop::HOOK_MAX_LURE_TIME;
    /// Sets [`hook_max_lure_time`](Self::hook_max_lure_time).
    set set_hook_max_lure_time: i64 = prop::HOOK_MAX_LURE_TIME;
    /// Since 1.10. The arrows stuck in a living entity's body (`getArrowCount`, synced to
    /// its viewers); one falls out after `prop::ARROW_REMOVE_TIME`. Not saved.
    get arrows_in_body: i64 = prop::ARROWS_IN_BODY;
    /// Sets [`arrows_in_body`](Self::arrows_in_body).
    set set_arrows_in_body: i64 = prop::ARROWS_IN_BODY;
    /// Since 1.10. Ticks until the next arrow falls out (`removeArrowTime`; 0: the next
    /// tick sets `20 * (30 - count)`).
    get arrow_remove_time: i64 = prop::ARROW_REMOVE_TIME;
    /// Sets [`arrow_remove_time`](Self::arrow_remove_time).
    set set_arrow_remove_time: i64 = prop::ARROW_REMOVE_TIME;
    /// Since 1.10. The bee stingers stuck in a living entity's body (`getStingerCount`).
    get stingers_in_body: i64 = prop::STINGERS_IN_BODY;
    /// Sets [`stingers_in_body`](Self::stingers_in_body).
    set set_stingers_in_body: i64 = prop::STINGERS_IN_BODY;
    /// Since 1.10. Ticks until the next stinger falls out (`removeStingerTime`).
    get stinger_remove_time: i64 = prop::STINGER_REMOVE_TIME;
    /// Sets [`stinger_remove_time`](Self::stinger_remove_time).
    set set_stinger_remove_time: i64 = prop::STINGER_REMOVE_TIME;
    /// Since 1.10. Paper's `lockFreezeTicks`: the game no longer changes the ticks the
    /// entity froze (`prop::FREEZE_TICKS`; powder snow neither adds nor thaws). Not
    /// saved, as on Paper.
    get freeze_locked: bool = prop::FREEZE_LOCKED;
    /// Sets [`freeze_locked`](Self::freeze_locked).
    set set_freeze_locked: bool = prop::FREEZE_LOCKED;
    /// Since 1.10. The factor the entity's motion keeps per tick in the air
    /// (`getAirDrag`; a living entity's with its `air_drag_modifier`); read only.
    get air_drag: f64 = prop::AIR_DRAG;
    /// Since 1.10. A pig's or strider's boost length in ticks (Bukkit's
    /// `Steerable.getBoostTicks`, 0 while not boosting). Setting it starts a boost of
    /// that length (0 ends one).
    get boost_ticks: i64 = prop::BOOST_TICKS;
    /// Sets [`boost_ticks`](Self::boost_ticks).
    set set_boost_ticks: i64 = prop::BOOST_TICKS;
    /// Since 1.10. The ticks the current boost of a pig or strider lasted
    /// (`getCurrentBoostTicks`, 0 while not boosting); 0 to `prop::BOOST_TICKS`.
    get current_boost_ticks: i64 = prop::CURRENT_BOOST_TICKS;
    /// Sets [`current_boost_ticks`](Self::current_boost_ticks).
    set set_current_boost_ticks: i64 = prop::CURRENT_BOOST_TICKS;
    /// Since 1.10. Paper's `despawnInPeacefulOverride` of a mob: -1 none, 0 it stays, 1
    /// it despawns in peaceful. Not saved.
    get despawn_in_peaceful: i64 = prop::DESPAWN_IN_PEACEFUL;
    /// Sets [`despawn_in_peaceful`](Self::despawn_in_peaceful).
    set set_despawn_in_peaceful: i64 = prop::DESPAWN_IN_PEACEFUL;
    /// Since 1.10. Whether a mob despawns in peaceful (`shouldDespawnInPeaceful`, with
    /// `prop::DESPAWN_IN_PEACEFUL`); read only.
    get despawns_in_peaceful: bool = prop::DESPAWNS_IN_PEACEFUL;
    /// Since 1.10. Paper's `shouldBurnInDay` of a mob (1 unless a plugin set it): 0, a
    /// mob of `#burn_in_daylight` no longer burns in the sun. Not saved.
    get burns_in_day: bool = prop::BURNS_IN_DAY;
    /// Sets [`burns_in_day`](Self::burns_in_day).
    set set_burns_in_day: bool = prop::BURNS_IN_DAY;
    /// Since 1.10. A living entity's sideways movement input (`xxa`), read only.
    get move_sideways: f64 = prop::MOVE_SIDEWAYS;
    /// Since 1.10. Its upwards movement input (`yya`), read only.
    get move_upwards: f64 = prop::MOVE_UPWARDS;
    /// Since 1.10. Its forwards movement input (`zza`), read only.
    get move_forwards: f64 = prop::MOVE_FORWARDS;
    /// Since 1.11. Paper's `frictionState`: -1 Vanilla's friction, 0 none (the
    /// horizontal motion keeps its speed on the ground and in the air), 1 always the
    /// ground friction of the block below, also in the air. Mobs and items follow it;
    /// for players it is only kept (their client moves them). Not saved.
    get friction_state: i64 = prop::FRICTION_STATE;
    /// Sets [`friction_state`](Self::friction_state).
    set set_friction_state: i64 = prop::FRICTION_STATE;
    /// Since 1.11. A living entity's combat tracker: whether it is in combat
    /// (`inCombat`), read only. Mobs record damage only while plugins listen to damage
    /// events; armour stands never do (as in Vanilla).
    get combat_in: bool = prop::COMBAT_IN;
    /// Since 1.11. Whether the combat tracker records damage (`takingDamage`), read only.
    get combat_taking_damage: bool = prop::COMBAT_TAKING_DAMAGE;
    /// Since 1.11. The ticks of the current or last combat (`getCombatDuration`), read
    /// only.
    get combat_duration: i64 = prop::COMBAT_DURATION;
    /// Since 1.11. The `tickCount` of the last recorded damage (`lastDamageTime`), read
    /// only.
    get combat_last_damage_time: i64 = prop::COMBAT_LAST_DAMAGE_TIME;
    /// Since 1.12. A fox is interested in something (`isInterested`, its flag 8).
    get fox_interested: bool = prop::FOX_INTERESTED;
    /// Sets [`fox_interested`](Self::fox_interested).
    set set_fox_interested: bool = prop::FOX_INTERESTED;
    /// Since 1.12. A fox pounces (`isPouncing`, its flag 16).
    get fox_leaping: bool = prop::FOX_LEAPING;
    /// Sets [`fox_leaping`](Self::fox_leaping).
    set set_fox_leaping: bool = prop::FOX_LEAPING;
    /// Since 1.12. A fox lies face down after a pounce (`isFaceplanted`, its flag 64).
    get fox_faceplanted: bool = prop::FOX_FACEPLANTED;
    /// Sets [`fox_faceplanted`](Self::fox_faceplanted).
    set set_fox_faceplanted: bool = prop::FOX_FACEPLANTED;
    /// Since 1.12. A fox defends itself (`isDefending`, its flag 128).
    get fox_defending: bool = prop::FOX_DEFENDING;
    /// Sets [`fox_defending`](Self::fox_defending).
    set set_fox_defending: bool = prop::FOX_DEFENDING;
    /// Since 1.12. A panda's unhappy counter (`getUnhappyCounter`, synced).
    get panda_unhappy_ticks: i64 = prop::PANDA_UNHAPPY_TICKS;
    /// Sets [`panda_unhappy_ticks`](Self::panda_unhappy_ticks).
    set set_panda_unhappy_ticks: i64 = prop::PANDA_UNHAPPY_TICKS;
    /// Since 1.12. A panda's sneeze counter (`getSneezeCounter`, synced).
    get panda_sneeze_ticks: i64 = prop::PANDA_SNEEZE_TICKS;
    /// Sets [`panda_sneeze_ticks`](Self::panda_sneeze_ticks).
    set set_panda_sneeze_ticks: i64 = prop::PANDA_SNEEZE_TICKS;
    /// Since 1.12. A panda's eat counter (`getEatCounter`, synced).
    get panda_eat_ticks: i64 = prop::PANDA_EAT_TICKS;
    /// Sets [`panda_eat_ticks`](Self::panda_eat_ticks).
    set set_panda_eat_ticks: i64 = prop::PANDA_EAT_TICKS;
    /// Since 1.12. A cat lies down (`isLying`).
    get cat_lying: bool = prop::CAT_LYING;
    /// Sets [`cat_lying`](Self::cat_lying).
    set set_cat_lying: bool = prop::CAT_LYING;
    /// Since 1.12. A lying cat lifts its head (`isRelaxStateOne`).
    get cat_head_up: bool = prop::CAT_HEAD_UP;
    /// Sets [`cat_head_up`](Self::cat_head_up).
    set set_cat_head_up: bool = prop::CAT_HEAD_UP;
    /// Since 1.12. A wolf tilts its head, interested (`isInterested`).
    get wolf_interested: bool = prop::WOLF_INTERESTED;
    /// Sets [`wolf_interested`](Self::wolf_interested).
    set set_wolf_interested: bool = prop::WOLF_INTERESTED;
    /// Since 1.12. A wolf is wet (`isWet`, before it shakes); read only.
    get wolf_wet: bool = prop::WOLF_WET;
    /// Since 1.12. A polar bear stands up (`isStanding`).
    get polar_bear_standing: bool = prop::POLAR_BEAR_STANDING;
    /// Sets [`polar_bear_standing`](Self::polar_bear_standing).
    set set_polar_bear_standing: bool = prop::POLAR_BEAR_STANDING;
    /// Since 1.12. The llama this one follows in a caravan (`caravanHead`), a
    /// `value_tag::UUID` (nil: none). Set a llama to join its caravan
    /// (`joinCaravan`: it becomes that llama's tail), nil to leave (`leaveCaravan`).
    get llama_caravan_head: Option<Uuid> = prop::LLAMA_CARAVAN_HEAD;
    /// Sets [`llama_caravan_head`](Self::llama_caravan_head).
    set set_llama_caravan_head: Option<Uuid> = prop::LLAMA_CARAVAN_HEAD;
    /// Since 1.12. The llama following this one (`caravanTail`), a
    /// `value_tag::UUID` (nil: none); read only.
    get llama_caravan_tail: Option<Uuid> = prop::LLAMA_CARAVAN_TAIL;
    /// Since 1.12. A witch drinks a potion (`isDrinkingPotion`); read only.
    get witch_drinking: bool = prop::WITCH_DRINKING;
    /// Since 1.12. The ticks a witch still drinks (`usingTime`).
    get witch_potion_ticks: i64 = prop::WITCH_POTION_TICKS;
    /// Sets [`witch_potion_ticks`](Self::witch_potion_ticks).
    set set_witch_potion_ticks: i64 = prop::WITCH_POTION_TICKS;
    /// Since 1.12. The sheep an evoker turns red (`wololoTarget`), a
    /// `value_tag::UUID` (nil: none).
    get wololo_target: Option<Uuid> = prop::WOLOLO_TARGET;
    /// Sets [`wololo_target`](Self::wololo_target).
    set set_wololo_target: Option<Uuid> = prop::WOLOLO_TARGET;
    /// Since 1.12. A raider celebrates (`isCelebrating`).
    get raider_celebrating: bool = prop::RAIDER_CELEBRATING;
    /// Sets [`raider_celebrating`](Self::raider_celebrating).
    set set_raider_celebrating: bool = prop::RAIDER_CELEBRATING;
    /// Since 1.12. The ticks a raider spent outside its raid (`ticksOutsideRaid`).
    get raider_ticks_outside_raid: i64 = prop::RAIDER_TICKS_OUTSIDE_RAID;
    /// Sets [`raider_ticks_outside_raid`](Self::raider_ticks_outside_raid).
    set set_raider_ticks_outside_raid: i64 = prop::RAIDER_TICKS_OUTSIDE_RAID;
    /// Since 1.12. A piglin charges its crossbow (`isChargingCrossbow`).
    get charging_crossbow: bool = prop::CHARGING_CROSSBOW;
    /// Sets [`charging_crossbow`](Self::charging_crossbow).
    set set_charging_crossbow: bool = prop::CHARGING_CROSSBOW;
    /// Since 1.12. A bee rolls (`isRolling`, its flag 2); read only.
    get bee_rolling: bool = prop::BEE_ROLLING;
    /// Since 1.12. The ticks since a bee stung (`timeSinceSting`).
    get bee_time_since_sting: i64 = prop::BEE_TIME_SINCE_STING;
    /// Sets [`bee_time_since_sting`](Self::bee_time_since_sting).
    set set_bee_time_since_sting: i64 = prop::BEE_TIME_SINCE_STING;
    /// Since 1.12. The treasure a dolphin leads to (`treasurePos`), a
    /// `value_tag::VEC3` of the block, `value_tag::NONE` without one.
    get dolphin_treasure: Option<Vec3> = prop::DOLPHIN_TREASURE;
    /// Sets [`dolphin_treasure`](Self::dolphin_treasure).
    set set_dolphin_treasure: Option<Vec3> = prop::DOLPHIN_TREASURE;
    /// Since 1.12. A turtle swims to its home beach (`isGoingHome`); read only.
    get turtle_going_home: bool = prop::TURTLE_GOING_HOME;
    /// Since 1.12. A turtle lays its eggs (`isLayingEgg`); read only.
    get turtle_laying_egg: bool = prop::TURTLE_LAYING_EGG;
    /// Since 1.12. Where a bat flies to (`targetPosition`), a `value_tag::VEC3` of
    /// the block, `value_tag::NONE` without one.
    get bat_target: Option<Vec3> = prop::BAT_TARGET;
    /// Sets [`bat_target`](Self::bat_target).
    set set_bat_target: Option<Vec3> = prop::BAT_TARGET;
    /// Since 1.12. A sniffer's state (`Sniffer.State` id, 0 idling to 6 rising).
    /// Setting it runs `transitionTo`: its sound, a digging sniffer's seed timer.
    get sniffer_state: i64 = prop::SNIFFER_STATE;
    /// Sets [`sniffer_state`](Self::sniffer_state).
    set set_sniffer_state: i64 = prop::SNIFFER_STATE;
    /// Since 1.12. The entity a frog's tongue reaches for (`DATA_TONGUE_TARGET`), a
    /// `value_tag::UUID` (nil: none).
    get frog_tongue_target: Option<Uuid> = prop::FROG_TONGUE_TARGET;
    /// Sets [`frog_tongue_target`](Self::frog_tongue_target).
    set set_frog_tongue_target: Option<Uuid> = prop::FROG_TONGUE_TARGET;
    /// Since 1.12. How far a creeper's fuse burned (`swell`, 0 to its fuse).
    get creeper_swell: i64 = prop::CREEPER_SWELL;
    /// Sets [`creeper_swell`](Self::creeper_swell).
    set set_creeper_swell: i64 = prop::CREEPER_SWELL;
    /// Since 1.12. A guardian swims with its spikes in (`isMoving`); read only.
    get guardian_moving: bool = prop::GUARDIAN_MOVING;
    /// Since 1.12. The living entity a guardian's beam aims at
    /// (`getActiveAttackTarget`), a `value_tag::UUID` (nil: none).
    get guardian_beam_target: Option<Uuid> = prop::GUARDIAN_BEAM_TARGET;
    /// Sets [`guardian_beam_target`](Self::guardian_beam_target).
    set set_guardian_beam_target: Option<Uuid> = prop::GUARDIAN_BEAM_TARGET;
    /// Since 1.12. The target of a wither's centre head (`getAlternativeTarget(0)`),
    /// a `value_tag::UUID` (nil: none).
    get wither_target_center: Option<Uuid> = prop::WITHER_TARGET_CENTER;
    /// Sets [`wither_target_center`](Self::wither_target_center).
    set set_wither_target_center: Option<Uuid> = prop::WITHER_TARGET_CENTER;
    /// Since 1.12. The target of its left head (`getAlternativeTarget(1)`).
    get wither_target_left: Option<Uuid> = prop::WITHER_TARGET_LEFT;
    /// Sets [`wither_target_left`](Self::wither_target_left).
    set set_wither_target_left: Option<Uuid> = prop::WITHER_TARGET_LEFT;
    /// Since 1.12. The target of its right head (`getAlternativeTarget(2)`).
    get wither_target_right: Option<Uuid> = prop::WITHER_TARGET_RIGHT;
    /// Sets [`wither_target_right`](Self::wither_target_right).
    set set_wither_target_right: Option<Uuid> = prop::WITHER_TARGET_RIGHT;
    /// Since 1.12. A horse eats grass (`isEating`, its flag 16).
    get horse_eating: bool = prop::HORSE_EATING;
    /// Sets [`horse_eating`](Self::horse_eating).
    set set_horse_eating: bool = prop::HORSE_EATING;
    /// Since 1.12. A horse rears up (`isStanding`, its flag 32; setting it stops
    /// eating as `setStanding` does).
    get horse_rearing: bool = prop::HORSE_REARING;
    /// Sets [`horse_rearing`](Self::horse_rearing).
    set set_horse_rearing: bool = prop::HORSE_REARING;
    /// Since 1.12. A copper golem's state (`CopperGolemState` id: 0 idle, 1 getting
    /// an item, 2 getting none, 3 dropping an item, 4 dropping none).
    get copper_golem_state: i64 = prop::COPPER_GOLEM_STATE;
    /// Sets [`copper_golem_state`](Self::copper_golem_state).
    set set_copper_golem_state: i64 = prop::COPPER_GOLEM_STATE;
    /// Since 1.12. A creaking is active (`isActive`); read only, see
    /// the action `CREAKING_ACTIVATE`.
    get creaking_active: bool = prop::CREAKING_ACTIVE;
    /// Since 1.12. The fish a schooling fish follows (`leader`), a
    /// `value_tag::UUID` (nil: none). Set a schooling fish to follow it
    /// (`startFollowing`, after leaving its old leader), nil to stop (`stopFollowing`).
    get fish_school_leader: Option<Uuid> = prop::FISH_SCHOOL_LEADER;
    /// Sets [`fish_school_leader`](Self::fish_school_leader).
    set set_fish_school_leader: Option<Uuid> = prop::FISH_SCHOOL_LEADER;
    /// Since 1.12. The size of the school a fish leads (`schoolSize`, 1 alone); read
    /// only.
    get fish_school_size: i64 = prop::FISH_SCHOOL_SIZE;
    /// Since 1.12. The largest school of its kind (`getMaxSchoolSize`); read only.
    get fish_max_school_size: i64 = prop::FISH_MAX_SCHOOL_SIZE;
    /// Since 1.12. A thrown trident's loyalty (`ID_LOYALTY`, 0 to 127): how fast it
    /// returns to its owner.
    get trident_loyalty: i64 = prop::TRIDENT_LOYALTY;
    /// Sets [`trident_loyalty`](Self::trident_loyalty).
    set set_trident_loyalty: i64 = prop::TRIDENT_LOYALTY;
    /// Since 1.12. A thrown trident glints (`ID_FOIL`).
    get trident_glint: bool = prop::TRIDENT_GLINT;
    /// Sets [`trident_glint`](Self::trident_glint).
    set set_trident_glint: bool = prop::TRIDENT_GLINT;
    /// Since 1.12. The flashes a lightning bolt has left after the current one
    /// (`flashes`).
    get lightning_flashes: i64 = prop::LIGHTNING_FLASHES;
    /// Sets [`lightning_flashes`](Self::lightning_flashes).
    set set_lightning_flashes: i64 = prop::LIGHTNING_FLASHES;
    /// Since 1.12. The ticks left of a lightning bolt's current flash (`life`).
    get lightning_life: i64 = prop::LIGHTNING_LIFE;
    /// Sets [`lightning_life`](Self::lightning_life).
    set set_lightning_life: i64 = prop::LIGHTNING_LIFE;
    /// Since 1.12. A lightning bolt only shows (`visualOnly`: no fire, no damage); read
    /// only.
    get lightning_visual_only: bool = prop::LIGHTNING_VISUAL_ONLY;
    /// Since 1.12. The living entity a firework rocket is attached to
    /// (`attachedToEntity`), a `value_tag::UUID` (nil: none). Set a living entity of
    /// the world to attach it (as the action `FIREWORK_ATTACH`), nil to detach it.
    get firework_attached: Option<Uuid> = prop::FIREWORK_ATTACHED;
    /// Sets [`firework_attached`](Self::firework_attached).
    set set_firework_attached: Option<Uuid> = prop::FIREWORK_ATTACHED;
    /// Since 1.12. The ticks of an ender dragon's death animation (`dragonDeathTime`);
    /// read only.
    get dragon_death_ticks: i64 = prop::DRAGON_DEATH_TICKS;
    /// Since 1.12. The mob a vex serves (`owner`), a `value_tag::UUID` (nil: none).
    get vex_owner: Option<Uuid> = prop::VEX_OWNER;
    /// Sets [`vex_owner`](Self::vex_owner).
    set set_vex_owner: Option<Uuid> = prop::VEX_OWNER;
    /// Since 1.13. How far a fishing hook may be from its owner before it goes, in
    /// blocks (Paper's `maxFishHookDistance`, 32 by default as Vanilla's
    /// `shouldStopFishing`). Not saved.
    get hook_max_distance: f64 = prop::HOOK_MAX_DISTANCE;
    /// Sets [`hook_max_distance`](Self::hook_max_distance).
    set set_hook_max_distance: f64 = prop::HOOK_MAX_DISTANCE;
    /// Since 1.13. Rain shortens a fishing hook's wait (Paper's `rainInfluenced`, on
    /// by default). Not saved.
    get hook_rain_influenced: bool = prop::HOOK_RAIN_INFLUENCED;
    /// Sets [`hook_rain_influenced`](Self::hook_rain_influenced).
    set set_hook_rain_influenced: bool = prop::HOOK_RAIN_INFLUENCED;
    /// Since 1.13. A covered sky lengthens a fishing hook's wait (Paper's
    /// `skyInfluenced`, on by default). Not saved.
    get hook_sky_influenced: bool = prop::HOOK_SKY_INFLUENCED;
    /// Sets [`hook_sky_influenced`](Self::hook_sky_influenced).
    set set_hook_sky_influenced: bool = prop::HOOK_SKY_INFLUENCED;
    /// Since 1.13. The ticks a guardian's laser attack has run (its attack goal's
    /// `attackTime`); at the laser duration it hits. 0 while it has no attack.
    get guardian_laser_ticks: i64 = prop::GUARDIAN_LASER_TICKS;
    /// Sets [`guardian_laser_ticks`](Self::guardian_laser_ticks).
    set set_guardian_laser_ticks: i64 = prop::GUARDIAN_LASER_TICKS;
    /// Since 1.13. The player whose insomnia spawned a phantom (Paper's
    /// `spawningEntity`, saved as `Paper.SpawningEntity`), a `value_tag::UUID`; read
    /// only.
    get phantom_spawner: Option<Uuid> = prop::PHANTOM_SPAWNER;
    /// Since 1.13. The ticks a skeleton has been in powder snow (`inPowderSnowTime`,
    /// -1 outside); read only.
    get skeleton_powder_snow_ticks: i64 = prop::SKELETON_POWDER_SNOW_TICKS;
    /// Since 1.13. The ticks until a sulfur cube explodes (`fuse`), -1 when it is not
    /// lit.
    get sulfur_cube_fuse: i64 = prop::SULFUR_CUBE_FUSE;
    /// Sets [`sulfur_cube_fuse`](Self::sulfur_cube_fuse).
    set set_sulfur_cube_fuse: i64 = prop::SULFUR_CUBE_FUSE;
    /// Since 1.13. A wandering trader drinks milk at daybreak (Paper's
    /// `canDrinkMilk`, on by default). Saved as `Paper.CanDrinkMilk`.
    get trader_drinks_milk: bool = prop::TRADER_DRINKS_MILK;
    /// Sets [`trader_drinks_milk`](Self::trader_drinks_milk).
    set set_trader_drinks_milk: bool = prop::TRADER_DRINKS_MILK;
    /// Since 1.13. A wandering trader drinks invisibility at night (Paper's
    /// `canDrinkPotion`, on by default). Saved as `Paper.CanDrinkPotion`.
    get trader_drinks_potion: bool = prop::TRADER_DRINKS_POTION;
    /// Sets [`trader_drinks_potion`](Self::trader_drinks_potion).
    set set_trader_drinks_potion: bool = prop::TRADER_DRINKS_POTION;
    /// Since 1.13. A wither may travel through portals (Paper's `canPortal`; Vanilla's
    /// withers do not). Not saved.
    get wither_portals: bool = prop::WITHER_PORTALS;
    /// Sets [`wither_portals`](Self::wither_portals).
    set set_wither_portals: bool = prop::WITHER_PORTALS;
    /// Since 1.13. A plugin's override of a bee's rolling (Paper's `rollingOverride`):
    /// -1 none (Vanilla's), 0 never rolls, 1 always rolls. Not saved.
    get bee_rolling_override: i64 = prop::BEE_ROLLING_OVERRIDE;
    /// Sets [`bee_rolling_override`](Self::bee_rolling_override).
    set set_bee_rolling_override: i64 = prop::BEE_ROLLING_OVERRIDE;
    /// Since 1.13. A slime, magma cube or sulfur cube wanders and jumps around on its
    /// own (Paper's `canWander`, on by default). Saved as `Paper.canWander`.
    get cube_wander: bool = prop::CUBE_WANDER;
    /// Sets [`cube_wander`](Self::cube_wander).
    set set_cube_wander: bool = prop::CUBE_WANDER;
    /// Since 1.13. A falling block goes after 30 seconds, or 5 seconds out of the
    /// world (Paper's `autoExpire`, on by default). Not saved.
    get falling_block_auto_expire: bool = prop::FALLING_BLOCK_AUTO_EXPIRE;
    /// Sets [`falling_block_auto_expire`](Self::falling_block_auto_expire).
    set set_falling_block_auto_expire: bool = prop::FALLING_BLOCK_AUTO_EXPIRE;
    /// Since 1.13. Why an experience orb was added (`xp_orb_reason`); read only.
    get xp_orb_reason: i64 = prop::XP_ORB_REASON;
    /// Since 1.13. The entity an experience orb comes from (the dead entity, the new
    /// baby), a `value_tag::UUID`, nil for none; read only.
    get xp_orb_source: Option<Uuid> = prop::XP_ORB_SOURCE;
    /// Since 1.13. The entity that made an experience orb drop (the killer, the
    /// breeder, the player who smelted, broke, traded or fished), a
    /// `value_tag::UUID`, nil for none; read only.
    get xp_orb_trigger: Option<Uuid> = prop::XP_ORB_TRIGGER;
    /// Since 1.14. Where a player's camera last tilted from a hit (`Player.hurtDir`,
    /// degrees relative to its yaw, set by `ServerPlayer.indicateDamage`); 0 for other
    /// entities. Players: settable (Paper's `setHurtDirection`). Not saved.
    get hurt_direction: f64 = prop::HURT_DIRECTION;
    /// Sets [`hurt_direction`](Self::hurt_direction).
    set set_hurt_direction: f64 = prop::HURT_DIRECTION;
    /// Since 1.18. Write true to remove only the arrow or cloud's custom potion color.
    set set_clear_potion_color: bool = prop::CLEAR_POTION_COLOR;
    /// Since 1.18. Write true to remove only the arrow or cloud's base potion.
    set set_clear_base_potion: bool = prop::CLEAR_BASE_POTION;
}
