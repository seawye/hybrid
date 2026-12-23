# Coming from Paper

[Plugin development](plugins.md) › Coming from Paper

Paper and Spigot plugins run unchanged on the Open Bukkit Layer ([Paper and Spigot
plugins](plugins.md#paper-and-spigot-plugins)). For native plugins, these are the counterparts
of Paper's API:

| Paper | Hybrid |
|---|---|
| `JavaPlugin.onLoad`, `onEnable`, `onDisable` | `Plugin::load`, `enable`, `disable` |
| `plugin.yml` | `plugin.toml` |
| `@EventHandler(priority, ignoreCancelled)` | `load.on::<event::X>().priority(..).ignore_cancelled().handle(..)` |
| `Event.setCancelled` | `e.cancel()`, `e.set_cancelled(..)` |
| Custom `Event` classes | Plugin events by name (`load.on_custom`, `ctx.fire`) |
| Brigadier commands (Paper command API) | `Command::literal`, `Command::argument`, `ArgType` |
| `Permission`, `hasPermission` | `load.permission`, `Player::has_permission` |
| `BukkitScheduler`, Folia's region and entity schedulers | `scheduler::run_on(Owner::..)`, `every`, `run_async` |
| The main thread | Owners: a world, a region, an entity; `Exclusive` for every world |
| `Player.sendMessage`, titles, action bar, tab list, sounds, particles | `Player::send`, `title`, `action_bar`, `tab_list`, `sound`, `particles` |
| `Player.teleport` across worlds | `Player::move_to` |
| `OfflinePlayer`, `getOfflinePlayers`, `isOp`, `isWhitelisted`, `BanList` of players | `OfflinePlayer` (`all`, `find`, `profile`, `name`, `play_times`, `saved_data`, `set_op`, `ban`) |
| `Entity` and its subtypes | `ctx.entity(uuid)` with properties, attributes, effects, data |
| `Metadatable` (`setMetadata`, `getMetadata`) | `EntityMeta<T>`, `BlockMeta<T>`: values while the server runs, cleared when an entity is gone for good or a world unloads |
| `PersistentDataContainer` | Persistent data of entities, players and item stacks |
| `MobGoals`, `Pathfinder` | `Goal`, `navigate`, `move_to`, `set_target` |
| `Block`, `BlockData` | `ctx.world(w).block(pos)`, `BlockState` |
| `TileState` | `block_entity`, `merge_block_entity` |
| `World` (time, weather, game rules, border) | `World`, `WorldMut` |
| `WorldCreator` | `World::create` |
| `ChunkGenerator`, `BlockPopulator` | `slots::generator`, `slots::populator` |
| `ItemStack`, `ItemMeta`, data components | `ItemStack` with `ItemMeta`, components and persistent data |
| `Inventory`, custom inventories | `slot`, `set_slot`, `give`, `Menu` |
| `Scoreboard` (main), `Objective`, `Team`, `KeyedBossBar` | `scoreboard::Objective`, `scoreboard::Team`, `bossbar::KeyedBossBar` |
| `getNewScoreboard`, `Bukkit.createBossBar`, a boss's bar | `scoreboard::Board`, `bossbar::BossBar`, `ctx.entity(e).boss_bar()` |
| `Player.setWorldBorder`, `sendHurtAnimation`, `unlistPlayer`, `storeCookie`, `sendLinks`, packet holograms and NPCs | `raw::client`; `PlayerView`, `FakeEntity`, `TabEntry` ([Client views](plugins-packets.md#client-views)) |
| `ServicesManager` | `provide_service`, `find_service` |
| Vault `Economy`, `Chat`, `Permission` groups; PlaceholderAPI; WorldGuard queries | `services::Economy`, `services::Groups`, `services::resolve_placeholders`, `services::may` ([Standard contracts](plugins-providers.md#standard-contracts)) |
| ProtocolLib, PacketEvents | `network::listen`, transactions |
| Adventure components, MiniMessage, `LegacyComponentSerializer` | `Component`, `Text::mini` / `text!`, `Text::legacy` |
| Adventure's `GlobalTranslator`, `TranslationStore` (the plugin's own translation keys) | `lang/<locale>.json` in the package or `hybrid_plugin::translations::register`; the server renders the keys per player like Paper, `translations::pattern` for item texts ([Plugin translations](plugins.md#plugin-translations)) |
| `Player.playSound`, `World.playSound`, `stopSound`, `setResourcePack`, `addResourcePack` | `Player::sound`, `raw::worlds::play_sound`, `Player::stop_sound`, `raw::players::push_resource_pack`, `pop_resource_pack` |
| `Jukebox`, `JukeboxSong`, custom music discs | A data pack `jukebox_song` in the plugin package, the item's `minecraft:jukebox_playable` component, the sound in a resource pack ([Custom music discs](plugins-items.md#custom-music-discs)) |
| `StructureManager`, `Structure.place`, `fill` | `raw::structures` ([Structure templates](plugins-worlds.md#structure-templates)) |
| `Player.displayName`, `playerListName` | `Player::display_name`, `set_display_name`, `list_name`, `set_list_name` ([Names](plugins-items.md#names-message-of-the-day-and-server-version)) |
| `Server.getTPS`, `getAverageTickTime`; memory and CPU use | `server::stats`, `server::resources` ([Tick times, memory and CPU use](plugins-items.md#tick-times-memory-and-cpu-use)) |
| `Bukkit.getMinecraftVersion`, `getName`, `getVersion`, `motd` | `server::version`, `server::motd` |
| `PaperServerListPingEvent` | `event::ServerListPing` |
| `AsyncPlayerConnectionConfigureEvent` with `sendResourcePacks` | `event::PlayerConfigure`, `add_resource_pack` |
| `AsyncTabCompleteEvent`, `TabCompleteEvent` | `event::TabComplete`; `command_flag::ASYNC_SUGGEST` |
| `ServerTickStartEvent`, `ServerTickEndEvent` | `event::TickStart`, `event::TickEnd` |
| `PluginEnableEvent`, `PluginDisableEvent` | `event::PluginEnable`, `event::PluginDisable` |
| `ServerResourcesReloadedEvent` | `event::ResourcesReloaded` |
| `EntitiesLoadEvent`, `EntitiesUnloadEvent` | `event::EntitiesLoad`, `event::EntitiesUnload` |
| `PlayerEditBookEvent`, `PlayerHarvestBlockEvent`, `PlayerItemFrameChangeEvent` | `event::PlayerEditBook`, `event::PlayerHarvestBlock`, `event::PlayerItemFrameChange` |
| `PlayerPickBlockEvent`, `PlayerPickEntityEvent` | `event::PlayerPickBlock`, `event::PlayerPickEntity` |
| `PlayerTrackEntityEvent`, `PlayerUntrackEntityEvent` | `event::PlayerTrackEntity`, `event::PlayerUntrackEntity` |
| `PermissionAttachment` | `raw::commands::grant`, `revoke`; `event::PermissionsChanged` |
| `Player.retrieveCookie` | `raw::client::request_cookie`, `event::CookieResponse` |
| `Audience.sendMessage(message, ChatType.Bound)`, `deleteMessage` | `raw::players::send_chat`, `delete_chat` |
| `Toast` (Adventure), `UnsafeValues` toasts | `raw::advancements::toast` |
| `DatapackRegistrar` (a data pack shipped in the plugin) | `pack.mcmeta` and `data/` in the plugin package ([Plugin data packs](plugins.md#plugin-data-packs)) |

Villager trades are no API of their own yet; the Open Bukkit Layer covers them for Paper
plugins.
