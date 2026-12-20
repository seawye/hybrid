//! Generated from the ABI's definition of the entity actions by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]

use hybrid_abi::entities::entity_action;

crate::props::action_constructors! {
    impl Action;
    /// A creeper explodes at once as at the end of its fuse (`Creeper.explodeCreeper`).
    /// Writes true.
    creeper_explode = entity_action::CREEPER_EXPLODE;
    /// A `Shearable` ready for it (`prop::READY_TO_SHEAR`) is sheared as by shears, its
    /// sounds in the sound source `arg` (`SoundSource` in protocol order: 0 master, 1
    /// music, 2 records, 3 weather, 4 blocks, 5 hostile, 6 neutral, 7 players, ...).
    /// Writes whether it was sheared.
    shear = entity_action::SHEAR;
    /// A goat rams the entity `target` (its `ram_target` memory set to the target's
    /// position). Writes true.
    goat_ram = entity_action::GOAT_RAM;
    /// A villager restocks every offer (`Villager.restock`). Writes true.
    villager_restock = entity_action::VILLAGER_RESTOCK;
    /// A villager updates the demand of its offers (`updateDemand`). Writes true.
    villager_update_demand = entity_action::VILLAGER_UPDATE_DEMAND;
    /// A villager rises `arg` levels (`increaseMerchantCareer` per level: the offers of
    /// each new level added). `status::INVALID_ARGUMENT` when `arg` is below 1 or the
    /// level would pass 5. Writes true.
    villager_increase_level = entity_action::VILLAGER_INCREASE_LEVEL;
    /// A villager gets the offers of its current level `arg` times more
    /// (`updateTrades`). `status::INVALID_ARGUMENT` when `arg` is below 1. Writes true.
    villager_add_trades = entity_action::VILLAGER_ADD_TRADES;
    /// A villager shakes its head with a no (`setUnhappy`). Writes true.
    villager_shake_head = entity_action::VILLAGER_SHAKE_HEAD;
    /// A sleeping villager wakes up (`stopSleeping`). Writes whether it slept.
    villager_wake_up = entity_action::VILLAGER_WAKE_UP;
    /// A villager lies down in the bed at `pos` (`startSleeping`). Writes false when no
    /// free villager bed is there or it sleeps already.
    villager_sleep = entity_action::VILLAGER_SLEEP;
    /// A villager turns into a zombie villager as one a zombie killed
    /// (`convertVillagerToZombieVillager`, on any difficulty). Writes the UUID of the
    /// zombie villager; `status::ERROR` when a plugin cancelled the conversion.
    villager_zombify = entity_action::VILLAGER_ZOMBIFY;
    /// Since 1.7. A living entity collides with the entity `target` against its
    /// `prop::COLLIDABLE` (Paper's `collidableExemptions`, not saved): `arg` 1 adds
    /// `target`, 0 removes it, 2 removes all. Writes whether anything changed.
    collidable_exempt = entity_action::COLLIDABLE_EXEMPT;
    /// Since 1.6. A mob or boat is tied to the entity `target` as `setLeashedTo(target,
    /// true)`, after its old lead came off without a lead item (`removeLeash`); a nil
    /// `target` only takes the old lead off. Writes whether anything changed.
    leash = entity_action::LEASH;
    /// Since 1.6. A player lies down in the bed at `pos` as `startSleepInBed`, the bed
    /// event included; `arg` 1 ignores the time of day and monsters nearby (Bukkit's
    /// `force`). Writes whether the player sleeps now.
    player_sleep = entity_action::PLAYER_SLEEP;
    /// Since 1.6. A sleeping player wakes up as `stopSleepInBed(true, arg == 1)` (`arg`
    /// 1 updates the world's sleeping players at once). Writes whether it slept.
    player_wake_up = entity_action::PLAYER_WAKE_UP;
    /// Since 1.6. A fishing hook pulls the entity it is hooked in toward its owner
    /// (`pullEntity`). Writes whether it is hooked in one.
    hook_pull = entity_action::HOOK_PULL;
    /// Since 1.6. Writes where part `arg` of an ender dragon is (`EnderDragonPart`, 0
    /// head, 1 neck, 2 body, 3 to 5 tail, 6 and 7 wings), a `value_tag::VEC3`; its
    /// network id is the dragon's plus `arg` plus 1.
    dragon_part = entity_action::DRAGON_PART;
    /// Since 1.8. A warden notices a disturbance at `pos`
    /// (`WardenAi.setDisturbanceLocation`). Writes true.
    warden_disturb = entity_action::WARDEN_DISTURB;
    /// Since 1.8. An enderman teleports to a random spot within 32 blocks
    /// (`EnderMan.teleport()`). Writes whether it moved.
    enderman_teleport = entity_action::ENDERMAN_TELEPORT;
    /// Since 1.8. An enderman teleports towards the entity `target`
    /// (`teleportTowards`). Writes whether it moved.
    enderman_teleport_towards = entity_action::ENDERMAN_TELEPORT_TOWARDS;
    /// Since 1.8. A wind charge bursts where it is and goes, a TNT minecart explodes
    /// with its speed (Paper's `explode()`). Writes true.
    explode = entity_action::EXPLODE;
    /// Since 1.8. A ranged mob attacks the entity `target` as its ranged attack goal
    /// does (`performRangedAttack`), `arg` the charge in thousandths (0 to 1000).
    /// Writes true.
    ranged_attack = entity_action::RANGED_ATTACK;
    /// Since 1.8. Writes whether an entity sits on a player's shoulder `arg` (0 left,
    /// 1 right); its data is the player's `ShoulderEntityLeft` or `ShoulderEntityRight`
    /// in `nbt`.
    shoulder = entity_action::SHOULDER;
    /// Since 1.8. Puts the entity `target` on the player's shoulder `arg` (saved as a
    /// passenger and removed from the world, as Bukkit's `setShoulderEntityLeft`); nil
    /// empties the shoulder. Writes whether anything changed.
    set_shoulder = entity_action::SET_SHOULDER;
    /// Since 1.8. The entity on the player's shoulder `arg` comes back into the world
    /// above the player (`respawnEntityOnShoulder`) and leaves the shoulder. Writes its
    /// UUID, nil without one.
    release_shoulder = entity_action::RELEASE_SHOULDER;
    /// Since 1.8. A player breaks the block at `pos` as with its tool in hand
    /// (`ServerPlayerGameMode.destroyBlock`, events and drops included) at its next
    /// tick. Writes whether a break was queued (a loaded block that is not air).
    break_block = entity_action::BREAK_BLOCK;
    /// Since 1.8. Sets a player's last death location (`lastDeathLocation`) to `pos` in
    /// the world whose UUID is `target` (as `prop::ORIGIN_WORLD`); nil forgets it.
    /// Writes true.
    set_last_death = entity_action::SET_LAST_DEATH;
    /// Since 1.8. A firework rocket attaches to the living entity `target` as one used
    /// while gliding (it pushes the glider). Writes true.
    firework_attach = entity_action::FIREWORK_ATTACH;
    /// Since 1.8. An allay duplicates (`duplicateAllay`, both get the duplication
    /// cooldown). Writes the new allay's UUID, nil when none was added.
    allay_duplicate = entity_action::ALLAY_DUPLICATE;
    /// Since 1.8. A painting or item frame after a change of its data (Paper's
    /// `setFacingDirection`, `setArt`): `arg` 1 first checks that it survives where it
    /// is. Writes whether it survives (true for `arg` 0); then its viewers get it anew.
    hanging_refresh = entity_action::HANGING_REFRESH;
    /// Since 1.8. Whether a living entity can use the equipment slot `arg`
    /// (`canUseSlot`: 0 main hand, 1 off hand, 2 feet, 3 legs, 4 chest, 5 head, 6 body,
    /// 7 saddle). Writes it.
    can_use_slot = entity_action::CAN_USE_SLOT;
    /// Since 1.11. A player attacks the entity `target` with the item in its main hand
    /// as when the client attacks (`Player.attack`: strength, critical hits, sweeping,
    /// knockback, the damage events). Writes true.
    player_attack = entity_action::PLAYER_ATTACK;
    /// Since 1.11. A player's attack strength starts charging anew
    /// (`resetAttackStrengthTicker`). Writes true.
    reset_attack_strength = entity_action::RESET_ATTACK_STRENGTH;
    /// Since 1.11. The ticks a player floated without flying permission start anew
    /// (`aboveGroundTickCount`, Paper's `resetFlyingTicks`). Writes true.
    reset_flying_ticks = entity_action::RESET_FLYING_TICKS;
    /// Since 1.11. A player's warden spawn tracker warns once more
    /// (`WardenSpawnTracker.increaseWarningLevel`, nothing while on cooldown). Writes
    /// true.
    warden_warn = entity_action::WARDEN_WARN;
    /// Since 1.11. A player starts a riptide spin attack of `arg` ticks
    /// (`startAutoSpinAttack`); `ActionSpec::data` is an SNBT compound with `damage`
    /// (a float) and `item` (the item stack the spin attacks with). Writes true.
    riptide = entity_action::RIPTIDE;
    /// Since 1.11. Writes the experience a mob would drop now when killed by a player
    /// (`getExperienceReward`, with the random of its type).
    xp_reward = entity_action::XP_REWARD;
    /// Since 1.11. Writes whether a mob stands in daylight this tick as the sun burn
    /// check sees it (`isSunBurnTick`, its random included).
    in_daylight = entity_action::IN_DAYLIGHT;
    /// Since 1.11. The combat tracker of a living entity forgets its combat
    /// (`resetCombatState`). Writes true.
    combat_reset = entity_action::COMBAT_RESET;
    /// Since 1.11. Replaces the entries of a living entity's combat tracker with
    /// `ActionSpec::data`, a list in the form of `entity_action::COMBAT_ENTRIES`;
    /// `arg` 1 appends them instead, as `recordDamage` does. Writes true.
    combat_set_entries = entity_action::COMBAT_SET_ENTRIES;
    /// Since 1.11. Writes the index of the most significant fall among the combat
    /// entries (`getMostSignificantFall`), -1 for none.
    combat_significant_fall = entity_action::COMBAT_SIGNIFICANT_FALL;
    /// Since 1.11. Replaces a player's post-processing shaders (`/posteffect`) with
    /// the keys in `ActionSpec::data`, separated by `,`; the client gets the new
    /// list. Writes whether it changed.
    set_post_effects = entity_action::SET_POST_EFFECTS;
    /// Since 1.12. An armadillo rolls up (`rollUp`) unless it is rolled up already.
    /// Writes whether it rolled up.
    armadillo_roll_up = entity_action::ARMADILLO_ROLL_UP;
    /// Since 1.12. A rolled up armadillo rolls out (`rollOut`). Writes whether it did.
    armadillo_roll_out = entity_action::ARMADILLO_ROLL_OUT;
    /// Since 1.12. A creaking turns active against the player `target` (`activate`).
    /// Writes true.
    creaking_activate = entity_action::CREAKING_ACTIVATE;
    /// Since 1.12. A creaking turns inactive (`deactivate`). Writes true.
    creaking_deactivate = entity_action::CREAKING_DEACTIVATE;
    /// Since 1.13, for `act_text`. The items a piglin barters with (`arg` 0) or picks
    /// up (`arg` 1) besides Vanilla's (Paper's `allowedBarterItems`,
    /// `interestItems`): their keys, separated by spaces.
    piglin_items = entity_action::PIGLIN_ITEMS;
    /// Since 1.13. Replaces those items of a piglin (`arg` 0 barter, 1 interest) by
    /// the item keys in `data`, separated by spaces (unknown keys are skipped). Saved
    /// as Paper's `Bukkit.BarterList` and `Bukkit.InterestList`. Writes true.
    piglin_set_items = entity_action::PIGLIN_SET_ITEMS;
    /// Since 1.13, for `act_text`. The positions a sniffer has explored
    /// (`SNIFFER_EXPLORED_POSITIONS`), one per line: the dimension key, x, y and z,
    /// separated by spaces.
    sniffer_explored = entity_action::SNIFFER_EXPLORED;
    /// Since 1.13. Adds `pos` of the sniffer's world to its explored positions (`arg`
    /// 1, `storeExploredPosition`) or removes it (`arg` 0). Writes whether it changed.
    sniffer_explore = entity_action::SNIFFER_EXPLORE;
    /// Since 1.13. With `arg` 0: where a sniffer could dig (`calculateDigPosition`), a
    /// `value_tag::VEC3` block position, none when nowhere. With `arg` 1: whether it
    /// can dig where its head is (`canDig`: a diggable block below, reachable, not in
    /// water, on the ground, not dug there yet), a `value_tag::BOOL`. Writes it.
    sniffer_dig_position = entity_action::SNIFFER_DIG_POSITION;
    /// Since 1.13. A sulfur cube that can explode lights its fuse as `primeTime`
    /// (`arg` 1 imminent: a short random fuse). Writes whether it was lit (false while
    /// it burns or when it cannot explode).
    sulfur_cube_ignite = entity_action::SULFUR_CUBE_IGNITE;
    /// Since 1.13. A sulfur cube swallows the item in `data` (SNBT of an item stack)
    /// as one handed to it (`equipItem`: it drops what it held, plays the sound).
    /// Writes false for a baby, an item it cannot swallow or the same item.
    sulfur_cube_swallow = entity_action::SULFUR_CUBE_SWALLOW;
    /// Since 1.13. A thrown splash or lingering potion breaks where it is
    /// (`onHit` without a hit entity, events included). Writes true.
    potion_splash = entity_action::POTION_SPLASH;
    /// Since 1.13. A witch drinks the potion in `data` (SNBT of an item stack) as when
    /// it starts drinking (its main hand, `usingTime` the item's use duration); empty
    /// `data` stops it drinking. Writes true.
    witch_drink = entity_action::WITCH_DRINK;
    /// Since 1.13. A TNT minecart explodes at once with the power `arg` in thousandths
    /// (`explode(source, power)`: the squared speed Vanilla passes). Writes true.
    explode_power = entity_action::EXPLODE_POWER;
    /// Since 1.13. A projectile hits the entity `target` of its world now with its
    /// own entity hit (`onHit`, the hit event included). `data` may hold the hit
    /// location as three numbers `x y z` (a hit from that point); empty = where the
    /// projectile is. Writes whether it hit (false when the hit event was cancelled);
    /// `status::INVALID_ARGUMENT` for an entity that is no projectile or a target
    /// in another world.
    projectile_hit = entity_action::PROJECTILE_HIT;
    /// Since 1.13. Whether a projectile could hit the entity `target`
    /// (`Projectile.canHitEntity`: alive, not a spectator, past its owner's box, not
    /// its owner's vehicle or passenger). Writes it.
    projectile_can_hit = entity_action::PROJECTILE_CAN_HIT;
    /// Since 1.13. A fishing hook starts waiting anew (its `timeUntilLured`,
    /// `timeUntilHooked` and `nibble` reset, the next wait rolled with its lure).
    /// Writes true.
    hook_reset = entity_action::HOOK_RESET;
    /// Since 1.13. A fishing hook is reeled in by its owner with the rod in hand `arg`
    /// (0 main, 1 off hand) as `retrieve` (the fish event included). Writes the rod
    /// damage as an INT; `status::INVALID_ARGUMENT` when the owner holds no rod there.
    hook_retrieve = entity_action::HOOK_RETRIEVE;
    /// Since 1.11, for `act_text`. The entries of a living entity's combat tracker as
    /// an SNBT list of compounds: `type` (the damage type), `causing` and `direct`
    /// (UUIDs as int arrays, missing for none), `pos` (the source position as a double
    /// list, missing for none), `damage`, `fall_location` (the location's id, missing
    /// for none) and `fall_distance`.
    combat_entries = entity_action::COMBAT_ENTRIES;
    /// Since 1.11, for `act_text`. The death message of a living entity's combat
    /// tracker now (`getDeathMessage`) in JSON.
    combat_death_message = entity_action::COMBAT_DEATH_MESSAGE;
    /// Since 1.11, for `act_text`. Where a living entity falls from now
    /// (`FallLocation.getCurrentFallLocation`): the location's id (`ladder`, `vines`,
    /// `weeping_vines`, `twisting_vines`, `scaffolding`, `other_climbable`, `water`),
    /// empty when it does not fall from anywhere special.
    combat_fall_location = entity_action::COMBAT_FALL_LOCATION;
    /// Since 1.11, for `act_text`. A player's post-processing shaders
    /// (`/posteffect`), their keys separated by `,`.
    post_effects = entity_action::POST_EFFECTS;
}
