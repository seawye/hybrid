//! Event kinds, subscription records and plugin events.

use crate::prelude::*;

decl! {
    types {
        /// An event handler; `event` points to the record of the event's kind.
        pub type EventFn =
            unsafe extern "C" fn(user: *mut c_void, ctx: Ctx, event: *mut EventHeader) -> Status;
    }
    consts {
        /// Event kinds ([`EventHeader::kind`]) with their records.
        pub mod event: u32 {
            /// A player joined, after the join message ([`PlayerJoinEvent`](crate::events::PlayerJoinEvent)).
            PLAYER_JOIN = 0x101,
            /// A player left ([`PlayerJoinEvent`](crate::events::PlayerJoinEvent)).
            PLAYER_LEAVE = 0x102,
            /// A player logs in, after the server's own checks (bans, whitelist, player limit),
            /// before configuration ([`LoginEvent`](crate::events::LoginEvent)); runs on the global owner. Cancelled means
            /// refused: handlers may refuse with a message or let a refused player in.
            PLAYER_LOGIN = 0x103,
            /// A player sends a chat message ([`PlayerTextEvent`](crate::events::PlayerTextEvent)); cancellable.
            PLAYER_CHAT = 0x104,
            /// A player runs a command ([`PlayerTextEvent`](crate::events::PlayerTextEvent), without `/`); cancellable.
            PLAYER_COMMAND = 0x105,
            /// The players of a world that moved this tick ([`PlayersMovedEvent`](crate::events::PlayersMovedEvent)); batched.
            PLAYERS_MOVED = 0x106,
            /// A player moved or turned ([`PlayerMoveEvent`](crate::events::PlayerMoveEvent)), per movement packet; cancellable:
            /// the player is set back. Read-only context.
            PLAYER_MOVE = 0x107,
            /// A player is about to be teleported ([`PlayerTeleportEvent`](crate::events::PlayerTeleportEvent)); cancellable.
            PLAYER_TELEPORT = 0x108,
            /// A player uses its item on a block or in the air, hits a block or swings, or steps
            /// on a pressure plate ([`InteractEvent`](crate::events::InteractEvent)); cancellable.
            PLAYER_INTERACT = 0x109,
            /// A player uses its item on an entity ([`InteractEntityEvent`](crate::events::InteractEntityEvent)); cancellable.
            PLAYER_INTERACT_ENTITY = 0x10A,
            /// A player is about to attack an entity ([`InteractEntityEvent`](crate::events::InteractEntityEvent)); cancellable.
            PLAYER_ATTACK_ENTITY = 0x10B,
            /// A player drops an item ([`PlayerItemEvent`](crate::events::PlayerItemEvent)); cancellable: the item stays.
            PLAYER_DROP_ITEM = 0x10C,
            /// A player starts or stops sneaking ([`PlayerToggleEvent`](crate::events::PlayerToggleEvent)).
            PLAYER_TOGGLE_SNEAK = 0x10D,
            /// A player starts or stops sprinting ([`PlayerToggleEvent`](crate::events::PlayerToggleEvent)).
            PLAYER_TOGGLE_SPRINT = 0x10E,
            /// A player starts or stops flying ([`PlayerToggleEvent`](crate::events::PlayerToggleEvent)); cancellable.
            PLAYER_TOGGLE_FLIGHT = 0x10F,
            /// A player selects another hotbar slot ([`ItemHeldEvent`](crate::events::ItemHeldEvent)); cancellable.
            PLAYER_ITEM_HELD = 0x110,
            /// A player finishes eating or drinking ([`PlayerItemEvent`](crate::events::PlayerItemEvent)); cancellable.
            PLAYER_ITEM_CONSUME = 0x111,
            /// A player is about to be kicked ([`KickEvent`](crate::events::KickEvent)); cancellable (not for protocol
            /// errors and shutdown).
            PLAYER_KICK = 0x112,
            /// A player's statistic changes ([`StatisticEvent`](crate::events::StatisticEvent)); cancellable.
            PLAYER_STATISTIC = 0x113,
            /// A player's client reports a resource pack status ([`ResourcePackEvent`](crate::events::ResourcePackEvent)).
            PLAYER_RESOURCE_PACK = 0x114,
            /// A player swaps the items of its hands ([`SwapHandsEvent`](crate::events::SwapHandsEvent)); cancellable.
            PLAYER_SWAP_HANDS = 0x115,
            /// A player gains experience from an orb ([`ExpChangeEvent`](crate::events::ExpChangeEvent)).
            PLAYER_EXP_CHANGE = 0x116,
            /// A player is about to throw or shoot a projectile from an item it uses
            /// ([`LaunchProjectileEvent`](crate::events::LaunchProjectileEvent)); cancellable: the item stays.
            PLAYER_LAUNCH_PROJECTILE = 0x117,
            /// A fishing rod action ([`FishEvent`](crate::events::FishEvent)); cancellable.
            PLAYER_FISH = 0x118,
            /// A player is about to fall asleep ([`PlayerBlockEvent`](crate::events::PlayerBlockEvent): the bed's head);
            /// cancellable.
            PLAYER_BED_ENTER = 0x119,
            /// A player left its bed ([`PlayerBlockEvent`](crate::events::PlayerBlockEvent)).
            PLAYER_BED_LEAVE = 0x11A,
            /// A bed or respawn anchor is about to become a player's respawn point
            /// ([`PlayerBlockEvent`](crate::events::PlayerBlockEvent)); cancellable.
            PLAYER_SPAWN_CHANGE = 0x11B,
            /// A player died ([`PlayerDeathEvent`](crate::events::PlayerDeathEvent)); since 1.50
            /// cancellable: it lives on and nothing of the death happens.
            PLAYER_DEATH = 0x11C,
            /// A player respawned ([`PlayerWorldEvent`](crate::events::PlayerWorldEvent)).
            PLAYER_RESPAWN = 0x11D,
            /// A player arrived in another world ([`PlayerWorldEvent`](crate::events::PlayerWorldEvent)).
            PLAYER_CHANGE_WORLD = 0x11E,
            /// A player's game mode is about to change ([`GameModeEvent`](crate::events::GameModeEvent)); cancellable.
            PLAYER_GAME_MODE_CHANGE = 0x11F,
            /// A player completed an advancement ([`AdvancementEvent`](crate::events::AdvancementEvent)).
            PLAYER_ADVANCEMENT_DONE = 0x120,
            /// A player sent a message on a channel a plugin registered
            /// ([`PluginMessageEvent`](crate::events::PluginMessageEvent)).
            PLAYER_PLUGIN_MESSAGE = 0x121,
            /// Since 1.1. A player clicked a dialog button or link with a custom action
            /// ([`CustomClickEvent`](crate::events::CustomClickEvent)).
            PLAYER_CUSTOM_CLICK = 0x122,
            /// Since 1.44. A client is in its configuration: logged in, not in the world yet
            /// ([`PlayerConfigureEvent`](crate::events::PlayerConfigureEvent), Paper's
            /// `AsyncPlayerConnectionConfigureEvent`). Handlers offer resource packs it loads
            /// before it sees the world. Runs on a thread of its own, not on an owner: handlers
            /// may wait (a database, a lookup) up to 10 seconds in all, after which the player
            /// joins without their packs; they touch no world, and the player is not online.
            /// Not for Bedrock players, who cannot load Java packs.
            PLAYER_CONFIGURE = 0x140,
            /// Since 1.7. A criterion of an advancement was revoked from a player
            /// ([`AdvancementCriterionEvent`](crate::events::AdvancementCriterionEvent)).
            PLAYER_ADVANCEMENT_CRITERION_REVOKE = 0x141,
            /// Since 1.7. A done advancement was revoked from a player, after its last
            /// criterion ([`AdvancementEvent`](crate::events::AdvancementEvent)).
            PLAYER_ADVANCEMENT_REVOKE = 0x142,
            /// Since 1.37. The tracker is about to show an entity to a player, before its spawn
            /// goes out ([`TrackEntityEvent`](crate::events::TrackEntityEvent)); cancellable: the
            /// player is not sent the spawn, the tracker counts it as shown all the same.
            PLAYER_TRACK_ENTITY = 0x143,
            /// Since 1.37. The tracker stopped showing an entity to a player: out of range, the
            /// entity left its world (removed, unloaded) or the player its view
            /// ([`TrackEntityEvent`](crate::events::TrackEntityEvent)).
            PLAYER_UNTRACK_ENTITY = 0x144,
            /// Since 1.39. A command block or command block minecart is about to run its command
            /// ([`BlockCommandEvent`](crate::events::BlockCommandEvent)); cancellable.
            BLOCK_COMMAND = 0x145,
            /// Since 1.45. Where a player respawns is decided: after its death, or on its way out
            /// of the End ([`RespawnLocationEvent`](crate::events::RespawnLocationEvent)). The
            /// player is still where it died, nothing is sent and nobody sees it at the new place
            /// yet; `PLAYER_RESPAWN` reports where it ended up.
            PLAYER_RESPAWN_LOCATION = 0x146,
            /// Since 1.3. A player's food level is about to change: eating, exhaustion, the
            /// Saturation effect, cake ([`FoodLevelEvent`](crate::events::FoodLevelEvent)); cancellable.
            PLAYER_FOOD_LEVEL_CHANGE = 0x123,
            /// Since 1.3. A player is about to empty or fill a bucket
            /// ([`BucketEvent`](crate::events::BucketEvent)); cancellable.
            PLAYER_BUCKET = 0x124,
            /// Since 1.3. A player's client reported another language
            /// ([`LocaleChangeEvent`](crate::events::LocaleChangeEvent)).
            PLAYER_LOCALE_CHANGE = 0x125,
            /// Since 1.3. A player is about to pick up an arrow or trident from the ground
            /// ([`PickupArrowEvent`](crate::events::PickupArrowEvent)); cancellable.
            PLAYER_PICKUP_ARROW = 0x126,
            /// Since 1.3. An egg a player threw hit something and may hatch
            /// ([`EggThrowEvent`](crate::events::EggThrowEvent)).
            PLAYER_EGG_THROW = 0x127,
            /// Since 1.3. A player clicked a recipe in the recipe book
            /// ([`RecipeBookClickEvent`](crate::events::RecipeBookClickEvent)); cancellable.
            PLAYER_RECIPE_BOOK_CLICK = 0x128,
            /// Since 1.3. A player is about to be granted a criterion of an advancement
            /// ([`AdvancementCriterionEvent`](crate::events::AdvancementCriterionEvent)); cancellable.
            PLAYER_ADVANCEMENT_CRITERION = 0x129,
            /// Since 1.3. A player's client sent its options: language, view distance, chat,
            /// skin parts, main hand ([`ClientOptionsEvent`](crate::events::ClientOptionsEvent)).
            PLAYER_CLIENT_OPTIONS = 0x12A,
            /// Since 1.3. A player's client loaded the world after joining or respawning, or the
            /// server stopped waiting for it ([`ClientLoadedEvent`](crate::events::ClientLoadedEvent)).
            PLAYER_CLIENT_LOADED = 0x12B,
            /// Since 1.3. A player pressed or released movement keys
            /// ([`InputEvent`](crate::events::InputEvent)).
            PLAYER_INPUT = 0x12C,
            /// Since 1.3. A player swings its arm (a left click)
            /// ([`ArmSwingEvent`](crate::events::ArmSwingEvent)); cancellable.
            PLAYER_ARM_SWING = 0x12D,
            /// Since 1.3. A player attacked or used an entity id the server does not know
            /// ([`UnknownEntityEvent`](crate::events::UnknownEntityEvent)).
            PLAYER_USE_UNKNOWN_ENTITY = 0x12E,
            /// Since 1.3. A player opened, closed or filtered a recipe book
            /// ([`RecipeBookSettingsEvent`](crate::events::RecipeBookSettingsEvent)).
            PLAYER_RECIPE_BOOK_SETTINGS = 0x12F,
            /// Since 1.3. A player's connection closed after it joined
            /// ([`ConnectionCloseEvent`](crate::events::ConnectionCloseEvent)), after `PLAYER_LEAVE`.
            PLAYER_CONNECTION_CLOSE = 0x130,
            /// Since 1.3. Where a joining player appears is decided
            /// ([`SpawnLocationEvent`](crate::events::SpawnLocationEvent)); runs on the global owner.
            PLAYER_SPAWN_LOCATION = 0x131,
            /// Since 1.3. The console or RCON is about to run a command
            /// ([`ServerCommandEvent`](crate::events::ServerCommandEvent)); cancellable.
            SERVER_COMMAND = 0x132,
            /// Since 1.3. A player or the console ran a command the server does not know
            /// ([`UnknownCommandEvent`](crate::events::UnknownCommandEvent)).
            UNKNOWN_COMMAND = 0x133,
            /// Since 1.10. A player who authenticated is about to log in, before the server's
            /// own checks (Bukkit's `AsyncPlayerPreLoginEvent`;
            /// [`LoginEvent`](crate::events::LoginEvent), `reason` `ALLOWED`). Runs on a login
            /// thread, not on an owner: handlers may wait (a database, a lookup) and touch no
            /// world. Cancellable: the player is refused with `message_out`, for good.
            PLAYER_PRE_LOGIN = 0x134,
            /// Since 1.13. A player's voice chat connection is up: the voice chat plugin
            /// (`hybrid-voice`, Simple Voice Chat clients) authenticated it
            /// ([`VoiceEvent`](crate::events::VoiceEvent); fired with `fire_voice`). Runs on the
            /// voice thread, not on an owner: touch no world, keep it short.
            VOICE_CONNECTED = 0x135,
            /// Since 1.13. A player's voice chat connection is gone: timeout, leave or quit
            /// ([`VoiceEvent`](crate::events::VoiceEvent)). Runs on the voice thread.
            VOICE_DISCONNECTED = 0x136,
            /// Since 1.13. A player speaks into the voice chat, per audio frame (about 50 a
            /// second) ([`VoiceEvent`](crate::events::VoiceEvent)); cancellable: the frame
            /// is dropped (muting). Runs on the voice thread; only fired while a handler is
            /// subscribed.
            VOICE_SPEAK = 0x137,
            /// An entity is about to take damage ([`EntityDamageEvent`](crate::events::EntityDamageEvent)); cancellable.
            ENTITY_DAMAGE = 0x201,
            /// A mob died ([`EntityDeathEvent`](crate::events::EntityDeathEvent)).
            ENTITY_DEATH = 0x202,
            /// An entity is about to be added to a world ([`EntitySpawnEvent`](crate::events::EntitySpawnEvent)); cancellable.
            /// Not for players and entities loaded from disk.
            ENTITY_SPAWN = 0x203,
            /// An entity died and is about to drop its loot ([`EntityDropsEvent`](crate::events::EntityDropsEvent)); players too,
            /// before their inventory drops.
            ENTITY_DROPS = 0x204,
            /// A mob is about to change its target ([`EntityTargetEvent`](crate::events::EntityTargetEvent)); cancellable.
            ENTITY_TARGET = 0x205,
            /// An explosion is about to happen ([`ExplodeEvent`](crate::events::ExplodeEvent)); cancellable.
            ENTITY_EXPLODE = 0x206,
            /// An entity picks up an item, arrow or trident ([`PickupEvent`](crate::events::PickupEvent)); cancellable.
            ENTITY_PICKUP_ITEM = 0x207,
            /// An animal is about to be tamed ([`TameEvent`](crate::events::TameEvent)); cancellable.
            ENTITY_TAME = 0x208,
            /// Two animals are about to make a child ([`BreedEvent`](crate::events::BreedEvent)); cancellable.
            ENTITY_BREED = 0x209,
            /// An entity is about to travel through a portal ([`PortalEvent`](crate::events::PortalEvent)); cancellable.
            ENTITY_PORTAL = 0x20A,
            /// An entity is about to turn into another ([`TransformEvent`](crate::events::TransformEvent)); cancellable.
            ENTITY_TRANSFORM = 0x20B,
            /// An entity is about to die of damage a death protection item saves from
            /// ([`EntityEvent`](crate::events::EntityEvent)); cancellable: it dies. Since
            /// 1.15 also without such an item in a hand: then it arrives cancelled, and
            /// uncancelled the entity lives on with one health point and nothing is used up.
            ENTITY_RESURRECT = 0x20C,
            /// A player is about to dye a sheep ([`SheepDyeEvent`](crate::events::SheepDyeEvent)); cancellable.
            SHEEP_DYE_WOOL = 0x20D,
            /// An entity is about to drop an item on its own, e.g. a chicken's egg, a sheep's
            /// wool when shorn, a piglin's barter, an item frame's item
            /// ([`EntityDropItemEvent`](crate::events::EntityDropItemEvent)); cancellable:
            /// nothing drops. Since 1.32 for every such drop, with the item entity.
            ENTITY_DROP_ITEM = 0x20E,
            /// A command is about to change an attribute ([`AttributeChangeEvent`](crate::events::AttributeChangeEvent));
            /// cancellable.
            ENTITY_ATTRIBUTE_CHANGE = 0x20F,
            /// Since 1.7. An entity is inside a portal block ([`PortalEvent`](crate::events::PortalEvent): `to` is the
            /// portal block); cancellable: the portal ignores it.
            ENTITY_PORTAL_ENTER = 0x240,
            /// Since 1.7. An entity waited long enough in a nether portal and is about to look for
            /// its destination ([`PortalEvent`](crate::events::PortalEvent): only `to.world` is set; changeable);
            /// cancellable: it stays.
            ENTITY_PORTAL_READY = 0x241,
            /// Since 1.7. An entity besides players is about to come out of a portal at its
            /// destination ([`PortalEvent`](crate::events::PortalEvent): `to` changeable in the destination world;
            /// not cancellable).
            ENTITY_PORTAL_EXIT = 0x242,
            /// Since 1.8. The equipment of a living entity changed since its last tick
            /// (`LivingEntity.detectEquipmentUpdates`; Paper's `EntityEquipmentChangedEvent`:
            /// [`EquipmentChangeEvent`](crate::events::EquipmentChangeEvent)); not
            /// cancellable. Mobs compare with what they had when a plugin last saw them: one
            /// that held equipment before the first handler was added reports it once as new.
            EQUIPMENT_CHANGE = 0x243,
            /// Since 1.3. A living entity is about to regain health
            /// ([`RegainHealthEvent`](crate::events::RegainHealthEvent)); cancellable.
            ENTITY_REGAIN_HEALTH = 0x210,
            /// Since 1.3. An entity is about to be set on fire
            /// ([`CombustEvent`](crate::events::CombustEvent)); cancellable.
            ENTITY_COMBUST = 0x211,
            /// Since 1.3. An entity is about to shoot a bow or crossbow
            /// ([`ShootBowEvent`](crate::events::ShootBowEvent)); cancellable.
            ENTITY_SHOOT_BOW = 0x212,
            /// Since 1.3. An entity is about to change a block (players only where Bukkit fires it
            /// for them: melting powder snow, trampling farmland)
            /// ([`ChangeBlockEvent`](crate::events::ChangeBlockEvent)); cancellable.
            ENTITY_CHANGE_BLOCK = 0x213,
            /// Since 1.4. A player is about to get exhaustion ([`ExhaustionEvent`](crate::events::ExhaustionEvent));
            /// cancellable.
            ENTITY_EXHAUSTION = 0x214,
            /// Since 1.4. An item of an entity is about to lose durability
            /// ([`ItemDamageEvent`](crate::events::ItemDamageEvent)); cancellable.
            ITEM_DAMAGE = 0x215,
            /// Since 1.4. An item of an entity broke ([`EntityItemEvent`](crate::events::EntityItemEvent)).
            ITEM_BREAK = 0x216,
            /// Since 1.4. An experience orb is about to mend an item of a player
            /// ([`ItemMendEvent`](crate::events::ItemMendEvent)); cancellable.
            PLAYER_ITEM_MEND = 0x217,
            /// Since 1.4. A player's experience level changed ([`LevelChangeEvent`](crate::events::LevelChangeEvent)).
            PLAYER_LEVEL_CHANGE = 0x218,
            /// Since 1.4. An entity is about to start or stop gliding, swimming or sitting
            /// ([`EntityToggleEvent`](crate::events::EntityToggleEvent)); cancellable.
            ENTITY_TOGGLE = 0x219,
            /// Since 1.4. An item entity is about to despawn of age ([`EntityEvent`](crate::events::EntityEvent));
            /// cancellable: its age starts again.
            ITEM_DESPAWN = 0x21A,
            /// Since 1.4. An item or experience orb is about to merge into another
            /// ([`MergeEvent`](crate::events::MergeEvent)); cancellable.
            ENTITY_MERGE = 0x21B,
            /// Since 1.4. A mob is about to be made by natural spawning or a spawner
            /// ([`PreSpawnEvent`](crate::events::PreSpawnEvent)); cancellable.
            PRE_CREATURE_SPAWN = 0x21C,
            /// Since 1.4. A status effect of a living entity is about to be added, changed or
            /// removed ([`PotionEffectEvent`](crate::events::PotionEffectEvent)); cancellable.
            ENTITY_POTION_EFFECT = 0x21D,
            /// Since 1.4. An entity's smaller action ([`ActionEvent`](crate::events::ActionEvent)):
            /// teleports, explosions, leads, shearing, knockback, air and more; cancellable where
            /// its [`gameplay_action`](crate::events::gameplay_action) says so.
            GAMEPLAY_ACTION = 0x21E,
            /// Since 1.4. The air of an entity is about to change
            /// ([`ActionEvent`](crate::events::ActionEvent) with
            /// [`gameplay_action::AIR_CHANGE`](crate::events::gameplay_action::AIR_CHANGE));
            /// cancellable. Its own kind: it comes every tick while an entity is under water.
            ENTITY_AIR_CHANGE = 0x21F,
            /// Since 1.4. An entity was added to or removed from a world
            /// ([`ActionEvent`](crate::events::ActionEvent) with
            /// [`gameplay_action::ADD_TO_WORLD`](crate::events::gameplay_action::ADD_TO_WORLD)
            /// or [`gameplay_action::REMOVE_FROM_WORLD`](crate::events::gameplay_action::REMOVE_FROM_WORLD)).
            /// Its own kind: it comes for every entity of a chunk that loads or unloads.
            ENTITY_WORLD_CHANGE = 0x220,
            /// Since 1.16. A player's client ended a tick (`client_tick_end`)
            /// ([`ActionEvent`](crate::events::ActionEvent) with
            /// [`gameplay_action::CLIENT_TICK_END`](crate::events::gameplay_action::CLIENT_TICK_END)).
            /// Its own kind: it comes every tick of every player.
            CLIENT_TICK_END = 0x221,
            /// Since 1.16. A mob moved or turned in its tick
            /// ([`ActionEvent`](crate::events::ActionEvent) with
            /// [`gameplay_action::ENTITY_MOVE`](crate::events::gameplay_action::ENTITY_MOVE));
            /// cancellable. Its own kind: it comes every tick of every moving mob.
            ENTITY_MOVE = 0x222,
            /// Since 1.16. A chunk was sent to a player or forgotten by it
            /// ([`ActionEvent`](crate::events::ActionEvent) with
            /// [`gameplay_action::PLAYER_CHUNK_LOAD`](crate::events::gameplay_action::PLAYER_CHUNK_LOAD)
            /// or [`gameplay_action::PLAYER_CHUNK_UNLOAD`](crate::events::gameplay_action::PLAYER_CHUNK_UNLOAD)).
            /// Its own kind: it comes for every chunk of a view.
            PLAYER_CHUNK_SEND = 0x223,
            /// Since 1.16. Two entities are about to push each other
            /// ([`ActionEvent`](crate::events::ActionEvent) with
            /// [`gameplay_action::ENTITY_COLLIDE`](crate::events::gameplay_action::ENTITY_COLLIDE));
            /// cancellable. Its own kind: it comes every tick for every crowded mob.
            ENTITY_COLLIDE = 0x224,
            /// Since 1.16. A status effect is about to apply its tick
            /// ([`ActionEvent`](crate::events::ActionEvent) with
            /// [`gameplay_action::EFFECT_TICK`](crate::events::gameplay_action::EFFECT_TICK));
            /// cancellable. Its own kind: some effects apply every tick.
            ENTITY_EFFECT_TICK = 0x225,
            /// Since 1.16. A mob is about to jump
            /// ([`ActionEvent`](crate::events::ActionEvent) with
            /// [`gameplay_action::ENTITY_JUMP`](crate::events::gameplay_action::ENTITY_JUMP));
            /// cancellable. Its own kind: mobs in water jump every few ticks.
            ENTITY_JUMP = 0x226,
            /// Since 1.16. A mob is about to search a path
            /// ([`ActionEvent`](crate::events::ActionEvent) with
            /// [`gameplay_action::ENTITY_PATHFIND`](crate::events::gameplay_action::ENTITY_PATHFIND));
            /// cancellable. Its own kind: mobs search paths all the time.
            ENTITY_PATHFIND = 0x227,
            /// Since 1.22. An enderman checks whether a player stares at it
            /// ([`ActionEvent`](crate::events::ActionEvent) with
            /// [`gameplay_action::ENDERMAN_ATTACK_PLAYER`](crate::events::gameplay_action::ENDERMAN_ATTACK_PLAYER));
            /// cancellable. Its own kind: endermen check the players around them often.
            ENDERMAN_ATTACK_PLAYER = 0x228,
            /// Since 1.22. A block is about to act on an entity inside it
            /// ([`ActionEvent`](crate::events::ActionEvent) with
            /// [`gameplay_action::INSIDE_BLOCK`](crate::events::gameplay_action::INSIDE_BLOCK));
            /// cancellable. Its own kind: it comes every tick an entity stays inside.
            ENTITY_INSIDE_BLOCK = 0x229,
            /// Since 1.23. A slime, magma cube or sulfur cube is about to swim, go for its
            /// target, wander or change direction
            /// ([`ActionEvent`](crate::events::ActionEvent) with
            /// [`gameplay_action::SLIME_SWIM`](crate::events::gameplay_action::SLIME_SWIM) to
            /// [`gameplay_action::SLIME_CHANGE_DIRECTION`](crate::events::gameplay_action::SLIME_CHANGE_DIRECTION));
            /// cancellable. Its own kind: it comes every tick for every cube.
            SLIME_PATHFIND = 0x22A,
            /// Since 1.23. Natural spawning is about to pick the chunks around a player
            /// ([`ActionEvent`](crate::events::ActionEvent) with
            /// [`gameplay_action::PLAYER_NATURAL_SPAWN`](crate::events::gameplay_action::PLAYER_NATURAL_SPAWN));
            /// cancellable. Its own kind: it comes every tick for every player while mobs spawn.
            PLAYER_NATURAL_SPAWN = 0x22B,
            /// Since 1.50. A mob or armor stand is about to die
            /// ([`EntityDyingEvent`](crate::events::EntityDyingEvent)); cancellable: it lives on,
            /// keeps what it carries and neither `ENTITY_DEATH` nor `ENTITY_DROPS` follows.
            ENTITY_DYING = 0x22C,
            /// Since 1.52. A player or mob drew its crossbow fully and is about to load it
            /// ([`LoadCrossbowEvent`](crate::events::LoadCrossbowEvent)); cancellable: it stays
            /// empty and nothing is used up. Asked again every tick while it stays drawn.
            ENTITY_LOAD_CROSSBOW = 0x22D,
            /// A projectile is launched ([`ProjectileLaunchEvent`](crate::events::ProjectileLaunchEvent)); cancellable: it is removed.
            PROJECTILE_LAUNCH = 0x301,
            /// A projectile hits something ([`ProjectileHitEvent`](crate::events::ProjectileHitEvent)); cancellable.
            PROJECTILE_HIT = 0x302,
            /// Since 1.3. A splash potion is about to apply its effects
            /// ([`PotionSplashEvent`](crate::events::PotionSplashEvent)); cancellable.
            POTION_SPLASH = 0x303,
            /// Since 1.31. An area effect cloud is about to apply its effects to the living
            /// entities in reach ([`PotionSplashEvent`](crate::events::PotionSplashEvent):
            /// `potion` is the cloud, `shooter` its owner, every intensity 1; an intensity set
            /// to 0 leaves the entity out); cancellable: no entity is affected this time.
            AREA_EFFECT_CLOUD_APPLY = 0x304,
            /// An entity is about to mount a vehicle ([`VehicleEvent`](crate::events::VehicleEvent)); cancellable.
            VEHICLE_ENTER = 0x401,
            /// An entity is about to leave its vehicle ([`VehicleEvent`](crate::events::VehicleEvent)); cancellable where
            /// Vanilla lets it stay.
            VEHICLE_EXIT = 0x402,
            /// Since 1.5. A boat or minecart is about to enter the world, from its item, a
            /// dispenser, `/summon`, a structure or a plugin's spawn, before its `ENTITY_SPAWN`
            /// ([`VehicleEvent`](crate::events::VehicleEvent): `passenger` is the player who
            /// places it from its item, else zero); cancellable: it is not added and an item
            /// stays.
            VEHICLE_CREATE = 0x403,
            /// Since 1.5. A boat or minecart is about to take damage
            /// ([`VehicleDamageEvent`](crate::events::VehicleDamageEvent)); cancellable.
            VEHICLE_DAMAGE = 0x404,
            /// Since 1.5. A boat or minecart is about to break from damage
            /// ([`VehicleDamageEvent`](crate::events::VehicleDamageEvent)); cancellable: it
            /// stays with its damage.
            VEHICLE_DESTROY = 0x405,
            /// Since 1.5. A boat or minecart moved this tick
            /// ([`VehicleMoveEvent`](crate::events::VehicleMoveEvent)). Read-only context.
            VEHICLE_MOVE = 0x406,
            /// Since 1.5. A boat or minecart ticks ([`VehicleEvent`](crate::events::VehicleEvent),
            /// no passenger). Read-only context.
            VEHICLE_UPDATE = 0x407,
            /// Since 1.5. A boat or minecart ran into a block
            /// ([`VehicleBlockEvent`](crate::events::VehicleBlockEvent)); since 1.22 also
            /// the mobs Bukkit counts as vehicles (pigs, striders, horses and their kin,
            /// camels, happy ghasts, nautiluses). Read-only context.
            VEHICLE_BLOCK_COLLISION = 0x408,
            /// Since 1.5. A boat or minecart is about to push or pick up an entity
            /// ([`VehicleCollisionEvent`](crate::events::VehicleCollisionEvent)); cancellable:
            /// neither happens.
            VEHICLE_ENTITY_COLLISION = 0x409,
            /// A player is about to break a block ([`PlayerBlockEvent`](crate::events::PlayerBlockEvent)); cancellable.
            BLOCK_BREAK = 0x501,
            /// A player is about to place a block ([`PlayerBlockEvent`](crate::events::PlayerBlockEvent)); cancellable.
            BLOCK_PLACE = 0x502,
            /// A broken block is about to drop ([`BlockDropEvent`](crate::events::BlockDropEvent)); cancellable.
            BLOCK_DROP = 0x503,
            /// A crop, stem, cactus, cane, sapling stage or similar grows
            /// ([`BlockChangeEvent`](crate::events::BlockChangeEvent)); cancellable.
            BLOCK_GROW = 0x504,
            /// A block forms: snow, ice, concrete, obsidian, cobblestone
            /// ([`BlockChangeEvent`](crate::events::BlockChangeEvent)); cancellable.
            BLOCK_FORM = 0x505,
            /// A block spreads: grass, mycelium, vines, fire, sculk ([`BlockChangeEvent`](crate::events::BlockChangeEvent));
            /// cancellable.
            BLOCK_SPREAD = 0x506,
            /// A block fades: ice and snow melt, coral dies, fire goes out, farmland dries
            /// ([`BlockChangeEvent`](crate::events::BlockChangeEvent)); cancellable.
            BLOCK_FADE = 0x507,
            /// Leaves decay ([`BlockChangeEvent`](crate::events::BlockChangeEvent)); cancellable.
            LEAVES_DECAY = 0x508,
            /// A fluid flows into a block ([`FluidFlowEvent`](crate::events::FluidFlowEvent)); cancellable.
            BLOCK_FLUID_FLOW = 0x509,
            /// Fire destroys a block ([`BlockChangeEvent`](crate::events::BlockChangeEvent)); cancellable.
            BLOCK_BURN = 0x50A,
            /// A block catches fire ([`IgniteEvent`](crate::events::IgniteEvent)); cancellable.
            BLOCK_IGNITE = 0x50B,
            /// A player uses bone meal ([`PlayerBlockEvent`](crate::events::PlayerBlockEvent)); cancellable.
            BLOCK_FERTILIZE = 0x50C,
            /// A sapling or mushroom grows into a tree or huge mushroom
            /// ([`StructureGrowEvent`](crate::events::StructureGrowEvent)); cancellable.
            STRUCTURE_GROW = 0x50D,
            /// A piston extends or retracts ([`PistonEvent`](crate::events::PistonEvent)); cancellable.
            BLOCK_PISTON = 0x50E,
            /// A player changes a sign's text ([`SignChangeEvent`](crate::events::SignChangeEvent)); cancellable.
            SIGN_CHANGE = 0x50F,
            /// A dispenser or dropper is about to dispense ([`DispenseEvent`](crate::events::DispenseEvent)); cancellable.
            BLOCK_DISPENSE = 0x510,
            /// Since 1.3. A sculk sensor or shrieker is about to receive a game event
            /// ([`BlockGameEvent`](crate::events::BlockGameEvent)); cancellable.
            BLOCK_RECEIVE_GAME_EVENT = 0x511,
            /// Since 1.7. A note block is about to play ([`NotePlayEvent`](crate::events::NotePlayEvent)); cancellable.
            NOTE_PLAY = 0x512,
            /// Since 1.7. A bell is about to ring ([`BellRingEvent`](crate::events::BellRingEvent)); cancellable.
            BELL_RING = 0x513,
            /// Since 1.7. A rung bell is about to reveal raiders ([`BellResonateEvent`](crate::events::BellResonateEvent));
            /// cancellable: none glows.
            BELL_RESONATE = 0x514,
            /// Since 1.7. TNT is about to be primed ([`TntPrimeEvent`](crate::events::TntPrimeEvent)); cancellable: it
            /// stays.
            TNT_PRIME = 0x515,
            /// Since 1.7. A sponge is about to absorb water ([`SpongeAbsorbEvent`](crate::events::SpongeAbsorbEvent));
            /// cancellable: it stays dry.
            SPONGE_ABSORB = 0x516,
            /// Since 1.7. Farmland's moisture changes ([`BlockChangeEvent`](crate::events::BlockChangeEvent)); cancellable.
            MOISTURE_CHANGE = 0x517,
            /// Since 1.7. A cauldron's level or content changes ([`CauldronEvent`](crate::events::CauldronEvent));
            /// cancellable.
            CAULDRON_LEVEL_CHANGE = 0x518,
            /// Since 1.7. A flowing fluid's level changes ([`BlockChangeEvent`](crate::events::BlockChangeEvent));
            /// cancellable.
            FLUID_LEVEL_CHANGE = 0x519,
            /// Since 1.7. A block is about to react to a change next to it
            /// ([`PhysicsEvent`](crate::events::PhysicsEvent)); cancellable: it keeps its state. Very frequent.
            BLOCK_PHYSICS = 0x51A,
            /// Since 1.7. A player starts to break a block ([`BlockDamageEvent`](crate::events::BlockDamageEvent));
            /// cancellable.
            BLOCK_DAMAGE = 0x51B,
            /// Since 1.7. A player stops breaking a block before it broke
            /// ([`BlockDamageEvent`](crate::events::BlockDamageEvent)).
            BLOCK_DAMAGE_ABORT = 0x51C,
            /// Since 1.7. Whether a block may be placed where a player places it
            /// ([`CanBuildEvent`](crate::events::CanBuildEvent)).
            BLOCK_CAN_BUILD = 0x51D,
            /// Since 1.7. A dispenser is about to put armor on an entity
            /// ([`DispenseEntityEvent`](crate::events::DispenseEntityEvent)); cancellable.
            BLOCK_DISPENSE_ARMOR = 0x51E,
            /// Since 1.7. A dispenser is about to shear an entity
            /// ([`DispenseEntityEvent`](crate::events::DispenseEntityEvent)); cancellable.
            BLOCK_SHEAR_ENTITY = 0x51F,
            /// Since 1.7. A trial spawner or vault is about to eject loot
            /// ([`LootEvent`](crate::events::LootEvent)); cancellable.
            BLOCK_DISPENSE_LOOT = 0x520,
            /// Since 1.7. A redstone component's power changes ([`RedstoneEvent`](crate::events::RedstoneEvent)): wire,
            /// torches, lamps, buttons, levers, pressure plates, tripwire hooks, detector rails.
            BLOCK_REDSTONE = 0x521,
            /// Since 1.7. An entity forms a block: snow golems' snow, frost walker's ice
            /// ([`EntityBlockFormEvent`](crate::events::EntityBlockFormEvent)); cancellable.
            ENTITY_BLOCK_FORM = 0x522,
            /// Since 1.7. A sculk catalyst is about to bloom ([`SculkBloomEvent`](crate::events::SculkBloomEvent));
            /// cancellable.
            SCULK_BLOOM = 0x523,
            /// Since 1.7. A vault is about to show an item ([`BlockItemEvent`](crate::events::BlockItemEvent));
            /// cancellable.
            VAULT_DISPLAY_ITEM = 0x524,
            /// Since 1.7. A vault's state is about to change ([`PlayerBlockChangeEvent`](crate::events::PlayerBlockChangeEvent));
            /// cancellable.
            VAULT_CHANGE_STATE = 0x525,
            /// Since 1.7. A beacon became active ([`PlayerBlockEvent`](crate::events::PlayerBlockEvent), no player).
            BEACON_ACTIVATE = 0x526,
            /// Since 1.7. A beacon became inactive ([`PlayerBlockEvent`](crate::events::PlayerBlockEvent), no player).
            BEACON_DEACTIVATE = 0x527,
            /// Since 1.7. A beacon is about to give a player its effect
            /// ([`BeaconApplyEvent`](crate::events::BeaconApplyEvent)); cancellable.
            BEACON_APPLY_EFFECT = 0x528,
            /// Since 1.7. A block is broken by another block: a fluid or a piston
            /// ([`BlockBreakBlockEvent`](crate::events::BlockBreakBlockEvent)).
            BLOCK_BREAK_BLOCK = 0x529,
            /// Since 1.7. The breaking progress of a block changes
            /// ([`BreakProgressEvent`](crate::events::BreakProgressEvent)).
            BLOCK_BREAK_PROGRESS = 0x52A,
            /// Since 1.7. A dispenser or dropper found nothing to dispense
            /// ([`PlayerBlockEvent`](crate::events::PlayerBlockEvent), no player).
            BLOCK_FAILED_DISPENSE = 0x52B,
            /// Since 1.7. A dispenser or dropper chose the slot it dispenses from
            /// ([`PreDispenseEvent`](crate::events::PreDispenseEvent)); cancellable.
            BLOCK_PRE_DISPENSE = 0x52C,
            /// Since 1.7. A dragon egg is about to appear after a dragon fight
            /// ([`BlockChangeEvent`](crate::events::BlockChangeEvent)); cancellable.
            DRAGON_EGG_FORM = 0x52D,
            /// Since 1.7. A player is about to shear a block: a pumpkin, a beehive
            /// ([`ShearBlockEvent`](crate::events::ShearBlockEvent)); cancellable.
            PLAYER_SHEAR_BLOCK = 0x52E,
            /// Since 1.7. A projectile hit a target block ([`TargetHitEvent`](crate::events::TargetHitEvent));
            /// cancellable: no signal.
            TARGET_HIT = 0x52F,
            /// Since 1.7. A block is about to be destroyed by the world: it lost its support or
            /// was removed with drops ([`BlockDestroyEvent`](crate::events::BlockDestroyEvent)); cancellable.
            BLOCK_DESTROY = 0x530,
            /// Since 1.7. An item is about to be composted by a hopper, since 1.52 also by a
            /// villager or player ([`CompostEvent`](crate::events::CompostEvent)); cancellable:
            /// an entity keeps the item.
            COMPOST_ITEM = 0x531,
            /// Since 1.29. The record kind of a [`PhysicsBatchEvent`](crate::events::PhysicsBatchEvent): the
            /// `BLOCK_PHYSICS` events of one block change's neighbours in one call, for handlers
            /// subscribed to `BLOCK_PHYSICS` with [`subscribe_flag::BATCH`]. Not subscribable
            /// itself ([`crate::status::UNSUPPORTED`]) and not among the fired kinds.
            BLOCK_PHYSICS_BATCH = 0x532,
            /// A player's menu opens ([`MenuEvent`](crate::events::MenuEvent)); cancellable: it stays closed.
            INVENTORY_OPEN = 0x601,
            /// A player clicks in its open menu ([`ClickEvent`](crate::events::ClickEvent)); cancellable: nothing changes
            /// and the client is corrected.
            INVENTORY_CLICK = 0x602,
            /// A player drags its cursor stack over slots ([`DragEvent`](crate::events::DragEvent)); cancellable.
            INVENTORY_DRAG = 0x603,
            /// A player's menu closed ([`MenuEvent`](crate::events::MenuEvent)). Since 1.11
            /// also when the player closes its own inventory (container 0,
            /// `minecraft:inventory`, flag `CLIENT`).
            INVENTORY_CLOSE = 0x604,
            /// A crafting grid's result is computed ([`CraftPrepareEvent`](crate::events::CraftPrepareEvent)).
            CRAFT_PREPARE = 0x605,
            /// A player takes a crafting result ([`CraftEvent`](crate::events::CraftEvent)); cancellable.
            CRAFT_ITEM = 0x606,
            /// An anvil's result is computed ([`AnvilPrepareEvent`](crate::events::AnvilPrepareEvent)).
            ANVIL_PREPARE = 0x607,
            /// A furnace, smoker or blast furnace finishes an item ([`SmeltEvent`](crate::events::SmeltEvent));
            /// cancellable.
            FURNACE_SMELT = 0x608,
            /// A furnace starts burning fuel ([`FuelBurnEvent`](crate::events::FuelBurnEvent)); cancellable.
            FURNACE_BURN = 0x609,
            /// A player takes results out of a furnace ([`FurnaceExtractEvent`](crate::events::FurnaceExtractEvent)).
            FURNACE_EXTRACT = 0x60A,
            /// A hopper or hopper minecart moves an item ([`ItemMoveEvent`](crate::events::ItemMoveEvent)); cancellable.
            INVENTORY_MOVE_ITEM = 0x60B,
            /// A player enchants an item at an enchanting table ([`EnchantEvent`](crate::events::EnchantEvent)); cancellable.
            ENCHANT_ITEM = 0x60C,
            /// A brewing stand finishes brewing ([`BrewEvent`](crate::events::BrewEvent)); cancellable.
            BREW = 0x60D,
            /// Since 1.5. A smithing table, grindstone, stonecutter, loom or cartography table
            /// computed its result ([`ResultPrepareEvent`](crate::events::ResultPrepareEvent)).
            PREPARE_RESULT = 0x60E,
            /// Since 1.5. An enchanting table computed its offers for an item
            /// ([`EnchantPrepareEvent`](crate::events::EnchantPrepareEvent)); cancellable: no
            /// offers.
            ENCHANT_PREPARE = 0x60F,
            /// Since 1.5. A furnace, smoker or blast furnace starts cooking an item
            /// ([`CookStartEvent`](crate::events::CookStartEvent)).
            FURNACE_START_SMELT = 0x610,
            /// Since 1.5. A campfire starts cooking an item
            /// ([`CookStartEvent`](crate::events::CookStartEvent)).
            CAMPFIRE_START = 0x611,
            /// Since 1.5. A brewing stand starts brewing
            /// ([`CookStartEvent`](crate::events::CookStartEvent)).
            BREWING_START = 0x612,
            /// Since 1.5. A campfire finishes cooking an item
            /// ([`SmeltEvent`](crate::events::SmeltEvent)); cancellable: the item stays.
            CAMPFIRE_COOK = 0x613,
            /// Since 1.5. A brewing stand is about to take fuel
            /// ([`BrewFuelEvent`](crate::events::BrewFuelEvent)); cancellable.
            BREWING_FUEL = 0x614,
            /// Since 1.5. A hopper or hopper minecart is about to pick up an item entity
            /// ([`ContainerPickupEvent`](crate::events::ContainerPickupEvent)); cancellable.
            INVENTORY_PICKUP_ITEM = 0x615,
            /// Since 1.5. A hopper looks for the container it pulls from or pushes into
            /// ([`HopperSearchEvent`](crate::events::HopperSearchEvent)).
            HOPPER_SEARCH = 0x616,
            /// Since 1.5. A crafter is about to craft
            /// ([`CrafterCraftEvent`](crate::events::CrafterCraftEvent)); cancellable.
            CRAFTER_CRAFT = 0x617,
            /// Since 1.5. A creative player sets a slot of its inventory
            /// ([`CreativeSlotEvent`](crate::events::CreativeSlotEvent)); cancellable.
            INVENTORY_CREATIVE = 0x618,
            /// Since 1.5. A player selects a trade in a merchant menu
            /// ([`TradeSelectEvent`](crate::events::TradeSelectEvent)); cancellable.
            TRADE_SELECT = 0x619,
            /// Since 1.5. A player is about to trade with a villager or wandering trader
            /// ([`PlayerTradeEvent`](crate::events::PlayerTradeEvent)); cancellable.
            PLAYER_TRADE = 0x61A,
            /// Since 1.5. A merchant is about to get a new trade
            /// ([`TradeEvent`](crate::events::TradeEvent)); cancellable.
            VILLAGER_ACQUIRE_TRADE = 0x61B,
            /// Since 1.5. A villager is about to restock a trade
            /// ([`TradeEvent`](crate::events::TradeEvent)); cancellable.
            VILLAGER_REPLENISH_TRADE = 0x61C,
            /// Since 1.5. A slot of a player's inventory changed
            /// ([`SlotChangeEvent`](crate::events::SlotChangeEvent)). A menu that opens reports
            /// every filled slot of the inventory it shows, with an empty old stack; one a
            /// plugin opened does with `broadcast_changes` or the player's next tick.
            INVENTORY_SLOT_CHANGE = 0x61D,
            /// Since 1.5. A player's armour changed ([`SlotChangeEvent`](crate::events::SlotChangeEvent)).
            ARMOR_CHANGE = 0x61E,
            /// Since 1.5. A player is about to unlock a recipe
            /// ([`RecipeDiscoverEvent`](crate::events::RecipeDiscoverEvent)); cancellable.
            RECIPE_DISCOVER = 0x620,
            /// Since 1.5. A player selects a stonecutter recipe or a loom pattern
            /// ([`MenuSelectEvent`](crate::events::MenuSelectEvent)); cancellable.
            MENU_SELECT = 0x621,
            /// Since 1.5. A player confirms the effects of a beacon
            /// ([`BeaconEffectEvent`](crate::events::BeaconEffectEvent)); cancellable.
            BEACON_EFFECT = 0x622,
            /// Since 1.5. A player selects an item in a bundle
            /// ([`BundleSelectEvent`](crate::events::BundleSelectEvent)).
            BUNDLE_SELECT = 0x623,
            /// Since 1.5. Using an anvil is about to damage it
            /// ([`AnvilDamageEvent`](crate::events::AnvilDamageEvent)); cancellable.
            ANVIL_DAMAGE = 0x624,
            /// Since 1.5. A player is about to take the book from a lectern
            /// ([`LecternEvent`](crate::events::LecternEvent)); cancellable.
            LECTERN_TAKE = 0x625,
            /// Since 1.5. A player is about to put a book on a lectern
            /// ([`LecternEvent`](crate::events::LecternEvent)); cancellable.
            LECTERN_INSERT = 0x626,
            /// Since 1.5. A player turns a lectern's page
            /// ([`LecternEvent`](crate::events::LecternEvent)); cancellable.
            LECTERN_PAGE = 0x627,
            /// Since 1.39. A merchant menu computed its result
            /// ([`ResultPrepareEvent`](crate::events::ResultPrepareEvent), `menu_type`
            /// `minecraft:merchant`; the result is only to read).
            TRADE_RESULT_UPDATE = 0x628,
            /// Since 1.43. A player is about to open the menu of a block that can be locked,
            /// or a plugin opens it for them
            /// ([`MenuLockEvent`](crate::events::MenuLockEvent)): once for each half of a
            /// chest, the second only when the first may open.
            MENU_LOCK = 0x629,
            /// A chunk was loaded ([`ChunkEvent`](crate::events::ChunkEvent)).
            CHUNK_LOAD = 0x701,
            /// A chunk is about to be unloaded ([`ChunkEvent`](crate::events::ChunkEvent)).
            CHUNK_UNLOAD = 0x702,
            /// A world is about to be saved ([`WorldEvent`](crate::events::WorldEvent)).
            WORLD_SAVE = 0x703,
            /// A world's weather is about to change ([`WeatherChangeEvent`](crate::events::WeatherChangeEvent)); cancellable.
            WEATHER_CHANGE = 0x704,
            /// A world's time is about to skip ahead by sleeping ([`TimeSkipEvent`](crate::events::TimeSkipEvent));
            /// cancellable.
            TIME_SKIP = 0x705,
            /// A nether portal is about to be created ([`PortalCreateEvent`](crate::events::PortalCreateEvent)); cancellable.
            PORTAL_CREATE = 0x706,
            /// A world was loaded ([`WorldLoadEvent`](crate::events::WorldLoadEvent)).
            WORLD_LOAD = 0x707,
            /// An extra world is about to be unloaded ([`WorldLoadEvent`](crate::events::WorldLoadEvent)); cancellable: it
            /// stays loaded.
            WORLD_UNLOAD = 0x708,
            /// A world's overload regulator changed its level ([`OverloadEvent`](crate::events::OverloadEvent)).
            WORLD_OVERLOAD = 0x709,
            /// Since 1.7. A game event (vibration) is about to be sent out
            /// ([`GameSignalEvent`](crate::events::GameSignalEvent)); cancellable. Very frequent.
            GENERIC_GAME_EVENT = 0x70A,
            /// Since 1.7. A loot table is about to fill a container
            /// ([`LootEvent`](crate::events::LootEvent)); cancellable: it stays empty.
            LOOT_GENERATE = 0x70B,
            /// Since 1.7. A world's spawn point changed ([`SpawnChangeEvent`](crate::events::SpawnChangeEvent)).
            SPAWN_CHANGE = 0x70C,
            /// Since 1.7. The difficulty changed ([`DifficultyEvent`](crate::events::DifficultyEvent)).
            DIFFICULTY_CHANGE = 0x70D,
            /// Since 1.7. A game rule is about to change ([`GameRuleEvent`](crate::events::GameRuleEvent));
            /// cancellable.
            GAME_RULE_CHANGE = 0x70E,
            /// Since 1.7. A world border's size is about to change ([`BorderEvent`](crate::events::BorderEvent));
            /// cancellable.
            BORDER_SIZE_CHANGE = 0x70F,
            /// Since 1.7. A world border finished changing its size ([`BorderEvent`](crate::events::BorderEvent)).
            BORDER_SIZE_FINISH = 0x710,
            /// Since 1.7. A world border's center is about to move ([`BorderEvent`](crate::events::BorderEvent));
            /// cancellable.
            BORDER_CENTER_CHANGE = 0x711,
            /// Since 1.7. Lightning is about to strike ([`LightningEvent`](crate::events::LightningEvent)); cancellable.
            LIGHTNING_STRIKE = 0x712,
            /// Since 1.9. A chunk pregeneration is about to start in a world
            /// ([`PregenEvent`](crate::events::PregenEvent)); cancellable. Runs on the global owner.
            WORLD_PREGEN_START = 0x713,
            /// Since 1.9. A chunk pregeneration ended: done or cancelled
            /// ([`PregenEvent`](crate::events::PregenEvent)). Runs on the global owner.
            WORLD_PREGEN_FINISH = 0x714,
            /// Since 1.12. Chunks of a world were handed to storage with changed blocks
            /// ([`ChunksSavedEvent`](crate::events::ChunksSavedEvent)): autosave, `/save-all`,
            /// unloading; batched, once per tick for the chunks since the last. For maps and
            /// indexes that follow the world's changes. Runs on the world's owner.
            CHUNKS_SAVED = 0x715,
            /// Since 1.24. A structure is about to place its part in a chunk that generates
            /// ([`StructureGenerateEvent`](crate::events::StructureGenerateEvent)), once per
            /// structure and chunk (Paper's `AsyncStructureSpawnEvent`, Bukkit's
            /// `AsyncStructureGenerateEvent`); cancellable: that part is left out. Runs on a
            /// world generation thread, on many at once, with no world in the context: world,
            /// chunk, block and entity calls are refused (one that waited for generation would
            /// hang the server). A handler may add block and entity transformers to the part
            /// (`hybrid.worldgen`).
            STRUCTURE_GENERATE = 0x716,
            /// Since 1.27. A structure search is about to run
            /// ([`StructuresLocateEvent`](crate::events::StructuresLocateEvent); Paper's
            /// `StructuresLocateEvent`): `/locate structure`, exploration maps of loot and
            /// cartographers, eyes of ender, dolphins and `worlds.locate_structure`; cancellable:
            /// nothing is found. A handler may change what is searched or give the result. Runs
            /// on the world's owner, read-only.
            STRUCTURES_LOCATE = 0x717,
            /// Since 1.47. An extra world is built and has no chunk yet
            /// ([`WorldLoadEvent`](crate::events::WorldLoadEvent)): before a new one's spawn is
            /// searched and the chunks of its saved tickets load. The handlers run with the
            /// world, for the settings that must hold from its first chunk on (spawn limits and
            /// flags, distances, border). A new world's spawn set here is replaced by the
            /// searched one. `WORLD_LOAD` follows once it is loaded.
            WORLD_INIT = 0x71A,
            /// Since 1.7. A raid is about to start ([`RaidEvent`](crate::events::RaidEvent)); cancellable.
            RAID_TRIGGER = 0x801,
            /// Since 1.7. A raid's wave spawned ([`RaidEvent`](crate::events::RaidEvent)).
            RAID_SPAWN_WAVE = 0x802,
            /// Since 1.7. A raid was won ([`RaidEvent`](crate::events::RaidEvent): the heroes).
            RAID_FINISH = 0x803,
            /// Since 1.7. A raid stopped ([`RaidEvent`](crate::events::RaidEvent)).
            RAID_STOP = 0x804,
            /// A Bedrock player answered or closed a form ([`FormResponseEvent`](crate::events::FormResponseEvent)); runs on the
            /// global owner.
            BEDROCK_FORM_RESPONSE = 0x901,
            /// Since 1.9. Never fires: the server has no maintenance mode any more
            /// ([`MaintenanceEvent`](crate::events::MaintenanceEvent)).
            SERVER_MAINTENANCE = 0xA01,
            /// Since 1.9. A restart is about to be scheduled
            /// ([`RestartEvent`](crate::events::RestartEvent)); cancellable. Runs on the global owner.
            SERVER_RESTART_SCHEDULE = 0xA02,
            /// Since 1.9. A scheduled restart was cancelled ([`RestartEvent`](crate::events::RestartEvent)). Runs
            /// on the global owner.
            SERVER_RESTART_CANCEL = 0xA03,
            /// Since 1.9. A backup is about to start ([`BackupEvent`](crate::events::BackupEvent)); cancellable.
            /// Runs on the global owner.
            SERVER_BACKUP_START = 0xA04,
            /// Since 1.9. A backup ended ([`BackupEvent`](crate::events::BackupEvent)). Runs on the global owner.
            SERVER_BACKUP_FINISH = 0xA05,
            /// Since 1.30. A player's client asks for suggestions of what it typed
            /// ([`TabCompleteEvent`](crate::events::TabCompleteEvent)), after the server's
            /// command tree answered; cancellable. Runs on no owner, off the tick.
            TAB_COMPLETE = 0x138,
            /// Since 1.30. A player edits or signs a book
            /// ([`EditBookEvent`](crate::events::EditBookEvent)); cancellable.
            PLAYER_EDIT_BOOK = 0x139,
            /// Since 1.30. A player harvests a block without breaking it (sweet berries, glow
            /// berries) ([`HarvestBlockEvent`](crate::events::HarvestBlockEvent)); cancellable.
            PLAYER_HARVEST_BLOCK = 0x13A,
            /// Since 1.30. A player puts an item into an item frame, takes it out or turns it
            /// ([`ItemFrameChangeEvent`](crate::events::ItemFrameChangeEvent)); cancellable.
            PLAYER_ITEM_FRAME_CHANGE = 0x13B,
            /// Since 1.30. A player's client answered a cookie request of `client.request_cookie`
            /// ([`CookieEvent`](crate::events::CookieEvent)). Runs on the global owner.
            COOKIE_RESPONSE = 0x13C,
            /// Since 1.30. A permission of a player changed through `commands.grant`,
            /// `commands.revoke` or a grant that ran out
            /// ([`PermissionsEvent`](crate::events::PermissionsEvent)); the player got its
            /// command tree again. Runs on the global owner.
            PERMISSIONS_CHANGED = 0x13D,
            /// Since 1.32. A player picks a block (middle click)
            /// ([`PickItemEvent`](crate::events::PickItemEvent)); cancellable.
            PLAYER_PICK_BLOCK = 0x13E,
            /// Since 1.32. A player picks an entity (middle click)
            /// ([`PickItemEvent`](crate::events::PickItemEvent)); cancellable.
            PLAYER_PICK_ENTITY = 0x13F,
            /// Since 1.30. The entities of a chunk were loaded
            /// ([`ChunkEntitiesEvent`](crate::events::ChunkEntitiesEvent)).
            ENTITIES_LOAD = 0x718,
            /// Since 1.30. The entities of a chunk are about to be unloaded
            /// ([`ChunkEntitiesEvent`](crate::events::ChunkEntitiesEvent)).
            ENTITIES_UNLOAD = 0x719,
            /// Since 1.30. A client asks for the server list status
            /// ([`ServerListPingEvent`](crate::events::ServerListPingEvent)); cancellable.
            /// Runs on no owner, on a thread of its own: handlers may wait.
            SERVER_LIST_PING = 0xA06,
            /// Since 1.30. A server tick starts ([`TickEvent`](crate::events::TickEvent)).
            /// Runs on the global owner.
            TICK_START = 0xA07,
            /// Since 1.30. A server tick ended ([`TickEvent`](crate::events::TickEvent)). Runs on
            /// the global owner.
            TICK_END = 0xA08,
            /// Since 1.30. A plugin was enabled
            /// ([`PluginStateEvent`](crate::events::PluginStateEvent)); not to the plugin
            /// itself. Runs on the global owner.
            PLUGIN_ENABLE = 0xA09,
            /// Since 1.30. A plugin is about to be disabled
            /// ([`PluginStateEvent`](crate::events::PluginStateEvent)); not to the plugin
            /// itself. Runs on the global owner.
            PLUGIN_DISABLE = 0xA0A,
            /// Since 1.30. The server's data packs were reloaded
            /// ([`ReloadEvent`](crate::events::ReloadEvent)). Runs on the global owner.
            RESOURCES_RELOADED = 0xA0B,
            /// The first kind `kind_of` hands out to plugin events ([`CustomEvent`](crate::events::CustomEvent)).
            FIRST_CUSTOM = 0x10000,
        }
        /// Flags of [`SubscribeSpec::flags`].
        pub mod subscribe_flag: u32 {
            /// The handler is skipped while the event is cancelled.
            IGNORE_CANCELLED = 1,
            /// The handler may run while its plugin is already in a call on the same thread: an
            /// event its own action fires (spawning, an explosion, damage) reaches it at once,
            /// nested. It gets its own context; the outer call's context is refused until the
            /// handler returns. Without it such a call is dropped.
            NESTED = 2,
            /// Since 1.10. For a `serialized` plugin: the handler of an event that runs on no
            /// owner ([`event::PLAYER_PRE_LOGIN`]; since 1.13 also [`event::VOICE_CONNECTED`],
            /// [`event::VOICE_DISCONNECTED`] and [`event::VOICE_SPEAK`]; since 1.24 also
            /// [`event::STRUCTURE_GENERATE`]; since 1.44 also [`event::PLAYER_CONFIGURE`]) runs
            /// without the
            /// plugin's lock, at the same time as its other calls; it and what it touches must
            /// be thread-safe. No effect on other kinds.
            CONCURRENT = 4,
            /// Since 1.29. On `BLOCK_PHYSICS` (ignored on other kinds): the handler also takes a
            /// [`PhysicsBatchEvent`] (kind [`event::BLOCK_PHYSICS_BATCH`]) in place of a run of
            /// [`PhysicsEvent`]s. The host sends batches only while every handler of
            /// `BLOCK_PHYSICS` is of one plugin and has this flag; the plugin then delivers
            /// each entry in order to all its stages (an entry's `cancelled` is its outcome),
            /// as it would the single events.
            BATCH = 8,
            /// Since 1.36. With [`BATCH`], on the plugin's first `BLOCK_PHYSICS`
            /// handler (by priority): the host hands a [`PhysicsBatchEvent`] to that handler
            /// only, which delivers each entry to all the plugin's stages; its later handlers get
            /// no batch, as if the first had taken the rest (`events.take_stages`).
            BATCH_ONCE = 16,
            /// Since 1.42. The handler runs only where it may take the rest of its dispatch (no
            /// other plugin's handler comes after it, as for `events.take_stages`) and takes it
            /// at once: no handler after it runs, without a call to `take_stages`. Elsewhere the
            /// host skips it. For a plugin subscribed once per priority: with a [`NOT_SOLE`]
            /// handler at its first priority, exactly one of the two runs, and this one knows
            /// that it runs every stage. Not with [`IGNORE_CANCELLED`], [`NOT_SOLE`] or [`BATCH`].
            SOLE = 32,
            /// Since 1.42. The handler runs only where a [`SOLE`] one would not: another plugin's
            /// handler comes after it. Not with [`SOLE`].
            NOT_SOLE = 64,
        }
    }
    structs {
        /// A handler to add (`subscribe`).
        pub struct SubscribeSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The event kind ([`event`]).
            pub kind: u32,
            /// One of [`priority`], or any value between.
            pub priority: i32,
            /// Bits of [`subscribe_flag`].
            pub flags: u32,
            /// The handler.
            pub run: EventFn,
            /// Frees `user` once the handler is removed and no call is running.
            pub drop: Option<DropFn>,
            /// Passed to `run` and `drop`.
            pub user: *mut c_void,
        }
        /// An event of a kind from `kind_of`, fired by a plugin with `fire`.
        pub struct CustomEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The name the kind was registered with.
            pub name: Str,
            /// The id of the plugin that fired it.
            pub source: Str,
            /// The payload, in a format the plugins agree on.
            pub data: Bytes,
        }
    }
}
