/* The Hybrid plugin ABI 1.3, generated from hybrid-abi. Do not edit. */
/* SPDX-License-Identifier: Apache-2.0 */
/* Building a plugin with an AI agent? Start with
   https://github.com/seawye/hybrid/blob/dev/docs/plugins-agents.md */
#ifndef HYBRID_H
#define HYBRID_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct SoulContext SoulContext;
typedef struct SoulStr SoulStr;
typedef struct SoulBytes SoulBytes;
typedef struct SoulStrBuf SoulStrBuf;
typedef struct SoulUuid SoulUuid;
typedef struct SoulBlockPos SoulBlockPos;
typedef struct SoulVec3 SoulVec3;
typedef struct SoulBlockBox SoulBlockBox;
typedef struct SoulAabb SoulAabb;
typedef struct SoulEventHeader SoulEventHeader;
typedef struct SoulByteSink SoulByteSink;
typedef struct SoulWorldHandle SoulWorldHandle;
typedef struct SoulText SoulText;
typedef struct SoulLocation SoulLocation;
typedef struct SoulValue SoulValue;
typedef struct SoulOwner SoulOwner;
typedef struct SoulDataValue SoulDataValue;
typedef struct SoulTextOut SoulTextOut;
typedef struct SoulItemsOut SoulItemsOut;
typedef struct SoulPluginInfo SoulPluginInfo;
typedef struct SoulHostRoot SoulHostRoot;
typedef struct SoulPluginEntry SoulPluginEntry;
typedef struct SoulServiceInfo SoulServiceInfo;
typedef struct SoulRegistryModifierSpec SoulRegistryModifierSpec;
typedef struct SoulEntityTypeInfo SoulEntityTypeInfo;
typedef struct SoulAttributeInfo SoulAttributeInfo;
typedef struct SoulBlockTypeInfo SoulBlockTypeInfo;
typedef struct SoulItemTypeInfo SoulItemTypeInfo;
typedef struct SoulGameInfo SoulGameInfo;
typedef struct SoulBlockStateInfo SoulBlockStateInfo;
typedef struct SoulSubscribeSpec SoulSubscribeSpec;
typedef struct SoulCustomEvent SoulCustomEvent;
typedef struct SoulPlayerJoinEvent SoulPlayerJoinEvent;
typedef struct SoulLoginEvent SoulLoginEvent;
typedef struct SoulPlayerConfigureEvent SoulPlayerConfigureEvent;
typedef struct SoulResourcePacksOut SoulResourcePacksOut;
typedef struct SoulPlayerTextEvent SoulPlayerTextEvent;
typedef struct SoulChatRendererOut SoulChatRendererOut;
typedef struct SoulChatRenderRequest SoulChatRenderRequest;
typedef struct SoulPlayerMove SoulPlayerMove;
typedef struct SoulPlayersMovedEvent SoulPlayersMovedEvent;
typedef struct SoulPlayerMoveEvent SoulPlayerMoveEvent;
typedef struct SoulPlayerTeleportEvent SoulPlayerTeleportEvent;
typedef struct SoulInteractEvent SoulInteractEvent;
typedef struct SoulInteractEntityEvent SoulInteractEntityEvent;
typedef struct SoulPlayerItemEvent SoulPlayerItemEvent;
typedef struct SoulPlayerToggleEvent SoulPlayerToggleEvent;
typedef struct SoulItemHeldEvent SoulItemHeldEvent;
typedef struct SoulKickEvent SoulKickEvent;
typedef struct SoulStatisticEvent SoulStatisticEvent;
typedef struct SoulResourcePackEvent SoulResourcePackEvent;
typedef struct SoulSwapHandsEvent SoulSwapHandsEvent;
typedef struct SoulExpChangeEvent SoulExpChangeEvent;
typedef struct SoulLaunchProjectileEvent SoulLaunchProjectileEvent;
typedef struct SoulFishEvent SoulFishEvent;
typedef struct SoulPlayerBlockEvent SoulPlayerBlockEvent;
typedef struct SoulPlayerDeathEvent SoulPlayerDeathEvent;
typedef struct SoulPlayerWorldEvent SoulPlayerWorldEvent;
typedef struct SoulRespawnLocationEvent SoulRespawnLocationEvent;
typedef struct SoulGameModeEvent SoulGameModeEvent;
typedef struct SoulAdvancementEvent SoulAdvancementEvent;
typedef struct SoulPluginMessageEvent SoulPluginMessageEvent;
typedef struct SoulCustomClickEvent SoulCustomClickEvent;
typedef struct SoulFoodLevelEvent SoulFoodLevelEvent;
typedef struct SoulBucketEvent SoulBucketEvent;
typedef struct SoulLocaleChangeEvent SoulLocaleChangeEvent;
typedef struct SoulPickupArrowEvent SoulPickupArrowEvent;
typedef struct SoulEggThrowEvent SoulEggThrowEvent;
typedef struct SoulRecipeBookClickEvent SoulRecipeBookClickEvent;
typedef struct SoulAdvancementCriterionEvent SoulAdvancementCriterionEvent;
typedef struct SoulTabCompleteEvent SoulTabCompleteEvent;
typedef struct SoulEditBookEvent SoulEditBookEvent;
typedef struct SoulHarvestBlockEvent SoulHarvestBlockEvent;
typedef struct SoulItemFrameChangeEvent SoulItemFrameChangeEvent;
typedef struct SoulCookieEvent SoulCookieEvent;
typedef struct SoulPermissionsEvent SoulPermissionsEvent;
typedef struct SoulTrackEntityEvent SoulTrackEntityEvent;
typedef struct SoulPickItemEvent SoulPickItemEvent;
typedef struct SoulEntityDamageEvent SoulEntityDamageEvent;
typedef struct SoulEntityDeathEvent SoulEntityDeathEvent;
typedef struct SoulEntityDyingEvent SoulEntityDyingEvent;
typedef struct SoulEntitySpawnEvent SoulEntitySpawnEvent;
typedef struct SoulEntityDropsEvent SoulEntityDropsEvent;
typedef struct SoulEntityTargetEvent SoulEntityTargetEvent;
typedef struct SoulExplodeEvent SoulExplodeEvent;
typedef struct SoulPickupEvent SoulPickupEvent;
typedef struct SoulTameEvent SoulTameEvent;
typedef struct SoulBreedEvent SoulBreedEvent;
typedef struct SoulPortalEvent SoulPortalEvent;
typedef struct SoulTransformEvent SoulTransformEvent;
typedef struct SoulEntityEvent SoulEntityEvent;
typedef struct SoulSheepDyeEvent SoulSheepDyeEvent;
typedef struct SoulEntityDropItemEvent SoulEntityDropItemEvent;
typedef struct SoulAttributeChangeEvent SoulAttributeChangeEvent;
typedef struct SoulProjectileLaunchEvent SoulProjectileLaunchEvent;
typedef struct SoulProjectileHitEvent SoulProjectileHitEvent;
typedef struct SoulVehicleEvent SoulVehicleEvent;
typedef struct SoulRegainHealthEvent SoulRegainHealthEvent;
typedef struct SoulCombustEvent SoulCombustEvent;
typedef struct SoulShootBowEvent SoulShootBowEvent;
typedef struct SoulLoadCrossbowEvent SoulLoadCrossbowEvent;
typedef struct SoulChangeBlockEvent SoulChangeBlockEvent;
typedef struct SoulPotionSplashEvent SoulPotionSplashEvent;
typedef struct SoulEquipmentChange SoulEquipmentChange;
typedef struct SoulEquipmentChangeEvent SoulEquipmentChangeEvent;
typedef struct SoulExhaustionEvent SoulExhaustionEvent;
typedef struct SoulItemDamageEvent SoulItemDamageEvent;
typedef struct SoulEntityItemEvent SoulEntityItemEvent;
typedef struct SoulItemMendEvent SoulItemMendEvent;
typedef struct SoulLevelChangeEvent SoulLevelChangeEvent;
typedef struct SoulEntityToggleEvent SoulEntityToggleEvent;
typedef struct SoulMergeEvent SoulMergeEvent;
typedef struct SoulPreSpawnEvent SoulPreSpawnEvent;
typedef struct SoulPotionEffectEvent SoulPotionEffectEvent;
typedef struct SoulActionEvent SoulActionEvent;
typedef struct SoulBlockDropEvent SoulBlockDropEvent;
typedef struct SoulBlockChangeEvent SoulBlockChangeEvent;
typedef struct SoulFluidFlowEvent SoulFluidFlowEvent;
typedef struct SoulIgniteEvent SoulIgniteEvent;
typedef struct SoulStructureGrowEvent SoulStructureGrowEvent;
typedef struct SoulPistonEvent SoulPistonEvent;
typedef struct SoulSignChangeEvent SoulSignChangeEvent;
typedef struct SoulDispenseEvent SoulDispenseEvent;
typedef struct SoulRedstoneEvent SoulRedstoneEvent;
typedef struct SoulNotePlayEvent SoulNotePlayEvent;
typedef struct SoulBellRingEvent SoulBellRingEvent;
typedef struct SoulBellResonateEvent SoulBellResonateEvent;
typedef struct SoulTntPrimeEvent SoulTntPrimeEvent;
typedef struct SoulSpongeAbsorbEvent SoulSpongeAbsorbEvent;
typedef struct SoulCauldronEvent SoulCauldronEvent;
typedef struct SoulPhysicsEvent SoulPhysicsEvent;
typedef struct SoulPhysicsBatchEvent SoulPhysicsBatchEvent;
typedef struct SoulPhysicsEntry SoulPhysicsEntry;
typedef struct SoulBlockDamageEvent SoulBlockDamageEvent;
typedef struct SoulCanBuildEvent SoulCanBuildEvent;
typedef struct SoulDispenseEntityEvent SoulDispenseEntityEvent;
typedef struct SoulLootEvent SoulLootEvent;
typedef struct SoulGameSignalEvent SoulGameSignalEvent;
typedef struct SoulEntityBlockFormEvent SoulEntityBlockFormEvent;
typedef struct SoulSculkBloomEvent SoulSculkBloomEvent;
typedef struct SoulBlockItemEvent SoulBlockItemEvent;
typedef struct SoulPlayerBlockChangeEvent SoulPlayerBlockChangeEvent;
typedef struct SoulBeaconApplyEvent SoulBeaconApplyEvent;
typedef struct SoulBlockBreakBlockEvent SoulBlockBreakBlockEvent;
typedef struct SoulBreakProgressEvent SoulBreakProgressEvent;
typedef struct SoulPreDispenseEvent SoulPreDispenseEvent;
typedef struct SoulShearBlockEvent SoulShearBlockEvent;
typedef struct SoulTargetHitEvent SoulTargetHitEvent;
typedef struct SoulBlockDestroyEvent SoulBlockDestroyEvent;
typedef struct SoulCompostEvent SoulCompostEvent;
typedef struct SoulBlockGameEvent SoulBlockGameEvent;
typedef struct SoulMenuLockEvent SoulMenuLockEvent;
typedef struct SoulMenuEvent SoulMenuEvent;
typedef struct SoulClickEvent SoulClickEvent;
typedef struct SoulDragEvent SoulDragEvent;
typedef struct SoulCraftPrepareEvent SoulCraftPrepareEvent;
typedef struct SoulCraftEvent SoulCraftEvent;
typedef struct SoulAnvilPrepareEvent SoulAnvilPrepareEvent;
typedef struct SoulSmeltEvent SoulSmeltEvent;
typedef struct SoulFuelBurnEvent SoulFuelBurnEvent;
typedef struct SoulFurnaceExtractEvent SoulFurnaceExtractEvent;
typedef struct SoulItemMoveEvent SoulItemMoveEvent;
typedef struct SoulEnchantEvent SoulEnchantEvent;
typedef struct SoulBrewEvent SoulBrewEvent;
typedef struct SoulResultPrepareEvent SoulResultPrepareEvent;
typedef struct SoulEnchantOffer SoulEnchantOffer;
typedef struct SoulEnchantPrepareEvent SoulEnchantPrepareEvent;
typedef struct SoulCookStartEvent SoulCookStartEvent;
typedef struct SoulBrewFuelEvent SoulBrewFuelEvent;
typedef struct SoulContainerPickupEvent SoulContainerPickupEvent;
typedef struct SoulHopperSearchEvent SoulHopperSearchEvent;
typedef struct SoulCrafterCraftEvent SoulCrafterCraftEvent;
typedef struct SoulCreativeSlotEvent SoulCreativeSlotEvent;
typedef struct SoulTradeSelectEvent SoulTradeSelectEvent;
typedef struct SoulPlayerTradeEvent SoulPlayerTradeEvent;
typedef struct SoulTradeEvent SoulTradeEvent;
typedef struct SoulSlotChangeEvent SoulSlotChangeEvent;
typedef struct SoulRecipeDiscoverEvent SoulRecipeDiscoverEvent;
typedef struct SoulMenuSelectEvent SoulMenuSelectEvent;
typedef struct SoulBeaconEffectEvent SoulBeaconEffectEvent;
typedef struct SoulBundleSelectEvent SoulBundleSelectEvent;
typedef struct SoulAnvilDamageEvent SoulAnvilDamageEvent;
typedef struct SoulLecternEvent SoulLecternEvent;
typedef struct SoulVehicleDamageEvent SoulVehicleDamageEvent;
typedef struct SoulVehicleMoveEvent SoulVehicleMoveEvent;
typedef struct SoulVehicleBlockEvent SoulVehicleBlockEvent;
typedef struct SoulVehicleCollisionEvent SoulVehicleCollisionEvent;
typedef struct SoulChunkEvent SoulChunkEvent;
typedef struct SoulStructureGenerateEvent SoulStructureGenerateEvent;
typedef struct SoulStructuresLocateEvent SoulStructuresLocateEvent;
typedef struct SoulChunksSavedEvent SoulChunksSavedEvent;
typedef struct SoulWorldEvent SoulWorldEvent;
typedef struct SoulWeatherChangeEvent SoulWeatherChangeEvent;
typedef struct SoulTimeSkipEvent SoulTimeSkipEvent;
typedef struct SoulPortalCreateEvent SoulPortalCreateEvent;
typedef struct SoulWorldLoadEvent SoulWorldLoadEvent;
typedef struct SoulOverloadEvent SoulOverloadEvent;
typedef struct SoulSpawnChangeEvent SoulSpawnChangeEvent;
typedef struct SoulDifficultyEvent SoulDifficultyEvent;
typedef struct SoulGameRuleEvent SoulGameRuleEvent;
typedef struct SoulBorderEvent SoulBorderEvent;
typedef struct SoulLightningEvent SoulLightningEvent;
typedef struct SoulRaidEvent SoulRaidEvent;
typedef struct SoulFormResponseEvent SoulFormResponseEvent;
typedef struct SoulChunkEntitiesEvent SoulChunkEntitiesEvent;
typedef struct SoulVoiceEvent SoulVoiceEvent;
typedef struct SoulClientOptionsEvent SoulClientOptionsEvent;
typedef struct SoulClientLoadedEvent SoulClientLoadedEvent;
typedef struct SoulInputEvent SoulInputEvent;
typedef struct SoulArmSwingEvent SoulArmSwingEvent;
typedef struct SoulUnknownEntityEvent SoulUnknownEntityEvent;
typedef struct SoulRecipeBookSettingsEvent SoulRecipeBookSettingsEvent;
typedef struct SoulConnectionCloseEvent SoulConnectionCloseEvent;
typedef struct SoulSpawnLocationEvent SoulSpawnLocationEvent;
typedef struct SoulServerCommandEvent SoulServerCommandEvent;
typedef struct SoulBlockCommandEvent SoulBlockCommandEvent;
typedef struct SoulUnknownCommandEvent SoulUnknownCommandEvent;
typedef struct SoulMaintenanceEvent SoulMaintenanceEvent;
typedef struct SoulRestartEvent SoulRestartEvent;
typedef struct SoulBackupEvent SoulBackupEvent;
typedef struct SoulPregenEvent SoulPregenEvent;
typedef struct SoulServerListPingEvent SoulServerListPingEvent;
typedef struct SoulTickEvent SoulTickEvent;
typedef struct SoulPluginStateEvent SoulPluginStateEvent;
typedef struct SoulReloadEvent SoulReloadEvent;
typedef struct SoulCommandNode SoulCommandNode;
typedef struct SoulCommandSpec SoulCommandSpec;
typedef struct SoulSender SoulSender;
typedef struct SoulCommandArg SoulCommandArg;
typedef struct SoulCommandInvocation SoulCommandInvocation;
typedef struct SoulCommandResult SoulCommandResult;
typedef struct SoulServerCommand SoulServerCommand;
typedef struct SoulSuggestRequest SoulSuggestRequest;
typedef struct SoulChatSpec SoulChatSpec;
typedef struct SoulTitleSpec SoulTitleSpec;
typedef struct SoulSoundSpec SoulSoundSpec;
typedef struct SoulParticleSpec SoulParticleSpec;
typedef struct SoulPlayerInfo SoulPlayerInfo;
typedef struct SoulClientInfo SoulClientInfo;
typedef struct SoulPlayerState SoulPlayerState;
typedef struct SoulBlockChange SoulBlockChange;
typedef struct SoulSignSpec SoulSignSpec;
typedef struct SoulEquipmentItem SoulEquipmentItem;
typedef struct SoulResourcePackSpec SoulResourcePackSpec;
typedef struct SoulPlayTimes SoulPlayTimes;
typedef struct SoulPlayerPosition SoulPlayerPosition;
typedef struct SoulClickCallbackSpec SoulClickCallbackSpec;
typedef struct SoulKnownPlayer SoulKnownPlayer;
typedef struct SoulTeamInfo SoulTeamInfo;
typedef struct SoulObjectiveInfo SoulObjectiveInfo;
typedef struct SoulScoreInfo SoulScoreInfo;
typedef struct SoulBossBarState SoulBossBarState;
typedef struct SoulBossBarInfo SoulBossBarInfo;
typedef struct SoulEntityBarState SoulEntityBarState;
typedef struct SoulEntityBarInfo SoulEntityBarInfo;
typedef struct SoulServerStats SoulServerStats;
typedef struct SoulTickWindowStats SoulTickWindowStats;
typedef struct SoulServerVersion SoulServerVersion;
typedef struct SoulServerResources SoulServerResources;
typedef struct SoulAccessEntry SoulAccessEntry;
typedef struct SoulDamageSpec SoulDamageSpec;
typedef struct SoulSpawnSpec SoulSpawnSpec;
typedef struct SoulEntityInfo SoulEntityInfo;
typedef struct SoulAttributeValue SoulAttributeValue;
typedef struct SoulAttributeModifier SoulAttributeModifier;
typedef struct SoulEffectSpec SoulEffectSpec;
typedef struct SoulActionSpec SoulActionSpec;
typedef struct SoulGoalMob SoulGoalMob;
typedef struct SoulGoalAction SoulGoalAction;
typedef struct SoulGoalSpec SoulGoalSpec;
typedef struct SoulNpcSpec SoulNpcSpec;
typedef struct SoulContextGoalSpec SoulContextGoalSpec;
typedef struct SoulGoalInfo SoulGoalInfo;
typedef struct SoulPathPoint SoulPathPoint;
typedef struct SoulWorldCreate SoulWorldCreate;
typedef struct SoulWorldInfo SoulWorldInfo;
typedef struct SoulWeatherInfo SoulWeatherInfo;
typedef struct SoulBorderInfo SoulBorderInfo;
typedef struct SoulExplosionSpec SoulExplosionSpec;
typedef struct SoulRaySpec SoulRaySpec;
typedef struct SoulRayHit SoulRayHit;
typedef struct SoulFeatureSpec SoulFeatureSpec;
typedef struct SoulFeatureBlock SoulFeatureBlock;
typedef struct SoulStructureHit SoulStructureHit;
typedef struct SoulDragonFightInfo SoulDragonFightInfo;
typedef struct SoulMoveQuery SoulMoveQuery;
typedef struct SoulMoveResult SoulMoveResult;
typedef struct SoulBiomeSearch SoulBiomeSearch;
typedef struct SoulBiomeHit SoulBiomeHit;
typedef struct SoulPoiHit SoulPoiHit;
typedef struct SoulClockInfo SoulClockInfo;
typedef struct SoulBroadcast SoulBroadcast;
typedef struct SoulLight SoulLight;
typedef struct SoulBlockActionSpec SoulBlockActionSpec;
typedef struct SoulBlockUpdate SoulBlockUpdate;
typedef struct SoulReadKey SoulReadKey;
typedef struct SoulBellState SoulBellState;
typedef struct SoulChunkSection SoulChunkSection;
typedef struct SoulChunkData SoulChunkData;
typedef struct SoulChunkRequestSpec SoulChunkRequestSpec;
typedef struct SoulStructureRef SoulStructureRef;
typedef struct SoulHolder SoulHolder;
typedef struct SoulMerchantOffer SoulMerchantOffer;
typedef struct SoulSlotItem SoulSlotItem;
typedef struct SoulSlotContent SoulSlotContent;
typedef struct SoulMenuSpec SoulMenuSpec;
typedef struct SoulMerchantMenuInfo SoulMerchantMenuInfo;
typedef struct SoulAnvilState SoulAnvilState;
typedef struct SoulMenuTarget SoulMenuTarget;
typedef struct SoulRecipeChoice SoulRecipeChoice;
typedef struct SoulRecipeIngredient SoulRecipeIngredient;
typedef struct SoulPatternKey SoulPatternKey;
typedef struct SoulRecipe SoulRecipe;
typedef struct SoulToastSpec SoulToastSpec;
typedef struct SoulAdvancementDisplay SoulAdvancementDisplay;
typedef struct SoulAdvancementRequirement SoulAdvancementRequirement;
typedef struct SoulAdvancementInfo SoulAdvancementInfo;
typedef struct SoulCriterionProgress SoulCriterionProgress;
typedef struct SoulTaskSpec SoulTaskSpec;
typedef struct SoulPacketSpec SoulPacketSpec;
typedef struct SoulPacketOut SoulPacketOut;
typedef struct SoulPacketEvent SoulPacketEvent;
typedef struct SoulTransactionSpec SoulTransactionSpec;
typedef struct SoulTransactionEvent SoulTransactionEvent;
typedef struct SoulHttpSpec SoulHttpSpec;
typedef struct SoulHttpEvent SoulHttpEvent;
typedef struct SoulGenWorld SoulGenWorld;
typedef struct SoulGenStepMask SoulGenStepMask;
typedef struct SoulGenChunk SoulGenChunk;
typedef struct SoulGenBlockEntity SoulGenBlockEntity;
typedef struct SoulGeneratorSpec SoulGeneratorSpec;
typedef struct SoulGenCarverRule SoulGenCarverRule;
typedef struct SoulGenFeatureRule SoulGenFeatureRule;
typedef struct SoulDensityFunctionSpec SoulDensityFunctionSpec;
typedef struct SoulDensityInstance SoulDensityInstance;
typedef struct SoulDensityGrid SoulDensityGrid;
typedef struct SoulGenDensity SoulGenDensity;
typedef struct SoulPopulatorSpec SoulPopulatorSpec;
typedef struct SoulPlayerDataWorld SoulPlayerDataWorld;
typedef struct SoulPlayerDataSpec SoulPlayerDataSpec;
typedef struct SoulHostedPlugin SoulHostedPlugin;
typedef struct SoulChildPlugin SoulChildPlugin;
typedef struct SoulHangReport SoulHangReport;
typedef struct SoulBedrockPlayer SoulBedrockPlayer;
typedef struct SoulLootParams SoulLootParams;
typedef struct SoulRaidInfo SoulRaidInfo;
typedef struct SoulMapInfo SoulMapInfo;
typedef struct SoulStructureTransformer SoulStructureTransformer;
typedef struct SoulBarSpec SoulBarSpec;
typedef struct SoulObjectiveSpec SoulObjectiveSpec;
typedef struct SoulScoreSpec SoulScoreSpec;
typedef struct SoulTeamSpec SoulTeamSpec;
typedef struct SoulClientBorder SoulClientBorder;
typedef struct SoulAnimationSpec SoulAnimationSpec;
typedef struct SoulLevelEventSpec SoulLevelEventSpec;
typedef struct SoulLookSpec SoulLookSpec;
typedef struct SoulShownEffect SoulShownEffect;
typedef struct SoulFakeEntitySpec SoulFakeEntitySpec;
typedef struct SoulTabEntry SoulTabEntry;
typedef struct SoulMapCursor SoulMapCursor;
typedef struct SoulMapUpdate SoulMapUpdate;
typedef struct SoulServerLink SoulServerLink;
typedef struct SoulPlaceSpec SoulPlaceSpec;
typedef struct SoulTemplateInfo SoulTemplateInfo;
typedef struct SoulTrimWorld SoulTrimWorld;
typedef struct SoulTrimRegion SoulTrimRegion;
typedef struct SoulTrimChunk SoulTrimChunk;
typedef struct SoulTrimArea SoulTrimArea;
typedef struct SoulTrimRemoved SoulTrimRemoved;
typedef struct SoulTrimRestored SoulTrimRestored;
typedef struct SoulTrimRun SoulTrimRun;
typedef struct SoulPlaceholderSpec SoulPlaceholderSpec;
typedef struct SoulEconomySpec SoulEconomySpec;
typedef struct SoulEconomyResult SoulEconomyResult;
typedef struct SoulGroupsSpec SoulGroupsSpec;
typedef struct SoulGroupsListener SoulGroupsListener;
typedef struct SoulProtectionQuery SoulProtectionQuery;
typedef struct SoulProtectionSpec SoulProtectionSpec;
typedef struct SoulServiceProvider SoulServiceProvider;
typedef struct SoulAudioSpec SoulAudioSpec;
typedef struct SoulAudioChannelSpec SoulAudioChannelSpec;
typedef struct SoulAudioCategorySpec SoulAudioCategorySpec;
typedef struct SoulAudioVoiceState SoulAudioVoiceState;
typedef struct SoulFakePlayerSpec SoulFakePlayerSpec;
typedef struct SoulLifecycle SoulLifecycle;
typedef struct SoulData SoulData;
typedef struct SoulEvents SoulEvents;
typedef struct SoulCommands SoulCommands;
typedef struct SoulPlayers SoulPlayers;
typedef struct SoulScoreboard SoulScoreboard;
typedef struct SoulBossBars SoulBossBars;
typedef struct SoulServer SoulServer;
typedef struct SoulEntities SoulEntities;
typedef struct SoulAi SoulAi;
typedef struct SoulWorlds SoulWorlds;
typedef struct SoulBlocks SoulBlocks;
typedef struct SoulChunks SoulChunks;
typedef struct SoulItems SoulItems;
typedef struct SoulInventories SoulInventories;
typedef struct SoulMenuTargets SoulMenuTargets;
typedef struct SoulMenuStorage SoulMenuStorage;
typedef struct SoulRecipes SoulRecipes;
typedef struct SoulAdvancements SoulAdvancements;
typedef struct SoulScheduler SoulScheduler;
typedef struct SoulNetwork SoulNetwork;
typedef struct SoulSlots SoulSlots;
typedef struct SoulHosting SoulHosting;
typedef struct SoulBedrock SoulBedrock;
typedef struct SoulLoot SoulLoot;
typedef struct SoulRaids SoulRaids;
typedef struct SoulMaps SoulMaps;
typedef struct SoulWorldgen SoulWorldgen;
typedef struct SoulClient SoulClient;
typedef struct SoulStructures SoulStructures;
typedef struct SoulTrim SoulTrim;
typedef struct SoulServices SoulServices;
typedef struct SoulAudio SoulAudio;
typedef struct SoulFakePlayers SoulFakePlayers;
typedef struct SoulTranslations SoulTranslations;

/**
 * Result of a call: `status::OK` or an error code of `status`.
 */
typedef int32_t SoulStatus;

/**
 * Identifies the calling plugin in host calls; the host passes it to `load`.
 */
typedef uint32_t SoulPluginId;

/**
 * A boolean: 0 or 1.
 */
typedef uint32_t SoulBool;

/**
 * A run-scoped number for a name of a registry entry (block, item, entity type, effect,
 * attribute, damage type, biome, ...): the same name gives the same key in every
 * plugin until the server stops. 0 is no key (`key::NONE`).
 */
typedef uint32_t SoulKey;

/**
 * A run-scoped numeric block state id (`block_state::NONE` for none).
 */
typedef uint32_t SoulBlockState;

/**
 * An item stack owned by the host (`item_stack::EMPTY` is the empty stack). Handles
 * a plugin creates or gets as results are its own until it releases them
 * (`items.release`); handles in event records are borrowed for the call.
 */
typedef uint64_t SoulItemStack;

/** An array the caller passes. */
typedef struct SoulItems_AdvancementRequirement { const SoulAdvancementRequirement *ptr; size_t len; } SoulItems_AdvancementRequirement;

/** An array the caller passes. */
typedef struct SoulItems_BlockBox { const SoulBlockBox *ptr; size_t len; } SoulItems_BlockBox;

/** An array the caller passes. */
typedef struct SoulItems_BlockChange { const SoulBlockChange *ptr; size_t len; } SoulItems_BlockChange;

/** An array the caller passes. */
typedef struct SoulItems_BlockPos { const SoulBlockPos *ptr; size_t len; } SoulItems_BlockPos;

/** An array the caller passes. */
typedef struct SoulItems_BlockState { const SoulBlockState *ptr; size_t len; } SoulItems_BlockState;

/** An array the caller passes. */
typedef struct SoulItems_CommandArg { const SoulCommandArg *ptr; size_t len; } SoulItems_CommandArg;

/** An array the caller passes. */
typedef struct SoulItems_CommandNode { const SoulCommandNode *ptr; size_t len; } SoulItems_CommandNode;

/** An array the caller passes. */
typedef struct SoulItems_EquipmentChange { const SoulEquipmentChange *ptr; size_t len; } SoulItems_EquipmentChange;

/** An array the caller passes. */
typedef struct SoulItems_EquipmentItem { const SoulEquipmentItem *ptr; size_t len; } SoulItems_EquipmentItem;

/** An array the caller passes. */
typedef struct SoulItems_GenBlockEntity { const SoulGenBlockEntity *ptr; size_t len; } SoulItems_GenBlockEntity;

/** An array the caller passes. */
typedef struct SoulItems_GenChunk { const SoulGenChunk *ptr; size_t len; } SoulItems_GenChunk;

/** An array the caller passes. */
typedef struct SoulItems_HostedPlugin { const SoulHostedPlugin *ptr; size_t len; } SoulItems_HostedPlugin;

/** An array the caller passes. */
typedef struct SoulItems_ItemStack { const SoulItemStack *ptr; size_t len; } SoulItems_ItemStack;

/** An array the caller passes. */
typedef struct SoulItems_Key { const SoulKey *ptr; size_t len; } SoulItems_Key;

/** An array the caller passes. */
typedef struct SoulItems_MapCursor { const SoulMapCursor *ptr; size_t len; } SoulItems_MapCursor;

/** An array the caller passes. */
typedef struct SoulItems_MerchantOffer { const SoulMerchantOffer *ptr; size_t len; } SoulItems_MerchantOffer;

/** An array the caller passes. */
typedef struct SoulItems_PatternKey { const SoulPatternKey *ptr; size_t len; } SoulItems_PatternKey;

/** An array the caller passes. */
typedef struct SoulItems_PlayerMove { const SoulPlayerMove *ptr; size_t len; } SoulItems_PlayerMove;

/** An array the caller passes. */
typedef struct SoulItems_RecipeChoice { const SoulRecipeChoice *ptr; size_t len; } SoulItems_RecipeChoice;

/** An array the caller passes. */
typedef struct SoulItems_RecipeIngredient { const SoulRecipeIngredient *ptr; size_t len; } SoulItems_RecipeIngredient;

/** An array the caller passes. */
typedef struct SoulItems_ServerLink { const SoulServerLink *ptr; size_t len; } SoulItems_ServerLink;

/** An array the caller passes. */
typedef struct SoulItems_SlotContent { const SoulSlotContent *ptr; size_t len; } SoulItems_SlotContent;

/** An array the caller passes. */
typedef struct SoulItems_SlotItem { const SoulSlotItem *ptr; size_t len; } SoulItems_SlotItem;

/** An array the caller passes. */
typedef struct SoulItems_Str { const SoulStr *ptr; size_t len; } SoulItems_Str;

/** An array the caller passes. */
typedef struct SoulItems_Text { const SoulText *ptr; size_t len; } SoulItems_Text;

/** An array the caller passes. */
typedef struct SoulItems_Uuid { const SoulUuid *ptr; size_t len; } SoulItems_Uuid;

/** An array the caller passes. */
typedef struct SoulItems_i32 { const int32_t *ptr; size_t len; } SoulItems_i32;

/** An array the caller passes. */
typedef struct SoulItems_i64 { const int64_t *ptr; size_t len; } SoulItems_i64;

/** An array the caller passes. */
typedef struct SoulItems_u32 { const uint32_t *ptr; size_t len; } SoulItems_u32;

/** An array the caller passes. */
typedef struct SoulItems_u64 { const uint64_t *ptr; size_t len; } SoulItems_u64;

/** An array the caller passes. */
typedef struct SoulItems_u8 { const uint8_t *ptr; size_t len; } SoulItems_u8;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_BlockState { SoulBlockState *ptr; size_t len; } SoulItemsMut_BlockState;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_Bool { SoulBool *ptr; size_t len; } SoulItemsMut_Bool;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_ChunkSection { SoulChunkSection *ptr; size_t len; } SoulItemsMut_ChunkSection;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_EnchantOffer { SoulEnchantOffer *ptr; size_t len; } SoulItemsMut_EnchantOffer;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_EntityInfo { SoulEntityInfo *ptr; size_t len; } SoulItemsMut_EntityInfo;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_ItemStack { SoulItemStack *ptr; size_t len; } SoulItemsMut_ItemStack;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_PhysicsEntry { SoulPhysicsEntry *ptr; size_t len; } SoulItemsMut_PhysicsEntry;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_SlotContent { SoulSlotContent *ptr; size_t len; } SoulItemsMut_SlotContent;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_Value { SoulValue *ptr; size_t len; } SoulItemsMut_Value;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_f32 { float *ptr; size_t len; } SoulItemsMut_f32;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_f64 { double *ptr; size_t len; } SoulItemsMut_f64;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_i32 { int32_t *ptr; size_t len; } SoulItemsMut_i32;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_u16 { uint16_t *ptr; size_t len; } SoulItemsMut_u16;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_u32 { uint32_t *ptr; size_t len; } SoulItemsMut_u32;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_u64 { uint64_t *ptr; size_t len; } SoulItemsMut_u64;

/** A caller-owned array the callee fills. */
typedef struct SoulItemsMut_u8 { uint8_t *ptr; size_t len; } SoulItemsMut_u8;

/** Receives a list one element after another. */
typedef struct SoulListSink_Aabb { uint32_t size; void *state; void (*push)(void *state, const SoulAabb *item); } SoulListSink_Aabb;

/** Receives a list one element after another. */
typedef struct SoulListSink_AdvancementInfo { uint32_t size; void *state; void (*push)(void *state, const SoulAdvancementInfo *item); } SoulListSink_AdvancementInfo;

/** Receives a list one element after another. */
typedef struct SoulListSink_AttributeModifier { uint32_t size; void *state; void (*push)(void *state, const SoulAttributeModifier *item); } SoulListSink_AttributeModifier;

/** Receives a list one element after another. */
typedef struct SoulListSink_BedrockPlayer { uint32_t size; void *state; void (*push)(void *state, const SoulBedrockPlayer *item); } SoulListSink_BedrockPlayer;

/** Receives a list one element after another. */
typedef struct SoulListSink_BossBarInfo { uint32_t size; void *state; void (*push)(void *state, const SoulBossBarInfo *item); } SoulListSink_BossBarInfo;

/** Receives a list one element after another. */
typedef struct SoulListSink_ClientInfo { uint32_t size; void *state; void (*push)(void *state, const SoulClientInfo *item); } SoulListSink_ClientInfo;

/** Receives a list one element after another. */
typedef struct SoulListSink_CriterionProgress { uint32_t size; void *state; void (*push)(void *state, const SoulCriterionProgress *item); } SoulListSink_CriterionProgress;

/** Receives a list one element after another. */
typedef struct SoulListSink_DataValue { uint32_t size; void *state; void (*push)(void *state, const SoulDataValue *item); } SoulListSink_DataValue;

/** Receives a list one element after another. */
typedef struct SoulListSink_EntityBarInfo { uint32_t size; void *state; void (*push)(void *state, const SoulEntityBarInfo *item); } SoulListSink_EntityBarInfo;

/** Receives a list one element after another. */
typedef struct SoulListSink_EntityInfo { uint32_t size; void *state; void (*push)(void *state, const SoulEntityInfo *item); } SoulListSink_EntityInfo;

/** Receives a list one element after another. */
typedef struct SoulListSink_FeatureBlock { uint32_t size; void *state; void (*push)(void *state, const SoulFeatureBlock *item); } SoulListSink_FeatureBlock;

/** Receives a list one element after another. */
typedef struct SoulListSink_GameInfo { uint32_t size; void *state; void (*push)(void *state, const SoulGameInfo *item); } SoulListSink_GameInfo;

/** Receives a list one element after another. */
typedef struct SoulListSink_GenCarverRule { uint32_t size; void *state; void (*push)(void *state, const SoulGenCarverRule *item); } SoulListSink_GenCarverRule;

/** Receives a list one element after another. */
typedef struct SoulListSink_GenDensity { uint32_t size; void *state; void (*push)(void *state, const SoulGenDensity *item); } SoulListSink_GenDensity;

/** Receives a list one element after another. */
typedef struct SoulListSink_GenFeatureRule { uint32_t size; void *state; void (*push)(void *state, const SoulGenFeatureRule *item); } SoulListSink_GenFeatureRule;

/** Receives a list one element after another. */
typedef struct SoulListSink_GoalInfo { uint32_t size; void *state; void (*push)(void *state, const SoulGoalInfo *item); } SoulListSink_GoalInfo;

/** Receives a list one element after another. */
typedef struct SoulListSink_ItemStack { uint32_t size; void *state; void (*push)(void *state, const SoulItemStack *item); } SoulListSink_ItemStack;

/** Receives a list one element after another. */
typedef struct SoulListSink_KnownPlayer { uint32_t size; void *state; void (*push)(void *state, const SoulKnownPlayer *item); } SoulListSink_KnownPlayer;

/** Receives a list one element after another. */
typedef struct SoulListSink_MerchantOffer { uint32_t size; void *state; void (*push)(void *state, const SoulMerchantOffer *item); } SoulListSink_MerchantOffer;

/** Receives a list one element after another. */
typedef struct SoulListSink_ObjectiveInfo { uint32_t size; void *state; void (*push)(void *state, const SoulObjectiveInfo *item); } SoulListSink_ObjectiveInfo;

/** Receives a list one element after another. */
typedef struct SoulListSink_PathPoint { uint32_t size; void *state; void (*push)(void *state, const SoulPathPoint *item); } SoulListSink_PathPoint;

/** Receives a list one element after another. */
typedef struct SoulListSink_PlayerPosition { uint32_t size; void *state; void (*push)(void *state, const SoulPlayerPosition *item); } SoulListSink_PlayerPosition;

/** Receives a list one element after another. */
typedef struct SoulListSink_PluginEntry { uint32_t size; void *state; void (*push)(void *state, const SoulPluginEntry *item); } SoulListSink_PluginEntry;

/** Receives a list one element after another. */
typedef struct SoulListSink_PoiHit { uint32_t size; void *state; void (*push)(void *state, const SoulPoiHit *item); } SoulListSink_PoiHit;

/** Receives a list one element after another. */
typedef struct SoulListSink_RaidInfo { uint32_t size; void *state; void (*push)(void *state, const SoulRaidInfo *item); } SoulListSink_RaidInfo;

/** Receives a list one element after another. */
typedef struct SoulListSink_Recipe { uint32_t size; void *state; void (*push)(void *state, const SoulRecipe *item); } SoulListSink_Recipe;

/** Receives a list one element after another. */
typedef struct SoulListSink_ScoreInfo { uint32_t size; void *state; void (*push)(void *state, const SoulScoreInfo *item); } SoulListSink_ScoreInfo;

/** Receives a list one element after another. */
typedef struct SoulListSink_ServerCommand { uint32_t size; void *state; void (*push)(void *state, const SoulServerCommand *item); } SoulListSink_ServerCommand;

/** Receives a list one element after another. */
typedef struct SoulListSink_ServerVersion { uint32_t size; void *state; void (*push)(void *state, const SoulServerVersion *item); } SoulListSink_ServerVersion;

/** Receives a list one element after another. */
typedef struct SoulListSink_ServiceProvider { uint32_t size; void *state; void (*push)(void *state, const SoulServiceProvider *item); } SoulListSink_ServiceProvider;

/** Receives a list one element after another. */
typedef struct SoulListSink_Str { uint32_t size; void *state; void (*push)(void *state, const SoulStr *item); } SoulListSink_Str;

/** Receives a list one element after another. */
typedef struct SoulListSink_StructureRef { uint32_t size; void *state; void (*push)(void *state, const SoulStructureRef *item); } SoulListSink_StructureRef;

/** Receives a list one element after another. */
typedef struct SoulListSink_TeamInfo { uint32_t size; void *state; void (*push)(void *state, const SoulTeamInfo *item); } SoulListSink_TeamInfo;

/** Receives a list one element after another. */
typedef struct SoulListSink_TrimArea { uint32_t size; void *state; void (*push)(void *state, const SoulTrimArea *item); } SoulListSink_TrimArea;

/** Receives a list one element after another. */
typedef struct SoulListSink_TrimChunk { uint32_t size; void *state; void (*push)(void *state, const SoulTrimChunk *item); } SoulListSink_TrimChunk;

/** Receives a list one element after another. */
typedef struct SoulListSink_TrimRegion { uint32_t size; void *state; void (*push)(void *state, const SoulTrimRegion *item); } SoulListSink_TrimRegion;

/** Receives a list one element after another. */
typedef struct SoulListSink_Uuid { uint32_t size; void *state; void (*push)(void *state, const SoulUuid *item); } SoulListSink_Uuid;

/** Receives a list one element after another. */
typedef struct SoulListSink_WorldHandle { uint32_t size; void *state; void (*push)(void *state, const SoulWorldHandle *item); } SoulListSink_WorldHandle;

/** Receives a list one element after another. */
typedef struct SoulListSink_WorldInfo { uint32_t size; void *state; void (*push)(void *state, const SoulWorldInfo *item); } SoulListSink_WorldInfo;

/** Receives a list one element after another. */
typedef struct SoulListSink_i64 { uint32_t size; void *state; void (*push)(void *state, const int64_t *item); } SoulListSink_i64;

/** Receives a list one element after another. */
typedef struct SoulListSink_u32 { uint32_t size; void *state; void (*push)(void *state, const uint32_t *item); } SoulListSink_u32;

/**
 * Receives bytes (copied by the receiver before it returns).
 */
typedef void (*SoulByteSinkFn)(void *state, SoulBytes data);

/**
 * The plugin's entry point, exported as `hybrid_plugin_abi`.
 */
typedef const SoulPluginInfo * (*SoulEntryFn)(void);

/**
 * `PluginInfo::load`: fetch interfaces, register commands, events and providers.
 */
typedef SoulStatus (*SoulLoadFn)(const SoulHostRoot *root, SoulPluginId plugin);

/**
 * `PluginInfo::enable` and `PluginInfo::disable`.
 */
typedef SoulStatus (*SoulLifecycleFn)(SoulContext *ctx);

/**
 * `PluginInfo::save_state`: writes the state to keep over a development reload.
 */
typedef SoulStatus (*SoulSaveStateFn)(const SoulByteSink *sink);

/**
 * `PluginInfo::restore_state`: takes over the state written by the previous build.
 */
typedef SoulStatus (*SoulRestoreStateFn)(SoulBytes state);

/**
 * Frees user data once the host no longer needs it, exactly once. A call that hands
 * user data over and fails never calls it: the caller keeps its data.
 */
typedef void (*SoulDropFn)(void *user);

/**
 * Replaces a text (copied by the receiver before it returns; `format` from
 * `text_format`).
 */
typedef void (*SoulTextSetFn)(void *state, SoulStr text, uint32_t format);

/**
 * Replaces a list of item stacks (the host copies the stacks before it returns).
 */
typedef void (*SoulItemsSetFn)(void *state, SoulItems_ItemStack items);

/**
 * Since 1.7. Changes an entry of a data-driven registry while the server loads its data
 * packs (`modify_registry`): `json` is the entry as merged from every pack; a handler
 * writes its replacement to `out` (an empty text: unchanged). An error status keeps
 * the entry.
 */
typedef SoulStatus (*SoulRegistryEntryFn)(void *user, SoulStr registry, SoulStr entry, SoulStr json, const SoulTextOut *out);

/**
 * An event handler; `event` points to the record of the event's kind.
 */
typedef SoulStatus (*SoulEventFn)(void *user, SoulContext *ctx, SoulEventHeader *event);

/**
 * Since 1.36. Renders a chat message for one viewer (`ChatRendererOut`): sets the
 * whole line the viewer sees through `out` (a JSON text component or plain text); a
 * viewer whose line is not set gets the server's.
 */
typedef SoulStatus (*SoulChatRenderFn)(void *user, SoulContext *ctx, const SoulChatRenderRequest *request, const SoulTextOut *out);

/**
 * Since 1.36. Sets the renderer of a chat message (`ChatRendererOut`); `ctx` is the
 * handler's context, `render` null removes it.
 */
typedef void (*SoulChatRendererSetFn)(void *state, SoulContext *ctx, SoulChatRenderFn render, void *user);

/**
 * Since 1.44. Offers a resource pack (`ResourcePacksOut`), with the fields of
 * `ResourcePackSpec` (`push_resource_pack`); the host copies them.
 * `crate::status::INVALID_ARGUMENT` for a missing or too long URL or a hash that is
 * no SHA-1, `crate::status::LIMIT` for more than 32 packs.
 */
typedef SoulStatus (*SoulResourcePackAddFn)(void *state, SoulUuid id, SoulStr url, SoulStr hash, SoulText prompt, SoulBool required);

/**
 * Runs a command; `result` receives the command's result value.
 */
typedef SoulStatus (*SoulCommandFn)(void *user, SoulContext *ctx, const SoulCommandInvocation *invocation, int32_t *result);

/**
 * Answers a custom suggestion provider of a command argument.
 */
typedef SoulStatus (*SoulSuggestFn)(void *user, SoulContext *ctx, const SoulSuggestRequest *request, const SoulListSink_Str *sink);

/**
 * Since 1.22. Runs when a player clicks a text with the action of a click callback
 * (`Players::click_callback`); `payload` is the click's payload as SNBT, empty
 * without one.
 */
typedef SoulStatus (*SoulClickCallbackFn)(void *user, SoulContext *ctx, SoulUuid player, SoulStr payload);

/**
 * Asks a plugin goal whether it should run (non-zero: yes).
 */
typedef SoulBool (*SoulGoalCheckFn)(void *user, const SoulGoalMob *mob);

/**
 * Starts or stops a plugin goal.
 */
typedef void (*SoulGoalFn)(void *user, const SoulGoalMob *mob);

/**
 * Ticks a plugin goal: it writes what the mob does to `action`.
 */
typedef void (*SoulGoalTickFn)(void *user, const SoulGoalMob *mob, SoulGoalAction *action);

/**
 * Since 1.1. `GoalCheckFn` of a goal with a context (`ContextGoalSpec`).
 */
typedef SoulBool (*SoulContextGoalCheckFn)(void *user, SoulContext *ctx, const SoulGoalMob *mob);

/**
 * Since 1.1. `GoalFn` of a goal with a context.
 */
typedef void (*SoulContextGoalFn)(void *user, SoulContext *ctx, const SoulGoalMob *mob);

/**
 * Since 1.1. `GoalTickFn` of a goal with a context.
 */
typedef void (*SoulContextGoalTickFn)(void *user, SoulContext *ctx, const SoulGoalMob *mob, SoulGoalAction *action);

/**
 * A scheduled task.
 */
typedef SoulStatus (*SoulTaskFn)(void *user, SoulContext *ctx);

/**
 * A packet listener; the event is valid for the call.
 */
typedef SoulStatus (*SoulPacketFn)(void *user, SoulContext *ctx, SoulPacketEvent *event);

/**
 * Replaces a packet's body (copied by the host before it returns);
 * `status::INVALID_ARGUMENT` for an empty or oversized body.
 */
typedef SoulStatus (*SoulPacketSetFn)(void *state, SoulBytes body);

/**
 * Puts a packet body before or after the packet a listener sees (`packet_place`).
 */
typedef SoulStatus (*SoulPacketInsertFn)(void *state, uint32_t place, SoulBytes body);

/**
 * Puts a transaction before or after the packet a listener sees (`packet_place`) and
 * writes its id.
 */
typedef SoulStatus (*SoulPacketTransactionFn)(void *state, uint32_t place, int32_t *id);

/**
 * A transaction handler: a client answered a transaction of the plugin.
 */
typedef SoulStatus (*SoulTransactionFn)(void *user, SoulContext *ctx, const SoulTransactionEvent *event);

/**
 * Since 1.5. An HTTP handler of the game port; the event is valid for the call.
 */
typedef SoulStatus (*SoulHttpFn)(void *user, SoulContext *ctx, const SoulHttpEvent *event);

/**
 * Creates the generator of one world; a null instance keeps the built-in generator (a
 * named generator: the world does not start).
 */
typedef SoulStatus (*SoulGeneratorCreateFn)(void *user, const SoulGenWorld *world, void **instance);

/**
 * Destroys a generator instance.
 */
typedef void (*SoulGeneratorDestroyFn)(void *instance);

/**
 * Writes the steps of a generator instance to `out`.
 */
typedef SoulStatus (*SoulGeneratorStepsFn)(void *instance, SoulGenStepMask *out);

/**
 * Runs the plugin's part of one generation step (`step`, one of `gen_step`) on a
 * batch of chunks.
 */
typedef SoulStatus (*SoulGeneratorStepFn)(void *instance, uint32_t step, SoulItems_GenChunk chunks);

/**
 * Since 1.3. Replaces the POPULATE call to `run_step`. Each synchronous sink write
 * on the calling thread adds one entity as UTF-8 SNBT with id and absolute Pos
 * inside a supplied area. The sink is valid only during the call.
 */
typedef SoulStatus (*SoulGeneratorPopulateFn)(void *instance, SoulItems_GenChunk chunks, const SoulByteSink *entities);

/**
 * Since 1.5. Like `GeneratorPopulateFn`, with the existing block entities of the
 * supplied areas. The records and their contents are read-only for the duration
 * of the callback. Reading a record requires no write to the sink.
 */
typedef SoulStatus (*SoulGeneratorPopulateDataFn)(void *instance, SoulItems_GenChunk chunks, SoulItems_GenBlockEntity blocks, const SoulByteSink *entities);

/**
 * Writes the biomes the plugin's biome step gives at `positions` to `out` (one
 * `GenWorld::biomes` id per position; `out` is pre-filled with the world's default
 * biome). Positions are the lowest corners of 4×4×4 cells, which the built-in
 * structures check (starts, stronghold rings) as Bukkit's custom biome source answers
 * them. Called from many threads at once.
 */
typedef SoulStatus (*SoulGeneratorBiomesFn)(void *instance, SoulItems_BlockPos positions, SoulItemsMut_u32 out);

/**
 * Since 1.10. Writes the column a new world's spawn search starts at to `out`
 * (`ChunkGenerator.getOrigin`, the role of Bukkit's `getFixedSpawnLocation`): the
 * host searches its chunk first, then the chunks around it, for a column a player can
 * spawn on, as Vanilla does around the origin it finds. Only `x` and `z` are used.
 * `status::NOT_FOUND`: the search starts at chunk 0, 0. Asked once, before the spawn
 * search of a new world, on the thread that creates it.
 */
typedef SoulStatus (*SoulGeneratorSpawnFn)(void *instance, SoulBlockPos *out);

/**
 * Populates a batch of generated chunks: their blocks are filled in, changes are kept.
 */
typedef SoulStatus (*SoulPopulateFn)(void *user, const SoulGenWorld *world, SoulItems_GenChunk chunks);

/**
 * A permission provider: writes one of `commands::permission` to `out`.
 */
typedef SoulStatus (*SoulPermissionFn)(void *user, SoulUuid player, SoulStr node, uint32_t *out);

/**
 * Since 1.6. Like `PermissionFn`, with the checked player's original location
 * for a command, or null outside a player command source. Valid only during the call.
 */
typedef SoulStatus (*SoulPermissionWithLocationFn)(void *user, SoulUuid player, SoulStr node, const SoulLocation *location, uint32_t *out);

/**
 * Since 1.2. Opens the player data store for the server's world, once at startup
 * before any other call (again after `close` when the server starts anew in the same
 * process). A failure stops the start.
 */
typedef SoulStatus (*SoulPlayerDataOpenFn)(void *user, const SoulPlayerDataWorld *world);

/**
 * Since 1.2. Writes the record `record` (`player_record`) of `player` to `out`
 * (in one or more pieces). `status::OK` with nothing written: the player has no
 * such record. Any other status is a failure, never "no record": the player's join is
 * refused and nothing is written over the record. `status::UNSUPPORTED` for a
 * record kind the store does not know. From any thread, also while a write runs.
 */
typedef SoulStatus (*SoulPlayerDataReadFn)(void *user, SoulUuid player, uint32_t record, const SoulByteSink *out);

/**
 * Since 1.2. Replaces the record `record` of `player` with `data` (valid for the
 * call). Writes come one after another in the server's order, from one thread that is
 * never a tick's.
 */
typedef SoulStatus (*SoulPlayerDataWriteFn)(void *user, SoulUuid player, uint32_t record, SoulBytes data);

/**
 * Since 1.2. Pushes every player with a `player_record::DATA` record to `out`. From
 * any thread.
 */
typedef SoulStatus (*SoulPlayerDataKnownFn)(void *user, const SoulListSink_Uuid *out);

/**
 * Since 1.2. The server stops: called once after the last write, which the store
 * answers until then (also after the plugin's `disable`, which comes first).
 */
typedef void (*SoulPlayerDataCloseFn)(void *user);

/**
 * Since 1.8. Creates the instance of a density function type for one world and writes
 * it with its bounds to `out` (`size` set by the host). The world record is valid only
 * during the call.
 */
typedef SoulStatus (*SoulDensityCreateFn)(void *user, const SoulGenWorld *world, SoulDensityInstance *out);

/**
 * Since 1.8. Destroys a density function instance.
 */
typedef void (*SoulDensityDestroyFn)(void *instance);

/**
 * Since 1.8. Writes the values of a density function instance at the points of `grid`
 * to `out` (one per point, in the grid's order). Each value is a pure function of the
 * position: the same point gives the same value in every call. Since 1.13, an instance
 * that wraps what it replaces (`density_flag::WRAP`) finds the replaced function's
 * values at the points in `out` and its value may depend on them too. Called from many
 * world generation threads at once; the grid and `out` are valid only during the call.
 */
typedef SoulStatus (*SoulDensitySampleFn)(void *instance, const SoulDensityGrid *grid, SoulItemsMut_f32 out);

/**
 * Since 1.8. Pushes the named density functions of the built-in generator that plugin
 * density functions replace for a generator instance (each `GenDensity` is copied
 * during the push), asked once after `steps`.
 */
typedef SoulStatus (*SoulGeneratorDensitiesFn)(void *instance, const SoulListSink_GenDensity *out);

/**
 * Since 1.9. Pushes the rules the built-in features step of a generator instance
 * applies to placed features (each `GenFeatureRule` is copied during the push), asked
 * once after `steps`.
 */
typedef SoulStatus (*SoulGeneratorFeaturesFn)(void *instance, const SoulListSink_GenFeatureRule *out);

/**
 * Since 1.11. Writes the per-chunk factors of the feature rules of a generator instance
 * (`GenFeatureRule::factor`) for decorating chunk (`chunk_x`, `chunk_z`) to `out`
 * (one per factor index, prefilled with 1); since 1.13 also those of its carver rules
 * (`GenCarverRule::factor`) for the chunk carvers start in. Each factor is a pure
 * function of the chunk. Called from many world generation threads at once; `out` is
 * valid only during the call.
 */
typedef SoulStatus (*SoulGeneratorFeatureFactorsFn)(void *instance, int32_t chunk_x, int32_t chunk_z, SoulItemsMut_f32 out);

/**
 * Since 1.13. Pushes the rules the built-in carvers step of a generator instance applies
 * to its carvers (each `GenCarverRule` is copied during the push), asked once after
 * `steps`.
 */
typedef SoulStatus (*SoulGeneratorCarversFn)(void *instance, const SoulListSink_GenCarverRule *out);

/**
 * Since 1.2. Writes a plugin's report about a hang into `sink` (see
 * `set_hang_report`).
 */
typedef void (*SoulHangReportFn)(void *user, const SoulByteSink *sink);

/**
 * A block transformer: the block `current` (the structure's, or what an earlier
 * transformer made of it) is about to be placed at `pos`, where `world` is now; writes
 * the block to place to `out` (pre-filled with `current`).
 */
typedef SoulStatus (*SoulTransformBlockFn)(void *user, SoulBlockPos pos, SoulBlockState current, SoulBlockState world, SoulBlockState *out);

/**
 * An entity transformer: the structure is about to add an entity, `data` its SNBT
 * with `id` and `Pos`; writes to `keep` (pre-filled with true) whether it is added,
 * and may replace its SNBT through `data_out` (an unreadable one keeps the old).
 */
typedef SoulStatus (*SoulTransformEntityFn)(void *user, SoulStr data, const SoulTextOut *data_out, SoulBool *keep);

/**
 * Writes the value of a placeholder of the provider's namespace to `out`: `params` is
 * what follows `<namespace>_` (`%<namespace>_<params>%`, empty for `%<namespace>%`),
 * `player` the player it is resolved for, null without one.
 * `status::NOT_FOUND`: no such placeholder (the text stays as it is).
 */
typedef SoulStatus (*SoulPlaceholderFn)(void *user, const SoulUuid *player, SoulStr params, const SoulByteSink *out);

/**
 * Writes whether `account` has an account to `out`.
 */
typedef SoulStatus (*SoulEconomyHasFn)(void *user, SoulUuid account, SoulBool *out);

/**
 * Creates the account of `account`; `status::OK` also when it exists.
 */
typedef SoulStatus (*SoulEconomyCreateFn)(void *user, SoulUuid account);

/**
 * Writes the balance of `account` in `currency` (empty: the default currency) to
 * `out`; `status::NOT_FOUND` without an account.
 */
typedef SoulStatus (*SoulEconomyBalanceFn)(void *user, SoulUuid account, SoulStr currency, double *out);

/**
 * Changes balances (`kind`, one of `economy_change`; `other` receives a transfer)
 * and writes the outcome to `result`. `status::OK` also for a refused change (its
 * `EconomyResult::reason` says why); `status::UNSUPPORTED` for a kind the provider
 * does not offer.
 */
typedef SoulStatus (*SoulEconomyChangeFn)(void *user, uint32_t kind, SoulUuid account, SoulUuid other, SoulStr currency, double amount, SoulEconomyResult *result);

/**
 * Writes a text (`kind`, one of `economy_text`) to `out`: `amount` is read by
 * `economy_text::FORMAT`, `currency` (empty: the default) by every kind but
 * `economy_text::NAME`.
 */
typedef SoulStatus (*SoulEconomyTextFn)(void *user, uint32_t kind, SoulStr currency, double amount, const SoulByteSink *out);

/**
 * Pushes the groups of `player` to `out`, its primary group first; with a null
 * `player` every group. `world` names the world they apply in, empty: everywhere.
 */
typedef SoulStatus (*SoulGroupsListFn)(void *user, const SoulUuid *player, SoulStr world, const SoulListSink_Str *out);

/**
 * Writes a value (`kind`, one of `group_value`; `key` names a meta value) of
 * `player`, or with a null `player` of the group `group`, to `out`.
 * `status::NOT_FOUND`: it has none.
 */
typedef SoulStatus (*SoulGroupsValueFn)(void *user, const SoulUuid *player, SoulStr group, SoulStr world, uint32_t kind, SoulStr key, const SoulByteSink *out);

/**
 * The groups or meta of `player` changed; with a null `player` those of the group
 * `group`, with an empty `group` too: of anyone.
 */
typedef void (*SoulGroupsChangedFn)(void *user, const SoulUuid *player, SoulStr group);

/**
 * Answers a protection query: writes one of `protection_answer` to `out`.
 */
typedef SoulStatus (*SoulProtectionFn)(void *user, const SoulProtectionQuery *query, uint32_t *out);

/**
 * Opens a channel (`spec`) and writes the provider's handle of it to `out`.
 */
typedef SoulStatus (*SoulAudioOpenFn)(void *user, const SoulAudioChannelSpec *spec, uint64_t *out);

/**
 * Changes a channel's position, entity, distance, flags and category to those of
 * `spec` (its kind and id stay).
 */
typedef SoulStatus (*SoulAudioUpdateFn)(void *user, uint64_t channel, const SoulAudioChannelSpec *spec);

/**
 * Adds `player` to the receivers of a static channel, or removes it (`add` zero); the
 * all-zero UUID with `add` zero removes every receiver.
 */
typedef SoulStatus (*SoulAudioTargetFn)(void *user, uint64_t channel, SoulUuid player, SoulBool add);

/**
 * Sends a frame (`format` one of `audio_format`, `flags` of `audio_frame_flag`).
 * `status::LIMIT` when the channel's queue is full.
 */
typedef SoulStatus (*SoulAudioFrameFn)(void *user, uint64_t channel, uint32_t format, SoulBytes data, uint32_t flags);

/**
 * Closes a channel or a codec; a channel's queued frames are dropped.
 */
typedef void (*SoulAudioCloseFn)(void *user, uint64_t handle);

/**
 * Opens a codec (`kind` one of `audio_codec`, `mode` one of `audio_mode`) and
 * writes its handle to `out`.
 */
typedef SoulStatus (*SoulAudioCodecOpenFn)(void *user, uint32_t kind, uint32_t mode, uint64_t *out);

/**
 * Runs a codec on one frame: an encoder takes 960 samples of 16-bit PCM (little
 * endian) and writes Opus, a decoder takes Opus (empty: a lost frame) and writes 960
 * samples.
 */
typedef SoulStatus (*SoulAudioCodecFn)(void *user, uint64_t codec, SoulBytes data, const SoulByteSink *out);

/**
 * Adds a volume category, or replaces the one with its id.
 */
typedef SoulStatus (*SoulAudioCategoryFn)(void *user, const SoulAudioCategorySpec *spec);

/**
 * Removes the volume category `id`.
 */
typedef SoulStatus (*SoulAudioCategoryRemoveFn)(void *user, SoulStr id);

/**
 * Writes the voice chat state of `player` to `out`.
 */
typedef SoulStatus (*SoulAudioStateFn)(void *user, SoulUuid player, SoulAudioVoiceState *out);

/**
 * A borrowed UTF-8 string, valid for the call.
 */
struct SoulStr {
    /**
     * First byte (may dangle when `len` is 0).
     */
    const uint8_t *ptr;
    /**
     * Length in bytes.
     */
    size_t len;
};

/**
 * Borrowed bytes, valid for the call.
 */
struct SoulBytes {
    /**
     * First byte (may dangle when `len` is 0).
     */
    const uint8_t *ptr;
    /**
     * Length in bytes.
     */
    size_t len;
};

/**
 * A caller-owned output buffer for a string. The callee writes up to `cap` bytes and
 * sets `len` to the full length; when `len > cap` the caller retries with more room.
 */
struct SoulStrBuf {
    /**
     * The buffer.
     */
    uint8_t *ptr;
    /**
     * Its capacity in bytes.
     */
    size_t cap;
    /**
     * Set by the callee: the full length of the string.
     */
    size_t len;
};

/**
 * A UUID as two big-endian halves (`hi` holds the first 8 bytes). Players and entities
 * are identified by it; a UUID that is no longer present fails with
 * `status::NOT_FOUND`.
 */
struct SoulUuid {
    /**
     * Most significant bits.
     */
    uint64_t hi;
    /**
     * Least significant bits.
     */
    uint64_t lo;
};

/**
 * A block position.
 */
struct SoulBlockPos {
    /**
     * X.
     */
    int32_t x;
    /**
     * Y.
     */
    int32_t y;
    /**
     * Z.
     */
    int32_t z;
};

/**
 * A position.
 */
struct SoulVec3 {
    /**
     * X.
     */
    double x;
    /**
     * Y.
     */
    double y;
    /**
     * Z.
     */
    double z;
};

/**
 * A box of block positions, both corners inclusive (`min` ≤ `max` on every axis).
 * Block arrays over a box are indexed `((y - min.y) * size_z + (z - min.z)) * size_x +
 * (x - min.x)` (as `slots::GenChunk`).
 */
struct SoulBlockBox {
    /**
     * The lowest corner.
     */
    SoulBlockPos min;
    /**
     * The highest corner.
     */
    SoulBlockPos max;
};

/**
 * An axis-aligned box in world coordinates.
 */
struct SoulAabb {
    /**
     * The lowest corner.
     */
    SoulVec3 min;
    /**
     * The highest corner.
     */
    SoulVec3 max;
};

/**
 * The start of every event record.
 */
struct SoulEventHeader {
    /**
     * Size of the whole event record in bytes.
     */
    uint32_t size;
    /**
     * One of `event`.
     */
    uint32_t kind;
    /**
     * Non-zero when cancelled. Handlers of cancellable events may set or clear it.
     */
    uint32_t cancelled;
};

/**
 * A receiver of bytes.
 */
struct SoulByteSink {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Passed to `write`.
     */
    void *state;
    /**
     * Receives a chunk of bytes; may be called several times.
     */
    SoulByteSinkFn write;
};

/**
 * A world: its index and the generation of that index. A handle of a world that was
 * unloaded is refused with `status::NOT_FOUND`, also when the index is used again.
 */
struct SoulWorldHandle {
    /**
     * The index.
     */
    uint32_t index;
    /**
     * The generation.
     */
    uint32_t generation;
};

/**
 * A text and its format.
 */
struct SoulText {
    /**
     * The text.
     */
    SoulStr text;
    /**
     * One of `text_format`.
     */
    uint32_t format;
};

/**
 * A place in a world.
 */
struct SoulLocation {
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The position.
     */
    SoulVec3 pos;
    /**
     * Yaw in degrees.
     */
    float yaw;
    /**
     * Pitch in degrees.
     */
    float pitch;
};

/**
 * A tagged value of a property.
 */
struct SoulValue {
    /**
     * One of `value_tag`.
     */
    uint32_t tag;
    /**
     * Booleans and integers.
     */
    int64_t i;
    /**
     * Floats.
     */
    double f;
    /**
     * Vectors.
     */
    SoulVec3 v;
    /**
     * UUIDs.
     */
    SoulUuid uuid;
    /**
     * Keys.
     */
    SoulKey key;
    /**
     * Texts (borrowed for the call).
     */
    SoulStr text;
};

/**
 * Where a task runs or who may touch something.
 */
struct SoulOwner {
    /**
     * One of `owner`.
     */
    uint32_t kind;
    /**
     * The world (`WORLD`, `REGION`).
     */
    SoulWorldHandle world;
    /**
     * The position (`REGION`).
     */
    SoulBlockPos pos;
    /**
     * The entity (`ENTITY`).
     */
    SoulUuid entity;
};

/**
 * A persistent data value: its type and its bytes.
 */
struct SoulDataValue {
    /**
     * One of `data_type`.
     */
    uint32_t kind;
    /**
     * The value.
     */
    SoulBytes bytes;
};

/**
 * Where a handler writes a replacement text.
 */
struct SoulTextOut {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Passed to `set`.
     */
    void *state;
    /**
     * Replaces the text; the last call wins.
     */
    SoulTextSetFn set;
};

/**
 * Where a handler writes a replacement list of item stacks.
 */
struct SoulItemsOut {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Passed to `set`.
     */
    void *state;
    /**
     * Replaces the list; the last call wins.
     */
    SoulItemsSetFn set;
};

/**
 * What a plugin library reports about itself before any other of its code runs.
 */
struct SoulPluginInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * `ABI_MAJOR` (1).
     */
    uint16_t abi_major;
    /**
     * `ABI_MINOR` the plugin was built against (the minimum it needs).
     */
    uint16_t abi_minor;
    /**
     * One of `panic_strategy`; only `UNWIND` is accepted.
     */
    uint32_t panic_strategy;
    /**
     * Data version of the Minecraft release a provider was built for; 0 when the
     * plugin provides no system (providers work with numeric block state ids).
     */
    int32_t data_version;
    /**
     * Version of the SDK that built the plugin.
     */
    SoulStr sdk_version;
    /**
     * Target triple the library was built for, e.g. `x86_64-unknown-linux-gnu`.
     */
    SoulStr target;
    /**
     * Bits of `plugin_flag`.
     */
    uint32_t flags;
    /**
     * Fetches interfaces, registers commands, events and providers. Registries are
     * writable only here.
     */
    SoulLoadFn load;
    /**
     * Starts the plugin after the worlds exist (on the global owner).
     */
    SoulLifecycleFn enable;
    /**
     * Stops the plugin at shutdown or before a development reload.
     */
    SoulLifecycleFn disable;
    /**
     * Development reload: writes the state the next build takes over.
     */
    SoulSaveStateFn save_state;
    /**
     * Development reload: takes over the state of the previous build.
     */
    SoulRestoreStateFn restore_state;
};

/**
 * The root table every plugin's `load` receives.
 */
struct SoulHostRoot {
    /**
     * Size of this table in bytes.
     */
    uint32_t size;
    /**
     * The host's `ABI_MAJOR`.
     */
    uint16_t abi_major;
    /**
     * The host's `ABI_MINOR`.
     */
    uint16_t abi_minor;
    /**
     * The table of interface `name` (e.g. `hybrid.players`) with major version
     * `major` and at least minor version `min_minor`; writes the host's minor to
     * `minor_out` (may be null). Null when the host has no such interface.
     */
    const void * (*interface)(SoulPluginId plugin, SoulStr name, uint16_t major, uint16_t min_minor, uint16_t *minor_out);
    /**
     * Logs a message under the plugin's name (`level` from `log_level`); as it is
     * with `plugin_flag::NAMED_LOG`.
     */
    void (*log)(SoulPluginId plugin, uint32_t level, SoulStr message);
    /**
     * The message of this thread's last failed host call, e.g. `unknown block state
     * minecraft:stne`; `status::NOT_FOUND` when the last call succeeded.
     */
    SoulStatus (*last_error)(SoulStrBuf *out);
};

/**
 * An enabled plugin (`plugins`).
 */
struct SoulPluginEntry {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its id.
     */
    SoulStr id;
    /**
     * Its version.
     */
    SoulStr version;
};

/**
 * A service another plugin offers (`find_service`).
 */
struct SoulServiceInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The version it was offered with.
     */
    uint32_t version;
    /**
     * The table (any `repr(C)` record the plugins agree on).
     */
    const void *table;
};

/**
 * Since 1.7. A change of registry entries (`modify_registry`).
 */
struct SoulRegistryModifierSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The data-driven registry (`minecraft:enchantment`).
     */
    SoulStr registry;
    /**
     * The one entry it changes (`minecraft:sharpness`); empty for every entry.
     */
    SoulStr entry;
    /**
     * Called once per entry.
     */
    SoulRegistryEntryFn run;
    /**
     * Frees `user` when the plugin is unloaded.
     */
    SoulDropFn drop;
    /**
     * Passed to `run` and `drop`.
     */
    void *user;
};

/**
 * Static facts of an entity type (`entity_type`). Since 1.3.
 */
struct SoulEntityTypeInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * From `mob_category`.
     */
    uint32_t category;
    /**
     * From `entity_type_flag`.
     */
    uint32_t flags;
    /**
     * The width of its default dimensions.
     */
    float width;
    /**
     * The height of its default dimensions.
     */
    float height;
    /**
     * The eye height of its default dimensions.
     */
    float eye_height;
};

/**
 * Static facts of an attribute (`attribute`). Since 1.3.
 */
struct SoulAttributeInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Whether clients get its value (`isClientSyncable`).
     */
    uint32_t syncable;
    /**
     * The attribute's own default (`Attribute.getDefaultValue`).
     */
    double default_value;
    /**
     * The lowest value (`RangedAttribute.minValue`).
     */
    double min;
    /**
     * The highest value (`RangedAttribute.maxValue`).
     */
    double max;
};

/**
 * Static facts of a block type (`block_type`).
 */
struct SoulBlockTypeInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its default block state.
     */
    SoulBlockState default_state;
    /**
     * The number of its block states.
     */
    uint32_t state_count;
    /**
     * Flags from `block_type_flag` (of the default state).
     */
    uint32_t flags;
    /**
     * Destroy time (`-1` for unbreakable blocks).
     */
    float hardness;
    /**
     * Explosion resistance.
     */
    float blast_resistance;
    /**
     * Friction (slipperiness).
     */
    float friction;
    /**
     * Speed factor of entities on it.
     */
    float speed_factor;
    /**
     * Jump factor of entities on it.
     */
    float jump_factor;
    /**
     * Since 1.8. Its first block state: a type's states have consecutive ids,
     * `first_state` to `first_state + state_count - 1`.
     */
    SoulBlockState first_state;
};

/**
 * Static facts of an item type (`item_type`).
 */
struct SoulItemTypeInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The default maximum stack size.
     */
    uint32_t max_stack_size;
    /**
     * The default durability, 0 without one.
     */
    uint32_t max_damage;
    /**
     * The default state of the block it places, `block_state::NONE` for none.
     */
    SoulBlockState block_state;
    /**
     * Flags from `item_type_flag` (of its default components).
     */
    uint32_t flags;
    /**
     * The default rarity: 0 common, 1 uncommon, 2 rare, 3 epic.
     */
    uint32_t rarity;
    /**
     * The `EquipmentSlot` ordinal of the default `equippable` component (mainhand,
     * offhand, feet, legs, chest, head, body, saddle), `u32::MAX` for none.
     */
    uint32_t equip_slot;
};

/**
 * Static facts of a block state (`block_state_info`), from Vanilla's block data. Since 1.1.
 * What the server is (`game`). Since 1.8.
 */
struct SoulGameInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The data version of what it saves (`DataVersion`), e.g. 5023.
     */
    int32_t data_version;
    /**
     * The protocol version of the clients it serves (Minecraft Java Edition).
     */
    int32_t protocol;
    /**
     * The Minecraft version it implements, e.g. `26.3`.
     */
    SoulStr minecraft;
    /**
     * The server software's name, e.g. `Hybrid`.
     */
    SoulStr brand;
    /**
     * The server software's version.
     */
    SoulStr version;
};

struct SoulBlockStateInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Flags from `block_state_flag`.
     */
    uint32_t flags;
    /**
     * Light it emits, 0 to 15.
     */
    uint32_t light_emission;
    /**
     * Its map colour id (`MapColor.id`, 0 to 63).
     */
    uint32_t map_color;
    /**
     * From `push_reaction`.
     */
    uint32_t push_reaction;
    /**
     * Destroy time (`-1` for unbreakable blocks).
     */
    float destroy_speed;
    /**
     * Volume of its sound type (`SoundType.volume`).
     */
    float sound_volume;
    /**
     * Pitch of its sound type (`SoundType.pitch`).
     */
    float sound_pitch;
    /**
     * Its break sound event.
     */
    SoulKey break_sound;
    /**
     * Its step sound event.
     */
    SoulKey step_sound;
    /**
     * Its place sound event.
     */
    SoulKey place_sound;
    /**
     * Its hit sound event.
     */
    SoulKey hit_sound;
    /**
     * Its fall sound event.
     */
    SoulKey fall_sound;
};

/**
 * A handler to add (`subscribe`).
 */
struct SoulSubscribeSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The event kind (`event`).
     */
    uint32_t kind;
    /**
     * One of `priority`, or any value between.
     */
    int32_t priority;
    /**
     * Bits of `subscribe_flag`.
     */
    uint32_t flags;
    /**
     * The handler.
     */
    SoulEventFn run;
    /**
     * Frees `user` once the handler is removed and no call is running.
     */
    SoulDropFn drop;
    /**
     * Passed to `run` and `drop`.
     */
    void *user;
};

/**
 * An event of a kind from `kind_of`, fired by a plugin with `fire`.
 */
struct SoulCustomEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The name the kind was registered with.
     */
    SoulStr name;
    /**
     * The id of the plugin that fired it.
     */
    SoulStr source;
    /**
     * The payload, in a format the plugins agree on.
     */
    SoulBytes data;
};

/**
 * `PLAYER_JOIN` and `PLAYER_LEAVE`.
 */
struct SoulPlayerJoinEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * Its name.
     */
    SoulStr name;
    /**
     * Its world.
     */
    SoulWorldHandle world;
    /**
     * The join or leave message as a JSON text component (empty for none).
     */
    SoulStr message;
    /**
     * Replaces the message; an empty text shows none.
     */
    const SoulTextOut *message_out;
};

/**
 * `PLAYER_LOGIN`.
 */
struct SoulLoginEvent {
    /**
     * Header; `cancelled` is non-zero while the login is refused.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * Its name.
     */
    SoulStr name;
    /**
     * Its IP address.
     */
    SoulStr address;
    /**
     * Why the server refused it, one of `login_reason` (`ALLOWED` when not).
     */
    uint32_t reason;
    /**
     * The refusal message as a JSON text component; empty when not refused.
     */
    SoulStr message;
    /**
     * Replaces the refusal message.
     */
    const SoulTextOut *message_out;
    /**
     * Since 1.18. The address and port the client connected to, from its handshake
     * (e.g. `mc.example.org:25565`); empty when unknown.
     */
    SoulStr hostname;
    /**
     * Since 1.35. `PLAYER_PRE_LOGIN`: the properties of the profile the player logs in
     * with (its skin and cape), as the session server's JSON array
     * (`[{"name":…,"value":…,"signature":…}]`). Empty on `PLAYER_LOGIN`.
     */
    SoulStr properties;
    /**
     * Since 1.35. `PLAYER_PRE_LOGIN` only (null on `PLAYER_LOGIN`): replaces the profile
     * this connection logs in with, as the session server's JSON object
     * (`{"id":…,"name":…,"properties":[…]}`, any text format). The player, its own
     * client and everyone who sees it get that profile; it is not stored. A missing
     * `id` or `name` keeps the player's; a profile with an invalid name or more than
     * the protocol allows is ignored.
     */
    const SoulTextOut *profile_out;
    /**
     * Since 1.46. `hostname` with the host exactly as the client sent it, up to a NUL:
     * clients since 26.4 append what the player typed when it leads elsewhere
     * (`mc.example.org.?_o=example.org%3A25565:25565`, Paper's `getHostname`).
     */
    SoulStr handshake_host;
};

/**
 * Since 1.44. `PLAYER_CONFIGURE`.
 */
struct SoulPlayerConfigureEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player who joins.
     */
    SoulUuid player;
    /**
     * Its name.
     */
    SoulStr name;
    /**
     * Its IP address.
     */
    SoulStr address;
    /**
     * The address and port the client connected to, from its handshake
     * (e.g. `mc.example.org:25565`); empty when unknown.
     */
    SoulStr hostname;
    /**
     * The client's language as it sent it (e.g. `en_us`); empty when it has not yet.
     */
    SoulStr locale;
    /**
     * The client's protocol version (its own for an older client, also behind a
     * Hybrid proxy; other proxies show theirs).
     */
    int32_t protocol;
    /**
     * The number of its connection (`hybrid.network`).
     */
    uint64_t connection;
    /**
     * Offers the player resource packs.
     */
    const SoulResourcePacksOut *packs_out;
};

/**
 * Since 1.44. Where a `PLAYER_CONFIGURE` handler offers resource packs. The client
 * gets the server's own pack first and then these in the order they were offered, so
 * later ones lie on top; a pack with the id, or the URL and hash, of an earlier one
 * (the server's too) takes its place and is sent once. The player joins once the
 * client answered for every pack, at the latest after the server's configuration
 * timeout (60 seconds); a client that declines a `required` pack, or answers for one
 * not in time, is disconnected. The answers come as `PLAYER_RESOURCE_PACK` events
 * right after the join, and `push_resource_pack` and `pop_resource_pack` address the
 * packs by their ids from then on. Clients before 1.20.3 hold one pack: they get the
 * last one only, those before 1.20.2 right after the join.
 */
struct SoulResourcePacksOut {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Passed to `add`.
     */
    void *state;
    /**
     * Offers one more pack.
     */
    SoulResourcePackAddFn add;
};

/**
 * `PLAYER_CHAT` and `PLAYER_COMMAND`.
 */
struct SoulPlayerTextEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * Its name.
     */
    SoulStr name;
    /**
     * The message, or the command line without `/`.
     */
    SoulStr text;
    /**
     * Replaces the text: for chat what the players see (the message stays signed, the
     * new text is sent as its unsigned content; `chat_format::CHAT_LINE` replaces the
     * whole line), for commands the command line that runs (plain).
     */
    const SoulTextOut *text_out;
    /**
     * Since 1.36. `PLAYER_CHAT`: the online players the message may go to (Bukkit's
     * recipients, Paper's viewers); empty for commands.
     */
    SoulItems_Uuid recipients;
    /**
     * Since 1.36. One entry per entry of `recipients`: non-zero when that player sees
     * the message (all at first). Handlers clear an entry to hide the message from the
     * player, or set it again. The signature stays as it is.
     */
    SoulItemsMut_Bool receives;
    /**
     * Since 1.36. `PLAYER_CHAT` (null for commands): sets a renderer (Paper's
     * `ChatRenderer`), the last one set wins. After the handlers, unless the message is
     * cancelled, the server calls it once per player who sees the message and once for
     * the console (a nil `viewer`) on the handler's plugin, with no world; each line
     * it renders goes to that viewer like `chat_format::CHAT_LINE` (the message
     * stays signed). `user` must stay valid until the plugin is disabled.
     */
    const SoulChatRendererOut *renderer_out;
};

/**
 * Since 1.36. Where a `PLAYER_CHAT` handler sets the message's renderer.
 */
struct SoulChatRendererOut {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Passed to `set`.
     */
    void *state;
    /**
     * Sets the renderer.
     */
    SoulChatRendererSetFn set;
};

/**
 * Since 1.36. A chat message to render for one viewer (`ChatRenderFn`).
 */
struct SoulChatRenderRequest {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The player who sees the line; nil for the server console.
     */
    SoulUuid viewer;
    /**
     * The player who sent the message.
     */
    SoulUuid player;
    /**
     * Its name.
     */
    SoulStr name;
    /**
     * Its name as chat shows it (a JSON text component, e.g. with its team's format).
     */
    SoulStr display_name;
    /**
     * The message as a JSON text component (a handler's replacement text, else what
     * the player wrote).
     */
    SoulStr message;
};

/**
 * One move of `PlayersMovedEvent`.
 */
struct SoulPlayerMove {
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * Position at the start of the tick.
     */
    SoulVec3 from;
    /**
     * Position after its movement packets.
     */
    SoulVec3 to;
};

/**
 * `PLAYERS_MOVED`: all moves of one world in one tick.
 */
struct SoulPlayersMovedEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The moves.
     */
    SoulItems_PlayerMove moves;
};

/**
 * `PLAYER_MOVE`.
 */
struct SoulPlayerMoveEvent {
    /**
     * Header; cancellable: the player is set back to `from`.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * Where it was.
     */
    SoulLocation from;
    /**
     * Where it moves; changeable: the player is teleported there.
     */
    SoulLocation to;
    /**
     * What the client's packet claims (`worlds::move_flag`: `ON_GROUND`,
     * `HORIZONTAL_COLLISION`).
     */
    uint32_t flags;
};

/**
 * `PLAYER_TELEPORT`.
 */
struct SoulPlayerTeleportEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * One of `teleport_cause`.
     */
    uint32_t cause;
    /**
     * Where it is.
     */
    SoulLocation from;
    /**
     * Where it goes; changeable, also its world.
     */
    SoulLocation to;
};

/**
 * `PLAYER_INTERACT`.
 */
struct SoulInteractEvent {
    /**
     * Header; cancellable: nothing happens and the client is corrected.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * One of `interact`.
     */
    uint32_t action;
    /**
     * One of `hand`.
     */
    uint32_t hand;
    /**
     * The item in that hand.
     */
    SoulItemStack item;
    /**
     * The block (`USE_ON_BLOCK`, `LEFT_CLICK_BLOCK`, `PHYSICAL`).
     */
    SoulBlockPos pos;
    /**
     * The face clicked, one of `face`.
     */
    uint32_t face;
    /**
     * The block's state (`block_state::NONE` without a block).
     */
    SoulBlockState state;
    /**
     * Since 1.11. `USE_ON_BLOCK`: where on the block the cursor is, relative to its
     * corner (Bukkit's `getClickedPosition`).
     */
    SoulVec3 cursor;
    /**
     * Since 1.11. Whether `cursor` is set (only `USE_ON_BLOCK`).
     */
    SoulBool has_cursor;
};

/**
 * `PLAYER_INTERACT_ENTITY` and `PLAYER_ATTACK_ENTITY`.
 */
struct SoulInteractEntityEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * One of `hand` (the main hand for attacks).
     */
    uint32_t hand;
    /**
     * The item in that hand.
     */
    SoulItemStack item;
    /**
     * The point clicked on the entity (interactions).
     */
    SoulVec3 point;
};

/**
 * `PLAYER_DROP_ITEM` and `PLAYER_ITEM_CONSUME`.
 */
struct SoulPlayerItemEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The stack.
     */
    SoulItemStack item;
    /**
     * One of `hand` (consuming).
     */
    uint32_t hand;
    /**
     * Since 1.10. `PLAYER_DROP_ITEM`: the item entity, made but not yet in the world
     * (Bukkit's `getItemDrop`); cancelled, it goes again.
     */
    SoulUuid entity;
};

/**
 * `PLAYER_TOGGLE_SNEAK`, `PLAYER_TOGGLE_SPRINT` and `PLAYER_TOGGLE_FLIGHT`.
 */
struct SoulPlayerToggleEvent {
    /**
     * Header; cancellable for flight: the client is corrected.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * Whether it starts.
     */
    SoulBool on;
};

/**
 * `PLAYER_ITEM_HELD`.
 */
struct SoulItemHeldEvent {
    /**
     * Header; cancellable: the client is set back.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The new hotbar slot.
     */
    uint32_t slot;
    /**
     * The previous one.
     */
    uint32_t previous;
};

/**
 * `PLAYER_KICK`.
 */
struct SoulKickEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The reason as a JSON text component.
     */
    SoulStr reason;
    /**
     * Replaces the reason.
     */
    const SoulTextOut *reason_out;
};

/**
 * `PLAYER_STATISTIC`.
 */
struct SoulStatisticEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The statistic as scoreboard criteria name it, e.g.
     * `minecraft.custom:minecraft.jump`.
     */
    SoulStr statistic;
    /**
     * The new value.
     */
    int32_t value;
    /**
     * The old value.
     */
    int32_t previous;
};

/**
 * `PLAYER_RESOURCE_PACK`.
 */
struct SoulResourcePackEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The pack.
     */
    SoulUuid pack;
    /**
     * One of `resource_pack_status`.
     */
    uint32_t status;
};

/**
 * `PLAYER_SWAP_HANDS`.
 */
struct SoulSwapHandsEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The main hand's stack.
     */
    SoulItemStack main_hand;
    /**
     * The off hand's stack.
     */
    SoulItemStack off_hand;
};

/**
 * `PLAYER_EXP_CHANGE`.
 */
struct SoulExpChangeEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The orb.
     */
    SoulUuid orb;
    /**
     * The points; changeable.
     */
    int32_t amount;
};

/**
 * `PLAYER_LAUNCH_PROJECTILE`.
 */
struct SoulLaunchProjectileEvent {
    /**
     * Header; cancellable: the item stays.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The projectile's entity type, e.g. the key of `minecraft:snowball`.
     */
    SoulKey projectile;
};

/**
 * `PLAYER_FISH`.
 */
struct SoulFishEvent {
    /**
     * Header; cancellable: no cast, or the bobber stays without pulling or loot.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * One of `fish_state`.
     */
    uint32_t state;
    /**
     * Since 1.4. The bobber (`Uuid::NIL` when the rod is cast: it is not made yet).
     */
    SoulUuid hook;
    /**
     * Since 1.4. The entity hooked or the item caught (`Uuid::NIL` for none).
     */
    SoulUuid caught;
    /**
     * Since 1.4. The hand holding the rod, one of `hand`.
     */
    uint32_t hand;
    /**
     * Since 1.4. The experience a fish drops; changeable.
     */
    int32_t experience;
    /**
     * Since 1.4. The item caught (`fish_state::CAUGHT_FISH`; empty otherwise).
     */
    SoulItemStack item;
};

/**
 * `PLAYER_BED_ENTER`, `PLAYER_BED_LEAVE`, `PLAYER_SPAWN_CHANGE`, `BLOCK_BREAK`,
 * `BLOCK_PLACE` and `BLOCK_FERTILIZE`.
 */
struct SoulPlayerBlockEvent {
    /**
     * Header; cancellable where the kind says so.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The block.
     */
    SoulBlockPos pos;
    /**
     * The state broken, the one to be placed, the bed's.
     */
    SoulBlockState state;
    /**
     * Since 1.10. `BLOCK_PLACE`: the block it is placed against.
     */
    SoulBlockPos against;
    /**
     * Since 1.10. `BLOCK_PLACE`: the hand, one of `hand`.
     */
    uint32_t hand;
    /**
     * Since 1.10. `BLOCK_PLACE`: the item placed (before it is used up).
     */
    SoulItemStack item;
    /**
     * Since 1.34. `BLOCK_BREAK`: experience to drop, changeable.
     */
    int32_t experience;
    /**
     * Since 1.34. `BLOCK_BREAK`: drop items and fire `BLOCK_DROP`, changeable.
     */
    SoulBool drop_items;
};

/**
 * `PLAYER_DEATH`.
 */
struct SoulPlayerDeathEvent {
    /**
     * Header; since 1.50 cancellable: the player lives on (with `revive_health` unless a
     * handler healed it) and keeps everything.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The damage type that killed it.
     */
    SoulKey damage_type;
    /**
     * The entity responsible (`Uuid::NIL` for none).
     */
    SoulUuid killer;
    /**
     * The death message as a JSON text component; empty when none is shown.
     */
    SoulStr message;
    /**
     * Replaces the death message; an empty text shows none.
     */
    const SoulTextOut *message_out;
    /**
     * Whether the player keeps its inventory and experience; changeable.
     */
    SoulBool keep_inventory;
    /**
     * Since 1.50. One of `level_fate`; changeable.
     */
    uint32_t level_fate;
    /**
     * Since 1.50. The stacks that drop: the inventory without what vanishes, none when
     * the player keeps it.
     */
    SoulItems_ItemStack drops;
    /**
     * Since 1.50. Replaces the drops (none for no drops), also of a player that keeps its
     * inventory.
     */
    const SoulItemsOut *drops_out;
    /**
     * Since 1.50. The experience it drops; changeable.
     */
    int32_t experience;
    /**
     * Since 1.50. The level after the respawn (`level_fate::RESET`); changeable.
     */
    int32_t new_level;
    /**
     * Since 1.50. The total experience after the respawn; changeable.
     */
    int32_t new_total_experience;
    /**
     * Since 1.50. Experience points given at the respawn, on top of both; changeable.
     */
    int32_t new_experience;
    /**
     * Since 1.50. The sound of the death; changeable, `key::NONE`
     * for none.
     */
    SoulKey sound;
    /**
     * Since 1.50. Its category, one of
     * `sound_source`; changeable.
     */
    uint32_t sound_source;
    /**
     * Since 1.50. Its volume; changeable.
     */
    float sound_volume;
    /**
     * Since 1.50. Its pitch; changeable.
     */
    float sound_pitch;
    /**
     * Since 1.50. Whether it plays; changeable.
     */
    SoulBool play_sound;
    /**
     * Since 1.50. The health the player lives on with when a handler cancels the event
     * (its maximum health); changeable.
     */
    double revive_health;
    /**
     * Since 1.50. The death message as a JSON text component, also when none is shown.
     */
    SoulStr full_message;
    /**
     * Since 1.50. Replaces the text of the death screen, which is the death message
     * otherwise.
     */
    const SoulTextOut *screen_message_out;
};

/**
 * `PLAYER_RESPAWN` and `PLAYER_CHANGE_WORLD`.
 */
struct SoulPlayerWorldEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The world it came from.
     */
    SoulWorldHandle from;
    /**
     * Where it is now.
     */
    SoulLocation to;
};

/**
 * `PLAYER_RESPAWN_LOCATION`. Since 1.45. The handlers run with the world the player is
 * still in; items they give the player stay with it, the rest of what a respawn resets
 * (health, food, effects, experience) does not.
 */
struct SoulRespawnLocationEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * One of `respawn_reason`.
     */
    uint32_t reason;
    /**
     * Whether its bed gives the place.
     */
    SoulBool bed;
    /**
     * Whether its respawn anchor gives the place. The anchor loses a charge after a
     * death unless a handler changes `location`.
     */
    SoulBool anchor;
    /**
     * Whether its bed or anchor is gone or blocked: the world spawn stands in, the
     * player is told and loses its respawn point, also when a handler changes
     * `location`.
     */
    SoulBool missing;
    /**
     * Where the player respawns; changeable, also to another world. A place that is not
     * finite, outside the world's limits or in a world that is not loaded is ignored:
     * the player respawns where it would have without the change.
     */
    SoulLocation location;
};

/**
 * `PLAYER_GAME_MODE_CHANGE`.
 */
struct SoulGameModeEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * Its game mode, one of `game_mode`.
     */
    uint32_t from;
    /**
     * The new game mode.
     */
    uint32_t to;
};

/**
 * `PLAYER_ADVANCEMENT_DONE`.
 */
struct SoulAdvancementEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The advancement, e.g. `minecraft:story/mine_stone`.
     */
    SoulStr advancement;
    /**
     * Since 1.18. `PLAYER_ADVANCEMENT_DONE`: the chat announcement as a JSON text
     * component; empty when none is shown.
     */
    SoulStr message;
    /**
     * Since 1.18. `PLAYER_ADVANCEMENT_DONE`: replaces the announcement; an empty text
     * shows none (null for the other kinds).
     */
    const SoulTextOut *message_out;
};

/**
 * `PLAYER_PLUGIN_MESSAGE`.
 */
struct SoulPluginMessageEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The channel, e.g. `myplugin:sync`.
     */
    SoulStr channel;
    /**
     * The payload.
     */
    SoulBytes data;
};

/**
 * `PLAYER_CUSTOM_CLICK`. Since 1.1.
 */
struct SoulCustomClickEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The action's id, e.g. `myplugin:confirm`.
     */
    SoulStr id;
    /**
     * The action's payload as SNBT (a dialog's inputs as a compound); empty without one.
     */
    SoulStr payload;
};

/**
 * `PLAYER_FOOD_LEVEL_CHANGE`. Since 1.3.
 */
struct SoulFoodLevelEvent {
    /**
     * Header; cancellable: the food level stays.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The new food level (may be above 20 when eating; the server clamps it);
     * changeable.
     */
    int32_t food_level;
    /**
     * The food item eaten; empty for exhaustion, the Saturation effect and cake.
     */
    SoulItemStack item;
};

/**
 * `PLAYER_BUCKET`. Since 1.3.
 */
struct SoulBucketEvent {
    /**
     * Header; cancellable: nothing changes and the client is corrected.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * One of `bucket_action`.
     */
    uint32_t action;
    /**
     * One of `hand`.
     */
    uint32_t hand;
    /**
     * The block the fluid goes into (`EMPTY`) or comes from (`FILL`).
     */
    SoulBlockPos pos;
    /**
     * The block clicked.
     */
    SoulBlockPos clicked;
    /**
     * The face clicked, one of `face`.
     */
    uint32_t face;
    /**
     * The bucket in the hand.
     */
    SoulItemStack bucket;
    /**
     * What the hand holds afterwards; changeable (write another stack, which the
     * host copies, or change this one).
     */
    SoulItemStack result;
};

/**
 * `PLAYER_LOCALE_CHANGE`. Since 1.3.
 */
struct SoulLocaleChangeEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The new language, e.g. `en_us`.
     */
    SoulStr locale;
};

/**
 * `PLAYER_PICKUP_ARROW`. Since 1.3.
 */
struct SoulPickupArrowEvent {
    /**
     * Header; cancellable: the arrow stays.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The arrow or trident.
     */
    SoulUuid arrow;
    /**
     * The stack the player gets.
     */
    SoulItemStack item;
};

/**
 * `PLAYER_EGG_THROW`. Since 1.3.
 */
struct SoulEggThrowEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The player who threw it.
     */
    SoulUuid player;
    /**
     * The egg.
     */
    SoulUuid egg;
    /**
     * Whether mobs hatch; changeable.
     */
    SoulBool hatching;
    /**
     * How many hatch; changeable.
     */
    uint32_t hatches;
    /**
     * The entity type that hatches, e.g. the key of `minecraft:chicken`; changeable
     * (another mob hatches as an adult).
     */
    SoulKey hatch_type;
};

/**
 * `PLAYER_RECIPE_BOOK_CLICK`. Since 1.3.
 */
struct SoulRecipeBookClickEvent {
    /**
     * Header; cancellable: nothing is placed.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The recipe, e.g. `minecraft:oak_planks`.
     */
    SoulStr recipe;
    /**
     * Whether as many as possible are placed (shift click); changeable.
     */
    SoulBool make_all;
};

/**
 * `PLAYER_ADVANCEMENT_CRITERION`. Since 1.3.
 */
struct SoulAdvancementCriterionEvent {
    /**
     * Header; cancellable: the criterion stays open.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The advancement, e.g. `minecraft:story/mine_stone`.
     */
    SoulStr advancement;
    /**
     * The criterion's name.
     */
    SoulStr criterion;
};

/**
 * `TAB_COMPLETE`. Since 1.30.
 */
struct SoulTabCompleteEvent {
    /**
     * Header; cancellable: the player gets no suggestions.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The whole line as typed, with its `/` for a command.
     */
    SoulStr line;
    /**
     * Where in `line` (a byte offset) the range starts that the suggestions replace;
     * changeable.
     */
    uint32_t start;
    /**
     * The suggestions of the server's command tree (with those of the plugins'
     * providers), as plain text.
     */
    SoulItems_Str suggestions;
    /**
     * Replaces the suggestions: a JSON array of strings or of
     * `{"text": ..., "tooltip": <text component>}`.
     */
    const SoulTextOut *suggestions_out;
};

/**
 * `PLAYER_EDIT_BOOK`. Since 1.30.
 */
struct SoulEditBookEvent {
    /**
     * Header; cancellable: the book stays as it was.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The inventory slot of the book (0 to 8 the hotbar, 40 the off hand).
     */
    uint32_t slot;
    /**
     * The book before.
     */
    SoulItemStack previous;
    /**
     * The book as it will be (a written book when signing).
     */
    SoulItemStack book;
    /**
     * Whether the player signs it; changeable (false: it stays a writable book with
     * the new pages).
     */
    SoulBool signing;
    /**
     * Replaces the new book (one stack: its pages and title count; its item type is
     * kept).
     */
    const SoulItemsOut *book_out;
};

/**
 * `PLAYER_HARVEST_BLOCK`. Since 1.30.
 */
struct SoulHarvestBlockEvent {
    /**
     * Header; cancellable: nothing is harvested.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The block harvested (a sweet berry bush, cave vines with glow berries).
     */
    SoulBlockPos pos;
    /**
     * The hand used, one of `hand`.
     */
    uint32_t hand;
    /**
     * What the player harvests.
     */
    SoulItems_ItemStack drops;
    /**
     * Replaces what is harvested.
     */
    const SoulItemsOut *drops_out;
};

/**
 * `PLAYER_ITEM_FRAME_CHANGE`. Since 1.30.
 */
struct SoulItemFrameChangeEvent {
    /**
     * Header; cancellable: the frame stays as it is.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The item frame.
     */
    SoulUuid frame;
    /**
     * One of `item_frame_action`.
     */
    uint32_t action;
    /**
     * The item put in, taken out or turned.
     */
    SoulItemStack item;
    /**
     * Replaces the item put in (`item_frame_action::PLACE`; one stack).
     */
    const SoulItemsOut *item_out;
};

/**
 * `COOKIE_RESPONSE`. Since 1.30.
 */
struct SoulCookieEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The cookie's key, e.g. `myplugin:session`.
     */
    SoulStr key;
    /**
     * Whether the client has the cookie.
     */
    SoulBool present;
    /**
     * Its value (empty when not present).
     */
    SoulBytes value;
};

/**
 * `PERMISSIONS_CHANGED`. Since 1.30.
 */
struct SoulPermissionsEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The node that changed.
     */
    SoulStr node;
    /**
     * One of `permission_change`.
     */
    uint32_t change;
};

/**
 * `PLAYER_TRACK_ENTITY` and `PLAYER_UNTRACK_ENTITY`. Since 1.37.
 */
struct SoulTrackEntityEvent {
    /**
     * Header; cancellable for `PLAYER_TRACK_ENTITY`.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * `PLAYER_UNTRACK_ENTITY`: the entity left its world (removed, unloaded) and reads
     * of it fail; `at` is where it was last.
     */
    SoulBool removed;
    /**
     * Where the entity is, or was last.
     */
    SoulLocation at;
    /**
     * Its network id (`Entity.getEntityId`), for a removed entity too.
     */
    int32_t network_id;
};

/**
 * `PLAYER_PICK_BLOCK` and `PLAYER_PICK_ENTITY`. Since 1.32.
 */
struct SoulPickItemEvent {
    /**
     * Header; cancellable: nothing is picked.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * `PLAYER_PICK_BLOCK`: the block.
     */
    SoulBlockPos pos;
    /**
     * `PLAYER_PICK_ENTITY`: the entity.
     */
    SoulUuid entity;
    /**
     * The stack the player picks.
     */
    SoulItemStack item;
    /**
     * Whether the client asked for the block's or entity's data with it.
     */
    SoulBool include_data;
    /**
     * The hotbar slot (0 to 8) the stack goes to and that is selected; changeable.
     */
    int32_t target_slot;
    /**
     * The inventory slot (0 to 35) that holds the stack, -1 for none (a player with
     * infinite materials gets a new one); changeable.
     */
    int32_t source_slot;
};

/**
 * `ENTITY_DAMAGE`.
 */
struct SoulEntityDamageEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The damage type.
     */
    SoulKey damage_type;
    /**
     * The damage after armour-independent scaling; changeable.
     */
    float amount;
    /**
     * The entity responsible (the shooter of a projectile; `Uuid::NIL` for none).
     */
    SoulUuid attacker;
    /**
     * The entity that hit directly (the projectile; `Uuid::NIL` for none).
     */
    SoulUuid direct;
    /**
     * Since 1.21. The damage protection of the entity's enchanted equipment against
     * this damage (`EnchantmentHelper.getDamageProtection`, before the cap of 20); 0
     * for none or damage that bypasses enchantments. Chance conditions of an
     * enchantment's effect count as met.
     */
    float protection;
    /**
     * Since 1.41. The entity's armour (`getArmorValue`) when the event fires: what
     * the server reduces the damage with after the event unless the damage type
     * bypasses armour. 0 for an entity without armour.
     */
    float armor;
    /**
     * Since 1.41. Its armour toughness (`ARMOR_TOUGHNESS`) when the event fires.
     */
    float toughness;
    /**
     * Since 1.41. The amplifier of its Resistance effect, -1 for none.
     */
    int32_t resistance;
    /**
     * Since 1.41. Its absorption (`getAbsorptionAmount`), which takes the damage left
     * before its health.
     */
    float absorption;
    /**
     * Since 1.41. It wears something on its head: damage of `#damages_helmet` is cut
     * to three quarters (Bukkit's `HARD_HAT` modifier).
     */
    SoulBool helmet;
};

/**
 * `ENTITY_DEATH`.
 */
struct SoulEntityDeathEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The damage type that killed it.
     */
    SoulKey damage_type;
    /**
     * The entity responsible (`Uuid::NIL` for none).
     */
    SoulUuid killer;
};

/**
 * Since 1.50. `ENTITY_DYING`: before anything of the death happens. The handlers run with
 * the entity still in the world and what it carries still on it; it loses that after the
 * event, whatever they put there.
 */
struct SoulEntityDyingEvent {
    /**
     * Header; cancellable: it lives on with `revive_health`.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The entity responsible (`Uuid::NIL` for none).
     */
    SoulUuid killer;
    /**
     * The damage type that kills it.
     */
    SoulKey damage_type;
    /**
     * What it drops.
     */
    SoulItems_ItemStack drops;
    /**
     * Replaces the drops (none for no drops).
     */
    const SoulItemsOut *drops_out;
    /**
     * The experience it drops; changeable.
     */
    int32_t experience;
    /**
     * The sound of the death; changeable, `key::NONE`
     * for none.
     */
    SoulKey sound;
    /**
     * Its category, one of
     * `sound_source`; changeable.
     */
    uint32_t sound_source;
    /**
     * Its volume; changeable.
     */
    float sound_volume;
    /**
     * Its pitch; changeable.
     */
    float sound_pitch;
    /**
     * Whether it plays; changeable.
     */
    SoulBool play_sound;
    /**
     * The health it lives on with when a handler cancels the event (its maximum health);
     * changeable.
     */
    double revive_health;
};

/**
 * `ENTITY_SPAWN`.
 */
struct SoulEntitySpawnEvent {
    /**
     * Header; cancellable: it is not added.
     */
    SoulEventHeader header;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * One of `spawn_reason`.
     */
    uint32_t reason;
    /**
     * Where.
     */
    SoulLocation at;
    /**
     * The parent or spawner entity, `Uuid::NIL` for none.
     */
    SoulUuid parent;
};

/**
 * `ENTITY_DROPS`.
 */
struct SoulEntityDropsEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The killer (`Uuid::NIL` for none).
     */
    SoulUuid killer;
    /**
     * The damage type.
     */
    SoulKey damage_type;
    /**
     * The drops (a player's: its inventory).
     */
    SoulItems_ItemStack drops;
    /**
     * Replaces the drops (none for no drops).
     */
    const SoulItemsOut *drops_out;
    /**
     * The experience; changeable.
     */
    int32_t experience;
};

/**
 * `ENTITY_TARGET`.
 */
struct SoulEntityTargetEvent {
    /**
     * Header; cancellable: it keeps its target.
     */
    SoulEventHeader header;
    /**
     * The mob.
     */
    SoulUuid entity;
    /**
     * The new target, `Uuid::NIL` when it forgets it.
     */
    SoulUuid target;
    /**
     * One of `target_reason`.
     */
    uint32_t reason;
};

/**
 * `ENTITY_EXPLODE`.
 */
struct SoulExplodeEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * Its source entity, `Uuid::NIL` for a block.
     */
    SoulUuid source;
    /**
     * The block that exploded (a bed or respawn anchor), when the source is no entity.
     */
    SoulBlockPos source_pos;
    /**
     * That block's state, `block_state::NONE` for an entity source.
     */
    SoulBlockState source_state;
    /**
     * The centre.
     */
    SoulVec3 center;
    /**
     * The radius; changeable.
     */
    float radius;
    /**
     * Flags from `worlds::explode_flag`; changeable.
     */
    uint32_t flags;
    /**
     * The blocks (not air) it would blow up.
     */
    SoulItems_BlockPos blocks;
    /**
     * One byte per entry of `blocks`, 1 at the start: a handler sets an entry to 0 to
     * keep that block.
     */
    SoulItemsMut_u8 destroy;
};

/**
 * `ENTITY_PICKUP_ITEM`.
 */
struct SoulPickupEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The entity that picks up (a player or a mob).
     */
    SoulUuid entity;
    /**
     * The item, arrow or trident entity.
     */
    SoulUuid item_entity;
    /**
     * The stack.
     */
    SoulItemStack item;
    /**
     * How many it takes.
     */
    uint32_t count;
};

/**
 * `ENTITY_TAME`.
 */
struct SoulTameEvent {
    /**
     * Header; cancellable: the attempt fails.
     */
    SoulEventHeader header;
    /**
     * The animal.
     */
    SoulUuid entity;
    /**
     * The new owner.
     */
    SoulUuid owner;
};

/**
 * `ENTITY_BREED`.
 */
struct SoulBreedEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The child (not yet added).
     */
    SoulUuid child;
    /**
     * One parent.
     */
    SoulUuid mother;
    /**
     * The other parent.
     */
    SoulUuid father;
    /**
     * The player who bred them (`Uuid::NIL` for none).
     */
    SoulUuid breeder;
    /**
     * The experience; changeable.
     */
    int32_t experience;
};

/**
 * `ENTITY_PORTAL`.
 */
struct SoulPortalEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The entity (players too).
     */
    SoulUuid entity;
    /**
     * One of `portal_kind`.
     */
    uint32_t portal;
    /**
     * Where it is.
     */
    SoulLocation from;
    /**
     * The destination; changeable, also its world.
     */
    SoulLocation to;
};

/**
 * `ENTITY_TRANSFORM`.
 */
struct SoulTransformEvent {
    /**
     * Header; cancellable: it stays.
     */
    SoulEventHeader header;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The new entity.
     */
    SoulUuid new_entity;
    /**
     * The new type.
     */
    SoulKey new_kind;
    /**
     * One of `transform_reason`.
     */
    uint32_t reason;
};

/**
 * `ENTITY_RESURRECT`.
 */
struct SoulEntityEvent {
    /**
     * Header; cancellable where the kind says so.
     */
    SoulEventHeader header;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
};

/**
 * `SHEEP_DYE_WOOL`.
 */
struct SoulSheepDyeEvent {
    /**
     * Header; cancellable: the dye stays.
     */
    SoulEventHeader header;
    /**
     * The sheep.
     */
    SoulUuid entity;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The dye colour, e.g. `lime`.
     */
    SoulStr color;
};

/**
 * `ENTITY_DROP_ITEM`.
 */
struct SoulEntityDropItemEvent {
    /**
     * Header; cancellable: nothing drops.
     */
    SoulEventHeader header;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The item type.
     */
    SoulKey item;
    /**
     * Since 1.32. The item entity, made but not yet in the world (Bukkit's
     * `getItemDrop`; its stack is the drop); cancelled, it goes again.
     */
    SoulUuid drop;
};

/**
 * `ENTITY_ATTRIBUTE_CHANGE` (not for the transient modifiers of effects and
 * equipment).
 */
struct SoulAttributeChangeEvent {
    /**
     * Header; cancellable: the command fails.
     */
    SoulEventHeader header;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The attribute.
     */
    SoulKey attribute;
    /**
     * One of `attribute_change`.
     */
    uint32_t change;
    /**
     * The modifier id (empty for the base value).
     */
    SoulStr modifier;
    /**
     * The new base value or the modifier's amount.
     */
    double amount;
    /**
     * The modifier's operation (`entities::attribute_op`).
     */
    uint32_t operation;
};

/**
 * `PROJECTILE_LAUNCH`.
 */
struct SoulProjectileLaunchEvent {
    /**
     * Header; cancellable: it is removed.
     */
    SoulEventHeader header;
    /**
     * The projectile.
     */
    SoulUuid projectile;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * Its shooter (`Uuid::NIL` for none).
     */
    SoulUuid shooter;
};

/**
 * `PROJECTILE_HIT`.
 */
struct SoulProjectileHitEvent {
    /**
     * Header; cancellable: the hit is ignored.
     */
    SoulEventHeader header;
    /**
     * The projectile.
     */
    SoulUuid projectile;
    /**
     * Its shooter (`Uuid::NIL` for none).
     */
    SoulUuid shooter;
    /**
     * The entity hit (`Uuid::NIL` for a block).
     */
    SoulUuid entity;
    /**
     * The block hit.
     */
    SoulBlockPos pos;
    /**
     * Its state (`block_state::NONE` for an entity hit).
     */
    SoulBlockState state;
    /**
     * The face hit, one of `face`.
     */
    uint32_t face;
};

/**
 * `VEHICLE_ENTER` and `VEHICLE_EXIT`.
 */
struct SoulVehicleEvent {
    /**
     * Header; cancellable where the kind says so.
     */
    SoulEventHeader header;
    /**
     * The passenger.
     */
    SoulUuid passenger;
    /**
     * The vehicle.
     */
    SoulUuid vehicle;
};

/**
 * `ENTITY_REGAIN_HEALTH`. Since 1.3.
 */
struct SoulRegainHealthEvent {
    /**
     * Header; cancellable: no health is regained.
     */
    SoulEventHeader header;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The health regained; changeable.
     */
    float amount;
    /**
     * One of `regain_reason`.
     */
    uint32_t reason;
    /**
     * Since 1.18. `SATIATED`: the fast regeneration of a full food bar with saturation.
     */
    SoulBool fast;
};

/**
 * `ENTITY_COMBUST`. Since 1.3.
 */
struct SoulCombustEvent {
    /**
     * Header; cancellable: the entity does not catch fire.
     */
    SoulEventHeader header;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * How long it burns, in seconds; changeable.
     */
    float seconds;
    /**
     * One of `combust_cause`.
     */
    uint32_t cause;
    /**
     * The entity that sets it on fire (`Uuid::NIL` unless the cause is an entity).
     */
    SoulUuid combuster;
    /**
     * The block that sets it on fire (for the cause block).
     */
    SoulBlockPos pos;
};

/**
 * `ENTITY_SHOOT_BOW`. Since 1.3.
 */
struct SoulShootBowEvent {
    /**
     * Header; cancellable: no projectile and no wear of the weapon, the ammunition is used
     * up (a crossbow with all it had loaded). Before 1.49 it stayed.
     */
    SoulEventHeader header;
    /**
     * The shooter.
     */
    SoulUuid shooter;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The bow or crossbow.
     */
    SoulItemStack bow;
    /**
     * The ammunition shot.
     */
    SoulItemStack consumable;
    /**
     * The projectile (not in the world yet). Since 1.49 handlers read and write it like
     * any entity, and it is changeable: another entity's UUID (or `Uuid::NIL`) takes
     * its place. It does not fly then, but the shot counts: the ammunition is used up
     * and the weapon wears.
     */
    SoulUuid projectile;
    /**
     * Its type.
     */
    SoulKey projectile_kind;
    /**
     * The hand holding the bow (`hand`).
     */
    uint32_t hand;
    /**
     * The force: a bow's draw (0 to 1), a crossbow's projectile speed. Before 1.48 a
     * bow's was the arrow's speed: three times the draw of a player, 1.6 of a mob.
     */
    float force;
};

/**
 * `ENTITY_LOAD_CROSSBOW`. Since 1.52.
 */
struct SoulLoadCrossbowEvent {
    /**
     * Header; cancellable: the crossbow stays empty and nothing is used up.
     */
    SoulEventHeader header;
    /**
     * Who loads it.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The crossbow, not loaded yet.
     */
    SoulItemStack crossbow;
    /**
     * The hand holding it (`hand`).
     */
    uint32_t hand;
    /**
     * Whether the load uses up the arrow or rocket; changeable. A projectile that cost
     * nothing cannot be picked up, except in creative mode.
     */
    SoulBool consume;
};

/**
 * `ENTITY_CHANGE_BLOCK`. Since 1.3.
 */
struct SoulChangeBlockEvent {
    /**
     * Header; cancellable: the block stays.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The block.
     */
    SoulBlockPos pos;
    /**
     * The state the block is about to get.
     */
    SoulBlockState state;
};

/**
 * `POTION_SPLASH`. Since 1.3.
 */
struct SoulPotionSplashEvent {
    /**
     * Header; cancellable: no effects are applied (the potion breaks anyway).
     */
    SoulEventHeader header;
    /**
     * The potion.
     */
    SoulUuid potion;
    /**
     * Its thrower (`Uuid::NIL` for none).
     */
    SoulUuid shooter;
    /**
     * The entities in reach.
     */
    SoulItems_Uuid entities;
    /**
     * Their intensities (0 to 1) in the order of `entities`; changeable (0 leaves the
     * entity out).
     */
    SoulItemsMut_f64 intensities;
};

/**
 * Since 1.8. A slot of an `EquipmentChangeEvent`.
 */
struct SoulEquipmentChange {
    /**
     * The slot (`equipment_slot`).
     */
    uint32_t slot;
    /**
     * The stack before.
     */
    SoulItemStack old_item;
    /**
     * The stack now.
     */
    SoulItemStack new_item;
};

/**
 * Since 1.8. `EQUIPMENT_CHANGE`.
 */
struct SoulEquipmentChangeEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The living entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The slots that changed, in `EquipmentSlot` order.
     */
    SoulItems_EquipmentChange changes;
};

/**
 * `ENTITY_EXHAUSTION`. Since 1.4.
 */
struct SoulExhaustionEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * One of `exhaustion_reason`.
     */
    uint32_t reason;
    /**
     * The exhaustion; changeable.
     */
    float amount;
};

/**
 * `ITEM_DAMAGE`. Since 1.4.
 */
struct SoulItemDamageEvent {
    /**
     * Header; cancellable: the item keeps its durability.
     */
    SoulEventHeader header;
    /**
     * The entity holding or wearing it.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The item.
     */
    SoulItemStack item;
    /**
     * The damage after Unbreaking; changeable.
     */
    int32_t damage;
    /**
     * The damage before Unbreaking.
     */
    int32_t original;
};

/**
 * `ITEM_BREAK`. Since 1.4.
 */
struct SoulEntityItemEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The item (before it broke).
     */
    SoulItemStack item;
};

/**
 * `PLAYER_ITEM_MEND`. Since 1.4.
 */
struct SoulItemMendEvent {
    /**
     * Header; cancellable: the experience goes to the player instead.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The item.
     */
    SoulItemStack item;
    /**
     * The equipment slot, one of `players::equipment_slot`.
     */
    uint32_t slot;
    /**
     * The orb.
     */
    SoulUuid orb;
    /**
     * The durability it repairs; changeable.
     */
    int32_t repair;
    /**
     * The experience it uses for that.
     */
    int32_t experience;
};

/**
 * `PLAYER_LEVEL_CHANGE`. Since 1.4.
 */
struct SoulLevelChangeEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The level before.
     */
    int32_t old_level;
    /**
     * The level now.
     */
    int32_t new_level;
};

/**
 * `ENTITY_TOGGLE`. Since 1.4.
 */
struct SoulEntityToggleEvent {
    /**
     * Header; cancellable: nothing changes.
     */
    SoulEventHeader header;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * One of `toggle_kind`.
     */
    uint32_t toggle;
    /**
     * Whether it starts.
     */
    SoulBool on;
};

/**
 * `ENTITY_MERGE`. Since 1.4.
 */
struct SoulMergeEvent {
    /**
     * Header; cancellable: both stay.
     */
    SoulEventHeader header;
    /**
     * The item or orb that merges into the other and goes.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The one that stays.
     */
    SoulUuid target;
};

/**
 * `PRE_CREATURE_SPAWN`. Since 1.4.
 */
struct SoulPreSpawnEvent {
    /**
     * Header; cancellable: no mob is made.
     */
    SoulEventHeader header;
    /**
     * The mob's type.
     */
    SoulKey kind;
    /**
     * Where.
     */
    SoulLocation at;
    /**
     * One of `spawn_reason`.
     */
    uint32_t reason;
    /**
     * The spawner (`spawn_reason::SPAWNER` only).
     */
    SoulBlockPos spawner;
    /**
     * When cancelled: whether the spawner or the spawn cycle stops trying this tick;
     * changeable.
     */
    SoulBool abort;
};

/**
 * `ENTITY_POTION_EFFECT`. Since 1.4.
 */
struct SoulPotionEffectEvent {
    /**
     * Header; cancellable: nothing changes.
     */
    SoulEventHeader header;
    /**
     * The living entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The effect, e.g. the key of `minecraft:speed`.
     */
    SoulKey effect;
    /**
     * One of `effect_action`.
     */
    uint32_t action;
    /**
     * One of `effect_cause`.
     */
    uint32_t cause;
    /**
     * The entity that applies it (`Uuid::NIL` for none).
     */
    SoulUuid source;
    /**
     * Whether there was an effect before; the `old_` fields are 0 otherwise.
     */
    SoulBool had_old;
    /**
     * Its amplifier (0 is level I).
     */
    int32_t old_amplifier;
    /**
     * Its duration in ticks (-1: infinite).
     */
    int32_t old_duration;
    /**
     * Its bits of `effect_flag`.
     */
    uint32_t old_flags;
    /**
     * Whether there is an effect after; the `new_` fields are 0 otherwise.
     */
    SoulBool has_new;
    /**
     * Its amplifier.
     */
    int32_t new_amplifier;
    /**
     * Its duration in ticks.
     */
    int32_t new_duration;
    /**
     * Its bits of `effect_flag`.
     */
    uint32_t new_flags;
    /**
     * `effect_action::CHANGED`: whether the new effect replaces the old one;
     * changeable.
     */
    SoulBool replace;
};

/**
 * `GAMEPLAY_ACTION`, `ENTITY_AIR_CHANGE`, `ENTITY_WORLD_CHANGE`. Since 1.4. One record for the smaller actions of entities;
 * `Self::action` says which and which fields it fills (the others are empty).
 */
struct SoulActionEvent {
    /**
     * Header; cancellable where the action says so.
     */
    SoulEventHeader header;
    /**
     * One of `gameplay_action`.
     */
    uint32_t action;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * A second entity (`Uuid::NIL` for none).
     */
    SoulUuid other;
    /**
     * Its type.
     */
    SoulKey other_kind;
    /**
     * A third entity (`Uuid::NIL` for none).
     */
    SoulUuid holder;
    /**
     * A code of the action.
     */
    uint32_t cause;
    /**
     * An identifier of the action.
     */
    SoulKey key;
    /**
     * An item.
     */
    SoulItemStack item;
    /**
     * A second item.
     */
    SoulItemStack other_item;
    /**
     * A block.
     */
    SoulBlockPos pos;
    /**
     * Where from.
     */
    SoulLocation from;
    /**
     * Where to, or a vector as its position; changeable where the action says so.
     */
    SoulLocation to;
    /**
     * A number; changeable where the action says so.
     */
    double amount;
    /**
     * An integer; changeable where the action says so.
     */
    int32_t value;
    /**
     * A second integer.
     */
    int32_t extra;
    /**
     * Flags; changeable where the action says so.
     */
    uint32_t flags;
};

/**
 * `BLOCK_DROP`.
 */
struct SoulBlockDropEvent {
    /**
     * Header; cancellable: nothing drops.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * Who broke it (`Uuid::NIL` for none).
     */
    SoulUuid player;
    /**
     * The block.
     */
    SoulBlockPos pos;
    /**
     * The broken state.
     */
    SoulBlockState state;
    /**
     * The drops.
     */
    SoulItems_ItemStack drops;
    /**
     * Replaces the drops.
     */
    const SoulItemsOut *drops_out;
    /**
     * The experience; changeable.
     */
    int32_t experience;
    /**
     * Since 1.34. The block entity before a player removed it, as SNBT, or empty.
     */
    SoulStr block_entity;
    /**
     * Since 1.48. The item entity of each entry of `drops`, made but not yet in the
     * world: a handler reads and changes them (their stacks too) with the entity
     * functions, and one it removes does not drop. Entity queries leave them out. What
     * is left joins the world after the event.
     */
    SoulItems_Uuid entities;
    /**
     * Since 1.48. One byte per entry of `entities`, 1 at the start: a handler sets an
     * entry to 0 so that item does not drop.
     */
    SoulItemsMut_u8 add;
};

/**
 * `BLOCK_GROW`, `BLOCK_FORM`, `BLOCK_SPREAD`, `BLOCK_FADE`, `LEAVES_DECAY` and
 * `BLOCK_BURN`.
 */
struct SoulBlockChangeEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The block.
     */
    SoulBlockPos pos;
    /**
     * Its state now.
     */
    SoulBlockState old_state;
    /**
     * The state it gets (`block_state::NONE` for leaves that decay and burnt blocks:
     * they become air).
     */
    SoulBlockState new_state;
};

/**
 * `BLOCK_FLUID_FLOW`.
 */
struct SoulFluidFlowEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The block the fluid flows from.
     */
    SoulBlockPos from;
    /**
     * The block it flows into.
     */
    SoulBlockPos pos;
    /**
     * That block's state now.
     */
    SoulBlockState old_state;
    /**
     * The state it gets.
     */
    SoulBlockState new_state;
};

/**
 * `BLOCK_IGNITE`.
 */
struct SoulIgniteEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The fire's block.
     */
    SoulBlockPos pos;
    /**
     * One of `ignite_cause`.
     */
    uint32_t cause;
    /**
     * The entity that caused it (`Uuid::NIL` when unknown).
     */
    SoulUuid entity;
    /**
     * The player that caused it (`Uuid::NIL` when unknown).
     */
    SoulUuid player;
};

/**
 * `STRUCTURE_GROW`.
 */
struct SoulStructureGrowEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The sapling or mushroom.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The player when bone meal did it (`Uuid::NIL` otherwise).
     */
    SoulUuid player;
};

/**
 * `BLOCK_PISTON`.
 */
struct SoulPistonEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The piston.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * Whether it extends (else it retracts).
     */
    SoulBool extending;
    /**
     * Its facing, one of `face`.
     */
    uint32_t facing;
    /**
     * The blocks it moves.
     */
    SoulItems_BlockPos moved;
    /**
     * The blocks it breaks.
     */
    SoulItems_BlockPos broken;
};

/**
 * `SIGN_CHANGE`.
 */
struct SoulSignChangeEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The sign.
     */
    SoulBlockPos pos;
    /**
     * Whether the front side changes (else the back).
     */
    SoulBool front;
    /**
     * The four lines as plain text.
     */
    SoulItems_Str lines;
    /**
     * Replaces the lines: a JSON array of four texts (strings or components).
     */
    const SoulTextOut *lines_out;
};

/**
 * `BLOCK_DISPENSE`.
 */
struct SoulDispenseEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The dispenser or dropper.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The stack it dispenses; changeable.
     */
    SoulItemStack item;
};

/**
 * `BLOCK_REDSTONE`.
 */
struct SoulRedstoneEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The component.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The power it had (0 to 15).
     */
    int32_t old_power;
    /**
     * The power it gets; changeable (0 to 15).
     */
    int32_t new_power;
};

/**
 * `NOTE_PLAY`.
 */
struct SoulNotePlayEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The note block.
     */
    SoulBlockPos pos;
    /**
     * Its instrument as the block state names it, e.g. `harp`.
     */
    SoulStr instrument;
    /**
     * The note (0 to 24); changeable.
     */
    int32_t note;
};

/**
 * `BELL_RING`.
 */
struct SoulBellRingEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The bell.
     */
    SoulBlockPos pos;
    /**
     * The side it was hit on, one of `face`.
     */
    uint32_t face;
    /**
     * Who rang it (`Uuid::NIL` for redstone).
     */
    SoulUuid entity;
};

/**
 * `BELL_RESONATE`.
 */
struct SoulBellResonateEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The bell.
     */
    SoulBlockPos pos;
    /**
     * The raiders it reveals.
     */
    SoulItems_Uuid raiders;
    /**
     * Per raider: 1 reveals it; a handler sets 0 to keep it hidden.
     */
    SoulItemsMut_Bool reveal;
};

/**
 * `TNT_PRIME`.
 */
struct SoulTntPrimeEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The TNT.
     */
    SoulBlockPos pos;
    /**
     * One of `tnt_cause`.
     */
    uint32_t cause;
    /**
     * The entity that primed it (`Uuid::NIL` for none).
     */
    SoulUuid entity;
    /**
     * Whether `source` is set.
     */
    SoulBool has_source;
    /**
     * The block that primed it: the fire, the redstone source or the dispenser.
     */
    SoulBlockPos source;
};

/**
 * `SPONGE_ABSORB`.
 */
struct SoulSpongeAbsorbEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The sponge.
     */
    SoulBlockPos pos;
    /**
     * The water blocks it takes.
     */
    SoulItems_BlockPos blocks;
    /**
     * Per block: 1 takes it; a handler sets 0 to leave it.
     */
    SoulItemsMut_Bool keep;
};

/**
 * `CAULDRON_LEVEL_CHANGE`.
 */
struct SoulCauldronEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The cauldron.
     */
    SoulBlockPos pos;
    /**
     * Its state now.
     */
    SoulBlockState old_state;
    /**
     * The state it gets; changeable.
     */
    SoulBlockState new_state;
    /**
     * The entity behind it (`Uuid::NIL` for none).
     */
    SoulUuid entity;
    /**
     * One of `cauldron_reason`.
     */
    uint32_t reason;
};

/**
 * `BLOCK_PHYSICS`.
 */
struct SoulPhysicsEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The block that reacts.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The block that changed next to it.
     */
    SoulBlockPos source;
    /**
     * That block's state.
     */
    SoulBlockState source_state;
};

/**
 * `BLOCK_PHYSICS_BATCH`. Since 1.29. The `BLOCK_PHYSICS` events of one block change's
 * neighbours, in the order the single events would fire, for a handler with
 * `subscribe_flag::BATCH`. Each entry is one
 * event; the world does not change between them.
 */
struct SoulPhysicsBatchEvent {
    /**
     * Header; `cancelled` is unused and stays 0: each entry has its own.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The state of the block that changed (the `source_state` of every entry).
     */
    SoulBlockState source_state;
    /**
     * The events (at least 2); valid only during the call.
     */
    SoulItemsMut_PhysicsEntry entries;
};

/**
 * One event of a `PhysicsBatchEvent`. Since 1.29.
 */
struct SoulPhysicsEntry {
    /**
     * The block that reacts.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The block that changed next to it.
     */
    SoulBlockPos source;
    /**
     * Cancelled (in: 0; out: the handlers' decision): it keeps its state.
     */
    uint32_t cancelled;
};

/**
 * `BLOCK_DAMAGE` and `BLOCK_DAMAGE_ABORT`.
 */
struct SoulBlockDamageEvent {
    /**
     * Header; cancellable (`BLOCK_DAMAGE`).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The block.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The side it is hit on, one of `face`.
     */
    uint32_t face;
    /**
     * The player's item.
     */
    SoulItemStack item;
    /**
     * Whether it breaks at once; changeable (`BLOCK_DAMAGE`).
     */
    SoulBool insta_break;
};

/**
 * `BLOCK_CAN_BUILD`.
 */
struct SoulCanBuildEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The player (`Uuid::NIL` for none).
     */
    SoulUuid player;
    /**
     * The block.
     */
    SoulBlockPos pos;
    /**
     * The state to place.
     */
    SoulBlockState state;
    /**
     * The hand, one of `hand`.
     */
    uint32_t hand;
    /**
     * Whether it may be placed; changeable.
     */
    SoulBool buildable;
};

/**
 * `BLOCK_DISPENSE_ARMOR` and `BLOCK_SHEAR_ENTITY`.
 */
struct SoulDispenseEntityEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The dispenser.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The armor or the shears.
     */
    SoulItemStack item;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * What shearing drops.
     */
    SoulItems_ItemStack drops;
    /**
     * Replaces the drops.
     */
    const SoulItemsOut *drops_out;
};

/**
 * `BLOCK_DISPENSE_LOOT` and `LOOT_GENERATE`.
 */
struct SoulLootEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The block (trial spawner, vault, container).
     */
    SoulBlockPos pos;
    /**
     * The container entity, e.g. a chest minecart (`Uuid::NIL` for a block).
     */
    SoulUuid entity;
    /**
     * The player behind it (`Uuid::NIL` for none).
     */
    SoulUuid player;
    /**
     * The loot table, e.g. `minecraft:chests/simple_dungeon`.
     */
    SoulStr loot_table;
    /**
     * The loot.
     */
    SoulItems_ItemStack drops;
    /**
     * Replaces the loot.
     */
    const SoulItemsOut *drops_out;
};

/**
 * `GENERIC_GAME_EVENT`.
 */
struct SoulGameSignalEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The game event, e.g. `minecraft:step`.
     */
    SoulKey event;
    /**
     * Where it happened.
     */
    SoulVec3 at;
    /**
     * The entity behind it (`Uuid::NIL` for none).
     */
    SoulUuid entity;
    /**
     * How far it reaches in blocks; changeable (`GENERIC_GAME_EVENT`).
     */
    int32_t radius;
};

/**
 * `ENTITY_BLOCK_FORM`.
 */
struct SoulEntityBlockFormEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The block.
     */
    SoulBlockPos pos;
    /**
     * Its state now.
     */
    SoulBlockState old_state;
    /**
     * The state it gets.
     */
    SoulBlockState new_state;
    /**
     * The entity.
     */
    SoulUuid entity;
};

/**
 * `SCULK_BLOOM`.
 */
struct SoulSculkBloomEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The catalyst.
     */
    SoulBlockPos pos;
    /**
     * The charge it spreads; changeable.
     */
    int32_t charge;
};

/**
 * `VAULT_DISPLAY_ITEM`.
 */
struct SoulBlockItemEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The block.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The item; changeable.
     */
    SoulItemStack item;
};

/**
 * `VAULT_CHANGE_STATE`.
 */
struct SoulPlayerBlockChangeEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The player behind it (`Uuid::NIL` for none).
     */
    SoulUuid player;
    /**
     * The block.
     */
    SoulBlockPos pos;
    /**
     * Its state now.
     */
    SoulBlockState old_state;
    /**
     * The state it gets.
     */
    SoulBlockState new_state;
};

/**
 * `BEACON_APPLY_EFFECT`.
 */
struct SoulBeaconApplyEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The beacon.
     */
    SoulBlockPos pos;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The effect.
     */
    SoulKey effect;
    /**
     * Its amplifier; changeable.
     */
    int32_t amplifier;
    /**
     * Its duration in ticks; changeable.
     */
    int32_t duration;
    /**
     * Whether it is the primary effect.
     */
    SoulBool primary;
};

/**
 * `BLOCK_BREAK_BLOCK`.
 */
struct SoulBlockBreakBlockEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The broken block.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The block that broke it.
     */
    SoulBlockPos source;
    /**
     * The drops.
     */
    SoulItems_ItemStack drops;
    /**
     * Replaces the drops.
     */
    const SoulItemsOut *drops_out;
};

/**
 * `BLOCK_BREAK_PROGRESS`.
 */
struct SoulBreakProgressEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The block.
     */
    SoulBlockPos pos;
    /**
     * Who breaks it.
     */
    SoulUuid entity;
    /**
     * The progress (0 to 1).
     */
    float progress;
};

/**
 * `BLOCK_PRE_DISPENSE`.
 */
struct SoulPreDispenseEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The dispenser or dropper.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The stack in the slot.
     */
    SoulItemStack item;
    /**
     * The slot.
     */
    int32_t slot;
};

/**
 * `PLAYER_SHEAR_BLOCK`.
 */
struct SoulShearBlockEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The block.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The shears.
     */
    SoulItemStack item;
    /**
     * The hand, one of `hand`.
     */
    uint32_t hand;
    /**
     * The drops.
     */
    SoulItems_ItemStack drops;
    /**
     * Replaces the drops.
     */
    const SoulItemsOut *drops_out;
};

/**
 * `TARGET_HIT`.
 */
struct SoulTargetHitEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The target block.
     */
    SoulBlockPos pos;
    /**
     * The projectile.
     */
    SoulUuid projectile;
    /**
     * The side it hit, one of `face`.
     */
    uint32_t face;
    /**
     * The signal strength (1 to 15); changeable.
     */
    int32_t signal;
};

/**
 * `BLOCK_DESTROY`.
 */
struct SoulBlockDestroyEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The block.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState old_state;
    /**
     * The state it gets.
     */
    SoulBlockState new_state;
    /**
     * Whether it drops; changeable.
     */
    SoulBool drops;
    /**
     * Whether the break effect plays; changeable.
     */
    SoulBool effect;
};

/**
 * `COMPOST_ITEM`.
 */
struct SoulCompostEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The composter.
     */
    SoulBlockPos pos;
    /**
     * The villager or player (`Uuid::NIL` for a hopper).
     */
    SoulUuid entity;
    /**
     * The item.
     */
    SoulItemStack item;
    /**
     * Whether the level rises; changeable. Before 1.52 it was set for every item.
     */
    SoulBool raise;
    /**
     * Since 1.52. By how many levels it rises, 0 for none; changeable.
     */
    int32_t levels;
};

/**
 * `BLOCK_RECEIVE_GAME_EVENT`. Since 1.3.
 */
struct SoulBlockGameEvent {
    /**
     * Header; cancellable: the block ignores the game event.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The listening block.
     */
    SoulBlockPos pos;
    /**
     * The game event, e.g. the key of `minecraft:step`.
     */
    SoulKey event;
    /**
     * The entity that caused it (zero for none).
     */
    SoulUuid source;
};

/**
 * Since 1.43. `MENU_LOCK`.
 */
struct SoulMenuLockEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The block.
     */
    SoulBlockPos pos;
    /**
     * Whether the menu opens: the block has no lock, the main-hand item unlocks it or
     * the player is a spectator; changeable.
     */
    SoulBool allowed;
    /**
     * Whether a menu that stays shut sends the player the locked message and sound;
     * changeable, for handlers that tell the player themselves.
     */
    SoulBool notify;
};

/**
 * `INVENTORY_OPEN` and `INVENTORY_CLOSE`.
 */
struct SoulMenuEvent {
    /**
     * Header; cancellable for opening.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The menu type, e.g. `minecraft:generic_9x3`.
     */
    SoulStr menu_type;
    /**
     * The container id.
     */
    uint32_t container;
    /**
     * The title as a JSON text component.
     */
    SoulStr title;
    /**
     * The block that opened it.
     */
    SoulBlockPos pos;
    /**
     * Whether a block opened it.
     */
    SoulBool has_pos;
    /**
     * Bits of `menu_flag`.
     */
    uint32_t flags;
};

/**
 * `INVENTORY_CLICK`.
 */
struct SoulClickEvent {
    /**
     * Header; cancellable: nothing changes and the client is corrected.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The menu type (`minecraft:inventory` for its own).
     */
    SoulStr menu_type;
    /**
     * The slot (`slot::OUTSIDE` outside).
     */
    int32_t slot;
    /**
     * The button.
     */
    int32_t button;
    /**
     * One of `click`.
     */
    uint32_t click;
    /**
     * The slot's stack.
     */
    SoulItemStack item;
    /**
     * The cursor's stack.
     */
    SoulItemStack cursor;
    /**
     * Bits of `menu_flag`.
     */
    uint32_t flags;
};

/**
 * `INVENTORY_DRAG`: the end of a drag over two slots or more. Since 1.53 a drag over one
 * slot is the click it is run as (`INVENTORY_CLICK`).
 */
struct SoulDragEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The menu type.
     */
    SoulStr menu_type;
    /**
     * The slots; since 1.53 only those that take some of the cursor's stack.
     */
    SoulItems_i32 slots;
    /**
     * One of `drag_type`.
     */
    uint32_t drag;
    /**
     * The cursor's stack before the drag.
     */
    SoulItemStack cursor;
    /**
     * Bits of `menu_flag`.
     */
    uint32_t flags;
    /**
     * Since 1.53. The stack of each of `slots` after the drag.
     */
    SoulItems_ItemStack results;
    /**
     * Since 1.53. What is left on the cursor after the drag; changeable (write another
     * stack, which the host copies, or change this one).
     */
    SoulItemStack rest;
};

/**
 * `CRAFT_PREPARE`.
 */
struct SoulCraftPrepareEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The recipe, empty for none.
     */
    SoulStr recipe;
    /**
     * The result; changeable (write another stack, which the host copies, or change
     * this one).
     */
    SoulItemStack result;
    /**
     * Since 1.43. Bits of `craft_prepare`.
     */
    uint32_t flags;
};

/**
 * `CRAFT_ITEM`.
 */
struct SoulCraftEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The recipe.
     */
    SoulStr recipe;
    /**
     * The result.
     */
    SoulItemStack result;
    /**
     * The click that takes it.
     */
    uint32_t click;
    /**
     * The click's button.
     */
    int32_t button;
};

/**
 * `ANVIL_PREPARE`.
 */
struct SoulAnvilPrepareEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The result; changeable.
     */
    SoulItemStack result;
    /**
     * The level cost; changeable.
     */
    int32_t cost;
    /**
     * The new name.
     */
    SoulStr name;
};

/**
 * `FURNACE_SMELT`.
 */
struct SoulSmeltEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The furnace.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The input.
     */
    SoulItemStack input;
    /**
     * The result; changeable.
     */
    SoulItemStack result;
};

/**
 * `FURNACE_BURN`.
 */
struct SoulFuelBurnEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The furnace.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The fuel.
     */
    SoulItemStack fuel;
    /**
     * The burn time in ticks; changeable.
     */
    int32_t burn_ticks;
};

/**
 * `FURNACE_EXTRACT`.
 */
struct SoulFurnaceExtractEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The furnace.
     */
    SoulBlockPos pos;
    /**
     * The stack taken.
     */
    SoulItemStack item;
    /**
     * The experience; changeable.
     */
    int32_t experience;
};

/**
 * `INVENTORY_MOVE_ITEM`.
 */
struct SoulItemMoveEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The source container's centre.
     */
    SoulVec3 from;
    /**
     * The target container's centre.
     */
    SoulVec3 to;
    /**
     * The hopper minecart (`Uuid::NIL` for a hopper).
     */
    SoulUuid minecart;
    /**
     * The stack moved. Since 1.53 changeable: write another stack, which the host
     * copies and puts into the target. A hopper gives one item for it; a dropper keeps
     * its item then.
     */
    SoulItemStack item;
};

/**
 * `ENCHANT_ITEM`.
 */
struct SoulEnchantEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The enchanting table.
     */
    SoulBlockPos pos;
    /**
     * The item. Since 1.53 changeable (write another stack, which the host copies, or
     * change this one); a changed item is put into its slot even when the event is
     * cancelled.
     */
    SoulItemStack item;
    /**
     * The level cost: the levels the player must have (the button takes 1 to 3 of them).
     * Since 1.53 changeable; above the player's level nothing is enchanted.
     */
    int32_t cost;
    /**
     * The enchantments as SNBT.
     */
    SoulStr enchantments;
    /**
     * Since 1.53. The button (0 to 2).
     */
    int32_t button;
    /**
     * Since 1.53. Replaces the enchantments, as SNBT like `enchantments`; with none
     * nothing is enchanted. Since 1.53 the event also fires with no `enchantments`
     * (plugins changed the offers), so that handlers can add some.
     */
    const SoulTextOut *enchantments_out;
};

/**
 * `BREW`.
 */
struct SoulBrewEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The brewing stand.
     */
    SoulBlockPos pos;
    /**
     * The results.
     */
    SoulItems_ItemStack results;
    /**
     * Replaces the results.
     */
    const SoulItemsOut *results_out;
};

/**
 * Since 1.5. `PREPARE_RESULT`, since 1.39 `TRADE_RESULT_UPDATE`.
 */
struct SoulResultPrepareEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The menu type, e.g. `minecraft:smithing`.
     */
    SoulStr menu_type;
    /**
     * The result; changeable (write another stack, which the host copies, or change
     * this one).
     */
    SoulItemStack result;
};

/**
 * One offer of an enchanting table (`EnchantPrepareEvent::offers`).
 */
struct SoulEnchantOffer {
    /**
     * The enchantment shown as a hint (`key::NONE` for no offer).
     */
    SoulKey enchantment;
    /**
     * Its level.
     */
    int32_t level;
    /**
     * The level cost (0 for no offer).
     */
    int32_t cost;
};

/**
 * Since 1.5. `ENCHANT_PREPARE`.
 */
struct SoulEnchantPrepareEvent {
    /**
     * Header; cancellable: no offers.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The enchanting table.
     */
    SoulBlockPos pos;
    /**
     * The item.
     */
    SoulItemStack item;
    /**
     * The bookshelves around the table (at most 15).
     */
    int32_t bonus;
    /**
     * The three offers; changeable in place.
     */
    SoulItemsMut_EnchantOffer offers;
};

/**
 * Since 1.5. `FURNACE_START_SMELT`, `CAMPFIRE_START` and `BREWING_START`.
 */
struct SoulCookStartEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The block.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The item it starts on (a brewing stand's ingredient).
     */
    SoulItemStack input;
    /**
     * The recipe, empty for brewing.
     */
    SoulStr recipe;
    /**
     * The ticks it takes; changeable.
     */
    int32_t ticks;
};

/**
 * Since 1.5. `BREWING_FUEL`.
 */
struct SoulBrewFuelEvent {
    /**
     * Header; cancellable: the fuel stays.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The brewing stand.
     */
    SoulBlockPos pos;
    /**
     * The fuel.
     */
    SoulItemStack fuel;
    /**
     * The brews it gives; changeable.
     */
    int32_t power;
    /**
     * Whether the fuel is used up; changeable.
     */
    SoulBool consume;
};

/**
 * Since 1.5. `INVENTORY_PICKUP_ITEM`.
 */
struct SoulContainerPickupEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The hopper's centre or the hopper minecart's position.
     */
    SoulVec3 pos;
    /**
     * The hopper minecart (`Uuid::NIL` for a hopper).
     */
    SoulUuid minecart;
    /**
     * The item entity.
     */
    SoulUuid entity;
    /**
     * Its stack.
     */
    SoulItemStack item;
};

/**
 * Since 1.5. `HOPPER_SEARCH`.
 */
struct SoulHopperSearchEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The hopper.
     */
    SoulBlockPos pos;
    /**
     * The block searched; changeable: the container of another block is used.
     */
    SoulBlockPos search;
    /**
     * Bits of `hopper_search`; `hopper_search::FOUND` is changeable.
     */
    uint32_t flags;
};

/**
 * Since 1.5. `CRAFTER_CRAFT`.
 */
struct SoulCrafterCraftEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The crafter.
     */
    SoulBlockPos pos;
    /**
     * The recipe.
     */
    SoulStr recipe;
    /**
     * The result; changeable.
     */
    SoulItemStack result;
};

/**
 * Since 1.5. `INVENTORY_CREATIVE`.
 */
struct SoulCreativeSlotEvent {
    /**
     * Header; cancellable: the client is corrected.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The slot of the inventory menu (-1 drops the stack).
     */
    int32_t slot;
    /**
     * The stack; changeable.
     */
    SoulItemStack item;
};

/**
 * Since 1.5. `TRADE_SELECT`.
 */
struct SoulTradeSelectEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The merchant (`Uuid::NIL` for a plugin's merchant).
     */
    SoulUuid merchant;
    /**
     * The trade's index.
     */
    int32_t index;
};

/**
 * Since 1.5. `PLAYER_TRADE`.
 */
struct SoulPlayerTradeEvent {
    /**
     * Header; cancellable: nothing is traded.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The merchant.
     */
    SoulUuid merchant;
    /**
     * The trade's index.
     */
    int32_t index;
    /**
     * The trade as Vanilla's offer SNBT (`buy`, `buyB`, `sell`, `uses`, `maxUses`,
     * `rewardExp`, `xp`, `priceMultiplier`, `specialPrice`, `demand`).
     */
    SoulStr trade;
    /**
     * Whether the trade gives experience; changeable.
     */
    SoulBool reward_exp;
    /**
     * Whether the trade counts as a use; changeable.
     */
    SoulBool increase_uses;
};

/**
 * Since 1.5. `VILLAGER_ACQUIRE_TRADE` and `VILLAGER_REPLENISH_TRADE`.
 */
struct SoulTradeEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The merchant.
     */
    SoulUuid merchant;
    /**
     * Its type.
     */
    SoulKey kind;
    /**
     * The trade's index (the next one for a new trade).
     */
    int32_t index;
    /**
     * The trade as Vanilla's offer SNBT (`PlayerTradeEvent::trade`).
     */
    SoulStr trade;
    /**
     * Replaces the trade (offer SNBT).
     */
    const SoulTextOut *trade_out;
};

/**
 * Since 1.5. `INVENTORY_SLOT_CHANGE` and `ARMOR_CHANGE`.
 */
struct SoulSlotChangeEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The slot of the inventory menu (armour: 5 head to 8 feet).
     */
    int32_t slot;
    /**
     * The stack before.
     */
    SoulItemStack old_item;
    /**
     * The stack now.
     */
    SoulItemStack new_item;
    /**
     * Whether the change triggers advancements (`INVENTORY_SLOT_CHANGE`); changeable.
     */
    SoulBool advancements;
};

/**
 * Since 1.5. `RECIPE_DISCOVER`.
 */
struct SoulRecipeDiscoverEvent {
    /**
     * Header; cancellable: the recipe stays locked.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The recipe.
     */
    SoulStr recipe;
    /**
     * Whether the client shows a toast; changeable.
     */
    SoulBool notify;
};

/**
 * Since 1.5. `MENU_SELECT`.
 */
struct SoulMenuSelectEvent {
    /**
     * Header; cancellable: the selection stays.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The menu type (`minecraft:stonecutter` or `minecraft:loom`).
     */
    SoulStr menu_type;
    /**
     * The index selected.
     */
    int32_t index;
    /**
     * The recipe or banner pattern selected.
     */
    SoulStr key;
    /**
     * Replaces the selection with another recipe or pattern of the menu's list.
     */
    const SoulTextOut *key_out;
};

/**
 * Since 1.5. `BEACON_EFFECT`.
 */
struct SoulBeaconEffectEvent {
    /**
     * Header; cancellable: nothing changes and the payment stays.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The beacon.
     */
    SoulBlockPos pos;
    /**
     * The primary effect (`key::NONE` for none); changeable.
     */
    SoulKey primary;
    /**
     * The secondary effect; changeable.
     */
    SoulKey secondary;
    /**
     * Whether the payment item is used up; changeable.
     */
    SoulBool consume;
};

/**
 * Since 1.5. `BUNDLE_SELECT`.
 */
struct SoulBundleSelectEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The slot of the open menu holding the bundle.
     */
    int32_t slot;
    /**
     * The bundle.
     */
    SoulItemStack bundle;
    /**
     * The index selected before (-1 for none).
     */
    int32_t previous;
    /**
     * The index selected (-1 for none); changeable.
     */
    int32_t selected;
};

/**
 * Since 1.5. `ANVIL_DAMAGE`.
 */
struct SoulAnvilDamageEvent {
    /**
     * Header; cancellable: the anvil stays as it is.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The anvil.
     */
    SoulBlockPos pos;
    /**
     * Its state.
     */
    SoulBlockState state;
    /**
     * The state it gets: 0 undamaged, 1 chipped, 2 damaged, 3 breaks; changeable.
     */
    int32_t damage;
};

/**
 * Since 1.5. `LECTERN_TAKE`, `LECTERN_INSERT` and `LECTERN_PAGE`.
 */
struct SoulLecternEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The lectern.
     */
    SoulBlockPos pos;
    /**
     * The book; changeable for `LECTERN_INSERT`.
     */
    SoulItemStack book;
    /**
     * The page shown.
     */
    int32_t page;
    /**
     * The page turned to (`LECTERN_PAGE`); changeable.
     */
    int32_t new_page;
};

/**
 * Since 1.5. `VEHICLE_DAMAGE` and `VEHICLE_DESTROY`.
 */
struct SoulVehicleDamageEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The vehicle.
     */
    SoulUuid vehicle;
    /**
     * The entity responsible (`Uuid::NIL` for none).
     */
    SoulUuid attacker;
    /**
     * The damage type, e.g. `minecraft:player_attack`.
     */
    SoulKey damage_type;
    /**
     * The damage; changeable for `VEHICLE_DAMAGE`. Before 1.48 always 0 for
     * `VEHICLE_DESTROY`.
     */
    double damage;
    /**
     * Since 1.49. The entity that hit it: the arrow of a shot, the attacker itself of a
     * blow (`Uuid::NIL` for none).
     */
    SoulUuid direct;
};

/**
 * Since 1.5. `VEHICLE_MOVE`.
 */
struct SoulVehicleMoveEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The vehicle.
     */
    SoulUuid vehicle;
    /**
     * Where it was at the start of the tick.
     */
    SoulLocation from;
    /**
     * Where it is now.
     */
    SoulLocation to;
};

/**
 * Since 1.5. `VEHICLE_BLOCK_COLLISION`.
 */
struct SoulVehicleBlockEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The vehicle.
     */
    SoulUuid vehicle;
    /**
     * The block it ran into.
     */
    SoulBlockPos pos;
    /**
     * Its velocity before the collision, in blocks per tick.
     */
    SoulVec3 velocity;
};

/**
 * Since 1.5. `VEHICLE_ENTITY_COLLISION`.
 */
struct SoulVehicleCollisionEvent {
    /**
     * Header; cancellable: neither push nor pick-up.
     */
    SoulEventHeader header;
    /**
     * The vehicle.
     */
    SoulUuid vehicle;
    /**
     * The entity.
     */
    SoulUuid entity;
    /**
     * Bits of `vehicle_collision`.
     */
    uint32_t flags;
};

/**
 * `CHUNK_LOAD` and `CHUNK_UNLOAD`.
 */
struct SoulChunkEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * Chunk X.
     */
    int32_t x;
    /**
     * Chunk Z.
     */
    int32_t z;
    /**
     * Whether it was generated now (loading).
     */
    SoulBool generated;
};

/**
 * `STRUCTURE_GENERATE`. Since 1.24.
 */
struct SoulStructureGenerateEvent {
    /**
     * Header; cancellable: the structure leaves this chunk out.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The structure, e.g. `minecraft:village_plains`.
     */
    SoulKey structure;
    /**
     * X of the chunk being generated.
     */
    int32_t chunk_x;
    /**
     * Z of the chunk being generated.
     */
    int32_t chunk_z;
    /**
     * The box of the whole structure.
     */
    SoulBlockBox bounds;
};

/**
 * `STRUCTURES_LOCATE`. Since 1.27.
 */
struct SoulStructuresLocateEvent {
    /**
     * Header; cancellable: the search finds nothing.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * Where the search starts.
     */
    SoulBlockPos origin;
    /**
     * The structures searched, e.g. `minecraft:stronghold`.
     */
    SoulItems_Key structures;
    /**
     * Replaces the structures searched: their names separated by spaces (plain text;
     * names of no structure of the world are left out).
     */
    const SoulTextOut *structures_out;
    /**
     * How far to search, in chunks (in placement spacings for spread structures);
     * changeable.
     */
    int32_t radius;
    /**
     * Whether only structures no exploration map leads to yet are found (the one
     * found is then marked as found); changeable.
     */
    SoulBool find_unexplored;
    /**
     * Whether `result` and `result_structure` are the result: a handler that sets it
     * ends the search with them, unless the event ends cancelled; changeable.
     */
    SoulBool found;
    /**
     * The result's position; changeable.
     */
    SoulBlockPos result;
    /**
     * The result's structure; changeable. A result without a known key is left out.
     */
    SoulKey result_structure;
};

/**
 * `CHUNKS_SAVED`. Since 1.12.
 */
struct SoulChunksSavedEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The chunks, each packed as `x & 0xffffffff | z << 32` (Vanilla's
     * `ChunkPos.toLong`). A capture (`chunks.capture`) taken in the handler reads
     * them at least as new as they were saved.
     */
    SoulItems_i64 chunks;
};

/**
 * `WORLD_SAVE`.
 */
struct SoulWorldEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
};

/**
 * `WEATHER_CHANGE`.
 */
struct SoulWeatherChangeEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The new weather (`worlds::weather`).
     */
    uint32_t to;
    /**
     * The old weather.
     */
    uint32_t from;
    /**
     * Since 1.17. Why, one of `weather_cause`.
     */
    uint32_t cause;
    /**
     * Since 1.17. The thunder flag before and now (`weather_thunder`).
     */
    uint32_t thunder;
};

/**
 * `TIME_SKIP`.
 */
struct SoulTimeSkipEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The ticks skipped; changeable.
     */
    int64_t ticks;
    /**
     * Since 1.7. One of `time_skip_reason`.
     */
    uint32_t reason;
};

/**
 * `PORTAL_CREATE`.
 */
struct SoulPortalCreateEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The portal's lowest corner.
     */
    SoulBlockPos pos;
    /**
     * The entity whose travel created it (`Uuid::NIL` when fire lit it).
     */
    SoulUuid entity;
    /**
     * Since 1.39. Every block the portal sets (a traveller's exit: its platform, frame
     * and portal blocks; fire: the portal blocks), each once, in the order of its last
     * change; read it only when the header's size covers it.
     */
    SoulItems_BlockPos blocks;
    /**
     * Since 1.39. The state each of `Self::blocks` gets.
     */
    SoulItems_BlockState states;
};

/**
 * `WORLD_INIT`, `WORLD_LOAD` and `WORLD_UNLOAD`.
 */
struct SoulWorldLoadEvent {
    /**
     * Header; cancellable for unloading: it stays loaded.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * Its dimension key.
     */
    SoulStr dimension;
    /**
     * Its folder.
     */
    SoulStr folder;
    /**
     * Whether its chunks are saved (unloading).
     */
    SoulBool save;
};

/**
 * `WORLD_OVERLOAD`.
 */
struct SoulOverloadEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The new level (0: no load shed).
     */
    uint32_t level;
    /**
     * The old level.
     */
    uint32_t previous;
    /**
     * The smoothed tick time in milliseconds.
     */
    double mspt;
    /**
     * What the level sheds.
     */
    SoulStr sheds;
};

/**
 * `SPAWN_CHANGE`.
 */
struct SoulSpawnChangeEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The old spawn point.
     */
    SoulLocation from;
    /**
     * The new spawn point.
     */
    SoulLocation to;
};

/**
 * `DIFFICULTY_CHANGE`.
 */
struct SoulDifficultyEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The new difficulty (0 peaceful to 3 hard).
     */
    uint32_t difficulty;
    /**
     * The old difficulty.
     */
    uint32_t previous;
    /**
     * Since 1.17. Whether a command (`difficulty`) changed it.
     */
    SoulBool by_command;
    /**
     * Since 1.17. The player who ran the command (`Uuid::NIL` for the console and
     * others).
     */
    SoulUuid player;
};

/**
 * `GAME_RULE_CHANGE`.
 */
struct SoulGameRuleEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The player that changed it (`Uuid::NIL` for the console and others).
     */
    SoulUuid player;
    /**
     * The rule, e.g. `minecraft:keep_inventory`.
     */
    SoulStr rule;
    /**
     * The new value as text.
     */
    SoulStr value;
    /**
     * Replaces the value (plain text).
     */
    const SoulTextOut *value_out;
};

/**
 * `BORDER_SIZE_CHANGE`, `BORDER_SIZE_FINISH` and `BORDER_CENTER_CHANGE`.
 */
struct SoulBorderEvent {
    /**
     * Header; cancellable where the kind says so.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The size before.
     */
    double old_size;
    /**
     * The size after; changeable (`BORDER_SIZE_CHANGE`).
     */
    double new_size;
    /**
     * How long the change takes in ticks (0: at once); changeable
     * (`BORDER_SIZE_CHANGE`).
     */
    int64_t duration;
    /**
     * The center before (X).
     */
    double old_x;
    /**
     * The center before (Z).
     */
    double old_z;
    /**
     * The center after (X); changeable (`BORDER_CENTER_CHANGE`).
     */
    double new_x;
    /**
     * The center after (Z); changeable (`BORDER_CENTER_CHANGE`).
     */
    double new_z;
};

/**
 * `LIGHTNING_STRIKE`.
 */
struct SoulLightningEvent {
    /**
     * Header; cancellable.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The bolt (not in the world yet).
     */
    SoulUuid bolt;
    /**
     * Where it strikes.
     */
    SoulVec3 pos;
    /**
     * Whether it is only an effect (no fire, no damage).
     */
    SoulBool visual;
    /**
     * One of `lightning_cause`.
     */
    uint32_t cause;
};

/**
 * `RAID_TRIGGER`, `RAID_SPAWN_WAVE`, `RAID_FINISH` and `RAID_STOP`.
 */
struct SoulRaidEvent {
    /**
     * Header; cancellable for `RAID_TRIGGER`.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The raid's id.
     */
    int32_t raid;
    /**
     * Its center.
     */
    SoulBlockPos center;
    /**
     * The player that triggered it (`RAID_TRIGGER`).
     */
    SoulUuid player;
    /**
     * The wave's leader (`RAID_SPAWN_WAVE`; `Uuid::NIL` for none).
     */
    SoulUuid leader;
    /**
     * The wave's raiders (`RAID_SPAWN_WAVE`) or the heroes (`RAID_FINISH`).
     */
    SoulItems_Uuid entities;
    /**
     * One of `raid_stop_reason` (`RAID_STOP`).
     */
    uint32_t reason;
};

/**
 * `BEDROCK_FORM_RESPONSE`.
 */
struct SoulFormResponseEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player (its Java UUID).
     */
    SoulUuid player;
    /**
     * The form's id from `bedrock.send_form`.
     */
    uint32_t form;
    /**
     * Whether the player closed the form without an answer (`data` is empty).
     */
    SoulBool closed;
    /**
     * The client's answer as JSON text, as the Bedrock form protocol defines it.
     */
    SoulStr data;
};

/**
 * `ENTITIES_LOAD` and `ENTITIES_UNLOAD`. Since 1.30.
 */
struct SoulChunkEntitiesEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * Chunk X.
     */
    int32_t x;
    /**
     * Chunk Z.
     */
    int32_t z;
    /**
     * The chunk's entities (players excepted).
     */
    SoulItems_Uuid entities;
};

/**
 * `VOICE_CONNECTED`, `VOICE_DISCONNECTED` and `VOICE_SPEAK`. Since 1.13.
 */
struct SoulVoiceEvent {
    /**
     * Header; cancellable for `VOICE_SPEAK` only.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * `VOICE_SPEAK`: whether the player whispers (the shorter whisper distance).
     */
    SoulBool whispering;
};

/**
 * `PLAYER_CLIENT_OPTIONS`. Since 1.3.
 */
struct SoulClientOptionsEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The language, e.g. `en_us`.
     */
    SoulStr locale;
    /**
     * The view distance in chunks.
     */
    int32_t view_distance;
    /**
     * The chat visibility, Vanilla's id: 0 full, 1 system messages only, 2 hidden.
     */
    uint32_t chat_visibility;
    /**
     * Whether chat colors are shown.
     */
    SoulBool chat_colors;
    /**
     * The shown skin parts, Vanilla's bit mask (cape 1, jacket 2, left sleeve 4,
     * right sleeve 8, left pants 16, right pants 32, hat 64).
     */
    uint32_t skin_parts;
    /**
     * The main hand, Vanilla's id: 0 left, 1 right.
     */
    uint32_t main_hand;
    /**
     * Whether text filtering is on.
     */
    SoulBool text_filtering;
    /**
     * Whether the player may be listed in the server list's player sample.
     */
    SoulBool server_listings;
    /**
     * The particle status, Vanilla's id: 0 all, 1 decreased, 2 minimal.
     */
    uint32_t particle_status;
};

/**
 * `PLAYER_CLIENT_LOADED`. Since 1.3.
 */
struct SoulClientLoadedEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * Whether the server stopped waiting for the client (no `player_loaded` in time).
     */
    SoulBool timed_out;
};

/**
 * `PLAYER_INPUT`. Since 1.3.
 */
struct SoulInputEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The keys held now (`input_key` bits).
     */
    uint32_t keys;
};

/**
 * `PLAYER_ARM_SWING`. Since 1.3.
 */
struct SoulArmSwingEvent {
    /**
     * Header; cancellable: nobody sees the swing.
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The hand, one of `hand`.
     */
    uint32_t hand;
};

/**
 * `PLAYER_USE_UNKNOWN_ENTITY`. Since 1.3.
 */
struct SoulUnknownEntityEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The entity id the client sent (no entity of the server has it, e.g. one a
     * plugin only sent to the client).
     */
    int32_t entity_id;
    /**
     * Whether the player attacked it (else it interacted).
     */
    SoulBool attack;
    /**
     * The hand, one of `hand` (the main hand for an attack).
     */
    uint32_t hand;
    /**
     * Where the player clicked, relative to the entity's position; zero for an attack.
     */
    SoulVec3 point;
};

/**
 * `PLAYER_RECIPE_BOOK_SETTINGS`. Since 1.3.
 */
struct SoulRecipeBookSettingsEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * The book, Vanilla's id: 0 crafting, 1 furnace, 2 blast furnace, 3 smoker.
     */
    uint32_t book;
    /**
     * Whether the book is open.
     */
    SoulBool open;
    /**
     * Whether it shows only craftable recipes.
     */
    SoulBool filtering;
};

/**
 * `PLAYER_CONNECTION_CLOSE`. Since 1.3.
 */
struct SoulConnectionCloseEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * Its name.
     */
    SoulStr name;
    /**
     * Its IP address.
     */
    SoulStr address;
};

/**
 * `PLAYER_SPAWN_LOCATION`. Since 1.3.
 */
struct SoulSpawnLocationEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * Its name.
     */
    SoulStr name;
    /**
     * Whether the server has no saved data of the player (its first join).
     */
    SoulBool new_player;
    /**
     * Where the player appears: its saved place, else the world spawn (a new player
     * then lands around it); changeable (a new player lands exactly there).
     */
    SoulLocation location;
};

/**
 * `SERVER_COMMAND`. Since 1.3.
 */
struct SoulServerCommandEvent {
    /**
     * Header; cancellable: the command does not run.
     */
    SoulEventHeader header;
    /**
     * Who runs it, one of `command_sender`.
     */
    uint32_t sender;
    /**
     * The command line without `/`.
     */
    SoulStr command;
    /**
     * Replaces the command line that runs (plain).
     */
    const SoulTextOut *command_out;
    /**
     * Since 1.15. The address of the RCON client (`host:port`), empty for the console;
     * read it only when the header's size covers it.
     */
    SoulStr address;
    /**
     * Since 1.51. Where the command's output goes, as
     * `Sender::answer` (0 for the console); read it
     * only when the header's size covers it.
     */
    uint64_t answer;
};

/**
 * `BLOCK_COMMAND`. Since 1.39.
 */
struct SoulBlockCommandEvent {
    /**
     * Header; cancellable: the command does not run.
     */
    SoulEventHeader header;
    /**
     * The command line without `/`.
     */
    SoulStr command;
    /**
     * Replaces the command line that runs (plain).
     */
    const SoulTextOut *command_out;
    /**
     * The command block's world and block corner; a minecart's world and position.
     */
    SoulLocation location;
    /**
     * The command block minecart; nil for a command block.
     */
    SoulUuid entity;
};

/**
 * `UNKNOWN_COMMAND`. Since 1.3.
 */
struct SoulUnknownCommandEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The player who ran it; nil for the console.
     */
    SoulUuid player;
    /**
     * The command line without `/`.
     */
    SoulStr command;
    /**
     * The error message as a JSON text component.
     */
    SoulStr message;
    /**
     * Replaces the error message; an empty text sends none.
     */
    const SoulTextOut *message_out;
};

/**
 * Since 1.9. `SERVER_MAINTENANCE`, which never fires (no maintenance mode any more).
 */
struct SoulMaintenanceEvent {
    /**
     * Header; cancellable: the mode stays as it is.
     */
    SoulEventHeader header;
    /**
     * Whether maintenance mode turns on (off: false).
     */
    SoulBool on;
    /**
     * The reason (plain text; empty for none).
     */
    SoulStr reason;
};

/**
 * Since 1.9. `SERVER_RESTART_SCHEDULE` and `SERVER_RESTART_CANCEL`.
 */
struct SoulRestartEvent {
    /**
     * Header; cancellable for `SERVER_RESTART_SCHEDULE`: no restart is scheduled.
     */
    SoulEventHeader header;
    /**
     * Seconds until the restart (`SERVER_RESTART_CANCEL`: those that were left).
     */
    uint32_t seconds;
    /**
     * The reason (plain text; empty for none).
     */
    SoulStr reason;
};

/**
 * Since 1.9. `SERVER_BACKUP_START` and `SERVER_BACKUP_FINISH`.
 */
struct SoulBackupEvent {
    /**
     * Header; cancellable for `SERVER_BACKUP_START`: no backup is made.
     */
    SoulEventHeader header;
    /**
     * The archive (`SERVER_BACKUP_FINISH`); empty until then and when it failed.
     */
    SoulStr path;
    /**
     * Whether the archive was written (`SERVER_BACKUP_FINISH`).
     */
    SoulBool ok;
};

/**
 * Since 1.9. `WORLD_PREGEN_START` and `WORLD_PREGEN_FINISH`.
 */
struct SoulPregenEvent {
    /**
     * Header; cancellable for `WORLD_PREGEN_START`: nothing is generated.
     */
    SoulEventHeader header;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * Chunk X of the center.
     */
    int32_t center_x;
    /**
     * Chunk Z of the center.
     */
    int32_t center_z;
    /**
     * Radius in chunks: the square of `2 * radius + 1` chunks on each side.
     */
    int32_t radius;
    /**
     * Chunks done (`WORLD_PREGEN_FINISH`; at the start those done before a restart).
     */
    uint64_t chunks;
    /**
     * Whether every chunk is done (`WORLD_PREGEN_FINISH`; false when cancelled).
     */
    SoulBool finished;
};

/**
 * `SERVER_LIST_PING`. Since 1.30.
 */
struct SoulServerListPingEvent {
    /**
     * Header; cancellable: the client gets no answer (the server looks offline).
     */
    SoulEventHeader header;
    /**
     * The client's address.
     */
    SoulStr address;
    /**
     * The host name and port the client connected to (e.g. `mc.example.org:25565`).
     */
    SoulStr hostname;
    /**
     * The client's protocol version.
     */
    int32_t client_protocol;
    /**
     * The message of the day as a JSON text component.
     */
    SoulStr motd;
    /**
     * Replaces the message of the day.
     */
    const SoulTextOut *motd_out;
    /**
     * The number of players shown online; changeable.
     */
    int32_t online;
    /**
     * The player limit shown; changeable.
     */
    int32_t max;
    /**
     * Whether the client sees no player numbers and names; changeable.
     */
    SoulBool hide_players;
    /**
     * The players shown when hovering, as a JSON array of `{"name": ..., "id": ...}`.
     */
    SoulStr sample;
    /**
     * Replaces the players shown (the same form).
     */
    const SoulTextOut *sample_out;
    /**
     * The icon as a `data:image/png;base64,` URL; empty for none.
     */
    SoulStr favicon;
    /**
     * Replaces the icon (an empty text: none).
     */
    const SoulTextOut *favicon_out;
    /**
     * The version name shown.
     */
    SoulStr version;
    /**
     * Replaces the version name.
     */
    const SoulTextOut *version_out;
    /**
     * The protocol version the client compares with its own; changeable.
     */
    int32_t protocol;
    /**
     * Since 1.46. `hostname` with the host exactly as the client sent it, up to a NUL
     * (`LoginEvent::handshake_host`).
     */
    SoulStr handshake_host;
};

/**
 * `TICK_START` and `TICK_END`. Since 1.30.
 */
struct SoulTickEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The number of the tick (counting from the server's start).
     */
    uint64_t tick;
    /**
     * `TICK_END`: how long the tick took, in nanoseconds (0 at the start).
     */
    uint64_t duration;
    /**
     * `TICK_END`: the nanoseconds left until the next tick is due (negative when
     * behind; 0 at the start).
     */
    int64_t remaining;
};

/**
 * `PLUGIN_ENABLE` and `PLUGIN_DISABLE`. Since 1.30.
 */
struct SoulPluginStateEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * The plugin's id.
     */
    SoulStr plugin;
    /**
     * Its version.
     */
    SoulStr version;
};

/**
 * `RESOURCES_RELOADED`. Since 1.30.
 */
struct SoulReloadEvent {
    /**
     * Header (not cancellable).
     */
    SoulEventHeader header;
    /**
     * One of `reload_cause`.
     */
    uint32_t cause;
};

/**
 * One node of a command tree.
 */
struct SoulCommandNode {
    /**
     * Index of the parent in the node array, or `node_index::ROOT`. Parents come
     * first.
     */
    uint32_t parent;
    /**
     * One of `node`.
     */
    uint32_t kind;
    /**
     * The literal, or the argument's name.
     */
    SoulStr name;
    /**
     * One of `arg` (arguments only).
     */
    uint32_t arg_type;
    /**
     * Non-zero when `min` applies.
     */
    SoulBool has_min;
    /**
     * Lower bound of numeric arguments.
     */
    double min;
    /**
     * Non-zero when `max` applies.
     */
    SoulBool has_max;
    /**
     * Upper bound of numeric arguments.
     */
    double max;
    /**
     * Permission level needed (0 = everyone .. 4 = owners).
     */
    uint32_t level;
    /**
     * Permission node needed besides the level; empty for none.
     */
    SoulStr permission;
    /**
     * The plugin's number of the command that runs when the input ends here; 0 = none.
     */
    uint32_t executes;
    /**
     * The plugin's number of the suggestion provider of this argument; 0 = none.
     */
    uint32_t suggests;
};

/**
 * A command tree to add to the server's command tree.
 */
struct SoulCommandSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The nodes.
     */
    SoulItems_CommandNode nodes;
    /**
     * Runs the commands of this tree.
     */
    SoulCommandFn execute;
    /**
     * Answers the suggestion providers of this tree.
     */
    SoulSuggestFn suggest;
    /**
     * Passed to `execute` and `suggest`; never freed (commands live as long as the
     * server).
     */
    void *user;
    /**
     * Since 1.4. Bits of `command_flag` (a smaller record has none).
     */
    uint32_t flags;
    /**
     * Since 1.8. The registries of `arg::RESOURCE` and `arg::RESOURCE_KEY` nodes by
     * node index, e.g. `minecraft:enchantment` (a smaller record or a shorter array has
     * none; the entries of other nodes are ignored).
     */
    SoulItems_Str registries;
};

/**
 * Who runs a command.
 */
struct SoulSender {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `sender`.
     */
    uint32_t kind;
    /**
     * The player or entity (`PLAYER`, `ENTITY`).
     */
    SoulUuid entity;
    /**
     * The sender's world, `WorldHandle::NONE` for the console.
     */
    SoulWorldHandle world;
    /**
     * The sender's position.
     */
    SoulVec3 pos;
    /**
     * Since 1.9 (a smaller record has none). Where the output for this sender goes when
     * the command came from a remote console: the id of the RCON connection (or of the
     * control socket's command) for `Commands::answer`; 0 for none. `kind` is
     * `CONSOLE`, or `ENTITY` after `execute as`. Given to `Commands::run` with
     * `CONSOLE`, the line runs as that remote console and its feedback joins the
     * answer. Ids are never used again while the server runs.
     */
    uint64_t answer;
};

/**
 * A parsed command argument. In an array the arguments are `size` bytes apart.
 */
struct SoulCommandArg {
    /**
     * Size of this record in bytes (the same for all arguments of an array).
     */
    uint32_t size;
    /**
     * The argument's name.
     */
    SoulStr name;
    /**
     * One of `arg`.
     */
    uint32_t kind;
    /**
     * Integer and boolean values.
     */
    int64_t integer;
    /**
     * Float values.
     */
    double number;
    /**
     * String values.
     */
    SoulStr text;
    /**
     * Block positions.
     */
    SoulBlockPos pos;
    /**
     * Positions and rotations (`VEC3`, `ROTATION`).
     */
    SoulVec3 vec;
    /**
     * Players and entities selected (`PLAYER`, `PLAYERS`, `ENTITY`, `ENTITIES`).
     */
    SoulItems_Uuid entities;
};

/**
 * A command to run.
 */
struct SoulCommandInvocation {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The plugin's number of the command (`CommandNode::executes`).
     */
    uint32_t command;
    /**
     * Who runs it.
     */
    const SoulSender *sender;
    /**
     * The whole command line without `/`.
     */
    SoulStr line;
    /**
     * The arguments, `size` bytes apart.
     */
    SoulItems_CommandArg args;
};

/**
 * What a command `Commands::run` ran ended with.
 */
struct SoulCommandResult {
    /**
     * Non-zero when the line's first word names a command the sender may use.
     */
    SoulBool known;
    /**
     * Non-zero when the whole line parsed (else it did not run; the sender got the
     * error).
     */
    SoulBool parsed;
    /**
     * The number of its successful results (more than one through `execute` forks).
     */
    int32_t successes;
    /**
     * The sum of its result values (what `execute store result` stores of one result).
     */
    int32_t result;
};

/**
 * (1.2) A top-level command of the server's own tree.
 */
struct SoulServerCommand {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name, e.g. `teleport`, `tp` or `minecraft:version`.
     */
    SoulStr name;
    /**
     * The permission node a permission provider decides it by, e.g.
     * `minecraft.command.teleport` (also for its alias `tp`); empty for none.
     */
    SoulStr permission;
    /**
     * The permission level needed when no provider decides (0 = everyone .. 4 = owners).
     */
    uint32_t level;
    /**
     * Non-zero for an alias that redirects to another command.
     */
    SoulBool alias;
};

/**
 * A request for suggestions of a custom provider.
 */
struct SoulSuggestRequest {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The plugin's number of the provider (`CommandNode::suggests`).
     */
    uint32_t provider;
    /**
     * Who asks.
     */
    const SoulSender *sender;
    /**
     * The text of the argument typed so far.
     */
    SoulStr remaining;
    /**
     * The arguments parsed before this one, `size` bytes apart.
     */
    SoulItems_CommandArg args;
    /**
     * Since 1.6. Non-zero when the sender's position includes a rotation.
     */
    SoulBool has_rotation;
    /**
     * Since 1.6. Yaw of the command source in degrees.
     */
    float yaw;
    /**
     * Since 1.6. Pitch of the command source in degrees.
     */
    float pitch;
    /**
     * Since 1.7. Where the suggestions begin: the provider may set the byte offset into
     * `remaining` (a character boundary, at most its length) from which its suggestions
     * replace the typed text; 0 = the argument's start. Other values are ignored.
     */
    uint32_t *start;
};

/**
 * A chat message of a chat type (`Players::send_chat`). Since 1.16.
 */
struct SoulChatSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The chat type, e.g. `minecraft:chat`, `minecraft:say_command` or a data
     * pack's.
     */
    SoulStr chat_type;
    /**
     * The message.
     */
    SoulText message;
    /**
     * The sender's name as the type shows it.
     */
    SoulText sender;
    /**
     * The target's name for types that show one (`minecraft:msg_command_incoming`);
     * an empty text for none.
     */
    SoulText target;
};

/**
 * A title for `send_title`.
 */
struct SoulTitleSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The title; empty for none.
     */
    SoulText title;
    /**
     * The subtitle; empty for none.
     */
    SoulText subtitle;
    /**
     * Ticks to fade in.
     */
    int32_t fade_in_ticks;
    /**
     * Ticks to stay.
     */
    int32_t stay_ticks;
    /**
     * Ticks to fade out.
     */
    int32_t fade_out_ticks;
};

/**
 * A sound for `play_sound`.
 */
struct SoulSoundSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The sound event, e.g. `minecraft:entity.experience_orb.pickup` (also sounds of
     * resource packs).
     */
    SoulStr sound;
    /**
     * One of `sound_source`.
     */
    uint32_t source;
    /**
     * Where it plays.
     */
    SoulVec3 pos;
    /**
     * Volume (1 is normal; above 1 widens its range).
     */
    float volume;
    /**
     * Pitch, 0.5 to 2.
     */
    float pitch;
    /**
     * Seed of the sound's variant choice.
     */
    int64_t seed;
};

/**
 * Particles for `spawn_particle`.
 */
struct SoulParticleSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The particle as `/particle` takes it: its id with options as SNBT, e.g.
     * `minecraft:dust{color:[1.0,0.0,0.0],scale:1.0}`.
     */
    SoulStr particle;
    /**
     * Where they appear.
     */
    SoulVec3 pos;
    /**
     * The spread on each axis (with `count` 0: the direction of motion).
     */
    SoulVec3 delta;
    /**
     * Speed.
     */
    float speed;
    /**
     * Count (0: one particle moving along `delta`).
     */
    int32_t count;
    /**
     * Non-zero to show them up to 512 blocks away (`force`), else 32.
     */
    SoulBool force;
};

/**
 * What the server knows about an online player (`info`).
 */
struct SoulPlayerInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its world.
     */
    SoulWorldHandle world;
    /**
     * Its game mode, one of `game_mode`.
     */
    uint32_t game_mode;
    /**
     * Its operator level, 0 for none.
     */
    uint32_t op_level;
    /**
     * Its latency in milliseconds, as the player list shows it.
     */
    int32_t ping;
};

/**
 * What the server knows about an online player's client (`client`).
 */
struct SoulClientInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `client_edition`.
     */
    uint32_t edition;
    /**
     * The Java protocol version the client speaks (older ones through the multi-version
     * layer); for Bedrock clients the server's own, which the frontend speaks for them.
     */
    int32_t protocol;
    /**
     * `client_flag` bits.
     */
    uint32_t flags;
    /**
     * One of `input_mode` (Bedrock clients only).
     */
    uint32_t input_mode;
    /**
     * The Bedrock client's `DeviceOS` number, 0 for Java clients.
     */
    int32_t device_os;
    /**
     * Its game version's name, e.g. `1.20.4` or a Bedrock version such as `1.26.60`.
     */
    SoulStr version;
    /**
     * The brand it sent (`minecraft:brand`, e.g. `vanilla`); empty when it sent none.
     */
    SoulStr brand;
    /**
     * Its address (`ip:port`, an IPv6 address in brackets; behind a forwarding proxy
     * the forwarded one).
     */
    SoulStr address;
    /**
     * Since 1.8. The host and port the client connected to, from its handshake
     * (`host:port`, e.g. `mc.example.org:25565`; the target of an `SRV` record), empty
     * when unknown; present when `size` covers it.
     */
    SoulStr virtual_host;
    /**
     * Since 1.23. `virtual_host` with the host exactly as the client sent it, up to a
     * NUL: clients since 26.4 append what the player typed when it leads elsewhere
     * (`mc.example.org.?_o=example.org%3A25565:25565`, Paper's `getVirtualHost`);
     * present when `size` covers it.
     */
    SoulStr handshake_host;
};

/**
 * A player's movement state as the server holds it (`state`). Fields marked
 * "detailed" are only filled with `player_flag::DETAILED`.
 */
struct SoulPlayerState {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * `player_flag` bits.
     */
    uint32_t flags;
    /**
     * Position of the feet.
     */
    SoulVec3 pos;
    /**
     * The bounding box at `pos` in its current pose.
     */
    SoulAabb bounds;
    /**
     * Motion in blocks per tick (`getDeltaMovement`).
     */
    SoulVec3 velocity;
    /**
     * Yaw in degrees.
     */
    float yaw;
    /**
     * Pitch in degrees.
     */
    float pitch;
    /**
     * Detailed: the distance fallen since it last stood on the ground.
     */
    double fall_distance;
    /**
     * Detailed: the attack strength an attack would have now, 0 to 1
     * (`getAttackStrengthScale(0.5)`).
     */
    float attack_strength;
    /**
     * Detailed: `input_key` bits of the client's last `player_input`.
     */
    uint32_t input;
    /**
     * Detailed: the id of the teleport the client has not confirmed yet, -1 for none.
     */
    int32_t teleport_id;
};

/**
 * Since 1.4. A block one player sees instead of the world's (`send_block_changes`).
 */
struct SoulBlockChange {
    /**
     * Where.
     */
    SoulBlockPos pos;
    /**
     * The state it shows.
     */
    SoulBlockState state;
};

/**
 * Since 1.4. A sign one player sees (`send_sign`).
 */
struct SoulSignSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The lines of the front, up to four (missing ones are empty).
     */
    SoulItems_Text front;
    /**
     * The lines of the back, up to four.
     */
    SoulItems_Text back;
    /**
     * The dye colour of the text of both sides, e.g. `red`; empty for `black`.
     */
    SoulStr color;
    /**
     * `sign_flag` bits.
     */
    uint32_t flags;
};

/**
 * Since 1.4. An equipment slot as one player sees it (`send_equipment`).
 */
struct SoulEquipmentItem {
    /**
     * One of `equipment_slot`.
     */
    uint32_t slot;
    /**
     * The stack it shows (the host copies it).
     */
    SoulItemStack stack;
};

/**
 * Since 1.4. A resource pack the client loads (`push_resource_pack`).
 */
struct SoulResourcePackSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The pack's id: a pack with the same id replaces it.
     */
    SoulUuid id;
    /**
     * Where the client downloads it.
     */
    SoulStr url;
    /**
     * Its SHA-1 as 40 hexadecimal digits; empty for none.
     */
    SoulStr hash;
    /**
     * The text of the prompt; empty for the client's own.
     */
    SoulText prompt;
    /**
     * Non-zero when the player must accept it (declining disconnects).
     */
    SoulBool required;
};

/**
 * Since 1.5. When a player played (`play_times`), in milliseconds since the Unix
 * epoch, 0 for unknown; kept in its saved data as Bukkit servers keep them.
 */
struct SoulPlayTimes {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Non-zero when the server had saved data of the player before its current (for an
     * offline player: last) join (`hasPlayedBefore`).
     */
    SoulBool played_before;
    /**
     * Its first join; for a new player its current join.
     */
    int64_t first_played;
    /**
     * The last save of its data before its current join (for an offline player: the
     * last one).
     */
    int64_t last_played;
    /**
     * Its current (for an offline player: last) join.
     */
    int64_t last_login;
    /**
     * The last time it was online: now for an online player, when it left for an
     * offline one.
     */
    int64_t last_seen;
};

/**
 * Since 1.9. Where an online player is (`position`, `positions`), as its world
 * published it at the end of its last tick.
 */
struct SoulPlayerPosition {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * Its world.
     */
    SoulWorldHandle world;
    /**
     * Its position (feet).
     */
    SoulVec3 pos;
    /**
     * Its eye position.
     */
    SoulVec3 eye;
    /**
     * Yaw in degrees.
     */
    float yaw;
    /**
     * Pitch in degrees.
     */
    float pitch;
    /**
     * Bits of `position_flag`.
     */
    uint32_t flags;
};

/**
 * Since 1.22. A click callback (`Players::click_callback`).
 */
struct SoulClickCallbackSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Runs on a click.
     */
    SoulClickCallbackFn run;
    /**
     * Frees `user` when the callback has ended (used up, expired, or the plugin is
     * restarted).
     */
    SoulDropFn drop;
    /**
     * Passed to `run` and `drop`.
     */
    void *user;
    /**
     * How often it runs before it ends; 0 = any number of times.
     */
    uint32_t uses;
    /**
     * Seconds after which it ends; 0 = never.
     */
    uint32_t ttl_seconds;
    /**
     * The only player whose clicks run it; nil = any player who got the text.
     */
    SoulUuid player;
};

/**
 * Since 1.15. A player the server has data of (`known`).
 */
struct SoulKnownPlayer {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * Its name as the server's user cache, operator, whitelist or ban lists know it;
     * empty when none does.
     */
    SoulStr name;
    /**
     * Since 1.21. When the server last saw it, in milliseconds since the Unix epoch:
     * now for an online player, else its last login as the user cache keeps it (for a
     * month, Vanilla's `expiresOn`); 0 when unknown. `play_times` reads the exact
     * times from its saved data. Present when `size` covers it.
     */
    int64_t last_seen;
};

/**
 * A team of the main scoreboard (`team`): its options as `/team modify` takes them.
 */
struct SoulTeamInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name.
     */
    SoulStr name;
    /**
     * The display name as JSON text.
     */
    SoulStr display_name;
    /**
     * The prefix as JSON text.
     */
    SoulStr prefix;
    /**
     * The suffix as JSON text.
     */
    SoulStr suffix;
    /**
     * The colour name, or `reset`.
     */
    SoulStr color;
    /**
     * Friendly fire.
     */
    SoulBool friendly_fire;
    /**
     * Members see invisible members.
     */
    SoulBool see_friendly_invisibles;
    /**
     * `nametagVisibility`.
     */
    SoulStr nametag_visibility;
    /**
     * `deathMessageVisibility`.
     */
    SoulStr death_message_visibility;
    /**
     * `collisionRule`.
     */
    SoulStr collision_rule;
    /**
     * The members in join order (names, or entity UUIDs as text).
     */
    SoulItems_Str members;
};

/**
 * An objective of the main scoreboard (`objectives`). Since 1.1.
 */
struct SoulObjectiveInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name.
     */
    SoulStr name;
    /**
     * Its criterion, e.g. `dummy`.
     */
    SoulStr criterion;
    /**
     * The display name as JSON text.
     */
    SoulStr display;
    /**
     * One of `render_type`.
     */
    uint32_t render_type;
    /**
     * One of `number_format`.
     */
    uint32_t number_format;
    /**
     * The number format's value as JSON text; empty for none.
     */
    SoulStr format_value;
    /**
     * The display slots (`display_slot`) that show it.
     */
    SoulItems_u32 slots;
};

/**
 * A score of an objective (`scores`). Since 1.1.
 */
struct SoulScoreInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The holder.
     */
    SoulStr holder;
    /**
     * The value.
     */
    int32_t value;
    /**
     * Locked (`trigger` objectives).
     */
    SoulBool locked;
    /**
     * The display name override as JSON text; empty for none.
     */
    SoulStr display;
    /**
     * One of `number_format`.
     */
    uint32_t number_format;
    /**
     * The number format's value as JSON text; empty for none.
     */
    SoulStr format_value;
};

/**
 * A boss bar's state (`get`, `set`).
 */
struct SoulBossBarState {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The value, 0 to `max`.
     */
    int32_t value;
    /**
     * The maximum, at least 1.
     */
    int32_t max;
    /**
     * One of `bossbar_color`.
     */
    uint32_t color;
    /**
     * One of `bossbar_style`.
     */
    uint32_t style;
    /**
     * Visible.
     */
    SoulBool visible;
};

/**
 * A boss bar with its name and players (`info`).
 */
struct SoulBossBarInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its key.
     */
    SoulStr key;
    /**
     * Its name as JSON text.
     */
    SoulStr name;
    /**
     * Its state.
     */
    SoulBossBarState state;
    /**
     * The players it is shown to.
     */
    SoulItems_Uuid players;
};

/**
 * The boss bar of an entity (`entity_bar`, `set_entity_bar`). Since 1.1.
 */
struct SoulEntityBarState {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its progress, 0 to 1.
     */
    float progress;
    /**
     * One of `bossbar_color`.
     */
    uint32_t color;
    /**
     * One of `bossbar_style`.
     */
    uint32_t style;
    /**
     * `bossbar_flag` bits.
     */
    uint32_t flags;
    /**
     * Visible.
     */
    SoulBool visible;
};

/**
 * The boss bar of an entity with its name and players (`entity_bar`). Since 1.1.
 */
struct SoulEntityBarInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name as JSON text.
     */
    SoulStr name;
    /**
     * Its state.
     */
    SoulEntityBarState state;
    /**
     * The players it is shown to.
     */
    SoulItems_Uuid players;
};

/**
 * What `stats` reports.
 */
struct SoulServerStats {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The server's tick count.
     */
    uint64_t tick;
    /**
     * Average milliseconds per tick over the last 100 ticks.
     */
    double mspt;
    /**
     * Ticks per second over the last 100 ticks (at most the tick rate).
     */
    double tps;
    /**
     * The tick rate (20 unless changed with `/tick rate`).
     */
    double tick_rate;
    /**
     * Online players.
     */
    uint32_t online;
    /**
     * The player limit.
     */
    uint32_t max_players;
};

/**
 * Since 1.10. What `tick_window` reports: the figures `tps` and `mspt` show.
 */
struct SoulTickWindowStats {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Ticks in the window (fewer than asked while fewer ran; 0 before the first tick).
     */
    uint32_t ticks;
    /**
     * Ticks per second (ticks over the time between their starts).
     */
    double tps;
    /**
     * Mean milliseconds per tick.
     */
    double mean;
    /**
     * Median milliseconds per tick.
     */
    double median;
    /**
     * 95th percentile of the milliseconds per tick.
     */
    double p95;
    /**
     * Shortest tick in milliseconds.
     */
    double min;
    /**
     * Longest tick in milliseconds.
     */
    double max;
    /**
     * The milliseconds per tick at the asked percentile.
     */
    double percentile;
};

/**
 * Since 1.11. What `version` reports.
 */
struct SoulServerVersion {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The Java protocol version of `game`, as `network.protocol_version`.
     */
    int32_t protocol;
    /**
     * The name of the Minecraft version the server runs, e.g. `26.4.1` (Paper's
     * `getMinecraftVersion`); a client's own is in
     * `ClientInfo`.
     */
    SoulStr game;
    /**
     * The name of the server software, e.g. `Hybrid`.
     */
    SoulStr software;
    /**
     * The version of the server software alone, e.g. `0.1.0-beta.36`.
     */
    SoulStr software_version;
};

/**
 * Since 1.12. What `resources` reports: the memory and CPU use of the server process.
 * -1 in a field: not available (the platform does not tell, or no reading yet).
 */
struct SoulServerResources {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Resident memory of the process in bytes (the working set on Windows), with the
     * Java virtual machine of Java plugins; -1 when not available.
     */
    int64_t memory_used;
    /**
     * The memory limit of the container, service or job the process runs in, in bytes;
     * -1 without one or when the platform does not tell.
     */
    int64_t memory_limit;
    /**
     * CPU time over wall time, in cores (1.5: one and a half cores busy), on average
     * over the last 5 seconds; -1 when not available.
     */
    double cpu_used;
    /**
     * The cores the process may use: its CPU quota (may be a fraction), else the CPUs
     * it may run on; -1 when not available.
     */
    double cpu_cores;
};

/**
 * An entry of an access list (`access_set`).
 */
struct SoulAccessEntry {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `access_list`.
     */
    uint32_t list;
    /**
     * The player (`Uuid::NIL` for `IP_BAN`).
     */
    SoulUuid player;
    /**
     * The player's name, or the IP address for `IP_BAN`.
     */
    SoulStr name;
    /**
     * The reason of a ban; empty for none.
     */
    SoulStr reason;
};

/**
 * Where `damage` comes from (Vanilla's `DamageSource`). Since 1.3.
 */
struct SoulDamageSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The damage type (`minecraft:damage_type`); `key::NONE`: `minecraft:generic`.
     */
    SoulKey kind;
    /**
     * The responsible entity (`causingEntity`), nil for none.
     */
    SoulUuid causing;
    /**
     * The entity that hit (`directEntity`), nil for none.
     */
    SoulUuid direct;
    /**
     * Whether `pos` is set.
     */
    uint32_t has_pos;
    /**
     * Where it came from (`sourcePosition`), else the direct entity's position.
     */
    SoulVec3 pos;
};

/**
 * An entity to spawn (`spawn`).
 */
struct SoulSpawnSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its type, e.g. the key of `minecraft:zombie`.
     */
    SoulKey kind;
    /**
     * Where.
     */
    SoulVec3 pos;
    /**
     * Yaw in degrees.
     */
    float yaw;
    /**
     * Pitch in degrees.
     */
    float pitch;
    /**
     * Data as `/summon` takes it (SNBT); empty for none.
     */
    SoulStr nbt;
};

/**
 * An entity as `in_box` reports it.
 */
struct SoulEntityInfo {
    /**
     * Its UUID.
     */
    SoulUuid uuid;
    /**
     * Its position.
     */
    SoulVec3 pos;
    /**
     * Yaw in degrees.
     */
    float yaw;
    /**
     * Pitch in degrees.
     */
    float pitch;
    /**
     * Its type.
     */
    SoulKey kind;
};

/**
 * An attribute's base and its value with modifiers.
 */
struct SoulAttributeValue {
    /**
     * The base value.
     */
    double base;
    /**
     * The value with every modifier.
     */
    double value;
};

/**
 * An attribute modifier.
 */
struct SoulAttributeModifier {
    /**
     * Its id (`namespace:path`; without a namespace the plugin's id).
     */
    SoulStr id;
    /**
     * Its amount.
     */
    double amount;
    /**
     * One of `attribute_op`.
     */
    uint32_t operation;
};

/**
 * An effect to give (`add_effect`).
 */
struct SoulEffectSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The effect, e.g. the key of `minecraft:speed`.
     */
    SoulKey effect;
    /**
     * Duration in ticks (-1: infinite).
     */
    int32_t duration_ticks;
    /**
     * Amplifier (0 is level I).
     */
    int32_t amplifier;
    /**
     * Bits of `effect_flag`.
     */
    uint32_t flags;
};

/**
 * Since 1.2. An action of an entity (`Entities::act`).
 */
struct SoulActionSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `entity_action`.
     */
    uint32_t action;
    /**
     * The number the action takes, 0 otherwise.
     */
    int64_t arg;
    /**
     * The entity the action is aimed at, `Uuid::NIL` otherwise.
     */
    SoulUuid target;
    /**
     * The block the action is aimed at.
     */
    SoulBlockPos pos;
    /**
     * Since 1.11. Text the action takes (SNBT), empty otherwise; read only when
     * `size` covers it.
     */
    SoulStr data;
};

/**
 * What a plugin goal sees of its mob.
 */
struct SoulGoalMob {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The mob.
     */
    SoulUuid mob;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * Its position.
     */
    SoulVec3 pos;
    /**
     * Its yaw.
     */
    float yaw;
    /**
     * Its pitch.
     */
    float pitch;
    /**
     * Its health.
     */
    float health;
    /**
     * On the ground.
     */
    SoulBool on_ground;
    /**
     * Its navigation follows a path.
     */
    SoulBool navigating;
    /**
     * Its target (`Uuid::NIL` for none).
     */
    SoulUuid target;
    /**
     * The target's position.
     */
    SoulVec3 target_pos;
    /**
     * The world's game time.
     */
    int64_t game_time;
};

/**
 * What a plugin goal's tick makes its mob do.
 */
struct SoulGoalAction {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Bits of `goal_action`.
     */
    uint32_t actions;
    /**
     * Where to walk (`MOVE`).
     */
    SoulVec3 move_to;
    /**
     * Speed modifier of the walk (1 is the mob's normal speed).
     */
    double speed;
    /**
     * Where to look (`LOOK`).
     */
    SoulVec3 look_at;
    /**
     * The new target (`TARGET`).
     */
    SoulUuid target;
};

/**
 * A goal a plugin adds to one mob (`add_goal`). Its functions run on the mob's owner
 * during its AI tick, without a context.
 */
struct SoulGoalSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Priority as Vanilla's goals have it: lower runs first and may interrupt higher.
     */
    int32_t priority;
    /**
     * Bits of `goal_flag` the goal controls.
     */
    uint32_t flags;
    /**
     * Non-zero for the target selector, zero for the goal selector.
     */
    SoulBool target;
    /**
     * Whether it should start.
     */
    SoulGoalCheckFn can_use;
    /**
     * Whether it should go on (none: `can_use`).
     */
    SoulGoalCheckFn can_continue;
    /**
     * Called when it starts.
     */
    SoulGoalFn start;
    /**
     * Called when it stops.
     */
    SoulGoalFn stop;
    /**
     * Called every tick while it runs.
     */
    SoulGoalTickFn tick;
    /**
     * Frees `user` when the goal or the mob is gone.
     */
    SoulDropFn drop;
    /**
     * Passed to the functions.
     */
    void *user;
};

/**
 * An NPC to spawn (`spawn_npc`): an entity a plugin controls, which is never saved and
 * never despawns.
 */
struct SoulNpcSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The entity type: `minecraft:player` for a player NPC (clients see a player with
     * the profile below; the server keeps a mannequin), else a living entity's type.
     */
    SoulKey kind;
    /**
     * Where it spawns.
     */
    SoulVec3 pos;
    /**
     * Yaw (also of its head and body) in degrees.
     */
    float yaw;
    /**
     * Pitch in degrees.
     */
    float pitch;
    /**
     * Its UUID; `Uuid::NIL` for a random one.
     */
    SoulUuid uuid;
    /**
     * A player NPC's profile name (1 to 16 characters).
     */
    SoulStr name;
    /**
     * A player NPC's profile properties as a JSON array of `{"name", "value",
     * "signature"}` (`textures` carries the skin); empty for none.
     */
    SoulStr properties;
    /**
     * Bits of `npc_flag`.
     */
    uint32_t flags;
};

/**
 * Since 1.1. A goal a plugin adds to one mob whose functions get a context
 * (`add_context_goal`), as Paper's `Goal` calls the API in `shouldActivate` and `tick`.
 * The context reads the mob's world as events fired during its tick do (`[read]`
 * functions); of the `[write]` functions it answers this interface's on the goal's own
 * mob (`set_target`, `navigate`, `move_to`, `attack`, `find_path`, `look_at`,
 * `set_nav_flags`) at once, others with `status::WRONG_OWNER` (schedule a task).
 */
struct SoulContextGoalSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Priority as Vanilla's goals have it: lower runs first and may interrupt higher.
     */
    int32_t priority;
    /**
     * Bits of `goal_flag` the goal controls.
     */
    uint32_t flags;
    /**
     * Non-zero for the target selector, zero for the goal selector.
     */
    SoulBool target;
    /**
     * The goal's key (Paper's `GoalKey`), listed by `goals`.
     */
    SoulKey key;
    /**
     * Whether it should start.
     */
    SoulContextGoalCheckFn can_use;
    /**
     * Whether it should go on (none: `can_use`).
     */
    SoulContextGoalCheckFn can_continue;
    /**
     * Called when it starts.
     */
    SoulContextGoalFn start;
    /**
     * Called when it stops.
     */
    SoulContextGoalFn stop;
    /**
     * Called every tick while it runs; what it writes to `action` happens after it.
     */
    SoulContextGoalTickFn tick;
    /**
     * Frees `user` when the goal or the mob is gone.
     */
    SoulDropFn drop;
    /**
     * Passed to the functions.
     */
    void *user;
};

/**
 * Since 1.1. A goal of a mob (`goals`).
 */
struct SoulGoalInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its key: a Vanilla goal's class name in snake case without `Goal`
     * (`minecraft:melee_attack`), a plugin goal's own key or `hybrid:plugin` for one
     * without.
     */
    SoulKey key;
    /**
     * A plugin goal's id; 0 for a Vanilla goal.
     */
    uint64_t id;
    /**
     * Its priority.
     */
    int32_t priority;
    /**
     * Bits of `goal_flag` it controls.
     */
    uint32_t flags;
    /**
     * It runs now.
     */
    SoulBool running;
    /**
     * It belongs to the target selector.
     */
    SoulBool target;
};

/**
 * Since 1.1. A point of a path (`find_path`, `path`).
 */
struct SoulPathPoint {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Bits of `path_point`.
     */
    uint32_t flags;
    /**
     * The block the point stands in.
     */
    SoulBlockPos pos;
};

/**
 * A new extra world for `create`.
 */
struct SoulWorldCreate {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name and folder (letters, digits, `_`, `-`, `.`); the dimension key is
     * `minecraft:<name in lower case>`. Since 1.7 also a namespaced key of another
     * namespace (`iris:name`, a Bukkit `WorldCreator` key): the dimension key itself, a
     * dimension of the default world (`<level>/dimensions/<namespace>/<path>/`), as
     * Paper keeps such worlds.
     */
    SoulStr name;
    /**
     * One of `environment` (not `CUSTOM`).
     */
    uint32_t environment;
    /**
     * `normal`, `flat`, `void`, `amplified`, `large_biomes`, the key of a dimension
     * whose generator it takes, or a named plugin generator (`plugin:<name>[:<id>]`);
     * empty for `normal`.
     */
    SoulStr generator;
    /**
     * The seed with `world_create_flag::SEED`.
     */
    int64_t seed;
    /**
     * Flags from `world_create_flag`.
     */
    uint32_t flags;
    /**
     * Since 1.7. The dimension type of a new world, a data pack's key (e.g. one of a
     * world generator plugin, which needs its own heights); empty for the type of
     * `environment`. A world created before keeps its type.
     */
    SoulStr dimension_type;
    /**
     * Since 1.9. The spawn of a new world with `world_create_flag::SPAWN` (its block
     * is the one that contains it).
     */
    SoulVec3 spawn;
    /**
     * Since 1.9. The spawn's yaw in degrees with `world_create_flag::SPAWN`.
     */
    float spawn_yaw;
};

/**
 * What `info` tells about a world.
 */
struct SoulWorldInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * One of `environment`.
     */
    uint32_t environment;
    /**
     * Flags from `world_flag`.
     */
    uint32_t flags;
    /**
     * Its seed.
     */
    int64_t seed;
    /**
     * Its dimension key, e.g. `minecraft:overworld`.
     */
    SoulStr dimension;
    /**
     * Its folder name (the default world's `level-name` for its dimensions).
     */
    SoulStr folder;
    /**
     * Lowest block Y.
     */
    int32_t min_y;
    /**
     * Height in blocks.
     */
    uint32_t height;
    /**
     * Since 1.7. Its dimension type key, e.g. `minecraft:overworld`.
     */
    SoulStr dimension_type;
    /**
     * Since 1.16. The folder of its chunks (`region/`, `entities/`, `poi/`, `data/`),
     * relative to the server folder: `world/dimensions/minecraft/overworld` for the
     * default world's overworld (Paper's `World.getWorldPath`). Empty before the world
     * was first loaded.
     */
    SoulStr dimension_dir;
    /**
     * Since 1.20, present when `size` covers it. The UUID plugins know the world by
     * (Bukkit's `World.getUID`): the one Paper keeps in its folder. It stays the same
     * over restarts. Nil before the world was first loaded.
     */
    SoulUuid uid;
};

/**
 * A world's weather as `level.dat` keeps it: times in ticks, 0 when not set (Vanilla
 * then rolls a new one).
 */
struct SoulWeatherInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The weather now, one of `weather`.
     */
    uint32_t weather;
    /**
     * Ticks until the rain starts or stops (`rainTime`).
     */
    int32_t rain_time;
    /**
     * Ticks until the thunder starts or stops (`thunderTime`).
     */
    int32_t thunder_time;
    /**
     * Ticks of clear weather left that `/weather clear` set (`clearWeatherTime`).
     */
    int32_t clear_time;
    /**
     * Since 1.12. The rain flag (`isRaining`).
     */
    SoulBool raining;
    /**
     * Since 1.12. The thunder flag (`isThundering`), kept also while it does not rain
     * (`weather` is then `weather::CLEAR`).
     */
    SoulBool thundering;
};

/**
 * A world border, as `/worldborder` shows it.
 */
struct SoulBorderInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Centre X.
     */
    double center_x;
    /**
     * Centre Z.
     */
    double center_z;
    /**
     * The diameter now.
     */
    double diameter;
    /**
     * The diameter it grows or shrinks to (`set`: equal to `diameter` for none).
     */
    double target;
    /**
     * Ticks until it reaches `target`.
     */
    int64_t lerp_ticks;
    /**
     * Damage per block outside the safe zone per second.
     */
    double damage_per_block;
    /**
     * Blocks outside the border without damage.
     */
    double safe_zone;
    /**
     * Warning distance in blocks.
     */
    int32_t warning_blocks;
    /**
     * Warning time in seconds.
     */
    int32_t warning_time;
};

/**
 * An explosion (`explode`).
 */
struct SoulExplosionSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its centre.
     */
    SoulVec3 center;
    /**
     * Its radius (power).
     */
    float radius;
    /**
     * Bits of `explode_flag`.
     */
    uint32_t flags;
    /**
     * Its source entity, `Uuid::NIL` for none.
     */
    SoulUuid source;
};

/**
 * A ray (`raytrace`).
 */
struct SoulRaySpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Where it starts.
     */
    SoulVec3 from;
    /**
     * Where it ends.
     */
    SoulVec3 to;
    /**
     * Bits of `raytrace_flag`.
     */
    uint32_t flags;
    /**
     * An entity it passes through, `Uuid::NIL` for none.
     */
    SoulUuid ignore;
};

/**
 * What a ray hit.
 */
struct SoulRayHit {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `ray_hit`.
     */
    uint32_t kind;
    /**
     * The point hit.
     */
    SoulVec3 pos;
    /**
     * The block hit (`BLOCK`).
     */
    SoulBlockPos block;
    /**
     * The face hit (`BLOCK`), one of `face`.
     */
    uint32_t face;
    /**
     * The entity hit (`ENTITY`).
     */
    SoulUuid entity;
};

/**
 * A configured feature to place (`place_feature`).
 */
struct SoulFeatureSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The configured feature's key (`minecraft:worldgen/feature`), e.g.
     * `minecraft:fancy_oak`.
     */
    SoulStr feature;
    /**
     * Where it grows from, as a sapling's position.
     */
    SoulBlockPos origin;
    /**
     * Bits of `feature_flag`.
     */
    uint32_t flags;
    /**
     * The random's seed with `feature_flag::SEEDED`.
     */
    int64_t seed;
};

/**
 * A block a feature set (`place_feature`).
 */
struct SoulFeatureBlock {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Where.
     */
    SoulBlockPos pos;
    /**
     * Its numeric block state after the feature.
     */
    SoulBlockState state;
};

/**
 * Since 1.5. A structure `locate_structure` found.
 */
struct SoulStructureHit {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Where it is (`/locate`'s position: the start chunk's, at y 64 for most).
     */
    SoulBlockPos pos;
    /**
     * The structure (`minecraft:worldgen/structure`).
     */
    SoulKey structure;
};

/**
 * Since 1.5. The state of a world's dragon fight (`dragon_fight`).
 */
struct SoulDragonFightInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The fight's dragon, `Uuid::NIL` when there is none.
     */
    SoulUuid dragon;
    /**
     * Where the exit portal is (valid with `has_portal`).
     */
    SoulBlockPos portal;
    /**
     * Whether the fight knows its exit portal.
     */
    SoulBool has_portal;
    /**
     * Whether the dragon was killed before (`previouslyKilled`).
     */
    SoulBool previously_killed;
    /**
     * Whether the dragon is dead now (`dragonKilled`).
     */
    SoulBool dragon_killed;
    /**
     * The respawn stage (`DragonRespawnStage`: 0 start, 1 preparing to summon the
     * pillars, 2 summoning the pillars, 3 summoning the dragon, 4 end), -1 without a
     * respawn.
     */
    int32_t respawn_phase;
    /**
     * The end gateways still to place (of twenty).
     */
    uint32_t gateways_left;
    /**
     * The crystals alive on the pillars (as the fight last counted them).
     */
    uint32_t crystals;
};

/**
 * A movement to collide (`collide_move`).
 */
struct SoulMoveQuery {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * `move_flag::ON_GROUND` when the box stands on the ground.
     */
    uint32_t flags;
    /**
     * The moving box, e.g. a player's bounding box.
     */
    SoulAabb bounds;
    /**
     * The movement in blocks, at most `query_limits::MAX_EXTENT` along each axis.
     */
    SoulVec3 movement;
    /**
     * How high the box steps up onto blocks (0.6 for players), 0 for no step.
     */
    float step_height;
};

/**
 * What `collide_move` answers.
 */
struct SoulMoveResult {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * `move_flag` bits.
     */
    uint32_t flags;
    /**
     * The movement that is left after the collisions, including a step up.
     */
    SoulVec3 movement;
};

/**
 * Since 1.6. A biome search (`locate_biome`).
 */
struct SoulBiomeSearch {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Where the search starts.
     */
    SoulBlockPos from;
    /**
     * The biomes to find: ids or `#tag`s (`minecraft:worldgen/biome`), separated by
     * spaces.
     */
    SoulStr biomes;
    /**
     * How far to search, in blocks (at most 6400, `/locate biome`'s radius).
     */
    int32_t radius;
    /**
     * Blocks between two sampled columns (`/locate biome`: 32); at least 1.
     */
    int32_t horizontal_step;
    /**
     * Blocks between two sampled heights (`/locate biome`: 64); at least 1.
     */
    int32_t vertical_step;
};

/**
 * Since 1.6. A biome `locate_biome` found.
 */
struct SoulBiomeHit {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Where it is (the sampled position).
     */
    SoulBlockPos pos;
    /**
     * The biome (`minecraft:worldgen/biome`).
     */
    SoulKey biome;
};

/**
 * Since 1.10. A point of interest `poi` found.
 */
struct SoulPoiHit {
    /**
     * Its block.
     */
    SoulBlockPos pos;
    /**
     * Its type (`minecraft:point_of_interest_type`).
     */
    SoulKey kind;
};

/**
 * Since 1.10. A world clock of a world (`clock`, `set_clock`).
 */
struct SoulClockInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The ticks the clock has run (`WorldClock` total ticks).
     */
    int64_t total_ticks;
    /**
     * The clock ticks per game tick (its rate).
     */
    float rate;
    /**
     * Non-zero while the clock is paused.
     */
    SoulBool paused;
};

/**
 * Since 1.17. Which players of a world see particles or hear a sound (`particles`,
 * `play_sound`).
 */
struct SoulBroadcast {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The players within this many blocks of the position; 0 or less for Vanilla's
     * range: 32 blocks for particles (512 with `force`), for a sound 16 blocks times
     * its volume when above 1.
     */
    double range;
    /**
     * A player who gets nothing (Vanilla's `except` of a sound its player made
     * itself), `Uuid::NIL` for none.
     */
    SoulUuid except;
};

/**
 * The light at a position.
 */
struct SoulLight {
    /**
     * Sky light, 0 to 15.
     */
    uint32_t sky;
    /**
     * Block light, 0 to 15.
     */
    uint32_t block;
};

/**
 * Since 1.7. An action of `Blocks::act`.
 */
struct SoulBlockActionSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `block_action`.
     */
    uint32_t action;
    /**
     * The number the action takes, 0 otherwise.
     */
    int64_t arg;
    /**
     * The entity the action is aimed at, `Uuid::NIL` otherwise.
     */
    SoulUuid target;
    /**
     * A second position the action takes.
     */
    SoulBlockPos at;
    /**
     * Text the action takes, empty otherwise.
     */
    SoulStr data;
};

/**
 * Since 1.12. A single block and optional block entity change.
 */
struct SoulBlockUpdate {
    /**
     * Record size in bytes.
     */
    uint32_t size;
    /**
     * Target state.
     */
    SoulBlockState state;
    /**
     * One of `set_mode`. Replacement always suppresses container drops.
     */
    uint32_t mode;
    /**
     * Allow changing the block type.
     */
    SoulBool force;
    /**
     * Required live block entity identity, or zero for an unbound snapshot.
     */
    uint32_t identity;
    /**
     * Top-level replacements as a binary named compound, or empty.
     */
    SoulBytes nbt;
    /**
     * Top-level fields to remove.
     */
    SoulItems_Str remove;
};

/**
 * Since 1.9. A world's read key (`Blocks::read_key`): opaque, compared only for
 * equality of both fields.
 */
struct SoulReadKey {
    /**
     * The world's chunk table: a world loaded again has another one.
     */
    uint64_t table;
    /**
     * The table's state: it only grows within a table.
     */
    uint64_t epoch;
};

/**
 * Since 1.3. A bell's state (`BellBlockEntity`).
 */
struct SoulBellState {
    /**
     * 1 while it swings (`shaking`).
     */
    uint32_t shaking;
    /**
     * Ticks since it was rung while it swings (`ticks`).
     */
    int32_t shaking_ticks;
    /**
     * 1 while raiders near it make it resonate (`resonating`).
     */
    uint32_t resonating;
    /**
     * Ticks it resonated (`resonationTicks`).
     */
    int32_t resonating_ticks;
};

/**
 * One 16×16×16 section of a `ChunkData`: block states as a palette with 4096
 * indices, and the biomes.
 */
struct SoulChunkSection {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Section Y (block Y >> 4), inside the world's height.
     */
    int32_t y;
    /**
     * Numeric block states. Reads: room for 4096 entries, `palette_len` set to the
     * entries written. Writes: an entry of `block_state::NONE` keeps the block that
     * is there.
     */
    SoulItemsMut_BlockState palette;
    /**
     * Entries of `palette` written by a read.
     */
    uint32_t palette_len;
    /**
     * 4096 indices into `palette`, at `(y * 16 + z) * 16 + x` in section coordinates.
     * Empty in a write that changes only biomes; reads always need it.
     */
    SoulItemsMut_u16 indices;
    /**
     * 64 numeric biome ids (the order of `data.registry_entries` for
     * `minecraft:worldgen/biome`) at `(y * 4 + z) * 4 + x` in quart coordinates; empty
     * to skip them. In writes an entry of `u32::MAX` keeps the biome that is there. A
     * read gives a cell the biome of its first block, a write sets all 64 blocks of it.
     * Since 1.5 also 4096 entries, the biome of each block at `(y * 16 + z) * 16 + x`
     * like `indices`; the length tells which.
     */
    SoulItemsMut_u32 biomes;
};

/**
 * A batch of whole sections of one chunk for `read` and `write`.
 */
struct SoulChunkData {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Chunk X.
     */
    int32_t x;
    /**
     * Chunk Z.
     */
    int32_t z;
    /**
     * Flags from `batch_flag`.
     */
    uint32_t flags;
    /**
     * The sections.
     */
    SoulItemsMut_ChunkSection sections;
    /**
     * Reads: receives the chunk's block entities as `/data get block` shows them (with
     * `x`, `y`, `z` and `id`) as binary NBT: an uncompressed compound with an empty name
     * holding the list `block_entities`; null to skip them.
     */
    const SoulByteSink *block_entities_out;
    /**
     * Writes: block entity data in the same binary form, compounds with absolute `x`,
     * `y`, `z`, merged after the blocks are written as `/data merge block`; empty for
     * none.
     */
    SoulBytes block_entities_in;
    /**
     * Writes: set to the number of blocks that changed.
     */
    uint32_t changed;
};

/**
 * What runs when a chunk `request` ended.
 */
struct SoulChunkRequestSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Runs once on the owner of the chunk when the request ended, while the chunk is
     * held loaded: `state` tells whether it is loaded (not when it was never generated
     * and the request did not generate it, or it could not be read).
     */
    SoulTaskFn run;
    /**
     * Frees `user` after `run`, or when the request is dropped with its plugin.
     */
    SoulDropFn drop;
    /**
     * Passed to `run` and `drop`.
     */
    void *user;
};

/**
 * Since 1.3. A structure that reaches into a chunk (`structures`).
 */
struct SoulStructureRef {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The structure (`minecraft:worldgen/structure`).
     */
    SoulKey structure;
    /**
     * The lowest corner of the box around its pieces.
     */
    SoulBlockPos min;
    /**
     * The highest corner of the box around its pieces (inclusive).
     */
    SoulBlockPos max;
};

/**
 * Since 1.6. What holds slots (`holder_size`, `slots`, `set_slots`, `offers`,
 * `set_offers`): only the fields its `kind` names count.
 */
struct SoulHolder {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `holder`.
     */
    uint32_t kind;
    /**
     * The entity (`ENTITY`) or the player (`MENU`).
     */
    SoulUuid entity;
    /**
     * The block (`BLOCK`, `BLOCK_ENTITY`).
     */
    SoulBlockPos pos;
    /**
     * The block's world (`BLOCK`, `BLOCK_ENTITY`).
     */
    SoulWorldHandle world;
    /**
     * The container (`CONTAINER`).
     */
    uint64_t container;
};

/**
 * Since 1.6. A trade of a merchant (Vanilla's `MerchantOffer`, Bukkit's
 * `MerchantRecipe`). Its stacks are new handles of the plugin in `offers` and copied
 * by `set_offers`; a price matches stacks of its item with the components the price
 * stack sets (`ItemCost`).
 */
struct SoulMerchantOffer {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * How often it was traded since the merchant restocked.
     */
    int32_t uses;
    /**
     * The first price.
     */
    SoulItemStack buy;
    /**
     * The second price, `item_stack::EMPTY` for none.
     */
    SoulItemStack buy_b;
    /**
     * What it sells.
     */
    SoulItemStack sell;
    /**
     * How often it can be traded before the merchant restocks.
     */
    int32_t max_uses;
    /**
     * The experience a villager gains with a trade.
     */
    int32_t xp;
    /**
     * How much demand and reputation change the first price.
     */
    float price_multiplier;
    /**
     * The demand, which raises the first price with the next restock.
     */
    int32_t demand;
    /**
     * The price change of the player's reputation and effects (`specialPriceDiff`).
     */
    int32_t special_price;
    /**
     * Non-zero when a trade drops experience orbs for the player.
     */
    SoulBool reward_exp;
};

/**
 * A stack in a slot of a menu.
 */
struct SoulSlotItem {
    /**
     * The slot.
     */
    uint32_t slot;
    /**
     * The stack (the host copies it).
     */
    SoulItemStack stack;
};

/**
 * Since 1.8. A slot of a holder as `slot_contents` reads it and `set_slot_contents`
 * writes it: a stack without component changes by its item and count alone, any other
 * stack as a handle.
 */
struct SoulSlotContent {
    /**
     * The item's protocol id in `minecraft:item`; 0 (`minecraft:air`) for an empty
     * slot. Ignored when `stack` is a handle.
     */
    uint32_t item;
    /**
     * The count; with `item` 0 or a count of 0 or less the slot is empty. Writes cut
     * counts above 99 to 99, as stacks read from NBT. Ignored when `stack` is a handle.
     */
    int32_t count;
    /**
     * `item_stack::EMPTY` for a stack of `item` and `count` without component
     * changes; else the whole stack: reads hand out a new handle of the plugin, writes
     * copy it.
     */
    SoulItemStack stack;
};

/**
 * A menu a plugin opens for a player (`open_menu`).
 */
struct SoulMenuSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The menu type: `minecraft:generic_9x1` to `generic_9x6`, `generic_3x3`,
     * `crafter_3x3`, `hopper`, `shulker_box`; since 1.2 also the workstations
     * `anvil`, `crafting`, `grindstone`, `stonecutter`, `smithing`, `loom` and
     * `cartography_table`, which work as at their block (without a `container`).
     */
    SoulStr menu_type;
    /**
     * The title.
     */
    SoulText title;
    /**
     * The items (ignored with a `container`).
     */
    SoulItems_SlotItem items;
    /**
     * Since 1.1. A container of `create_container` whose slots the menu shows and
     * changes, shared with every other menu over it; 0: the menu's own `items`.
     */
    uint64_t container;
    /**
     * Since 1.3. The menu belongs to the workstation at `block` in the player's world
     * (the workstations above and `minecraft:enchantment`): it works as one the block
     * opened (the anvil wears and breaks with use, the enchanting table counts the
     * bookshelves around it, the menu closes when the block is gone or the player
     * walks away, as Vanilla's `stillValid`). Records before 1.3 end before it.
     */
    SoulBool bound;
    /**
     * Since 1.3. The workstation's position with `bound`.
     */
    SoulBlockPos block;
    /**
     * Since 1.3. With `menu_type` `minecraft:merchant`: a plugin's merchant (Bukkit's
     * `Server.createMerchant`) trading these offers, an SNBT list of Vanilla's
     * `MerchantOffer` compounds (`[{buy:{id:"minecraft:emerald",count:3},sell:{...},
     * maxUses:12,uses:0}, ...]`). Trades work as Vanilla's and count the offers' uses;
     * no levels or experience as a villager has (`menu_offers` reads them back).
     */
    SoulStr offers;
};

/**
 * Since 1.3. The player's open merchant menu (`merchant`).
 */
struct SoulMerchantMenuInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The villager or wandering trader it trades with, `Uuid::NIL` for a plugin's
     * merchant.
     */
    SoulUuid entity;
    /**
     * The offer the player picked (`selectionHint`), -1 for none.
     */
    int32_t selected;
};

/**
 * Since 1.2. The anvil fields of a player's open anvil menu beyond its data slot.
 */
struct SoulAnvilState {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The items of the repair material the result uses (`repairItemCountCost`).
     */
    int32_t repair_item_count_cost;
    /**
     * The level cost from which the anvil gives no result outside creative mode
     * (40 in Vanilla).
     */
    int32_t maximum_repair_cost;
    /**
     * Whether combined enchantments may exceed their maximum level.
     */
    SoulBool bypass_enchantment_level_restriction;
};

/**
 * One binding, captured when a view is built.
 */
struct SoulMenuTarget {
    /**
     * Size in bytes.
     */
    uint32_t size;
    /**
     * One of `menu_owner`.
     */
    uint32_t kind;
    /**
     * The owning world.
     */
    SoulWorldHandle world;
    /**
     * The player, merchant or entity that owns the contents.
     */
    SoulUuid entity;
    /**
     * Block position or first half.
     */
    SoulBlockPos pos;
    /**
     * Second half of a double chest.
     */
    SoulBlockPos other;
    /**
     * First block entity identity, from `identity`.
     */
    uint32_t first;
    /**
     * Second block entity identity.
     */
    uint32_t second;
    /**
     * Require normal interaction range while open.
     */
    SoulBool reachable;
    /**
     * A nonzero session identifier chosen by the caller.
     */
    uint64_t session;
};

/**
 * One item or item tag an ingredient accepts.
 */
struct SoulRecipeChoice {
    /**
     * One of `choice_kind`.
     */
    uint32_t kind;
    /**
     * The item or tag id; the stack's SNBT for `choice_kind::STACK`.
     */
    SoulStr key;
};

/**
 * An ingredient: any of its choices (one tag, or items).
 */
struct SoulRecipeIngredient {
    /**
     * The choices.
     */
    SoulItems_RecipeChoice choices;
};

/**
 * A symbol of a shaped recipe's pattern with its ingredient.
 */
struct SoulPatternKey {
    /**
     * The symbol, a Unicode code point.
     */
    uint32_t symbol;
    /**
     * The ingredient.
     */
    SoulRecipeIngredient ingredient;
};

/**
 * A recipe (`add`, `info`). The fields a type does not use are empty or zero.
 */
struct SoulRecipe {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its id, `namespace:path`; a plugin's recipes have its id as namespace.
     */
    SoulStr key;
    /**
     * One of `recipe_type`.
     */
    uint32_t recipe_type;
    /**
     * One of `recipe_category`.
     */
    uint32_t category;
    /**
     * The recipe book group; empty for none.
     */
    SoulStr group;
    /**
     * The result (the host copies it).
     */
    SoulItemStack result;
    /**
     * The rows of a shaped recipe, at most 3 of at most 3 symbols (space: empty).
     */
    SoulItems_Str pattern;
    /**
     * The symbols of a shaped recipe's pattern.
     */
    SoulItems_PatternKey keys;
    /**
     * The ingredients of the other types, in the order `recipe_type` gives.
     */
    SoulItems_RecipeIngredient ingredients;
    /**
     * Experience of a cooking recipe.
     */
    float experience;
    /**
     * Ticks of a cooking recipe.
     */
    int32_t cooking_time;
    /**
     * The toast when a player discovers it.
     */
    SoulBool show_notification;
    /**
     * The trim pattern of a smithing trim recipe, e.g. `minecraft:coast`.
     */
    SoulStr trim_pattern;
};

/**
 * A toast to show (`Advancements::toast`). Since 1.2.
 */
struct SoulToastSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The icon (the host copies the stack).
     */
    SoulItemStack icon;
    /**
     * The title.
     */
    SoulText title;
    /**
     * One of `advancement_frame`: the toast's frame and its header (advancement
     * made, goal reached, challenge complete).
     */
    uint32_t frame;
};

/**
 * How an advancement shows in the advancement screen.
 */
struct SoulAdvancementDisplay {
    /**
     * The title as JSON text.
     */
    SoulStr title;
    /**
     * The description as JSON text.
     */
    SoulStr description;
    /**
     * The icon (a new handle the caller releases).
     */
    SoulItemStack icon;
    /**
     * The background texture of a root; empty for none.
     */
    SoulStr background;
    /**
     * One of `advancement_frame`.
     */
    uint32_t frame;
    /**
     * A toast when it is completed.
     */
    SoulBool show_toast;
    /**
     * A chat message when it is completed.
     */
    SoulBool announce_to_chat;
    /**
     * Hidden until it is completed.
     */
    SoulBool hidden;
    /**
     * Its column in the screen.
     */
    float x;
    /**
     * Its row in the screen.
     */
    float y;
};

/**
 * One list of `requirements`: any of its criteria completes the list.
 */
struct SoulAdvancementRequirement {
    /**
     * The criteria names.
     */
    SoulItems_Str criteria;
};

/**
 * An advancement (`info`).
 */
struct SoulAdvancementInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its id.
     */
    SoulStr key;
    /**
     * Its parent's id; empty for a root.
     */
    SoulStr parent;
    /**
     * The id of the root of its tree.
     */
    SoulStr root;
    /**
     * Its children's ids.
     */
    SoulItems_Str children;
    /**
     * Its criteria names.
     */
    SoulItems_Str criteria;
    /**
     * All lists must be completed.
     */
    SoulItems_AdvancementRequirement requirements;
    /**
     * Its name as JSON text (the decorated title, or the id).
     */
    SoulStr name;
    /**
     * It shows in the advancement screen; `display` is filled.
     */
    SoulBool has_display;
    /**
     * How it shows.
     */
    SoulAdvancementDisplay display;
    /**
     * Experience its rewards give.
     */
    int32_t reward_experience;
};

/**
 * A criterion of a player's progress.
 */
struct SoulCriterionProgress {
    /**
     * Its name.
     */
    SoulStr criterion;
    /**
     * It is obtained.
     */
    SoulBool done;
    /**
     * When it was obtained (epoch milliseconds; 0 while it is not).
     */
    int64_t obtained;
};

/**
 * A task to schedule.
 */
struct SoulTaskSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Where it runs.
     */
    SoulOwner owner;
    /**
     * Ticks before the first run (0 = the owner's next turn).
     */
    uint64_t delay_ticks;
    /**
     * Ticks between runs; 0 runs it once. Background tasks repeat on a background
     * thread.
     */
    uint64_t period_ticks;
    /**
     * The task.
     */
    SoulTaskFn run;
    /**
     * Frees `user` when the task is finished or cancelled.
     */
    SoulDropFn drop;
    /**
     * Passed to `run` and `drop`.
     */
    void *user;
    /**
     * `owner::ENTITY` tasks: runs once instead of `run` when the task is due and its
     * entity is gone (removed, dead or unloaded: no loaded world has it), on the owner
     * it was on, then `drop`. On the global owner when that is unknown or unloaded.
     */
    SoulTaskFn retired;
    /**
     * Since 1.1. Bits of `task_flag` (a smaller record has none); an unknown bit is
     * `status::INVALID_ARGUMENT`.
     */
    uint32_t flags;
};

/**
 * A packet listener for `subscribe`.
 */
struct SoulPacketSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `packet_direction`.
     */
    uint32_t direction;
    /**
     * One of `packet_state`.
     */
    uint32_t state;
    /**
     * The packet id in that state and direction (`packet_id` resolves a name), or
     * `packet_id::ANY`.
     */
    int32_t id;
    /**
     * One of `priority`, or any value between.
     */
    int32_t priority;
    /**
     * `packet_listen` bits.
     */
    uint32_t flags;
    /**
     * The listener. It runs where packets are written and read: on network threads, for
     * many connections at once, with a context that owns no world. The packets of one
     * connection arrive in order.
     */
    SoulPacketFn run;
    /**
     * Frees `user` once the listener is removed and no call is running.
     */
    SoulDropFn drop;
    /**
     * Passed to `run` and `drop`.
     */
    void *user;
    /**
     * Since 1.6. The listener only sees packets whose body (as it would see it: after
     * the replacements of earlier listeners) contains these bytes, e.g. a string tag
     * named `translate`; the host tests that before it calls the plugin. Empty (or a
     * smaller record): every packet. At most `network_limits::MAX_FILTER` bytes,
     * copied by the host.
     */
    SoulBytes filter;
};

/**
 * Where a packet listener writes a replacement body or extra packets.
 */
struct SoulPacketOut {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Passed to the functions.
     */
    void *state;
    /**
     * Replaces the body (`id` + fields; the id may differ); the last call wins.
     */
    SoulPacketSetFn set;
    /**
     * Sends another play packet body right before or after this packet, to this
     * connection only and past the packet listeners; in call order, also when the
     * packet is cancelled. Only in the receiver stage of a clientbound play packet:
     * `status::WRONG_PHASE` in a broadcast or serverbound call.
     */
    SoulPacketInsertFn insert;
    /**
     * Puts a transaction right before or after this packet and writes its id. The same
     * rules as `insert`; `status::WRONG_PHASE` without a transaction handler.
     */
    SoulPacketTransactionFn transaction;
};

/**
 * What a packet listener sees.
 */
struct SoulPacketEvent {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `packet_direction`.
     */
    uint32_t direction;
    /**
     * One of `packet_state`.
     */
    uint32_t state;
    /**
     * The packet id the body starts with.
     */
    int32_t id;
    /**
     * Non-zero when cancelled: a clientbound packet is not sent, a serverbound one not
     * handled. Listeners may set or clear it.
     */
    SoulBool cancelled;
    /**
     * `packet_event` bits.
     */
    uint32_t flags;
    /**
     * The protocol version the body is encoded for (the server's own; clients of other
     * versions are translated behind the listeners).
     */
    int32_t protocol;
    /**
     * The connection, a number unique in this server run (0 in a broadcast call).
     */
    uint64_t connection;
    /**
     * The player the packet goes to or comes from; nil before its login finished and in
     * a broadcast call.
     */
    SoulUuid player;
    /**
     * The packet body: the id as a `VarInt`, then the fields.
     */
    SoulBytes body;
    /**
     * Replaces the body. Monitors must not use it.
     */
    const SoulPacketOut *out;
    /**
     * The connection's remote address; empty in a broadcast call.
     */
    SoulStr address;
};

/**
 * A transaction handler for `subscribe_transactions`.
 */
struct SoulTransactionSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The handler. It runs on the network thread that reads the answer, before the
     * client's packets after it are handled, with a context that owns no world.
     */
    SoulTransactionFn run;
    /**
     * Frees `user` once the handler is removed and no call is running.
     */
    SoulDropFn drop;
    /**
     * Passed to `run` and `drop`.
     */
    void *user;
};

/**
 * A client answered a transaction.
 */
struct SoulTransactionEvent {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The transaction's id.
     */
    int32_t id;
    /**
     * The connection, as `PacketEvent::connection`.
     */
    uint64_t connection;
    /**
     * The player.
     */
    SoulUuid player;
    /**
     * Nanoseconds from when the server wrote the transaction to the connection until
     * the answer arrived.
     */
    uint64_t round_trip;
};

/**
 * Since 1.5. An HTTP handler for `subscribe_http`.
 */
struct SoulHttpSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The handler. It runs on network threads, for many connections at once, with a
     * context that owns no world; the events of one connection come one at a time and
     * in order. It may block: other connections go on meanwhile. Like a packet listener
     * with `packet_listen::CONCURRENT` it runs without a `serialized` plugin's lock:
     * the handler and what it touches must be thread-safe.
     */
    SoulHttpFn run;
    /**
     * Frees `user` once the handler is removed and no call is running; no event
     * follows.
     */
    SoulDropFn drop;
    /**
     * Passed to `run` and `drop`.
     */
    void *user;
};

/**
 * Since 1.5. What an HTTP handler sees.
 */
struct SoulHttpEvent {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `http_event`.
     */
    uint32_t kind;
    /**
     * The connection, a number unique in this server run.
     */
    uint64_t connection;
    /**
     * The connection's remote address, as `PacketEvent::address`.
     */
    SoulStr address;
    /**
     * `http_event::REQUEST`: the head; `http_event::DATA`: the bytes; else empty.
     */
    SoulBytes data;
};

/**
 * The world a generator is created for.
 */
struct SoulGenWorld {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Dimension key, e.g. `minecraft:overworld`.
     */
    SoulStr dimension;
    /**
     * Lowest block Y.
     */
    int32_t min_y;
    /**
     * Height in blocks.
     */
    uint32_t height;
    /**
     * World seed.
     */
    int64_t seed;
    /**
     * The world's name: the folder of an extra world, `level-name` for the default
     * world's dimensions.
     */
    SoulStr name;
    /**
     * The id a world passes to a named generator (`plugin:<name>:<id>`); empty without
     * one.
     */
    SoulStr generator_id;
    /**
     * The world's biome keys by numeric biome id (registry order).
     */
    SoulItems_Str biomes;
    /**
     * Since 1.15, present when `size` covers it. The UUID of the world
     * (`WorldInfo::uid`); nil where `name` is empty.
     */
    SoulUuid uid;
};

/**
 * The steps of a generator instance: `gen_step` flags.
 */
struct SoulGenStepMask {
    /**
     * Size of this record in bytes (set by the host).
     */
    uint32_t size;
    /**
     * The built-in parts that run.
     */
    uint32_t built_in;
    /**
     * The plugin's parts `run_step` is called for.
     */
    uint32_t plugin;
};

/**
 * One chunk of a generator batch, or with `radius` > 0 the area around it: dense block
 * and biome arrays, pre-filled with what the chunks hold (air before the terrain).
 * Generators run on many world generation threads at once; records and arrays are
 * valid only during the call.
 */
struct SoulGenChunk {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Chunk X (the centre with `radius` > 0).
     */
    int32_t x;
    /**
     * Chunk Z (the centre with `radius` > 0).
     */
    int32_t z;
    /**
     * Chunks around the centre the arrays cover: 1 in the populate step (the 3×3 area,
     * the host's write radius: nothing outside it is kept), 0 otherwise.
     */
    uint32_t radius;
    /**
     * Lowest block Y.
     */
    int32_t min_y;
    /**
     * Height in blocks.
     */
    uint32_t height;
    /**
     * Numeric block state ids, index `((y - min_y) * w + z) * w + x` with
     * `w = 16 * (2 * radius + 1)` and `x`, `z` in `0..w` from the area's lowest corner;
     * changed entries are kept, ids that name no block state are ignored. Empty in the
     * biome step.
     */
    SoulItemsMut_u32 blocks;
    /**
     * Numeric biome ids (`GenWorld::biomes`) of the 4×4×4 cells, index
     * `((qy * q) + qz) * q + qx` with `q = 4 * (2 * radius + 1)`,
     * `qy = (y - min_y) / 4`. Changes are kept in the biome step, in terrain steps
     * without a built-in terrain part and in the populate step. Empty when the call
     * has none.
     */
    SoulItemsMut_u32 biomes;
    /**
     * Since 1.12. The boxes of the structure pieces that reach the area in the
     * populate step: what the built-in features step places there, also in chunks of
     * the area it has not decorated yet (pieces of starts more than 8 chunks from the
     * centre are left out). Since 1.13 also in the terrain steps (`NOISE`, `SURFACE`,
     * `BEDROCK`, `CAVES`): the pieces the features step will place in the chunk. A
     * piece that settles on the ground only when it is placed (a temple, an igloo, a
     * shipwreck) reaches over the world's whole height until then. Empty in the biome
     * step and without built-in `STRUCTURES`. Records that end before this field have
     * none.
     */
    SoulItems_BlockBox structures;
};

/**
 * Since 1.5. An existing block entity belonging to one population area.
 */
struct SoulGenBlockEntity {
    /**
     * Record size in bytes.
     */
    uint32_t size;
    /**
     * Zero-based index into the batch of generation chunks.
     */
    uint32_t area;
    /**
     * Absolute position in that area.
     */
    SoulBlockPos pos;
    /**
     * Block entity type key of the block at this position.
     */
    SoulStr kind;
    /**
     * Uncompressed network NBT (compound tag without a root name).
     */
    SoulBytes nbt;
};

/**
 * A chunk generator.
 */
struct SoulGeneratorSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name (letters, digits, `_`, `-`, `.`); worlds choose it with
     * `generator = "plugin:<name>[:<id>]"`. Ignored with `generator_flag::REPLACE`.
     */
    SoulStr name;
    /**
     * Bits of `generator_flag`.
     */
    uint32_t flags;
    /**
     * Passed to `create`; never freed.
     */
    void *user;
    /**
     * Creates the generator of a world.
     */
    SoulGeneratorCreateFn create;
    /**
     * Destroys an instance.
     */
    SoulGeneratorDestroyFn destroy;
    /**
     * The steps of an instance, asked once after `create`.
     */
    SoulGeneratorStepsFn steps;
    /**
     * Runs the plugin's part of a step right after its built-in part (in its place
     * when that does not run). Called from many threads at once.
     */
    SoulGeneratorStepFn run_step;
    /**
     * The biomes of the plugin's biome step at single cells, for the built-in
     * structures of an instance with its own `BIOMES` part and built-in `STRUCTURES`;
     * null: those ask the built-in biome source. Records that end before this field
     * have none.
     */
    SoulGeneratorBiomesFn biomes;
    /**
     * Since 1.3. Optional population with entities. Older records use `run_step`.
     */
    SoulGeneratorPopulateFn populate;
    /**
     * Since 1.5. Takes precedence over `populate` when present.
     */
    SoulGeneratorPopulateDataFn populate_with_data;
    /**
     * Since 1.8. The named density functions plugin density functions replace in the
     * built-in parts of an instance; null: none. Only for instances with built-in
     * parts.
     */
    SoulGeneratorDensitiesFn densities;
    /**
     * Since 1.9. Rules for the placed features of the built-in features step of an
     * instance; null: Vanilla's features. Only for instances with built-in
     * `DECORATIONS`.
     */
    SoulGeneratorFeaturesFn features;
    /**
     * Since 1.10. Where the spawn search of a new world starts; null: at chunk 0, 0.
     * Records that end before this field have none.
     */
    SoulGeneratorSpawnFn spawn;
    /**
     * Since 1.11. The per-chunk factors of the feature rules that name one; null: they
     * are 1. Since 1.13 also those of the carver rules. Records that end before this
     * field have none.
     */
    SoulGeneratorFeatureFactorsFn feature_factors;
    /**
     * Since 1.13. Rules for the carvers of the built-in carvers step of an instance;
     * null: Vanilla's carvers. Only for instances with built-in `CAVES`. Records that end
     * before this field have none.
     */
    SoulGeneratorCarversFn carvers;
};

/**
 * Since 1.13. How often the built-in carvers step starts the carvers a rule names: a
 * carver starts in a chunk with its probability times the scale. Rules apply in order:
 * a later rule overrides an earlier one for the carvers both name.
 */
struct SoulGenCarverRule {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * A `worldgen/carver` key (`minecraft:cave`, `minecraft:canyon`) or a tag of them
     * (`#minecraft:...`), as the biomes list them.
     */
    SoulStr carver;
    /**
     * Its start probability compared to Vanilla (finite, 0 to 64): 0 never starts the
     * carvers, 1 keeps Vanilla's carving block for block, 2 starts them twice as often.
     */
    float scale;
    /**
     * 0: the scale holds everywhere; `n`: in each chunk the carver may start in, the
     * scale is multiplied by the factor at index `n - 1` of the generator's
     * `feature_factors` for that chunk (`n` at most 64), so a carver's whole tunnel
     * follows the factor of the chunk it starts in.
     */
    uint32_t factor;
};

/**
 * Since 1.9. How often the built-in features step places the placed features a rule
 * names. Rules apply in order: a later rule overrides an earlier one for the features
 * both name.
 */
struct SoulGenFeatureRule {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * A `worldgen/placed_feature` key (`minecraft:ore_diamond`) or a tag of them
     * (`#minecraft:...`), as the biomes list them for their decoration steps.
     */
    SoulStr feature;
    /**
     * How often each placement happens compared to Vanilla (finite, at least 0): 0 skips
     * the features, 1 keeps Vanilla's placements, 0.5 places each of Vanilla's
     * placements with probability one half, 2.5 runs the placement twice and a third
     * time with probability one half.
     */
    float scale;
    /**
     * Since 1.11. 0: the scale holds everywhere; `n`: in each decorated chunk the scale
     * is multiplied by the factor at index `n - 1` of the generator's `feature_factors`
     * (`n` at most 64). Records that end before this field have none.
     */
    uint32_t factor;
};

/**
 * Since 1.8. A density function type `<plugin>:<name>`: a terrain or climate function
 * the built-in generator samples like its own (`GenDensity`).
 */
struct SoulDensityFunctionSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name in the plugin's namespace (lowercase letters, digits, `_`, `-`, `.`,
     * `/`).
     */
    SoulStr name;
    /**
     * Passed to `create`; never freed.
     */
    void *user;
    /**
     * Creates the instance of a world.
     */
    SoulDensityCreateFn create;
    /**
     * Destroys an instance.
     */
    SoulDensityDestroyFn destroy;
    /**
     * Samples an instance on a grid of points.
     */
    SoulDensitySampleFn sample;
};

/**
 * Since 1.8. The instance of a density function type for one world.
 */
struct SoulDensityInstance {
    /**
     * Size of this record in bytes (set by the host).
     */
    uint32_t size;
    /**
     * Passed to `sample` and `destroy`.
     */
    void *instance;
    /**
     * The least value it can have (finite).
     */
    float min;
    /**
     * The greatest value it can have (finite, at least `min`). The built-in generator
     * skips sampling where the bounds show a result cannot change, so values outside
     * them generate wrong terrain.
     */
    float max;
    /**
     * The axes its value depends on (`density_axis` bits): along the others it is
     * sampled once per column or plane.
     */
    uint32_t axes;
    /**
     * Since 1.13. Bits of `density_flag` (0 set by the host). Records that end before
     * this field have none.
     */
    uint32_t flags;
    /**
     * Since 1.14. Identifies the settings its values depend on (0 set by the host: not
     * told). With a key on every density function of a world the host keeps what it
     * searches with them (the stronghold positions) for the next start, which otherwise
     * searches again. The key must change with everything besides the plugin's library
     * and version, the host's version, the density function type and the `GenWorld`
     * that changes a value: a hash of the configuration in effect, of other files read.
     * Any number but 0 when there is nothing of that kind. Records that end before this
     * field have none.
     */
    uint64_t key;
};

/**
 * Since 1.8. A regular grid of block positions: `count_x × count_y × count_z` points from
 * (`min_x`, `min_y`, `min_z`) in steps of `step_x`, `step_y`, `step_z` blocks. Values are
 * in the order Y fastest, then X, then Z: index `(z * count_x + x) * count_y + y`.
 */
struct SoulDensityGrid {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * X of the first point.
     */
    int32_t min_x;
    /**
     * Y of the first point.
     */
    int32_t min_y;
    /**
     * Z of the first point.
     */
    int32_t min_z;
    /**
     * Blocks between points along X (positive).
     */
    int32_t step_x;
    /**
     * Blocks between points along Y (positive).
     */
    int32_t step_y;
    /**
     * Blocks between points along Z (positive).
     */
    int32_t step_z;
    /**
     * Points along X (at least 1).
     */
    uint32_t count_x;
    /**
     * Points along Y (at least 1).
     */
    uint32_t count_y;
    /**
     * Points along Z (at least 1).
     */
    uint32_t count_z;
};

/**
 * Since 1.8. A named density function of the built-in generator and the plugin density
 * function that replaces it.
 */
struct SoulGenDensity {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * What it replaces: a field of the noise router (`final_density`, `depth`,
     * `continents`, ...), since 1.13 also of the aquifers (`barrier`,
     * `fluid_level_floodedness`, `fluid_level_spread`, `lava`, `exclusion`,
     * `surface_level`), or a `worldgen/density_function` entry the noise settings use
     * (`minecraft:overworld/offset`, the ore veins'
     * `minecraft:overworld/ore_vein/toggle`), wherever it is used.
     */
    SoulStr target;
    /**
     * The density function type (`<plugin>:<name>`, registered with
     * `density_function`).
     */
    SoulStr function;
};

/**
 * A chunk populator: runs on generated chunks after a stage of the built-in
 * generation, from many threads at once.
 */
struct SoulPopulatorSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `gen_stage`.
     */
    uint32_t stage;
    /**
     * Passed to `populate`; never freed.
     */
    void *user;
    /**
     * Populates a batch of chunks.
     */
    SoulPopulateFn populate;
};

/**
 * Since 1.2. The world whose players a player data store keeps (one per server).
 */
struct SoulPlayerDataWorld {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * `level-name`.
     */
    SoulStr name;
    /**
     * The world's folder.
     */
    SoulStr dir;
};

/**
 * Since 1.2. A player data store: where the server keeps its players' records
 * (`player_record`) instead of its world's files.
 */
struct SoulPlayerDataSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Passed to every function; never freed.
     */
    void *user;
    /**
     * Opens the store.
     */
    SoulPlayerDataOpenFn open;
    /**
     * Reads a record.
     */
    SoulPlayerDataReadFn read;
    /**
     * Writes a record.
     */
    SoulPlayerDataWriteFn write;
    /**
     * Lists the players with data.
     */
    SoulPlayerDataKnownFn known;
    /**
     * Closes the store; null: nothing to do.
     */
    SoulPlayerDataCloseFn close;
};

/**
 * A plugin another plugin hosts, for `/plugins`, `/version <plugin>` and Query. The host
 * copies every string; names, versions, groups and websites are at most 256 bytes,
 * descriptions and authors 4 KiB.
 */
struct SoulHostedPlugin {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * 1 when the hosted plugin is enabled.
     */
    SoulBool enabled;
    /**
     * The section `/plugins` lists it under.
     */
    SoulStr group;
    /**
     * Its name.
     */
    SoulStr name;
    /**
     * Its version.
     */
    SoulStr version;
    /**
     * Its description; may be empty.
     */
    SoulStr description;
    /**
     * Its authors, separated by `, `; may be empty.
     */
    SoulStr authors;
    /**
     * Its website; may be empty.
     */
    SoulStr website;
};

/**
 * Since 1.1. A plugin a plugin runs inside itself (`add_child`). The host copies
 * every string, with the limits of `HostedPlugin`.
 */
struct SoulChildPlugin {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its id: unique among all plugins, `a-z`, `0-9`, `_` and `-`, at most 64 bytes.
     */
    SoulStr id;
    /**
     * Its name.
     */
    SoulStr name;
    /**
     * Its version.
     */
    SoulStr version;
    /**
     * Its description; may be empty.
     */
    SoulStr description;
    /**
     * Its authors, separated by `, `; may be empty.
     */
    SoulStr authors;
    /**
     * Its website; may be empty.
     */
    SoulStr website;
    /**
     * The section `/plugins` lists it under (`WASM`); empty: with the native plugins.
     */
    SoulStr group;
    /**
     * Bits of `plugin_flag` for its calls (`REGION_SAFE`).
     */
    uint32_t flags;
    /**
     * The SHA-256 of its code as lowercase hex, for crash reports; may be empty.
     */
    SoulStr sha256;
};

/**
 * Since 1.2. What a plugin tells when the server hangs (`set_hang_report`).
 */
struct SoulHangReport {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Writes the report as UTF-8 text into the sink.
     */
    SoulHangReportFn write;
    /**
     * Frees `user` when the report is replaced, cleared or the plugin removed.
     */
    SoulDropFn drop;
    /**
     * Passed to `write` and `drop`.
     */
    void *user;
};

/**
 * What the Bedrock frontend knows about a player (`player`).
 */
struct SoulBedrockPlayer {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The Xbox user id; empty when not authenticated.
     */
    SoulStr xuid;
    /**
     * The gamertag.
     */
    SoulStr username;
    /**
     * The name the player has on the Java side.
     */
    SoulStr java_name;
    /**
     * The game version, e.g. `1.26.60`.
     */
    SoulStr version;
    /**
     * The language, e.g. `en_US`.
     */
    SoulStr language;
    /**
     * The device model.
     */
    SoulStr device_model;
    /**
     * The client's `DeviceOS` number.
     */
    int32_t device_os;
    /**
     * The client's `UIProfile` number.
     */
    int32_t ui_profile;
    /**
     * The client's `CurrentInputMode` number.
     */
    int32_t input_mode;
};

/**
 * The context of a roll (`LootParams`): a chest-like context at `origin`, an entity's
 * with `loot_flag::ENTITY`.
 */
struct SoulLootParams {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The set fields, from `loot_flag`.
     */
    uint32_t flags;
    /**
     * `origin`.
     */
    SoulVec3 origin;
    /**
     * The looted entity (`loot_flag::ENTITY`).
     */
    SoulUuid entity;
    /**
     * The killing player (`loot_flag::KILLER`).
     */
    SoulUuid killer;
    /**
     * `LootParams.getLuck`.
     */
    float luck;
    /**
     * The seed (`loot_flag::SEED`); every value is a valid seed.
     */
    int64_t seed;
};

/**
 * One raid (`list`).
 */
struct SoulRaidInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its id in the world.
     */
    uint32_t id;
    /**
     * The center (`getCenter`).
     */
    SoulBlockPos center;
    /**
     * One of `raid_status`.
     */
    uint32_t status;
    /**
     * `raidOmenLevel`.
     */
    uint32_t bad_omen_level;
    /**
     * `groupsSpawned`.
     */
    uint32_t groups_spawned;
    /**
     * `numGroups` (without the bonus wave).
     */
    uint32_t total_groups;
    /**
     * Whether the first wave has been announced (`isStarted`).
     */
    SoulBool started;
    /**
     * `ticksActive`.
     */
    int64_t active_ticks;
    /**
     * `getHealthOfLivingRaiders`.
     */
    float total_health;
};

/**
 * The state of a map.
 */
struct SoulMapInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Flags from `map_flag`.
     */
    uint32_t flags;
    /**
     * Its scale, 0 (1:1) to `map_limits::MAX_SCALE` (1:16).
     */
    uint32_t scale;
    /**
     * The block X of its centre.
     */
    int32_t center_x;
    /**
     * The block Z of its centre.
     */
    int32_t center_z;
    /**
     * The dimension it shows (`minecraft:overworld`).
     */
    SoulKey dimension;
};

/**
 * Transformers of one structure part (`Worldgen`'s `transform`).
 */
struct SoulStructureTransformer {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Passed to the functions.
     */
    void *user;
    /**
     * The block transformer; none: blocks are placed as they are.
     */
    SoulTransformBlockFn block;
    /**
     * The entity transformer; none: entities are added as they are.
     */
    SoulTransformEntityFn entity;
    /**
     * Called once with `user` when the part is placed or its placing is given up.
     */
    SoulDropFn drop;
};

/**
 * A boss bar of a plugin (`Client::bar_create`, `Client::bar_set`).
 */
struct SoulBarSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name.
     */
    SoulText name;
    /**
     * Its progress, 0 to 1.
     */
    float progress;
    /**
     * One of `bossbar_color` (`hybrid.bossbars`).
     */
    uint32_t color;
    /**
     * One of `bossbar_style` (`hybrid.bossbars`).
     */
    uint32_t style;
    /**
     * Bits of `bar_flag`.
     */
    uint32_t flags;
};

/**
 * An objective of a board (`Client::board_objective`).
 */
struct SoulObjectiveSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name (no spaces).
     */
    SoulStr name;
    /**
     * Its display name.
     */
    SoulText display;
    /**
     * One of `render_type` (`hybrid.scoreboard`).
     */
    uint32_t render_type;
    /**
     * One of `number_format` (`hybrid.scoreboard`).
     */
    uint32_t number_format;
    /**
     * The number format's value (`STYLED`: a JSON text whose style counts, `FIXED`:
     * the text shown).
     */
    SoulText format_value;
};

/**
 * A score of a board (`Client::board_score`).
 */
struct SoulScoreSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The value.
     */
    int32_t value;
    /**
     * The name shown instead of the holder; empty for none.
     */
    SoulText display;
    /**
     * One of `number_format` (`hybrid.scoreboard`); `NONE` takes the objective's.
     */
    uint32_t number_format;
    /**
     * The number format's value, as in `ObjectiveSpec::format_value`.
     */
    SoulText format_value;
};

/**
 * A team of a board (`Client::board_team`); the options take their `/team modify`
 * forms.
 */
struct SoulTeamSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name.
     */
    SoulStr name;
    /**
     * Its display name; empty: its name.
     */
    SoulText display;
    /**
     * The prefix of members' names.
     */
    SoulText prefix;
    /**
     * The suffix of members' names.
     */
    SoulText suffix;
    /**
     * The colour name, or empty or `reset` for none.
     */
    SoulStr color;
    /**
     * Bits of `team_flag`.
     */
    uint32_t flags;
    /**
     * `nametagVisibility` (`always`, `never`, `hideForOtherTeams`,
     * `hideForOwnTeam`); empty: `always`.
     */
    SoulStr nametag_visibility;
    /**
     * `deathMessageVisibility`, as `nametag_visibility`.
     */
    SoulStr death_message_visibility;
    /**
     * `collisionRule` (`always`, `never`, `pushOtherTeams`, `pushOwnTeam`); empty:
     * `always`.
     */
    SoulStr collision_rule;
};

/**
 * A world border one player sees (`Client::set_border`). It only shows: the server
 * keeps the world's border for damage and movement.
 */
struct SoulClientBorder {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Centre X.
     */
    double center_x;
    /**
     * Centre Z.
     */
    double center_z;
    /**
     * The diameter now.
     */
    double diameter;
    /**
     * The diameter it grows or shrinks to (equal to `diameter` for none).
     */
    double target;
    /**
     * Ticks until it reaches `target`.
     */
    int64_t lerp_ticks;
    /**
     * Warning distance in blocks.
     */
    int32_t warning_blocks;
    /**
     * Warning time in seconds.
     */
    int32_t warning_time;
};

/**
 * An animation (`Client::animate`).
 */
struct SoulAnimationSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `animation`.
     */
    uint32_t kind;
    /**
     * `PICKUP`: the network id of the entity picked up.
     */
    int32_t target;
    /**
     * `PICKUP`: the number of items.
     */
    int32_t amount;
    /**
     * `HURT`: where the hit comes from, in degrees relative to the entity's view.
     */
    float yaw;
    /**
     * `ENTITY_EVENT`: the event id (0 to 255).
     */
    int32_t data;
};

/**
 * A level event (`Client::level_event`): Vanilla's `LevelEvent` id and data (sounds,
 * particles of a block break, a door, a dispenser, ...).
 */
struct SoulLevelEventSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Where it happens.
     */
    SoulBlockPos pos;
    /**
     * The event id.
     */
    int32_t event;
    /**
     * Its data (a block state id, a direction, a colour, ...).
     */
    int32_t data;
    /**
     * Bits of `level_event_flag`.
     */
    uint32_t flags;
};

/**
 * Where a player turns its view (`Client::look_at`).
 */
struct SoulLookSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Bits of `look_flag`.
     */
    uint32_t flags;
    /**
     * The point of the player that aims (`look_anchor`).
     */
    uint32_t anchor;
    /**
     * The point to look at (without `look_flag::AT_ENTITY`).
     */
    SoulVec3 pos;
    /**
     * The network id of the entity to look at (`look_flag::AT_ENTITY`).
     */
    int32_t entity;
    /**
     * The point of that entity (`look_anchor`).
     */
    uint32_t entity_anchor;
};

/**
 * An effect a client shows on an entity (`Client::show_effect`).
 */
struct SoulShownEffect {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its mob effect (`data.key` of e.g. `minecraft:speed`).
     */
    SoulKey effect;
    /**
     * Its amplifier, 0 to 255.
     */
    int32_t amplifier;
    /**
     * Its duration in ticks; -1 for an infinite one.
     */
    int32_t duration;
    /**
     * Bits of `effect_flag` (`hybrid.entities`).
     */
    uint32_t flags;
};

/**
 * A fake entity (`Client::fake_spawn`): an entity only its viewers see, with no
 * server entity behind it (no ticks, no collisions, no saving).
 */
struct SoulFakeEntitySpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its entity type (`data.key` of e.g. `minecraft:text_display`).
     */
    SoulKey kind;
    /**
     * Its UUID; `Uuid::NIL` for a random one. A fake player (kind
     * `minecraft:player`) takes the UUID of a tab list entry (`Client::tab_entry`),
     * whose profile gives it its name and skin.
     */
    SoulUuid uuid;
    /**
     * Where it is.
     */
    SoulLocation at;
    /**
     * Its saved data as binary NBT (a compound as `/summon` takes it, e.g. `text`,
     * `billboard`, `CustomName`, `Glowing`, `item`, `block_state`); empty for none.
     * The position, rotation, UUID and type come from this record.
     */
    SoulBytes nbt;
    /**
     * The distance in blocks within which a viewer sees it; 0 for the server's entity
     * view distance.
     */
    double range;
};

/**
 * A tab list entry of a plugin (`Client::tab_entry`).
 */
struct SoulTabEntry {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The entry's UUID (its profile's); not the UUID of an online player.
     */
    SoulUuid uuid;
    /**
     * The profile name, up to 16 characters.
     */
    SoulStr name;
    /**
     * The profile properties, a JSON array of `{"name", "value", "signature"}`
     * (`textures` carries the skin); empty for none.
     */
    SoulStr properties;
    /**
     * Bits of `tab_flag`.
     */
    uint32_t flags;
    /**
     * The latency in milliseconds (the bars).
     */
    int32_t latency;
    /**
     * One of `game_mode` (spectators are listed last and greyed).
     */
    uint32_t game_mode;
    /**
     * The name shown in the list; empty: the profile name.
     */
    SoulText display_name;
    /**
     * The order in the list (higher first).
     */
    int32_t order;
};

/**
 * A cursor (decoration) of a map update (`MapUpdate::cursors`).
 */
struct SoulMapCursor {
    /**
     * Its type (`data.key` of a `minecraft:map_decoration_type`, e.g.
     * `minecraft:player`).
     */
    SoulKey kind;
    /**
     * X on the map, -128 to 127 (two steps per pixel).
     */
    int32_t x;
    /**
     * Z on the map, -128 to 127.
     */
    int32_t z;
    /**
     * Rotation in 16ths of a full turn, 0 to 15.
     */
    uint32_t rotation;
    /**
     * Its label; empty for none.
     */
    SoulText name;
};

/**
 * What a map canvas shows its viewers (`Client::map_update`).
 */
struct SoulMapUpdate {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Bits of `map_update_flag`.
     */
    uint32_t flags;
    /**
     * Its scale, 0 to 4.
     */
    uint32_t scale;
    /**
     * The first column of the colours, 0 to 127.
     */
    uint32_t x;
    /**
     * The first row of the colours, 0 to 127.
     */
    uint32_t z;
    /**
     * Columns of the colours.
     */
    uint32_t width;
    /**
     * Rows of the colours.
     */
    uint32_t height;
    /**
     * `width * height` map colour ids, row by row.
     */
    SoulItems_u8 colors;
    /**
     * The cursors (`map_update_flag::CURSORS`).
     */
    SoulItems_MapCursor cursors;
};

/**
 * A link of the pause menu (`Client::server_links`).
 */
struct SoulServerLink {
    /**
     * One of `server_link`.
     */
    uint32_t kind;
    /**
     * The label of a `server_link::CUSTOM` link.
     */
    SoulText label;
    /**
     * The URL.
     */
    SoulStr url;
};

/**
 * How to place a template (`Structures::place`).
 */
struct SoulPlaceSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The block of the template's origin (its lowest corner before rotating).
     */
    SoulBlockPos pos;
    /**
     * One of `rotation`, around the origin.
     */
    uint32_t rotation;
    /**
     * One of `mirror`.
     */
    uint32_t mirror;
    /**
     * The share of blocks placed, 0 to 1 (1: all); below 1 the blocks left out are
     * drawn from `seed`.
     */
    float integrity;
    /**
     * The seed of the placement's random (integrity, palette, loot seeds); 0: the
     * current time, as structure blocks do.
     */
    int64_t seed;
    /**
     * Bits of `place_flag`.
     */
    uint32_t flags;
    /**
     * The palette's index, or `palette::RANDOM`.
     */
    int32_t palette;
};

/**
 * What a template holds (`Structures::info`).
 */
struct SoulTemplateInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its size in blocks on each axis.
     */
    SoulBlockPos extent;
    /**
     * The number of its palettes (variants of the same blocks).
     */
    uint32_t palettes;
    /**
     * The blocks of a palette (every palette has as many).
     */
    uint32_t blocks;
    /**
     * The number of its entities.
     */
    uint32_t entities;
};

/**
 * A world as a trim needs it (`Trim::world`).
 */
struct SoulTrimWorld {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `trim_format`: the format of the records in an undo store.
     */
    uint32_t format;
    /**
     * The world's view distance in chunks.
     */
    int32_t view_distance;
    /**
     * Non-zero when a plugin generator makes its chunks: it may not make removed chunks
     * the same way again, so the server removes none (`Trim::generator`).
     */
    SoulBool plugin_generator;
    /**
     * Bytes free on the disk of the undo stores; `u64::MAX` when the system does not
     * tell.
     */
    uint64_t free_bytes;
    /**
     * Non-zero when backups are set up: `Trim::backup` makes one.
     */
    SoulBool backups;
};

/**
 * A region of a dimension (32 by 32 chunks).
 */
struct SoulTrimRegion {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Region x.
     */
    int32_t x;
    /**
     * Region z.
     */
    int32_t z;
};

/**
 * A stored chunk as a scan found it (`Trim::scan_region`).
 */
struct SoulTrimChunk {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Chunk x.
     */
    int32_t x;
    /**
     * Chunk z.
     */
    int32_t z;
    /**
     * One of `trim_keep`: why the rules keep it, `trim_keep::NONE` when they do not.
     */
    uint32_t keep;
    /**
     * The ticks players spent near it (`InhabitedTime`), 0 when unreadable.
     */
    int64_t inhabited_ticks;
    /**
     * Bytes of its records (chunk, entities, POI).
     */
    uint64_t bytes;
    /**
     * A fingerprint of its records, never 0: `Trim::remove` removes the chunk only
     * while its records still have it (a stamp of 0 there: whatever they hold now,
     * judged again).
     */
    uint64_t stamp;
};

/**
 * Chunks that stay whatever they hold: the square of `radius` chunks around a chunk.
 */
struct SoulTrimArea {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Chunk x of the centre.
     */
    int32_t x;
    /**
     * Chunk z of the centre.
     */
    int32_t z;
    /**
     * Chebyshev radius in chunks, 0 to 64.
     */
    int32_t radius;
    /**
     * One of `trim_keep`: why they stay.
     */
    uint32_t keep;
};

/**
 * What `Trim::remove` did.
 */
struct SoulTrimRemoved {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Chunks removed (each is in the undo store).
     */
    uint64_t removed;
    /**
     * Bytes the record files shrank by.
     */
    uint64_t freed;
    /**
     * Non-zero when the world's owner is gone (the server stops, the world unloaded):
     * nothing was removed; the chunks it wrote into the undo store stay in the world as
     * well.
     */
    SoulBool gone;
};

/**
 * What `Trim::restore` did.
 */
struct SoulTrimRestored {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Chunks put back.
     */
    uint64_t restored;
    /**
     * Chunks left as they are: generated again meanwhile, loaded or with players near.
     */
    uint64_t present;
    /**
     * Non-zero when the undo file is damaged and was skipped.
     */
    SoulBool damaged;
    /**
     * Non-zero when the world's owner is gone: nothing was put back.
     */
    SoulBool gone;
};

/**
 * A trim in the undo store of a world (`Trim::runs`).
 */
struct SoulTrimRun {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * When it was made, in seconds since 1970.
     */
    uint64_t created;
    /**
     * Bytes of its undo store.
     */
    uint64_t bytes;
};

/**
 * A placeholder namespace.
 */
struct SoulPlaceholderSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `service_priority`.
     */
    uint32_t priority;
    /**
     * The namespace: 1 to 64 bytes of ASCII letters, digits, `-` and `.`, compared
     * without case (`%<namespace>_<params>%`).
     */
    SoulStr namespace;
    /**
     * Passed to `resolve`.
     */
    void *user;
    /**
     * Frees `user` when the namespace goes away; null: nothing to free.
     */
    SoulDropFn drop;
    /**
     * Resolves a placeholder.
     */
    SoulPlaceholderFn resolve;
};

/**
 * An economy provider.
 */
struct SoulEconomySpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `service_priority`.
     */
    uint32_t priority;
    /**
     * Digits after the decimal point amounts have; -1: any.
     */
    int32_t fractional_digits;
    /**
     * Passed to every function.
     */
    void *user;
    /**
     * Frees `user` when the provider goes away; null: nothing to free.
     */
    SoulDropFn drop;
    /**
     * Whether an account exists.
     */
    SoulEconomyHasFn has_account;
    /**
     * Creates an account.
     */
    SoulEconomyCreateFn create_account;
    /**
     * A balance.
     */
    SoulEconomyBalanceFn balance;
    /**
     * Changes balances.
     */
    SoulEconomyChangeFn change;
    /**
     * The economy's texts.
     */
    SoulEconomyTextFn text;
};

/**
 * The outcome of a balance change.
 */
struct SoulEconomyResult {
    /**
     * Size of this record in bytes (set by the host).
     */
    uint32_t size;
    /**
     * One of `economy_reason`.
     */
    uint32_t reason;
    /**
     * The balance of `account` afterwards; NaN when unknown.
     */
    double balance;
};

/**
 * A groups provider: groups, prefixes, suffixes and meta values of players and groups.
 * It adds to the permission provider of `hybrid.slots`, which still answers
 * permission checks.
 */
struct SoulGroupsSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `service_priority`.
     */
    uint32_t priority;
    /**
     * Passed to every function.
     */
    void *user;
    /**
     * Frees `user` when the provider goes away; null: nothing to free.
     */
    SoulDropFn drop;
    /**
     * Lists groups.
     */
    SoulGroupsListFn list;
    /**
     * A value.
     */
    SoulGroupsValueFn value;
};

/**
 * A listener for changes of groups and meta (`groups_changed`).
 */
struct SoulGroupsListener {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Passed to `changed`.
     */
    void *user;
    /**
     * Frees `user` when the listener goes away; null: nothing to free.
     */
    SoulDropFn drop;
    /**
     * Called on the thread that reports the change.
     */
    SoulGroupsChangedFn changed;
};

/**
 * A protection query.
 */
struct SoulProtectionQuery {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `protection_action`.
     */
    uint32_t action;
    /**
     * The player who acts; all zero for none (a machine, an explosion).
     */
    SoulUuid player;
    /**
     * The world.
     */
    SoulWorldHandle world;
    /**
     * The block position.
     */
    SoulBlockPos pos;
    /**
     * The entity a `protection_action::DAMAGE` hits; all zero otherwise.
     */
    SoulUuid target;
};

/**
 * A protection provider.
 */
struct SoulProtectionSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `service_priority`.
     */
    uint32_t priority;
    /**
     * Passed to `check`.
     */
    void *user;
    /**
     * Frees `user` when the provider goes away; null: nothing to free.
     */
    SoulDropFn drop;
    /**
     * Answers a query.
     */
    SoulProtectionFn check;
};

/**
 * A registered provider (`providers`).
 */
struct SoulServiceProvider {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `contract`.
     */
    uint32_t contract;
    /**
     * One of `service_priority`.
     */
    uint32_t priority;
    /**
     * The id of the plugin that provides it.
     */
    SoulStr plugin;
    /**
     * The namespace of a placeholder provider; empty for the other contracts.
     */
    SoulStr name;
};

/**
 * An audio provider.
 */
struct SoulAudioSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `service_priority`.
     */
    uint32_t priority;
    /**
     * How far players hear each other, in blocks: the default distance of channels.
     */
    double distance;
    /**
     * Passed to every function.
     */
    void *user;
    /**
     * Frees `user` when the provider goes away; null: nothing to free.
     */
    SoulDropFn drop;
    /**
     * Opens a channel.
     */
    SoulAudioOpenFn open;
    /**
     * Changes a channel.
     */
    SoulAudioUpdateFn update;
    /**
     * Adds or removes receivers of a static channel.
     */
    SoulAudioTargetFn target;
    /**
     * Sends a frame.
     */
    SoulAudioFrameFn frame;
    /**
     * Closes a channel or codec.
     */
    SoulAudioCloseFn close;
    /**
     * Opens a codec.
     */
    SoulAudioCodecOpenFn codec_open;
    /**
     * Runs a codec.
     */
    SoulAudioCodecFn codec;
    /**
     * Adds a volume category.
     */
    SoulAudioCategoryFn category;
    /**
     * Removes a volume category.
     */
    SoulAudioCategoryRemoveFn category_remove;
    /**
     * A player's voice chat state.
     */
    SoulAudioStateFn state;
};

/**
 * A channel to open or change.
 */
struct SoulAudioChannelSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * One of `audio_channel`.
     */
    uint32_t kind;
    /**
     * The channel's id, which the clients see as the sound's source; all zero: the
     * provider picks one.
     */
    SoulUuid id;
    /**
     * The world of a locational or entity channel.
     */
    SoulWorldHandle world;
    /**
     * The position of a locational channel; of an entity channel whose entity is not a
     * player.
     */
    SoulVec3 pos;
    /**
     * The entity of an entity channel.
     */
    SoulUuid entity;
    /**
     * How far it is heard, in blocks; 0 or less: the provider's distance.
     */
    float distance;
    /**
     * Flags of `audio_channel_flag`.
     */
    uint32_t flags;
    /**
     * The volume category players set its volume with (`category`); empty: none.
     */
    SoulStr category;
};

/**
 * A volume category: a slider in the players' voice chat settings for the channels of
 * that category.
 */
struct SoulAudioCategorySpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The id: 1 to 16 bytes of `a`-`z` and `_`.
     */
    SoulStr id;
    /**
     * The name players see.
     */
    SoulStr name;
    /**
     * A description; empty: none.
     */
    SoulStr description;
    /**
     * A 16 by 16 icon of ARGB pixels as 32-bit big-endian numbers, row by row (1024
     * bytes); empty: none.
     */
    SoulBytes icon;
};

/**
 * A player's voice chat state.
 */
struct SoulAudioVoiceState {
    /**
     * Size of this record in bytes (set by the host).
     */
    uint32_t size;
    /**
     * Flags of `audio_state`.
     */
    uint32_t flags;
    /**
     * The group it talks in; all zero: none.
     */
    SoulUuid group;
};

/**
 * A player to place (`FakePlayers::place`).
 */
struct SoulFakePlayerSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The player's UUID; no player with it may be online.
     */
    SoulUuid id;
    /**
     * The player's name (1 to 16 characters).
     */
    SoulStr name;
    /**
     * The profile's properties (skin) as a JSON array of `name`, `value` and
     * `signature`; empty for none.
     */
    SoulStr properties;
    /**
     * Where a player without saved data stands; one with saved data joins where it
     * left, as on joining.
     */
    SoulLocation at;
    /**
     * The client's view distance in chunks; 0 for the server's.
     */
    int32_t view_distance;
};

/**
 * The plugin's folder, the other plugins and services.
 */
/* Tier: core. */
#define SOUL_LIFECYCLE_NAME "hybrid.lifecycle"
#define SOUL_LIFECYCLE_MAJOR 1
#define SOUL_LIFECYCLE_MINOR 1
struct SoulLifecycle {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The plugin's data folder (`plugins/<id>/`), created by the host.
     */
    SoulStatus (*data_dir)(SoulPluginId plugin, SoulStrBuf *out);
    /**
     * The enabled plugins in load order.
     */
    SoulStatus (*plugins)(SoulPluginId plugin, const SoulListSink_PluginEntry *out);
    /**
     * Offers a service to other plugins: a table of functions (any `repr(C)` record,
     * static or alive until withdrawn) under a name and version; replaces the plugin's
     * earlier offer of that name.
     */
    SoulStatus (*provide_service)(SoulPluginId plugin, SoulStr name, uint32_t version, const void *table);
    /**
     * Withdraws a service of the plugin.
     */
    SoulStatus (*withdraw_service)(SoulPluginId plugin, SoulStr name);
    /**
     * The newest table offered under a name; `status::NOT_FOUND` when nobody offers it.
     */
    SoulStatus (*find_service)(SoulPluginId plugin, SoulStr name, SoulServiceInfo *out);
    /**
     * Since 1.1. Holds an empty server awake (`performance.sleep`) while `awake` is true:
     * for work of a plugin that a sleep would interrupt (a running job), also of a plugin
     * that is otherwise `sleep-safe`. A disabled plugin holds nothing.
     */
    SoulStatus (*keep_awake)(SoulPluginId plugin, SoulBool awake);
};

/**
 * Configuration, rules, registries, tags, keys and data packs.
 */
/* Tier: core. */
#define SOUL_DATA_NAME "hybrid.data"
#define SOUL_DATA_MAJOR 1
#define SOUL_DATA_MINOR 8
struct SoulData {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Loads `config.toml` from the data folder; writes `defaults` there first when the
     * file does not exist. Keys are read with the `config_*` functions.
     */
    SoulStatus (*config_load)(SoulPluginId plugin, SoulStr defaults);
    /**
     * A string value (dotted key, e.g. `messages.join`).
     */
    SoulStatus (*config_string)(SoulPluginId plugin, SoulStr key, SoulStrBuf *out);
    /**
     * An integer value.
     */
    SoulStatus (*config_int)(SoulPluginId plugin, SoulStr key, int64_t *out);
    /**
     * A float value (integers are converted).
     */
    SoulStatus (*config_float)(SoulPluginId plugin, SoulStr key, double *out);
    /**
     * A boolean value (0 or 1).
     */
    SoulStatus (*config_bool)(SoulPluginId plugin, SoulStr key, SoulBool *out);
    /**
     * A value as TOML text (also lists and tables).
     */
    SoulStatus (*config_toml)(SoulPluginId plugin, SoulStr key, SoulStrBuf *out);
    /**
     * Sets a key to a value in TOML (`5`, `"text"`, `[1, 2]`); dotted keys create tables.
     */
    SoulStatus (*config_set)(SoulPluginId plugin, SoulStr key, SoulStr toml);
    /**
     * Writes the loaded configuration to `config.toml`.
     */
    SoulStatus (*config_save)(SoulPluginId plugin);
    /**
     * The value of a `hybrid.toml` rule as TOML text (e.g.
     * `chat.max-pending-messages`).
     */
    /* Tier: extension. */
    SoulStatus (*server_rule)(SoulPluginId plugin, SoulStr name, SoulStrBuf *out);
    /**
     * The key of a name (`minecraft:stone`; without a namespace `minecraft`): the same key
     * for the same name until the server stops. Any well-formed name has a key, known to the
     * game or not.
     */
    SoulStatus (*key)(SoulPluginId plugin, SoulStr name, SoulKey *out);
    /**
     * The name of a key.
     */
    SoulStatus (*key_name)(SoulPluginId plugin, SoulKey key, SoulStrBuf *out);
    /**
     * The entry names of a registry (e.g. `minecraft:enchantment`), static or loaded from
     * the data packs, in protocol id order; `status::NOT_FOUND` for an unknown registry.
     */
    SoulStatus (*registry_entries)(SoulPluginId plugin, SoulStr registry, const SoulListSink_Str *out);
    /**
     * The data of an entry of a data-driven registry as loaded from the data packs, as
     * JSON; `status::NOT_FOUND` for an unknown registry or entry. Since 1.5 also the
     * static facts of entries of three built-in registries: `minecraft:game_rule`
     * (`{"type": "bool" | "int", "default", "min", "max"}`, the bounds for numbers),
     * `minecraft:mob_effect` (`{"category": "beneficial" | "harmful" | "neutral",
     * "color", "instantaneous", "attribute_modifiers": [{"attribute", "id", "amount",
     * "operation": "add_value" | "add_multiplied_base" | "add_multiplied_total"}]}`, the
     * amounts for amplifier 0) and `minecraft:game_event` (`{"notification_radius",
     * "vibration_frequency"}`, 0 for events without one). Since 1.6 also
     * `minecraft:attribute` (`{"default", "min", "max", "sentiment": "positive" |
     * "neutral" | "negative"}`), `minecraft:point_of_interest_type` (`{"states": [block
     * state texts], "max_tickets", "valid_range"}`), `minecraft:item`
     * (`{"crafting_remainder"}`: the item key, missing for none), `minecraft:block`
     * (`{"instrument"}`: the note block instrument of its default state, e.g. `"harp"`)
     * and `minecraft:data_component_type` (`{"persistent"}`: saved with item stacks).
     * Servers newer than 0.1.0-beta.35 also `minecraft:potion` (`{"effects": [{"id",
     * "duration", "amplifier", "ambient", "show_particles", "show_icon"}]}`) and
     * `minecraft:entity_type` (`{"attributes": {attribute key: default base}}`, empty for
     * a type that is not living).
     */
    SoulStatus (*registry_entry)(SoulPluginId plugin, SoulStr registry, SoulStr entry, SoulStrBuf *out);
    /**
     * The tag names of a registry loaded from the data packs.
     */
    SoulStatus (*registry_tags)(SoulPluginId plugin, SoulStr registry, const SoulListSink_Str *out);
    /**
     * The entries of a tag of a registry (resolved); `status::NOT_FOUND` for an unknown
     * registry or tag.
     */
    SoulStatus (*tag_entries)(SoulPluginId plugin, SoulStr registry, SoulStr tag, const SoulListSink_Str *out);
    /**
     * The world's `datapacks` folder.
     */
    SoulStatus (*data_pack_dir)(SoulPluginId plugin, SoulStrBuf *out);
    /**
     * The selected data packs in load order (`vanilla`, a feature pack's name,
     * `file/<name>` for a pack in the folder), as in `level.dat`.
     */
    SoulStatus (*data_packs)(SoulPluginId plugin, const SoulListSink_Str *out);
    /**
     * Static facts of a block type; `status::NOT_FOUND` for an unknown block.
     */
    SoulStatus (*block_type)(SoulPluginId plugin, SoulKey block, SoulBlockTypeInfo *out);
    /**
     * Static facts of an item type; `status::NOT_FOUND` for an unknown item.
     */
    SoulStatus (*item_type)(SoulPluginId plugin, SoulKey item, SoulItemTypeInfo *out);
    /**
     * Since 1.1. Static facts of a block state (light, map colour, piston reaction,
     * sounds, flags), as `BlockData` reports them.
     */
    SoulStatus (*block_state_info)(SoulPluginId plugin, SoulBlockState state, SoulBlockStateInfo *out);
    /**
     * Since 1.3. Static facts of an entity type (`minecraft:entity_type`);
     * `status::NOT_FOUND` for an unknown type.
     */
    SoulStatus (*entity_type)(SoulPluginId plugin, SoulKey kind, SoulEntityTypeInfo *out);
    /**
     * Since 1.3. Static facts of an attribute (`minecraft:attribute`);
     * `status::NOT_FOUND` for an unknown attribute.
     */
    SoulStatus (*attribute)(SoulPluginId plugin, SoulKey attribute, SoulAttributeInfo *out);
    /**
     * Since 1.7. Changes entries of a data-driven registry before it is frozen (Paper's
     * `RegistryEntryAddEvent`); in `load` only. Once per server start, after the data
     * packs (with the plugins' own) are merged, the host calls `run` for the entry (or
     * every entry) on the starting thread, plugins in load order, each seeing the change
     * of the one before. A replacement is read like a pack file (broken JSON: a warning,
     * the entry stays) and its whole data is sent to clients. `/reload` keeps the
     * registries, like Vanilla, so `run` never runs again. `status::NOT_FOUND` for a
     * registry that is not data-driven.
     */
    SoulStatus (*modify_registry)(SoulPluginId plugin, const SoulRegistryModifierSpec *spec);
    /**
     * Since 1.8. What the server is: Minecraft and data version, protocol, its name and
     * version; one element.
     */
    SoulStatus (*game)(SoulPluginId plugin, const SoulListSink_GameInfo *out);
};

/**
 * Subscribing to events, and plugin events.
 */
/* Tier: core. */
#define SOUL_EVENTS_NAME "hybrid.events"
#define SOUL_EVENTS_MAJOR 1
#define SOUL_EVENTS_MINOR 54
struct SoulEvents {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Adds a handler; writes its handle. In `load`, and since 1.14 also while the plugin
     * is enabled, from any thread: a dispatch that is running keeps its handlers, the
     * next one of the kind calls the new handler too. Since 1.25
     * `crate::status::UNSUPPORTED` for a built-in kind the server never fires
     * (`Events::fired_kinds`).
     */
    SoulStatus (*subscribe)(SoulPluginId plugin, const SoulSubscribeSpec *spec, uint64_t *out);
    /**
     * Removes a handler by its handle, at any time; calls that are running finish first.
     */
    SoulStatus (*unsubscribe)(SoulPluginId plugin, uint64_t handler);
    /**
     * The event kind of a plugin event name (e.g. `economy:balance_change`): the same kind
     * for the same name in every plugin, from `event::FIRST_CUSTOM` on.
     */
    SoulStatus (*kind_of)(SoulPluginId plugin, SoulStr name, uint32_t *out);
    /**
     * Fires a plugin event (`CustomEvent`) to the handlers of its kind on the calling
     * thread (not to the firing plugin's own); `ctx` (may be null) is the caller's
     * context, whose subjects the handlers may touch. Writes whether a handler cancelled
     * it.
     */
    SoulStatus (*fire)(SoulPluginId plugin, SoulContext *ctx, uint32_t kind, SoulBytes data, SoulBool *out);
    /**
     * Since 1.25. The built-in event kinds the server fires, in ascending order; the
     * others never arrive. Plugin events (`Events::kind_of`) always do.
     */
    SoulStatus (*fired_kinds)(SoulPluginId plugin, const SoulListSink_u32 *out);
    /**
     * Since 1.28. In an event handler (`ctx` its context): when no other plugin's handler
     * runs after it in this dispatch, skips the plugin's own handlers still to come and
     * writes true; the handler does their work itself, at once (a plugin subscribed once
     * per priority, so that other plugins' handlers run between its stages, runs all its
     * stages in one call; it keeps a `MONITOR` stage from changing whether the event is
     * cancelled itself). Writes false otherwise and changes nothing.
     */
    /* Tier: extension. */
    SoulStatus (*take_stages)(SoulPluginId plugin, SoulContext *ctx, SoulBool *out);
    /**
     * Since 1.33. Fires a voice chat event (`kind` one of `event::VOICE_CONNECTED`,
     * `event::VOICE_DISCONNECTED` and `event::VOICE_SPEAK`, `VoiceEvent`) for
     * `player` to the handlers of every plugin, on the calling thread and on no owner:
     * the voice chat plugin tells the others about its players. Writes whether a handler
     * cancelled it (only `VOICE_SPEAK` may be). Costs one mask check while no plugin
     * listens. `crate::status::INVALID_ARGUMENT` for another kind.
     */
    /* Tier: extension. */
    SoulStatus (*fire_voice)(SoulPluginId plugin, uint32_t kind, SoulUuid player, SoulBool whispering, SoulBool *out);
    /**
     * Since 1.40. Arms or rests a handler of the plugin by its handle, at any time: a
     * handler that rests does not make its kind wanted, so while every handler of a
     * built-in kind rests the server builds no such event (a dispatch for other
     * handlers still calls it). A handler is armed when it is added; one that is never
     * rested behaves as before. For a layer that subscribes for listeners of its own
     * and has none at the moment: it arms the handler before such a listener may hear
     * the next event. `crate::status::NOT_FOUND` for no handler of the plugin.
     */
    /* Tier: extension. */
    SoulStatus (*set_armed)(SoulPluginId plugin, uint64_t handler, SoulBool armed);
};

/**
 * Command trees, running commands and permissions.
 */
/* Tier: core. */
#define SOUL_COMMANDS_NAME "hybrid.commands"
#define SOUL_COMMANDS_MAJOR 1
#define SOUL_COMMANDS_MINOR 9
struct SoulCommands {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Adds a command tree, also after `load`: the server adds the trees registered during
     * a tick at its next tick and sends every player its command tree again. A top-level
     * name of a server command replaces it (the server's stays as `minecraft:<name>`), one
     * of an earlier plugin is skipped. `Commands::remove` removes a tree; adding one of
     * the name again afterwards replaces it.
     */
    SoulStatus (*add)(SoulPluginId plugin, const SoulCommandSpec *spec);
    /**
     * Runs a command line (without `/`) as the console in the next global phase.
     */
    SoulStatus (*run_console)(SoulPluginId plugin, SoulStr line);
    /**
     * Sends an online player its command tree again (after its permissions changed);
     * `status::NOT_FOUND` for a player who is offline.
     */
    SoulStatus (*update)(SoulPluginId plugin, SoulUuid player);
    /**
     * Registers a permission node with who has it when no provider decides (from
     * `permission_default`); `node.*` patterns are not expanded.
     */
    SoulStatus (*register_permission)(SoulPluginId plugin, SoulStr node, uint32_t fallback);
    /**
     * Whether a player has a permission node (0 or 1): the permission provider's answer,
     * else the node's default.
     */
    SoulStatus (*has_permission)(SoulPluginId plugin, SoulUuid player, SoulStr node, SoulBool *out);
    /**
     * (1.1) Runs a command line (without `/`) now, in the calling context, on `world` as
     * `sender` and answers how it ended, like Paper's `dispatchCommand`. The console
     * (`world` the overworld) runs at the world spawn with level 4, a player with its own
     * level, another entity with level 0, a command block with level 2 at its position.
     * The line runs on `world` only: what `execute in` sends to another world continues
     * there in that world's next tick. The sender's feedback goes out as usual; no
     * `ServerCommandEvent` fires. Commands plugins added during this tick exist already;
     * a command of the calling plugin the line runs (`execute as @a run <its command>`)
     * reaches it nested, with its own context. A command run from inside a running
     * command nests at most 16 deep, then `status::ERROR`. `status::WRONG_OWNER` when the context
     * does not own `world` (e.g. the read-only view of an event while the world ticks:
     * queue the line for the world's owner with the same sender, never as the console);
     * `status::NOT_FOUND` for a player or entity sender that is not in `world`.
     */
    SoulStatus (*run)(SoulContext *ctx, SoulWorldHandle world, const SoulSender *sender, SoulStr line, SoulCommandResult *out);
    /**
     * (1.2) The top-level commands of the server's command tree (Vanilla's, the
     * server's and the plugins' added so far) in registration order, with the permission
     * nodes they are checked by (Bukkit's `minecraft.command.<name>` for Vanilla's).
     */
    SoulStatus (*server_commands)(SoulPluginId plugin, const SoulListSink_ServerCommand *out);
    /**
     * Since 1.4. Grants (`value` non-zero) or denies a permission node to an online
     * player for `ticks` server ticks (0: until revoked or the player leaves), as Bukkit's
     * `PermissionAttachment`: the host answers `has_permission` and the checks of command
     * nodes from the newest grant of the node before it asks the permission provider.
     * The player gets its command tree again and `PERMISSIONS_CHANGED` fires. Writes the
     * grant's handle; the plugin's grants end when it is disabled.
     * `status::NOT_FOUND` for a player who is offline.
     */
    SoulStatus (*grant)(SoulPluginId plugin, SoulUuid player, SoulStr node, SoulBool value, uint32_t ticks, uint64_t *out);
    /**
     * Since 1.4. Ends a grant of the plugin (the player gets its command tree again and
     * `PERMISSIONS_CHANGED` fires); `status::NOT_FOUND` for one that ended already.
     */
    SoulStatus (*revoke)(SoulPluginId plugin, uint64_t grant);
    /**
     * Since 1.4. Removes a top-level command the plugin added (a server command it
     * replaced comes back under its name); every player gets its command tree again.
     * Writes whether the plugin had a command of that name.
     */
    SoulStatus (*remove)(SoulPluginId plugin, SoulStr name, SoulBool *out);
    /**
     * Since 1.5. The command storage compound of an id (`CommandStorage.get`, what
     * `/data get storage` reads): uncompressed NBT with a named root compound, an empty
     * one when the id has none. `status::INVALID` for an id that is no resource location.
     */
    SoulStatus (*storage)(SoulPluginId plugin, SoulStr id, const SoulByteSink *out);
    /**
     * Since 1.5. Replaces the command storage compound of an id (`CommandStorage.set`,
     * saved with the world): `nbt` is uncompressed NBT with a named root compound, an
     * empty one removes the id. `status::INVALID` for an id that is no resource location
     * or data that is no compound.
     */
    SoulStatus (*set_storage)(SoulPluginId plugin, SoulStr id, SoulBytes nbt);
    /**
     * Since 1.5. The ids of the command storage that hold a compound
     * (`CommandStorage.keys`).
     */
    SoulStatus (*storage_keys)(SoulPluginId plugin, const SoulListSink_Str *out);
    /**
     * Since 1.9. Appends `text` to the answer (`Sender::answer`) of the remote command
     * that runs there now, from any thread. End each message with a line break; colours
     * are `§` codes, which RCON clients get as they are. `status::NOT_FOUND` once the
     * answer went out: such output is lost, as on Paper, unless the same connection runs
     * its next command by then. It never reaches another client.
     * `status::LIMIT` when the answer is longer than 1 MiB.
     */
    SoulStatus (*answer)(SoulPluginId plugin, uint64_t answer, SoulStr text);
    /**
     * Since 1.9. Lets the answer of the remote command that runs there now wait until
     * `Commands::release_answer`, for a command that continues after its callback (in a
     * later tick); writes the hold's handle. No tick waits, only the remote client, and at
     * most 5 seconds: then the answer goes out as it is. A disabled plugin's holds end.
     * `status::NOT_FOUND` when no command runs there, `status::LIMIT` when the plugin
     * holds the answer 16 times.
     */
    SoulStatus (*hold_answer)(SoulPluginId plugin, uint64_t answer, uint64_t *out);
    /**
     * Since 1.9. Ends a hold of the plugin; `status::NOT_FOUND` for one that ended
     * already.
     */
    SoulStatus (*release_answer)(SoulPluginId plugin, uint64_t hold);
};

/**
 * Online players.
 */
/* Tier: core. */
#define SOUL_PLAYERS_NAME "hybrid.players"
#define SOUL_PLAYERS_MAJOR 1
#define SOUL_PLAYERS_MINOR 25
struct SoulPlayers {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The online players.
     */
    SoulStatus (*online)(SoulPluginId plugin, const SoulListSink_Uuid *out);
    /**
     * The UUID of an online player by name (case-insensitive); `status::NOT_FOUND` for
     * none.
     */
    SoulStatus (*find)(SoulPluginId plugin, SoulStr name, SoulUuid *out);
    /**
     * A player's name.
     */
    SoulStatus (*name)(SoulPluginId plugin, SoulUuid player, SoulStrBuf *out);
    /**
     * What the server knows about an online player.
     */
    SoulStatus (*info)(SoulPluginId plugin, SoulUuid player, SoulPlayerInfo *out);
    /**
     * What the server knows about an online player's client (one element).
     */
    /* Tier: extension. */
    SoulStatus (*client)(SoulPluginId plugin, SoulUuid player, const SoulListSink_ClientInfo *out);
    /**
     * Sends a system message.
     */
    SoulStatus (*send_message)(SoulPluginId plugin, SoulUuid player, SoulText message);
    /**
     * Shows a text above the player's hotbar.
     */
    SoulStatus (*send_action_bar)(SoulPluginId plugin, SoulUuid player, SoulText text);
    /**
     * Shows a title and subtitle.
     */
    SoulStatus (*send_title)(SoulPluginId plugin, SoulUuid player, const SoulTitleSpec *title);
    /**
     * Sets the header and footer of the player's player list; empty texts remove them.
     */
    SoulStatus (*set_tab_list)(SoulPluginId plugin, SoulUuid player, SoulText header, SoulText footer);
    /**
     * Plays a sound to the player.
     */
    SoulStatus (*play_sound)(SoulPluginId plugin, SoulUuid player, const SoulSoundSpec *sound);
    /**
     * Stops a sound (empty: all) of a category (`sound_source`, `ANY` for all).
     */
    SoulStatus (*stop_sound)(SoulPluginId plugin, SoulUuid player, SoulStr sound, uint32_t source);
    /**
     * Shows particles to the player.
     */
    SoulStatus (*spawn_particle)(SoulPluginId plugin, SoulUuid player, const SoulParticleSpec *particles);
    /**
     * Disconnects the player with a reason.
     */
    SoulStatus (*kick)(SoulPluginId plugin, SoulUuid player, SoulText reason);
    /**
     * Sends the player to another server (host and port); the server must accept
     * transfers.
     */
    SoulStatus (*transfer)(SoulPluginId plugin, SoulUuid player, SoulStr host, uint32_t port);
    /**
     * Moves the player to a place in any loaded world, from any thread (between the ticks
     * of its world; to another world like `/tp`, with the teleport event).
     */
    SoulStatus (*move_to)(SoulPluginId plugin, SoulUuid player, const SoulLocation *to);
    /**
     * The saved data of a player (`players/data/<uuid>.dat`, or `.dat_old` when that is
     * missing or damaged), upgraded to this version's format, after the server's queued
     * writes of it: uncompressed NBT with a named root compound. For an online player it
     * is the last save, not the live state. `status::NOT_FOUND` when the player has
     * none. Reads the file on the calling thread.
     */
    SoulStatus (*saved_data)(SoulPluginId plugin, SoulUuid player, const SoulByteSink *out);
    /**
     * Changes the saved data of an offline player: the top-level keys of `nbt`
     * (uncompressed, a named root compound in this version's format) replace those of the
     * file. `status::WRONG_PHASE` while the player is online or joining.
     */
    SoulStatus (*save_data)(SoulPluginId plugin, SoulUuid player, SoulBytes nbt);
    /**
     * The player's movement state.
     */
    SoulStatus (*state)(SoulContext *ctx, SoulUuid player, SoulPlayerState *out);
    /**
     * A statistic by its scoreboard criteria name (e.g.
     * `minecraft.custom:minecraft.play_time`); 0 for one it never counted,
     * `status::NOT_FOUND` for an unknown statistic.
     */
    SoulStatus (*statistic)(SoulContext *ctx, SoulUuid player, SoulStr name, int32_t *out);
    /**
     * Sets a statistic (0 or more), as Vanilla's `setValue`.
     */
    SoulStatus (*set_statistic)(SoulContext *ctx, SoulUuid player, SoulStr name, int32_t value);
    /**
     * Whether the player has completed an advancement (0 or 1).
     */
    SoulStatus (*advancement_done)(SoulContext *ctx, SoulUuid player, SoulStr advancement, SoulBool *out);
    /**
     * Grants (non-zero) or revokes an advancement's criterion (empty: all of it), as
     * `/advancement only`.
     */
    SoulStatus (*set_advancement)(SoulContext *ctx, SoulUuid player, SoulStr advancement, SoulStr criterion, SoulBool granted);
    /**
     * Since 1.1. Hides an entity from the player (non-zero) or shows it again
     * (`Player.hideEntity` / `showEntity`), in any world, also one whose
     * `super::entities::prop::VISIBLE_BY_DEFAULT` is off. Kept with the player while it
     * is online, and since 1.25 no longer than the entity: it ends when a hidden player
     * quits and when another entity leaves its world (unloaded and moved to another world
     * included). Hidden, the entity leaves the player's view at once (before 1.25 with the
     * next tick); shown, it enters it with the next tick. Since 1.4 a hidden player also
     * leaves the viewer's player list.
     */
    SoulStatus (*set_entity_hidden)(SoulContext *ctx, SoulUuid player, SoulUuid entity, SoulBool hidden);
    /**
     * Since 1.2. Shows the player a dialog, as `/dialog show`: a registered dialog's id
     * (e.g. `minecraft:server_links`) or an inline dialog definition as SNBT (a compound,
     * as `/dialog show` takes it); `status::NOT_FOUND` for an unknown id,
     * `status::INVALID` for SNBT that does not parse.
     */
    SoulStatus (*show_dialog)(SoulContext *ctx, SoulUuid player, SoulStr dialog);
    /**
     * Since 1.2. Closes the player's dialog, as `/dialog clear`.
     */
    SoulStatus (*clear_dialog)(SoulContext *ctx, SoulUuid player);
    /**
     * Since 1.3. The player says `text` in chat (Bukkit's `Player.chat`) as an unsigned
     * message: the chat event, then everyone sees it like the player's own. Not for
     * commands; at most 256 characters, without illegal characters.
     */
    SoulStatus (*chat)(SoulContext *ctx, SoulUuid player, SoulStr text);
    /**
     * Since 1.4. Shows the player other block states than the world's
     * (`Player.sendBlockChange(s)`), at most 4096 per call; the next real change of a
     * block, or the chunk sent again, shows the world's again.
     */
    SoulStatus (*send_block_changes)(SoulPluginId plugin, SoulUuid player, SoulItems_BlockChange changes);
    /**
     * Since 1.4. Shows the player a sign's text at a block (`Player.sendSignChange`); its
     * client shows it only where it sees a sign of that kind.
     */
    SoulStatus (*send_sign)(SoulPluginId plugin, SoulUuid player, SoulBlockPos pos, const SoulSignSpec *sign);
    /**
     * Since 1.4. Shows the player other equipment of an entity by its network id
     * (`super::entities::prop::NETWORK_ID`; `Player.sendEquipmentChange`), until the
     * entity's equipment changes or it comes into view again.
     */
    SoulStatus (*send_equipment)(SoulPluginId plugin, SoulUuid player, int32_t entity, SoulItems_EquipmentItem items);
    /**
     * Since 1.4. Asks the client to load a resource pack (`Player.addResourcePack`); its
     * answers come as `PLAYER_RESOURCE_PACK` events.
     */
    SoulStatus (*push_resource_pack)(SoulPluginId plugin, SoulUuid player, const SoulResourcePackSpec *pack);
    /**
     * Since 1.4. Unloads a resource pack by its id from the client, or every one with
     * `all` non-zero (`Player.removeResourcePack(s)`).
     */
    SoulStatus (*pop_resource_pack)(SoulPluginId plugin, SoulUuid player, SoulUuid id, SoulBool all);
    /**
     * Since 1.4. The name the player list shows for the player (`setPlayerListName`), for
     * every player and those that join later; an empty text shows its name again.
     */
    SoulStatus (*set_list_name)(SoulPluginId plugin, SoulUuid player, SoulText name);
    /**
     * Since 1.4. The player's place in the player list (`setPlayerListOrder`): higher
     * numbers come first, 0 by default.
     */
    SoulStatus (*set_list_order)(SoulPluginId plugin, SoulUuid player, int32_t order);
    /**
     * Since 1.4. The ticks left of an item cooldown group (`use_cooldown` group or item id,
     * e.g. `minecraft:ender_pearl`); 0 for none.
     */
    SoulStatus (*cooldown)(SoulContext *ctx, SoulUuid player, SoulStr group, int32_t *out);
    /**
     * Since 1.4. Starts an item cooldown of a group for that many ticks, or ends it with 0
     * (`Player.setCooldown`); the client shows it.
     */
    SoulStatus (*set_cooldown)(SoulContext *ctx, SoulUuid player, SoulStr group, int32_t ticks);
    /**
     * Since 1.4. Opens a written or writable book's screen (`Player.openBook`) without
     * changing the player's items: the client is shown the book in the main hand for the
     * moment it opens. A written book's texts are resolved for the player first.
     */
    SoulStatus (*open_book)(SoulContext *ctx, SoulUuid player, SoulItemStack book);
    /**
     * Since 1.4. Opens the sign editor at a block for a side (`Player.openSign`). A sign
     * of the world there accepts the player's edit (with the `SIGN_CHANGE` event);
     * at a block that is no sign the client only shows its editor (a sign sent with
     * `send_block_changes` and `send_sign`) and the edit comes only to packet listeners.
     */
    SoulStatus (*open_sign)(SoulContext *ctx, SoulUuid player, SoulBlockPos pos, SoulBool front);
    /**
     * Since 1.5. When a player played, online or offline (from its saved data, read on
     * the calling thread); `status::NOT_FOUND` for an offline player without saved data
     * (one that never played).
     */
    SoulStatus (*play_times)(SoulPluginId plugin, SoulUuid player, SoulPlayTimes *out);
    /**
     * Since 1.6. Changes the player's profile name and properties (Paper's
     * `setPlayerProfile`; `properties` a JSON array of `{"name", "value", "signature"}`,
     * `textures` carries the skin, as for NPCs): everyone gets the player's tab list entry
     * again and the players that see it see it spawn again with the new skin. Its own
     * client keeps the skin it shows the player in third person until it changes worlds
     * or joins again. Not saved; the UUID stays.
     */
    SoulStatus (*set_profile)(SoulContext *ctx, SoulUuid player, SoulStr name, SoulStr properties);
    /**
     * Since 1.7. Opens the trading screen of the villager or wandering trader `merchant`
     * of the player's world for the player with its offers (Paper's
     * `HumanEntity.openMerchant(villager, force)`): it trades as at the villager, without
     * the interaction's checks, statistic and special prices. With `force` a player
     * trading with it now leaves its screen first. `status::NOT_FOUND` for an unknown
     * player or entity, `status::INVALID_ARGUMENT` for an entity that is no villager or
     * wandering trader, `status::DENIED` when it trades already and `force` is not set.
     */
    SoulStatus (*open_merchant)(SoulContext *ctx, SoulUuid player, SoulUuid merchant, SoulBool force);
    /**
     * Since 1.8. The chunks the player's client has now (sent and not forgotten since),
     * each as `x & 0xffffffff | z << 32` (Paper's `getSentChunkKeys`).
     */
    SoulStatus (*sent_chunks)(SoulContext *ctx, SoulUuid player, const SoulListSink_i64 *out);
    /**
     * Since 1.9. Where an online player is, from any thread and without waiting for its
     * world: what the world published at the end of its last tick (at most one tick
     * old). For threads off the tick such as a voice chat's audio or a web map's HTTP
     * threads. `status::NOT_FOUND` for a player that is not online or not in a world
     * yet.
     */
    SoulStatus (*position)(SoulPluginId plugin, SoulUuid player, SoulPlayerPosition *out);
    /**
     * Since 1.9. `position` of every online player that is in a world, in one call.
     */
    SoulStatus (*positions)(SoulPluginId plugin, const SoulListSink_PlayerPosition *out);
    /**
     * Since 1.10. The name chat messages show for the player (Bukkit's display name,
     * `Player.displayName`): its chat, `/me`, `/say`, `/msg` (as sender and target) and
     * `/teammsg` bind it instead of its name in its team's format; death, advancement and
     * join messages keep that. An empty text shows its name again. Not saved; gone when
     * the player leaves.
     */
    SoulStatus (*set_display_name)(SoulPluginId plugin, SoulUuid player, SoulText name);
    /**
     * Since 1.11. The properties of an online player's profile (Paper's
     * `getPlayerProfile().getProperties()`): a JSON array of `{"name", "value",
     * "signature"}` (no `signature` for unsigned ones, `[]` for none), the format
     * `set_profile` takes and shows at once. `textures` carries the skin from the
     * session server or the proxy. `status::NOT_FOUND` for a player that is not online.
     */
    SoulStatus (*profile_properties)(SoulPluginId plugin, SoulUuid player, SoulStrBuf *out);
    /**
     * Since 1.12. Reads the online player's saved data again over it (Paper's
     * `Player.loadData`, `Entity.load` of its data file, after the server's queued writes
     * of it): position, motion, on-ground, rotation, game modes, the survival state
     * (health, food, experience, effects, attributes, abilities, respawn point, ...),
     * inventory, equipment, selected slot, ender chest, recipe book, tags and persistent
     * data replace the live ones. Statistics and advancements stay (they are read at the
     * join only), as do open menus with the stack on the cursor, and the player stays in
     * its world. No teleport and no event: the client is not told of the position, so its
     * next move puts the player back where the client has it; one too far from the saved
     * position is corrected to it by the movement check. Nor is it told of the game mode;
     * the other changes it learns as the server's ticks send them. Nothing changes for a
     * player without saved data. Reads the file on the
     * calling thread. `status::NOT_FOUND` for a player not in this world.
     */
    SoulStatus (*load_data)(SoulContext *ctx, SoulUuid player);
    /**
     * Since 1.13. The player's own client sees the player anew (Paper's
     * `CraftPlayer.refreshPlayer`): with `respawn` it first respawns into the same world
     * keeping all data (a new client player, which shows the current profile's skin) and
     * gets its place again (a teleport without event, the player does not move); then,
     * with or without `respawn`, its world's spawn point, difficulty, border, time and
     * weather, its abilities, health, food and experience, inventory
     * and selected slot, effects, operator level and commands, and its vehicle. Without
     * `respawn` it repairs the client after a plugin sent its own respawn packet.
     */
    SoulStatus (*refresh)(SoulContext *ctx, SoulUuid player, SoulBool respawn);
    /**
     * Since 1.14. Writes the online player's data file from its live state now (Paper's
     * `Player.saveData`, `PlayerDataStorage.save`): position, rotation, game mode and
     * what `load_data` reads; statistics and advancements are not part
     * of it. Returns after the data file has been written; while the player's world shares
     * unsaved changes with another world the state goes into the next joint save, which this
     * call requests.
     * `status::NOT_FOUND` for a player not in this world.
     */
    SoulStatus (*save_live)(SoulContext *ctx, SoulUuid player);
    /**
     * Since 1.15. Every player with saved data in the default world
     * (`players/data/<uuid>.dat`, Bukkit's `getOfflinePlayers`), online ones included,
     * in one call; reads the folder, not the files, on the calling thread. `play_times`
     * and `saved_data` tell more of one.
     */
    SoulStatus (*known)(SoulPluginId plugin, const SoulListSink_KnownPlayer *out);
    /**
     * Since 1.16. Sends a chat message the player's client shows as chat of a chat type
     * (Adventure's `sendMessage(message, ChatType.Bound)`): unsigned, decorated by the
     * type's translation with the sender's name and, for types that have one, the
     * target's. `status::NOT_FOUND` for an unknown chat type.
     */
    SoulStatus (*send_chat)(SoulPluginId plugin, SoulUuid player, const SoulChatSpec *chat);
    /**
     * Since 1.16. The player's client removes a signed chat message it shows (Paper's
     * `deleteMessage`): `signature` the message's 256-byte signature.
     * `status::INVALID` for another length.
     */
    SoulStatus (*delete_chat)(SoulPluginId plugin, SoulUuid player, SoulBytes signature);
    /**
     * Since 1.17. Sends the open menu, including the carried stack, again.
     */
    SoulStatus (*resend_inventory)(SoulContext *ctx, SoulUuid player);
    /**
     * Since 1.17. Requests a dead player's respawn through the normal client request path.
     */
    SoulStatus (*request_respawn)(SoulContext *ctx, SoulUuid player);
    /**
     * Since 1.17. Entity the player spectates, `NOT_FOUND` for the player's own view.
     */
    SoulStatus (*spectator_target)(SoulContext *ctx, SoulUuid player, SoulUuid *out);
    /**
     * Since 1.18. Moves a player to another loaded world before returning. Requires an
     * exclusive task. Cancellation or redirection to a different world fails without
     * moving the player. Never queues a move.
     */
    SoulStatus (*move_now)(SoulContext *ctx, SoulUuid player, const SoulLocation *to);
    /**
     * Since 1.19. Online players whose `VISIBLE_BY_DEFAULT` is off, before any
     * viewer-specific overrides. Collected in one call without world access.
     */
    SoulStatus (*hidden_by_default)(SoulPluginId plugin, const SoulListSink_Uuid *out);
    /**
     * Since 1.20. The online player's current item use hand (one of `hand`, -1 if
     * idle). Available in packet callbacks without borrowing the player's world.
     */
    SoulStatus (*item_use_hand)(SoulPluginId plugin, SoulUuid player, int32_t *out);
    /**
     * Since 1.21. A player by name as the server knows it, without a request to the
     * services (Bukkit's `getOfflinePlayerIfCached`): an online player first, else the
     * user cache, operator, whitelist and ban lists (an exact spelling wins); one element,
     * also for a player without saved data. `status::NOT_FOUND` when none knows it.
     */
    SoulStatus (*find_known)(SoulPluginId plugin, SoulStr name, const SoulListSink_KnownPlayer *out);
    /**
     * Since 1.21. Completes a profile by name, UUID or both (an empty name or the zero
     * UUID for none; Paper's `PlayerProfile.complete`): online players and the user cache
     * first; in online mode the account service resolves an unknown name and the session
     * server an unknown UUID and, with `profile_flag::TEXTURES`, the skin. Found names
     * enter the user cache. In offline mode a name gets its offline UUID and nothing is
     * requested. Answers are cached (six hours, ten minutes for unknown accounts) and
     * requests rate-limited for the whole server. The profile is the session server's
     * JSON object: `{"id", "name", "properties"}` with the hyphenated UUID and
     * `properties` as `profile_properties` gives them, the format `set_profile` takes.
     * Waits for the services: call it from a background task or the plugin's own threads;
     * `status::WRONG_OWNER` from another callback unless `profile_flag::CACHED`.
     * `status::NOT_FOUND` for an unknown account (or, cached only, one the server does
     * not know), `status::LIMIT` when rate-limited, `status::ERROR` when the services
     * do not answer, `status::INVALID_ARGUMENT` without name and UUID, for an invalid
     * player name or unknown flags.
     */
    SoulStatus (*lookup_profile)(SoulPluginId plugin, SoulStr name, SoulUuid id, uint32_t flags, SoulStrBuf *out);
    /**
     * Since 1.22. Registers a click callback (Paper's `ClickEvent.callback`) and writes
     * its id: a text whose click event is `{"action":"custom","id":"hybrid:callback/<id>"}`
     * (the id in decimal) runs `run` when a player clicks it, on the player's owner with a
     * read-only view of its world, like a `PLAYER_CUSTOM_CLICK` handler; such clicks fire
     * no `PLAYER_CUSTOM_CLICK`. Ids are not guessable. At most 100000 callbacks per plugin
     * at once (`status::ERROR` beyond).
     */
    SoulStatus (*click_callback)(SoulPluginId plugin, const SoulClickCallbackSpec *spec, uint64_t *out);
    /**
     * Since 1.24. The online player's display name, the name chat messages show (Bukkit's
     * `Player.displayName`), as a JSON text component: what a plugin set with
     * `Players::set_display_name`, else the player's name as plain text, without its
     * team's prefix, suffix and colour. The player list has its own name (`list_name`).
     * `status::NOT_FOUND` for a player that is not online.
     */
    SoulStatus (*display_name)(SoulPluginId plugin, SoulUuid player, SoulStrBuf *out);
    /**
     * Since 1.24. The online player's name in the player list (Bukkit's
     * `Player.playerListName`), as a JSON text component: what a plugin set with
     * `Players::set_list_name`, else the player's name as plain text; clients then show
     * it in its team's format, which is not part of the answer. Independent of
     * `display_name`. `status::NOT_FOUND` for a player that is not online.
     */
    SoulStatus (*list_name)(SoulPluginId plugin, SoulUuid player, SoulStrBuf *out);
};

/**
 * Objectives, scores and teams of the main scoreboard. A holder is a player name or an
 * entity UUID as text. From any thread.
 */
/* Tier: common. */
#define SOUL_SCOREBOARD_NAME "hybrid.scoreboard"
#define SOUL_SCOREBOARD_MAJOR 1
#define SOUL_SCOREBOARD_MINOR 1
struct SoulScoreboard {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Adds an objective: name, criterion (e.g. `dummy`), display name.
     * `status::INVALID_ARGUMENT` when it exists.
     */
    SoulStatus (*objective_add)(SoulPluginId plugin, SoulStr name, SoulStr criterion, SoulText display);
    /**
     * Removes an objective.
     */
    SoulStatus (*objective_remove)(SoulPluginId plugin, SoulStr name);
    /**
     * Shows an objective in a display slot (`display_slot`); an empty name clears it.
     */
    SoulStatus (*objective_display)(SoulPluginId plugin, uint32_t slot, SoulStr name);
    /**
     * A score of a holder in an objective; `status::NOT_FOUND` when it has none.
     */
    SoulStatus (*score)(SoulPluginId plugin, SoulStr objective, SoulStr holder, int32_t *out);
    /**
     * Sets a score.
     */
    SoulStatus (*score_set)(SoulPluginId plugin, SoulStr objective, SoulStr holder, int32_t value);
    /**
     * Resets a holder's score in an objective (empty: in all).
     */
    SoulStatus (*score_reset)(SoulPluginId plugin, SoulStr objective, SoulStr holder);
    /**
     * Adds a team.
     */
    SoulStatus (*team_add)(SoulPluginId plugin, SoulStr name);
    /**
     * Removes a team.
     */
    SoulStatus (*team_remove)(SoulPluginId plugin, SoulStr name);
    /**
     * Puts a holder into a team (leaving its old one).
     */
    SoulStatus (*team_join)(SoulPluginId plugin, SoulStr team, SoulStr holder);
    /**
     * Takes a holder out of its team.
     */
    SoulStatus (*team_leave)(SoulPluginId plugin, SoulStr holder);
    /**
     * Changes a team option (`team_option`): texts as JSON text or plain, the others
     * in their `/team modify` form.
     */
    SoulStatus (*team_set)(SoulPluginId plugin, SoulStr team, uint32_t option, SoulStr value);
    /**
     * The team of a holder; `status::NOT_FOUND` for none.
     */
    SoulStatus (*team_of)(SoulPluginId plugin, SoulStr holder, SoulStrBuf *out);
    /**
     * The teams' names in creation order.
     */
    SoulStatus (*teams)(SoulPluginId plugin, const SoulListSink_Str *out);
    /**
     * A team (one element); `status::NOT_FOUND` for an unknown team.
     */
    SoulStatus (*team)(SoulPluginId plugin, SoulStr name, const SoulListSink_TeamInfo *out);
    /**
     * Every objective. Since 1.1.
     */
    SoulStatus (*objectives)(SoulPluginId plugin, const SoulListSink_ObjectiveInfo *out);
    /**
     * Changes an objective's display name and `render_type`, as `/scoreboard
     * objectives modify`. Since 1.1.
     */
    SoulStatus (*objective_set)(SoulPluginId plugin, SoulStr name, SoulText display, uint32_t render_type);
    /**
     * Sets an objective's `number_format` with its value (JSON text). Since 1.1.
     */
    SoulStatus (*objective_set_format)(SoulPluginId plugin, SoulStr name, uint32_t format, SoulText value);
    /**
     * The scores of an objective. Since 1.1.
     */
    SoulStatus (*scores)(SoulPluginId plugin, SoulStr objective, const SoulListSink_ScoreInfo *out);
    /**
     * Every holder with a score. Since 1.1.
     */
    SoulStatus (*holders)(SoulPluginId plugin, const SoulListSink_Str *out);
    /**
     * Locks or unlocks a score (creating it), as `/scoreboard players enable`. Since 1.1.
     */
    SoulStatus (*score_set_locked)(SoulPluginId plugin, SoulStr objective, SoulStr holder, SoulBool locked);
    /**
     * Sets a score's display name (empty: none), creating it. Since 1.1.
     */
    SoulStatus (*score_set_display)(SoulPluginId plugin, SoulStr objective, SoulStr holder, SoulText display);
    /**
     * Sets a score's `number_format` with its value (JSON text). Since 1.1.
     */
    SoulStatus (*score_set_format)(SoulPluginId plugin, SoulStr objective, SoulStr holder, uint32_t format, SoulText value);
};

/**
 * Custom boss bars. A key is `namespace:path`; without a namespace the plugin's id. From
 * any thread.
 */
/* Tier: common. */
#define SOUL_BOSS_BARS_NAME "hybrid.bossbars"
#define SOUL_BOSS_BARS_MAJOR 1
#define SOUL_BOSS_BARS_MINOR 1
struct SoulBossBars {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Creates a boss bar with a name.
     */
    SoulStatus (*create)(SoulPluginId plugin, SoulStr key, SoulText name);
    /**
     * Removes a boss bar.
     */
    SoulStatus (*remove)(SoulPluginId plugin, SoulStr key);
    /**
     * A boss bar's state.
     */
    SoulStatus (*get)(SoulPluginId plugin, SoulStr key, SoulBossBarState *out);
    /**
     * Changes a boss bar's state.
     */
    SoulStatus (*set)(SoulPluginId plugin, SoulStr key, const SoulBossBarState *state);
    /**
     * Renames a boss bar.
     */
    SoulStatus (*set_name)(SoulPluginId plugin, SoulStr key, SoulText name);
    /**
     * Shows (non-zero) or hides a boss bar for a player.
     */
    SoulStatus (*show)(SoulPluginId plugin, SoulStr key, SoulUuid player, SoulBool shown);
    /**
     * The keys of all custom boss bars (also those of `/bossbar` and of other plugins).
     */
    SoulStatus (*list)(SoulPluginId plugin, const SoulListSink_Str *out);
    /**
     * A boss bar with its name and players (one element); `status::NOT_FOUND` for an
     * unknown key.
     */
    SoulStatus (*info)(SoulPluginId plugin, SoulStr key, const SoulListSink_BossBarInfo *out);
    /**
     * Since 1.1. The boss bar of an entity (a wither's, the ender dragon's of its fight)
     * with its name and players (one element); `status::NOT_FOUND` for an entity
     * without one.
     */
    SoulStatus (*entity_bar)(SoulContext *ctx, SoulUuid entity, const SoulListSink_EntityBarInfo *out);
    /**
     * Since 1.1. Changes the boss bar of an entity. The game changes it on as Vanilla
     * does: the progress follows the entity's health, the players those near it.
     */
    SoulStatus (*set_entity_bar)(SoulContext *ctx, SoulUuid entity, const SoulEntityBarState *state);
    /**
     * Since 1.1. Renames the boss bar of an entity (until the entity is renamed).
     */
    SoulStatus (*set_entity_bar_name)(SoulContext *ctx, SoulUuid entity, SoulText name);
    /**
     * Since 1.1. Shows (non-zero) or hides the boss bar of an entity for a player.
     */
    SoulStatus (*show_entity_bar)(SoulContext *ctx, SoulUuid entity, SoulUuid player, SoulBool shown);
};

/**
 * The server as a whole.
 */
/* Tier: core. */
#define SOUL_SERVER_NAME "hybrid.server"
#define SOUL_SERVER_MAJOR 1
#define SOUL_SERVER_MINOR 12
struct SoulServer {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Tick statistics and player counts.
     */
    SoulStatus (*stats)(SoulPluginId plugin, SoulServerStats *out);
    /**
     * Replaces the server list's message of the day.
     */
    SoulStatus (*set_motd)(SoulPluginId plugin, SoulText motd);
    /**
     * Sends a system message to every player and the log.
     */
    SoulStatus (*broadcast)(SoulPluginId plugin, SoulText message);
    /**
     * Adds an entry to an access list (non-zero `add`) or removes it.
     */
    SoulStatus (*access_set)(SoulPluginId plugin, const SoulAccessEntry *entry, SoulBool add);
    /**
     * Whether a player (or address) is on an access list (0 or 1).
     */
    SoulStatus (*access_get)(SoulPluginId plugin, uint32_t list, SoulUuid player, SoulStr name, SoulBool *out);
    /**
     * The players on an access list (not `IP_BAN` and `WHITELIST_ON`).
     */
    SoulStatus (*access_list)(SoulPluginId plugin, uint32_t list, const SoulListSink_Uuid *out);
    /**
     * Since 1.1. The state of `/tick`: `tick_flag` bits.
     */
    SoulStatus (*tick_state)(SoulPluginId plugin, uint32_t *out);
    /**
     * Since 1.1. Whether the plugin lets the empty server pause
     * (`pause-when-empty-seconds`, Paper's `allowPausing`): it pauses only while no plugin
     * forbids it. Every plugin allows it until it says otherwise.
     */
    SoulStatus (*set_pause_allowed)(SoulPluginId plugin, SoulBool allowed);
    /**
     * Since 1.1. Writes every online player's data file (`PlayerList.saveAll`, Bukkit's
     * `savePlayers`); the writes finish in the players' worlds' next phase.
     */
    SoulStatus (*save_players)(SoulPluginId plugin);
    /**
     * Since 1.1. Whether players who are not whitelisted are kicked when the whitelist
     * changes (`enforce-whitelist`).
     */
    SoulStatus (*whitelist_enforced)(SoulPluginId plugin, SoulBool *out);
    /**
     * Since 1.1. Sets `enforce-whitelist` until the server stops; turned on, players who
     * are not whitelisted are kicked at once while the whitelist is on.
     */
    SoulStatus (*set_whitelist_enforced)(SoulPluginId plugin, SoulBool enforced);
    /**
     * Since 1.1. The spawn protection radius in blocks (`spawn-protection`).
     */
    SoulStatus (*spawn_protection)(SoulPluginId plugin, int32_t *out);
    /**
     * Since 1.1. Sets the spawn protection radius (Bukkit's `setSpawnRadius`) until the
     * server stops; 0 turns it off. `status::INVALID_ARGUMENT` when negative.
     */
    SoulStatus (*set_spawn_protection)(SoulPluginId plugin, int32_t radius);
    /**
     * Since 1.1. The world players respawn in without a bed or anchor
     * (`MinecraftServer.findRespawnDimension`: the world of the respawn data when it is
     * loaded, else the overworld).
     */
    SoulStatus (*respawn_world)(SoulPluginId plugin, SoulWorldHandle *out);
    /**
     * Since 1.2. Always false: the server has no maintenance mode any more (a plugin
     * provides one, e.g. with `PLAYER_LOGIN`).
     */
    /* Tier: extension. */
    SoulStatus (*maintenance)(SoulPluginId plugin, SoulBool *out);
    /**
     * Since 1.2. Unsupported: the server has no maintenance mode any more (a plugin
     * provides one, e.g. with `PLAYER_LOGIN`).
     */
    /* Tier: extension. */
    SoulStatus (*set_maintenance)(SoulPluginId plugin, SoulBool on, SoulStr reason);
    /**
     * Since 1.2. Schedules a restart in `seconds` with a countdown for the players, as
     * `/hybrid restart`: the server saves and exits with `restart.exit-code`. Replaces
     * a scheduled one. Applies with the next tick (after `SERVER_RESTART_SCHEDULE`).
     */
    /* Tier: extension. */
    SoulStatus (*schedule_restart)(SoulPluginId plugin, uint32_t seconds, SoulStr reason);
    /**
     * Since 1.2. Cancels a scheduled restart; whether one was scheduled.
     */
    /* Tier: extension. */
    SoulStatus (*cancel_restart)(SoulPluginId plugin, SoulBool *out);
    /**
     * Since 1.2. Starts a backup of the worlds (`backup.*`), as `/hybrid backup now`;
     * `SERVER_BACKUP_FINISH` tells when it is written. Does nothing while one runs.
     */
    /* Tier: extension. */
    SoulStatus (*start_backup)(SoulPluginId plugin);
    /**
     * Since 1.2. Starts generating every chunk of the square of `2 * radius + 1` chunks
     * around chunk `center_x`, `center_z` of a world, as `/hybrid pregen`, in the
     * background without lag. `status::INVALID_ARGUMENT` for a radius below 1 or above
     * 1875000, `status::LIMIT` when the world has one running.
     */
    /* Tier: extension. */
    SoulStatus (*start_pregen)(SoulPluginId plugin, SoulWorldHandle world, int32_t center_x, int32_t center_z, int32_t radius);
    /**
     * Since 1.2. Cancels the chunk pregeneration of a world; whether one ran.
     */
    /* Tier: extension. */
    SoulStatus (*cancel_pregen)(SoulPluginId plugin, SoulWorldHandle world, SoulBool *out);
    /**
     * Since 1.3. The durations of the last 100 ticks in nanoseconds
     * (`MinecraftServer.tickTimesNanos`, Paper's `getTickTimes`): entry `tick % 100` is
     * that tick's, 0 for a tick that has not run yet.
     */
    SoulStatus (*tick_times)(SoulPluginId plugin, const SoulListSink_i64 *out);
    /**
     * Since 1.4. Sets how many players may be online (`max-players`, Bukkit's
     * `setMaxPlayers`) until the server stops; the server list shows it.
     * `status::INVALID_ARGUMENT` when negative.
     */
    SoulStatus (*set_max_players)(SoulPluginId plugin, int32_t max);
    /**
     * Since 1.4. Sets the seconds without players after which the server pauses
     * (`pause-when-empty-seconds`) until it stops; 0 or less never pauses.
     */
    SoulStatus (*set_pause_when_empty)(SoulPluginId plugin, int32_t seconds);
    /**
     * Since 1.4. Makes `world` the world players respawn in without a bed or anchor
     * (`Server::respawn_world`): the dimension of the respawn data, saved with it.
     */
    SoulStatus (*set_respawn_world)(SoulPluginId plugin, SoulWorldHandle world);
    /**
     * Since 1.4. Sends every player the recipes, tags and advancements anew
     * (Bukkit's `updateResources`).
     */
    SoulStatus (*update_resources)(SoulPluginId plugin);
    /**
     * Since 1.5. Takes the next network id of the server's entity id counter (the one
     * its entities get), for entities a plugin shows with its own packets.
     */
    SoulStatus (*next_entity_id)(SoulPluginId plugin, int32_t *out);
    /**
     * Since 1.5. The ticks `/tick step` still runs while the game is frozen
     * (`frozenTicksToRun`).
     */
    SoulStatus (*frozen_ticks_to_run)(SoulPluginId plugin, int32_t *out);
    /**
     * Since 1.8. The live `BAN` or `IP_BAN` list, one JSON object per entry in list file format.
     */
    SoulStatus (*ban_entries)(SoulPluginId plugin, uint32_t list, const SoulListSink_Str *out);
    /**
     * Since 1.8. The current idle timeout in minutes (zero disables it).
     */
    SoulStatus (*idle_timeout)(SoulPluginId plugin, int32_t *out);
    /**
     * Since 1.8. The level's default game mode id.
     */
    SoulStatus (*default_game_mode)(SoulPluginId plugin, int32_t *out);
    /**
     * Since 1.8. Starts a sprint of positive length and reports whether it interrupted one.
     */
    SoulStatus (*request_sprint)(SoulPluginId plugin, int32_t ticks, SoulBool *out);
    /**
     * Since 1.9. In an exclusive global callback, saves all online players including
     * statistics and advancements. Failure can mean a partial save.
     */
    SoulStatus (*save_players_now)(SoulContext *ctx);
    /**
     * Since 1.10. The figures of the last `ticks` ticks of the server's tick history (at
     * most 6000, the 5 minutes `tps` and `mspt` show) with the milliseconds per tick at
     * `percentile` (0 to 1). `status::INVALID_ARGUMENT` for a percentile outside 0 to 1.
     */
    SoulStatus (*tick_window)(SoulPluginId plugin, uint32_t ticks, double percentile, SoulTickWindowStats *out);
    /**
     * Since 1.11. The Minecraft version and the software the server runs (one element);
     * constant while the server runs.
     */
    SoulStatus (*version)(SoulPluginId plugin, const SoulListSink_ServerVersion *out);
    /**
     * Since 1.11. The server list's message of the day as it is now, as a JSON text
     * component: what a plugin last set with `Server::set_motd`, at once for every
     * plugin (the server list follows with the next tick), else the configured one. What a
     * `SERVER_LIST_PING` handler changes for a single request is not part of it.
     */
    SoulStatus (*motd)(SoulPluginId plugin, SoulStrBuf *out);
    /**
     * Since 1.12. The latest reading of the server's memory and CPU use. Never waits: the
     * first call of any plugin starts the readings, one per second for all plugins, also
     * while the server is paused. The memory is there a moment after that call, `cpu_used`
     * a second later; until then they are -1.
     */
    SoulStatus (*resources)(SoulPluginId plugin, SoulServerResources *out);
};

/**
 * Entities on their owner.
 */
/* Tier: common. */
#define SOUL_ENTITIES_NAME "hybrid.entities"
#define SOUL_ENTITIES_MAJOR 1
#define SOUL_ENTITIES_MINOR 26
struct SoulEntities {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Where the entity is.
     */
    SoulStatus (*location)(SoulContext *ctx, SoulUuid entity, SoulLocation *out);
    /**
     * Its type.
     */
    SoulStatus (*kind)(SoulContext *ctx, SoulUuid entity, SoulKey *out);
    /**
     * Teleports the entity (`teleport_with` without flags); players may go to another
     * world, other entities only within theirs (`move_now` takes them to another).
     */
    SoulStatus (*teleport)(SoulContext *ctx, SoulUuid entity, const SoulLocation *to);
    /**
     * Sets the entity's motion in blocks per tick (at most 10 per axis).
     */
    SoulStatus (*set_velocity)(SoulContext *ctx, SoulUuid entity, SoulVec3 velocity);
    /**
     * Spawns an entity as `/summon` does; writes its UUID.
     */
    SoulStatus (*spawn)(SoulContext *ctx, SoulWorldHandle world, const SoulSpawnSpec *spec, SoulUuid *out);
    /**
     * Removes an entity (not a player).
     */
    SoulStatus (*remove)(SoulContext *ctx, SoulUuid entity);
    /**
     * The entities within a radius of a position, nearest first, of one type
     * (`key::NONE`: any).
     */
    SoulStatus (*near)(SoulContext *ctx, SoulWorldHandle world, SoulVec3 center, double radius, SoulKey kind, const SoulListSink_Uuid *out);
    /**
     * The entities whose bounding box intersects a box (each side at most
     * `entity_limits::MAX_BOX_SIDE`), in the order of the world's entity sections, of
     * one type (`key::NONE`: any).
     */
    SoulStatus (*in_box)(SoulContext *ctx, SoulWorldHandle world, SoulAabb area, SoulKey kind, const SoulListSink_EntityInfo *out);
    /**
     * A property (`prop`).
     */
    SoulStatus (*get)(SoulContext *ctx, SoulUuid entity, uint32_t prop, SoulValue *out);
    /**
     * Changes a property (`prop`).
     */
    SoulStatus (*set)(SoulContext *ctx, SoulUuid entity, uint32_t prop, const SoulValue *value);
    /**
     * The custom name as JSON text; `status::NOT_FOUND` without one.
     */
    SoulStatus (*name)(SoulContext *ctx, SoulUuid entity, SoulStrBuf *out);
    /**
     * Sets the custom name; an empty text removes it.
     */
    SoulStatus (*set_name)(SoulContext *ctx, SoulUuid entity, SoulText name);
    /**
     * The passengers, first the controlling one.
     */
    SoulStatus (*passengers)(SoulContext *ctx, SoulUuid entity, const SoulListSink_Uuid *out);
    /**
     * The vehicle; `status::NOT_FOUND` when it rides nothing.
     */
    SoulStatus (*vehicle)(SoulContext *ctx, SoulUuid entity, SoulUuid *out);
    /**
     * Mounts the entity on a vehicle as `/ride mount` (it leaves its old vehicle); a
     * player may be the vehicle too.
     */
    SoulStatus (*mount)(SoulContext *ctx, SoulUuid entity, SoulUuid vehicle);
    /**
     * Dismounts the entity as `/ride dismount`.
     */
    SoulStatus (*dismount)(SoulContext *ctx, SoulUuid entity);
    /**
     * An attribute of a living entity, e.g. the key of `minecraft:movement_speed`.
     */
    SoulStatus (*attribute)(SoulContext *ctx, SoulUuid entity, SoulKey attribute, SoulAttributeValue *out);
    /**
     * Sets an attribute's base value as `/attribute ... base set`.
     */
    SoulStatus (*set_attribute_base)(SoulContext *ctx, SoulUuid entity, SoulKey attribute, double base);
    /**
     * The modifiers of an attribute, its own then those of a player's equipment.
     */
    SoulStatus (*modifiers)(SoulContext *ctx, SoulUuid entity, SoulKey attribute, const SoulListSink_AttributeModifier *out);
    /**
     * Adds an attribute modifier as `/attribute ... modifier add`.
     */
    SoulStatus (*add_modifier)(SoulContext *ctx, SoulUuid entity, SoulKey attribute, const SoulAttributeModifier *modifier);
    /**
     * Removes an attribute modifier by its id.
     */
    SoulStatus (*remove_modifier)(SoulContext *ctx, SoulUuid entity, SoulKey attribute, SoulStr id);
    /**
     * Gives a living entity an effect.
     */
    SoulStatus (*add_effect)(SoulContext *ctx, SoulUuid entity, const SoulEffectSpec *effect);
    /**
     * Removes an effect (`key::NONE`: all).
     */
    SoulStatus (*remove_effect)(SoulContext *ctx, SoulUuid entity, SoulKey effect);
    /**
     * The entity's data as `/data get entity` shows it, as SNBT.
     */
    SoulStatus (*nbt)(SoulContext *ctx, SoulUuid entity, SoulStrBuf *out);
    /**
     * Merges SNBT into the entity's data as `/data merge entity` (not players).
     */
    SoulStatus (*merge_nbt)(SoulContext *ctx, SoulUuid entity, SoulStr snbt);
    /**
     * A persistent data value (one element); `status::NOT_FOUND` when there is none.
     * Keys are `namespace:path`; without a namespace the plugin's id. Saved with the
     * entity.
     */
    SoulStatus (*data)(SoulContext *ctx, SoulUuid entity, SoulStr key, const SoulListSink_DataValue *out);
    /**
     * Sets a persistent data value (at most `data_limits::MAX_KEYS` keys).
     */
    SoulStatus (*set_data)(SoulContext *ctx, SoulUuid entity, SoulStr key, const SoulDataValue *value);
    /**
     * Removes a persistent data value; OK when there is none.
     */
    SoulStatus (*remove_data)(SoulContext *ctx, SoulUuid entity, SoulStr key);
    /**
     * The persistent data keys.
     */
    SoulStatus (*data_keys)(SoulContext *ctx, SoulUuid entity, const SoulListSink_Str *out);
    /**
     * The players the entity is shown to.
     */
    SoulStatus (*viewers)(SoulContext *ctx, SoulUuid entity, const SoulListSink_Uuid *out);
    /**
     * Since 1.1. Gives a living entity an attribute its type does not have
     * (`Attributable.registerAttribute`) at the attribute's default; writes true, also
     * when it has the attribute already. `status::INVALID_ARGUMENT` for a key that is no
     * attribute.
     */
    SoulStatus (*register_attribute)(SoulContext *ctx, SoulUuid entity, SoulKey attribute, SoulBool *out);
    /**
     * Since 1.2. The entity does an action (`entity_action`); writes what the action
     * says. `status::INVALID_ARGUMENT` for an entity the action is not for.
     */
    SoulStatus (*act)(SoulContext *ctx, SoulUuid entity, const SoulActionSpec *spec, SoulValue *out);
    /**
     * Since 1.3. Hurts the entity as `hurtServer` (Bukkit's `Damageable.damage`): armour,
     * effects, invulnerability and the hurt events as for any damage. Writes whether it
     * was hurt. The causing and direct entities must be in the same world.
     */
    SoulStatus (*damage)(SoulContext *ctx, SoulUuid entity, float amount, const SoulDamageSpec *source, SoulBool *out);
    /**
     * Since 1.11. An action that writes a text (the `entity_action`s marked "for
     * `act_text`"); `status::INVALID_ARGUMENT` for an entity the action is not for.
     */
    SoulStatus (*act_text)(SoulContext *ctx, SoulUuid entity, const SoulActionSpec *spec, SoulStrBuf *out);
    /**
     * Since 1.15. `AttributeMap.getInstance` (Paper's `getAttribute`): creates the living
     * entity's instance of an attribute its type has at its current base, if it has none;
     * from then on the entity's saved data lists it (`attributes`). No events, nothing
     * sent. `status::NOT_FOUND` for an attribute the type does not have.
     */
    SoulStatus (*touch_attribute)(SoulContext *ctx, SoulUuid entity, SoulKey attribute);
    /**
     * Since 1.16. The entity's motion in blocks per tick (`getDeltaMovement`, saved as
     * `Motion`), without reading its whole data.
     */
    SoulStatus (*velocity)(SoulContext *ctx, SoulUuid entity, SoulVec3 *out);
    /**
     * Since 1.17. Several properties of the entity in one call: `out[i]` is what `get`
     * answers for `props[i]`, a value tagged `value_tag::NONE` where the entity has no
     * such property. `out` holds as many entries as `props`.
     * `status::NOT_FOUND` when the entity is gone.
     */
    SoulStatus (*get_many)(SoulContext *ctx, SoulUuid entity, SoulItems_u32 props, SoulItemsMut_Value out);
    /**
     * Since 1.17. `nbt` as binary NBT (an uncompressed compound with an empty name),
     * without formatting text.
     */
    SoulStatus (*nbt_bytes)(SoulContext *ctx, SoulUuid entity, const SoulByteSink *out);
    /**
     * Since 1.17. `merge_nbt` from binary NBT (an uncompressed compound with an empty
     * name).
     */
    SoulStatus (*merge_nbt_bytes)(SoulContext *ctx, SoulUuid entity, SoulBytes nbt);
    /**
     * Since 1.19. Drops count items from a player's inventory slot (0 through 42) as
     * one item entity. The slot must still match expected. A refused spawn leaves the slot
     * unchanged. Until 1.25 the item in the spawn data must match the requested part;
     * since 1.26 it may be another one, which drops in place of the items taken, and a
     * handler of the spawn may change it too.
     */
    SoulStatus (*drop_slot)(SoulContext *ctx, SoulUuid player, uint32_t slot, SoulItemStack expected, uint32_t count, const SoulSpawnSpec *spec, SoulUuid *out);
    /**
     * Since 1.20. Finalize a mob outside the world. The caller owns the returned
     * handle until `spawn_prepared` or `discard_prepared`. No spawn event yet.
     */
    SoulStatus (*prepare_mob)(SoulContext *ctx, SoulWorldHandle world, SoulKey kind, SoulVec3 pos, uint64_t *out);
    /**
     * Since 1.20. Consume the prepared mob before firing the spawn event. The spec
     * must name the same kind and a UUID, and may supply additional data but no passengers.
     */
    SoulStatus (*spawn_prepared)(SoulContext *ctx, SoulWorldHandle world, uint64_t draft, const SoulSpawnSpec *spec, SoulUuid *out);
    /**
     * Since 1.20. Forget an unspawned mob.
     */
    SoulStatus (*discard_prepared)(SoulPluginId plugin, uint64_t draft);
    /**
     * Since 1.20. Read `HEALTH`, `MAX_HEALTH`, `INVISIBLE`, `PERSISTENT` or `SAVED` (flags as zero or one).
     */
    SoulStatus (*prepared_property)(SoulPluginId plugin, uint64_t draft, uint32_t prop, double *out);
    /**
     * Since 1.20. Set HEALTH, INVISIBLE, PERSISTENT or SAVED.
     */
    SoulStatus (*set_prepared_property)(SoulPluginId plugin, uint64_t draft, uint32_t prop, double value);
    /**
     * Since 1.20. The base and effective value of an attribute of the mob.
     */
    SoulStatus (*prepared_attribute)(SoulPluginId plugin, uint64_t draft, SoulKey attribute, SoulAttributeValue *out);
    /**
     * Since 1.20. Set the base of an attribute the mob has.
     */
    SoulStatus (*set_prepared_base)(SoulPluginId plugin, uint64_t draft, SoulKey attribute, double base);
    /**
     * Since 1.20. Copy a slot (main hand, off hand, feet, legs, chest, head, body, saddle).
     */
    SoulStatus (*prepared_slot)(SoulPluginId plugin, uint64_t draft, uint32_t slot, SoulItemStack *out);
    /**
     * Since 1.20. Replace a slot with a copy of the stack, or EMPTY to clear it.
     */
    SoulStatus (*set_prepared_slot)(SoulPluginId plugin, uint64_t draft, uint32_t slot, SoulItemStack stack);
    /**
     * Since 1.20. Prepared fields as an SNBT compound for an entity snapshot.
     */
    SoulStatus (*prepared_data)(SoulPluginId plugin, uint64_t draft, SoulStrBuf *out);
    /**
     * Since 1.21. `in_box` into `found` instead of one push per entity: writes the first
     * entities into `found` and how many there are, more than `found` holds when it was
     * too short (the caller asks again with room for all).
     */
    SoulStatus (*in_box_into)(SoulContext *ctx, SoulWorldHandle world, SoulAabb area, SoulKey kind, SoulItemsMut_EntityInfo found, uint32_t *out);
    /**
     * Since 1.21. Every entity of the world (`ServerLevel.getAllEntities`, without the
     * ones being moved between worlds) of one type (`key::NONE`: any), as
     * `in_box_into` writes them.
     */
    SoulStatus (*all_into)(SoulContext *ctx, SoulWorldHandle world, SoulKey kind, SoulItemsMut_EntityInfo found, uint32_t *out);
    /**
     * Since 1.22. Watches the removal of `entity` (`watch` true) or stops watching it:
     * when it is about to leave its world (removed, dead, unloaded, moved to another
     * world) the server fires its `ENTITY_WORLD_CHANGE` event `REMOVE_FROM_WORLD` also
     * while every handler of the kind rests (`events.set_armed`), and
     * forgets the watch. A layer that keeps the last state of the entities it handed out
     * reads it then. From any thread; a player's removal is never watched. While no entity
     * is watched a removal costs one load.
     */
    SoulStatus (*watch_removal)(SoulPluginId plugin, SoulUuid entity, SoulBool watch);
    /**
     * Since 1.23. Teleports the entity within its world: it gets off its vehicle (unless
     * `flags` keep it), what rides it comes along, and its motion and theirs end except for
     * what `flags` (`teleport_flag`) keep. As for `teleport`, only a player's teleport
     * fires an event.
     */
    SoulStatus (*teleport_with)(SoulContext *ctx, SoulUuid entity, const SoulLocation *to, uint32_t flags);
    /**
     * Since 1.23. Moves the entity (a player too) and what rides it to another loaded
     * world before returning, with `flags` as for `teleport_with`. Where `players.move_now`
     * may be called; `status::DENIED` when it cannot leave, which changes nothing. Its
     * UUID stays, its network id changes.
     */
    SoulStatus (*move_now)(SoulContext *ctx, SoulUuid entity, const SoulLocation *to, uint32_t flags);
    /**
     * Since 1.25. Loads binary NBT (an uncompressed compound with an empty name) as the
     * entity's whole data (`Entity.load`: what it leaves out gets its default), where
     * `merge_nbt_bytes` keeps it. The entity keeps its UUID, its world and what it rides
     * or carries, whatever the compound says; contents it replaces are gone, not dropped.
     * Not players. `status::INVALID_ARGUMENT` for the `id` of another type, nothing
     * changes then.
     */
    SoulStatus (*load_nbt_bytes)(SoulContext *ctx, SoulUuid entity, SoulBytes nbt);
};

/**
 * Mobs' AI and NPCs.
 */
/* Tier: common. */
#define SOUL_AI_NAME "hybrid.ai"
#define SOUL_AI_MAJOR 1
#define SOUL_AI_MINOR 1
struct SoulAi {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The mob's target; `status::NOT_FOUND` for none.
     */
    SoulStatus (*target)(SoulContext *ctx, SoulUuid mob, SoulUuid *out);
    /**
     * Sets the mob's target (`Uuid::NIL` forgets it), with the target event.
     */
    SoulStatus (*set_target)(SoulContext *ctx, SoulUuid mob, SoulUuid target);
    /**
     * Lets the mob walk to a position with a speed modifier (1 normal) by its own path
     * finding; a speed of 0 or less stops it. `status::NOT_FOUND` when no path is found.
     */
    SoulStatus (*navigate)(SoulContext *ctx, SoulUuid mob, SoulVec3 to, double speed);
    /**
     * Makes the mob walk straight towards a point at a speed modifier, for one AI tick,
     * without path finding; a plugin that finds its own paths calls it every tick.
     */
    SoulStatus (*move_to)(SoulContext *ctx, SoulUuid mob, SoulVec3 to, double speed);
    /**
     * The mob's melee attack on an entity (`Mob.doHurtTarget`: its attack damage with its
     * weapon, knockback and enchantments, the attack event), with the swing of its arm;
     * writes whether it hit.
     */
    SoulStatus (*attack)(SoulContext *ctx, SoulUuid mob, SoulUuid target, SoulBool *out);
    /**
     * Adds a plugin goal to the mob; writes its id. Mobs without plugin goals keep
     * Vanilla's goals and random sequence unchanged.
     */
    SoulStatus (*add_goal)(SoulContext *ctx, SoulUuid mob, const SoulGoalSpec *goal, uint64_t *out);
    /**
     * Removes a plugin goal; its `drop` runs.
     */
    SoulStatus (*remove_goal)(SoulContext *ctx, SoulUuid mob, uint64_t goal);
    /**
     * Removes the mob's Vanilla goals (`goal_clear` bits).
     */
    SoulStatus (*clear_goals)(SoulContext *ctx, SoulUuid mob, uint32_t which);
    /**
     * Spawns an NPC and writes its UUID: a mob, or a player NPC that clients see as a
     * player with the spec's profile and tab list entry. It moves with the server's
     * physics; `navigate`, `move_to`, `attack` and entity properties control it. It is
     * never saved and never despawns. `status::INVALID_ARGUMENT` for an unknown or
     * non-living type, a bad name or properties, a UUID in use.
     */
    SoulStatus (*spawn_npc)(SoulContext *ctx, SoulWorldHandle world, const SoulNpcSpec *spec, SoulUuid *out);
    /**
     * Changes a player NPC's profile (name and properties as in `NpcSpec`); its viewers
     * get the player again.
     */
    SoulStatus (*set_npc_profile)(SoulContext *ctx, SoulUuid npc, SoulStr name, SoulStr properties);
    /**
     * Since 1.1. Adds a plugin goal whose functions get a context (`ContextGoalSpec`);
     * writes its id. `remove_goal` removes it.
     */
    SoulStatus (*add_context_goal)(SoulContext *ctx, SoulUuid mob, const SoulContextGoalSpec *goal, uint64_t *out);
    /**
     * Since 1.1. The mob's goals (`MobGoals.getAllGoals`): the goal selector's, then the
     * target selector's, each with its Vanilla goals before its plugin goals.
     * `status::UNSUPPORTED` for brain mobs (villagers, piglins, ...), which act through
     * their brain.
     */
    SoulStatus (*goals)(SoulContext *ctx, SoulUuid mob, const SoulListSink_GoalInfo *out);
    /**
     * Since 1.1. Removes the mob's Vanilla goals with a key from both selectors
     * (`MobGoals.removeGoal(mob, key)`), with its next AI tick (a running one stops then).
     * `status::NOT_FOUND` when it has none with that key.
     */
    SoulStatus (*remove_vanilla_goals)(SoulContext *ctx, SoulUuid mob, SoulKey key);
    /**
     * Since 1.1. Finds a path of the mob to a position with its own navigation
     * (`Pathfinder.findPath(location, radius)`: `createPath` with `reach` as its reach
     * range, 0 to 256) without following it; writes its points. `status::NOT_FOUND` when
     * there is none.
     */
    SoulStatus (*find_path)(SoulContext *ctx, SoulUuid mob, SoulVec3 to, int32_t reach, const SoulListSink_PathPoint *out);
    /**
     * Since 1.1. The path the mob follows (`Pathfinder.getCurrentPath`);
     * `status::NOT_FOUND` when it follows none.
     */
    SoulStatus (*path)(SoulContext *ctx, SoulUuid mob, const SoulListSink_PathPoint *out);
    /**
     * Since 1.1. Bits of `nav_flag` of the mob's navigation.
     */
    SoulStatus (*nav_flags)(SoulContext *ctx, SoulUuid mob, uint32_t *out);
    /**
     * Since 1.1. Sets the bits of `nav_flag` of the mob's navigation.
     */
    SoulStatus (*set_nav_flags)(SoulContext *ctx, SoulUuid mob, uint32_t flags);
    /**
     * Since 1.1. Turns the mob's head towards a point through its look control
     * (`Mob.lookAt(x, y, z, headRotationSpeed, maxHeadPitch)`), for its next tick. A
     * negative speed or pitch takes the mob's own (`getHeadRotSpeed`, `getMaxHeadXRot`).
     */
    SoulStatus (*look_at)(SoulContext *ctx, SoulUuid mob, SoulVec3 at, float yaw_speed, float pitch_max);
};

/**
 * The worlds.
 */
/* Tier: core. */
#define SOUL_WORLDS_NAME "hybrid.worlds"
#define SOUL_WORLDS_MAJOR 1
#define SOUL_WORLDS_MINOR 21
struct SoulWorlds {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The worlds, loaded or not, in index order.
     */
    SoulStatus (*list)(SoulPluginId plugin, const SoulListSink_WorldHandle *out);
    /**
     * What a world is (one element).
     */
    SoulStatus (*info)(SoulPluginId plugin, SoulWorldHandle world, const SoulListSink_WorldInfo *out);
    /**
     * The world of a dimension key or folder name; `status::NOT_FOUND` for none.
     */
    SoulStatus (*find)(SoulPluginId plugin, SoulStr name, SoulWorldHandle *out);
    /**
     * Creates an extra world, or loads it when its folder holds one (which keeps its seed
     * and generator), and writes its handle. It loads in the next global phase (the event
     * `WORLD_LOAD`); until then it is not usable.
     */
    SoulStatus (*create)(SoulPluginId plugin, const SoulWorldCreate *spec, SoulWorldHandle *out);
    /**
     * `create` that opens the world before it returns: an exclusive context can use it at
     * once. Its `WORLD_LOAD` follows in the next global phase. Elsewhere (a world's
     * callback) it is `create`.
     */
    SoulStatus (*open)(SoulContext *ctx, const SoulWorldCreate *spec, SoulWorldHandle *out);
    /**
     * Unloads an extra world in the next global phase, its chunks saved when `save` is
     * non-zero. `status::DENIED` for the default world's dimensions,
     * `status::INVALID_ARGUMENT` while players are in it.
     */
    SoulStatus (*unload)(SoulPluginId plugin, SoulWorldHandle world, SoulBool save);
    /**
     * The time of day in ticks (`/time query daytime` without the modulo).
     */
    SoulStatus (*time)(SoulPluginId plugin, SoulWorldHandle world, int64_t *out);
    /**
     * Sets the time of day (`/time set`).
     */
    SoulStatus (*set_time)(SoulPluginId plugin, SoulWorldHandle world, int64_t time);
    /**
     * The weather: the world's own, or that of the main world while all worlds share it
     * (`worlds.separate-values`).
     */
    SoulStatus (*weather)(SoulPluginId plugin, SoulWorldHandle world, SoulWeatherInfo *out);
    /**
     * Sets the weather (`weather`) for a duration in ticks (-1: Vanilla's random
     * duration), as `/weather`.
     */
    SoulStatus (*set_weather)(SoulPluginId plugin, SoulWorldHandle world, uint32_t weather, int32_t duration_ticks);
    /**
     * A game rule's value as `/gamerule` shows it, by its name (e.g. `keep_inventory`).
     */
    SoulStatus (*game_rule)(SoulPluginId plugin, SoulWorldHandle world, SoulStr rule, SoulStrBuf *out);
    /**
     * Sets a game rule (`true`, `false` or a number).
     */
    SoulStatus (*set_game_rule)(SoulPluginId plugin, SoulWorldHandle world, SoulStr rule, SoulStr value);
    /**
     * The world's spawn: where players without a respawn point appear in it.
     */
    SoulStatus (*spawn)(SoulContext *ctx, SoulWorldHandle world, SoulLocation *out);
    /**
     * Sets the world's spawn (`to.world` is ignored), as `/setworldspawn` there.
     */
    SoulStatus (*set_spawn)(SoulContext *ctx, SoulWorldHandle world, const SoulLocation *to);
    /**
     * The world border.
     */
    SoulStatus (*border)(SoulContext *ctx, SoulWorldHandle world, SoulBorderInfo *out);
    /**
     * Changes the world border as `/worldborder` (clients are told).
     */
    SoulStatus (*set_border)(SoulContext *ctx, SoulWorldHandle world, const SoulBorderInfo *border);
    /**
     * An explosion as TNT makes it.
     */
    SoulStatus (*explode)(SoulContext *ctx, SoulWorldHandle world, const SoulExplosionSpec *spec);
    /**
     * Traces a ray and writes the nearest hit (`kind` `ray_hit::MISS` for none).
     */
    SoulStatus (*raytrace)(SoulContext *ctx, SoulWorldHandle world, const SoulRaySpec *ray, SoulRayHit *out);
    /**
     * The collision boxes of the blocks that intersect `area`, as entities collide with
     * them (Vanilla's `getBlockCollisions`; flags from `collide_flag`: the world
     * border's too, cut to the area). Chunks that are not loaded have none.
     * `status::INVALID_ARGUMENT` for a side longer than `query_limits::MAX_EXTENT`.
     */
    SoulStatus (*collision_boxes)(SoulContext *ctx, SoulWorldHandle world, SoulAabb area, uint32_t flags, const SoulListSink_Aabb *out);
    /**
     * What a box overlaps (`box_hit` bits; flags from `collide_flag`).
     */
    SoulStatus (*box_check)(SoulContext *ctx, SoulWorldHandle world, SoulAabb area, uint32_t flags, uint32_t *out);
    /**
     * Collides a movement of a box as Vanilla's `Entity.collide` does (blocks, the world
     * border, the step up), the same physics the server's own movement check uses.
     */
    SoulStatus (*collide_move)(SoulContext *ctx, SoulWorldHandle world, const SoulMoveQuery *query, SoulMoveResult *out);
    /**
     * Since 1.1. Strikes a lightning bolt at `pos` (`flags` from `lightning_flag`); writes
     * the bolt's UUID.
     */
    SoulStatus (*strike_lightning)(SoulContext *ctx, SoulWorldHandle world, SoulVec3 pos, uint32_t flags, SoulUuid *out);
    /**
     * Since 1.2. The game time (`Level.getGameTime`): ticks the world has run, which
     * `set_time` does not change.
     */
    SoulStatus (*game_time)(SoulContext *ctx, SoulWorldHandle world, int64_t *out);
    /**
     * Since 1.2. How much this tick darkens the sky light (`skyDarken`, 0 to 11: the time
     * of day and the weather).
     */
    SoulStatus (*sky_darken)(SoulContext *ctx, SoulWorldHandle world, int32_t *out);
    /**
     * Since 1.3. The world's view distance in chunks (`World.getViewDistance`): its
     * configured one or the last a plugin set; memory pressure
     * (`performance.overload.memory-percent`) may send less for a while.
     * `status::NOT_FOUND` for a world that is not loaded.
     */
    SoulStatus (*view_distance)(SoulPluginId plugin, SoulWorldHandle world, int32_t *out);
    /**
     * Since 1.3. Sets the world's view distance in chunks, `distance_limits::MIN` to
     * `distance_limits::MAX` (`World.setViewDistance`): the players' chunks follow in
     * the world's next tick and their clients learn it. `status::INVALID_ARGUMENT`
     * outside the limits, `status::NOT_FOUND` for a world that is not loaded.
     */
    SoulStatus (*set_view_distance)(SoulPluginId plugin, SoulWorldHandle world, int32_t distance);
    /**
     * Since 1.3. The world's simulation distance in chunks (`World.getSimulationDistance`):
     * its configured one or the last a plugin set; the overload regulator
     * (`performance.overload`) may tick less for a while. `status::NOT_FOUND` for a
     * world that is not loaded.
     */
    SoulStatus (*simulation_distance)(SoulPluginId plugin, SoulWorldHandle world, int32_t *out);
    /**
     * Since 1.3. Sets the world's simulation distance in chunks, `distance_limits::MIN`
     * to `distance_limits::MAX` (`World.setSimulationDistance`), in the world's next
     * tick. `status::INVALID_ARGUMENT` outside the limits, `status::NOT_FOUND` for a
     * world that is not loaded.
     */
    SoulStatus (*set_simulation_distance)(SoulPluginId plugin, SoulWorldHandle world, int32_t distance);
    /**
     * Since 1.4. Places a tree-like configured feature of the data packs (types `tree`,
     * `huge_fungus`, `huge_red_mushroom`, `huge_brown_mushroom` and `chorus_plant`) at
     * `origin` as a growing sapling does (`ConfiguredFeature.place` on the live world, its
     * blocks set with neighbour updates); `feature_flag::CAPTURE` only answers what it
     * would set. The result lists each block it set once, in order, with its state after;
     * none when it did not place (no soil or room, or a chunk of the 3 × 3 around `origin`
     * is not loaded). `status::NOT_FOUND` for another feature,
     * `status::INVALID_ARGUMENT` for an origin outside the world.
     */
    SoulStatus (*place_feature)(SoulContext *ctx, SoulWorldHandle world, const SoulFeatureSpec *spec, const SoulListSink_FeatureBlock *out);
    /**
     * Since 1.5. The mob cap of a `spawn_category` in a world (Bukkit's
     * `getSpawnLimit`): a plugin's, else the configured one.
     */
    SoulStatus (*spawn_limit)(SoulContext *ctx, SoulWorldHandle world, uint32_t category, int32_t *out);
    /**
     * Since 1.5. Sets the mob cap of a `spawn_category` (Bukkit's `setSpawnLimit`, not
     * saved); a negative limit goes back to the configured one.
     */
    SoulStatus (*set_spawn_limit)(SoulContext *ctx, SoulWorldHandle world, uint32_t category, int32_t limit);
    /**
     * Since 1.5. Ticks between the natural spawn rounds of a `spawn_category` (Bukkit's
     * `getTicksPerSpawns`): a plugin's, else the configured interval; 0 when a plugin
     * turned the category off.
     */
    SoulStatus (*ticks_per_spawn)(SoulContext *ctx, SoulWorldHandle world, uint32_t category, int32_t *out);
    /**
     * Since 1.5. Sets the ticks between natural spawn rounds of a `spawn_category`
     * (Bukkit's `setTicksPerSpawns`, not saved): 0 spawns none of it, a negative value
     * goes back to the configured interval.
     */
    SoulStatus (*set_ticks_per_spawn)(SoulContext *ctx, SoulWorldHandle world, uint32_t category, int32_t ticks);
    /**
     * Since 1.5. The `spawn_flag` bits of what natural spawning spawns in a world.
     */
    SoulStatus (*spawn_flags)(SoulContext *ctx, SoulWorldHandle world, uint32_t *out);
    /**
     * Since 1.5. Sets what natural spawning spawns (Bukkit's `setSpawnFlags`, not saved);
     * the difficulty and the game rules still apply.
     */
    SoulStatus (*set_spawn_flags)(SoulContext *ctx, SoulWorldHandle world, uint32_t flags);
    /**
     * Since 1.5. Whether the world's generation settings ask for a bonus chest
     * (`world_gen_settings.dat`'s `bonus_chest`).
     */
    SoulStatus (*bonus_chest)(SoulContext *ctx, SoulWorldHandle world, SoulBool *out);
    /**
     * Since 1.5. A game event at `pos` (`Level.gameEvent`: vibrations, sculk, wardens),
     * caused by the entity `source` of this world (`Uuid::NIL`: none).
     * `status::NOT_FOUND` for an unknown event (`minecraft:game_event`).
     */
    SoulStatus (*game_event)(SoulContext *ctx, SoulWorldHandle world, SoulKey event, SoulVec3 pos, SoulUuid source);
    /**
     * Since 1.5. The nearest structure of `structure` (a structure id or `#tag`) within
     * `radius` chunks of `from`, as `/locate structure` finds it; `skip_known` skips
     * structures found before and marks the one found (an explorer map's search).
     * `status::NOT_FOUND` when there is none, the world generates no structures or the
     * structure is unknown. Since 1.15 `structure` may name several, separated by spaces:
     * one search for all of them (one `STRUCTURES_LOCATE` event).
     */
    SoulStatus (*locate_structure)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos from, SoulStr structure, int32_t radius, SoulBool skip_known, SoulStructureHit *out);
    /**
     * Since 1.5. The state of the world's dragon fight; `status::NOT_FOUND` in a world
     * without one.
     */
    SoulStatus (*dragon_fight)(SoulContext *ctx, SoulWorldHandle world, SoulDragonFightInfo *out);
    /**
     * Since 1.5. An action of the world's dragon fight (`dragon_fight_action`);
     * `status::NOT_FOUND` in a world without one.
     */
    SoulStatus (*dragon_fight_act)(SoulContext *ctx, SoulWorldHandle world, uint32_t action, int64_t arg, SoulBool *out);
    /**
     * Since 1.6. The nearest of the biomes of `search` around its start, as `/locate biome`
     * finds it (`BiomeSource.findClosestBiome3d`; Paper's `locateNearestBiome`).
     * `status::NOT_FOUND` when there is none in reach or the world has no generator;
     * `status::INVALID_ARGUMENT` for a start beyond the world's 30 million blocks.
     */
    SoulStatus (*locate_biome)(SoulContext *ctx, SoulWorldHandle world, const SoulBiomeSearch *search, SoulBiomeHit *out);
    /**
     * Since 1.8. A property of the world (`world_prop`).
     */
    SoulStatus (*prop)(SoulContext *ctx, SoulWorldHandle world, uint32_t prop, SoulValue *out);
    /**
     * Since 1.8. Sets a property of the world (`world_prop`).
     */
    SoulStatus (*set_prop)(SoulContext *ctx, SoulWorldHandle world, uint32_t prop, const SoulValue *value);
    /**
     * Since 1.8. Where lightning near `pos` strikes (`findLightningTargetAround`: a
     * lightning rod in reach, else a living entity under the open sky in reach, else the
     * top of the column), a `value_tag::VEC3` block position; with `rod_only` only a
     * rod, none without one. Uses the world's random.
     */
    SoulStatus (*lightning_target)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulBool rod_only, SoulValue *out);
    /**
     * Since 1.8. The plugin data of the world or of the loaded chunk `x`, `z`
     * (`data_scope`): uncompressed NBT with a named root compound, empty without any.
     * `status::NOT_FOUND` for a chunk that is not loaded.
     */
    SoulStatus (*plugin_data)(SoulContext *ctx, SoulWorldHandle world, uint32_t scope, int32_t x, int32_t z, const SoulByteSink *out);
    /**
     * Since 1.8. Replaces that plugin data (an empty compound removes it); saved with the
     * world or the chunk. A chunk's also inside the in-tick events whose world lends its
     * level (block change and fluid flow events included, see the crate docs); the
     * world's there answers `status::WRONG_OWNER`.
     */
    SoulStatus (*set_plugin_data)(SoulContext *ctx, SoulWorldHandle world, uint32_t scope, int32_t x, int32_t z, SoulBytes nbt);
    /**
     * Since 1.8. Where a player with the respawn point `at` (its block position, yaw and
     * pitch; `forced` as `/spawnpoint` sets it) respawns in this world
     * (`findRespawnAndUseSpawnBlock` without using an anchor charge): beside a usable bed
     * or charged anchor, or on a free forced position. `status::NOT_FOUND` when the
     * bed or anchor is gone or the forced position is blocked. Loads the chunks there.
     */
    SoulStatus (*respawn_position)(SoulContext *ctx, SoulWorldHandle world, const SoulLocation *at, SoulBool forced, SoulLocation *out);
    /**
     * Since 1.10. The points of interest within `radius` blocks of `center` (at most
     * `query_limits::MAX_POI_RADIUS`; a square of loaded POI sections, then the
     * distance) that `occupancy` (`poi_occupancy`) accepts, nearest first. Only loaded
     * chunks are searched; no chunk is loaded.
     */
    SoulStatus (*poi)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos center, int32_t radius, uint32_t occupancy, const SoulListSink_PoiHit *out);
    /**
     * Since 1.10. A world clock (`minecraft:world_clock`) as the world sees it;
     * `status::NOT_FOUND` for an unknown clock.
     */
    SoulStatus (*clock)(SoulContext *ctx, SoulWorldHandle world, SoulKey clock, SoulClockInfo *out);
    /**
     * Since 1.10. Sets a world clock's ticks, rate (above 0) and pause as `/time` does;
     * the players get the clock anew. `status::NOT_FOUND` for an unknown clock,
     * `status::INVALID_ARGUMENT` for a rate of 0 or less.
     */
    SoulStatus (*set_clock)(SoulContext *ctx, SoulWorldHandle world, SoulKey clock, const SoulClockInfo *info);
    /**
     * Since 1.10. Whether a naturally generated `structure` (`minecraft:worldgen/structure`)
     * covers `pos` (`StructureManager.getStructureWithPieceAt`: inside one of its
     * pieces), from the structure starts of the loaded chunks (no chunk is loaded or
     * generated); `status::NOT_LOADED` when the chunk at `pos` is not loaded,
     * `status::NOT_FOUND` for an unknown structure.
     */
    SoulStatus (*structure_at)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulStr structure, SoulBool *out);
    /**
     * Since 1.17. Shows particles to the players of the world `to` selects, in one call
     * from any thread (Bukkit's `World.spawnParticle`); where players are comes from what
     * the world published at the end of its last tick (`players.positions`).
     */
    SoulStatus (*particles)(SoulPluginId plugin, SoulWorldHandle world, const SoulParticleSpec *particles, const SoulBroadcast *to);
    /**
     * Since 1.17. Plays a sound to the players of the world `to` selects, in one call from
     * any thread (Bukkit's `World.playSound`), placed as `players.positions` publishes
     * them.
     */
    SoulStatus (*play_sound)(SoulPluginId plugin, SoulWorldHandle world, const SoulSoundSpec *sound, const SoulBroadcast *to);
    /**
     * Since 1.18. Plans a seeded feature on a generator's 3 by 3 chunk area, without
     * touching the live world. `min` is the lowest block corner. `states` contains the
     * numeric block states in generator order (X fastest, then Z, then Y). Returns
     * each position once with its final state, or no blocks if placement failed.
     */
    SoulStatus (*plan_feature)(SoulPluginId plugin, const SoulFeatureSpec *spec, SoulBlockPos min, SoulItems_u32 states, const SoulListSink_FeatureBlock *out);
    /**
     * Since 1.19. Exclusive global callbacks only. Saves this generation without players.
     * Without flush, success confirms acceptance. With flush, it confirms the writes.
     */
    SoulStatus (*save_now)(SoulContext *ctx, SoulWorldHandle world, SoulBool flush);
    /**
     * Since 1.19. Removes this extra world during an exclusive global callback.
     * With save, all writes must succeed first. Failure leaves the world loaded.
     */
    SoulStatus (*unload_now)(SoulContext *ctx, SoulWorldHandle world, SoulBool save);
};

/**
 * Blocks on their owner. States are numeric (`BlockState`); `parse_state` and
 * `state_text` convert them from and to text. Block arrays over a `BlockBox` are indexed
 * `((y - min.y) * size_z + (z - min.z)) * size_x + (x - min.x)`.
 */
/* Tier: common. */
#define SOUL_BLOCKS_NAME "hybrid.blocks"
#define SOUL_BLOCKS_MAJOR 1
#define SOUL_BLOCKS_MINOR 15
struct SoulBlocks {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The state of a text (`minecraft:stone`, `minecraft:oak_log[axis=x]`).
     */
    SoulStatus (*parse_state)(SoulPluginId plugin, SoulStr text, SoulBlockState *out);
    /**
     * The text of a state, e.g. `minecraft:oak_log[axis=y]`.
     */
    SoulStatus (*state_text)(SoulPluginId plugin, SoulBlockState state, SoulStrBuf *out);
    /**
     * The block type of a state.
     */
    SoulStatus (*state_type)(SoulPluginId plugin, SoulBlockState state, SoulKey *out);
    /**
     * The state at a position; `status::NOT_LOADED` outside loaded chunks.
     */
    SoulStatus (*get)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulBlockState *out);
    /**
     * Sets a state (`mode` from `set_mode`); writes whether the block changed.
     */
    SoulStatus (*set)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulBlockState state, uint32_t mode, SoulBool *out);
    /**
     * The states of a box into `out` (its volume, at most
     * `block_limits::MAX_BOX_VOLUME`); `block_state::NONE` outside loaded chunks.
     */
    SoulStatus (*get_box)(SoulContext *ctx, SoulWorldHandle world, SoulBlockBox area, SoulItemsMut_BlockState out);
    /**
     * Sets the states of a box (its volume, in array order); entries of
     * `block_state::NONE` and positions outside loaded chunks are skipped. Writes how
     * many blocks changed.
     */
    SoulStatus (*set_box)(SoulContext *ctx, SoulWorldHandle world, SoulBlockBox area, SoulItems_BlockState states, uint32_t mode, uint64_t *out);
    /**
     * The block entity as `/data get block` shows it, as SNBT; `status::NOT_FOUND`
     * without one.
     */
    SoulStatus (*entity_nbt)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulStrBuf *out);
    /**
     * Merges SNBT into a block entity as `/data merge block`; persistent data
     * (`PublicBukkitValues`) and other servers' keys replace the old value instead (an
     * empty compound removes it). Since 1.5 a beacon reads Paper's `Paper.Range` (its
     * effect range in blocks; negative: Vanilla's) and a beehive Paper's
     * `Bukkit.MaxEntities` (how many bees it holds, 3 in Vanilla) from these keys.
     */
    SoulStatus (*merge_entity_nbt)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulStr snbt);
    /**
     * The biome at a position.
     */
    SoulStatus (*biome)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulKey *out);
    /**
     * Sets the biome of a box as `/fillbiome` (loaded chunks; clients get the chunks
     * again).
     */
    SoulStatus (*set_biome)(SoulContext *ctx, SoulWorldHandle world, SoulBlockBox area, SoulKey biome);
    /**
     * The sky and block light at a position.
     */
    SoulStatus (*light)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulLight *out);
    /**
     * Since 1.1. Destroys the block as Vanilla's `destroyBlock`: it becomes the fluid it
     * holds; `flags` from `destroy_flag`. The loot is rolled with `tool`
     * (`item_stack::EMPTY`: none) and `breaker` (nil: none), without a drop event.
     * Writes whether the block changed; air does not.
     */
    SoulStatus (*destroy)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulItemStack tool, SoulUuid breaker, uint32_t flags, SoulBool *out);
    /**
     * Since 1.1. The loot the block would drop when broken with `tool` by `breaker`
     * (`Block.getDrops`), rolled once with a random of its own; nothing changes. A breaker
     * that is not in this world counts as one the loot knows nothing about.
     */
    SoulStatus (*drops)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulItemStack tool, SoulUuid breaker, const SoulListSink_ItemStack *out);
    /**
     * Since 1.1. A redstone signal at `pos` (`signal_kind`; `face` from `face`,
     * ignored by `DIRECT_TO` and `NEIGHBOR`), 0 to 15.
     */
    SoulStatus (*signal)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, uint32_t face, uint32_t kind, uint32_t *out);
    /**
     * Since 1.1. Bone meal on the block (`BoneMealItem.applyBonemeal` without an item or a
     * player; `face` from `face` for water plants): writes whether it was used.
     */
    SoulStatus (*bone_meal)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, uint32_t face, SoulBool *out);
    /**
     * Since 1.1. Runs one tick of the block now (`tick_kind`).
     */
    SoulStatus (*tick_block)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, uint32_t kind);
    /**
     * Since 1.2. Whether `state` could stay at `pos` (`BlockState.canSurvive`: its
     * support), as Bukkit's `Block.canPlace` asks; nothing changes.
     */
    SoulStatus (*can_survive)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulBlockState state, SoulBool *out);
    /**
     * Since 1.2. Rings the bell at `pos` (`BellBlock.attemptToRing`): `entity` rings it
     * (nil: none), `face` from `face` is the side it is hit on (any other value: the
     * bell's facing). Writes whether it rang; a block that is no bell does not.
     */
    SoulStatus (*ring_bell)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulUuid entity, uint32_t face, SoulBool *out);
    /**
     * Since 1.3. The state of the bell at `pos`; `status::NOT_FOUND` for a block that is
     * no bell.
     */
    SoulStatus (*bell)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulBellState *out);
    /**
     * Since 1.3. Releases the bees of the beehive or bee nest at `pos` as Paper's
     * `releaseBees(state, BEE_RELEASED, true)`: `releaseOccupant` also at night, in rain
     * and with a blocked front. Writes the bees that came out;
     * `status::NOT_FOUND` for a block that is no hive.
     */
    SoulStatus (*release_bees)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, const SoulListSink_Uuid *out);
    /**
     * Since 1.3. The bee `bee` of the same world enters the hive at `pos` as `addOccupant`
     * (it leaves its vehicle, passengers and lead and is saved into the hive). Writes
     * false when the hive is full; `status::NOT_FOUND` for a block that is no hive,
     * `status::INVALID_ARGUMENT` for an entity that is no bee.
     */
    SoulStatus (*add_bee)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulUuid bee, SoulBool *out);
    /**
     * Since 1.4. Whether a face of a state gives a support (`isFaceSturdy` on an empty
     * level; `face` from `face`, `support` from `support_type`).
     */
    SoulStatus (*face_sturdy)(SoulPluginId plugin, SoulBlockState state, uint32_t face, uint32_t support, SoulBool *out);
    /**
     * Since 1.4. The collision boxes of a state at `pos` without an entity
     * (`getCollisionShape`), relative to the block's corner: the random offset of bamboo
     * and pointed dripstone at `pos` included.
     */
    SoulStatus (*state_shape)(SoulPluginId plugin, SoulBlockState state, SoulBlockPos pos, const SoulListSink_Aabb *out);
    /**
     * Since 1.5. A dispenser or dropper dispenses once as on a redstone pulse
     * (`dispenseFrom`, Bukkit's `Dispenser.dispense` and `Dropper.drop`); false for
     * another block.
     */
    SoulStatus (*dispense)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulBool *out);
    /**
     * Since 1.5. The song of the jukebox at `pos` stops (`JukeboxSongPlayer.stop`); its
     * disc stays in. False for another block or a jukebox that plays nothing.
     */
    SoulStatus (*stop_jukebox)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulBool *out);
    /**
     * Since 1.5. The part of the block at `pos` the player `player` of this world breaks
     * per tick (`getDestroyProgress`, Bukkit's `Block.getBreakSpeed`): its main hand,
     * equipment, mining attributes, effects, water and ground.
     */
    SoulStatus (*destroy_progress)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulUuid player, float *out);
    /**
     * Since 1.5. Whether the block at `pos` suffocates entities in it
     * (`BlockState.isSuffocating`).
     */
    SoulStatus (*is_suffocating)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulBool *out);
    /**
     * Since 1.6. A property of the block position (`block_prop`);
     * `status::INVALID_ARGUMENT` where the block has none.
     */
    SoulStatus (*prop)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, uint32_t prop, SoulValue *out);
    /**
     * Since 1.6. Sets a property of the block position (`block_prop`).
     */
    SoulStatus (*set_prop)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, uint32_t prop, const SoulValue *value);
    /**
     * Since 1.7. Runs an action of the block at `pos` (`block_action`); the
     * `Value` it wrote. `status::NOT_LOADED` outside loaded chunks.
     */
    SoulStatus (*act)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, const SoulBlockActionSpec *spec, SoulValue *out);
    /**
     * Since 1.9. The world's read key: while it stays the same, the world's blocks and
     * its set of loaded chunks stay the same, whatever changes them (ticks, plugins,
     * players, world generation, other threads), so reads made under one key can be kept
     * until it changes. A key that differs says something may have changed, not what.
     */
    SoulStatus (*read_key)(SoulContext *ctx, SoulWorldHandle world, SoulReadKey *out);
    /**
     * Since 1.10. A heightmap of the loaded chunk `chunk_x`, `chunk_z` in one call: for
     * each of its 256 columns (index `x + z * 16` of the chunk's own coordinates) the
     * first Y above the highest matching block (the world's minimum Y for none), as
     * Vanilla's `getHeight` answers; Bukkit's `getHighestBlockYAt` is one less. `out`
     * holds 256 entries. `status::NOT_LOADED` for a chunk that is not loaded.
     */
    SoulStatus (*heights)(SoulContext *ctx, SoulWorldHandle world, int32_t chunk_x, int32_t chunk_z, uint32_t heightmap, SoulItemsMut_i32 out);
    /**
     * Since 1.10. A persistent data value (one element) of the block entity at `pos`;
     * `status::NOT_FOUND` when there is none or no block entity. Keys as for entities;
     * saved with the block entity in `PublicBukkitValues` as Bukkit servers save it, so
     * values of their worlds stay.
     */
    SoulStatus (*data)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulStr key, const SoulListSink_DataValue *out);
    /**
     * Since 1.10. Sets a persistent data value of the block entity at `pos` (no event, no
     * block update); `status::NOT_FOUND` without a block entity.
     */
    SoulStatus (*set_data)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulStr key, const SoulDataValue *value);
    /**
     * Since 1.10. Removes a persistent data value of the block entity at `pos`; OK when
     * there is none.
     */
    SoulStatus (*remove_data)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulStr key);
    /**
     * Since 1.10. The persistent data keys of the block entity at `pos`.
     */
    SoulStatus (*data_keys)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, const SoulListSink_Str *out);
    /**
     * Since 1.10. `entity_nbt` as binary NBT (an uncompressed compound with an empty
     * name), without formatting text.
     */
    SoulStatus (*entity_nbt_bytes)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, const SoulByteSink *out);
    /**
     * Since 1.10. `merge_entity_nbt` from binary NBT (an uncompressed compound with an
     * empty name).
     */
    SoulStatus (*merge_entity_nbt_bytes)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulBytes nbt);
    /**
     * Since 1.12. Commit state and block entity together before physics. False for
     * a type or identity mismatch. A later physics change does not undo success.
     */
    SoulStatus (*update_state)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, const SoulBlockUpdate *spec, SoulBool *out);
    /**
     * Since 1.14. The outline (selection) boxes of a state at `pos` without an entity
     * (`getShape`, Bukkit's `Block.getBoundingBox`), relative to the block's corner: the
     * random offset of flowers and other offset outlines at `pos` included.
     */
    SoulStatus (*state_outline)(SoulPluginId plugin, SoulBlockState state, SoulBlockPos pos, const SoulListSink_Aabb *out);
};

/**
 * Chunks of a world.
 */
/* Tier: common. */
#define SOUL_CHUNKS_NAME "hybrid.chunks"
#define SOUL_CHUNKS_MAJOR 1
#define SOUL_CHUNKS_MINOR 5
struct SoulChunks {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * How far a chunk is loaded (`chunk_state`).
     */
    SoulStatus (*state)(SoulContext *ctx, SoulWorldHandle world, int32_t x, int32_t z, uint32_t *out);
    /**
     * Loads a chunk now, generating it when it never was: the owner waits. It stays loaded
     * only as long as the world keeps it (a ticket keeps it longer).
     */
    SoulStatus (*load)(SoulContext *ctx, SoulWorldHandle world, int32_t x, int32_t z);
    /**
     * Force-loads (non-zero) a chunk or ends it, as `/forceload` (saved with the world).
     */
    SoulStatus (*set_force_loaded)(SoulContext *ctx, SoulWorldHandle world, int32_t x, int32_t z, SoulBool loaded);
    /**
     * Adds (non-zero) or removes the plugin's ticket on a chunk: it stays loaded and
     * ticking while a plugin holds one (not saved; dropped when the plugin is disabled).
     */
    SoulStatus (*set_ticket)(SoulContext *ctx, SoulWorldHandle world, int32_t x, int32_t z, SoulBool held);
    /**
     * Captures a chunk for `capture_nbt`: a full chunk in memory as it is now (a shared
     * copy, cheap), any other its saved record. Writes the capture's handle.
     * `status::INVALID_ARGUMENT` outside the world's coordinate limits.
     */
    /* Tier: extension. */
    SoulStatus (*capture)(SoulContext *ctx, SoulWorldHandle world, int32_t x, int32_t z, uint64_t *out);
    /**
     * Completes a capture: the chunk as Vanilla's chunk NBT, as a region file holds it (a
     * named root with an empty name, uncompressed); `status::NOT_FOUND` for a chunk
     * that was never saved or an unknown handle. Frees the handle, also on failure. From
     * any thread but a world's owner: it may wait for storage.
     */
    /* Tier: extension. */
    SoulStatus (*capture_nbt)(SoulPluginId plugin, uint64_t capture, const SoulByteSink *out);
    /**
     * Reads whole sections of a chunk (`ChunkData`: blocks as palette and indices,
     * biomes, block entities). `status::NOT_LOADED` for a chunk that is not loaded (see
     * `batch_flag::LOAD`), `status::INVALID_ARGUMENT` for a section outside the
     * world's height. A read-only context (an event fired while the world ticks, such as a
     * chunk's load event) reads a chunk that is loaded too; one that `LOAD` would
     * have to load first is `status::WRONG_OWNER` there.
     */
    SoulStatus (*read)(SoulContext *ctx, SoulWorldHandle world, SoulChunkData *data);
    /**
     * Writes whole sections of a chunk (`ChunkData`): blocks, biomes and block entity
     * data. Light and heightmaps are recomputed; players get each changed section once.
     * `status::INVALID_ARGUMENT` for an unknown block state or biome id, a palette index
     * out of range or a section outside the world's height; nothing is written then.
     */
    SoulStatus (*write)(SoulContext *ctx, SoulWorldHandle world, SoulChunkData *data);
    /**
     * `read` from a thread that runs no plugin callback (the plugin's own threads): it is
     * queued to the world's owner, runs between the world's ticks and the call waits.
     * `status::WRONG_OWNER` from a callback (waiting there could deadlock).
     */
    /* Tier: extension. */
    SoulStatus (*read_queued)(SoulPluginId plugin, SoulWorldHandle world, SoulChunkData *data);
    /**
     * `write` from a thread that runs no plugin callback, as `read_queued`.
     */
    /* Tier: extension. */
    SoulStatus (*write_queued)(SoulPluginId plugin, SoulWorldHandle world, SoulChunkData *data);
    /**
     * Loads a chunk without waiting, from any thread (1.1): the world loads it, or
     * generates it with `chunk_request_flag::GENERATE`, in its parallel chunk pipeline
     * like the chunks of its players, and `spec.run` runs on the chunk's owner once the
     * request ended. Writes the request's id. `status::INVALID_ARGUMENT` outside the
     * world's coordinate limits; when refused, `spec.drop` does not run.
     */
    SoulStatus (*request)(SoulPluginId plugin, SoulWorldHandle world, int32_t x, int32_t z, uint32_t flags, const SoulChunkRequestSpec *spec, uint64_t *out);
    /**
     * Since 1.2. Unloads a chunk soon (`World.unloadChunk`): one that no ticket keeps
     * loaded (no player sees it, not force-loaded, no plugin ticket) unloads within the
     * next two ticks instead of after the world's unload delay, its entities and block
     * entities written back first; without `save` its block changes since the last save
     * are not saved. Answers 0 when a ticket keeps it loaded, non-zero otherwise (also for
     * a chunk that is not loaded).
     */
    SoulStatus (*unload)(SoulContext *ctx, SoulWorldHandle world, int32_t x, int32_t z, SoulBool save, SoulBool *out);
    /**
     * Since 1.2. Whether a chunk is force-loaded (`/forceload`, `set_force_loaded`).
     */
    SoulStatus (*is_force_loaded)(SoulContext *ctx, SoulWorldHandle world, int32_t x, int32_t z, SoulBool *out);
    /**
     * Since 1.2. The force-loaded chunks, each packed as Vanilla's `ChunkPos.toLong`: x in
     * the low 32 bits, z in the high ones.
     */
    SoulStatus (*force_loaded)(SoulContext *ctx, SoulWorldHandle world, const SoulListSink_i64 *out);
    /**
     * Since 1.2. Sends a chunk again to the players that see it (`World.refreshChunk`),
     * with their next chunk batch. Answers whether the chunk is loaded.
     */
    SoulStatus (*refresh)(SoulContext *ctx, SoulWorldHandle world, int32_t x, int32_t z, SoulBool *out);
    /**
     * Since 1.3. The structures whose starts reach into a chunk (Bukkit's
     * `Chunk.getStructures`: the chunk's structure references), each with the box of its
     * pieces; only starts in loaded chunks. `status::NOT_LOADED` for a chunk that is not
     * loaded.
     */
    SoulStatus (*structures)(SoulContext *ctx, SoulWorldHandle world, int32_t x, int32_t z, const SoulListSink_StructureRef *out);
    /**
     * Since 1.3. Sets the ticks players spent in a loaded chunk (`InhabitedTime`, which
     * makes local difficulty grow); saved with the chunk. `status::NOT_LOADED` for a
     * chunk that is not loaded, `status::INVALID_ARGUMENT` for a negative time.
     */
    SoulStatus (*set_inhabited_time)(SoulContext *ctx, SoulWorldHandle world, int32_t x, int32_t z, int64_t ticks);
    /**
     * Since 1.3. The light of a loaded chunk: for each section from the bottom up 2048
     * bytes of sky light, then for each section 2048 bytes of block light, as Vanilla's
     * `DataLayer` packs them (index `y << 8 | z << 4 | x`, the low nibble first). Sky
     * light reads as the client reads it (full light above the highest data, none in a
     * world without sky). `status::NOT_LOADED` for a chunk that is not loaded.
     */
    SoulStatus (*light)(SoulContext *ctx, SoulWorldHandle world, int32_t x, int32_t z, const SoulByteSink *out);
    /**
     * Since 1.3. The loaded (full) chunks, packed as `Chunks::force_loaded` packs them.
     */
    SoulStatus (*loaded)(SoulContext *ctx, SoulWorldHandle world, const SoulListSink_i64 *out);
    /**
     * Since 1.4. `capture` of many chunks from a thread that runs no plugin callback (a
     * map renderer's threads): one task on the world's owner captures every chunk of
     * `chunks` (packed as `Chunks::force_loaded` packs them) between its ticks, the
     * call waits and writes one capture handle per chunk to `out`, which has the same
     * length. Complete each with `capture_nbt` (on any thread, in parallel) or free it
     * with `release_capture`. At most `chunk_limits::MAX_CAPTURE_BATCH` chunks
     * (`status::LIMIT`); `status::INVALID_ARGUMENT` for a chunk outside the world's
     * coordinate limits or `out` of another length; `status::WRONG_OWNER` from a
     * callback (waiting there could deadlock). Nothing is captured when it fails.
     */
    /* Tier: extension. */
    SoulStatus (*capture_queued)(SoulPluginId plugin, SoulWorldHandle world, SoulItems_i64 chunks, SoulItemsMut_u64 out);
    /**
     * Since 1.4. Frees a capture without completing it; nothing for an unknown handle.
     */
    /* Tier: extension. */
    SoulStatus (*release_capture)(SoulPluginId plugin, uint64_t capture);
};

/**
 * Item stacks.
 */
/* Tier: common. */
#define SOUL_ITEMS_NAME "hybrid.items"
#define SOUL_ITEMS_MAJOR 1
#define SOUL_ITEMS_MINOR 3
struct SoulItems {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * A new stack of an item type; `status::NOT_FOUND` for an unknown item.
     */
    SoulStatus (*create)(SoulPluginId plugin, SoulKey kind, uint32_t count, SoulItemStack *out);
    /**
     * A stack from SNBT as `/give` writes it (`{id:"minecraft:stone",count:3}`); checked
     * as Vanilla's codec reads it.
     */
    SoulStatus (*from_snbt)(SoulPluginId plugin, SoulStr snbt, SoulItemStack *out);
    /**
     * A stack as SNBT.
     */
    SoulStatus (*to_snbt)(SoulPluginId plugin, SoulItemStack stack, SoulStrBuf *out);
    /**
     * A stack from binary NBT (an uncompressed compound with an empty name, as Vanilla
     * saves stacks).
     */
    SoulStatus (*from_nbt)(SoulPluginId plugin, SoulBytes nbt, SoulItemStack *out);
    /**
     * A stack as binary NBT.
     */
    SoulStatus (*to_nbt)(SoulPluginId plugin, SoulItemStack stack, const SoulByteSink *out);
    /**
     * An independent copy of a stack.
     */
    SoulStatus (*copy)(SoulPluginId plugin, SoulItemStack stack, SoulItemStack *out);
    /**
     * Releases a stack the plugin owns.
     */
    SoulStatus (*release)(SoulPluginId plugin, SoulItemStack stack);
    /**
     * The item type (`key::NONE` for the empty stack).
     */
    SoulStatus (*kind)(SoulPluginId plugin, SoulItemStack stack, SoulKey *out);
    /**
     * The count (0 for the empty stack).
     */
    SoulStatus (*count)(SoulPluginId plugin, SoulItemStack stack, uint32_t *out);
    /**
     * Sets the count; 0 empties the stack.
     */
    SoulStatus (*set_count)(SoulPluginId plugin, SoulItemStack stack, uint32_t count);
    /**
     * Whether two stacks are of the same item with the same components (counts aside).
     */
    SoulStatus (*same)(SoulPluginId plugin, SoulItemStack a, SoulItemStack b, SoulBool *out);
    /**
     * A data component as SNBT, e.g. `minecraft:custom_name`, defaults of the item type
     * included; `status::NOT_FOUND` when the stack has none.
     */
    SoulStatus (*component)(SoulPluginId plugin, SoulItemStack stack, SoulStr name, SoulStrBuf *out);
    /**
     * Sets a data component from SNBT (empty removes it, also a default); the value is
     * checked as Vanilla's codec reads it.
     */
    SoulStatus (*set_component)(SoulPluginId plugin, SoulItemStack stack, SoulStr name, SoulStr snbt);
    /**
     * A persistent data value (one element), stored in `minecraft:custom_data`
     * (`PublicBukkitValues`); `status::NOT_FOUND` when there is none. Keys as for
     * entities.
     */
    SoulStatus (*data)(SoulPluginId plugin, SoulItemStack stack, SoulStr key, const SoulListSink_DataValue *out);
    /**
     * Sets a persistent data value.
     */
    SoulStatus (*set_data)(SoulPluginId plugin, SoulItemStack stack, SoulStr key, const SoulDataValue *value);
    /**
     * Removes a persistent data value; OK when there is none.
     */
    SoulStatus (*remove_data)(SoulPluginId plugin, SoulItemStack stack, SoulStr key);
    /**
     * The persistent data keys.
     */
    SoulStatus (*data_keys)(SoulPluginId plugin, SoulItemStack stack, const SoulListSink_Str *out);
    /**
     * Since 1.1. A copy of `stack` enchanted as an enchanting table at `levels` levels
     * does (`EnchantmentHelper.enchantItem`: a book becomes an enchanted book) with a
     * random of `seed`; `treasure` draws from every enchantment, else from
     * `#minecraft:in_enchanting_table`. An item that takes no enchantment stays as it is.
     */
    SoulStatus (*enchant_with_levels)(SoulPluginId plugin, SoulItemStack stack, int32_t levels, SoulBool treasure, int64_t seed, SoulItemStack *out);
    /**
     * Since 1.1. A copy of `stack` damaged by `amount` as `hurtAndBreak` damages it: the
     * enchantments' `item_damage` effects (Unbreaking) first, the empty stack when it
     * breaks; `infinite` for an owner with infinite materials (creative players), which
     * damages nothing.
     */
    SoulStatus (*damage_item)(SoulPluginId plugin, SoulItemStack stack, int32_t amount, SoulBool infinite, SoulItemStack *out);
    /**
     * Since 1.1. The ticks a furnace burns the stack as fuel (`FuelValues.burnDuration`),
     * 0 for no fuel.
     */
    SoulStatus (*fuel_ticks)(SoulPluginId plugin, SoulItemStack stack, int32_t *out);
    /**
     * Since 1.2. The components the stack sets or removes against its item type's
     * defaults, as binary NBT (an uncompressed compound with an empty name) as Vanilla
     * saves a stack's `components`: a removed default as an empty compound under
     * `!name`. An empty compound for a stack with only defaults.
     */
    SoulStatus (*components)(SoulPluginId plugin, SoulItemStack stack, const SoulByteSink *out);
    /**
     * Since 1.2. Replaces all components the stack sets or removes with those of `nbt`
     * (as `components` writes them); checked as Vanilla's codec reads them, nothing
     * changes on an error.
     */
    SoulStatus (*set_components)(SoulPluginId plugin, SoulItemStack stack, SoulBytes nbt);
    /**
     * Since 1.2. Puts a component back to its item type's default (set or removed
     * before); `set_component` with an empty text removes it instead.
     */
    SoulStatus (*reset_component)(SoulPluginId plugin, SoulItemStack stack, SoulStr name);
    /**
     * Since 1.3. The length in bytes of the stack at the start of `wire` in the network
     * form the server sends (`ItemStack.OPTIONAL_STREAM_CODEC`: count, item, component
     * patch); `status::INVALID` when `wire` starts with no such stack.
     */
    SoulStatus (*wire_len)(SoulPluginId plugin, SoulBytes wire, uint32_t *out);
    /**
     * Since 1.3. A stack from its network form (`wire` holds exactly one stack, as
     * `wire_len` measures it); the empty stack for count 0.
     */
    SoulStatus (*from_wire)(SoulPluginId plugin, SoulBytes wire, SoulItemStack *out);
    /**
     * Since 1.3. A stack in the network form the server sends.
     */
    SoulStatus (*to_wire)(SoulPluginId plugin, SoulItemStack stack, const SoulByteSink *out);
};

/**
 * Items of entities and menus. Slots of entities are named as `/item` names them
 * (`container.0`, `weapon.mainhand`, `armor.head`, `enderchest.3`, ...); slots of menus
 * are numbered as click events report them.
 */
/* Tier: common. */
#define SOUL_INVENTORIES_NAME "hybrid.inventories"
#define SOUL_INVENTORIES_MAJOR 1
#define SOUL_INVENTORIES_MINOR 9
struct SoulInventories {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * A copy of the stack in a slot of an entity (the empty stack for an empty slot).
     */
    SoulStatus (*slot)(SoulContext *ctx, SoulUuid holder, SoulStr slot, SoulItemStack *out);
    /**
     * Puts a copy of a stack into a slot of an entity (`item_stack::EMPTY` clears it).
     */
    SoulStatus (*set_slot)(SoulContext *ctx, SoulUuid holder, SoulStr slot, SoulItemStack stack);
    /**
     * Gives a player a copy of a stack as `/give` does (what does not fit drops).
     */
    SoulStatus (*give)(SoulContext *ctx, SoulUuid player, SoulItemStack stack);
    /**
     * Opens a plugin menu for a player (its old menu closes) and writes the container id.
     * Clicks fire `INVENTORY_CLICK` marked as a plugin menu; uncancelled clicks move items
     * as in a chest.
     */
    SoulStatus (*open_menu)(SoulContext *ctx, SoulUuid player, const SoulMenuSpec *spec, uint32_t *out);
    /**
     * A copy of the stack in a slot of the player's open menu (any menu).
     */
    SoulStatus (*menu_slot)(SoulContext *ctx, SoulUuid player, uint32_t slot, SoulItemStack *out);
    /**
     * Puts a copy of a stack into a slot of the player's open menu.
     */
    SoulStatus (*set_menu_slot)(SoulContext *ctx, SoulUuid player, uint32_t slot, SoulItemStack stack);
    /**
     * Closes the player's open menu.
     */
    SoulStatus (*close_menu)(SoulContext *ctx, SoulUuid player);
    /**
     * Since 1.1. Creates a container of `size` empty slots (at most 54) that plugin menus
     * show (`MenuSpec::container`): every viewer's menu shows and changes the same slots,
     * and they stay when the menus close. Returns its handle; it lives until released.
     */
    SoulStatus (*create_container)(SoulPluginId plugin, uint32_t size, uint64_t *out);
    /**
     * Since 1.1. Releases a container: menus open over it keep it until they close.
     */
    SoulStatus (*release_container)(SoulPluginId plugin, uint64_t container);
    /**
     * Since 1.1. A copy of the stack in a slot of a container.
     */
    SoulStatus (*container_slot)(SoulPluginId plugin, uint64_t container, uint32_t slot, SoulItemStack *out);
    /**
     * Since 1.1. Puts a copy of a stack into a slot of a container; the menus over it show
     * it with their next tick. Callable from any thread and inside events.
     */
    SoulStatus (*set_container_slot)(SoulPluginId plugin, uint64_t container, uint32_t slot, SoulItemStack stack);
    /**
     * Since 1.1. The version of a container's slots: it changes with every change, by
     * plugins or by clicks.
     */
    SoulStatus (*container_version)(SoulPluginId plugin, uint64_t container, uint64_t *out);
    /**
     * Since 1.1. Changes the title of the player's open menu (`InventoryView.setTitle`):
     * the screen opens again with it and keeps its slots and cursor.
     */
    SoulStatus (*set_menu_title)(SoulContext *ctx, SoulUuid player, SoulText title);
    /**
     * Since 1.1. A copy of the stack on the player's cursor (in its open menu or its own
     * inventory).
     */
    SoulStatus (*menu_cursor)(SoulContext *ctx, SoulUuid player, SoulItemStack *out);
    /**
     * Since 1.1. Puts a copy of a stack on the player's cursor and sends it.
     */
    SoulStatus (*set_menu_cursor)(SoulContext *ctx, SoulUuid player, SoulItemStack stack);
    /**
     * Since 1.2. A data slot of the player's open menu as its screen shows it
     * (`ContainerData`: a furnace's burn and cook times, an anvil's level cost, an
     * enchanting table's costs and seed, a beacon's levels and powers, ...).
     */
    SoulStatus (*menu_data)(SoulContext *ctx, SoulUuid player, uint32_t index, int32_t *out);
    /**
     * Since 1.2. Changes a data slot of the player's open menu as `ContainerData.set`
     * does (a furnace's or brewing stand's times, a lectern's page, ... go to the block)
     * and sends it with the next tick.
     */
    SoulStatus (*set_menu_data)(SoulContext *ctx, SoulUuid player, uint32_t index, int32_t value);
    /**
     * Since 1.2. The name typed into the player's open anvil menu.
     */
    SoulStatus (*anvil_text)(SoulContext *ctx, SoulUuid player, SoulStrBuf *out);
    /**
     * Since 1.2. The anvil fields of the player's open anvil menu.
     */
    SoulStatus (*anvil)(SoulContext *ctx, SoulUuid player, SoulAnvilState *out);
    /**
     * Since 1.2. Changes the anvil fields of the player's open anvil menu; they count from
     * its next result.
     */
    SoulStatus (*set_anvil)(SoulContext *ctx, SoulUuid player, const SoulAnvilState *state);
    /**
     * Since 1.3. The recipe the result of the player's open crafting table, smithing
     * table or stonecutter comes from (Bukkit's `CraftingInventory.getRecipe`);
     * `status::NOT_FOUND` without one.
     */
    SoulStatus (*menu_recipe)(SoulContext *ctx, SoulUuid player, SoulKey *out);
    /**
     * Since 1.3. The player's open merchant menu; `status::NOT_FOUND` without one.
     */
    SoulStatus (*merchant)(SoulContext *ctx, SoulUuid player, SoulMerchantMenuInfo *out);
    /**
     * Since 1.3. The offers of the player's open plugin merchant (`MenuSpec::offers`) as
     * they are now, uses included, as an SNBT list; `status::NOT_FOUND` without one.
     */
    SoulStatus (*menu_offers)(SoulContext *ctx, SoulUuid player, SoulStrBuf *out);
    /**
     * Since 1.4. `AbstractContainerMenu.broadcastChanges` of the player's open menu (its
     * own inventory without one) now: the changed slots of its inventory fire
     * `INVENTORY_SLOT_CHANGE` and their `inventory_changed` triggers within the call
     * instead of with the player's next tick, which then does not report them again.
     * Nothing changed: no events. `status::NOT_FOUND` for a player not in the world.
     */
    SoulStatus (*broadcast_changes)(SoulContext *ctx, SoulUuid player);
    /**
     * Since 1.5. Moves up to `count` items from slot `from` to slot `to` of an entity in
     * one step and writes how many moved: into an empty slot, or onto a stack of the same
     * item and components up to its maximum stack size; 0 when nothing fits. Nothing can
     * see or interrupt a state between the two slots, so items are never copied or lost
     * (prefer it to `slot` and `set_slot`, which a failure between the calls can turn into
     * a copy). `status::INVALID_ARGUMENT` for one slot twice or a slot the entity lacks.
     */
    SoulStatus (*move_slot)(SoulContext *ctx, SoulUuid holder, SoulStr from, SoulStr to, uint32_t count, uint32_t *out);
    /**
     * Since 1.5. Swaps the stacks of two slots of an entity in one step.
     */
    SoulStatus (*swap_slots)(SoulContext *ctx, SoulUuid holder, SoulStr a, SoulStr b);
    /**
     * Since 1.5. Moves up to `count` items from a slot of an entity into a slot of a
     * container of `create_container` in one step, as `move_slot` does, and writes how many
     * moved. The container is locked meanwhile: no click of a menu over it sees a state
     * between the two.
     */
    SoulStatus (*take_into)(SoulContext *ctx, SoulUuid holder, SoulStr slot, uint64_t container, uint32_t container_slot, uint32_t count, uint32_t *out);
    /**
     * Since 1.6. The number of slots of a holder; `status::NOT_FOUND` when it is gone
     * (or, for `BLOCK` and `BLOCK_ENTITY`, its block is no container or not loaded).
     */
    SoulStatus (*holder_size)(SoulContext *ctx, const SoulHolder *holder, uint32_t *out);
    /**
     * Since 1.6. Copies of the stacks of the slots `first` to `first + out.len - 1` of a
     * holder, as new handles of the plugin (`item_stack::EMPTY` for an empty slot) in
     * one call. Block containers read as they are: a chest whose loot table was not
     * rolled yet reads empty. `status::INVALID_ARGUMENT` for slots beyond the holder.
     */
    SoulStatus (*slots)(SoulContext *ctx, const SoulHolder *holder, uint32_t first, SoulItemsMut_ItemStack out);
    /**
     * Since 1.6. Puts copies of `stacks` into the slots from `first` on in one call, as
     * Vanilla's `Container.setItem` does: a block container first rolls its loot table,
     * a stack is cut to its maximum size, a furnace's input restarts its cooking, a
     * jukebox plays its record, a bookshelf changes its state; then the container
     * `setChanged`s once (comparators read it again, the chunk saves it), as a hopper's
     * transfer. A player's slots and menus are sent. No events.
     * `status::INVALID_ARGUMENT` for slots beyond the holder.
     */
    SoulStatus (*set_slots)(SoulContext *ctx, const SoulHolder *holder, uint32_t first, SoulItems_ItemStack stacks);
    /**
     * Since 1.6. The offers of a merchant: a villager's or wandering trader's (`ENTITY`,
     * as it holds them: none before a player first traded with it) or those of the
     * player's open merchant menu (`MENU`, uses counted as they are now).
     * `status::NOT_FOUND` for no merchant.
     */
    SoulStatus (*offers)(SoulContext *ctx, const SoulHolder *holder, const SoulListSink_MerchantOffer *out);
    /**
     * Since 1.6. Replaces the offers of a villager or wandering trader (`ENTITY`) or of the
     * player's open plugin merchant (`MENU`, `MenuSpec::offers`); players trading with it
     * see the new offers at once, and the result slot of their menu is made again from
     * them. At most 1024 offers.
     */
    SoulStatus (*set_offers)(SoulContext *ctx, const SoulHolder *holder, SoulItems_MerchantOffer offers);
    /**
     * Since 1.7. The most items of one slot of a container block (`BLOCK`,
     * `BLOCK_ENTITY`; Vanilla's `Container.getMaxStackSize`, Bukkit's
     * `Inventory.getMaxStackSize`): what a plugin set, else 99. A double chest reads its
     * first half. `status::UNSUPPORTED` for other holders and for block entities
     * without the setting (hoppers, furnaces, brewing stands, crafters, ...).
     */
    SoulStatus (*holder_max_stack)(SoulContext *ctx, const SoulHolder *holder, uint32_t *out);
    /**
     * Since 1.7. Sets it (Bukkit's `Inventory.setMaxStackSize`, any value): it limits
     * `setItem`, the slots of menus over the container and the comparator signal, as
     * Paper's; hoppers still merge up to the item's own size. Lowering it shortens no
     * stack. Kept in memory only: it is gone when the block entity unloads. Both halves of
     * a double chest. `status::UNSUPPORTED` as for `holder_max_stack`.
     */
    SoulStatus (*set_holder_max_stack)(SoulContext *ctx, const SoulHolder *holder, uint32_t max);
    /**
     * Since 1.8. The slots `first` to `first + out.len - 1` of a holder as
     * `slots` reads them, in one call: a stack without component changes
     * costs no handle (and no release).
     */
    SoulStatus (*slot_contents)(SoulContext *ctx, const SoulHolder *holder, uint32_t first, SoulItemsMut_SlotContent out);
    /**
     * Since 1.8. Writes the slots from `first` on as `set_slots` does.
     * `status::INVALID_ARGUMENT` for an unknown item.
     */
    SoulStatus (*set_slot_contents)(SoulContext *ctx, const SoulHolder *holder, uint32_t first, SoulItems_SlotContent contents);
    /**
     * Since 1.9. A stamp of each stack of a player, without copying one: equal stamps of a
     * slot are equal stacks, so a plugin that keeps a copy of them reads only the slots
     * whose stamp changed. `out[0..41]` are the slots of the inventory (`container.0` to
     * `35`, the armour from the feet up, the off hand), then the cursor, the 4 slots of the
     * crafting grid and the 27 of the ender chest; `out` may be shorter. 0 for a slot that
     * a queued write changes (read it with `slot`). `status::INVALID_ARGUMENT` for a
     * longer `out`.
     */
    SoulStatus (*player_stamps)(SoulContext *ctx, SoulUuid player, SoulItemsMut_u64 out);
};

/**
 * Live menus with an explicit owner independent of the viewer.
 */
/* Tier: common. */
#define SOUL_MENU_TARGETS_NAME "hybrid.menu_targets"
#define SOUL_MENU_TARGETS_MAJOR 1
#define SOUL_MENU_TARGETS_MINOR 2
struct SoulMenuTargets {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The identity of the block entity at this position. Replacement invalidates the identity.
     */
    SoulStatus (*identity)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, uint32_t *out);
    /**
     * Open a validated live binding and return the window id. A trader must be free.
     */
    SoulStatus (*open_target)(SoulContext *ctx, SoulUuid player, const SoulMenuTarget *target, SoulStr name, SoulText title, uint32_t *out);
    /**
     * Close only the given session. A superseded close has no effect.
     */
    SoulStatus (*close_target)(SoulContext *ctx, SoulUuid player, uint64_t session, SoulBool *out);
    /**
     * Opens a binding across worlds in a global callback, with both worlds lent.
     */
    SoulStatus (*open_remote)(SoulContext *ctx, SoulUuid player, const SoulMenuTarget *target, SoulStr name, SoulText title, uint32_t *out);
    /**
     * Closes a cross-world session while the worlds are lent, releasing its owner immediately.
     */
    SoulStatus (*close_remote)(SoulContext *ctx, SoulUuid player, uint64_t session, SoulBool *out);
    /**
     * Since 1.2. What a block's menu does before a player sees it, ahead of
     * `MenuTargets::open_target` with the same target and session, which then does
     * not do it again: asks the block's lock (`MENU_LOCK`) and prepares a crafter's
     * result (`CRAFT_PREPARE`). The menu open now stays open. `false` when the block
     * stays locked; the player was told.
     */
    SoulStatus (*prepare_target)(SoulContext *ctx, SoulUuid player, const SoulMenuTarget *target, SoulStr name, SoulBool *out);
    /**
     * Since 1.2. Whether `item` unlocks the block at `pos`; also `true` for a block
     * without a lock.
     */
    SoulStatus (*unlocks)(SoulContext *ctx, SoulWorldHandle world, SoulBlockPos pos, SoulItemStack item, SoulBool *out);
};

/**
 * Tracks player contributions to virtual inventories, independent of their viewers.
 */
/* Tier: common. */
#define SOUL_MENU_STORAGE_NAME "hybrid.menu_storage"
#define SOUL_MENU_STORAGE_MAJOR 1
#define SOUL_MENU_STORAGE_MINOR 1
struct SoulMenuStorage {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Start tracking player deposits. Existing stacks belong to the plugin.
     */
    SoulStatus (*track)(SoulPluginId plugin, uint64_t container);
    /**
     * Outstanding deposits when no menu holds the container. One line per contribution,
     * with zero-based slot, decimal count and the owner's 32 hexadecimal UUID digits.
     * The caller must retain exclusive ownership until it releases the container.
     */
    SoulStatus (*deposits)(SoulPluginId plugin, uint64_t container, SoulStrBuf *out);
    /**
     * Attach empty fallback storage to an unrestricted block session. A double
     * chest uses one handle per half. Zero denotes an absent second half.
     */
    SoulStatus (*attach)(SoulContext *ctx, SoulUuid player, uint64_t session, uint64_t first, uint64_t second);
    /**
     * Return the entire stack only if it fits. False leaves the inventory unchanged.
     */
    SoulStatus (*restore)(SoulContext *ctx, SoulUuid player, SoulItemStack stack, SoulBool *out);
    /**
     * Commit a saved stack and its unique receipt together before exposing the items.
     * Replaying the last receipt succeeds without adding anything. Finish cleanup
     * before starting another receipt for this player. False means no room.
     */
    SoulStatus (*restore_saved)(SoulContext *ctx, SoulUuid player, SoulItemStack stack, SoulUuid receipt, SoulBool *out);
};

/**
 * Recipes of the data packs and of plugins. Plugin recipes go through the same recipe
 * manager; after a change every player gets the recipes and the recipe book again
 * (changes are applied together at the next tick). A plugin's recipes go when it is
 * disabled. From any thread.
 */
/* Tier: common. */
#define SOUL_RECIPES_NAME "hybrid.recipes"
#define SOUL_RECIPES_MAJOR 1
#define SOUL_RECIPES_MINOR 4
struct SoulRecipes {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The ids of all loaded recipes.
     */
    SoulStatus (*list)(SoulPluginId plugin, const SoulListSink_Str *out);
    /**
     * A recipe (one element); `status::NOT_FOUND` for an unknown id. Special recipes
     * report `recipe_type::UNKNOWN` with their result only.
     */
    SoulStatus (*info)(SoulPluginId plugin, SoulStr key, const SoulListSink_Recipe *out);
    /**
     * Adds a recipe of the plugin (a key without a namespace gets the plugin's id); false
     * when a recipe of that id exists. `status::INVALID_ARGUMENT` for a recipe the
     * recipe manager rejects.
     */
    SoulStatus (*add)(SoulPluginId plugin, const SoulRecipe *recipe, SoulBool *out);
    /**
     * Removes a recipe a plugin added; false when there is none of that id. Since 1.1 also
     * a data pack's recipe (Bukkit's `removeRecipe`), until the server stops; a key
     * without a namespace names the plugin's recipe first, then the `minecraft` one.
     */
    SoulStatus (*remove)(SoulPluginId plugin, SoulStr key, SoulBool *out);
    /**
     * Discovers (non-zero) or forgets a recipe for a player, as `/recipe give` and
     * `/recipe take`; false when it changed nothing.
     */
    SoulStatus (*discover)(SoulContext *ctx, SoulUuid player, SoulStr key, SoulBool discovered, SoulBool *out);
    /**
     * The ids of the recipes a player has discovered.
     */
    SoulStatus (*discovered)(SoulContext *ctx, SoulUuid player, const SoulListSink_Str *out);
    /**
     * Since 1.1. Removes every recipe, the data packs' and the plugins' (Bukkit's
     * `clearRecipes`), until the server stops; recipes added after it stay.
     */
    SoulStatus (*clear)(SoulPluginId plugin);
    /**
     * Since 1.2. Crafts the items of a crafting grid (3 by 3 for 9 items, 2 by 2 for 4, row
     * by row; empty slots as `item_stack::EMPTY`) as a crafting table would in the world
     * (Bukkit's `craftItemResult`): nothing when no recipe matches, else first the result
     * (`assemble`), then for each slot of the grid what stays there after the craft
     * (`getRemainingItems`, e.g. empty buckets). `status::INVALID_ARGUMENT` for a grid of
     * another size. The grid's stacks stay the caller's.
     */
    SoulStatus (*craft)(SoulContext *ctx, SoulWorldHandle world, SoulItems_ItemStack grid, const SoulListSink_ItemStack *out);
    /**
     * Since 1.2. The id of the recipe `Recipes::craft` would use for the grid;
     * `status::NOT_FOUND` when none matches.
     */
    SoulStatus (*craft_recipe)(SoulContext *ctx, SoulWorldHandle world, SoulItems_ItemStack grid, SoulStrBuf *out);
};

/**
 * The advancements of the data packs and the progress of players.
 */
/* Tier: common. */
#define SOUL_ADVANCEMENTS_NAME "hybrid.advancements"
#define SOUL_ADVANCEMENTS_MAJOR 1
#define SOUL_ADVANCEMENTS_MINOR 2
struct SoulAdvancements {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The ids of all advancements.
     */
    SoulStatus (*list)(SoulPluginId plugin, const SoulListSink_Str *out);
    /**
     * An advancement (one element); `status::NOT_FOUND` for an unknown id.
     */
    SoulStatus (*info)(SoulPluginId plugin, SoulStr key, const SoulListSink_AdvancementInfo *out);
    /**
     * A player's progress of an advancement: every criterion.
     */
    SoulStatus (*progress)(SoulContext *ctx, SoulUuid player, SoulStr key, const SoulListSink_CriterionProgress *out);
    /**
     * Since 1.1. Adds an advancement from its JSON (as a data pack's advancement file,
     * read by the same parser); false when one of this id exists, `status::INVALID` for
     * JSON the parser rejects. It stays over `/reload` until `remove`; every online
     * player gets the new tree.
     */
    SoulStatus (*load)(SoulPluginId plugin, SoulStr key, SoulStr json, SoulBool *out);
    /**
     * Since 1.1. Removes an advancement `load` added (false for others and unknown ids);
     * its children leave the tree with it.
     */
    SoulStatus (*remove)(SoulPluginId plugin, SoulStr key, SoulBool *out);
    /**
     * Since 1.2. Shows the player a toast as a completed advancement shows it, without an
     * advancement: an icon, a title and the frame; nothing is saved and no message goes
     * to the chat.
     */
    SoulStatus (*toast)(SoulPluginId plugin, SoulUuid player, const SoulToastSpec *spec);
};

/**
 * Tasks on owners.
 */
/* Tier: core. */
#define SOUL_SCHEDULER_NAME "hybrid.scheduler"
#define SOUL_SCHEDULER_MAJOR 1
#define SOUL_SCHEDULER_MINOR 2
struct SoulScheduler {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Schedules a task; writes its id. From any thread. An `owner::ENTITY` task runs in
     * the world its entity is in when it is due, for every kind of entity; the owner's
     * `world` may be `WorldHandle::NONE`. `status::INVALID_ARGUMENT` for
     * an unknown owner kind or flag, or `task_flag::BETWEEN_TICKS` on a task it does not
     * allow.
     */
    SoulStatus (*schedule)(SoulPluginId plugin, const SoulTaskSpec *spec, uint64_t *out);
    /**
     * Cancels a task; its `drop` runs.
     */
    SoulStatus (*cancel)(SoulPluginId plugin, uint64_t task);
    /**
     * The owner of the calling context (`owner::BACKGROUND` outside of game owners).
     */
    SoulStatus (*current)(SoulContext *ctx, SoulOwner *out);
    /**
     * The owner of an entity: a task on it may touch the entity and follows it between
     * worlds. It names the world of an online player, `WorldHandle::NONE` for others.
     */
    SoulStatus (*of_entity)(SoulPluginId plugin, SoulUuid entity, SoulOwner *out);
    /**
     * Since 1.2. The context of the calling thread for plugin code that runs outside
     * every callback (its own threads and executors, network threads, async events).
     * Owner-bound calls through it reach the subject's world through its owner, which
     * hands the world over at its next safe point while the thread waits. The context
     * stays valid on this thread until the thread ends; a second call answers the same
     * one. Inside a callback, use the callback's context.
     */
    SoulStatus (*thread_ctx)(SoulPluginId plugin, SoulContext **out);
};

/**
 * Packets, plugin channels and transactions.
 */
/* Tier: common. */
#define SOUL_NETWORK_NAME "hybrid.network"
#define SOUL_NETWORK_MAJOR 1
#define SOUL_NETWORK_MINOR 6
struct SoulNetwork {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Adds a packet listener; writes its handle. At any time and from any thread. Packet
     * types without a listener cost the server nothing. Since 1.6
     * `status::INVALID_ARGUMENT` for a filter longer than `network_limits::MAX_FILTER`.
     */
    SoulStatus (*subscribe)(SoulPluginId plugin, const SoulPacketSpec *spec, uint64_t *out);
    /**
     * Removes a packet listener by its handle; calls that are running finish first.
     */
    SoulStatus (*unsubscribe)(SoulPluginId plugin, uint64_t listener);
    /**
     * The id of a packet by its name in a state (`packet_state`) and direction
     * (`packet_direction`), e.g. `set_entity_data`. Ids change between Minecraft
     * versions, names rarely.
     */
    SoulStatus (*packet_id)(SoulPluginId plugin, uint32_t state, uint32_t direction, SoulStr name, int32_t *out);
    /**
     * The name of a packet by its id.
     */
    SoulStatus (*packet_name)(SoulPluginId plugin, uint32_t state, uint32_t direction, int32_t id, SoulStrBuf *out);
    /**
     * The protocol version packet bodies are encoded for.
     */
    SoulStatus (*protocol_version)(SoulPluginId plugin, int32_t *out);
    /**
     * Sends a play packet body (`id` + fields, the server's protocol version) to a player,
     * in order with the server's packets from this thread; flags from `packet_send`.
     */
    SoulStatus (*send)(SoulPluginId plugin, SoulUuid player, SoulBytes body, uint32_t flags);
    /**
     * Feeds a serverbound play packet body into a player's connection as if the client
     * sent it: it passes the packet listeners (unless `packet_send::SKIP_LISTENERS`),
     * the validating decoder and the player's rate limits. `status::INVALID_ARGUMENT`
     * for a body that does not decode, `status::LIMIT` while too many fed packets wait.
     */
    SoulStatus (*receive)(SoulPluginId plugin, SoulUuid player, SoulBytes body, uint32_t flags);
    /**
     * Registers a channel the plugin receives plugin messages on, e.g. `myplugin:sync`
     * (at most `network_limits::MAX_CHANNELS`).
     */
    SoulStatus (*register_channel)(SoulPluginId plugin, SoulStr channel);
    /**
     * Sends a plugin message (custom payload) to a player (at most 1 MiB).
     */
    SoulStatus (*send_plugin_message)(SoulPluginId plugin, SoulUuid player, SoulStr channel, SoulBytes data);
    /**
     * Adds a transaction handler; writes its handle. A transaction is a `ping` with an id
     * from `transaction_id::FIRST` up; its answer reaches the handlers of the plugin that
     * sent it, never the packet listeners or the server.
     */
    SoulStatus (*subscribe_transactions)(SoulPluginId plugin, const SoulTransactionSpec *spec, uint64_t *out);
    /**
     * Removes a transaction handler by its handle; calls that are running finish first.
     */
    SoulStatus (*unsubscribe_transactions)(SoulPluginId plugin, uint64_t handler);
    /**
     * Sends a transaction to a player, in order with the packets sent from this thread, and
     * writes its id. `status::WRONG_PHASE` without a transaction handler.
     */
    SoulStatus (*send_transaction)(SoulPluginId plugin, SoulUuid player, int32_t *out);
    /**
     * Since 1.1. Sends a packet body (`id` + fields, the server's protocol version, of the
     * connection's current `packet_state`) to a connection (`PacketEvent::connection`)
     * in any state from the handshake on, in order with the connection's packets and past
     * the packet listeners: a plugin that answers in the server's place before the login
     * (a protocol translator). `status::NOT_FOUND` for a closed connection,
     * `status::INVALID_ARGUMENT` for an empty or oversized body.
     */
    SoulStatus (*send_connection)(SoulPluginId plugin, uint64_t connection, SoulBytes body, uint32_t flags);
    /**
     * Since 1.1. Feeds a serverbound packet body into a connection as if the client sent
     * it, in the connection's current state (login and configuration included): the server
     * handles it like the client's own, after the packets read before it; past the packet
     * listeners. `status::NOT_FOUND` for a closed connection, `status::LIMIT` while too
     * many fed packets wait.
     */
    SoulStatus (*receive_connection)(SoulPluginId plugin, uint64_t connection, SoulBytes body, uint32_t flags);
    /**
     * Since 1.1. Keeps a connection in the configuration state: the server sends
     * `finish_configuration` only once every hold on it is released (Paper's
     * configuration tasks), at the latest when the configuration times out. A plugin holds
     * a connection at most once. `status::WRONG_PHASE` once the connection has left
     * configuration, `status::NOT_FOUND` for a closed connection.
     */
    SoulStatus (*hold_configuration)(SoulPluginId plugin, uint64_t connection);
    /**
     * Since 1.1. Releases the plugin's hold on a connection; nothing when it holds none.
     */
    SoulStatus (*release_configuration)(SoulPluginId plugin, uint64_t connection);
    /**
     * Since 1.2. Sends a player in play back to configuration (`start_configuration`,
     * as Paper's `reenterConfiguration`); the plugin holds the connection there as with
     * `hold_configuration` until it releases it. `status::WRONG_PHASE` for a player not
     * in play, `status::NOT_FOUND` for one not online.
     */
    SoulStatus (*reconfigure)(SoulPluginId plugin, SoulUuid player);
    /**
     * Since 1.3. Gives a logging-in connection the profile it joins with (an identity
     * plugin such as Floodgate, from a serverbound handshake or login packet listener):
     * the server takes `uuid`, `name` (1 to 16 characters) and `properties` (a JSON array
     * of objects with `name`, `value` and optionally `signature`; empty for none) and
     * sends no encryption request. The profile bypasses Mojang's authentication: the
     * plugin is responsible for checking whom it vouches for. Whitelist, bans and the
     * login event apply as usual. A second call replaces the first.
     * `status::WRONG_PHASE` once the server has handled the login hello, and always
     * while proxy forwarding (Velocity, `BungeeCord`) gives identities;
     * `status::INVALID_ARGUMENT` for a bad name or properties; `status::NOT_FOUND`
     * for a closed connection.
     */
    SoulStatus (*set_login_profile)(SoulPluginId plugin, uint64_t connection, SoulUuid uuid, SoulStr name, SoulStr properties);
    /**
     * Since 1.4. A packet body (`id` + fields, the server's protocol version) of a state
     * (`packet_state`) and direction (`packet_direction`) as its value: a compound
     * with one entry per field, named as in the server's protocol definition (see
     * `docs/plugins-packets.md`). The names stay the same across Minecraft versions;
     * registry ids are entry names, block states `name[property=value]`, items and texts
     * as Vanilla saves them. Binary NBT (a compound with an empty name, as Vanilla saves
     * stacks) or SNBT with `packet_value::SNBT`. Runs on the calling thread without
     * world access, also in packet listeners. `status::UNSUPPORTED` for a packet
     * without a value form, `status::INVALID_ARGUMENT` for a body that does not decode.
     */
    SoulStatus (*decode)(SoulPluginId plugin, uint32_t state, uint32_t direction, SoulBytes body, uint32_t flags, const SoulByteSink *out);
    /**
     * Since 1.4. The body (`id` + fields) of packet `id` of a state and direction from its
     * value (the form of `decode`; fields a packet may leave out can be left out),
     * checked with the server's own decoder. `status::UNSUPPORTED` for a packet without
     * a value form, `status::INVALID_ARGUMENT` for a value that does not fit it.
     */
    SoulStatus (*encode)(SoulPluginId plugin, uint32_t state, uint32_t direction, int32_t id, SoulBytes value, uint32_t flags, const SoulByteSink *out);
    /**
     * Since 1.5. Adds a handler for HTTP requests on the game port (a plugin that serves
     * its resource pack there); writes its handle. From then on the game port tells HTTP
     * apart from Minecraft by the first bytes of a connection; without a handler it does
     * not wait for them. A connection a handler took belongs to its plugin: it stays open
     * when the handler is removed (without further events) and is closed when the plugin
     * is unloaded.
     */
    SoulStatus (*subscribe_http)(SoulPluginId plugin, const SoulHttpSpec *spec, uint64_t *out);
    /**
     * Since 1.5. Removes an HTTP handler by its handle; calls that are running finish
     * first.
     */
    SoulStatus (*unsubscribe_http)(SoulPluginId plugin, uint64_t handler);
    /**
     * Since 1.5. Writes bytes to a connection the plugin took (or is asked about in a
     * `http_event::REQUEST` call), in call order, from any thread.
     * `status::LIMIT` when `http_limits::MAX_BUFFERED` would be exceeded
     * (`http_event::WRITABLE` follows), `status::NOT_FOUND` once it is closed or
     * closing, `status::INVALID_ARGUMENT` for more than `MAX_BUFFERED` bytes at once.
     */
    SoulStatus (*http_write)(SoulPluginId plugin, uint64_t connection, SoulBytes data);
    /**
     * Since 1.5. Closes a connection the plugin took once what was written is sent.
     * `status::NOT_FOUND` once it is closed or closing.
     */
    SoulStatus (*http_close)(SoulPluginId plugin, uint64_t connection);
};

/**
 * Providers of replaceable systems.
 */
/* Tier: common. */
#define SOUL_SLOTS_NAME "hybrid.slots"
#define SOUL_SLOTS_MAJOR 1
#define SOUL_SLOTS_MINOR 15
struct SoulSlots {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Adds a chunk generator (`load` only); `status::ERROR` when the name or the slot is
     * taken.
     */
    SoulStatus (*generator)(SoulPluginId plugin, const SoulGeneratorSpec *spec);
    /**
     * Adds a chunk populator (`load` only; several per server, in load order).
     */
    SoulStatus (*populator)(SoulPluginId plugin, const SoulPopulatorSpec *spec);
    /**
     * Becomes the permission provider (`load` only; one per server).
     */
    SoulStatus (*permissions)(SoulPluginId plugin, SoulPermissionFn provider, const void *user);
    /**
     * Since 1.2. Becomes the server's player data store (`load` only; declare
     * `provides = ["player-data"]`; one per server): the players' data, statistics and
     * advancements are read and written through it instead of the world's files.
     * `status::ERROR` when the slot is taken.
     */
    SoulStatus (*player_data)(SoulPluginId plugin, const SoulPlayerDataSpec *spec);
    /**
     * Since 1.6. Registers a location-aware provider in the same slot as `permissions`.
     */
    SoulStatus (*permissions_with_location)(SoulPluginId plugin, SoulPermissionWithLocationFn provider, const void *user);
    /**
     * Since 1.7. Marks blocks of a generator call's record for post-processing when their
     * chunk becomes full, as Vanilla's generation marks fluids and connecting blocks
     * (`ProtoChunk.markPosForPostProcessing`): a marked fluid schedules its tick (a water
     * source next to air flows), another marked block takes its shape from its neighbours
     * (fences, walls, vines). `chunk` is a record of the `run_step` or `populate` call that
     * runs on the calling thread (not in the biome step); `positions` are absolute, those
     * outside the record's area (its chunks and height) are ignored. Marks of a failed
     * call are dropped. `status::WRONG_PHASE` outside such a call,
     * `status::INVALID_ARGUMENT` for a record of another call.
     */
    SoulStatus (*mark_post_processing)(SoulPluginId plugin, const SoulGenChunk *chunk, SoulItems_BlockPos positions);
    /**
     * Since 1.8. Registers the density function type `<plugin>:<name>` (`load` only), which
     * generators use instead of named density functions of the built-in generator
     * (`GeneratorSpec::densities`); `status::ERROR` when the name is taken.
     */
    SoulStatus (*density_function)(SoulPluginId plugin, const SoulDensityFunctionSpec *spec);
};

/**
 * For plugins that host other plugins.
 *
 * Since 1.1 a plugin can run plugins inside itself as **child plugins** of their own
 * identity: the host treats a child as a plugin for everything it attributes (time in
 * `/hybrid profile`, crash and error state, `/plugins`, the registrations it makes with
 * its id) and drops what it registered when it is removed. The hosting plugin calls into
 * the host with the child's id and passes the contexts the host hands to the child's
 * callbacks; it runs the child's lifecycle itself.
 */
/* Tier: extension. */
#define SOUL_HOSTING_NAME "hybrid.hosting"
#define SOUL_HOSTING_MAJOR 1
#define SOUL_HOSTING_MINOR 3
struct SoulHosting {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Replaces the plugins this plugin hosts (at most
     * `hosting_limits::MAX_HOSTED_PLUGINS`; none clears them), from any thread. On
     * `status::INVALID_ARGUMENT` (bad UTF-8, too long, too many) the previous list stays.
     */
    SoulStatus (*set_hosted)(SoulPluginId plugin, SoulItems_HostedPlugin plugins);
    /**
     * The path of Mojang's server jar of this Minecraft version, checked against the
     * pinned SHA-1; downloaded into the server's cache first when needed, which blocks
     * (call it from `load` or a background thread, never from a tick).
     * `status::ERROR` when the jar cannot be had.
     */
    SoulStatus (*vanilla_server_jar)(SoulPluginId plugin, SoulStrBuf *out);
    /**
     * Reserves `count` (1 to 2^20) consecutive network entity ids from the server's
     * counter and writes the first: ids for entities that exist only in packets a plugin
     * sends, so they never collide with the server's own. From any thread.
     */
    SoulStatus (*reserve_entity_ids)(SoulPluginId plugin, uint32_t count, int32_t *out);
    /**
     * Since 1.1. Adds a child plugin in the state `child_state::LOADING` and writes its
     * id; at most `hosting_limits::MAX_HOSTED_PLUGINS` per plugin, from any thread. Its
     * data folder is `<data_dir>/<id>/` of the hosting plugin. `status::INVALID_ARGUMENT`
     * for a bad or used id.
     */
    SoulStatus (*add_child)(SoulPluginId plugin, const SoulChildPlugin *child, SoulPluginId *out);
    /**
     * Since 1.1. Removes a child: calls that are running finish first, then its handlers,
     * tasks, packet listeners, services and commands are dropped as at an unload (queued
     * tasks never run) and its id is refused from then on. The hosting plugin's removal
     * removes its children.
     */
    SoulStatus (*remove_child)(SoulPluginId plugin, SoulPluginId child);
    /**
     * Since 1.1. Changes the state of a child (`child_state`).
     */
    SoulStatus (*set_child_state)(SoulPluginId plugin, SoulPluginId child, uint32_t state);
    /**
     * Since 1.2. Sets the plugin's hang report, which replaces its earlier one (whose
     * `drop` runs); null clears it. From any thread. When the server stops responding, the
     * watchdog asks every report on a thread of its own at each early warning and at the
     * hard limit (`max-tick-time`) and logs the text (also into the crash details at the
     * hard limit): e.g. the thread dump of a runtime the plugin hosts.
     *
     * `write` runs while the server's threads may hang with locks held: it may only write
     * into `sink`, which is valid during the call; every host function called from it
     * fails with `status::WRONG_OWNER`. The host waits at most 3 seconds for all reports
     * and keeps the first MiB of each; a report still running when the next is due is not
     * asked again meanwhile. `drop` may run on any thread, after the last `write` returned.
     */
    SoulStatus (*set_hang_report)(SoulPluginId plugin, const SoulHangReport *report);
};

/**
 * Bedrock players and forms.
 */
/* Tier: extension. */
#define SOUL_BEDROCK_NAME "hybrid.bedrock"
#define SOUL_BEDROCK_MAJOR 1
#define SOUL_BEDROCK_MINOR 0
struct SoulBedrock {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * What the frontend knows about a player who joined through it (one element);
     * `status::NOT_FOUND` for a Java player or one not online. From any thread.
     */
    SoulStatus (*player)(SoulPluginId plugin, SoulUuid player, const SoulListSink_BedrockPlayer *out);
    /**
     * Sends a form (its JSON as the Bedrock form protocol defines it, with `type` `form`,
     * `modal` or `custom_form`, at most `form_limits::MAX_FORM_JSON` bytes) and writes
     * its id; the answer comes as the event `BEDROCK_FORM_RESPONSE`.
     * `status::NOT_FOUND` for a Java player, `status::INVALID_ARGUMENT` for invalid
     * JSON, `status::LIMIT` when the player has too many open forms. From any thread.
     */
    SoulStatus (*send_form)(SoulPluginId plugin, SoulUuid player, SoulStr json, uint32_t *out);
};

/**
 * Loot tables of the loaded data packs (Vanilla's and those of other packs).
 */
/* Tier: common. */
#define SOUL_LOOT_NAME "hybrid.loot"
#define SOUL_LOOT_MAJOR 1
#define SOUL_LOOT_MINOR 0
struct SoulLoot {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * `LootTable.getRandomItems`: the stacks of a roll of the table `table` (e.g.
     * `minecraft:chests/simple_dungeon`) in a world, split by max stack size; the handles
     * are the plugin's. `status::NOT_FOUND` for an unknown table, an entity of
     * `loot_flag::ENTITY` that is not in the world.
     */
    SoulStatus (*roll)(SoulContext *ctx, SoulWorldHandle world, SoulKey table, const SoulLootParams *params, const SoulListSink_ItemStack *out);
};

/**
 * The raids of a world.
 */
/* Tier: common. */
#define SOUL_RAIDS_NAME "hybrid.raids"
#define SOUL_RAIDS_MAJOR 1
#define SOUL_RAIDS_MINOR 0
struct SoulRaids {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The raids of a world.
     */
    SoulStatus (*list)(SoulContext *ctx, SoulWorldHandle world, const SoulListSink_RaidInfo *out);
    /**
     * The raiders of a raid, every wave; `status::NOT_FOUND` for an unknown raid.
     */
    SoulStatus (*raiders)(SoulContext *ctx, SoulWorldHandle world, uint32_t id, const SoulListSink_Uuid *out);
    /**
     * The heroes of a raid (players who fought in it); `status::NOT_FOUND` for an
     * unknown raid.
     */
    SoulStatus (*heroes)(SoulContext *ctx, SoulWorldHandle world, uint32_t id, const SoulListSink_Uuid *out);
    /**
     * Sets a raid's bad omen level (0 to 5); whether the raid exists.
     */
    SoulStatus (*set_bad_omen)(SoulContext *ctx, SoulWorldHandle world, uint32_t id, uint32_t level, SoulBool *out);
};

/**
 * The server's maps (`filled_map` items name them by their `map_id`).
 */
/* Tier: common. */
#define SOUL_MAPS_NAME "hybrid.maps"
#define SOUL_MAPS_MAJOR 1
#define SOUL_MAPS_MINOR 0
struct SoulMaps {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The state of a map; `status::NOT_FOUND` for an id without map data.
     */
    SoulStatus (*info)(SoulPluginId plugin, int32_t id, SoulMapInfo *out);
    /**
     * Changes a map's state; its holders get the whole map again.
     */
    SoulStatus (*set_info)(SoulPluginId plugin, int32_t id, const SoulMapInfo *info);
    /**
     * A new map of a dimension around a block position as `MapItem.createNewSavedData`
     * (the centre snaps to the scale's grid; `flags`: `map_flag::TRACKING_POSITION`,
     * `map_flag::UNLIMITED_TRACKING`); writes its id.
     */
    SoulStatus (*create)(SoulPluginId plugin, SoulKey dimension, int32_t x, int32_t z, uint32_t scale, uint32_t flags, int32_t *out);
    /**
     * The map's colours (`map_limits::COLORS` map colour ids, row by row) into `out`.
     */
    SoulStatus (*colors)(SoulPluginId plugin, int32_t id, SoulItemsMut_u8 out);
    /**
     * The players the map's updates go to now (carrying it or seeing it in a frame).
     */
    SoulStatus (*holders)(SoulPluginId plugin, int32_t id, const SoulListSink_Uuid *out);
    /**
     * Whether a plugin draws the map (Bukkit's `MapRenderer`s): the server then sends its
     * holders no colours of its own (markers still), the plugin sends its pixels.
     */
    SoulStatus (*set_plugin_drawn)(SoulPluginId plugin, int32_t id, SoulBool drawn);
};

/**
 * Callbacks into a plugin while chunks generate.
 */
/* Tier: common. */
#define SOUL_WORLDGEN_NAME "hybrid.worldgen"
#define SOUL_WORLDGEN_MAJOR 1
#define SOUL_WORLDGEN_MINOR 0
struct SoulWorldgen {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Adds transformers to the structure part whose `STRUCTURE_GENERATE` event the
     * calling handler runs for, after those added before (each gets what the earlier
     * made); `status::WRONG_PHASE` outside such a handler. The part is placed with them
     * unless the event ends cancelled; `drop` is called either way.
     */
    SoulStatus (*transform)(SoulPluginId plugin, const SoulStructureTransformer *spec);
};

/**
 * What only the clients a plugin names see. Every function works from any thread and is
 * sent to a viewer in order with the game's packets; a viewer that is offline is skipped
 * (one named alone: `status::NOT_FOUND`). Handles (bars, boards, fake entities, tab
 * entries) belong to the plugin that made them; the host takes them from every viewer
 * when the plugin releases them or is disabled, and forgets a viewer when it leaves.
 */
/* Tier: common. */
#define SOUL_CLIENT_NAME "hybrid.client"
#define SOUL_CLIENT_MAJOR 1
#define SOUL_CLIENT_MINOR 2
struct SoulClient {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * A boss bar of the plugin, shown to nobody yet; writes its handle.
     */
    SoulStatus (*bar_create)(SoulPluginId plugin, const SoulBarSpec *spec, uint64_t *out);
    /**
     * Changes a boss bar; its viewers see the change.
     */
    SoulStatus (*bar_set)(SoulPluginId plugin, uint64_t bar, const SoulBarSpec *spec);
    /**
     * Shows (non-zero) a boss bar to players or takes it from them. The host shows it
     * again after a reconfiguration.
     */
    SoulStatus (*bar_show)(SoulPluginId plugin, uint64_t bar, SoulItems_Uuid viewers, SoulBool shown);
    /**
     * Takes a boss bar from its viewers and frees its handle.
     */
    SoulStatus (*bar_release)(SoulPluginId plugin, uint64_t bar);
    /**
     * A scoreboard of the plugin (Bukkit's `getNewScoreboard`), shown to nobody yet;
     * writes its handle. Handle 0 names the main scoreboard in `Client::board_show`.
     * Like the main one, a board sends its viewers the objectives that are in a display
     * slot, and every team.
     */
    SoulStatus (*board_create)(SoulPluginId plugin, uint64_t *out);
    /**
     * Adds an objective to a board, or changes the one of that name (its criterion is
     * `dummy`).
     */
    SoulStatus (*board_objective)(SoulPluginId plugin, uint64_t board, const SoulObjectiveSpec *spec);
    /**
     * Removes an objective of a board with its scores.
     */
    SoulStatus (*board_objective_remove)(SoulPluginId plugin, uint64_t board, SoulStr name);
    /**
     * Shows an objective of a board in a display slot (`display_slot` of
     * `hybrid.scoreboard`); an empty name clears the slot.
     */
    SoulStatus (*board_display)(SoulPluginId plugin, uint64_t board, uint32_t slot, SoulStr objective);
    /**
     * Sets a holder's score in an objective of a board.
     */
    SoulStatus (*board_score)(SoulPluginId plugin, uint64_t board, SoulStr objective, SoulStr holder, const SoulScoreSpec *spec);
    /**
     * Resets a holder's score in an objective of a board (empty objective: in all).
     */
    SoulStatus (*board_score_reset)(SoulPluginId plugin, uint64_t board, SoulStr objective, SoulStr holder);
    /**
     * Adds a team to a board, or changes the one of that name.
     */
    SoulStatus (*board_team)(SoulPluginId plugin, uint64_t board, const SoulTeamSpec *spec);
    /**
     * Removes a team of a board.
     */
    SoulStatus (*board_team_remove)(SoulPluginId plugin, uint64_t board, SoulStr name);
    /**
     * Puts holders (player names, entity UUIDs as text) into a team of a board, leaving
     * their team of that board (`add` non-zero), or takes them out of it.
     */
    SoulStatus (*board_team_members)(SoulPluginId plugin, uint64_t board, SoulStr team, SoulItems_Str holders, SoulBool add);
    /**
     * Shows a board to a player instead of the scoreboard it sees (Bukkit's
     * `setScoreboard`); 0 shows the main scoreboard again. The player gets no changes of
     * the main scoreboard while it sees a board; the host shows the board again after a
     * reconfiguration. A board of another plugin is `status::NOT_FOUND`.
     */
    SoulStatus (*board_show)(SoulPluginId plugin, SoulUuid player, uint64_t board);
    /**
     * Frees a board; its viewers see the main scoreboard again.
     */
    SoulStatus (*board_release)(SoulPluginId plugin, uint64_t board);
    /**
     * Shows a player a world border of its own (null: the border of its world again).
     * The host keeps it over world changes, respawns and reconfigurations until it is
     * cleared or the player leaves; a growing or shrinking border goes on from where it is.
     * The world's border changes no longer reach the player while it has its own.
     */
    SoulStatus (*set_border)(SoulPluginId plugin, SoulUuid player, const SoulClientBorder *border);
    /**
     * One-shot: an animation of the entity with network id `entity` (a fake entity's
     * too) for players.
     */
    SoulStatus (*animate)(SoulPluginId plugin, int32_t entity, const SoulAnimationSpec *spec, SoulItems_Uuid viewers);
    /**
     * One-shot: the breaking progress of a block as seen from the entity `source` (a
     * network id; one progress per source), `stage` 0 to 9; any other stage removes it.
     * Viewers in another world are skipped.
     */
    SoulStatus (*block_damage)(SoulPluginId plugin, SoulWorldHandle world, SoulBlockPos pos, int32_t source, int32_t stage, SoulItems_Uuid viewers);
    /**
     * One-shot: a level event in a world for players; no viewers: the players of the world
     * within 64 blocks (all of them with `level_event_flag::GLOBAL`).
     */
    SoulStatus (*level_event)(SoulPluginId plugin, SoulWorldHandle world, const SoulLevelEventSpec *spec, SoulItems_Uuid viewers);
    /**
     * One-shot: the health, food and saturation the player's display shows, until the game
     * sends its own.
     */
    SoulStatus (*show_health)(SoulPluginId plugin, SoulUuid player, float health, int32_t food, float saturation);
    /**
     * One-shot: the experience bar (progress 0 to 1), level and total the player's display
     * shows, until the game sends its own.
     */
    SoulStatus (*show_experience)(SoulPluginId plugin, SoulUuid player, float progress, int32_t level, int32_t total);
    /**
     * One-shot: an effect the player's client shows on the entity `entity` (a network id;
     * the player's own shows in its HUD).
     */
    SoulStatus (*show_effect)(SoulPluginId plugin, SoulUuid player, int32_t entity, const SoulShownEffect *spec);
    /**
     * One-shot: the player's client no longer shows the effect on the entity.
     */
    SoulStatus (*hide_effect)(SoulPluginId plugin, SoulUuid player, int32_t entity, SoulKey effect);
    /**
     * One-shot: the player sees through the eyes of the entity `entity` (a network id; its
     * own id: its own eyes again), as a spectator does.
     */
    SoulStatus (*camera)(SoulPluginId plugin, SoulUuid player, int32_t entity);
    /**
     * One-shot: clears the player's title (`reset` non-zero: also its times).
     */
    SoulStatus (*clear_title)(SoulPluginId plugin, SoulUuid player, SoulBool reset);
    /**
     * One-shot: shows the player a screen (`screen`).
     */
    SoulStatus (*show_screen)(SoulPluginId plugin, SoulUuid player, uint32_t screen);
    /**
     * One-shot: turns the player's view.
     */
    SoulStatus (*look_at)(SoulPluginId plugin, SoulUuid player, const SoulLookSpec *spec);
    /**
     * One-shot: the permission level (0 to 4) the player's client believes it has (what
     * its game mode switcher and debug keys offer), until the server sends its own.
     */
    SoulStatus (*show_op_level)(SoulPluginId plugin, SoulUuid player, uint32_t level);
    /**
     * One-shot: the data of a block entity as the player's client shows it (a sign's text,
     * a banner's patterns, a skull's profile), `kind` a key of a block entity type,
     * `nbt` its saved data as binary NBT, until the block changes.
     */
    SoulStatus (*show_block_entity)(SoulPluginId plugin, SoulUuid player, SoulBlockPos pos, SoulKey kind, SoulBytes nbt);
    /**
     * A fake entity of the plugin in a world, seen by nobody yet; writes its network id
     * (unique among all entities of the server). Kinds the server does not model are
     * `status::UNSUPPORTED`.
     */
    SoulStatus (*fake_spawn)(SoulPluginId plugin, const SoulFakeEntitySpec *spec, int32_t *out);
    /**
     * Moves a fake entity, also into another world.
     */
    SoulStatus (*fake_move)(SoulPluginId plugin, int32_t id, const SoulLocation *to);
    /**
     * Merges binary NBT into a fake entity's data (as `/data merge entity`); its viewers
     * see the change.
     */
    SoulStatus (*fake_data)(SoulPluginId plugin, int32_t id, SoulBytes nbt);
    /**
     * Sets the items a fake entity shows in its equipment slots (`equipment_slot` of
     * `hybrid.players`; the host copies the stacks).
     */
    SoulStatus (*fake_equipment)(SoulPluginId plugin, int32_t id, SoulItems_EquipmentItem items);
    /**
     * Lets players see a fake entity (`shown` non-zero) or not. A viewer sees it while it
     * is in the fake's world within its range; the host spawns it again after a world
     * change, a respawn and a reconfiguration.
     */
    SoulStatus (*fake_show)(SoulPluginId plugin, int32_t id, SoulItems_Uuid viewers, SoulBool shown);
    /**
     * Removes a fake entity from its viewers and frees its id.
     */
    SoulStatus (*fake_remove)(SoulPluginId plugin, int32_t id);
    /**
     * Adds a tab list entry of the plugin, or changes the one with its UUID, for players;
     * no viewers: for everyone, also players that join later. Viewers keep it over
     * reconfigurations until it is removed.
     */
    SoulStatus (*tab_entry)(SoulPluginId plugin, const SoulTabEntry *entry, SoulItems_Uuid viewers);
    /**
     * Removes a tab list entry of the plugin from players; no viewers: from everyone, and
     * frees it.
     */
    SoulStatus (*tab_remove)(SoulPluginId plugin, SoulUuid uuid, SoulItems_Uuid viewers);
    /**
     * Lists (non-zero) or unlists the online player `player` in the tab list of `viewer`
     * (Paper's `unlistPlayer`): kept while the viewer is online, also when the player
     * joins again.
     */
    SoulStatus (*tab_listed)(SoulPluginId plugin, SoulUuid viewer, SoulUuid player, SoulBool listed);
    /**
     * One-shot: shows players what a map canvas draws (Bukkit's `MapRenderer`s): colours
     * of an area and the cursors of the map with id `map`.
     */
    SoulStatus (*map_update)(SoulPluginId plugin, int32_t map, const SoulMapUpdate *spec, SoulItems_Uuid viewers);
    /**
     * Stores a cookie on the player's client (up to `client_limits::MAX_COOKIE` bytes);
     * the client keeps it over transfers to other servers.
     */
    SoulStatus (*store_cookie)(SoulPluginId plugin, SoulUuid player, SoulStr key, SoulBytes value);
    /**
     * Sets the links of the player's pause menu.
     */
    SoulStatus (*server_links)(SoulPluginId plugin, SoulUuid player, SoulItems_ServerLink links);
    /**
     * Changes the extra chat completions of the player's client (`completion_action`).
     */
    SoulStatus (*chat_completions)(SoulPluginId plugin, SoulUuid player, uint32_t action, SoulItems_Str entries);
    /**
     * Since 1.1. Asks the player's client for a cookie it stores; its answer comes as
     * `COOKIE_RESPONSE` (also when it has none).
     */
    SoulStatus (*request_cookie)(SoulPluginId plugin, SoulUuid player, SoulStr key);
    /**
     * Since 1.2. How the player `viewer` sees the real entity with network id `entity`
     * (`super::entities::prop::NETWORK_ID`), as binary NBT of its common data: `Glowing`,
     * `Invisible`, `HasVisualFire`, `Sneaking`, `Sprinting`, `Swimming`, `FallFlying`
     * (flags), `CustomName` (a text component), `CustomNameVisible`, `Silent`, `NoGravity`,
     * `TicksFrozen` and `Pose` (a pose name such as `sleeping` or `crouching`). Each key
     * given shows that value to the viewer instead of the entity's own; the others show
     * the entity's own. The host keeps it with the viewer and applies it whenever the
     * viewer gets the entity's data again (the entity coming into range, a respawn, a world
     * change, a reconfiguration), until the plugin calls this again (a new view replaces
     * its old one; empty NBT removes it and the viewer sees the entity's own data), is
     * disabled or the viewer leaves. Views of several plugins on one entity apply in the
     * order they were set. Other keys are `status::INVALID_ARGUMENT`; more than
     * `client_limits::MAX_ENTITY_VIEWS` views of one viewer `status::LIMIT`.
     */
    SoulStatus (*entity_view)(SoulPluginId plugin, SoulUuid viewer, int32_t entity, SoulBytes nbt);
};

/**
 * Structure templates: loading, capturing, placing and saving.
 */
/* Tier: common. */
#define SOUL_STRUCTURES_NAME "hybrid.structures"
#define SOUL_STRUCTURES_MAJOR 1
#define SOUL_STRUCTURES_MINOR 0
struct SoulStructures {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * A template from a structure file: binary NBT, gzip compressed (as `.nbt` files
     * are) or not, of any data version the server can upgrade; writes its handle.
     * `status::INVALID` for data that is no structure file.
     */
    SoulStatus (*load)(SoulPluginId plugin, SoulBytes nbt, uint64_t *out);
    /**
     * The structure file of a template, gzip compressed as `.nbt` files are, with the
     * server's data version.
     */
    SoulStatus (*save)(SoulPluginId plugin, uint64_t template, const SoulByteSink *out);
    /**
     * The template the server knows by a key, e.g. `minecraft:igloo/top`: one stored with
     * `Structures::store`, one in `generated/` of the main world, then the data packs'
     * (as `/place template` finds it); writes a new handle of it. `status::NOT_FOUND`
     * for none.
     */
    SoulStatus (*find)(SoulPluginId plugin, SoulStr key, uint64_t *out);
    /**
     * A template of the blocks (with their block entities' data) of an area of a world,
     * structure voids left out, and with `capture_flag::ENTITIES` of the entities in it
     * (players excepted), as a structure block saves it; writes its handle. The world is
     * not changed.
     */
    SoulStatus (*capture)(SoulContext *ctx, SoulWorldHandle world, SoulBlockBox area, uint32_t flags, uint64_t *out);
    /**
     * Places a template into a world as `/place template` does: blocks with their block
     * entities' data (what a block there held before is cleared, not dropped), entities
     * with new UUIDs, neighbours updated. Only loaded chunks change. Writes whether
     * anything was placed. `status::INVALID` for an unknown rotation, mirror or
     * palette, or an integrity outside 0 to 1.
     */
    SoulStatus (*place)(SoulContext *ctx, SoulWorldHandle world, uint64_t template, const SoulPlaceSpec *spec, SoulBool *out);
    /**
     * What a template holds.
     */
    SoulStatus (*info)(SoulPluginId plugin, uint64_t template, SoulTemplateInfo *out);
    /**
     * Frees a template's handle.
     */
    SoulStatus (*release)(SoulPluginId plugin, uint64_t template);
    /**
     * Makes a template the one the server knows by a key (Bukkit's
     * `registerStructure`), for `Structures::find`, `/place template`, structure
     * blocks and jigsaws, until it is forgotten or the server stops; with
     * `store_flag::SAVE` also writes its file. The handle stays the plugin's.
     */
    SoulStatus (*store)(SoulPluginId plugin, SoulStr key, uint64_t template, uint32_t flags);
    /**
     * The server forgets what it knows by a key (the next `find` reads the files again);
     * with `forget_flag::DELETE` also deletes its file in `generated/`.
     */
    SoulStatus (*forget)(SoulPluginId plugin, SoulStr key, uint32_t flags);
};

/**
 * The world storage of trims: region index, chunk records with their inhabited time,
 * removal by the world's owner after the undo store has the chunks, the undo store, and
 * the backup before a first trim.
 *
 * Every function is `[global]` and may block for a long time (it reads and writes files
 * and waits for the world's owner): call it from a thread of the plugin's own, never from
 * a callback. The undo stores are `trim/` in the server folder, one folder per trim with
 * the plugin's `run.json` (written through `Trim::run_write`) and the records the
 * server wrote. Worlds whose chunks a plugin generator makes are refused with
 * `status::UNSUPPORTED`.
 */
/* Tier: extension. */
#define SOUL_TRIM_NAME "hybrid.trim"
#define SOUL_TRIM_MAJOR 1
#define SOUL_TRIM_MINOR 1
struct SoulTrim {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Facts about a world for a trim.
     */
    SoulStatus (*world)(SoulPluginId plugin, SoulWorldHandle world, SoulTrimWorld *out);
    /**
     * The id of the plugin generator that makes the world's chunks; empty for the
     * server's own generation.
     */
    SoulStatus (*generator)(SoulPluginId plugin, SoulWorldHandle world, SoulStrBuf *out);
    /**
     * The world's dimension key, e.g. `minecraft:overworld` (it names the world's undo
     * stores).
     */
    SoulStatus (*dimension)(SoulPluginId plugin, SoulWorldHandle world, SoulStrBuf *out);
    /**
     * The regions of the world with a file in `folder` (`trim_folder`), sorted.
     */
    SoulStatus (*regions)(SoulPluginId plugin, SoulWorldHandle world, uint32_t folder, const SoulListSink_TrimRegion *out);
    /**
     * Every stored chunk of a region with what the rules say about it: chunks players
     * spent more than `max_inhabited_ticks` near, and chunks with block entities or
     * entities of players, unknown or unreadable data are kept. Changes nothing.
     */
    SoulStatus (*scan_region)(SoulPluginId plugin, SoulWorldHandle world, int32_t x, int32_t z, int64_t max_inhabited_ticks, const SoulListSink_TrimChunk *out);
    /**
     * The chunks that stay around places of players and the spawn: the last positions,
     * respawn points and death locations of the player files (`protect_radius`), the world
     * spawn (`spawn_radius`; in the End 0 0) and the players in the world now (the view
     * distance and two chunks).
     */
    SoulStatus (*places)(SoulPluginId plugin, SoulWorldHandle world, int32_t protect_radius, int32_t spawn_radius, const SoulListSink_TrimArea *out);
    /**
     * The chunks that stay around the lit portals and lodestones of a POI region
     * (`protect_radius`), and POI chunks that cannot be read (radius 0).
     */
    SoulStatus (*poi_places)(SoulPluginId plugin, SoulWorldHandle world, int32_t x, int32_t z, int32_t protect_radius, const SoulListSink_TrimArea *out);
    /**
     * Makes a new trim in the world's undo store and writes its id.
     */
    SoulStatus (*run_create)(SoulPluginId plugin, SoulWorldHandle world, SoulStrBuf *out);
    /**
     * The ids of the trims in the world's undo store, oldest first, one per line (an id
     * sorts by its start).
     */
    SoulStatus (*runs)(SoulPluginId plugin, SoulWorldHandle world, SoulStrBuf *out);
    /**
     * When trim `run` was made and the size of its undo store.
     */
    SoulStatus (*run_info)(SoulPluginId plugin, SoulWorldHandle world, SoulStr run, SoulTrimRun *out);
    /**
     * A trim's `run.json` (UTF-8 JSON); `status::NOT_FOUND` for an unknown trim.
     */
    SoulStatus (*run_read)(SoulPluginId plugin, SoulWorldHandle world, SoulStr run, const SoulByteSink *out);
    /**
     * Replaces a trim's `run.json` atomically with a JSON object (at most 64 MiB); the
     * server keeps its own keys in it (`format`). `status::INVALID_ARGUMENT` for anything
     * but a JSON object.
     */
    SoulStatus (*run_write)(SoulPluginId plugin, SoulWorldHandle world, SoulStr run, SoulBytes json);
    /**
     * Deletes a trim's undo store: its chunks can no longer be put back.
     */
    SoulStatus (*run_remove)(SoulPluginId plugin, SoulWorldHandle world, SoulStr run);
    /**
     * Removes `chunks` (all of one region, each packed as Vanilla's `ChunkPos.toLong`: x in
     * the low 32 bits, z in the high ones) of the world into trim `run`: reads their
     * records again and keeps every chunk whose fingerprint differs from its entry in
     * `stamps` (the same length; `TrimChunk::stamp` of the scan) or that the rules keep
     * now (`max_inhabited_ticks`), writes the others into the undo store and syncs it, then,
     * on the world's owner, deletes those that are not loaded, have no player within the
     * view distance and two chunks and that nobody wrote since they were read; then it
     * compacts the region's files. `status::INVALID_ARGUMENT` for chunks of more than one
     * region, more than 1024 chunks or `stamps` of another length.
     */
    SoulStatus (*remove)(SoulPluginId plugin, SoulWorldHandle world, SoulStr run, SoulItems_i64 chunks, SoulItems_u64 stamps, int64_t max_inhabited_ticks, SoulTrimRemoved *out);
    /**
     * The number of undo files of trim `run` (one per region it removed chunks of).
     */
    SoulStatus (*undo_files)(SoulPluginId plugin, SoulWorldHandle world, SoulStr run, uint32_t *out);
    /**
     * Puts back the chunks of undo file `index` of trim `run` where the world holds none
     * now, on the world's owner, where they are not loaded and have no player near.
     * `status::ERROR` when the world's format changed since the trim.
     */
    SoulStatus (*restore)(SoulPluginId plugin, SoulWorldHandle world, SoulStr run, uint32_t index, SoulTrimRestored *out);
    /**
     * Makes a named backup (`label`: `a-z`, `0-9`, `-`, at most 32 bytes) and returns once
     * it is written; when a backup runs already, waits for that one instead.
     * `status::UNSUPPORTED` when backups are not set up (`backup.interval`),
     * `status::ERROR` when it failed or a plugin cancelled it.
     */
    SoulStatus (*backup)(SoulPluginId plugin, SoulStr label);
    /**
     * Whether the last ticks used most of their time: a trim waits then.
     */
    SoulStatus (*busy)(SoulPluginId plugin, SoulBool *out);
};

/**
 * Standard contracts between plugins: placeholders, economy, groups, protection.
 */
/* Tier: common. */
#define SOUL_SERVICES_NAME "hybrid.services"
#define SOUL_SERVICES_MAJOR 1
#define SOUL_SERVICES_MINOR 1
struct SoulServices {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Registers a placeholder namespace; replaces the plugin's earlier provider of it.
     */
    SoulStatus (*placeholder_register)(SoulPluginId plugin, const SoulPlaceholderSpec *spec);
    /**
     * Removes the plugin's provider of a namespace.
     */
    SoulStatus (*placeholder_unregister)(SoulPluginId plugin, SoulStr namespace);
    /**
     * Replaces the placeholders in `text` (`%<namespace>_<params>%`, with
     * `placeholder_flag::BRACKETS` `{<namespace>_<params>}`) for `player` (null: none).
     * Placeholders nobody resolves stay as they are.
     */
    SoulStatus (*placeholder_resolve)(SoulPluginId plugin, const SoulUuid *player, SoulStr text, uint32_t flags, SoulStrBuf *out);
    /**
     * The value of one placeholder; `status::NOT_FOUND` when nobody resolves it.
     */
    SoulStatus (*placeholder_value)(SoulPluginId plugin, SoulStr namespace, SoulStr params, const SoulUuid *player, SoulStrBuf *out);
    /**
     * Becomes an economy provider; replaces the plugin's earlier one.
     */
    SoulStatus (*economy_register)(SoulPluginId plugin, const SoulEconomySpec *spec);
    /**
     * Removes the plugin's economy provider.
     */
    SoulStatus (*economy_unregister)(SoulPluginId plugin);
    /**
     * Whether `account` has an account. `status::NOT_FOUND` for every economy call
     * without a provider.
     */
    SoulStatus (*economy_has_account)(SoulPluginId plugin, SoulUuid account, SoulBool *out);
    /**
     * Creates the account of `account`.
     */
    SoulStatus (*economy_create_account)(SoulPluginId plugin, SoulUuid account);
    /**
     * The balance of `account` in `currency` (empty: the default currency).
     */
    SoulStatus (*economy_balance)(SoulPluginId plugin, SoulUuid account, SoulStr currency, double *out);
    /**
     * Changes balances (one of `economy_change`; `other` receives a transfer). A
     * negative or non-finite amount is refused with `economy_reason::INVALID_AMOUNT`.
     * A provider without its own transfer gets a withdrawal and a deposit; when the
     * deposit fails, the withdrawal is paid back.
     */
    SoulStatus (*economy_change)(SoulPluginId plugin, uint32_t kind, SoulUuid account, SoulUuid other, SoulStr currency, double amount, SoulEconomyResult *out);
    /**
     * A text of the economy (one of `economy_text`).
     */
    SoulStatus (*economy_text)(SoulPluginId plugin, uint32_t kind, SoulStr currency, double amount, SoulStrBuf *out);
    /**
     * Digits after the decimal point amounts have; -1: any.
     */
    SoulStatus (*economy_digits)(SoulPluginId plugin, int32_t *out);
    /**
     * Becomes a groups provider; replaces the plugin's earlier one.
     */
    SoulStatus (*groups_register)(SoulPluginId plugin, const SoulGroupsSpec *spec);
    /**
     * Removes the plugin's groups provider.
     */
    SoulStatus (*groups_unregister)(SoulPluginId plugin);
    /**
     * The groups of `player` (primary first), with null every group, in `world` (empty:
     * everywhere). `status::NOT_FOUND` for every groups call without a provider.
     */
    SoulStatus (*groups_list)(SoulPluginId plugin, const SoulUuid *player, SoulStr world, const SoulListSink_Str *out);
    /**
     * A value (one of `group_value`) of `player`, with null of the group `group`.
     */
    SoulStatus (*groups_value)(SoulPluginId plugin, const SoulUuid *player, SoulStr group, SoulStr world, uint32_t kind, SoulStr key, SoulStrBuf *out);
    /**
     * Adds a listener for changes of groups and meta.
     */
    SoulStatus (*groups_listen)(SoulPluginId plugin, const SoulGroupsListener *listener);
    /**
     * Tells the listeners that the groups or meta of `player` (null: of the group
     * `group`; empty too: of anyone) changed, on this thread. Only for a plugin with a
     * groups provider (`status::DENIED` otherwise).
     */
    SoulStatus (*groups_changed)(SoulPluginId plugin, const SoulUuid *player, SoulStr group);
    /**
     * Becomes a protection provider; replaces the plugin's earlier one.
     */
    SoulStatus (*protection_register)(SoulPluginId plugin, const SoulProtectionSpec *spec);
    /**
     * Removes the plugin's protection provider.
     */
    SoulStatus (*protection_unregister)(SoulPluginId plugin);
    /**
     * Whether the query's action is allowed: the providers are asked by priority until one
     * allows or denies; allowed when none decides (also without providers). A provider
     * that fails denies.
     */
    SoulStatus (*may)(SoulPluginId plugin, const SoulProtectionQuery *query, SoulBool *out);
    /**
     * The providers of a contract (one of `contract`), the one that answers first.
     */
    SoulStatus (*providers)(SoulPluginId plugin, uint32_t contract, const SoulListSink_ServiceProvider *out);
};

/**
 * Audio for the players of a voice chat, played by plugins.
 */
/* Tier: extension. */
#define SOUL_AUDIO_NAME "hybrid.audio"
#define SOUL_AUDIO_MAJOR 1
#define SOUL_AUDIO_MINOR 0
struct SoulAudio {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Becomes an audio provider; replaces the plugin's earlier one.
     */
    SoulStatus (*provider_register)(SoulPluginId plugin, const SoulAudioSpec *spec);
    /**
     * Removes the plugin's audio provider; the channels and codecs it served answer
     * `status::NOT_FOUND` from then on.
     */
    SoulStatus (*provider_unregister)(SoulPluginId plugin);
    /**
     * How far players hear each other, in blocks.
     */
    SoulStatus (*distance)(SoulPluginId plugin, double *out);
    /**
     * Opens a channel; its handle. `status::LIMIT` past 256 open channels of the plugin.
     */
    SoulStatus (*open)(SoulPluginId plugin, const SoulAudioChannelSpec *spec, uint64_t *out);
    /**
     * Changes a channel's position, entity, distance, flags and category (its kind and id
     * stay).
     */
    SoulStatus (*update)(SoulPluginId plugin, uint64_t channel, const SoulAudioChannelSpec *spec);
    /**
     * Adds `player` to the receivers of a static channel, or removes it; the all-zero UUID
     * removes every receiver.
     */
    SoulStatus (*target)(SoulPluginId plugin, uint64_t channel, SoulUuid player, SoulBool add);
    /**
     * Sends a frame (one of `audio_format`, flags of `audio_frame_flag`).
     * `status::LIMIT` when a minute of frames waits in the channel's queue.
     */
    SoulStatus (*frame)(SoulPluginId plugin, uint64_t channel, uint32_t format, SoulBytes data, uint32_t flags);
    /**
     * Closes a channel or codec of the plugin.
     */
    SoulStatus (*close)(SoulPluginId plugin, uint64_t handle);
    /**
     * Opens an Opus codec (one of `audio_codec`, one of `audio_mode`); its handle.
     * `status::LIMIT` past 256 open codecs of the plugin.
     */
    SoulStatus (*codec_open)(SoulPluginId plugin, uint32_t kind, uint32_t mode, uint64_t *out);
    /**
     * Runs a codec on one frame (see `AudioCodecFn`).
     */
    SoulStatus (*codec)(SoulPluginId plugin, uint64_t codec, SoulBytes data, const SoulByteSink *out);
    /**
     * Adds a volume category, or replaces the plugin's one with its id. The host removes
     * it when the plugin is disabled.
     */
    SoulStatus (*category)(SoulPluginId plugin, const SoulAudioCategorySpec *spec);
    /**
     * Removes the plugin's volume category `id`.
     */
    SoulStatus (*category_remove)(SoulPluginId plugin, SoulStr id);
    /**
     * The voice chat state of `player`; `status::NOT_FOUND` for a player who is not
     * online.
     */
    SoulStatus (*voice_state)(SoulPluginId plugin, SoulUuid player, SoulAudioVoiceState *out);
};

/**
 * Players a plugin places itself.
 */
/* Tier: common. */
#define SOUL_FAKE_PLAYERS_NAME "hybrid.fakeplayers"
#define SOUL_FAKE_PLAYERS_MAJOR 1
#define SOUL_FAKE_PLAYERS_MINOR 1
struct SoulFakePlayers {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Places a player in its world at once, without the login checks (whitelist, bans,
     * player limit), like `placeNewPlayer`: when the call returns it is online and in the
     * world. `status::DENIED` when a player with its id is online,
     * `status::NOT_LOADED` when its spawn chunks cannot be loaded. Every context may
     * call it; another world's owner hands its world over. An event in the middle of its
     * world's step cannot have the whole world: there the world places the player at the
     * next phase boundary of its tick (join event then) and the call answers at once;
     * writes to the player wait behind it.
     */
    SoulStatus (*place)(SoulContext *ctx, const SoulFakePlayerSpec *spec);
    /**
     * Lets a placed player quit at once (`PlayerList.remove`): quit event, saved data,
     * out of the player list; from an event in the middle of its world's step at the next
     * phase boundary of the world's tick, behind the writes queued before. `status::NOT_FOUND` for a player this interface did not place or
     * one no longer online.
     */
    SoulStatus (*remove)(SoulContext *ctx, SoulUuid player);
    /**
     * Since 1.1. Takes the oldest packet body the server sent a placed player that its
     * client would act on itself: the motion of its own entity (`set_entity_motion` of a
     * hit, knockback or `setVelocity`, `add_entity_motion` of an explosion), which Paper
     * hands to the plugin's connection. Writes nothing when none is left; at most
     * `fake_player_limits::KEPT_PACKETS` are kept, the oldest go first.
     * `status::NOT_FOUND` for a player this interface did not place or one no longer
     * online. Every context may call it.
     */
    SoulStatus (*take_packet)(SoulContext *ctx, SoulUuid player, const SoulByteSink *out);
};

/**
 * The plugins' own text keys, translated per player.
 */
/* Tier: common. */
#define SOUL_TRANSLATIONS_NAME "hybrid.translations"
#define SOUL_TRANSLATIONS_MAJOR 1
#define SOUL_TRANSLATIONS_MINOR 0
struct SoulTranslations {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Adds the plugin's patterns for `locale` (Minecraft's names: `en_us`, `ru_ru`, or a
     * language alone: `ru`): `json` is a JSON object of keys and patterns, like a
     * Minecraft language file. A key registered before for that locale gets the new
     * pattern. Any phase, also after `load`; the texts sent from then on use them.
     * `status::INVALID_ARGUMENT` for an invalid locale or JSON that is no such object,
     * `status::LIMIT` beyond `translation_limits`.
     */
    SoulStatus (*add)(SoulPluginId plugin, SoulStr locale, SoulBytes json);
    /**
     * The locale tried after the player's locale and language (`en_us` unless set).
     */
    SoulStatus (*set_default_locale)(SoulPluginId plugin, SoulStr locale);
    /**
     * Removes the plugin's patterns, those of its package's `lang/` folder included.
     */
    SoulStatus (*clear)(SoulPluginId plugin);
    /**
     * The pattern of `key` for `locale` as the server picks it for a player of that
     * locale (over every plugin's patterns), for texts the server does not translate
     * (items, the console). `status::NOT_FOUND` when no plugin has one.
     */
    SoulStatus (*pattern)(SoulPluginId plugin, SoulStr key, SoulStr locale, SoulStrBuf *out);
};

/**
 * Result codes (`Status`).
 */
#define SOUL_STATUS_OK 0
#define SOUL_STATUS_ERROR 1
#define SOUL_STATUS_UNSUPPORTED 2
#define SOUL_STATUS_NOT_FOUND 3
#define SOUL_STATUS_WRONG_OWNER 4
#define SOUL_STATUS_INVALID_ARGUMENT 5
#define SOUL_STATUS_PANICKED 6
#define SOUL_STATUS_WRONG_PHASE 7
#define SOUL_STATUS_DISABLED 8
#define SOUL_STATUS_NOT_LOADED 9
#define SOUL_STATUS_LIMIT 10
#define SOUL_STATUS_BUFFER_TOO_SMALL 11
#define SOUL_STATUS_DENIED 12

/**
 * Panic strategies (`PluginInfo::panic_strategy`).
 */
#define SOUL_PANIC_STRATEGY_UNWIND 0u
#define SOUL_PANIC_STRATEGY_ABORT 1u

/**
 * Flags of `PluginInfo::flags`.
 */
#define SOUL_PLUGIN_FLAG_EXCLUSIVE_LIFECYCLE 1u
#define SOUL_PLUGIN_FLAG_REGION_SAFE 2u
#define SOUL_PLUGIN_FLAG_CONCURRENT 4u
#define SOUL_PLUGIN_FLAG_NAMED_LOG 8u

/**
 * Log levels.
 */
#define SOUL_LOG_LEVEL_ERROR 1u
#define SOUL_LOG_LEVEL_WARN 2u
#define SOUL_LOG_LEVEL_INFO 3u
#define SOUL_LOG_LEVEL_DEBUG 4u
#define SOUL_LOG_LEVEL_TRACE 5u

/**
 * Text formats (`Text::format`).
 */
#define SOUL_TEXT_FORMAT_PLAIN 0u
#define SOUL_TEXT_FORMAT_JSON 1u

/**
 * Special keys.
 */
#define SOUL_KEY_NONE 0u

/**
 * Special block states.
 */
#define SOUL_BLOCK_STATE_NONE 4294967295u

/**
 * Special item stacks.
 */
#define SOUL_ITEM_STACK_EMPTY 0ull

/**
 * Tags of `Value`.
 */
#define SOUL_VALUE_TAG_NONE 0u
#define SOUL_VALUE_TAG_BOOL 1u
#define SOUL_VALUE_TAG_INT 2u
#define SOUL_VALUE_TAG_FLOAT 3u
#define SOUL_VALUE_TAG_VEC3 4u
#define SOUL_VALUE_TAG_UUID 5u
#define SOUL_VALUE_TAG_KEY 6u
#define SOUL_VALUE_TAG_TEXT 7u

/**
 * Owners: who may touch what (`Owner::kind`).
 */
#define SOUL_OWNER_GLOBAL 0u
#define SOUL_OWNER_WORLD 1u
#define SOUL_OWNER_REGION 2u
#define SOUL_OWNER_ENTITY 3u
#define SOUL_OWNER_BACKGROUND 4u
#define SOUL_OWNER_EXCLUSIVE 5u

/**
 * Event priorities: handlers run from the lowest to the highest value, then monitors.
 */
#define SOUL_PRIORITY_LOWEST -200
#define SOUL_PRIORITY_LOW -100
#define SOUL_PRIORITY_NORMAL 0
#define SOUL_PRIORITY_HIGH 100
#define SOUL_PRIORITY_HIGHEST 200
#define SOUL_PRIORITY_MONITOR 1000

/**
 * Game modes.
 */
#define SOUL_GAME_MODE_SURVIVAL 0u
#define SOUL_GAME_MODE_CREATIVE 1u
#define SOUL_GAME_MODE_ADVENTURE 2u
#define SOUL_GAME_MODE_SPECTATOR 3u

/**
 * Hands.
 */
#define SOUL_HAND_MAIN 0u
#define SOUL_HAND_OFF 1u

/**
 * Block faces and directions, Vanilla's `Direction` order.
 */
#define SOUL_FACE_DOWN 0u
#define SOUL_FACE_UP 1u
#define SOUL_FACE_NORTH 2u
#define SOUL_FACE_SOUTH 3u
#define SOUL_FACE_WEST 4u
#define SOUL_FACE_EAST 5u

/**
 * Value types of persistent data (`DataValue::kind`), the NBT tag ids they are
 * stored as. Numbers and arrays are little-endian, strings UTF-8.
 */
#define SOUL_DATA_TYPE_BYTE 1u
#define SOUL_DATA_TYPE_SHORT 2u
#define SOUL_DATA_TYPE_INT 3u
#define SOUL_DATA_TYPE_LONG 4u
#define SOUL_DATA_TYPE_FLOAT 5u
#define SOUL_DATA_TYPE_DOUBLE 6u
#define SOUL_DATA_TYPE_BYTE_ARRAY 7u
#define SOUL_DATA_TYPE_STRING 8u
#define SOUL_DATA_TYPE_LIST 9u
#define SOUL_DATA_TYPE_COMPOUND 10u
#define SOUL_DATA_TYPE_INT_ARRAY 11u
#define SOUL_DATA_TYPE_LONG_ARRAY 12u

/**
 * Limits of persistent data.
 */
#define SOUL_DATA_LIMITS_MAX_VALUE 65536u
#define SOUL_DATA_LIMITS_MAX_KEYS 256u
#define SOUL_DATA_LIMITS_MAX_KEY 256u

/**
 * Limits of the root.
 */
#define SOUL_LIMITS_MAX_CALL_DEPTH 8u
#define SOUL_LIMITS_MAX_SNBT 2097152u

/**
 * Flags of `BlockTypeInfo`.
 */
#define SOUL_BLOCK_TYPE_FLAG_AIR 1u
#define SOUL_BLOCK_TYPE_FLAG_SOLID 2u
#define SOUL_BLOCK_TYPE_FLAG_OCCLUDING 4u
#define SOUL_BLOCK_TYPE_FLAG_FLAMMABLE 8u
#define SOUL_BLOCK_TYPE_FLAG_BURNABLE 16u
#define SOUL_BLOCK_TYPE_FLAG_GRAVITY 32u
#define SOUL_BLOCK_TYPE_FLAG_BLOCK_ENTITY 64u
#define SOUL_BLOCK_TYPE_FLAG_REPLACEABLE 128u
#define SOUL_BLOCK_TYPE_FLAG_LIQUID 256u
#define SOUL_BLOCK_TYPE_FLAG_ITEM 512u
#define SOUL_BLOCK_TYPE_FLAG_COLLISION 1024u
#define SOUL_BLOCK_TYPE_FLAG_INTERACTABLE 2048u

/**
 * Flags of `ItemTypeInfo`.
 */
#define SOUL_ITEM_TYPE_FLAG_EDIBLE 1u
#define SOUL_ITEM_TYPE_FLAG_RECORD 2u
#define SOUL_ITEM_TYPE_FLAG_COMPOSTABLE 4u

/**
 * Flags of `BlockStateInfo`. Since 1.1.
 */
#define SOUL_BLOCK_STATE_FLAG_RANDOM_TICKS 1u
#define SOUL_BLOCK_STATE_FLAG_REQUIRES_TOOL 2u
#define SOUL_BLOCK_STATE_FLAG_OCCLUDING 4u
#define SOUL_BLOCK_STATE_FLAG_SIGNAL_SOURCE 8u
#define SOUL_BLOCK_STATE_FLAG_ANALOG_OUTPUT 16u
#define SOUL_BLOCK_STATE_FLAG_REDSTONE_CONDUCTOR 32u

/**
 * How pistons treat a block state (`PushReaction`). Since 1.1.
 */
#define SOUL_PUSH_REACTION_NORMAL 0u
#define SOUL_PUSH_REACTION_DESTROY 1u
#define SOUL_PUSH_REACTION_BLOCK 2u
#define SOUL_PUSH_REACTION_PUSH_ONLY 3u

/**
 * Vanilla's `MobCategory`, in its order. Since 1.3.
 */
#define SOUL_MOB_CATEGORY_MONSTER 0u
#define SOUL_MOB_CATEGORY_CREATURE 1u
#define SOUL_MOB_CATEGORY_AMBIENT 2u
#define SOUL_MOB_CATEGORY_AXOLOTLS 3u
#define SOUL_MOB_CATEGORY_UNDERGROUND_WATER_CREATURE 4u
#define SOUL_MOB_CATEGORY_WATER_CREATURE 5u
#define SOUL_MOB_CATEGORY_WATER_AMBIENT 6u
#define SOUL_MOB_CATEGORY_MISC 7u

/**
 * Flags of `EntityTypeInfo`. Since 1.3.
 */
#define SOUL_ENTITY_TYPE_FLAG_FIRE_IMMUNE 1u
#define SOUL_ENTITY_TYPE_FLAG_SUMMONABLE 2u
#define SOUL_ENTITY_TYPE_FLAG_FIXED_SIZE 4u
#define SOUL_ENTITY_TYPE_FLAG_SPAWNS_FAR 8u

/**
 * Event kinds (`EventHeader::kind`) with their records.
 */
#define SOUL_EVENT_PLAYER_JOIN 257u
#define SOUL_EVENT_PLAYER_LEAVE 258u
#define SOUL_EVENT_PLAYER_LOGIN 259u
#define SOUL_EVENT_PLAYER_CHAT 260u
#define SOUL_EVENT_PLAYER_COMMAND 261u
#define SOUL_EVENT_PLAYERS_MOVED 262u
#define SOUL_EVENT_PLAYER_MOVE 263u
#define SOUL_EVENT_PLAYER_TELEPORT 264u
#define SOUL_EVENT_PLAYER_INTERACT 265u
#define SOUL_EVENT_PLAYER_INTERACT_ENTITY 266u
#define SOUL_EVENT_PLAYER_ATTACK_ENTITY 267u
#define SOUL_EVENT_PLAYER_DROP_ITEM 268u
#define SOUL_EVENT_PLAYER_TOGGLE_SNEAK 269u
#define SOUL_EVENT_PLAYER_TOGGLE_SPRINT 270u
#define SOUL_EVENT_PLAYER_TOGGLE_FLIGHT 271u
#define SOUL_EVENT_PLAYER_ITEM_HELD 272u
#define SOUL_EVENT_PLAYER_ITEM_CONSUME 273u
#define SOUL_EVENT_PLAYER_KICK 274u
#define SOUL_EVENT_PLAYER_STATISTIC 275u
#define SOUL_EVENT_PLAYER_RESOURCE_PACK 276u
#define SOUL_EVENT_PLAYER_SWAP_HANDS 277u
#define SOUL_EVENT_PLAYER_EXP_CHANGE 278u
#define SOUL_EVENT_PLAYER_LAUNCH_PROJECTILE 279u
#define SOUL_EVENT_PLAYER_FISH 280u
#define SOUL_EVENT_PLAYER_BED_ENTER 281u
#define SOUL_EVENT_PLAYER_BED_LEAVE 282u
#define SOUL_EVENT_PLAYER_SPAWN_CHANGE 283u
#define SOUL_EVENT_PLAYER_DEATH 284u
#define SOUL_EVENT_PLAYER_RESPAWN 285u
#define SOUL_EVENT_PLAYER_CHANGE_WORLD 286u
#define SOUL_EVENT_PLAYER_GAME_MODE_CHANGE 287u
#define SOUL_EVENT_PLAYER_ADVANCEMENT_DONE 288u
#define SOUL_EVENT_PLAYER_PLUGIN_MESSAGE 289u
#define SOUL_EVENT_PLAYER_CUSTOM_CLICK 290u
#define SOUL_EVENT_PLAYER_CONFIGURE 320u
#define SOUL_EVENT_PLAYER_ADVANCEMENT_CRITERION_REVOKE 321u
#define SOUL_EVENT_PLAYER_ADVANCEMENT_REVOKE 322u
#define SOUL_EVENT_PLAYER_TRACK_ENTITY 323u
#define SOUL_EVENT_PLAYER_UNTRACK_ENTITY 324u
#define SOUL_EVENT_BLOCK_COMMAND 325u
#define SOUL_EVENT_PLAYER_RESPAWN_LOCATION 326u
#define SOUL_EVENT_PLAYER_FOOD_LEVEL_CHANGE 291u
#define SOUL_EVENT_PLAYER_BUCKET 292u
#define SOUL_EVENT_PLAYER_LOCALE_CHANGE 293u
#define SOUL_EVENT_PLAYER_PICKUP_ARROW 294u
#define SOUL_EVENT_PLAYER_EGG_THROW 295u
#define SOUL_EVENT_PLAYER_RECIPE_BOOK_CLICK 296u
#define SOUL_EVENT_PLAYER_ADVANCEMENT_CRITERION 297u
#define SOUL_EVENT_PLAYER_CLIENT_OPTIONS 298u
#define SOUL_EVENT_PLAYER_CLIENT_LOADED 299u
#define SOUL_EVENT_PLAYER_INPUT 300u
#define SOUL_EVENT_PLAYER_ARM_SWING 301u
#define SOUL_EVENT_PLAYER_USE_UNKNOWN_ENTITY 302u
#define SOUL_EVENT_PLAYER_RECIPE_BOOK_SETTINGS 303u
#define SOUL_EVENT_PLAYER_CONNECTION_CLOSE 304u
#define SOUL_EVENT_PLAYER_SPAWN_LOCATION 305u
#define SOUL_EVENT_SERVER_COMMAND 306u
#define SOUL_EVENT_UNKNOWN_COMMAND 307u
#define SOUL_EVENT_PLAYER_PRE_LOGIN 308u
#define SOUL_EVENT_VOICE_CONNECTED 309u
#define SOUL_EVENT_VOICE_DISCONNECTED 310u
#define SOUL_EVENT_VOICE_SPEAK 311u
#define SOUL_EVENT_ENTITY_DAMAGE 513u
#define SOUL_EVENT_ENTITY_DEATH 514u
#define SOUL_EVENT_ENTITY_SPAWN 515u
#define SOUL_EVENT_ENTITY_DROPS 516u
#define SOUL_EVENT_ENTITY_TARGET 517u
#define SOUL_EVENT_ENTITY_EXPLODE 518u
#define SOUL_EVENT_ENTITY_PICKUP_ITEM 519u
#define SOUL_EVENT_ENTITY_TAME 520u
#define SOUL_EVENT_ENTITY_BREED 521u
#define SOUL_EVENT_ENTITY_PORTAL 522u
#define SOUL_EVENT_ENTITY_TRANSFORM 523u
#define SOUL_EVENT_ENTITY_RESURRECT 524u
#define SOUL_EVENT_SHEEP_DYE_WOOL 525u
#define SOUL_EVENT_ENTITY_DROP_ITEM 526u
#define SOUL_EVENT_ENTITY_ATTRIBUTE_CHANGE 527u
#define SOUL_EVENT_ENTITY_PORTAL_ENTER 576u
#define SOUL_EVENT_ENTITY_PORTAL_READY 577u
#define SOUL_EVENT_ENTITY_PORTAL_EXIT 578u
#define SOUL_EVENT_EQUIPMENT_CHANGE 579u
#define SOUL_EVENT_ENTITY_REGAIN_HEALTH 528u
#define SOUL_EVENT_ENTITY_COMBUST 529u
#define SOUL_EVENT_ENTITY_SHOOT_BOW 530u
#define SOUL_EVENT_ENTITY_CHANGE_BLOCK 531u
#define SOUL_EVENT_ENTITY_EXHAUSTION 532u
#define SOUL_EVENT_ITEM_DAMAGE 533u
#define SOUL_EVENT_ITEM_BREAK 534u
#define SOUL_EVENT_PLAYER_ITEM_MEND 535u
#define SOUL_EVENT_PLAYER_LEVEL_CHANGE 536u
#define SOUL_EVENT_ENTITY_TOGGLE 537u
#define SOUL_EVENT_ITEM_DESPAWN 538u
#define SOUL_EVENT_ENTITY_MERGE 539u
#define SOUL_EVENT_PRE_CREATURE_SPAWN 540u
#define SOUL_EVENT_ENTITY_POTION_EFFECT 541u
#define SOUL_EVENT_GAMEPLAY_ACTION 542u
#define SOUL_EVENT_ENTITY_AIR_CHANGE 543u
#define SOUL_EVENT_ENTITY_WORLD_CHANGE 544u
#define SOUL_EVENT_CLIENT_TICK_END 545u
#define SOUL_EVENT_ENTITY_MOVE 546u
#define SOUL_EVENT_PLAYER_CHUNK_SEND 547u
#define SOUL_EVENT_ENTITY_COLLIDE 548u
#define SOUL_EVENT_ENTITY_EFFECT_TICK 549u
#define SOUL_EVENT_ENTITY_JUMP 550u
#define SOUL_EVENT_ENTITY_PATHFIND 551u
#define SOUL_EVENT_ENDERMAN_ATTACK_PLAYER 552u
#define SOUL_EVENT_ENTITY_INSIDE_BLOCK 553u
#define SOUL_EVENT_SLIME_PATHFIND 554u
#define SOUL_EVENT_PLAYER_NATURAL_SPAWN 555u
#define SOUL_EVENT_ENTITY_DYING 556u
#define SOUL_EVENT_ENTITY_LOAD_CROSSBOW 557u
#define SOUL_EVENT_PROJECTILE_LAUNCH 769u
#define SOUL_EVENT_PROJECTILE_HIT 770u
#define SOUL_EVENT_POTION_SPLASH 771u
#define SOUL_EVENT_AREA_EFFECT_CLOUD_APPLY 772u
#define SOUL_EVENT_VEHICLE_ENTER 1025u
#define SOUL_EVENT_VEHICLE_EXIT 1026u
#define SOUL_EVENT_VEHICLE_CREATE 1027u
#define SOUL_EVENT_VEHICLE_DAMAGE 1028u
#define SOUL_EVENT_VEHICLE_DESTROY 1029u
#define SOUL_EVENT_VEHICLE_MOVE 1030u
#define SOUL_EVENT_VEHICLE_UPDATE 1031u
#define SOUL_EVENT_VEHICLE_BLOCK_COLLISION 1032u
#define SOUL_EVENT_VEHICLE_ENTITY_COLLISION 1033u
#define SOUL_EVENT_BLOCK_BREAK 1281u
#define SOUL_EVENT_BLOCK_PLACE 1282u
#define SOUL_EVENT_BLOCK_DROP 1283u
#define SOUL_EVENT_BLOCK_GROW 1284u
#define SOUL_EVENT_BLOCK_FORM 1285u
#define SOUL_EVENT_BLOCK_SPREAD 1286u
#define SOUL_EVENT_BLOCK_FADE 1287u
#define SOUL_EVENT_LEAVES_DECAY 1288u
#define SOUL_EVENT_BLOCK_FLUID_FLOW 1289u
#define SOUL_EVENT_BLOCK_BURN 1290u
#define SOUL_EVENT_BLOCK_IGNITE 1291u
#define SOUL_EVENT_BLOCK_FERTILIZE 1292u
#define SOUL_EVENT_STRUCTURE_GROW 1293u
#define SOUL_EVENT_BLOCK_PISTON 1294u
#define SOUL_EVENT_SIGN_CHANGE 1295u
#define SOUL_EVENT_BLOCK_DISPENSE 1296u
#define SOUL_EVENT_BLOCK_RECEIVE_GAME_EVENT 1297u
#define SOUL_EVENT_NOTE_PLAY 1298u
#define SOUL_EVENT_BELL_RING 1299u
#define SOUL_EVENT_BELL_RESONATE 1300u
#define SOUL_EVENT_TNT_PRIME 1301u
#define SOUL_EVENT_SPONGE_ABSORB 1302u
#define SOUL_EVENT_MOISTURE_CHANGE 1303u
#define SOUL_EVENT_CAULDRON_LEVEL_CHANGE 1304u
#define SOUL_EVENT_FLUID_LEVEL_CHANGE 1305u
#define SOUL_EVENT_BLOCK_PHYSICS 1306u
#define SOUL_EVENT_BLOCK_DAMAGE 1307u
#define SOUL_EVENT_BLOCK_DAMAGE_ABORT 1308u
#define SOUL_EVENT_BLOCK_CAN_BUILD 1309u
#define SOUL_EVENT_BLOCK_DISPENSE_ARMOR 1310u
#define SOUL_EVENT_BLOCK_SHEAR_ENTITY 1311u
#define SOUL_EVENT_BLOCK_DISPENSE_LOOT 1312u
#define SOUL_EVENT_BLOCK_REDSTONE 1313u
#define SOUL_EVENT_ENTITY_BLOCK_FORM 1314u
#define SOUL_EVENT_SCULK_BLOOM 1315u
#define SOUL_EVENT_VAULT_DISPLAY_ITEM 1316u
#define SOUL_EVENT_VAULT_CHANGE_STATE 1317u
#define SOUL_EVENT_BEACON_ACTIVATE 1318u
#define SOUL_EVENT_BEACON_DEACTIVATE 1319u
#define SOUL_EVENT_BEACON_APPLY_EFFECT 1320u
#define SOUL_EVENT_BLOCK_BREAK_BLOCK 1321u
#define SOUL_EVENT_BLOCK_BREAK_PROGRESS 1322u
#define SOUL_EVENT_BLOCK_FAILED_DISPENSE 1323u
#define SOUL_EVENT_BLOCK_PRE_DISPENSE 1324u
#define SOUL_EVENT_DRAGON_EGG_FORM 1325u
#define SOUL_EVENT_PLAYER_SHEAR_BLOCK 1326u
#define SOUL_EVENT_TARGET_HIT 1327u
#define SOUL_EVENT_BLOCK_DESTROY 1328u
#define SOUL_EVENT_COMPOST_ITEM 1329u
#define SOUL_EVENT_BLOCK_PHYSICS_BATCH 1330u
#define SOUL_EVENT_INVENTORY_OPEN 1537u
#define SOUL_EVENT_INVENTORY_CLICK 1538u
#define SOUL_EVENT_INVENTORY_DRAG 1539u
#define SOUL_EVENT_INVENTORY_CLOSE 1540u
#define SOUL_EVENT_CRAFT_PREPARE 1541u
#define SOUL_EVENT_CRAFT_ITEM 1542u
#define SOUL_EVENT_ANVIL_PREPARE 1543u
#define SOUL_EVENT_FURNACE_SMELT 1544u
#define SOUL_EVENT_FURNACE_BURN 1545u
#define SOUL_EVENT_FURNACE_EXTRACT 1546u
#define SOUL_EVENT_INVENTORY_MOVE_ITEM 1547u
#define SOUL_EVENT_ENCHANT_ITEM 1548u
#define SOUL_EVENT_BREW 1549u
#define SOUL_EVENT_PREPARE_RESULT 1550u
#define SOUL_EVENT_ENCHANT_PREPARE 1551u
#define SOUL_EVENT_FURNACE_START_SMELT 1552u
#define SOUL_EVENT_CAMPFIRE_START 1553u
#define SOUL_EVENT_BREWING_START 1554u
#define SOUL_EVENT_CAMPFIRE_COOK 1555u
#define SOUL_EVENT_BREWING_FUEL 1556u
#define SOUL_EVENT_INVENTORY_PICKUP_ITEM 1557u
#define SOUL_EVENT_HOPPER_SEARCH 1558u
#define SOUL_EVENT_CRAFTER_CRAFT 1559u
#define SOUL_EVENT_INVENTORY_CREATIVE 1560u
#define SOUL_EVENT_TRADE_SELECT 1561u
#define SOUL_EVENT_PLAYER_TRADE 1562u
#define SOUL_EVENT_VILLAGER_ACQUIRE_TRADE 1563u
#define SOUL_EVENT_VILLAGER_REPLENISH_TRADE 1564u
#define SOUL_EVENT_INVENTORY_SLOT_CHANGE 1565u
#define SOUL_EVENT_ARMOR_CHANGE 1566u
#define SOUL_EVENT_RECIPE_DISCOVER 1568u
#define SOUL_EVENT_MENU_SELECT 1569u
#define SOUL_EVENT_BEACON_EFFECT 1570u
#define SOUL_EVENT_BUNDLE_SELECT 1571u
#define SOUL_EVENT_ANVIL_DAMAGE 1572u
#define SOUL_EVENT_LECTERN_TAKE 1573u
#define SOUL_EVENT_LECTERN_INSERT 1574u
#define SOUL_EVENT_LECTERN_PAGE 1575u
#define SOUL_EVENT_TRADE_RESULT_UPDATE 1576u
#define SOUL_EVENT_MENU_LOCK 1577u
#define SOUL_EVENT_CHUNK_LOAD 1793u
#define SOUL_EVENT_CHUNK_UNLOAD 1794u
#define SOUL_EVENT_WORLD_SAVE 1795u
#define SOUL_EVENT_WEATHER_CHANGE 1796u
#define SOUL_EVENT_TIME_SKIP 1797u
#define SOUL_EVENT_PORTAL_CREATE 1798u
#define SOUL_EVENT_WORLD_LOAD 1799u
#define SOUL_EVENT_WORLD_UNLOAD 1800u
#define SOUL_EVENT_WORLD_OVERLOAD 1801u
#define SOUL_EVENT_GENERIC_GAME_EVENT 1802u
#define SOUL_EVENT_LOOT_GENERATE 1803u
#define SOUL_EVENT_SPAWN_CHANGE 1804u
#define SOUL_EVENT_DIFFICULTY_CHANGE 1805u
#define SOUL_EVENT_GAME_RULE_CHANGE 1806u
#define SOUL_EVENT_BORDER_SIZE_CHANGE 1807u
#define SOUL_EVENT_BORDER_SIZE_FINISH 1808u
#define SOUL_EVENT_BORDER_CENTER_CHANGE 1809u
#define SOUL_EVENT_LIGHTNING_STRIKE 1810u
#define SOUL_EVENT_WORLD_PREGEN_START 1811u
#define SOUL_EVENT_WORLD_PREGEN_FINISH 1812u
#define SOUL_EVENT_CHUNKS_SAVED 1813u
#define SOUL_EVENT_STRUCTURE_GENERATE 1814u
#define SOUL_EVENT_STRUCTURES_LOCATE 1815u
#define SOUL_EVENT_WORLD_INIT 1818u
#define SOUL_EVENT_RAID_TRIGGER 2049u
#define SOUL_EVENT_RAID_SPAWN_WAVE 2050u
#define SOUL_EVENT_RAID_FINISH 2051u
#define SOUL_EVENT_RAID_STOP 2052u
#define SOUL_EVENT_BEDROCK_FORM_RESPONSE 2305u
#define SOUL_EVENT_SERVER_MAINTENANCE 2561u
#define SOUL_EVENT_SERVER_RESTART_SCHEDULE 2562u
#define SOUL_EVENT_SERVER_RESTART_CANCEL 2563u
#define SOUL_EVENT_SERVER_BACKUP_START 2564u
#define SOUL_EVENT_SERVER_BACKUP_FINISH 2565u
#define SOUL_EVENT_TAB_COMPLETE 312u
#define SOUL_EVENT_PLAYER_EDIT_BOOK 313u
#define SOUL_EVENT_PLAYER_HARVEST_BLOCK 314u
#define SOUL_EVENT_PLAYER_ITEM_FRAME_CHANGE 315u
#define SOUL_EVENT_COOKIE_RESPONSE 316u
#define SOUL_EVENT_PERMISSIONS_CHANGED 317u
#define SOUL_EVENT_PLAYER_PICK_BLOCK 318u
#define SOUL_EVENT_PLAYER_PICK_ENTITY 319u
#define SOUL_EVENT_ENTITIES_LOAD 1816u
#define SOUL_EVENT_ENTITIES_UNLOAD 1817u
#define SOUL_EVENT_SERVER_LIST_PING 2566u
#define SOUL_EVENT_TICK_START 2567u
#define SOUL_EVENT_TICK_END 2568u
#define SOUL_EVENT_PLUGIN_ENABLE 2569u
#define SOUL_EVENT_PLUGIN_DISABLE 2570u
#define SOUL_EVENT_RESOURCES_RELOADED 2571u
#define SOUL_EVENT_FIRST_CUSTOM 65536u

/**
 * Flags of `SubscribeSpec::flags`.
 */
#define SOUL_SUBSCRIBE_FLAG_IGNORE_CANCELLED 1u
#define SOUL_SUBSCRIBE_FLAG_NESTED 2u
#define SOUL_SUBSCRIBE_FLAG_CONCURRENT 4u
#define SOUL_SUBSCRIBE_FLAG_BATCH 8u
#define SOUL_SUBSCRIBE_FLAG_BATCH_ONCE 16u
#define SOUL_SUBSCRIBE_FLAG_SOLE 32u
#define SOUL_SUBSCRIBE_FLAG_NOT_SOLE 64u

/**
 * What a player does with an item frame (`ItemFrameChangeEvent::action`). Since 1.30.
 */
#define SOUL_ITEM_FRAME_ACTION_PLACE 0u
#define SOUL_ITEM_FRAME_ACTION_REMOVE 1u
#define SOUL_ITEM_FRAME_ACTION_ROTATE 2u

/**
 * How a player's permission changed (`PermissionsEvent::change`). Since 1.30.
 */
#define SOUL_PERMISSION_CHANGE_GRANTED 0u
#define SOUL_PERMISSION_CHANGE_REVOKED 1u
#define SOUL_PERMISSION_CHANGE_EXPIRED 2u

/**
 * What a player does with a bucket (`BucketEvent::action`). Since 1.3.
 */
#define SOUL_BUCKET_ACTION_EMPTY 0u
#define SOUL_BUCKET_ACTION_FILL 1u

/**
 * Why a login was refused (`LoginEvent::reason`).
 */
#define SOUL_LOGIN_REASON_ALLOWED 0u
#define SOUL_LOGIN_REASON_BANNED 1u
#define SOUL_LOGIN_REASON_NOT_WHITELISTED 2u
#define SOUL_LOGIN_REASON_FULL 3u
#define SOUL_LOGIN_REASON_PLUGIN 4u
#define SOUL_LOGIN_REASON_MAINTENANCE 5u

/**
 * What a player does (`InteractEvent::action`).
 */
#define SOUL_INTERACT_USE_ON_BLOCK 0u
#define SOUL_INTERACT_USE_ITEM 1u
#define SOUL_INTERACT_LEFT_CLICK_BLOCK 2u
#define SOUL_INTERACT_LEFT_CLICK_AIR 3u
#define SOUL_INTERACT_PHYSICAL 4u

/**
 * Why a player is teleported (`PlayerTeleportEvent::cause`).
 */
#define SOUL_TELEPORT_CAUSE_UNKNOWN 0u
#define SOUL_TELEPORT_CAUSE_COMMAND 1u
#define SOUL_TELEPORT_CAUSE_PLUGIN 2u
#define SOUL_TELEPORT_CAUSE_ENDER_PEARL 3u
#define SOUL_TELEPORT_CAUSE_CONSUMABLE 4u
#define SOUL_TELEPORT_CAUSE_SPECTATE 5u
#define SOUL_TELEPORT_CAUSE_END_GATEWAY 6u
#define SOUL_TELEPORT_CAUSE_DISMOUNT 7u
#define SOUL_TELEPORT_CAUSE_NETHER_PORTAL 8u
#define SOUL_TELEPORT_CAUSE_END_PORTAL 9u

/**
 * Why a player respawns (`RespawnLocationEvent::reason`). Since 1.45.
 */
#define SOUL_RESPAWN_REASON_DEATH 0u
#define SOUL_RESPAWN_REASON_END_PORTAL 1u
#define SOUL_RESPAWN_REASON_PLUGIN 2u

/**
 * Resource pack statuses (`ResourcePackEvent::status`), Vanilla's action ids.
 */
#define SOUL_RESOURCE_PACK_STATUS_SUCCESSFULLY_LOADED 0u
#define SOUL_RESOURCE_PACK_STATUS_DECLINED 1u
#define SOUL_RESOURCE_PACK_STATUS_FAILED_DOWNLOAD 2u
#define SOUL_RESOURCE_PACK_STATUS_ACCEPTED 3u
#define SOUL_RESOURCE_PACK_STATUS_DOWNLOADED 4u
#define SOUL_RESOURCE_PACK_STATUS_INVALID_URL 5u
#define SOUL_RESOURCE_PACK_STATUS_FAILED_RELOAD 6u
#define SOUL_RESOURCE_PACK_STATUS_DISCARDED 7u

/**
 * What a player does with a fishing rod (`FishEvent::state`).
 */
#define SOUL_FISH_STATE_FISHING 0u
#define SOUL_FISH_STATE_CAUGHT_ENTITY 1u
#define SOUL_FISH_STATE_CAUGHT_FISH 2u
#define SOUL_FISH_STATE_IN_GROUND 3u
#define SOUL_FISH_STATE_REEL_IN 4u

/**
 * Since 1.2. Formats of `PlayerTextEvent::text_out` beyond `text_format`, for
 * `PLAYER_CHAT` only; hosts before 1.2 ignore them.
 */
#define SOUL_CHAT_FORMAT_CHAT_LINE 2u

/**
 * Since 1.50. What becomes of a dead player's level and experience
 * (`PlayerDeathEvent::level_fate`).
 */
#define SOUL_LEVEL_FATE_WITH_INVENTORY 0u
#define SOUL_LEVEL_FATE_KEEP 1u
#define SOUL_LEVEL_FATE_RESET 2u

/**
 * Why an entity spawns (`EntitySpawnEvent::reason`): Vanilla's `EntitySpawnReason`
 * from 1 on.
 */
#define SOUL_SPAWN_REASON_DEFAULT 0u
#define SOUL_SPAWN_REASON_NATURAL 1u
#define SOUL_SPAWN_REASON_CHUNK_GENERATION 2u
#define SOUL_SPAWN_REASON_SPAWNER 3u
#define SOUL_SPAWN_REASON_STRUCTURE 4u
#define SOUL_SPAWN_REASON_BREEDING 5u
#define SOUL_SPAWN_REASON_MOB_SUMMONED 6u
#define SOUL_SPAWN_REASON_JOCKEY 7u
#define SOUL_SPAWN_REASON_EVENT 8u
#define SOUL_SPAWN_REASON_CONVERSION 9u
#define SOUL_SPAWN_REASON_REINFORCEMENT 10u
#define SOUL_SPAWN_REASON_TRIGGERED 11u
#define SOUL_SPAWN_REASON_BUCKET 12u
#define SOUL_SPAWN_REASON_SPAWN_ITEM_USE 13u
#define SOUL_SPAWN_REASON_COMMAND 14u
#define SOUL_SPAWN_REASON_DISPENSER 15u
#define SOUL_SPAWN_REASON_PATROL 16u
#define SOUL_SPAWN_REASON_TRIAL_SPAWNER 17u
#define SOUL_SPAWN_REASON_DIMENSION_TRAVEL 18u
#define SOUL_SPAWN_REASON_PLUGIN 19u

/**
 * Why a mob changes its target (`EntityTargetEvent::reason`).
 */
#define SOUL_TARGET_REASON_UNKNOWN 0u
#define SOUL_TARGET_REASON_CLOSEST_PLAYER 1u
#define SOUL_TARGET_REASON_CLOSEST_ENTITY 2u
#define SOUL_TARGET_REASON_RETALIATE 3u
#define SOUL_TARGET_REASON_OWNER 4u
#define SOUL_TARGET_REASON_DEFEND_VILLAGE 5u
#define SOUL_TARGET_REASON_FORGET 6u
#define SOUL_TARGET_REASON_ANGER 7u
#define SOUL_TARGET_REASON_PLUGIN 8u

/**
 * Portals (`PortalEvent::portal`).
 */
#define SOUL_PORTAL_KIND_NETHER 0u
#define SOUL_PORTAL_KIND_END 1u
#define SOUL_PORTAL_KIND_END_GATEWAY 2u

/**
 * Why an entity turns into another (`TransformEvent::reason`).
 */
#define SOUL_TRANSFORM_REASON_UNKNOWN 0u
#define SOUL_TRANSFORM_REASON_CURED 1u
#define SOUL_TRANSFORM_REASON_INFECTION 2u
#define SOUL_TRANSFORM_REASON_DROWNED 3u
#define SOUL_TRANSFORM_REASON_FROZEN 4u
#define SOUL_TRANSFORM_REASON_LIGHTNING 5u
#define SOUL_TRANSFORM_REASON_PIGLIN_ZOMBIFIED 6u
#define SOUL_TRANSFORM_REASON_SHEARED 7u
#define SOUL_TRANSFORM_REASON_SPLIT 8u
#define SOUL_TRANSFORM_REASON_METAMORPHOSIS 9u

/**
 * What `AttributeChangeEvent::change` changes.
 */
#define SOUL_ATTRIBUTE_CHANGE_BASE 0u
#define SOUL_ATTRIBUTE_CHANGE_MODIFIER_ADD 1u
#define SOUL_ATTRIBUTE_CHANGE_MODIFIER_REMOVE 2u

/**
 * Why a living entity regains health (`RegainHealthEvent::reason`).
 */
#define SOUL_REGAIN_REASON_REGEN 0u
#define SOUL_REGAIN_REASON_SATIATED 1u
#define SOUL_REGAIN_REASON_EATING 2u
#define SOUL_REGAIN_REASON_ENDER_CRYSTAL 3u
#define SOUL_REGAIN_REASON_MAGIC 4u
#define SOUL_REGAIN_REASON_MAGIC_REGEN 5u
#define SOUL_REGAIN_REASON_WITHER_SPAWN 6u
#define SOUL_REGAIN_REASON_WITHER 7u
#define SOUL_REGAIN_REASON_CUSTOM 8u

/**
 * What sets an entity on fire (`CombustEvent::cause`).
 */
#define SOUL_COMBUST_CAUSE_OTHER 0u
#define SOUL_COMBUST_CAUSE_ENTITY 1u
#define SOUL_COMBUST_CAUSE_BLOCK 2u

/**
 * Since 1.4. What makes a player exhausted (`ExhaustionEvent::reason`).
 */
#define SOUL_EXHAUSTION_REASON_UNKNOWN 0u
#define SOUL_EXHAUSTION_REASON_BLOCK_MINED 1u
#define SOUL_EXHAUSTION_REASON_HUNGER_EFFECT 2u
#define SOUL_EXHAUSTION_REASON_DAMAGED 3u
#define SOUL_EXHAUSTION_REASON_ATTACK 4u
#define SOUL_EXHAUSTION_REASON_JUMP_SPRINT 5u
#define SOUL_EXHAUSTION_REASON_JUMP 6u
#define SOUL_EXHAUSTION_REASON_SWIM 7u
#define SOUL_EXHAUSTION_REASON_WALK_UNDERWATER 8u
#define SOUL_EXHAUSTION_REASON_WALK_ON_WATER 9u
#define SOUL_EXHAUSTION_REASON_CROUCH 10u
#define SOUL_EXHAUSTION_REASON_WALK 11u
#define SOUL_EXHAUSTION_REASON_REGEN 12u
#define SOUL_EXHAUSTION_REASON_SPRINT 13u

/**
 * Since 1.4. What `EntityToggleEvent::toggle` toggles.
 */
#define SOUL_TOGGLE_KIND_GLIDE 0u
#define SOUL_TOGGLE_KIND_SWIM 1u
#define SOUL_TOGGLE_KIND_SIT 2u

/**
 * Since 1.4. What happens to a status effect (`PotionEffectEvent::action`).
 */
#define SOUL_EFFECT_ACTION_ADDED 0u
#define SOUL_EFFECT_ACTION_CHANGED 1u
#define SOUL_EFFECT_ACTION_CLEARED 2u
#define SOUL_EFFECT_ACTION_REMOVED 3u

/**
 * Since 1.4. Why a status effect changes (`PotionEffectEvent::cause`).
 */
#define SOUL_EFFECT_CAUSE_UNKNOWN 0u
#define SOUL_EFFECT_CAUSE_AREA_EFFECT_CLOUD 1u
#define SOUL_EFFECT_CAUSE_ARROW 2u
#define SOUL_EFFECT_CAUSE_ATTACK 3u
#define SOUL_EFFECT_CAUSE_AXOLOTL 4u
#define SOUL_EFFECT_CAUSE_BEACON 5u
#define SOUL_EFFECT_CAUSE_COMMAND 6u
#define SOUL_EFFECT_CAUSE_CONDUIT 7u
#define SOUL_EFFECT_CAUSE_CONVERSION 8u
#define SOUL_EFFECT_CAUSE_DEATH 9u
#define SOUL_EFFECT_CAUSE_DOLPHIN 10u
#define SOUL_EFFECT_CAUSE_EXPIRATION 11u
#define SOUL_EFFECT_CAUSE_FOOD 12u
#define SOUL_EFFECT_CAUSE_ILLUSION 13u
#define SOUL_EFFECT_CAUSE_MILK 14u
#define SOUL_EFFECT_CAUSE_POTION_DRINK 15u
#define SOUL_EFFECT_CAUSE_POTION_SPLASH 16u
#define SOUL_EFFECT_CAUSE_SPIDER_SPAWN 17u
#define SOUL_EFFECT_CAUSE_TOTEM 18u
#define SOUL_EFFECT_CAUSE_TURTLE_HELMET 19u
#define SOUL_EFFECT_CAUSE_VILLAGER_TRADE 20u
#define SOUL_EFFECT_CAUSE_WARDEN 21u
#define SOUL_EFFECT_CAUSE_WITHER_ROSE 22u
#define SOUL_EFFECT_CAUSE_NAUTILUS 23u
#define SOUL_EFFECT_CAUSE_PATROL_CAPTAIN 24u
#define SOUL_EFFECT_CAUSE_PLUGIN 25u

/**
 * Since 1.4. What an `ActionEvent` is; each names the fields it fills. The kind is
 * `GAMEPLAY_ACTION` but for `AIR_CHANGE` (`ENTITY_AIR_CHANGE`) and `ADD_TO_WORLD` /
 * `REMOVE_FROM_WORLD` (`ENTITY_WORLD_CHANGE`).
 */
#define SOUL_GAMEPLAY_ACTION_EXPLOSION_PRIME 0u
#define SOUL_GAMEPLAY_ACTION_ENTITY_TELEPORT 1u
#define SOUL_GAMEPLAY_ACTION_CREEPER_POWER 2u
#define SOUL_GAMEPLAY_ACTION_SLIME_SPLIT 3u
#define SOUL_GAMEPLAY_ACTION_ENTER_LOVE_MODE 4u
#define SOUL_GAMEPLAY_ACTION_SHEAR_ENTITY 5u
#define SOUL_GAMEPLAY_ACTION_LEASH_ENTITY 6u
#define SOUL_GAMEPLAY_ACTION_UNLEASH_ENTITY 7u
#define SOUL_GAMEPLAY_ACTION_EXP_BOTTLE 8u
#define SOUL_GAMEPLAY_ACTION_FIREWORK_EXPLODE 9u
#define SOUL_GAMEPLAY_ACTION_PICKUP_EXPERIENCE 10u
#define SOUL_GAMEPLAY_ACTION_ARMOR_CHANGE 11u
#define SOUL_GAMEPLAY_ACTION_ITEM_COOLDOWN 12u
#define SOUL_GAMEPLAY_ACTION_KNOCKBACK 13u
#define SOUL_GAMEPLAY_ACTION_AIR_CHANGE 14u
#define SOUL_GAMEPLAY_ACTION_ELYTRA_BOOST 15u
#define SOUL_GAMEPLAY_ACTION_RIPTIDE 16u
#define SOUL_GAMEPLAY_ACTION_BREAK_DOOR 17u
#define SOUL_GAMEPLAY_ACTION_SHEEP_REGROW_WOOL 18u
#define SOUL_GAMEPLAY_ACTION_BAT_TOGGLE_SLEEP 19u
#define SOUL_GAMEPLAY_ACTION_ADD_TO_WORLD 20u
#define SOUL_GAMEPLAY_ACTION_REMOVE_FROM_WORLD 21u
#define SOUL_GAMEPLAY_ACTION_DRAGON_PHASE 22u
#define SOUL_GAMEPLAY_ACTION_NAME_ENTITY 23u
#define SOUL_GAMEPLAY_ACTION_STOP_USING_ITEM 24u
#define SOUL_GAMEPLAY_ACTION_ENDERMAN_ESCAPE 25u
#define SOUL_GAMEPLAY_ACTION_CREEPER_IGNITE 26u
#define SOUL_GAMEPLAY_ACTION_EGG_HATCH 27u
#define SOUL_GAMEPLAY_ACTION_PLAYER_JUMP 28u
#define SOUL_GAMEPLAY_ACTION_HANGING_PLACE 29u
#define SOUL_GAMEPLAY_ACTION_HANGING_BREAK 30u
#define SOUL_GAMEPLAY_ACTION_ENTITY_PLACE 31u
#define SOUL_GAMEPLAY_ACTION_ARMOR_STAND_MANIPULATE 32u
#define SOUL_GAMEPLAY_ACTION_BUCKET_ENTITY 33u
#define SOUL_GAMEPLAY_ACTION_OPEN_SIGN 34u
#define SOUL_GAMEPLAY_ACTION_LINGERING_SPLASH 35u
#define SOUL_GAMEPLAY_ACTION_ATTACK_COOLDOWN_RESET 36u
#define SOUL_GAMEPLAY_ACTION_ENTITY_LAND 37u
#define SOUL_GAMEPLAY_ACTION_POSE_CHANGE 38u
#define SOUL_GAMEPLAY_ACTION_CLIENT_TICK_END 39u
#define SOUL_GAMEPLAY_ACTION_ENTITY_MOVE 40u
#define SOUL_GAMEPLAY_ACTION_PLAYER_CHUNK_LOAD 41u
#define SOUL_GAMEPLAY_ACTION_PLAYER_CHUNK_UNLOAD 42u
#define SOUL_GAMEPLAY_ACTION_ENTITY_COLLIDE 43u
#define SOUL_GAMEPLAY_ACTION_EFFECT_TICK 44u
#define SOUL_GAMEPLAY_ACTION_ENTITY_JUMP 45u
#define SOUL_GAMEPLAY_ACTION_ENTITY_PATHFIND 46u
#define SOUL_GAMEPLAY_ACTION_PLAYER_VELOCITY 47u
#define SOUL_GAMEPLAY_ACTION_FAIL_MOVE 48u
#define SOUL_GAMEPLAY_ACTION_ENDERMAN_ATTACK_PLAYER 49u
#define SOUL_GAMEPLAY_ACTION_SPIN_ATTACK 50u
#define SOUL_GAMEPLAY_ACTION_INSIDE_BLOCK 51u
#define SOUL_GAMEPLAY_ACTION_SLIME_SWIM 52u
#define SOUL_GAMEPLAY_ACTION_SLIME_TARGET 53u
#define SOUL_GAMEPLAY_ACTION_SLIME_WANDER 54u
#define SOUL_GAMEPLAY_ACTION_SLIME_CHANGE_DIRECTION 55u
#define SOUL_GAMEPLAY_ACTION_PLAYER_NATURAL_SPAWN 56u
#define SOUL_GAMEPLAY_ACTION_ENTITY_INTERACT 57u
#define SOUL_GAMEPLAY_ACTION_FLOWER_POT_MANIPULATE 58u
#define SOUL_GAMEPLAY_ACTION_ARROW_BODY_COUNT 59u

/**
 * Since 1.10. Why a hanging entity breaks (`gameplay_action::HANGING_BREAK`),
 * Bukkit's `HangingBreakEvent.RemoveCause`.
 */
#define SOUL_HANGING_CAUSE_DEFAULT 0u
#define SOUL_HANGING_CAUSE_ENTITY 1u
#define SOUL_HANGING_CAUSE_EXPLOSION 2u
#define SOUL_HANGING_CAUSE_OBSTRUCTION 3u
#define SOUL_HANGING_CAUSE_PHYSICS 4u

/**
 * Since 1.4. Why a creeper is charged (`gameplay_action::CREEPER_POWER`).
 */
#define SOUL_POWER_CAUSE_LIGHTNING 0u
#define SOUL_POWER_CAUSE_SET_ON 1u
#define SOUL_POWER_CAUSE_SET_OFF 2u

/**
 * Since 1.4. Why a lead comes off (`gameplay_action::UNLEASH_ENTITY`).
 */
#define SOUL_UNLEASH_REASON_HOLDER_GONE 0u
#define SOUL_UNLEASH_REASON_PLAYER_UNLEASH 1u
#define SOUL_UNLEASH_REASON_DISTANCE 2u
#define SOUL_UNLEASH_REASON_LEASHED_GONE 3u
#define SOUL_UNLEASH_REASON_UNKNOWN 4u

/**
 * Since 1.47. Flags of a failed move (`gameplay_action::FAIL_MOVE`).
 */
#define SOUL_FAIL_MOVE_FLAG_ALLOWED 1u
#define SOUL_FAIL_MOVE_FLAG_WARN 2u
#define SOUL_FAIL_MOVE_FLAG_CLIPPED 4u
#define SOUL_FAIL_MOVE_FLAG_UNLOADED_CHUNK 8u

/**
 * Since 1.4. Why an entity is pushed (`gameplay_action::KNOCKBACK`).
 */
#define SOUL_KNOCKBACK_CAUSE_DAMAGE 0u
#define SOUL_KNOCKBACK_CAUSE_ENTITY_ATTACK 1u
#define SOUL_KNOCKBACK_CAUSE_EXPLOSION 2u
#define SOUL_KNOCKBACK_CAUSE_SHIELD_BLOCK 3u
#define SOUL_KNOCKBACK_CAUSE_SWEEP_ATTACK 4u
#define SOUL_KNOCKBACK_CAUSE_PUSH 5u
#define SOUL_KNOCKBACK_CAUSE_UNKNOWN 6u

/**
 * Since 1.4. Why an entity leaves the world (`gameplay_action::REMOVE_FROM_WORLD`).
 */
#define SOUL_REMOVE_CAUSE_DEATH 0u
#define SOUL_REMOVE_CAUSE_DESPAWN 1u
#define SOUL_REMOVE_CAUSE_DROP 2u
#define SOUL_REMOVE_CAUSE_ENTER_BLOCK 3u
#define SOUL_REMOVE_CAUSE_EXPLODE 4u
#define SOUL_REMOVE_CAUSE_HIT 5u
#define SOUL_REMOVE_CAUSE_MERGE 6u
#define SOUL_REMOVE_CAUSE_OUT_OF_WORLD 7u
#define SOUL_REMOVE_CAUSE_PICKUP 8u
#define SOUL_REMOVE_CAUSE_PLAYER_QUIT 9u
#define SOUL_REMOVE_CAUSE_PLUGIN 10u
#define SOUL_REMOVE_CAUSE_TRANSFORMATION 11u
#define SOUL_REMOVE_CAUSE_UNLOAD 12u
#define SOUL_REMOVE_CAUSE_DISCARD 13u

/**
 * Since 1.4. Why an enderman teleports away (`gameplay_action::ENDERMAN_ESCAPE`).
 */
#define SOUL_ESCAPE_REASON_RUNAWAY 0u
#define SOUL_ESCAPE_REASON_INDIRECT 1u
#define SOUL_ESCAPE_REASON_CRITICAL_HIT 2u
#define SOUL_ESCAPE_REASON_STARE 3u
#define SOUL_ESCAPE_REASON_DROWN 4u

/**
 * What set a block on fire (`IgniteEvent::cause`).
 */
#define SOUL_IGNITE_CAUSE_UNKNOWN 0u
#define SOUL_IGNITE_CAUSE_FLINT_AND_STEEL 1u
#define SOUL_IGNITE_CAUSE_LAVA 2u
#define SOUL_IGNITE_CAUSE_LIGHTNING 3u
#define SOUL_IGNITE_CAUSE_SPREAD 4u
#define SOUL_IGNITE_CAUSE_FIREBALL 5u
#define SOUL_IGNITE_CAUSE_EXPLOSION 6u
#define SOUL_IGNITE_CAUSE_ARROW 7u

/**
 * What primed TNT (`TntPrimeEvent::cause`).
 */
#define SOUL_TNT_CAUSE_FIRE 0u
#define SOUL_TNT_CAUSE_REDSTONE 1u
#define SOUL_TNT_CAUSE_PLAYER 2u
#define SOUL_TNT_CAUSE_EXPLOSION 3u
#define SOUL_TNT_CAUSE_PROJECTILE 4u
#define SOUL_TNT_CAUSE_BLOCK_BREAK 5u
#define SOUL_TNT_CAUSE_DISPENSER 6u

/**
 * Why a cauldron changes (`CauldronEvent::reason`).
 */
#define SOUL_CAULDRON_REASON_UNKNOWN 0u
#define SOUL_CAULDRON_REASON_BUCKET_FILL 1u
#define SOUL_CAULDRON_REASON_BUCKET_EMPTY 2u
#define SOUL_CAULDRON_REASON_BOTTLE_FILL 3u
#define SOUL_CAULDRON_REASON_BOTTLE_EMPTY 4u
#define SOUL_CAULDRON_REASON_BANNER_WASH 5u
#define SOUL_CAULDRON_REASON_ARMOR_WASH 6u
#define SOUL_CAULDRON_REASON_SHULKER_WASH 7u
#define SOUL_CAULDRON_REASON_EXTINGUISH 8u
#define SOUL_CAULDRON_REASON_EVAPORATE 9u
#define SOUL_CAULDRON_REASON_NATURAL_FILL 10u

/**
 * Click types of menus (`ClickEvent::click`), Vanilla's ids.
 */
#define SOUL_CLICK_PICKUP 0u
#define SOUL_CLICK_QUICK_MOVE 1u
#define SOUL_CLICK_SWAP 2u
#define SOUL_CLICK_CLONE 3u
#define SOUL_CLICK_THROW 4u
#define SOUL_CLICK_QUICK_CRAFT 5u
#define SOUL_CLICK_PICKUP_ALL 6u

/**
 * Drag types (`DragEvent::drag`).
 */
#define SOUL_DRAG_TYPE_SPLIT 0u
#define SOUL_DRAG_TYPE_ONE_EACH 1u
#define SOUL_DRAG_TYPE_CLONE 2u

/**
 * Flags of menu events.
 */
#define SOUL_MENU_FLAG_PLUGIN 1u
#define SOUL_MENU_FLAG_CLIENT 2u
#define SOUL_MENU_FLAG_REPLACED 4u
#define SOUL_MENU_FLAG_WORLD_LEFT 8u
#define SOUL_MENU_FLAG_PLAYER_LEFT 16u
#define SOUL_MENU_FLAG_UNUSABLE 32u

/**
 * Recipe books, Vanilla's `RecipeBookType` ids.
 */
#define SOUL_RECIPE_BOOK_CRAFTING 0u
#define SOUL_RECIPE_BOOK_FURNACE 1u
#define SOUL_RECIPE_BOOK_BLAST_FURNACE 2u
#define SOUL_RECIPE_BOOK_SMOKER 3u

/**
 * Since 1.43. Which menu prepares its result (`CraftPrepareEvent::flags`).
 */
#define SOUL_CRAFT_PREPARE_CRAFTER 1u
#define SOUL_CRAFT_PREPARE_OPENING 2u

/**
 * Which container a hopper looks for (`HopperSearchEvent::flags`).
 */
#define SOUL_HOPPER_SEARCH_DESTINATION 1u
#define SOUL_HOPPER_SEARCH_FOUND 2u

/**
 * Special slots.
 */
#define SOUL_SLOT_OUTSIDE -999

/**
 * Flags of `VehicleCollisionEvent::flags`.
 */
#define SOUL_VEHICLE_COLLISION_NO_PICKUP 1u
#define SOUL_VEHICLE_COLLISION_NO_COLLISION 2u

/**
 * What caused lightning (`LightningEvent::cause`).
 */
#define SOUL_LIGHTNING_CAUSE_UNKNOWN 0u
#define SOUL_LIGHTNING_CAUSE_WEATHER 1u
#define SOUL_LIGHTNING_CAUSE_TRIDENT 2u
#define SOUL_LIGHTNING_CAUSE_COMMAND 3u
#define SOUL_LIGHTNING_CAUSE_TRAP 4u
#define SOUL_LIGHTNING_CAUSE_CUSTOM 5u

/**
 * Since 1.17. Why the weather changes (`WeatherChangeEvent::cause`).
 */
#define SOUL_WEATHER_CAUSE_NATURAL 0u
#define SOUL_WEATHER_CAUSE_COMMAND 1u

/**
 * Since 1.17. Bits of `WeatherChangeEvent::thunder`: the thunder flag, also while it
 * does not rain.
 */
#define SOUL_WEATHER_THUNDER_BEFORE 1u
#define SOUL_WEATHER_THUNDER_NOW 2u

/**
 * Why a raid stopped (`RaidEvent::reason` of `RAID_STOP`).
 */
#define SOUL_RAID_STOP_REASON_PEACE 0u
#define SOUL_RAID_STOP_REASON_TIMEOUT 1u
#define SOUL_RAID_STOP_REASON_FINISHED 2u
#define SOUL_RAID_STOP_REASON_UNSPAWNABLE 3u
#define SOUL_RAID_STOP_REASON_NOT_IN_VILLAGE 4u

/**
 * Why time skips (`TimeSkipEvent::reason`).
 */
#define SOUL_TIME_SKIP_REASON_NIGHT_SKIP 0u
#define SOUL_TIME_SKIP_REASON_COMMAND 1u
#define SOUL_TIME_SKIP_REASON_CUSTOM 2u

/**
 * The keys a player holds (`InputEvent::keys`), as the client's `player_input`
 * reports them. Since 1.3.
 */
#define SOUL_INPUT_KEY_FORWARD 1u
#define SOUL_INPUT_KEY_BACKWARD 2u
#define SOUL_INPUT_KEY_LEFT 4u
#define SOUL_INPUT_KEY_RIGHT 8u
#define SOUL_INPUT_KEY_JUMP 16u
#define SOUL_INPUT_KEY_SNEAK 32u
#define SOUL_INPUT_KEY_SPRINT 64u

/**
 * Who runs a server command (`ServerCommandEvent::sender`). Since 1.3.
 */
#define SOUL_COMMAND_SENDER_CONSOLE 0u
#define SOUL_COMMAND_SENDER_RCON 1u

/**
 * What reloaded the server's data packs (`ReloadEvent::cause`).
 */
#define SOUL_RELOAD_CAUSE_COMMAND 0u
#define SOUL_RELOAD_CAUSE_PLUGIN 1u

/**
 * Command node kinds (`CommandNode::kind`).
 */
#define SOUL_NODE_LITERAL 0u
#define SOUL_NODE_ARGUMENT 1u

/**
 * Special node indices.
 */
#define SOUL_NODE_INDEX_ROOT 4294967295u

/**
 * Command argument types (`CommandNode::arg_type`, `CommandArg::kind`).
 */
#define SOUL_ARG_BOOL 0u
#define SOUL_ARG_INTEGER 1u
#define SOUL_ARG_LONG 2u
#define SOUL_ARG_FLOAT 3u
#define SOUL_ARG_DOUBLE 4u
#define SOUL_ARG_WORD 5u
#define SOUL_ARG_STRING 6u
#define SOUL_ARG_GREEDY_STRING 7u
#define SOUL_ARG_PLAYER 8u
#define SOUL_ARG_PLAYERS 9u
#define SOUL_ARG_BLOCK_POS 10u
#define SOUL_ARG_ENTITY 11u
#define SOUL_ARG_ENTITIES 12u
#define SOUL_ARG_VEC3 13u
#define SOUL_ARG_ROTATION 14u
#define SOUL_ARG_IDENTIFIER 15u
#define SOUL_ARG_BLOCK_STATE 16u
#define SOUL_ARG_ITEM_STACK 17u
#define SOUL_ARG_COMPONENT 18u
#define SOUL_ARG_NBT_COMPOUND 19u
#define SOUL_ARG_GAME_MODE 20u
#define SOUL_ARG_TIME 21u
#define SOUL_ARG_UUID 22u
#define SOUL_ARG_WORLD 23u
#define SOUL_ARG_FINE_POSITION 24u
#define SOUL_ARG_RESOURCE 25u
#define SOUL_ARG_RESOURCE_KEY 26u
#define SOUL_ARG_NAMED_COLOR 27u
#define SOUL_ARG_HEX_COLOR 28u
#define SOUL_ARG_ITEM_PREDICATE 29u
#define SOUL_ARG_BLOCK_PREDICATE 30u
#define SOUL_ARG_INTEGER_RANGE 31u
#define SOUL_ARG_DOUBLE_RANGE 32u
#define SOUL_ARG_SIGNED_MESSAGE 33u
#define SOUL_ARG_SCOREBOARD_DISPLAY_SLOT 34u
#define SOUL_ARG_OBJECTIVE_CRITERIA 35u
#define SOUL_ARG_ANGLE 36u
#define SOUL_ARG_AXES 37u
#define SOUL_ARG_COLUMN_BLOCK_POS 38u
#define SOUL_ARG_COLUMN_FINE_POSITION 39u
#define SOUL_ARG_PLAYER_PROFILES 40u
#define SOUL_ARG_TEMPLATE_MIRROR 41u
#define SOUL_ARG_TEMPLATE_ROTATION 42u
#define SOUL_ARG_HEIGHTMAP 43u
#define SOUL_ARG_ENTITY_ANCHOR 44u
#define SOUL_ARG_STYLE 45u

/**
 * Command senders (`Sender::kind`).
 */
#define SOUL_SENDER_CONSOLE 0u
#define SOUL_SENDER_PLAYER 1u
#define SOUL_SENDER_COMMAND_BLOCK 2u
#define SOUL_SENDER_ENTITY 3u

/**
 * Answers of a permission provider and of `has_permission`.
 */
#define SOUL_PERMISSION_DENY 0u
#define SOUL_PERMISSION_ALLOW 1u
#define SOUL_PERMISSION_UNDEFINED 2u

/**
 * Flags of `CommandSpec::flags`. Since 1.4.
 */
#define SOUL_COMMAND_FLAG_ASYNC_SUGGEST 1u

/**
 * Who has a registered permission node when no provider decides.
 */
#define SOUL_PERMISSION_DEFAULT_FALSE 0u
#define SOUL_PERMISSION_DEFAULT_TRUE 1u
#define SOUL_PERMISSION_DEFAULT_OP 2u
#define SOUL_PERMISSION_DEFAULT_NOT_OP 3u

/**
 * Sound categories (`SoundSpec::source`, `stop_sound`), as `/playsound`'s sources.
 */
#define SOUL_SOUND_SOURCE_MASTER 0u
#define SOUL_SOUND_SOURCE_MUSIC 1u
#define SOUL_SOUND_SOURCE_RECORD 2u
#define SOUL_SOUND_SOURCE_WEATHER 3u
#define SOUL_SOUND_SOURCE_BLOCK 4u
#define SOUL_SOUND_SOURCE_HOSTILE 5u
#define SOUL_SOUND_SOURCE_NEUTRAL 6u
#define SOUL_SOUND_SOURCE_PLAYER 7u
#define SOUL_SOUND_SOURCE_AMBIENT 8u
#define SOUL_SOUND_SOURCE_VOICE 9u
#define SOUL_SOUND_SOURCE_UI 10u
#define SOUL_SOUND_SOURCE_ANY 4294967295u

/**
 * Bits of `PlayerState::flags`.
 */
#define SOUL_PLAYER_FLAG_ON_GROUND 1u
#define SOUL_PLAYER_FLAG_SPRINTING 2u
#define SOUL_PLAYER_FLAG_SNEAKING 4u
#define SOUL_PLAYER_FLAG_SWIMMING 8u
#define SOUL_PLAYER_FLAG_FALL_FLYING 16u
#define SOUL_PLAYER_FLAG_PASSENGER 32u
#define SOUL_PLAYER_FLAG_DETAILED 65536u
#define SOUL_PLAYER_FLAG_FLYING 131072u
#define SOUL_PLAYER_FLAG_AWAITING_TELEPORT 262144u
#define SOUL_PLAYER_FLAG_CLIENT_LOADED 524288u

/**
 * Bits of `PlayerState::input`: the keys of the client's last `player_input`.
 */
#define SOUL_INPUT_KEY_FORWARD 1u
#define SOUL_INPUT_KEY_BACKWARD 2u
#define SOUL_INPUT_KEY_LEFT 4u
#define SOUL_INPUT_KEY_RIGHT 8u
#define SOUL_INPUT_KEY_JUMP 16u
#define SOUL_INPUT_KEY_SHIFT 32u
#define SOUL_INPUT_KEY_SPRINT 64u

/**
 * The edition of a player's client (`ClientInfo::edition`).
 */
#define SOUL_CLIENT_EDITION_JAVA 0u
#define SOUL_CLIENT_EDITION_BEDROCK 1u

/**
 * Bits of `ClientInfo::flags`.
 */
#define SOUL_CLIENT_FLAG_TRANSLATED 1u
#define SOUL_CLIENT_FLAG_VIRTUAL 2u

/**
 * The input mode of a Bedrock client (`ClientInfo::input_mode`).
 */
#define SOUL_INPUT_MODE_UNKNOWN 0u
#define SOUL_INPUT_MODE_MOUSE 1u
#define SOUL_INPUT_MODE_TOUCH 2u
#define SOUL_INPUT_MODE_GAMEPAD 3u
#define SOUL_INPUT_MODE_MOTION_CONTROLLER 4u

/**
 * Since 1.9. Bits of `PlayerPosition::flags`.
 */
#define SOUL_POSITION_FLAG_ALIVE 1u
#define SOUL_POSITION_FLAG_SPECTATOR 2u

/**
 * Since 1.4. Bits of `SignSpec::flags`.
 */
#define SOUL_SIGN_FLAG_GLOWING 1u
#define SOUL_SIGN_FLAG_HANGING 2u

/**
 * Since 1.4. Equipment slots (`EquipmentItem::slot`), as `EquipmentSlot` numbers
 * them.
 */
#define SOUL_EQUIPMENT_SLOT_MAINHAND 0u
#define SOUL_EQUIPMENT_SLOT_OFFHAND 1u
#define SOUL_EQUIPMENT_SLOT_FEET 2u
#define SOUL_EQUIPMENT_SLOT_LEGS 3u
#define SOUL_EQUIPMENT_SLOT_CHEST 4u
#define SOUL_EQUIPMENT_SLOT_HEAD 5u
#define SOUL_EQUIPMENT_SLOT_BODY 6u
#define SOUL_EQUIPMENT_SLOT_SADDLE 7u

/**
 * Since 1.21. Bits of the `flags` of `Players::lookup_profile`.
 */
#define SOUL_PROFILE_FLAG_TEXTURES 1u
#define SOUL_PROFILE_FLAG_CACHED 2u

/**
 * Scoreboard display slots, Vanilla's `DisplaySlot` ids; the team sidebars follow as
 * `SIDEBAR_TEAM_BLACK + colour index`.
 */
#define SOUL_DISPLAY_SLOT_LIST 0u
#define SOUL_DISPLAY_SLOT_SIDEBAR 1u
#define SOUL_DISPLAY_SLOT_BELOW_NAME 2u
#define SOUL_DISPLAY_SLOT_SIDEBAR_TEAM_BLACK 3u

/**
 * How an objective shows its scores (`RenderType`). Since 1.1.
 */
#define SOUL_RENDER_TYPE_INTEGER 0u
#define SOUL_RENDER_TYPE_HEARTS 1u

/**
 * A number format (`NumberFormat`) and what its value is. Since 1.1.
 */
#define SOUL_NUMBER_FORMAT_NONE 0u
#define SOUL_NUMBER_FORMAT_BLANK 1u
#define SOUL_NUMBER_FORMAT_STYLED 2u
#define SOUL_NUMBER_FORMAT_FIXED 3u

/**
 * Team options (`team_set`), as `/team modify` names them.
 */
#define SOUL_TEAM_OPTION_DISPLAY_NAME 0u
#define SOUL_TEAM_OPTION_COLOR 1u
#define SOUL_TEAM_OPTION_PREFIX 2u
#define SOUL_TEAM_OPTION_SUFFIX 3u
#define SOUL_TEAM_OPTION_FRIENDLY_FIRE 4u
#define SOUL_TEAM_OPTION_SEE_FRIENDLY_INVISIBLES 5u
#define SOUL_TEAM_OPTION_NAMETAG_VISIBILITY 6u
#define SOUL_TEAM_OPTION_DEATH_MESSAGE_VISIBILITY 7u
#define SOUL_TEAM_OPTION_COLLISION_RULE 8u

/**
 * Boss bar colours.
 */
#define SOUL_BOSSBAR_COLOR_PINK 0u
#define SOUL_BOSSBAR_COLOR_BLUE 1u
#define SOUL_BOSSBAR_COLOR_RED 2u
#define SOUL_BOSSBAR_COLOR_GREEN 3u
#define SOUL_BOSSBAR_COLOR_YELLOW 4u
#define SOUL_BOSSBAR_COLOR_PURPLE 5u
#define SOUL_BOSSBAR_COLOR_WHITE 6u

/**
 * Boss bar styles.
 */
#define SOUL_BOSSBAR_STYLE_PROGRESS 0u
#define SOUL_BOSSBAR_STYLE_NOTCHED_6 1u
#define SOUL_BOSSBAR_STYLE_NOTCHED_10 2u
#define SOUL_BOSSBAR_STYLE_NOTCHED_12 3u
#define SOUL_BOSSBAR_STYLE_NOTCHED_20 4u

/**
 * Flags of an entity's boss bar (`EntityBarState::flags`). Since 1.1.
 */
#define SOUL_BOSSBAR_FLAG_DARKEN_SCREEN 1u
#define SOUL_BOSSBAR_FLAG_PLAY_MUSIC 2u
#define SOUL_BOSSBAR_FLAG_CREATE_FOG 4u

/**
 * Since 1.1. Bits of `tick_state`.
 */
#define SOUL_TICK_FLAG_FROZEN 1u
#define SOUL_TICK_FLAG_SPRINTING 2u
#define SOUL_TICK_FLAG_STEPPING 4u
#define SOUL_TICK_FLAG_PAUSED 8u
#define SOUL_TICK_FLAG_PROXY_ENABLED 16u

/**
 * The server's access lists (`access_set`, `access_get`).
 */
#define SOUL_ACCESS_LIST_OPERATOR 0u
#define SOUL_ACCESS_LIST_WHITELIST 1u
#define SOUL_ACCESS_LIST_BAN 2u
#define SOUL_ACCESS_LIST_IP_BAN 3u
#define SOUL_ACCESS_LIST_WHITELIST_ON 4u

/**
 * Properties of entities for `get` and `set` (players too; the `PLAYER_*` ones only
 * players). Flags are `value_tag::BOOL`, counts `value_tag::INT`, the others
 * `value_tag::FLOAT` unless they say otherwise; `set` converts numbers.
 */
#define SOUL_PROP_HEALTH 1u
#define SOUL_PROP_MAX_HEALTH 2u
#define SOUL_PROP_ABSORPTION 3u
#define SOUL_PROP_FIRE_TICKS 4u
#define SOUL_PROP_FREEZE_TICKS 5u
#define SOUL_PROP_AIR 6u
#define SOUL_PROP_FALL_DISTANCE 7u
#define SOUL_PROP_NO_GRAVITY 8u
#define SOUL_PROP_SILENT 9u
#define SOUL_PROP_GLOWING 10u
#define SOUL_PROP_INVULNERABLE 11u
#define SOUL_PROP_NO_AI 12u
#define SOUL_PROP_PERSISTENT 13u
#define SOUL_PROP_CUSTOM_NAME_VISIBLE 14u
#define SOUL_PROP_INVISIBLE 15u
#define SOUL_PROP_ON_GROUND 16u
#define SOUL_PROP_AGE 17u
#define SOUL_PROP_TICKS_LIVED 18u
#define SOUL_PROP_PORTAL_COOLDOWN 19u
#define SOUL_PROP_SNEAKING 20u
#define SOUL_PROP_SPRINTING 21u
#define SOUL_PROP_NETWORK_ID 22u
#define SOUL_PROP_WIDTH 23u
#define SOUL_PROP_HEIGHT 24u
#define SOUL_PROP_YAW 25u
#define SOUL_PROP_PITCH 26u
#define SOUL_PROP_HEAD_YAW 27u
#define SOUL_PROP_BODY_YAW 28u
#define SOUL_PROP_POSE 29u
#define SOUL_PROP_NPC_AI 30u
#define SOUL_PROP_NAVIGATING 31u
#define SOUL_PROP_JUMP 32u
#define SOUL_PROP_NPC_LISTED 33u
#define SOUL_PROP_ITEM_USE_HAND 34u
#define SOUL_PROP_ITEM_USE_REMAINING 35u
#define SOUL_PROP_ITEM_USE_START 36u
#define SOUL_PROP_ITEM_USE_END 37u
#define SOUL_PROP_NO_DAMAGE_TICKS 38u
#define SOUL_PROP_LAST_DAMAGE 39u
#define SOUL_PROP_MAX_NO_DAMAGE_TICKS 40u
#define SOUL_PROP_VISIBLE_BY_DEFAULT 41u
#define SOUL_PROP_READY_TO_SHEAR 42u
#define SOUL_PROP_GLIDING 43u
#define SOUL_PROP_SWIMMING 44u
#define SOUL_PROP_TAMED 45u
#define SOUL_PROP_PLAYING_DEAD 46u
#define SOUL_PROP_SPELL 47u
#define SOUL_PROP_SHIVERING 48u
#define SOUL_PROP_CHARGING 49u
#define SOUL_PROP_ANGER_END 50u
#define SOUL_PROP_COLLIDABLE 51u
#define SOUL_PROP_AWARE 52u
#define SOUL_PROP_INCENDIARY 53u
#define SOUL_PROP_MAX_AIR 54u
#define SOUL_PROP_MAX_DOMESTICATION 55u
#define SOUL_PROP_MOB_PICKUP 56u
#define SOUL_PROP_ARMOR_STAND_TICKS 57u
#define SOUL_PROP_ARMOR_STAND_MOVES 58u
#define SOUL_PROP_MINECART_MAX_SPEED 59u
#define SOUL_PROP_MINECART_SLOW_WHEN_EMPTY 60u
#define SOUL_PROP_SAVED 61u
#define SOUL_PROP_PLAYER_FOOD 64u
#define SOUL_PROP_PLAYER_SATURATION 65u
#define SOUL_PROP_PLAYER_EXHAUSTION 66u
#define SOUL_PROP_PLAYER_XP_LEVEL 67u
#define SOUL_PROP_PLAYER_XP_PROGRESS 68u
#define SOUL_PROP_PLAYER_XP_TOTAL 69u
#define SOUL_PROP_PLAYER_GAME_MODE 70u
#define SOUL_PROP_PLAYER_FLYING 71u
#define SOUL_PROP_PLAYER_MAY_FLY 72u
#define SOUL_PROP_PLAYER_FLY_SPEED 73u
#define SOUL_PROP_PLAYER_WALK_SPEED 74u
#define SOUL_PROP_PLAYER_SELECTED_SLOT 75u
#define SOUL_PROP_PLAYER_SLEEPING_IGNORED 76u
#define SOUL_PROP_PLAYER_TIME 77u
#define SOUL_PROP_PLAYER_TIME_FIXED 78u
#define SOUL_PROP_PLAYER_WEATHER 79u
#define SOUL_PROP_PLAYER_SATURATED_REGEN_RATE 80u
#define SOUL_PROP_PLAYER_UNSATURATED_REGEN_RATE 81u
#define SOUL_PROP_PLAYER_STARVATION_RATE 82u
#define SOUL_PROP_MINECART_DERAILED_X 96u
#define SOUL_PROP_MINECART_DERAILED_Y 97u
#define SOUL_PROP_MINECART_DERAILED_Z 98u
#define SOUL_PROP_MINECART_FLYING_X 99u
#define SOUL_PROP_MINECART_FLYING_Y 100u
#define SOUL_PROP_MINECART_FLYING_Z 101u
#define SOUL_PROP_HOOK_STATE 128u
#define SOUL_PROP_HOOK_OPEN_WATER 129u
#define SOUL_PROP_HOOK_HOOKED 130u
#define SOUL_PROP_HOOK_LURE_TIME 131u
#define SOUL_PROP_HOOK_BITE_TIME 132u
#define SOUL_PROP_EYE_TARGET 133u
#define SOUL_PROP_EYE_SIGNAL_TO 134u
#define SOUL_PROP_EYE_LIFE 135u
#define SOUL_PROP_EYE_DROP 136u
#define SOUL_PROP_BOAT_STATUS 137u
#define SOUL_PROP_SPAWN_REASON 150u
#define SOUL_PROP_ORIGIN 151u
#define SOUL_PROP_ORIGIN_WORLD 152u
#define SOUL_PROP_NO_PHYSICS 153u
#define SOUL_PROP_DEFAULT_GRAVITY 154u
#define SOUL_PROP_JUMPING 155u
#define SOUL_PROP_RIPTIDING 156u
#define SOUL_PROP_NO_ACTION_TICKS 157u
#define SOUL_PROP_AGGRESSIVE 158u
#define SOUL_PROP_KILLER 159u
#define SOUL_PROP_HEAD_ROT_SPEED 160u
#define SOUL_PROP_MAX_HEAD_PITCH 161u
#define SOUL_PROP_PANDA_EATING 162u
#define SOUL_PROP_PANDA_ON_BACK 163u
#define SOUL_PROP_PANDA_ROLLING 164u
#define SOUL_PROP_PANDA_SNEEZING 165u
#define SOUL_PROP_PANDA_SCARED 166u
#define SOUL_PROP_ENDERMAN_SCREAMING 167u
#define SOUL_PROP_ENDERMAN_STARED_AT 168u
#define SOUL_PROP_CAMEL_DASHING 169u
#define SOUL_PROP_DANCING 170u
#define SOUL_PROP_DANCE_TICKS 171u
#define SOUL_PROP_ALLAY_JUKEBOX 172u
#define SOUL_PROP_HOOK_MIN_WAIT 173u
#define SOUL_PROP_HOOK_MAX_WAIT 174u
#define SOUL_PROP_HOOK_MIN_LURE_ANGLE 175u
#define SOUL_PROP_HOOK_MAX_LURE_ANGLE 176u
#define SOUL_PROP_HOOK_APPLY_LURE 177u
#define SOUL_PROP_LIGHTNING_CAUSE 178u
#define SOUL_PROP_VEHICLE_DAMAGE 179u
#define SOUL_PROP_PLAYER_EXP_COOLDOWN 180u
#define SOUL_PROP_PLAYER_IDLE_MILLIS 181u
#define SOUL_PROP_PLAYER_TRANSFERRED 182u
#define SOUL_PROP_PLAYER_DEATH_SCORE 183u
#define SOUL_PROP_PLAYER_FLYING_FALL_DAMAGE 184u
#define SOUL_PROP_PLAYER_VIEW_DISTANCE 185u
#define SOUL_PROP_PLAYER_SIMULATION_DISTANCE 186u
#define SOUL_PROP_PLAYER_FISHING 187u
#define SOUL_PROP_DRAGON_PODIUM 188u
#define SOUL_PROP_TRADING_PLAYER 189u
#define SOUL_PROP_CAN_EXPLODE 190u
#define SOUL_PROP_POSE_FIXED 191u
#define SOUL_PROP_HOOK_MIN_LURE_TIME 192u
#define SOUL_PROP_HOOK_MAX_LURE_TIME 193u
#define SOUL_PROP_ARROWS_IN_BODY 194u
#define SOUL_PROP_ARROW_REMOVE_TIME 195u
#define SOUL_PROP_STINGERS_IN_BODY 196u
#define SOUL_PROP_STINGER_REMOVE_TIME 197u
#define SOUL_PROP_FREEZE_LOCKED 198u
#define SOUL_PROP_AIR_DRAG 199u
#define SOUL_PROP_BOOST_TICKS 200u
#define SOUL_PROP_CURRENT_BOOST_TICKS 201u
#define SOUL_PROP_DESPAWN_IN_PEACEFUL 202u
#define SOUL_PROP_DESPAWNS_IN_PEACEFUL 203u
#define SOUL_PROP_BURNS_IN_DAY 204u
#define SOUL_PROP_MOVE_SIDEWAYS 205u
#define SOUL_PROP_MOVE_UPWARDS 206u
#define SOUL_PROP_MOVE_FORWARDS 207u
#define SOUL_PROP_PLAYER_AFFECTS_SPAWNING 208u
#define SOUL_PROP_FRICTION_STATE 209u
#define SOUL_PROP_PLAYER_ENCHANTMENT_SEED 210u
#define SOUL_PROP_PLAYER_SEEN_CREDITS 211u
#define SOUL_PROP_PLAYER_WARDEN_LEVEL 212u
#define SOUL_PROP_PLAYER_WARDEN_COOLDOWN 213u
#define SOUL_PROP_PLAYER_WARDEN_SINCE_WARNING 214u
#define SOUL_PROP_COMBAT_IN 215u
#define SOUL_PROP_COMBAT_TAKING_DAMAGE 216u
#define SOUL_PROP_COMBAT_DURATION 217u
#define SOUL_PROP_COMBAT_LAST_DAMAGE_TIME 218u
#define SOUL_PROP_FOX_INTERESTED 219u
#define SOUL_PROP_FOX_LEAPING 220u
#define SOUL_PROP_FOX_FACEPLANTED 221u
#define SOUL_PROP_FOX_DEFENDING 222u
#define SOUL_PROP_PANDA_UNHAPPY_TICKS 223u
#define SOUL_PROP_PANDA_SNEEZE_TICKS 224u
#define SOUL_PROP_PANDA_EAT_TICKS 225u
#define SOUL_PROP_CAT_LYING 226u
#define SOUL_PROP_CAT_HEAD_UP 227u
#define SOUL_PROP_WOLF_INTERESTED 228u
#define SOUL_PROP_WOLF_WET 229u
#define SOUL_PROP_POLAR_BEAR_STANDING 230u
#define SOUL_PROP_LLAMA_CARAVAN_HEAD 231u
#define SOUL_PROP_LLAMA_CARAVAN_TAIL 232u
#define SOUL_PROP_WITCH_DRINKING 233u
#define SOUL_PROP_WITCH_POTION_TICKS 234u
#define SOUL_PROP_WOLOLO_TARGET 235u
#define SOUL_PROP_RAIDER_CELEBRATING 236u
#define SOUL_PROP_RAIDER_TICKS_OUTSIDE_RAID 237u
#define SOUL_PROP_CHARGING_CROSSBOW 238u
#define SOUL_PROP_BEE_ROLLING 239u
#define SOUL_PROP_BEE_TIME_SINCE_STING 240u
#define SOUL_PROP_DOLPHIN_TREASURE 241u
#define SOUL_PROP_TURTLE_GOING_HOME 242u
#define SOUL_PROP_TURTLE_LAYING_EGG 243u
#define SOUL_PROP_BAT_TARGET 244u
#define SOUL_PROP_SNIFFER_STATE 245u
#define SOUL_PROP_FROG_TONGUE_TARGET 246u
#define SOUL_PROP_CREEPER_SWELL 247u
#define SOUL_PROP_GUARDIAN_MOVING 248u
#define SOUL_PROP_GUARDIAN_BEAM_TARGET 249u
#define SOUL_PROP_WITHER_TARGET_CENTER 250u
#define SOUL_PROP_WITHER_TARGET_LEFT 251u
#define SOUL_PROP_WITHER_TARGET_RIGHT 252u
#define SOUL_PROP_HORSE_EATING 253u
#define SOUL_PROP_HORSE_REARING 254u
#define SOUL_PROP_COPPER_GOLEM_STATE 255u
#define SOUL_PROP_CREAKING_ACTIVE 256u
#define SOUL_PROP_FISH_SCHOOL_LEADER 257u
#define SOUL_PROP_FISH_SCHOOL_SIZE 258u
#define SOUL_PROP_FISH_MAX_SCHOOL_SIZE 259u
#define SOUL_PROP_TRIDENT_LOYALTY 260u
#define SOUL_PROP_TRIDENT_GLINT 261u
#define SOUL_PROP_LIGHTNING_FLASHES 262u
#define SOUL_PROP_LIGHTNING_LIFE 263u
#define SOUL_PROP_LIGHTNING_VISUAL_ONLY 264u
#define SOUL_PROP_FIREWORK_ATTACHED 265u
#define SOUL_PROP_DRAGON_DEATH_TICKS 266u
#define SOUL_PROP_VEX_OWNER 267u
#define SOUL_PROP_HOOK_MAX_DISTANCE 268u
#define SOUL_PROP_HOOK_RAIN_INFLUENCED 269u
#define SOUL_PROP_HOOK_SKY_INFLUENCED 270u
#define SOUL_PROP_GUARDIAN_LASER_TICKS 271u
#define SOUL_PROP_PHANTOM_SPAWNER 272u
#define SOUL_PROP_SKELETON_POWDER_SNOW_TICKS 273u
#define SOUL_PROP_SULFUR_CUBE_FUSE 274u
#define SOUL_PROP_TRADER_DRINKS_MILK 275u
#define SOUL_PROP_TRADER_DRINKS_POTION 276u
#define SOUL_PROP_WITHER_PORTALS 277u
#define SOUL_PROP_BEE_ROLLING_OVERRIDE 278u
#define SOUL_PROP_CUBE_WANDER 279u
#define SOUL_PROP_FALLING_BLOCK_AUTO_EXPIRE 280u
#define SOUL_PROP_XP_ORB_REASON 281u
#define SOUL_PROP_XP_ORB_SOURCE 282u
#define SOUL_PROP_XP_ORB_TRIGGER 283u
#define SOUL_PROP_SNIFFER_CAN_DIG 284u
#define SOUL_PROP_HURT_DIRECTION 285u
#define SOUL_PROP_CLEAR_POTION_COLOR 286u
#define SOUL_PROP_CLEAR_BASE_POTION 287u
#define SOUL_PROP_FORGET_MEMORY 288u
#define SOUL_PROP_CREEPER_IGNITER 289u
#define SOUL_PROP_PLAYER_SPECTATOR_TARGET 290u

/**
 * Since 1.13. Why an experience orb was added (`prop::XP_ORB_REASON`; Paper's
 * `ExperienceOrb.SpawnReason`).
 */
#define SOUL_XP_ORB_REASON_UNKNOWN 0u
#define SOUL_XP_ORB_REASON_PLAYER_DEATH 1u
#define SOUL_XP_ORB_REASON_ENTITY_DEATH 2u
#define SOUL_XP_ORB_REASON_FURNACE 3u
#define SOUL_XP_ORB_REASON_BREED 4u
#define SOUL_XP_ORB_REASON_VILLAGER_TRADE 5u
#define SOUL_XP_ORB_REASON_FISHING 6u
#define SOUL_XP_ORB_REASON_BLOCK_BREAK 7u
#define SOUL_XP_ORB_REASON_EXP_BOTTLE 8u
#define SOUL_XP_ORB_REASON_GRINDSTONE 9u

/**
 * How `prop::ITEM_USE_END` ends an item use.
 */
#define SOUL_ITEM_USE_END_STOP 0u
#define SOUL_ITEM_USE_END_RELEASE 1u
#define SOUL_ITEM_USE_END_COMPLETE 2u

/**
 * Since 1.2. Actions of `Entities::act`: what entities do that no property or data
 * merge gives. Each says what it takes from `ActionSpec` and what it writes.
 */
#define SOUL_ENTITY_ACTION_CREEPER_EXPLODE 1u
#define SOUL_ENTITY_ACTION_SHEAR 2u
#define SOUL_ENTITY_ACTION_GOAT_RAM 3u
#define SOUL_ENTITY_ACTION_VILLAGER_RESTOCK 4u
#define SOUL_ENTITY_ACTION_VILLAGER_UPDATE_DEMAND 5u
#define SOUL_ENTITY_ACTION_VILLAGER_INCREASE_LEVEL 6u
#define SOUL_ENTITY_ACTION_VILLAGER_ADD_TRADES 7u
#define SOUL_ENTITY_ACTION_VILLAGER_SHAKE_HEAD 8u
#define SOUL_ENTITY_ACTION_VILLAGER_WAKE_UP 9u
#define SOUL_ENTITY_ACTION_VILLAGER_SLEEP 10u
#define SOUL_ENTITY_ACTION_VILLAGER_ZOMBIFY 11u
#define SOUL_ENTITY_ACTION_COLLIDABLE_EXEMPT 12u
#define SOUL_ENTITY_ACTION_LEASH 32u
#define SOUL_ENTITY_ACTION_PLAYER_SLEEP 33u
#define SOUL_ENTITY_ACTION_PLAYER_WAKE_UP 34u
#define SOUL_ENTITY_ACTION_HOOK_PULL 35u
#define SOUL_ENTITY_ACTION_DRAGON_PART 36u
#define SOUL_ENTITY_ACTION_WARDEN_DISTURB 40u
#define SOUL_ENTITY_ACTION_ENDERMAN_TELEPORT 41u
#define SOUL_ENTITY_ACTION_ENDERMAN_TELEPORT_TOWARDS 42u
#define SOUL_ENTITY_ACTION_EXPLODE 43u
#define SOUL_ENTITY_ACTION_RANGED_ATTACK 44u
#define SOUL_ENTITY_ACTION_SHOULDER 45u
#define SOUL_ENTITY_ACTION_SET_SHOULDER 46u
#define SOUL_ENTITY_ACTION_RELEASE_SHOULDER 47u
#define SOUL_ENTITY_ACTION_BREAK_BLOCK 48u
#define SOUL_ENTITY_ACTION_SET_LAST_DEATH 49u
#define SOUL_ENTITY_ACTION_FIREWORK_ATTACH 50u
#define SOUL_ENTITY_ACTION_ALLAY_DUPLICATE 51u
#define SOUL_ENTITY_ACTION_HANGING_REFRESH 52u
#define SOUL_ENTITY_ACTION_CAN_USE_SLOT 53u
#define SOUL_ENTITY_ACTION_PLAYER_ATTACK 54u
#define SOUL_ENTITY_ACTION_RESET_ATTACK_STRENGTH 55u
#define SOUL_ENTITY_ACTION_RESET_FLYING_TICKS 56u
#define SOUL_ENTITY_ACTION_WARDEN_WARN 57u
#define SOUL_ENTITY_ACTION_RIPTIDE 58u
#define SOUL_ENTITY_ACTION_XP_REWARD 59u
#define SOUL_ENTITY_ACTION_IN_DAYLIGHT 60u
#define SOUL_ENTITY_ACTION_COMBAT_RESET 61u
#define SOUL_ENTITY_ACTION_COMBAT_SET_ENTRIES 62u
#define SOUL_ENTITY_ACTION_COMBAT_SIGNIFICANT_FALL 63u
#define SOUL_ENTITY_ACTION_SET_POST_EFFECTS 64u
#define SOUL_ENTITY_ACTION_ARMADILLO_ROLL_UP 65u
#define SOUL_ENTITY_ACTION_ARMADILLO_ROLL_OUT 66u
#define SOUL_ENTITY_ACTION_CREAKING_ACTIVATE 67u
#define SOUL_ENTITY_ACTION_CREAKING_DEACTIVATE 68u
#define SOUL_ENTITY_ACTION_PIGLIN_ITEMS 84u
#define SOUL_ENTITY_ACTION_PIGLIN_SET_ITEMS 85u
#define SOUL_ENTITY_ACTION_SNIFFER_EXPLORED 86u
#define SOUL_ENTITY_ACTION_SNIFFER_EXPLORE 87u
#define SOUL_ENTITY_ACTION_SNIFFER_DIG_POSITION 88u
#define SOUL_ENTITY_ACTION_SULFUR_CUBE_IGNITE 89u
#define SOUL_ENTITY_ACTION_SULFUR_CUBE_SWALLOW 90u
#define SOUL_ENTITY_ACTION_POTION_SPLASH 91u
#define SOUL_ENTITY_ACTION_WITCH_DRINK 92u
#define SOUL_ENTITY_ACTION_EXPLODE_POWER 93u
#define SOUL_ENTITY_ACTION_PROJECTILE_HIT 94u
#define SOUL_ENTITY_ACTION_PROJECTILE_CAN_HIT 95u
#define SOUL_ENTITY_ACTION_HOOK_RESET 96u
#define SOUL_ENTITY_ACTION_HOOK_RETRIEVE 97u
#define SOUL_ENTITY_ACTION_COMBAT_ENTRIES 80u
#define SOUL_ENTITY_ACTION_COMBAT_DEATH_MESSAGE 81u
#define SOUL_ENTITY_ACTION_COMBAT_FALL_LOCATION 82u
#define SOUL_ENTITY_ACTION_POST_EFFECTS 83u

/**
 * Flags of `EffectSpec::flags`.
 */
#define SOUL_EFFECT_FLAG_AMBIENT 1u
#define SOUL_EFFECT_FLAG_HIDE_PARTICLES 2u
#define SOUL_EFFECT_FLAG_HIDE_ICON 4u

/**
 * Attribute modifier operations, as `/attribute`.
 */
#define SOUL_ATTRIBUTE_OP_ADD_VALUE 0u
#define SOUL_ATTRIBUTE_OP_ADD_MULTIPLIED_BASE 1u
#define SOUL_ATTRIBUTE_OP_ADD_MULTIPLIED_TOTAL 2u

/**
 * What a teleport keeps (Vanilla's `Relative`, Bukkit's `TeleportFlag.Relative`), a sum
 * of these. Since 1.23.
 */
#define SOUL_TELEPORT_FLAG_POSITION_X 1u
#define SOUL_TELEPORT_FLAG_POSITION_Y 2u
#define SOUL_TELEPORT_FLAG_POSITION_Z 4u
#define SOUL_TELEPORT_FLAG_VELOCITY_X 32u
#define SOUL_TELEPORT_FLAG_VELOCITY_Y 64u
#define SOUL_TELEPORT_FLAG_VELOCITY_Z 128u
#define SOUL_TELEPORT_FLAG_VELOCITY_ROTATION 256u
#define SOUL_TELEPORT_FLAG_VEHICLE 512u

/**
 * Limits of entity queries.
 */
#define SOUL_ENTITY_LIMITS_MAX_BOX_SIDE 2048u

/**
 * What a plugin goal controls (`GoalSpec::flags`), Vanilla's `Goal.Flag`.
 */
#define SOUL_GOAL_FLAG_MOVE 1u
#define SOUL_GOAL_FLAG_LOOK 2u
#define SOUL_GOAL_FLAG_JUMP 4u
#define SOUL_GOAL_FLAG_TARGET 8u

/**
 * What a plugin goal's tick does (`GoalAction::actions`).
 */
#define SOUL_GOAL_ACTION_MOVE 1u
#define SOUL_GOAL_ACTION_LOOK 2u
#define SOUL_GOAL_ACTION_JUMP 4u
#define SOUL_GOAL_ACTION_TARGET 8u
#define SOUL_GOAL_ACTION_STOP 16u

/**
 * Which Vanilla goals `clear_goals` removes.
 */
#define SOUL_GOAL_CLEAR_GOALS 1u
#define SOUL_GOAL_CLEAR_TARGETS 2u

/**
 * Since 1.1. How a mob's navigation finds its paths (`nav_flags`), as Paper's
 * `Pathfinder` sets them.
 */
#define SOUL_NAV_FLAG_OPEN_DOORS 1u
#define SOUL_NAV_FLAG_PASS_DOORS 2u
#define SOUL_NAV_FLAG_FLOAT 4u

/**
 * Since 1.1. Marks of a `PathPoint`.
 */
#define SOUL_PATH_POINT_NEXT 1u
#define SOUL_PATH_POINT_REACHES 2u

/**
 * What an NPC starts with (`NpcSpec::flags`).
 */
#define SOUL_NPC_FLAG_LISTED 1u
#define SOUL_NPC_FLAG_AI 2u

/**
 * Since 1.8. Properties of a world for `prop` and `set_prop`.
 */
#define SOUL_WORLD_PROP_VOID_DAMAGE 1u
#define SOUL_WORLD_PROP_VOID_DAMAGE_AMOUNT 2u
#define SOUL_WORLD_PROP_VOID_DAMAGE_OFFSET 3u
#define SOUL_WORLD_PROP_BLOCK_ENTITIES 4u
#define SOUL_WORLD_PROP_TICKING_BLOCK_ENTITIES 5u
#define SOUL_WORLD_PROP_HARDCORE 6u
#define SOUL_WORLD_PROP_DIFFICULTY 7u
#define SOUL_WORLD_PROP_RAINING 8u
#define SOUL_WORLD_PROP_THUNDERING 9u
#define SOUL_WORLD_PROP_MAX_TNT_PER_TICK 10u

/**
 * Since 1.10. Which points of interest `poi` finds (Paper's `PoiType.Occupancy`,
 * Vanilla's `PoiManager.Occupancy`).
 */
#define SOUL_POI_OCCUPANCY_HAS_SPACE 0u
#define SOUL_POI_OCCUPANCY_IS_OCCUPIED 1u
#define SOUL_POI_OCCUPANCY_ANY 2u

/**
 * Since 1.8. Whose plugin data `plugin_data` and `set_plugin_data` mean.
 */
#define SOUL_DATA_SCOPE_WORLD 0u
#define SOUL_DATA_SCOPE_CHUNK 1u

/**
 * Weather.
 */
#define SOUL_WEATHER_CLEAR 0u
#define SOUL_WEATHER_RAIN 1u
#define SOUL_WEATHER_THUNDER 2u

/**
 * The environment of a world: its dimension type.
 */
#define SOUL_ENVIRONMENT_NORMAL 0u
#define SOUL_ENVIRONMENT_NETHER 1u
#define SOUL_ENVIRONMENT_THE_END 2u
#define SOUL_ENVIRONMENT_CUSTOM 3u

/**
 * Since 1.5. The categories of natural spawning (`MobCategory` without `misc`, in
 * Vanilla's order): `spawn_limit`, `ticks_per_spawn`.
 */
#define SOUL_SPAWN_CATEGORY_MONSTER 0u
#define SOUL_SPAWN_CATEGORY_CREATURE 1u
#define SOUL_SPAWN_CATEGORY_AMBIENT 2u
#define SOUL_SPAWN_CATEGORY_AXOLOTLS 3u
#define SOUL_SPAWN_CATEGORY_UNDERGROUND_WATER_CREATURE 4u
#define SOUL_SPAWN_CATEGORY_WATER_CREATURE 5u
#define SOUL_SPAWN_CATEGORY_WATER_AMBIENT 6u

/**
 * Since 1.5. What natural spawning spawns in a world (`spawn_flags`, Bukkit's
 * `setSpawnFlags`); both by default.
 */
#define SOUL_SPAWN_FLAG_MONSTERS 1u
#define SOUL_SPAWN_FLAG_ANIMALS 2u

/**
 * Since 1.5. Actions of `dragon_fight_act` (Bukkit's `DragonBattle`).
 */
#define SOUL_DRAGON_FIGHT_ACTION_GENERATE_PORTAL 1u
#define SOUL_DRAGON_FIGHT_ACTION_RESET_CRYSTALS 2u
#define SOUL_DRAGON_FIGHT_ACTION_SET_RESPAWN_PHASE 3u
#define SOUL_DRAGON_FIGHT_ACTION_INITIATE_RESPAWN 4u
#define SOUL_DRAGON_FIGHT_ACTION_SET_PREVIOUSLY_KILLED 5u
#define SOUL_DRAGON_FIGHT_ACTION_SPAWN_GATEWAY 6u

/**
 * Flags of `WorldCreate`.
 */
#define SOUL_WORLD_CREATE_FLAG_SEED 1u
#define SOUL_WORLD_CREATE_FLAG_NO_STRUCTURES 2u
#define SOUL_WORLD_CREATE_FLAG_EXISTING 4u
#define SOUL_WORLD_CREATE_FLAG_SPAWN 8u
#define SOUL_WORLD_CREATE_FLAG_FLAT_BASE 16u
#define SOUL_WORLD_CREATE_FLAG_AMPLIFIED_BASE 32u
#define SOUL_WORLD_CREATE_FLAG_LARGE_BIOMES_BASE 64u

/**
 * Flags of `WorldInfo`.
 */
#define SOUL_WORLD_FLAG_LOADED 1u
#define SOUL_WORLD_FLAG_EXTRA 2u
#define SOUL_WORLD_FLAG_FLAT 4u

/**
 * Flags of an explosion (`explode`, the event `ENTITY_EXPLODE`).
 */
#define SOUL_EXPLODE_FLAG_BREAK_BLOCKS 1u
#define SOUL_EXPLODE_FLAG_FIRE 2u

/**
 * What a ray stops at (`raytrace`).
 */
#define SOUL_RAYTRACE_FLAG_BLOCKS 1u
#define SOUL_RAYTRACE_FLAG_FLUIDS 2u
#define SOUL_RAYTRACE_FLAG_ENTITIES 4u
#define SOUL_RAYTRACE_FLAG_OUTLINE 8u
#define SOUL_RAYTRACE_FLAG_SOURCE_FLUIDS 16u

/**
 * What `place_feature` does (`FeatureSpec::flags`).
 */
#define SOUL_FEATURE_FLAG_SEEDED 1u
#define SOUL_FEATURE_FLAG_CAPTURE 2u

/**
 * What a ray hit (`RayHit::kind`).
 */
#define SOUL_RAY_HIT_MISS 0u
#define SOUL_RAY_HIT_BLOCK 1u
#define SOUL_RAY_HIT_ENTITY 2u

/**
 * What collision queries collide with besides blocks (`collision_boxes`, `box_check`).
 */
#define SOUL_COLLIDE_FLAG_BORDER 1u

/**
 * What `box_check` found in a box.
 */
#define SOUL_BOX_HIT_COLLISION 1u
#define SOUL_BOX_HIT_LIQUID 2u

/**
 * Bits of `MoveQuery::flags`, `MoveResult::flags` and of the event `PLAYER_MOVE`.
 */
#define SOUL_MOVE_FLAG_ON_GROUND 1u
#define SOUL_MOVE_FLAG_COLLIDED_X 2u
#define SOUL_MOVE_FLAG_COLLIDED_Y 4u
#define SOUL_MOVE_FLAG_COLLIDED_Z 8u
#define SOUL_MOVE_FLAG_HORIZONTAL_COLLISION 16u

/**
 * How `strike_lightning` strikes. Since 1.1.
 */
#define SOUL_LIGHTNING_FLAG_VISUAL_ONLY 1u

/**
 * Limits of `set_view_distance` and `set_simulation_distance` in chunks. Since 1.3.
 */
#define SOUL_DISTANCE_LIMITS_MIN 2
#define SOUL_DISTANCE_LIMITS_MAX 32

/**
 * Limits of the physics queries.
 */
#define SOUL_QUERY_LIMITS_MAX_EXTENT 64u
#define SOUL_QUERY_LIMITS_MAX_POI_RADIUS 256u

/**
 * How blocks are changed (`set`, `set_box`): `UPDATE` or `NO_PHYSICS`, since 1.8
 * optionally with `SKIP_BLOCK_ENTITY_DROPS`. Other bits are invalid.
 */
#define SOUL_SET_MODE_UPDATE 0u
#define SOUL_SET_MODE_NO_PHYSICS 1u
#define SOUL_SET_MODE_SKIP_BLOCK_ENTITY_DROPS 256u
#define SOUL_SET_MODE_LOAD_EDGE_CHUNKS 512u
#define SOUL_SET_MODE_VANILLA_FLAGS 1024u

/**
 * Limits of block boxes.
 */
#define SOUL_BLOCK_LIMITS_MAX_BOX_VOLUME 16777216u

/**
 * Since 1.6. Properties of a block position for `prop` and `set_prop`.
 */
#define SOUL_BLOCK_PROP_TEMPERATURE 1u
#define SOUL_BLOCK_PROP_SIGN_EDITOR 2u
#define SOUL_BLOCK_PROP_LID_OPEN 3u
#define SOUL_BLOCK_PROP_CHEST_BLOCKED 4u
#define SOUL_BLOCK_PROP_FURNACE_COOK_SPEED 5u
#define SOUL_BLOCK_PROP_CAMPFIRE_STOPPED 6u
#define SOUL_BLOCK_PROP_BREWING_RECIPE_TIME 7u
#define SOUL_BLOCK_PROP_SCULK_LISTENER_RANGE 8u
#define SOUL_BLOCK_PROP_CREAKING_HEART_CREAKING 9u
#define SOUL_BLOCK_PROP_ENDER_CHEST_BLOCKED 10u
#define SOUL_BLOCK_PROP_CLEAR_CUSTOM_NAME 11u
#define SOUL_BLOCK_PROP_CLEAR_PROFILE 12u
#define SOUL_BLOCK_PROP_CLEAR_NOTE_BLOCK_SOUND 13u
#define SOUL_BLOCK_PROP_CLEAR_EXIT_PORTAL 14u
#define SOUL_BLOCK_PROP_CLEAR_FLOWER 15u

/**
 * Since 1.7. Actions of `Blocks::act` on the block at a position. Each says what it
 * takes from `BlockActionSpec` and what it writes; `status::INVALID_ARGUMENT` for
 * a block of another kind.
 */
#define SOUL_BLOCK_ACTION_JUKEBOX_START 1u
#define SOUL_BLOCK_ACTION_JUKEBOX_EJECT 2u
#define SOUL_BLOCK_ACTION_POT_WOBBLE 3u
#define SOUL_BLOCK_ACTION_CATALYST_BLOOM 4u
#define SOUL_BLOCK_ACTION_SHRIEKER_SHRIEK 5u
#define SOUL_BLOCK_ACTION_CREAKING_HEART_SPAWN 6u
#define SOUL_BLOCK_ACTION_CREAKING_HEART_SPREAD 7u
#define SOUL_BLOCK_ACTION_BREAK_AS_PLAYER 8u

/**
 * What `destroy` does besides removing the block. Since 1.1.
 */
#define SOUL_DESTROY_FLAG_DROP_ITEMS 1u
#define SOUL_DESTROY_FLAG_DROP_XP 2u
#define SOUL_DESTROY_FLAG_EFFECTS 4u
#define SOUL_DESTROY_FLAG_CHECK_TOOL 8u

/**
 * Which redstone signal `signal` reads. Since 1.1.
 */
#define SOUL_SIGNAL_KIND_DIRECT_TO 0u
#define SOUL_SIGNAL_KIND_NEIGHBOR 1u
#define SOUL_SIGNAL_KIND_SIGNAL 2u
#define SOUL_SIGNAL_KIND_DIRECT 3u

/**
 * Which tick `tick_block` runs. Since 1.1.
 */
#define SOUL_TICK_KIND_SCHEDULED 0u
#define SOUL_TICK_KIND_RANDOM 1u
#define SOUL_TICK_KIND_FLUID 2u

/**
 * Which support of a face `face_sturdy` checks (`SupportType`). Since 1.4.
 */
#define SOUL_SUPPORT_TYPE_FULL 0u
#define SOUL_SUPPORT_TYPE_CENTER 1u
#define SOUL_SUPPORT_TYPE_RIGID 2u

/**
 * Since 1.10. The heightmaps of a chunk Vanilla keeps (`Heightmap.Types`) for
 * `heights`.
 */
#define SOUL_HEIGHTMAP_WORLD_SURFACE 0u
#define SOUL_HEIGHTMAP_OCEAN_FLOOR 1u
#define SOUL_HEIGHTMAP_MOTION_BLOCKING 2u
#define SOUL_HEIGHTMAP_MOTION_BLOCKING_NO_LEAVES 3u

/**
 * How far a chunk is loaded, Vanilla's `FullChunkStatus`.
 */
#define SOUL_CHUNK_STATE_UNLOADED 0u
#define SOUL_CHUNK_STATE_FULL 1u
#define SOUL_CHUNK_STATE_BLOCK_TICKING 2u
#define SOUL_CHUNK_STATE_ENTITY_TICKING 3u

/**
 * Options of `read` and `write` (`ChunkData::flags`).
 */
#define SOUL_BATCH_FLAG_LOAD 1u
#define SOUL_BATCH_FLAG_UPDATE 2u
#define SOUL_BATCH_FLAG_REPLACE_BLOCK_ENTITIES 4u

/**
 * Since 1.4. Limits of the chunks interface.
 */
#define SOUL_CHUNK_LIMITS_MAX_CAPTURE_BATCH 4096u

/**
 * Options of `request`.
 */
#define SOUL_CHUNK_REQUEST_FLAG_GENERATE 1u

/**
 * Since 1.6. Kinds of `Holder`: what holds the slots.
 */
#define SOUL_HOLDER_ENTITY 1u
#define SOUL_HOLDER_BLOCK 2u
#define SOUL_HOLDER_BLOCK_ENTITY 3u
#define SOUL_HOLDER_CONTAINER 4u
#define SOUL_HOLDER_MENU 5u

/**
 * The owner of a live menu's top slots.
 */
#define SOUL_MENU_OWNER_BLOCK 1u
#define SOUL_MENU_OWNER_DOUBLE 2u
#define SOUL_MENU_OWNER_PLAYER 3u
#define SOUL_MENU_OWNER_ENDER 4u
#define SOUL_MENU_OWNER_TRADER 5u
#define SOUL_MENU_OWNER_STATION 6u
#define SOUL_MENU_OWNER_ENTITY 7u
#define SOUL_MENU_OWNER_MOUNT 8u

/**
 * Recipe types, as the recipe files name them.
 */
#define SOUL_RECIPE_TYPE_UNKNOWN 0u
#define SOUL_RECIPE_TYPE_SHAPED 1u
#define SOUL_RECIPE_TYPE_SHAPELESS 2u
#define SOUL_RECIPE_TYPE_TRANSMUTE 3u
#define SOUL_RECIPE_TYPE_SMELTING 4u
#define SOUL_RECIPE_TYPE_BLASTING 5u
#define SOUL_RECIPE_TYPE_SMOKING 6u
#define SOUL_RECIPE_TYPE_CAMPFIRE_COOKING 7u
#define SOUL_RECIPE_TYPE_STONECUTTING 8u
#define SOUL_RECIPE_TYPE_SMITHING_TRANSFORM 9u
#define SOUL_RECIPE_TYPE_SMITHING_TRIM 10u
#define SOUL_RECIPE_TYPE_BREWING 11u

/**
 * Recipe book categories, as the recipe files name them.
 */
#define SOUL_RECIPE_CATEGORY_UNKNOWN 0u
#define SOUL_RECIPE_CATEGORY_BUILDING 1u
#define SOUL_RECIPE_CATEGORY_REDSTONE 2u
#define SOUL_RECIPE_CATEGORY_EQUIPMENT 3u
#define SOUL_RECIPE_CATEGORY_MISC 4u
#define SOUL_RECIPE_CATEGORY_FOOD 5u
#define SOUL_RECIPE_CATEGORY_BLOCKS 6u

/**
 * What a `RecipeChoice` names.
 */
#define SOUL_CHOICE_KIND_UNKNOWN 0u
#define SOUL_CHOICE_KIND_ITEM 1u
#define SOUL_CHOICE_KIND_TAG 2u
#define SOUL_CHOICE_KIND_STACK 3u

/**
 * Advancement frames (`AdvancementType`).
 */
#define SOUL_ADVANCEMENT_FRAME_TASK 0u
#define SOUL_ADVANCEMENT_FRAME_CHALLENGE 1u
#define SOUL_ADVANCEMENT_FRAME_GOAL 2u

/**
 * Flags of `TaskSpec::flags`. Since 1.1.
 */
#define SOUL_TASK_FLAG_BETWEEN_TICKS 1u

/**
 * Protocol states of packets.
 */
#define SOUL_PACKET_STATE_HANDSHAKE 0u
#define SOUL_PACKET_STATE_STATUS 1u
#define SOUL_PACKET_STATE_LOGIN 2u
#define SOUL_PACKET_STATE_CONFIGURATION 3u
#define SOUL_PACKET_STATE_PLAY 4u

/**
 * Packet directions.
 */
#define SOUL_PACKET_DIRECTION_CLIENTBOUND 0u
#define SOUL_PACKET_DIRECTION_SERVERBOUND 1u

/**
 * Special packet ids.
 */
#define SOUL_PACKET_ID_ANY -1

/**
 * Flags of a packet listener (`PacketSpec::flags`).
 */
#define SOUL_PACKET_LISTEN_BROADCAST 1u
#define SOUL_PACKET_LISTEN_IGNORE_CANCELLED 2u
#define SOUL_PACKET_LISTEN_CONCURRENT 4u

/**
 * Flags of a packet event (`PacketEvent::flags`).
 */
#define SOUL_PACKET_EVENT_BROADCAST 1u
#define SOUL_PACKET_EVENT_REPLACED 2u

/**
 * Flags of `send` and `receive`.
 */
#define SOUL_PACKET_SEND_SKIP_LISTENERS 1u

/**
 * Since 1.4. Flags of `decode` and `encode`.
 */
#define SOUL_PACKET_VALUE_SNBT 1u

/**
 * Where `PacketOut::insert` and `PacketOut::transaction` put a packet.
 */
#define SOUL_PACKET_PLACE_BEFORE 0u
#define SOUL_PACKET_PLACE_AFTER 1u

/**
 * Transaction ids.
 */
#define SOUL_TRANSACTION_ID_FIRST 1073741824

/**
 * Limits of the network interface.
 */
#define SOUL_NETWORK_LIMITS_MAX_BODY 8388608u
#define SOUL_NETWORK_LIMITS_MAX_PLUGIN_MESSAGE 32767u
#define SOUL_NETWORK_LIMITS_MAX_CHANNELS 128u
#define SOUL_NETWORK_LIMITS_MAX_PENDING_TRANSACTIONS 65536u
#define SOUL_NETWORK_LIMITS_MAX_FILTER 256u

/**
 * Since 1.5. Kinds of `HttpEvent`.
 */
#define SOUL_HTTP_EVENT_REQUEST 0u
#define SOUL_HTTP_EVENT_DATA 1u
#define SOUL_HTTP_EVENT_WRITABLE 2u
#define SOUL_HTTP_EVENT_CLOSED 3u

/**
 * Since 1.5. Limits of HTTP connections on the game port.
 */
#define SOUL_HTTP_LIMITS_MAX_HEAD 8192u
#define SOUL_HTTP_LIMITS_MAX_BUFFERED 4194304u
#define SOUL_HTTP_LIMITS_IDLE_SECONDS 30u

/**
 * When a chunk populator runs (`PopulatorSpec::stage`).
 */
#define SOUL_GEN_STAGE_AFTER_SURFACE 1u
#define SOUL_GEN_STAGE_AFTER_FEATURES 2u

/**
 * The generation steps of a plugin generator (`GenStepMask`): flags of the masks and
 * the ids `run_step` gets. In each step the built-in part runs first, then the
 * plugin's.
 */
#define SOUL_GEN_STEP_NOISE 1u
#define SOUL_GEN_STEP_SURFACE 2u
#define SOUL_GEN_STEP_CAVES 4u
#define SOUL_GEN_STEP_DECORATIONS 8u
#define SOUL_GEN_STEP_STRUCTURES 16u
#define SOUL_GEN_STEP_MOBS 32u
#define SOUL_GEN_STEP_BIOMES 64u
#define SOUL_GEN_STEP_POPULATE 128u
#define SOUL_GEN_STEP_BEDROCK 256u

/**
 * Since 1.2. The records of a player in a player data store.
 */
#define SOUL_PLAYER_RECORD_DATA 1u
#define SOUL_PLAYER_RECORD_STATS 2u
#define SOUL_PLAYER_RECORD_ADVANCEMENTS 3u

/**
 * Flags of `GeneratorSpec::flags`.
 */
#define SOUL_GENERATOR_FLAG_REPLACE 1u
#define SOUL_GENERATOR_FLAG_BLOCK_ENTITIES 2u

/**
 * Since 1.8. The axes a density function's value depends on
 * (`DensityInstance::axes`).
 */
#define SOUL_DENSITY_AXIS_X 1u
#define SOUL_DENSITY_AXIS_Y 2u
#define SOUL_DENSITY_AXIS_Z 4u

/**
 * Since 1.13. Flags of `DensityInstance::flags`.
 */
#define SOUL_DENSITY_FLAG_WRAP 1u

/**
 * Limits of hosting.
 */
#define SOUL_HOSTING_LIMITS_MAX_HOSTED_PLUGINS 4096u

/**
 * Since 1.1. States of a child plugin (`set_child_state`).
 */
#define SOUL_CHILD_STATE_LOADING 0u
#define SOUL_CHILD_STATE_ENABLED 1u
#define SOUL_CHILD_STATE_DISABLED 2u
#define SOUL_CHILD_STATE_CRASHED 3u

/**
 * Limits of forms.
 */
#define SOUL_FORM_LIMITS_MAX_FORM_JSON 262144u

/**
 * Which optional fields of `LootParams` are set (`LootParams::flags`).
 */
#define SOUL_LOOT_FLAG_SEED 1u
#define SOUL_LOOT_FLAG_ENTITY 2u
#define SOUL_LOOT_FLAG_KILLER 4u

/**
 * Raid states (`Raid.RaidStatus`, `RaidInfo::status`).
 */
#define SOUL_RAID_STATUS_ONGOING 0u
#define SOUL_RAID_STATUS_VICTORY 1u
#define SOUL_RAID_STATUS_LOSS 2u
#define SOUL_RAID_STATUS_STOPPED 3u

/**
 * Flags of `MapInfo`.
 */
#define SOUL_MAP_FLAG_TRACKING_POSITION 1u
#define SOUL_MAP_FLAG_UNLIMITED_TRACKING 2u
#define SOUL_MAP_FLAG_LOCKED 4u

/**
 * Limits of maps.
 */
#define SOUL_MAP_LIMITS_COLORS 16384u
#define SOUL_MAP_LIMITS_MAX_SCALE 4u

/**
 * Animations of an entity (`AnimationSpec::kind`).
 */
#define SOUL_ANIMATION_SWING_MAIN_HAND 0u
#define SOUL_ANIMATION_SWING_OFF_HAND 1u
#define SOUL_ANIMATION_WAKE_UP 2u
#define SOUL_ANIMATION_CRITICAL_HIT 3u
#define SOUL_ANIMATION_MAGIC_CRITICAL_HIT 4u
#define SOUL_ANIMATION_HURT 5u
#define SOUL_ANIMATION_PICKUP 6u
#define SOUL_ANIMATION_ENTITY_EVENT 7u

/**
 * Screens over the whole view (`Client::show_screen`).
 */
#define SOUL_SCREEN_CREDITS 0u
#define SOUL_SCREEN_DEMO 1u
#define SOUL_SCREEN_ELDER_GUARDIAN 2u
#define SOUL_SCREEN_ELDER_GUARDIAN_SILENT 3u

/**
 * Points of an entity (`LookSpec`).
 */
#define SOUL_LOOK_ANCHOR_FEET 0u
#define SOUL_LOOK_ANCHOR_EYES 1u

/**
 * Flags of `LookSpec::flags`.
 */
#define SOUL_LOOK_FLAG_AT_ENTITY 1u

/**
 * Flags of `LevelEventSpec::flags`.
 */
#define SOUL_LEVEL_EVENT_FLAG_GLOBAL 1u

/**
 * Flags of a boss bar (`BarSpec::flags`).
 */
#define SOUL_BAR_FLAG_DARKEN_SCREEN 1u
#define SOUL_BAR_FLAG_PLAY_MUSIC 2u
#define SOUL_BAR_FLAG_CREATE_FOG 4u

/**
 * Flags of a team of a board (`TeamSpec::flags`).
 */
#define SOUL_TEAM_FLAG_FRIENDLY_FIRE 1u
#define SOUL_TEAM_FLAG_SEE_FRIENDLY_INVISIBLES 2u

/**
 * Flags of a tab list entry (`TabEntry::flags`).
 */
#define SOUL_TAB_FLAG_LISTED 1u
#define SOUL_TAB_FLAG_SHOW_HAT 2u

/**
 * Flags of a map update (`MapUpdate::flags`).
 */
#define SOUL_MAP_UPDATE_FLAG_LOCKED 1u
#define SOUL_MAP_UPDATE_FLAG_COLORS 2u
#define SOUL_MAP_UPDATE_FLAG_CURSORS 4u

/**
 * Actions of `Client::chat_completions`.
 */
#define SOUL_COMPLETION_ACTION_ADD 0u
#define SOUL_COMPLETION_ACTION_REMOVE 1u
#define SOUL_COMPLETION_ACTION_SET 2u

/**
 * Kinds of server links (`ServerLink::kind`), Vanilla's `KnownLinkType` ids.
 */
#define SOUL_SERVER_LINK_REPORT_BUG 0u
#define SOUL_SERVER_LINK_COMMUNITY_GUIDELINES 1u
#define SOUL_SERVER_LINK_SUPPORT 2u
#define SOUL_SERVER_LINK_STATUS 3u
#define SOUL_SERVER_LINK_FEEDBACK 4u
#define SOUL_SERVER_LINK_COMMUNITY 5u
#define SOUL_SERVER_LINK_WEBSITE 6u
#define SOUL_SERVER_LINK_FORUMS 7u
#define SOUL_SERVER_LINK_NEWS 8u
#define SOUL_SERVER_LINK_ANNOUNCEMENTS 9u
#define SOUL_SERVER_LINK_CUSTOM 4294967295u

/**
 * Limits of the client views.
 */
#define SOUL_CLIENT_LIMITS_MAX_HANDLES 4096u
#define SOUL_CLIENT_LIMITS_MAX_COOKIE 5120u
#define SOUL_CLIENT_LIMITS_MAX_LINKS 64u
#define SOUL_CLIENT_LIMITS_MAX_NAMES 4096u
#define SOUL_CLIENT_LIMITS_MAX_ENTITY_VIEWS 1024u

/**
 * Rotations of a placed template (`PlaceSpec::rotation`), clockwise seen from above.
 */
#define SOUL_ROTATION_NONE 0u
#define SOUL_ROTATION_CLOCKWISE_90 1u
#define SOUL_ROTATION_CLOCKWISE_180 2u
#define SOUL_ROTATION_COUNTERCLOCKWISE_90 3u

/**
 * Mirrors of a placed template (`PlaceSpec::mirror`).
 */
#define SOUL_MIRROR_NONE 0u
#define SOUL_MIRROR_LEFT_RIGHT 1u
#define SOUL_MIRROR_FRONT_BACK 2u

/**
 * Flags of `Structures::capture`.
 */
#define SOUL_CAPTURE_FLAG_ENTITIES 1u

/**
 * Flags of `PlaceSpec::flags`.
 */
#define SOUL_PLACE_FLAG_ENTITIES 1u
#define SOUL_PLACE_FLAG_STRICT 2u

/**
 * Flags of `Structures::store`.
 */
#define SOUL_STORE_FLAG_SAVE 1u

/**
 * Flags of `Structures::forget`.
 */
#define SOUL_FORGET_FLAG_DELETE 1u

/**
 * Special palette indices (`PlaceSpec::palette`).
 */
#define SOUL_PALETTE_RANDOM -1

/**
 * Why a chunk stays (`TrimChunk::keep`, `TrimArea::keep`).
 */
#define SOUL_TRIM_KEEP_NONE 0u
#define SOUL_TRIM_KEEP_INHABITED 1u
#define SOUL_TRIM_KEEP_BLOCK_ENTITY 2u
#define SOUL_TRIM_KEEP_ENTITY 3u
#define SOUL_TRIM_KEEP_PROTECTED 4u
#define SOUL_TRIM_KEEP_SPAWN 5u
#define SOUL_TRIM_KEEP_PLAYER 6u
#define SOUL_TRIM_KEEP_UNKNOWN_DATA 7u
#define SOUL_TRIM_KEEP_UNREADABLE 8u

/**
 * The record folders of a dimension (`Trim::regions`).
 */
#define SOUL_TRIM_FOLDER_REGION 0u
#define SOUL_TRIM_FOLDER_POI 1u

/**
 * World formats (`TrimWorld::format`).
 */
#define SOUL_TRIM_FORMAT_ANVIL 0u
#define SOUL_TRIM_FORMAT_HYBRID 1u
#define SOUL_TRIM_FORMAT_SOULSHALE 1u

/**
 * The order of providers of a contract, as Bukkit's `ServicePriority`: the highest
 * answers.
 */
#define SOUL_SERVICE_PRIORITY_LOWEST 0u
#define SOUL_SERVICE_PRIORITY_LOW 1u
#define SOUL_SERVICE_PRIORITY_NORMAL 2u
#define SOUL_SERVICE_PRIORITY_HIGH 3u
#define SOUL_SERVICE_PRIORITY_HIGHEST 4u

/**
 * The contracts (`ServiceProvider::contract`).
 */
#define SOUL_CONTRACT_PLACEHOLDERS 1u
#define SOUL_CONTRACT_ECONOMY 2u
#define SOUL_CONTRACT_GROUPS 3u
#define SOUL_CONTRACT_PROTECTION 4u
#define SOUL_CONTRACT_AUDIO 5u

/**
 * Flags of `placeholder_resolve`.
 */
#define SOUL_PLACEHOLDER_FLAG_BRACKETS 1u

/**
 * Balance changes.
 */
#define SOUL_ECONOMY_CHANGE_DEPOSIT 1u
#define SOUL_ECONOMY_CHANGE_WITHDRAW 2u
#define SOUL_ECONOMY_CHANGE_TRANSFER 3u

/**
 * Why a balance change was refused (`EconomyResult::reason`).
 */
#define SOUL_ECONOMY_REASON_SUCCESS 0u
#define SOUL_ECONOMY_REASON_INSUFFICIENT_FUNDS 1u
#define SOUL_ECONOMY_REASON_NO_ACCOUNT 2u
#define SOUL_ECONOMY_REASON_INVALID_AMOUNT 3u
#define SOUL_ECONOMY_REASON_LIMIT 4u
#define SOUL_ECONOMY_REASON_FAILED 5u

/**
 * Texts of an economy.
 */
#define SOUL_ECONOMY_TEXT_NAME 1u
#define SOUL_ECONOMY_TEXT_CURRENCY_SINGULAR 2u
#define SOUL_ECONOMY_TEXT_CURRENCY_PLURAL 3u
#define SOUL_ECONOMY_TEXT_FORMAT 4u

/**
 * Values of a player or group.
 */
#define SOUL_GROUP_VALUE_PRIMARY_GROUP 1u
#define SOUL_GROUP_VALUE_PREFIX 2u
#define SOUL_GROUP_VALUE_SUFFIX 3u
#define SOUL_GROUP_VALUE_META 4u

/**
 * What a protection query asks about (`ProtectionQuery::action`).
 */
#define SOUL_PROTECTION_ACTION_PLACE 1u
#define SOUL_PROTECTION_ACTION_BREAK 2u
#define SOUL_PROTECTION_ACTION_INTERACT 3u
#define SOUL_PROTECTION_ACTION_DAMAGE 4u
#define SOUL_PROTECTION_ACTION_ENTER 5u

/**
 * A protection provider's answer.
 */
#define SOUL_PROTECTION_ANSWER_ABSTAIN 0u
#define SOUL_PROTECTION_ANSWER_ALLOW 1u
#define SOUL_PROTECTION_ANSWER_DENY 2u

/**
 * Kinds of channels (`AudioChannelSpec::kind`).
 */
#define SOUL_AUDIO_CHANNEL_LOCATIONAL 1u
#define SOUL_AUDIO_CHANNEL_ENTITY 2u
#define SOUL_AUDIO_CHANNEL_STATIC 3u

/**
 * Flags of `AudioChannelSpec::flags`.
 */
#define SOUL_AUDIO_CHANNEL_FLAG_WHISPER 1u

/**
 * Formats of frames.
 */
#define SOUL_AUDIO_FORMAT_OPUS 1u
#define SOUL_AUDIO_FORMAT_PCM16 2u

/**
 * Flags of a frame.
 */
#define SOUL_AUDIO_FRAME_FLAG_QUEUE 1u

/**
 * Kinds of codecs.
 */
#define SOUL_AUDIO_CODEC_ENCODER 1u
#define SOUL_AUDIO_CODEC_DECODER 2u

/**
 * Opus applications of an encoder (the numbers of the voice chat's `codec` setting).
 */
#define SOUL_AUDIO_MODE_VOIP 0u
#define SOUL_AUDIO_MODE_AUDIO 1u
#define SOUL_AUDIO_MODE_RESTRICTED_LOWDELAY 2u

/**
 * Flags of `AudioVoiceState::flags`.
 */
#define SOUL_AUDIO_STATE_HAS_MOD 1u
#define SOUL_AUDIO_STATE_CONNECTED 2u
#define SOUL_AUDIO_STATE_DISABLED 4u
#define SOUL_AUDIO_STATE_PLASMO 8u

/**
 * Limits of `FakePlayers`.
 */
#define SOUL_FAKE_PLAYER_LIMITS_KEPT_PACKETS 64u

/**
 * Limits of `Translations`.
 */
#define SOUL_TRANSLATION_LIMITS_MAX_JSON 4194304u
#define SOUL_TRANSLATION_LIMITS_MAX_KEYS 65536u

#ifdef __cplusplus
}
#endif

#endif /* HYBRID_H */
