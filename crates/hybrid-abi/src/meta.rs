//! Facts about the ABI that its declarations do not hold as types, kept as data next to them
//! for code generators (other language bindings, sandboxed plugin layers): which record each
//! event kind passes, whether it can fire while a world's entities tick, and which values are
//! handles to resources the host keeps for a plugin.
//!
//! The tests of this module fail when a new event kind or a new function of a handle's kind is
//! missing here, so a generator never has to guess from documentation.

use super::events::event;

/// The record an event kind passes to its handlers (the `kind` of [`super::EventHeader`]).
#[derive(Debug, Clone, Copy)]
pub struct EventRecord {
    /// The kind, from [`event`].
    pub kind: u32,
    /// The name of its record in `hybrid.events`, e.g. `PlayerJoinEvent`.
    pub record: &'static str,
}

/// A kind of handle: a number that names a resource the host keeps for the plugin that got it,
/// until the plugin releases it. A handle is valid in every call of the plugin, but the host
/// does not check which plugin presents it, so a layer that hosts untrusted plugins translates
/// them per plugin.
#[derive(Debug, Clone, Copy)]
pub struct HandleKind {
    /// Its name, e.g. `item-stack`.
    pub name: &'static str,
    /// The value that is no resource and needs no release (`item_stack::EMPTY`), if any.
    pub none: Option<u64>,
    /// The interface and function that release it.
    pub release: (&'static str, &'static str),
}

/// Where a handle of a [`HandleKind`] appears: a parameter, the result of a function, or a
/// field of a record. Values of the type [`super::ItemStack`] are item-stack handles wherever
/// they appear and are not listed.
#[derive(Debug, Clone, Copy)]
pub struct HandleSite {
    /// The handle's kind ([`HandleKind::name`]).
    pub kind: &'static str,
    /// The interface of the function (`hybrid.inventories`), or the interface that declares
    /// the record.
    pub interface: &'static str,
    /// The function, or the record.
    pub item: &'static str,
    /// The parameter or field; [`RESULT`] for the function's result.
    pub name: &'static str,
    /// The call releases the handle (also when it fails): the plugin no longer holds it.
    pub consumes: bool,
}

/// [`HandleSite::name`] of a function's result.
pub const RESULT: &str = "->";

/// The kinds of handles.
pub const HANDLE_KINDS: &[HandleKind] = &[
    HandleKind {
        name: "item-stack",
        none: Some(super::item_stack::EMPTY),
        release: ("hybrid.items", "release"),
    },
    HandleKind {
        name: "container",
        none: Some(0),
        release: ("hybrid.inventories", "release_container"),
    },
    HandleKind {
        name: "chunk-capture",
        none: None,
        release: ("hybrid.chunks", "release_capture"),
    },
    HandleKind {
        name: "structure-template",
        none: None,
        release: ("hybrid.structures", "release"),
    },
];

/// Every place a handle of a kind other than item stacks appears.
pub const HANDLE_SITES: &[HandleSite] = &[
    site(
        "container",
        "hybrid.inventories",
        "create_container",
        RESULT,
    ),
    consumed(site(
        "container",
        "hybrid.inventories",
        "release_container",
        "container",
    )),
    site(
        "container",
        "hybrid.inventories",
        "container_slot",
        "container",
    ),
    site(
        "container",
        "hybrid.inventories",
        "set_container_slot",
        "container",
    ),
    site(
        "container",
        "hybrid.inventories",
        "container_version",
        "container",
    ),
    site("container", "hybrid.inventories", "MenuSpec", "container"),
    site("container", "hybrid.inventories", "take_into", "container"),
    site("container", "hybrid.inventories", "Holder", "container"),
    site("container", "hybrid.menu_storage", "track", "container"),
    site("container", "hybrid.menu_storage", "deposits", "container"),
    site("container", "hybrid.menu_storage", "attach", "first"),
    site("container", "hybrid.menu_storage", "attach", "second"),
    site("chunk-capture", "hybrid.chunks", "capture", RESULT),
    consumed(site(
        "chunk-capture",
        "hybrid.chunks",
        "capture_nbt",
        "capture",
    )),
    site("chunk-capture", "hybrid.chunks", "capture_queued", "out"),
    consumed(site(
        "chunk-capture",
        "hybrid.chunks",
        "release_capture",
        "capture",
    )),
    site("structure-template", "hybrid.structures", "load", RESULT),
    site("structure-template", "hybrid.structures", "find", RESULT),
    site("structure-template", "hybrid.structures", "capture", RESULT),
    site(
        "structure-template",
        "hybrid.structures",
        "save",
        "template",
    ),
    site(
        "structure-template",
        "hybrid.structures",
        "place",
        "template",
    ),
    site(
        "structure-template",
        "hybrid.structures",
        "info",
        "template",
    ),
    site(
        "structure-template",
        "hybrid.structures",
        "store",
        "template",
    ),
    consumed(site(
        "structure-template",
        "hybrid.structures",
        "release",
        "template",
    )),
];

const fn site(
    kind: &'static str,
    interface: &'static str,
    item: &'static str,
    name: &'static str,
) -> HandleSite {
    HandleSite {
        kind,
        interface,
        item,
        name,
        consumes: false,
    }
}

/// A site whose call releases the handle.
const fn consumed(site: HandleSite) -> HandleSite {
    HandleSite {
        consumes: true,
        ..site
    }
}

/// The record of every event kind.
pub const EVENT_RECORDS: &[EventRecord] = &[
    record(event::PLAYER_JOIN, "PlayerJoinEvent"),
    record(event::PLAYER_LEAVE, "PlayerJoinEvent"),
    record(event::PLAYER_LOGIN, "LoginEvent"),
    record(event::PLAYER_CHAT, "PlayerTextEvent"),
    record(event::PLAYER_COMMAND, "PlayerTextEvent"),
    record(event::PLAYERS_MOVED, "PlayersMovedEvent"),
    record(event::PLAYER_MOVE, "PlayerMoveEvent"),
    record(event::PLAYER_TELEPORT, "PlayerTeleportEvent"),
    record(event::PLAYER_INTERACT, "InteractEvent"),
    record(event::PLAYER_INTERACT_ENTITY, "InteractEntityEvent"),
    record(event::PLAYER_ATTACK_ENTITY, "InteractEntityEvent"),
    record(event::PLAYER_DROP_ITEM, "PlayerItemEvent"),
    record(event::PLAYER_TOGGLE_SNEAK, "PlayerToggleEvent"),
    record(event::PLAYER_TOGGLE_SPRINT, "PlayerToggleEvent"),
    record(event::PLAYER_TOGGLE_FLIGHT, "PlayerToggleEvent"),
    record(event::PLAYER_ITEM_HELD, "ItemHeldEvent"),
    record(event::PLAYER_ITEM_CONSUME, "PlayerItemEvent"),
    record(event::PLAYER_KICK, "KickEvent"),
    record(event::PLAYER_STATISTIC, "StatisticEvent"),
    record(event::PLAYER_RESOURCE_PACK, "ResourcePackEvent"),
    record(event::PLAYER_SWAP_HANDS, "SwapHandsEvent"),
    record(event::PLAYER_EXP_CHANGE, "ExpChangeEvent"),
    record(event::PLAYER_LAUNCH_PROJECTILE, "LaunchProjectileEvent"),
    record(event::PLAYER_FISH, "FishEvent"),
    record(event::PLAYER_BED_ENTER, "PlayerBlockEvent"),
    record(event::PLAYER_BED_LEAVE, "PlayerBlockEvent"),
    record(event::PLAYER_SPAWN_CHANGE, "PlayerBlockEvent"),
    record(event::PLAYER_DEATH, "PlayerDeathEvent"),
    record(event::PLAYER_RESPAWN, "PlayerWorldEvent"),
    record(event::PLAYER_CHANGE_WORLD, "PlayerWorldEvent"),
    record(event::PLAYER_RESPAWN_LOCATION, "RespawnLocationEvent"),
    record(event::PLAYER_GAME_MODE_CHANGE, "GameModeEvent"),
    record(event::PLAYER_ADVANCEMENT_DONE, "AdvancementEvent"),
    record(event::PLAYER_PLUGIN_MESSAGE, "PluginMessageEvent"),
    record(event::PLAYER_CUSTOM_CLICK, "CustomClickEvent"),
    record(
        event::PLAYER_ADVANCEMENT_CRITERION_REVOKE,
        "AdvancementCriterionEvent",
    ),
    record(event::PLAYER_ADVANCEMENT_REVOKE, "AdvancementEvent"),
    record(event::PLAYER_FOOD_LEVEL_CHANGE, "FoodLevelEvent"),
    record(event::PLAYER_BUCKET, "BucketEvent"),
    record(event::PLAYER_LOCALE_CHANGE, "LocaleChangeEvent"),
    record(event::PLAYER_PICKUP_ARROW, "PickupArrowEvent"),
    record(event::PLAYER_EGG_THROW, "EggThrowEvent"),
    record(event::PLAYER_RECIPE_BOOK_CLICK, "RecipeBookClickEvent"),
    record(
        event::PLAYER_ADVANCEMENT_CRITERION,
        "AdvancementCriterionEvent",
    ),
    record(event::PLAYER_CLIENT_OPTIONS, "ClientOptionsEvent"),
    record(event::PLAYER_CLIENT_LOADED, "ClientLoadedEvent"),
    record(event::PLAYER_INPUT, "InputEvent"),
    record(event::PLAYER_ARM_SWING, "ArmSwingEvent"),
    record(event::PLAYER_USE_UNKNOWN_ENTITY, "UnknownEntityEvent"),
    record(
        event::PLAYER_RECIPE_BOOK_SETTINGS,
        "RecipeBookSettingsEvent",
    ),
    record(event::PLAYER_CONNECTION_CLOSE, "ConnectionCloseEvent"),
    record(event::PLAYER_SPAWN_LOCATION, "SpawnLocationEvent"),
    record(event::SERVER_COMMAND, "ServerCommandEvent"),
    record(event::BLOCK_COMMAND, "BlockCommandEvent"),
    record(event::UNKNOWN_COMMAND, "UnknownCommandEvent"),
    record(event::PLAYER_PRE_LOGIN, "LoginEvent"),
    record(event::PLAYER_CONFIGURE, "PlayerConfigureEvent"),
    record(event::VOICE_CONNECTED, "VoiceEvent"),
    record(event::VOICE_DISCONNECTED, "VoiceEvent"),
    record(event::VOICE_SPEAK, "VoiceEvent"),
    record(event::ENTITY_DAMAGE, "EntityDamageEvent"),
    record(event::ENTITY_DEATH, "EntityDeathEvent"),
    record(event::ENTITY_DYING, "EntityDyingEvent"),
    record(event::ENTITY_SPAWN, "EntitySpawnEvent"),
    record(event::ENTITY_DROPS, "EntityDropsEvent"),
    record(event::ENTITY_TARGET, "EntityTargetEvent"),
    record(event::ENTITY_EXPLODE, "ExplodeEvent"),
    record(event::ENTITY_PICKUP_ITEM, "PickupEvent"),
    record(event::ENTITY_TAME, "TameEvent"),
    record(event::ENTITY_BREED, "BreedEvent"),
    record(event::ENTITY_PORTAL, "PortalEvent"),
    record(event::ENTITY_TRANSFORM, "TransformEvent"),
    record(event::ENTITY_RESURRECT, "EntityEvent"),
    record(event::SHEEP_DYE_WOOL, "SheepDyeEvent"),
    record(event::ENTITY_DROP_ITEM, "EntityDropItemEvent"),
    record(event::ENTITY_ATTRIBUTE_CHANGE, "AttributeChangeEvent"),
    record(event::ENTITY_PORTAL_ENTER, "PortalEvent"),
    record(event::ENTITY_PORTAL_READY, "PortalEvent"),
    record(event::ENTITY_PORTAL_EXIT, "PortalEvent"),
    record(event::EQUIPMENT_CHANGE, "EquipmentChangeEvent"),
    record(event::ENTITY_REGAIN_HEALTH, "RegainHealthEvent"),
    record(event::ENTITY_COMBUST, "CombustEvent"),
    record(event::ENTITY_SHOOT_BOW, "ShootBowEvent"),
    record(event::ENTITY_LOAD_CROSSBOW, "LoadCrossbowEvent"),
    record(event::ENTITY_CHANGE_BLOCK, "ChangeBlockEvent"),
    record(event::ENTITY_EXHAUSTION, "ExhaustionEvent"),
    record(event::ITEM_DAMAGE, "ItemDamageEvent"),
    record(event::ITEM_BREAK, "EntityItemEvent"),
    record(event::PLAYER_ITEM_MEND, "ItemMendEvent"),
    record(event::PLAYER_LEVEL_CHANGE, "LevelChangeEvent"),
    record(event::ENTITY_TOGGLE, "EntityToggleEvent"),
    record(event::ITEM_DESPAWN, "EntityEvent"),
    record(event::ENTITY_MERGE, "MergeEvent"),
    record(event::PRE_CREATURE_SPAWN, "PreSpawnEvent"),
    record(event::ENTITY_POTION_EFFECT, "PotionEffectEvent"),
    record(event::GAMEPLAY_ACTION, "ActionEvent"),
    record(event::ENTITY_AIR_CHANGE, "ActionEvent"),
    record(event::ENTITY_WORLD_CHANGE, "ActionEvent"),
    record(event::CLIENT_TICK_END, "ActionEvent"),
    record(event::ENTITY_MOVE, "ActionEvent"),
    record(event::PLAYER_CHUNK_SEND, "ActionEvent"),
    record(event::ENTITY_COLLIDE, "ActionEvent"),
    record(event::ENTITY_EFFECT_TICK, "ActionEvent"),
    record(event::ENTITY_JUMP, "ActionEvent"),
    record(event::ENTITY_PATHFIND, "ActionEvent"),
    record(event::ENDERMAN_ATTACK_PLAYER, "ActionEvent"),
    record(event::ENTITY_INSIDE_BLOCK, "ActionEvent"),
    record(event::SLIME_PATHFIND, "ActionEvent"),
    record(event::PLAYER_NATURAL_SPAWN, "ActionEvent"),
    record(event::PROJECTILE_LAUNCH, "ProjectileLaunchEvent"),
    record(event::PROJECTILE_HIT, "ProjectileHitEvent"),
    record(event::POTION_SPLASH, "PotionSplashEvent"),
    record(event::AREA_EFFECT_CLOUD_APPLY, "PotionSplashEvent"),
    record(event::VEHICLE_ENTER, "VehicleEvent"),
    record(event::VEHICLE_EXIT, "VehicleEvent"),
    record(event::VEHICLE_CREATE, "VehicleEvent"),
    record(event::VEHICLE_DAMAGE, "VehicleDamageEvent"),
    record(event::VEHICLE_DESTROY, "VehicleDamageEvent"),
    record(event::VEHICLE_MOVE, "VehicleMoveEvent"),
    record(event::VEHICLE_UPDATE, "VehicleEvent"),
    record(event::VEHICLE_BLOCK_COLLISION, "VehicleBlockEvent"),
    record(event::VEHICLE_ENTITY_COLLISION, "VehicleCollisionEvent"),
    record(event::BLOCK_BREAK, "PlayerBlockEvent"),
    record(event::BLOCK_PLACE, "PlayerBlockEvent"),
    record(event::BLOCK_DROP, "BlockDropEvent"),
    record(event::BLOCK_GROW, "BlockChangeEvent"),
    record(event::BLOCK_FORM, "BlockChangeEvent"),
    record(event::BLOCK_SPREAD, "BlockChangeEvent"),
    record(event::BLOCK_FADE, "BlockChangeEvent"),
    record(event::LEAVES_DECAY, "BlockChangeEvent"),
    record(event::BLOCK_FLUID_FLOW, "FluidFlowEvent"),
    record(event::BLOCK_BURN, "BlockChangeEvent"),
    record(event::BLOCK_IGNITE, "IgniteEvent"),
    record(event::BLOCK_FERTILIZE, "PlayerBlockEvent"),
    record(event::STRUCTURE_GROW, "StructureGrowEvent"),
    record(event::BLOCK_PISTON, "PistonEvent"),
    record(event::SIGN_CHANGE, "SignChangeEvent"),
    record(event::BLOCK_DISPENSE, "DispenseEvent"),
    record(event::BLOCK_RECEIVE_GAME_EVENT, "BlockGameEvent"),
    record(event::NOTE_PLAY, "NotePlayEvent"),
    record(event::BELL_RING, "BellRingEvent"),
    record(event::BELL_RESONATE, "BellResonateEvent"),
    record(event::TNT_PRIME, "TntPrimeEvent"),
    record(event::SPONGE_ABSORB, "SpongeAbsorbEvent"),
    record(event::MOISTURE_CHANGE, "BlockChangeEvent"),
    record(event::CAULDRON_LEVEL_CHANGE, "CauldronEvent"),
    record(event::FLUID_LEVEL_CHANGE, "BlockChangeEvent"),
    record(event::BLOCK_PHYSICS, "PhysicsEvent"),
    record(event::BLOCK_DAMAGE, "BlockDamageEvent"),
    record(event::BLOCK_DAMAGE_ABORT, "BlockDamageEvent"),
    record(event::BLOCK_CAN_BUILD, "CanBuildEvent"),
    record(event::BLOCK_DISPENSE_ARMOR, "DispenseEntityEvent"),
    record(event::BLOCK_SHEAR_ENTITY, "DispenseEntityEvent"),
    record(event::BLOCK_DISPENSE_LOOT, "LootEvent"),
    record(event::BLOCK_REDSTONE, "RedstoneEvent"),
    record(event::ENTITY_BLOCK_FORM, "EntityBlockFormEvent"),
    record(event::SCULK_BLOOM, "SculkBloomEvent"),
    record(event::VAULT_DISPLAY_ITEM, "BlockItemEvent"),
    record(event::VAULT_CHANGE_STATE, "PlayerBlockChangeEvent"),
    record(event::BEACON_ACTIVATE, "PlayerBlockEvent"),
    record(event::BEACON_DEACTIVATE, "PlayerBlockEvent"),
    record(event::BEACON_APPLY_EFFECT, "BeaconApplyEvent"),
    record(event::BLOCK_BREAK_BLOCK, "BlockBreakBlockEvent"),
    record(event::BLOCK_BREAK_PROGRESS, "BreakProgressEvent"),
    record(event::BLOCK_FAILED_DISPENSE, "PlayerBlockEvent"),
    record(event::BLOCK_PRE_DISPENSE, "PreDispenseEvent"),
    record(event::DRAGON_EGG_FORM, "BlockChangeEvent"),
    record(event::PLAYER_SHEAR_BLOCK, "ShearBlockEvent"),
    record(event::TARGET_HIT, "TargetHitEvent"),
    record(event::BLOCK_DESTROY, "BlockDestroyEvent"),
    record(event::COMPOST_ITEM, "CompostEvent"),
    record(event::BLOCK_PHYSICS_BATCH, "PhysicsBatchEvent"),
    record(event::INVENTORY_OPEN, "MenuEvent"),
    record(event::INVENTORY_CLICK, "ClickEvent"),
    record(event::INVENTORY_DRAG, "DragEvent"),
    record(event::INVENTORY_CLOSE, "MenuEvent"),
    record(event::CRAFT_PREPARE, "CraftPrepareEvent"),
    record(event::CRAFT_ITEM, "CraftEvent"),
    record(event::ANVIL_PREPARE, "AnvilPrepareEvent"),
    record(event::FURNACE_SMELT, "SmeltEvent"),
    record(event::FURNACE_BURN, "FuelBurnEvent"),
    record(event::FURNACE_EXTRACT, "FurnaceExtractEvent"),
    record(event::INVENTORY_MOVE_ITEM, "ItemMoveEvent"),
    record(event::ENCHANT_ITEM, "EnchantEvent"),
    record(event::BREW, "BrewEvent"),
    record(event::PREPARE_RESULT, "ResultPrepareEvent"),
    record(event::TRADE_RESULT_UPDATE, "ResultPrepareEvent"),
    record(event::MENU_LOCK, "MenuLockEvent"),
    record(event::ENCHANT_PREPARE, "EnchantPrepareEvent"),
    record(event::FURNACE_START_SMELT, "CookStartEvent"),
    record(event::CAMPFIRE_START, "CookStartEvent"),
    record(event::BREWING_START, "CookStartEvent"),
    record(event::CAMPFIRE_COOK, "SmeltEvent"),
    record(event::BREWING_FUEL, "BrewFuelEvent"),
    record(event::INVENTORY_PICKUP_ITEM, "ContainerPickupEvent"),
    record(event::HOPPER_SEARCH, "HopperSearchEvent"),
    record(event::CRAFTER_CRAFT, "CrafterCraftEvent"),
    record(event::INVENTORY_CREATIVE, "CreativeSlotEvent"),
    record(event::TRADE_SELECT, "TradeSelectEvent"),
    record(event::PLAYER_TRADE, "PlayerTradeEvent"),
    record(event::VILLAGER_ACQUIRE_TRADE, "TradeEvent"),
    record(event::VILLAGER_REPLENISH_TRADE, "TradeEvent"),
    record(event::INVENTORY_SLOT_CHANGE, "SlotChangeEvent"),
    record(event::ARMOR_CHANGE, "SlotChangeEvent"),
    record(event::RECIPE_DISCOVER, "RecipeDiscoverEvent"),
    record(event::MENU_SELECT, "MenuSelectEvent"),
    record(event::BEACON_EFFECT, "BeaconEffectEvent"),
    record(event::BUNDLE_SELECT, "BundleSelectEvent"),
    record(event::ANVIL_DAMAGE, "AnvilDamageEvent"),
    record(event::LECTERN_TAKE, "LecternEvent"),
    record(event::LECTERN_INSERT, "LecternEvent"),
    record(event::LECTERN_PAGE, "LecternEvent"),
    record(event::CHUNK_LOAD, "ChunkEvent"),
    record(event::CHUNK_UNLOAD, "ChunkEvent"),
    record(event::WORLD_SAVE, "WorldEvent"),
    record(event::WEATHER_CHANGE, "WeatherChangeEvent"),
    record(event::TIME_SKIP, "TimeSkipEvent"),
    record(event::PORTAL_CREATE, "PortalCreateEvent"),
    record(event::WORLD_LOAD, "WorldLoadEvent"),
    record(event::WORLD_UNLOAD, "WorldLoadEvent"),
    record(event::WORLD_OVERLOAD, "OverloadEvent"),
    record(event::GENERIC_GAME_EVENT, "GameSignalEvent"),
    record(event::LOOT_GENERATE, "LootEvent"),
    record(event::SPAWN_CHANGE, "SpawnChangeEvent"),
    record(event::DIFFICULTY_CHANGE, "DifficultyEvent"),
    record(event::GAME_RULE_CHANGE, "GameRuleEvent"),
    record(event::BORDER_SIZE_CHANGE, "BorderEvent"),
    record(event::BORDER_SIZE_FINISH, "BorderEvent"),
    record(event::BORDER_CENTER_CHANGE, "BorderEvent"),
    record(event::LIGHTNING_STRIKE, "LightningEvent"),
    record(event::WORLD_PREGEN_START, "PregenEvent"),
    record(event::WORLD_PREGEN_FINISH, "PregenEvent"),
    record(event::CHUNKS_SAVED, "ChunksSavedEvent"),
    record(event::STRUCTURE_GENERATE, "StructureGenerateEvent"),
    record(event::STRUCTURES_LOCATE, "StructuresLocateEvent"),
    record(event::WORLD_INIT, "WorldLoadEvent"),
    record(event::RAID_TRIGGER, "RaidEvent"),
    record(event::RAID_SPAWN_WAVE, "RaidEvent"),
    record(event::RAID_FINISH, "RaidEvent"),
    record(event::RAID_STOP, "RaidEvent"),
    record(event::BEDROCK_FORM_RESPONSE, "FormResponseEvent"),
    record(event::SERVER_MAINTENANCE, "MaintenanceEvent"),
    record(event::SERVER_RESTART_SCHEDULE, "RestartEvent"),
    record(event::SERVER_RESTART_CANCEL, "RestartEvent"),
    record(event::SERVER_BACKUP_START, "BackupEvent"),
    record(event::SERVER_BACKUP_FINISH, "BackupEvent"),
    record(event::TAB_COMPLETE, "TabCompleteEvent"),
    record(event::PLAYER_EDIT_BOOK, "EditBookEvent"),
    record(event::PLAYER_HARVEST_BLOCK, "HarvestBlockEvent"),
    record(event::PLAYER_ITEM_FRAME_CHANGE, "ItemFrameChangeEvent"),
    record(event::COOKIE_RESPONSE, "CookieEvent"),
    record(event::PERMISSIONS_CHANGED, "PermissionsEvent"),
    record(event::PLAYER_PICK_BLOCK, "PickItemEvent"),
    record(event::PLAYER_PICK_ENTITY, "PickItemEvent"),
    record(event::PLAYER_TRACK_ENTITY, "TrackEntityEvent"),
    record(event::PLAYER_UNTRACK_ENTITY, "TrackEntityEvent"),
    record(event::ENTITIES_LOAD, "ChunkEntitiesEvent"),
    record(event::ENTITIES_UNLOAD, "ChunkEntitiesEvent"),
    record(event::SERVER_LIST_PING, "ServerListPingEvent"),
    record(event::TICK_START, "TickEvent"),
    record(event::TICK_END, "TickEvent"),
    record(event::PLUGIN_ENABLE, "PluginStateEvent"),
    record(event::PLUGIN_DISABLE, "PluginStateEvent"),
    record(event::RESOURCES_RELOADED, "ReloadEvent"),
];

const fn record(kind: u32, record: &'static str) -> EventRecord {
    EventRecord { kind, record }
}

/// The record of an event kind; [`super::events::CustomEvent`] for plugin events.
pub fn event_record(kind: u32) -> Option<&'static str> {
    if kind >= event::FIRST_CUSTOM {
        return Some("CustomEvent");
    }
    EVENT_RECORDS
        .iter()
        .find(|r| r.kind == kind)
        .map(|r| r.record)
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::string::String;
    use std::vec::Vec;

    use super::*;
    use crate::layout::{Abi, normalize};

    fn units() -> impl Iterator<Item = &'static Abi> {
        crate::UNITS.iter().map(|(_, abi)| *abi)
    }

    /// Every event kind has its record, once, and it is the record its documentation names.
    #[test]
    fn every_event_kind_has_its_record() {
        let events = &crate::events::LAYOUT;
        let mut seen = Vec::new();
        for c in events.consts {
            let Some(name) = c.name.strip_prefix("event::") else {
                continue;
            };
            if name == "FIRST_CUSTOM" {
                continue;
            }
            let kind = u32::try_from(c.value).expect("an event kind is a u32");
            let entries: Vec<_> = EVENT_RECORDS.iter().filter(|r| r.kind == kind).collect();
            assert_eq!(
                entries.len(),
                1,
                "event::{name}: one entry in EVENT_RECORDS"
            );
            let record = entries[0].record;
            let docs = c.docs.join(" ");
            assert!(
                docs.contains(&std::format!("events::{record})")),
                "event::{name}: its documentation names another record than {record}"
            );
            let s = events
                .structs
                .iter()
                .find(|s| s.name == record)
                .unwrap_or_else(|| panic!("event::{name}: no record {record}"));
            assert_eq!(
                s.fields.first().map(|f| f.ty),
                Some("EventHeader"),
                "{record} starts with its header"
            );
            seen.push(kind);
        }
        assert_eq!(
            seen.len(),
            EVENT_RECORDS.len(),
            "no entry for an unknown kind"
        );
        assert_eq!(event_record(event::FIRST_CUSTOM + 3), Some("CustomEvent"));
    }

    /// The type of a parameter or field of a site, `None` when it does not exist.
    fn site_type(site: &HandleSite) -> Option<String> {
        let abi = units().find(|a| a.interfaces.iter().any(|i| i.name == site.interface))?;
        if let Some(s) = abi.structs.iter().find(|s| s.name == site.item) {
            return s
                .fields
                .iter()
                .find(|f| f.name == site.name)
                .map(|f| normalize(f.ty));
        }
        let f = abi.interfaces[0]
            .functions
            .iter()
            .find(|f| f.name == site.item)?;
        if site.name == RESULT {
            return f.result.map(normalize);
        }
        f.params
            .iter()
            .find(|p| p.name == site.name)
            .map(|p| normalize(p.ty))
    }

    /// Every site exists and holds a `u64`; every kind is released by an existing function.
    #[test]
    fn handle_sites_exist() {
        for site in HANDLE_SITES {
            let ty = site_type(site).unwrap_or_else(|| {
                panic!(
                    "{}.{}.{} does not exist",
                    site.interface, site.item, site.name
                )
            });
            assert!(
                ty == "u64" || ty == "ItemsMut<u64>",
                "{}.{}.{} is a {ty}, not a handle",
                site.interface,
                site.item,
                site.name
            );
            assert!(HANDLE_KINDS.iter().any(|k| k.name == site.kind));
        }
        for kind in HANDLE_KINDS {
            let (interface, function) = kind.release;
            assert!(
                units()
                    .flat_map(|a| a.interfaces)
                    .any(|i| i.name == interface && i.functions.iter().any(|f| f.name == function)),
                "{interface}.{function} releases {}",
                kind.name
            );
        }
    }

    /// A `u64` parameter or field named after a handle kind (`container`, `capture`) is one of
    /// its sites.
    #[test]
    fn no_handle_is_missing() {
        let named = |name: &str| {
            HANDLE_KINDS
                .iter()
                .find(|k| name.contains(k.name.rsplit('-').next().unwrap_or(k.name)))
        };
        let listed = |interface: &str, item: &str, name: &str| {
            HANDLE_SITES
                .iter()
                .any(|s| s.interface == interface && s.item == item && s.name == name)
        };
        for abi in units() {
            for i in abi.interfaces {
                for f in i.functions {
                    for p in f.params {
                        let ty = normalize(p.ty);
                        if (ty == "u64" || ty == "ItemsMut<u64>") && named(p.name).is_some() {
                            assert!(
                                listed(i.name, f.name, p.name),
                                "{}.{}({}) is a handle",
                                i.name,
                                f.name,
                                p.name
                            );
                        }
                    }
                }
                for s in abi.structs {
                    for field in s.fields {
                        if normalize(field.ty) == "u64" && named(field.name).is_some() {
                            assert!(
                                listed(i.name, s.name, field.name),
                                "{}.{} is a handle",
                                s.name,
                                field.name
                            );
                        }
                    }
                }
            }
        }
    }
}
