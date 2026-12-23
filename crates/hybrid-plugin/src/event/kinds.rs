//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]
#![allow(clippy::wildcard_imports, reason = "every record of the events")]

use hybrid_abi as abi;

use super::EventKind;
use super::records::*;

///  A player joined, after the join message (`PlayerJoinEvent`).
#[derive(Debug)]
pub enum PlayerJoin {}

impl EventKind for PlayerJoin {
    const KIND: u32 = abi::events::event::PLAYER_JOIN;
    type Event<'a> = PlayerJoinEvent<'a>;
}

///  A player left (`PlayerJoinEvent`).
#[derive(Debug)]
pub enum PlayerLeave {}

impl EventKind for PlayerLeave {
    const KIND: u32 = abi::events::event::PLAYER_LEAVE;
    type Event<'a> = PlayerJoinEvent<'a>;
}

///  A player logs in, after the server's own checks (bans, whitelist, player limit),
///  before configuration (`LoginEvent`); runs on the global owner. Cancelled means
///  refused: handlers may refuse with a message or let a refused player in.
#[derive(Debug)]
pub enum PlayerLogin {}

impl EventKind for PlayerLogin {
    const KIND: u32 = abi::events::event::PLAYER_LOGIN;
    type Event<'a> = LoginEvent<'a>;
}

///  A player sends a chat message (`PlayerTextEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerChat {}

impl EventKind for PlayerChat {
    const KIND: u32 = abi::events::event::PLAYER_CHAT;
    type Event<'a> = PlayerTextEvent<'a>;
}

///  A player runs a command (`PlayerTextEvent`, without `/`); cancellable.
#[derive(Debug)]
pub enum PlayerCommand {}

impl EventKind for PlayerCommand {
    const KIND: u32 = abi::events::event::PLAYER_COMMAND;
    type Event<'a> = PlayerTextEvent<'a>;
}

///  The players of a world that moved this tick (`PlayersMovedEvent`); batched.
#[derive(Debug)]
pub enum PlayersMoved {}

impl EventKind for PlayersMoved {
    const KIND: u32 = abi::events::event::PLAYERS_MOVED;
    type Event<'a> = PlayersMovedEvent<'a>;
}

///  A player moved or turned (`PlayerMoveEvent`), per movement packet; cancellable:
///  the player is set back. Read-only context.
#[derive(Debug)]
pub enum PlayerMove {}

impl EventKind for PlayerMove {
    const KIND: u32 = abi::events::event::PLAYER_MOVE;
    type Event<'a> = PlayerMoveEvent<'a>;
}

///  A player is about to be teleported (`PlayerTeleportEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerTeleport {}

impl EventKind for PlayerTeleport {
    const KIND: u32 = abi::events::event::PLAYER_TELEPORT;
    type Event<'a> = PlayerTeleportEvent<'a>;
}

///  A player uses its item on a block or in the air, hits a block or swings, or steps
///  on a pressure plate (`InteractEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerInteract {}

impl EventKind for PlayerInteract {
    const KIND: u32 = abi::events::event::PLAYER_INTERACT;
    type Event<'a> = InteractEvent<'a>;
}

///  A player uses its item on an entity (`InteractEntityEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerInteractEntity {}

impl EventKind for PlayerInteractEntity {
    const KIND: u32 = abi::events::event::PLAYER_INTERACT_ENTITY;
    type Event<'a> = InteractEntityEvent<'a>;
}

///  A player is about to attack an entity (`InteractEntityEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerAttackEntity {}

impl EventKind for PlayerAttackEntity {
    const KIND: u32 = abi::events::event::PLAYER_ATTACK_ENTITY;
    type Event<'a> = InteractEntityEvent<'a>;
}

///  A player drops an item (`PlayerItemEvent`); cancellable: the item stays.
#[derive(Debug)]
pub enum PlayerDropItem {}

impl EventKind for PlayerDropItem {
    const KIND: u32 = abi::events::event::PLAYER_DROP_ITEM;
    type Event<'a> = PlayerItemEvent<'a>;
}

///  A player starts or stops sneaking (`PlayerToggleEvent`).
#[derive(Debug)]
pub enum PlayerToggleSneak {}

impl EventKind for PlayerToggleSneak {
    const KIND: u32 = abi::events::event::PLAYER_TOGGLE_SNEAK;
    type Event<'a> = PlayerToggleEvent<'a>;
}

///  A player starts or stops sprinting (`PlayerToggleEvent`).
#[derive(Debug)]
pub enum PlayerToggleSprint {}

impl EventKind for PlayerToggleSprint {
    const KIND: u32 = abi::events::event::PLAYER_TOGGLE_SPRINT;
    type Event<'a> = PlayerToggleEvent<'a>;
}

///  A player starts or stops flying (`PlayerToggleEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerToggleFlight {}

impl EventKind for PlayerToggleFlight {
    const KIND: u32 = abi::events::event::PLAYER_TOGGLE_FLIGHT;
    type Event<'a> = PlayerToggleEvent<'a>;
}

///  A player selects another hotbar slot (`ItemHeldEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerItemHeld {}

impl EventKind for PlayerItemHeld {
    const KIND: u32 = abi::events::event::PLAYER_ITEM_HELD;
    type Event<'a> = ItemHeldEvent<'a>;
}

///  A player finishes eating or drinking (`PlayerItemEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerItemConsume {}

impl EventKind for PlayerItemConsume {
    const KIND: u32 = abi::events::event::PLAYER_ITEM_CONSUME;
    type Event<'a> = PlayerItemEvent<'a>;
}

///  A player is about to be kicked (`KickEvent`); cancellable (not for protocol
///  errors and shutdown).
#[derive(Debug)]
pub enum PlayerKick {}

impl EventKind for PlayerKick {
    const KIND: u32 = abi::events::event::PLAYER_KICK;
    type Event<'a> = KickEvent<'a>;
}

///  A player's statistic changes (`StatisticEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerStatistic {}

impl EventKind for PlayerStatistic {
    const KIND: u32 = abi::events::event::PLAYER_STATISTIC;
    type Event<'a> = StatisticEvent<'a>;
}

///  A player's client reports a resource pack status (`ResourcePackEvent`).
#[derive(Debug)]
pub enum PlayerResourcePack {}

impl EventKind for PlayerResourcePack {
    const KIND: u32 = abi::events::event::PLAYER_RESOURCE_PACK;
    type Event<'a> = ResourcePackEvent<'a>;
}

///  A player swaps the items of its hands (`SwapHandsEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerSwapHands {}

impl EventKind for PlayerSwapHands {
    const KIND: u32 = abi::events::event::PLAYER_SWAP_HANDS;
    type Event<'a> = SwapHandsEvent<'a>;
}

///  A player gains experience from an orb (`ExpChangeEvent`).
#[derive(Debug)]
pub enum PlayerExpChange {}

impl EventKind for PlayerExpChange {
    const KIND: u32 = abi::events::event::PLAYER_EXP_CHANGE;
    type Event<'a> = ExpChangeEvent<'a>;
}

///  A player is about to throw or shoot a projectile from an item it uses
///  (`LaunchProjectileEvent`); cancellable: the item stays.
#[derive(Debug)]
pub enum PlayerLaunchProjectile {}

impl EventKind for PlayerLaunchProjectile {
    const KIND: u32 = abi::events::event::PLAYER_LAUNCH_PROJECTILE;
    type Event<'a> = LaunchProjectileEvent<'a>;
}

///  A fishing rod action (`FishEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerFish {}

impl EventKind for PlayerFish {
    const KIND: u32 = abi::events::event::PLAYER_FISH;
    type Event<'a> = FishEvent<'a>;
}

///  A player is about to fall asleep (`PlayerBlockEvent`: the bed's head);
///  cancellable.
#[derive(Debug)]
pub enum PlayerBedEnter {}

impl EventKind for PlayerBedEnter {
    const KIND: u32 = abi::events::event::PLAYER_BED_ENTER;
    type Event<'a> = PlayerBlockEvent<'a>;
}

///  A player left its bed (`PlayerBlockEvent`).
#[derive(Debug)]
pub enum PlayerBedLeave {}

impl EventKind for PlayerBedLeave {
    const KIND: u32 = abi::events::event::PLAYER_BED_LEAVE;
    type Event<'a> = PlayerBlockEvent<'a>;
}

///  A bed or respawn anchor is about to become a player's respawn point
///  (`PlayerBlockEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerSpawnChange {}

impl EventKind for PlayerSpawnChange {
    const KIND: u32 = abi::events::event::PLAYER_SPAWN_CHANGE;
    type Event<'a> = PlayerBlockEvent<'a>;
}

///  A player died (`PlayerDeathEvent`); since 1.50
///  cancellable: it lives on and nothing of the death happens.
#[derive(Debug)]
pub enum PlayerDeath {}

impl EventKind for PlayerDeath {
    const KIND: u32 = abi::events::event::PLAYER_DEATH;
    type Event<'a> = PlayerDeathEvent<'a>;
}

///  A player respawned (`PlayerWorldEvent`).
#[derive(Debug)]
pub enum PlayerRespawn {}

impl EventKind for PlayerRespawn {
    const KIND: u32 = abi::events::event::PLAYER_RESPAWN;
    type Event<'a> = PlayerWorldEvent<'a>;
}

///  A player arrived in another world (`PlayerWorldEvent`).
#[derive(Debug)]
pub enum PlayerChangeWorld {}

impl EventKind for PlayerChangeWorld {
    const KIND: u32 = abi::events::event::PLAYER_CHANGE_WORLD;
    type Event<'a> = PlayerWorldEvent<'a>;
}

///  A player's game mode is about to change (`GameModeEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerGameModeChange {}

impl EventKind for PlayerGameModeChange {
    const KIND: u32 = abi::events::event::PLAYER_GAME_MODE_CHANGE;
    type Event<'a> = GameModeEvent<'a>;
}

///  A player completed an advancement (`AdvancementEvent`).
#[derive(Debug)]
pub enum PlayerAdvancementDone {}

impl EventKind for PlayerAdvancementDone {
    const KIND: u32 = abi::events::event::PLAYER_ADVANCEMENT_DONE;
    type Event<'a> = AdvancementEvent<'a>;
}

///  A player sent a message on a channel a plugin registered
///  (`PluginMessageEvent`).
#[derive(Debug)]
pub enum PlayerPluginMessage {}

impl EventKind for PlayerPluginMessage {
    const KIND: u32 = abi::events::event::PLAYER_PLUGIN_MESSAGE;
    type Event<'a> = PluginMessageEvent<'a>;
}

///  Since 1.1. A player clicked a dialog button or link with a custom action
///  (`CustomClickEvent`).
#[derive(Debug)]
pub enum PlayerCustomClick {}

impl EventKind for PlayerCustomClick {
    const KIND: u32 = abi::events::event::PLAYER_CUSTOM_CLICK;
    type Event<'a> = CustomClickEvent<'a>;
}

///  Since 1.44. A client is in its configuration: logged in, not in the world yet
///  (`PlayerConfigureEvent`, Paper's
///  `AsyncPlayerConnectionConfigureEvent`). Handlers offer resource packs it loads
///  before it sees the world. Runs on a thread of its own, not on an owner: handlers
///  may wait (a database, a lookup) up to 10 seconds in all, after which the player
///  joins without their packs; they touch no world, and the player is not online.
///  Not for Bedrock players, who cannot load Java packs.
#[derive(Debug)]
pub enum PlayerConfigure {}

impl EventKind for PlayerConfigure {
    const KIND: u32 = abi::events::event::PLAYER_CONFIGURE;
    type Event<'a> = PlayerConfigureEvent<'a>;
}

///  Since 1.7. A criterion of an advancement was revoked from a player
///  (`AdvancementCriterionEvent`).
#[derive(Debug)]
pub enum PlayerAdvancementCriterionRevoke {}

impl EventKind for PlayerAdvancementCriterionRevoke {
    const KIND: u32 = abi::events::event::PLAYER_ADVANCEMENT_CRITERION_REVOKE;
    type Event<'a> = AdvancementCriterionEvent<'a>;
}

///  Since 1.7. A done advancement was revoked from a player, after its last
///  criterion (`AdvancementEvent`).
#[derive(Debug)]
pub enum PlayerAdvancementRevoke {}

impl EventKind for PlayerAdvancementRevoke {
    const KIND: u32 = abi::events::event::PLAYER_ADVANCEMENT_REVOKE;
    type Event<'a> = AdvancementEvent<'a>;
}

///  Since 1.37. The tracker is about to show an entity to a player, before its spawn
///  goes out (`TrackEntityEvent`); cancellable: the
///  player is not sent the spawn, the tracker counts it as shown all the same.
#[derive(Debug)]
pub enum PlayerTrackEntity {}

impl EventKind for PlayerTrackEntity {
    const KIND: u32 = abi::events::event::PLAYER_TRACK_ENTITY;
    type Event<'a> = TrackEntityEvent<'a>;
}

///  Since 1.37. The tracker stopped showing an entity to a player: out of range, the
///  entity left its world (removed, unloaded) or the player its view
///  (`TrackEntityEvent`).
#[derive(Debug)]
pub enum PlayerUntrackEntity {}

impl EventKind for PlayerUntrackEntity {
    const KIND: u32 = abi::events::event::PLAYER_UNTRACK_ENTITY;
    type Event<'a> = TrackEntityEvent<'a>;
}

///  Since 1.39. A command block or command block minecart is about to run its command
///  (`BlockCommandEvent`); cancellable.
#[derive(Debug)]
pub enum BlockCommand {}

impl EventKind for BlockCommand {
    const KIND: u32 = abi::events::event::BLOCK_COMMAND;
    type Event<'a> = BlockCommandEvent<'a>;
}

///  Since 1.45. Where a player respawns is decided: after its death, or on its way out
///  of the End (`RespawnLocationEvent`). The
///  player is still where it died, nothing is sent and nobody sees it at the new place
///  yet; `PLAYER_RESPAWN` reports where it ended up.
#[derive(Debug)]
pub enum PlayerRespawnLocation {}

impl EventKind for PlayerRespawnLocation {
    const KIND: u32 = abi::events::event::PLAYER_RESPAWN_LOCATION;
    type Event<'a> = RespawnLocationEvent<'a>;
}

///  Since 1.3. A player's food level is about to change: eating, exhaustion, the
///  Saturation effect, cake (`FoodLevelEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerFoodLevelChange {}

impl EventKind for PlayerFoodLevelChange {
    const KIND: u32 = abi::events::event::PLAYER_FOOD_LEVEL_CHANGE;
    type Event<'a> = FoodLevelEvent<'a>;
}

///  Since 1.3. A player is about to empty or fill a bucket
///  (`BucketEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerBucket {}

impl EventKind for PlayerBucket {
    const KIND: u32 = abi::events::event::PLAYER_BUCKET;
    type Event<'a> = BucketEvent<'a>;
}

///  Since 1.3. A player's client reported another language
///  (`LocaleChangeEvent`).
#[derive(Debug)]
pub enum PlayerLocaleChange {}

impl EventKind for PlayerLocaleChange {
    const KIND: u32 = abi::events::event::PLAYER_LOCALE_CHANGE;
    type Event<'a> = LocaleChangeEvent<'a>;
}

///  Since 1.3. A player is about to pick up an arrow or trident from the ground
///  (`PickupArrowEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerPickupArrow {}

impl EventKind for PlayerPickupArrow {
    const KIND: u32 = abi::events::event::PLAYER_PICKUP_ARROW;
    type Event<'a> = PickupArrowEvent<'a>;
}

///  Since 1.3. An egg a player threw hit something and may hatch
///  (`EggThrowEvent`).
#[derive(Debug)]
pub enum PlayerEggThrow {}

impl EventKind for PlayerEggThrow {
    const KIND: u32 = abi::events::event::PLAYER_EGG_THROW;
    type Event<'a> = EggThrowEvent<'a>;
}

///  Since 1.3. A player clicked a recipe in the recipe book
///  (`RecipeBookClickEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerRecipeBookClick {}

impl EventKind for PlayerRecipeBookClick {
    const KIND: u32 = abi::events::event::PLAYER_RECIPE_BOOK_CLICK;
    type Event<'a> = RecipeBookClickEvent<'a>;
}

///  Since 1.3. A player is about to be granted a criterion of an advancement
///  (`AdvancementCriterionEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerAdvancementCriterion {}

impl EventKind for PlayerAdvancementCriterion {
    const KIND: u32 = abi::events::event::PLAYER_ADVANCEMENT_CRITERION;
    type Event<'a> = AdvancementCriterionEvent<'a>;
}

///  Since 1.3. A player's client sent its options: language, view distance, chat,
///  skin parts, main hand (`ClientOptionsEvent`).
#[derive(Debug)]
pub enum PlayerClientOptions {}

impl EventKind for PlayerClientOptions {
    const KIND: u32 = abi::events::event::PLAYER_CLIENT_OPTIONS;
    type Event<'a> = ClientOptionsEvent<'a>;
}

///  Since 1.3. A player's client loaded the world after joining or respawning, or the
///  server stopped waiting for it (`ClientLoadedEvent`).
#[derive(Debug)]
pub enum PlayerClientLoaded {}

impl EventKind for PlayerClientLoaded {
    const KIND: u32 = abi::events::event::PLAYER_CLIENT_LOADED;
    type Event<'a> = ClientLoadedEvent<'a>;
}

///  Since 1.3. A player pressed or released movement keys
///  (`InputEvent`).
#[derive(Debug)]
pub enum PlayerInput {}

impl EventKind for PlayerInput {
    const KIND: u32 = abi::events::event::PLAYER_INPUT;
    type Event<'a> = InputEvent<'a>;
}

///  Since 1.3. A player swings its arm (a left click)
///  (`ArmSwingEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerArmSwing {}

impl EventKind for PlayerArmSwing {
    const KIND: u32 = abi::events::event::PLAYER_ARM_SWING;
    type Event<'a> = ArmSwingEvent<'a>;
}

///  Since 1.3. A player attacked or used an entity id the server does not know
///  (`UnknownEntityEvent`).
#[derive(Debug)]
pub enum PlayerUseUnknownEntity {}

impl EventKind for PlayerUseUnknownEntity {
    const KIND: u32 = abi::events::event::PLAYER_USE_UNKNOWN_ENTITY;
    type Event<'a> = UnknownEntityEvent<'a>;
}

///  Since 1.3. A player opened, closed or filtered a recipe book
///  (`RecipeBookSettingsEvent`).
#[derive(Debug)]
pub enum PlayerRecipeBookSettings {}

impl EventKind for PlayerRecipeBookSettings {
    const KIND: u32 = abi::events::event::PLAYER_RECIPE_BOOK_SETTINGS;
    type Event<'a> = RecipeBookSettingsEvent<'a>;
}

///  Since 1.3. A player's connection closed after it joined
///  (`ConnectionCloseEvent`), after `PLAYER_LEAVE`.
#[derive(Debug)]
pub enum PlayerConnectionClose {}

impl EventKind for PlayerConnectionClose {
    const KIND: u32 = abi::events::event::PLAYER_CONNECTION_CLOSE;
    type Event<'a> = ConnectionCloseEvent<'a>;
}

///  Since 1.3. Where a joining player appears is decided
///  (`SpawnLocationEvent`); runs on the global owner.
#[derive(Debug)]
pub enum PlayerSpawnLocation {}

impl EventKind for PlayerSpawnLocation {
    const KIND: u32 = abi::events::event::PLAYER_SPAWN_LOCATION;
    type Event<'a> = SpawnLocationEvent<'a>;
}

///  Since 1.3. The console or RCON is about to run a command
///  (`ServerCommandEvent`); cancellable.
#[derive(Debug)]
pub enum ServerCommand {}

impl EventKind for ServerCommand {
    const KIND: u32 = abi::events::event::SERVER_COMMAND;
    type Event<'a> = ServerCommandEvent<'a>;
}

///  Since 1.3. A player or the console ran a command the server does not know
///  (`UnknownCommandEvent`).
#[derive(Debug)]
pub enum UnknownCommand {}

impl EventKind for UnknownCommand {
    const KIND: u32 = abi::events::event::UNKNOWN_COMMAND;
    type Event<'a> = UnknownCommandEvent<'a>;
}

///  Since 1.10. A player who authenticated is about to log in, before the server's
///  own checks (Bukkit's `AsyncPlayerPreLoginEvent`;
///  `LoginEvent`, `reason` `ALLOWED`). Runs on a login
///  thread, not on an owner: handlers may wait (a database, a lookup) and touch no
///  world. Cancellable: the player is refused with `message_out`, for good.
#[derive(Debug)]
pub enum PlayerPreLogin {}

impl EventKind for PlayerPreLogin {
    const KIND: u32 = abi::events::event::PLAYER_PRE_LOGIN;
    type Event<'a> = LoginEvent<'a>;
}

///  Since 1.13. A player's voice chat connection is up: the voice chat plugin
///  (`hybrid-voice`, Simple Voice Chat clients) authenticated it
///  (`VoiceEvent`; fired with `fire_voice`). Runs on the
///  voice thread, not on an owner: touch no world, keep it short.
#[derive(Debug)]
pub enum VoiceConnected {}

impl EventKind for VoiceConnected {
    const KIND: u32 = abi::events::event::VOICE_CONNECTED;
    type Event<'a> = VoiceEvent<'a>;
}

///  Since 1.13. A player's voice chat connection is gone: timeout, leave or quit
///  (`VoiceEvent`). Runs on the voice thread.
#[derive(Debug)]
pub enum VoiceDisconnected {}

impl EventKind for VoiceDisconnected {
    const KIND: u32 = abi::events::event::VOICE_DISCONNECTED;
    type Event<'a> = VoiceEvent<'a>;
}

///  Since 1.13. A player speaks into the voice chat, per audio frame (about 50 a
///  second) (`VoiceEvent`); cancellable: the frame
///  is dropped (muting). Runs on the voice thread; only fired while a handler is
///  subscribed.
#[derive(Debug)]
pub enum VoiceSpeak {}

impl EventKind for VoiceSpeak {
    const KIND: u32 = abi::events::event::VOICE_SPEAK;
    type Event<'a> = VoiceEvent<'a>;
}

///  An entity is about to take damage (`EntityDamageEvent`); cancellable.
#[derive(Debug)]
pub enum EntityDamage {}

impl EventKind for EntityDamage {
    const KIND: u32 = abi::events::event::ENTITY_DAMAGE;
    type Event<'a> = EntityDamageEvent<'a>;
}

///  A mob died (`EntityDeathEvent`).
#[derive(Debug)]
pub enum EntityDeath {}

impl EventKind for EntityDeath {
    const KIND: u32 = abi::events::event::ENTITY_DEATH;
    type Event<'a> = EntityDeathEvent<'a>;
}

///  An entity is about to be added to a world (`EntitySpawnEvent`); cancellable.
///  Not for players and entities loaded from disk.
#[derive(Debug)]
pub enum EntitySpawn {}

impl EventKind for EntitySpawn {
    const KIND: u32 = abi::events::event::ENTITY_SPAWN;
    type Event<'a> = EntitySpawnEvent<'a>;
}

///  An entity died and is about to drop its loot (`EntityDropsEvent`); players too,
///  before their inventory drops.
#[derive(Debug)]
pub enum EntityDrops {}

impl EventKind for EntityDrops {
    const KIND: u32 = abi::events::event::ENTITY_DROPS;
    type Event<'a> = EntityDropsEvent<'a>;
}

///  A mob is about to change its target (`EntityTargetEvent`); cancellable.
#[derive(Debug)]
pub enum EntityTarget {}

impl EventKind for EntityTarget {
    const KIND: u32 = abi::events::event::ENTITY_TARGET;
    type Event<'a> = EntityTargetEvent<'a>;
}

///  An explosion is about to happen (`ExplodeEvent`); cancellable.
#[derive(Debug)]
pub enum EntityExplode {}

impl EventKind for EntityExplode {
    const KIND: u32 = abi::events::event::ENTITY_EXPLODE;
    type Event<'a> = ExplodeEvent<'a>;
}

///  An entity picks up an item, arrow or trident (`PickupEvent`); cancellable.
#[derive(Debug)]
pub enum EntityPickupItem {}

impl EventKind for EntityPickupItem {
    const KIND: u32 = abi::events::event::ENTITY_PICKUP_ITEM;
    type Event<'a> = PickupEvent<'a>;
}

///  An animal is about to be tamed (`TameEvent`); cancellable.
#[derive(Debug)]
pub enum EntityTame {}

impl EventKind for EntityTame {
    const KIND: u32 = abi::events::event::ENTITY_TAME;
    type Event<'a> = TameEvent<'a>;
}

///  Two animals are about to make a child (`BreedEvent`); cancellable.
#[derive(Debug)]
pub enum EntityBreed {}

impl EventKind for EntityBreed {
    const KIND: u32 = abi::events::event::ENTITY_BREED;
    type Event<'a> = BreedEvent<'a>;
}

///  An entity is about to travel through a portal (`PortalEvent`); cancellable.
#[derive(Debug)]
pub enum EntityPortal {}

impl EventKind for EntityPortal {
    const KIND: u32 = abi::events::event::ENTITY_PORTAL;
    type Event<'a> = PortalEvent<'a>;
}

///  An entity is about to turn into another (`TransformEvent`); cancellable.
#[derive(Debug)]
pub enum EntityTransform {}

impl EventKind for EntityTransform {
    const KIND: u32 = abi::events::event::ENTITY_TRANSFORM;
    type Event<'a> = TransformEvent<'a>;
}

///  An entity is about to die of damage a death protection item saves from
///  (`EntityEvent`); cancellable: it dies. Since
///  1.15 also without such an item in a hand: then it arrives cancelled, and
///  uncancelled the entity lives on with one health point and nothing is used up.
#[derive(Debug)]
pub enum EntityResurrect {}

impl EventKind for EntityResurrect {
    const KIND: u32 = abi::events::event::ENTITY_RESURRECT;
    type Event<'a> = EntityEvent<'a>;
}

///  A player is about to dye a sheep (`SheepDyeEvent`); cancellable.
#[derive(Debug)]
pub enum SheepDyeWool {}

impl EventKind for SheepDyeWool {
    const KIND: u32 = abi::events::event::SHEEP_DYE_WOOL;
    type Event<'a> = SheepDyeEvent<'a>;
}

///  An entity is about to drop an item on its own, e.g. a chicken's egg, a sheep's
///  wool when shorn, a piglin's barter, an item frame's item
///  (`EntityDropItemEvent`); cancellable:
///  nothing drops. Since 1.32 for every such drop, with the item entity.
#[derive(Debug)]
pub enum EntityDropItem {}

impl EventKind for EntityDropItem {
    const KIND: u32 = abi::events::event::ENTITY_DROP_ITEM;
    type Event<'a> = EntityDropItemEvent<'a>;
}

///  A command is about to change an attribute (`AttributeChangeEvent`);
///  cancellable.
#[derive(Debug)]
pub enum EntityAttributeChange {}

impl EventKind for EntityAttributeChange {
    const KIND: u32 = abi::events::event::ENTITY_ATTRIBUTE_CHANGE;
    type Event<'a> = AttributeChangeEvent<'a>;
}

///  Since 1.7. An entity is inside a portal block (`PortalEvent`: `to` is the
///  portal block); cancellable: the portal ignores it.
#[derive(Debug)]
pub enum EntityPortalEnter {}

impl EventKind for EntityPortalEnter {
    const KIND: u32 = abi::events::event::ENTITY_PORTAL_ENTER;
    type Event<'a> = PortalEvent<'a>;
}

///  Since 1.7. An entity waited long enough in a nether portal and is about to look for
///  its destination (`PortalEvent`: only `to.world` is set; changeable);
///  cancellable: it stays.
#[derive(Debug)]
pub enum EntityPortalReady {}

impl EventKind for EntityPortalReady {
    const KIND: u32 = abi::events::event::ENTITY_PORTAL_READY;
    type Event<'a> = PortalEvent<'a>;
}

///  Since 1.7. An entity besides players is about to come out of a portal at its
///  destination (`PortalEvent`: `to` changeable in the destination world;
///  not cancellable).
#[derive(Debug)]
pub enum EntityPortalExit {}

impl EventKind for EntityPortalExit {
    const KIND: u32 = abi::events::event::ENTITY_PORTAL_EXIT;
    type Event<'a> = PortalEvent<'a>;
}

///  Since 1.8. The equipment of a living entity changed since its last tick
///  (`LivingEntity.detectEquipmentUpdates`; Paper's `EntityEquipmentChangedEvent`:
///  `EquipmentChangeEvent`); not
///  cancellable. Mobs compare with what they had when a plugin last saw them: one
///  that held equipment before the first handler was added reports it once as new.
#[derive(Debug)]
pub enum EquipmentChange {}

impl EventKind for EquipmentChange {
    const KIND: u32 = abi::events::event::EQUIPMENT_CHANGE;
    type Event<'a> = EquipmentChangeEvent<'a>;
}

///  Since 1.3. A living entity is about to regain health
///  (`RegainHealthEvent`); cancellable.
#[derive(Debug)]
pub enum EntityRegainHealth {}

impl EventKind for EntityRegainHealth {
    const KIND: u32 = abi::events::event::ENTITY_REGAIN_HEALTH;
    type Event<'a> = RegainHealthEvent<'a>;
}

///  Since 1.3. An entity is about to be set on fire
///  (`CombustEvent`); cancellable.
#[derive(Debug)]
pub enum EntityCombust {}

impl EventKind for EntityCombust {
    const KIND: u32 = abi::events::event::ENTITY_COMBUST;
    type Event<'a> = CombustEvent<'a>;
}

///  Since 1.3. An entity is about to shoot a bow or crossbow
///  (`ShootBowEvent`); cancellable.
#[derive(Debug)]
pub enum EntityShootBow {}

impl EventKind for EntityShootBow {
    const KIND: u32 = abi::events::event::ENTITY_SHOOT_BOW;
    type Event<'a> = ShootBowEvent<'a>;
}

///  Since 1.3. An entity is about to change a block (players only where Bukkit fires it
///  for them: melting powder snow, trampling farmland)
///  (`ChangeBlockEvent`); cancellable.
#[derive(Debug)]
pub enum EntityChangeBlock {}

impl EventKind for EntityChangeBlock {
    const KIND: u32 = abi::events::event::ENTITY_CHANGE_BLOCK;
    type Event<'a> = ChangeBlockEvent<'a>;
}

///  Since 1.4. A player is about to get exhaustion (`ExhaustionEvent`);
///  cancellable.
#[derive(Debug)]
pub enum EntityExhaustion {}

impl EventKind for EntityExhaustion {
    const KIND: u32 = abi::events::event::ENTITY_EXHAUSTION;
    type Event<'a> = ExhaustionEvent<'a>;
}

///  Since 1.4. An item of an entity is about to lose durability
///  (`ItemDamageEvent`); cancellable.
#[derive(Debug)]
pub enum ItemDamage {}

impl EventKind for ItemDamage {
    const KIND: u32 = abi::events::event::ITEM_DAMAGE;
    type Event<'a> = ItemDamageEvent<'a>;
}

///  Since 1.4. An item of an entity broke (`EntityItemEvent`).
#[derive(Debug)]
pub enum ItemBreak {}

impl EventKind for ItemBreak {
    const KIND: u32 = abi::events::event::ITEM_BREAK;
    type Event<'a> = EntityItemEvent<'a>;
}

///  Since 1.4. An experience orb is about to mend an item of a player
///  (`ItemMendEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerItemMend {}

impl EventKind for PlayerItemMend {
    const KIND: u32 = abi::events::event::PLAYER_ITEM_MEND;
    type Event<'a> = ItemMendEvent<'a>;
}

///  Since 1.4. A player's experience level changed (`LevelChangeEvent`).
#[derive(Debug)]
pub enum PlayerLevelChange {}

impl EventKind for PlayerLevelChange {
    const KIND: u32 = abi::events::event::PLAYER_LEVEL_CHANGE;
    type Event<'a> = LevelChangeEvent<'a>;
}

///  Since 1.4. An entity is about to start or stop gliding, swimming or sitting
///  (`EntityToggleEvent`); cancellable.
#[derive(Debug)]
pub enum EntityToggle {}

impl EventKind for EntityToggle {
    const KIND: u32 = abi::events::event::ENTITY_TOGGLE;
    type Event<'a> = EntityToggleEvent<'a>;
}

///  Since 1.4. An item entity is about to despawn of age (`EntityEvent`);
///  cancellable: its age starts again.
#[derive(Debug)]
pub enum ItemDespawn {}

impl EventKind for ItemDespawn {
    const KIND: u32 = abi::events::event::ITEM_DESPAWN;
    type Event<'a> = EntityEvent<'a>;
}

///  Since 1.4. An item or experience orb is about to merge into another
///  (`MergeEvent`); cancellable.
#[derive(Debug)]
pub enum EntityMerge {}

impl EventKind for EntityMerge {
    const KIND: u32 = abi::events::event::ENTITY_MERGE;
    type Event<'a> = MergeEvent<'a>;
}

///  Since 1.4. A mob is about to be made by natural spawning or a spawner
///  (`PreSpawnEvent`); cancellable.
#[derive(Debug)]
pub enum PreCreatureSpawn {}

impl EventKind for PreCreatureSpawn {
    const KIND: u32 = abi::events::event::PRE_CREATURE_SPAWN;
    type Event<'a> = PreSpawnEvent<'a>;
}

///  Since 1.4. A status effect of a living entity is about to be added, changed or
///  removed (`PotionEffectEvent`); cancellable.
#[derive(Debug)]
pub enum EntityPotionEffect {}

impl EventKind for EntityPotionEffect {
    const KIND: u32 = abi::events::event::ENTITY_POTION_EFFECT;
    type Event<'a> = PotionEffectEvent<'a>;
}

///  Since 1.4. An entity's smaller action (`ActionEvent`):
///  teleports, explosions, leads, shearing, knockback, air and more; cancellable where
///  its `gameplay_action` says so.
#[derive(Debug)]
pub enum GameplayAction {}

impl EventKind for GameplayAction {
    const KIND: u32 = abi::events::event::GAMEPLAY_ACTION;
    type Event<'a> = ActionEvent<'a>;
}

///  Since 1.4. The air of an entity is about to change
///  (`ActionEvent` with
///  `gameplay_action::AIR_CHANGE`);
///  cancellable. Its own kind: it comes every tick while an entity is under water.
#[derive(Debug)]
pub enum EntityAirChange {}

impl EventKind for EntityAirChange {
    const KIND: u32 = abi::events::event::ENTITY_AIR_CHANGE;
    type Event<'a> = ActionEvent<'a>;
}

///  Since 1.4. An entity was added to or removed from a world
///  (`ActionEvent` with
///  `gameplay_action::ADD_TO_WORLD`
///  or `gameplay_action::REMOVE_FROM_WORLD`).
///  Its own kind: it comes for every entity of a chunk that loads or unloads.
#[derive(Debug)]
pub enum EntityWorldChange {}

impl EventKind for EntityWorldChange {
    const KIND: u32 = abi::events::event::ENTITY_WORLD_CHANGE;
    type Event<'a> = ActionEvent<'a>;
}

///  Since 1.16. A player's client ended a tick (`client_tick_end`)
///  (`ActionEvent` with
///  `gameplay_action::CLIENT_TICK_END`).
///  Its own kind: it comes every tick of every player.
#[derive(Debug)]
pub enum ClientTickEnd {}

impl EventKind for ClientTickEnd {
    const KIND: u32 = abi::events::event::CLIENT_TICK_END;
    type Event<'a> = ActionEvent<'a>;
}

///  Since 1.16. A mob moved or turned in its tick
///  (`ActionEvent` with
///  `gameplay_action::ENTITY_MOVE`);
///  cancellable. Its own kind: it comes every tick of every moving mob.
#[derive(Debug)]
pub enum EntityMove {}

impl EventKind for EntityMove {
    const KIND: u32 = abi::events::event::ENTITY_MOVE;
    type Event<'a> = ActionEvent<'a>;
}

///  Since 1.16. A chunk was sent to a player or forgotten by it
///  (`ActionEvent` with
///  `gameplay_action::PLAYER_CHUNK_LOAD`
///  or `gameplay_action::PLAYER_CHUNK_UNLOAD`).
///  Its own kind: it comes for every chunk of a view.
#[derive(Debug)]
pub enum PlayerChunkSend {}

impl EventKind for PlayerChunkSend {
    const KIND: u32 = abi::events::event::PLAYER_CHUNK_SEND;
    type Event<'a> = ActionEvent<'a>;
}

///  Since 1.16. Two entities are about to push each other
///  (`ActionEvent` with
///  `gameplay_action::ENTITY_COLLIDE`);
///  cancellable. Its own kind: it comes every tick for every crowded mob.
#[derive(Debug)]
pub enum EntityCollide {}

impl EventKind for EntityCollide {
    const KIND: u32 = abi::events::event::ENTITY_COLLIDE;
    type Event<'a> = ActionEvent<'a>;
}

///  Since 1.16. A status effect is about to apply its tick
///  (`ActionEvent` with
///  `gameplay_action::EFFECT_TICK`);
///  cancellable. Its own kind: some effects apply every tick.
#[derive(Debug)]
pub enum EntityEffectTick {}

impl EventKind for EntityEffectTick {
    const KIND: u32 = abi::events::event::ENTITY_EFFECT_TICK;
    type Event<'a> = ActionEvent<'a>;
}

///  Since 1.16. A mob is about to jump
///  (`ActionEvent` with
///  `gameplay_action::ENTITY_JUMP`);
///  cancellable. Its own kind: mobs in water jump every few ticks.
#[derive(Debug)]
pub enum EntityJump {}

impl EventKind for EntityJump {
    const KIND: u32 = abi::events::event::ENTITY_JUMP;
    type Event<'a> = ActionEvent<'a>;
}

///  Since 1.16. A mob is about to search a path
///  (`ActionEvent` with
///  `gameplay_action::ENTITY_PATHFIND`);
///  cancellable. Its own kind: mobs search paths all the time.
#[derive(Debug)]
pub enum EntityPathfind {}

impl EventKind for EntityPathfind {
    const KIND: u32 = abi::events::event::ENTITY_PATHFIND;
    type Event<'a> = ActionEvent<'a>;
}

///  Since 1.22. An enderman checks whether a player stares at it
///  (`ActionEvent` with
///  `gameplay_action::ENDERMAN_ATTACK_PLAYER`);
///  cancellable. Its own kind: endermen check the players around them often.
#[derive(Debug)]
pub enum EndermanAttackPlayer {}

impl EventKind for EndermanAttackPlayer {
    const KIND: u32 = abi::events::event::ENDERMAN_ATTACK_PLAYER;
    type Event<'a> = ActionEvent<'a>;
}

///  Since 1.22. A block is about to act on an entity inside it
///  (`ActionEvent` with
///  `gameplay_action::INSIDE_BLOCK`);
///  cancellable. Its own kind: it comes every tick an entity stays inside.
#[derive(Debug)]
pub enum EntityInsideBlock {}

impl EventKind for EntityInsideBlock {
    const KIND: u32 = abi::events::event::ENTITY_INSIDE_BLOCK;
    type Event<'a> = ActionEvent<'a>;
}

///  Since 1.23. A slime, magma cube or sulfur cube is about to swim, go for its
///  target, wander or change direction
///  (`ActionEvent` with
///  `gameplay_action::SLIME_SWIM` to
///  `gameplay_action::SLIME_CHANGE_DIRECTION`);
///  cancellable. Its own kind: it comes every tick for every cube.
#[derive(Debug)]
pub enum SlimePathfind {}

impl EventKind for SlimePathfind {
    const KIND: u32 = abi::events::event::SLIME_PATHFIND;
    type Event<'a> = ActionEvent<'a>;
}

///  Since 1.23. Natural spawning is about to pick the chunks around a player
///  (`ActionEvent` with
///  `gameplay_action::PLAYER_NATURAL_SPAWN`);
///  cancellable. Its own kind: it comes every tick for every player while mobs spawn.
#[derive(Debug)]
pub enum PlayerNaturalSpawn {}

impl EventKind for PlayerNaturalSpawn {
    const KIND: u32 = abi::events::event::PLAYER_NATURAL_SPAWN;
    type Event<'a> = ActionEvent<'a>;
}

///  Since 1.50. A mob or armor stand is about to die
///  (`EntityDyingEvent`); cancellable: it lives on,
///  keeps what it carries and neither `ENTITY_DEATH` nor `ENTITY_DROPS` follows.
#[derive(Debug)]
pub enum EntityDying {}

impl EventKind for EntityDying {
    const KIND: u32 = abi::events::event::ENTITY_DYING;
    type Event<'a> = EntityDyingEvent<'a>;
}

///  Since 1.52. A player or mob drew its crossbow fully and is about to load it
///  (`LoadCrossbowEvent`); cancellable: it stays
///  empty and nothing is used up. Asked again every tick while it stays drawn.
#[derive(Debug)]
pub enum EntityLoadCrossbow {}

impl EventKind for EntityLoadCrossbow {
    const KIND: u32 = abi::events::event::ENTITY_LOAD_CROSSBOW;
    type Event<'a> = LoadCrossbowEvent<'a>;
}

///  A projectile is launched (`ProjectileLaunchEvent`); cancellable: it is removed.
#[derive(Debug)]
pub enum ProjectileLaunch {}

impl EventKind for ProjectileLaunch {
    const KIND: u32 = abi::events::event::PROJECTILE_LAUNCH;
    type Event<'a> = ProjectileLaunchEvent<'a>;
}

///  A projectile hits something (`ProjectileHitEvent`); cancellable.
#[derive(Debug)]
pub enum ProjectileHit {}

impl EventKind for ProjectileHit {
    const KIND: u32 = abi::events::event::PROJECTILE_HIT;
    type Event<'a> = ProjectileHitEvent<'a>;
}

///  Since 1.3. A splash potion is about to apply its effects
///  (`PotionSplashEvent`); cancellable.
#[derive(Debug)]
pub enum PotionSplash {}

impl EventKind for PotionSplash {
    const KIND: u32 = abi::events::event::POTION_SPLASH;
    type Event<'a> = PotionSplashEvent<'a>;
}

///  Since 1.31. An area effect cloud is about to apply its effects to the living
///  entities in reach (`PotionSplashEvent`:
///  `potion` is the cloud, `shooter` its owner, every intensity 1; an intensity set
///  to 0 leaves the entity out); cancellable: no entity is affected this time.
#[derive(Debug)]
pub enum AreaEffectCloudApply {}

impl EventKind for AreaEffectCloudApply {
    const KIND: u32 = abi::events::event::AREA_EFFECT_CLOUD_APPLY;
    type Event<'a> = PotionSplashEvent<'a>;
}

///  Since 1.30. A player's client asks for suggestions of what it typed
///  (`TabCompleteEvent`), after the server's
///  command tree answered; cancellable. Runs on no owner, off the tick.
#[derive(Debug)]
pub enum TabComplete {}

impl EventKind for TabComplete {
    const KIND: u32 = abi::events::event::TAB_COMPLETE;
    type Event<'a> = TabCompleteEvent<'a>;
}

///  Since 1.30. A player edits or signs a book
///  (`EditBookEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerEditBook {}

impl EventKind for PlayerEditBook {
    const KIND: u32 = abi::events::event::PLAYER_EDIT_BOOK;
    type Event<'a> = EditBookEvent<'a>;
}

///  Since 1.30. A player harvests a block without breaking it (sweet berries, glow
///  berries) (`HarvestBlockEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerHarvestBlock {}

impl EventKind for PlayerHarvestBlock {
    const KIND: u32 = abi::events::event::PLAYER_HARVEST_BLOCK;
    type Event<'a> = HarvestBlockEvent<'a>;
}

///  Since 1.30. A player puts an item into an item frame, takes it out or turns it
///  (`ItemFrameChangeEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerItemFrameChange {}

impl EventKind for PlayerItemFrameChange {
    const KIND: u32 = abi::events::event::PLAYER_ITEM_FRAME_CHANGE;
    type Event<'a> = ItemFrameChangeEvent<'a>;
}

///  Since 1.30. A player's client answered a cookie request of `client.request_cookie`
///  (`CookieEvent`). Runs on the global owner.
#[derive(Debug)]
pub enum CookieResponse {}

impl EventKind for CookieResponse {
    const KIND: u32 = abi::events::event::COOKIE_RESPONSE;
    type Event<'a> = CookieEvent<'a>;
}

///  Since 1.30. A permission of a player changed through `commands.grant`,
///  `commands.revoke` or a grant that ran out
///  (`PermissionsEvent`); the player got its
///  command tree again. Runs on the global owner.
#[derive(Debug)]
pub enum PermissionsChanged {}

impl EventKind for PermissionsChanged {
    const KIND: u32 = abi::events::event::PERMISSIONS_CHANGED;
    type Event<'a> = PermissionsEvent<'a>;
}

///  Since 1.32. A player picks a block (middle click)
///  (`PickItemEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerPickBlock {}

impl EventKind for PlayerPickBlock {
    const KIND: u32 = abi::events::event::PLAYER_PICK_BLOCK;
    type Event<'a> = PickItemEvent<'a>;
}

///  Since 1.32. A player picks an entity (middle click)
///  (`PickItemEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerPickEntity {}

impl EventKind for PlayerPickEntity {
    const KIND: u32 = abi::events::event::PLAYER_PICK_ENTITY;
    type Event<'a> = PickItemEvent<'a>;
}
